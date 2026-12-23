//! Living materials in the 3D view (living.wgsl): what the card needs of them besides what every
//! material has. A material without layers has none of this and costs nothing.

use bidcad_engine::doc::{COAT_ROUGHNESS, LayerKind3d, MAX_LAYERS, Material3d};
use bidcad_scene::SceneMesh;
use bidcad_scene::edges;
use bidcad_scene::layer::{Layers, ROWS};

/// The whole program of the view: one module for all of it.
pub(super) fn shader() -> String {
    [include_str!("view3d.wgsl"), bidcad_scene::layer::WGSL, include_str!("living.wgsl")].concat()
}

/// The layers that this view draws. Rooms behind windows are for finished pictures: a window is on the
/// screen by the thousand, and a room behind each would hold the view up. Here it is glass with its light.
fn layers(m: &Material3d) -> Layers {
    if m.layers.iter().any(|l| l.kind == LayerKind3d::Room) {
        let layers = m.layers.iter().filter(|l| l.kind != LayerKind3d::Room).cloned().collect();
        return Layers::new(&Material3d { layers, ..m.clone() });
    }
    Layers::new(m)
}

/// Bytes of a corner that knows its edges: those of every corner, and the distances.
pub(super) const WORN_VERTEX: u64 = super::gpu::VERTEX + 16;
/// Triangles of a mesh whose edges are looked for: more would hold the view up.
const MOST: usize = 60_000;

/// The numbers of a material that `fs_mesh` does not know (`Living`), `None` when it has none.
pub(super) fn bytes(m: &Material3d) -> Option<Vec<u8>> {
    let k = |x: f32, lo: f32| if x.is_finite() { x.clamp(lo, 1.0) } else { 0.0 };
    let (sheen, anisotropy, thin, iridescence) = (k(m.sheen, 0.0), k(m.anisotropy, -1.0), k(m.thin, 0.0), k(m.iridescence, 0.0));
    let coat = if m.coat_roughness.is_finite() { m.coat_roughness.clamp(0.0, 1.0) } else { COAT_ROUGHNESS };
    let layers = layers(m);
    let varnished = m.clearcoat > 0.0 && coat != COAT_ROUGHNESS;
    if layers.is_empty() && !varnished && [sheen, anisotropy, thin, iridescence] == [0.0; 4] {
        return None;
    }
    let mut rows = vec![[sheen, anisotropy, thin, coat], [iridescence, layers.len() as f32, 0.0, 0.0]];
    rows.extend(layers.iter().flat_map(|l| l.rows()));
    rows.resize(2 + MAX_LAYERS * ROWS, [0.0; 4]);
    Some(rows.iter().flatten().flat_map(|v| v.to_le_bytes()).collect())
}

/// It is drawn along the outer edges of what has it.
pub(super) fn needs_edges(m: &Material3d) -> bool {
    layers(m).need_edges()
}

/// The picture changes from one moment to the next.
pub(super) fn moves(m: &Material3d) -> bool {
    layers(m).moving()
}

/// Under what the worn edges of a mesh are known: they depend on which of its parts wear.
pub(super) fn key(m: &super::MeshRec) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (m.form, &m.look).hash(&mut h);
    h.finish()
}

/// A run of indices of a mesh, and where its corners are among the ones that know their edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Run {
    start: u32,
    count: u32,
    first: u32,
}

/// Where the corners `start..start + count` of the mesh are.
pub(super) fn find(runs: &[Run], start: u32, count: u32) -> Option<u32> {
    let r = runs.get(runs.partition_point(|r| r.start <= start).checked_sub(1)?)?;
    let at = start - r.start;
    (at.checked_add(count)? <= r.count).then_some(r.first + at)
}

/// The corners of the triangles whose material is `wanted`, one by one, with the distances to the
/// outer edges. Empty when there are none or too many.
pub(super) fn worn(m: &SceneMesh, wanted: impl Fn(u32) -> bool) -> (Vec<u8>, Vec<Run>) {
    if m.indices.len() / 3 > MOST {
        return (Vec::new(), Vec::new());
    }
    let near = edges::distances(m, &wanted);
    let mut runs: Vec<Run> = Vec::new();
    if near.is_empty() {
        return (Vec::new(), runs);
    }
    let size = super::gpu::VERTEX as usize;
    let [vertices, _] = super::gpu::mesh_bytes(m, &super::gpu::Corners::of(m), 0, 0);
    let mut parts: Vec<(u32, u32)> = m.parts.iter().filter(|p| wanted(p.material)).map(|p| (p.start, p.count)).collect();
    parts.sort_unstable();
    let (mut out, mut corners) = (Vec::new(), 0u32);
    for (start, count) in parts {
        let from = runs.last().map_or(0, |r| r.start + r.count).max(start);
        let to = start.saturating_add(count).min(m.indices.len() as u32);
        if from >= to {
            continue;
        }
        for i in from as usize..to as usize {
            let at = m.indices.get(i).map_or(0, |v| *v as usize) * size;
            // A corner that is not there is the first one, as in the mesh itself.
            let v = vertices.get(at..at + size).or_else(|| vertices.get(..size)).unwrap_or(&[]);
            out.extend_from_slice(v);
            let e = near.get(i / 3).and_then(|t| t.get(i % 3)).copied().unwrap_or(edges::NONE[0]);
            out.extend(e.iter().flat_map(|d| d.to_le_bytes()));
        }
        match runs.last_mut() {
            Some(r) if r.start + r.count == from => r.count += to - from,
            _ => runs.push(Run { start: from, count: to - from, first: corners }),
        }
        corners += to - from;
    }
    (out, runs)
}
