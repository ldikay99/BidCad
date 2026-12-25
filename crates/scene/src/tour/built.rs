//! A scene as it is at a stage of its building, for what draws a scene of its own for a picture: the
//! path tracer, a file for another program. The 3D view needs none of it.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_doc::{Category3d, Drawing, Handle, Material3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_mesh::{Plane, TriMesh, section};

use super::assembly::{Assembly, Stage, Stand};
use super::lines::draw_plan;
use crate::{MeshPart, Node, Scene, SceneMesh};

/// Colour of a cut in what is being built, linear red, green and blue: that of the 3D view.
pub const CUT: [f32; 3] = [1.0, 0.63, 0.24];
const CUT_STRENGTH: f32 = 1.2;

/// What the cut through something that is being built is made of: light.
pub fn cut_material() -> Material3d {
    Material3d { name: "\u{1}cut".into(), color: [0.0; 3], emission: CUT, emission_strength: CUT_STRENGTH, ..Material3d::default() }
}

/// Points this close are one, metres.
const SAME: f64 = 1e-5;

/// The points, normals and places on the surface of a mesh, and what is left of its triangles.
#[derive(Default)]
struct Cut {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    /// Points on the cut, by the edge they lie on.
    on: HashMap<(u32, u32), u32>,
}

fn mix<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|i| a.get(i).copied().unwrap_or(0.0) * (1.0 - t) + b.get(i).copied().unwrap_or(0.0) * t)
}

impl Cut {
    /// The point of an edge at the height where it is cut; `over`: how far its ends are below that.
    fn at(&mut self, a: u32, b: u32, over: &[f64]) -> Option<u32> {
        let key = (a.min(b), a.max(b));
        if let Some(i) = self.on.get(&key) {
            return Some(*i);
        }
        let (i, j) = (key.0 as usize, key.1 as usize);
        let (u, v) = (*over.get(i)?, *over.get(j)?);
        let t = (u / (u - v)) as f32;
        let new = u32::try_from(self.positions.len()).ok()?;
        self.positions.push(mix(*self.positions.get(i)?, *self.positions.get(j)?, t));
        let n = mix(self.normals.get(i).copied().unwrap_or_default(), self.normals.get(j).copied().unwrap_or_default(), t);
        self.normals.push(n);
        self.uvs.push(mix(self.uvs.get(i).copied().unwrap_or_default(), self.uvs.get(j).copied().unwrap_or_default(), t));
        self.on.insert(key, new);
        Some(new)
    }
}

/// What of a mesh is below a height, open where it was cut. Its points that are left over stay in the list.
fn below(m: &SceneMesh, place: &Mat4, height: f64) -> SceneMesh {
    let v = |p: &[f32; 3]| Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    let over: Vec<f64> = m.positions.iter().map(|p| height - place.apply(v(p)).z).collect();
    let in_ = |i: &u32| over.get(*i as usize).is_some_and(|d| *d > 0.0);
    let mut c = Cut { positions: m.positions.to_vec(), normals: m.normals.to_vec(), uvs: m.uvs.to_vec(), ..Cut::default() };
    let mut parts = Vec::with_capacity(m.parts.len());
    for p in &m.parts {
        let start = c.indices.len() as u32;
        let own = m.indices.get(p.start as usize..p.start.saturating_add(p.count) as usize).unwrap_or(&[]);
        for t in own.as_chunks::<3>().0 {
            match t.iter().filter(|i| in_(i)).count() {
                0 => {}
                3 => c.indices.extend(t),
                n => {
                    // The point that is alone on its side first.
                    let k = t.iter().position(|i| in_(i) == (n == 1)).unwrap_or(0);
                    let mut r = *t;
                    r.rotate_left(k);
                    let [a, b, d] = r;
                    let (Some(x), Some(y)) = (c.at(a, b, &over), c.at(a, d, &over)) else { continue };
                    if n == 1 {
                        c.indices.extend([a, x, y]);
                    } else {
                        c.indices.extend([x, b, d, x, d, y]);
                    }
                }
            }
        }
        let count = c.indices.len() as u32 - start;
        if count > 0 {
            parts.push(MeshPart { start, count, ..p.clone() });
        }
    }
    SceneMesh {
        positions: c.positions.into(),
        normals: c.normals.into(),
        uvs: c.uvs.into(),
        indices: c.indices.into(),
        parts,
        ..SceneMesh::default()
    }
}

/// The area in which a height cuts a mesh, in the scene; nothing for a mesh that is not closed.
fn cap(m: &SceneMesh, place: &Mat4, height: f64, material: u32) -> Option<SceneMesh> {
    let points: Vec<Vec3> = m.positions.iter().map(|p| place.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))).collect();
    let tris: Vec<[u32; 3]> = m.indices.as_chunks::<3>().0.to_vec();
    let mut solid = TriMesh::from_triangles(points, tris, 0).ok()?;
    // Neighbours have points of their own, for their normals.
    solid.weld(SAME).ok()?;
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for s in section(&solid, &Plane::horizontal(height)).ok()? {
        let Ok((flat, tris)) = s.outline.triangulate() else { continue };
        let first = u32::try_from(positions.len()).ok()?;
        positions.extend(flat.iter().map(|p| [p.x as f32, p.y as f32, height as f32]));
        indices.extend(tris.iter().flatten().map(|i| first + i));
    }
    let n = positions.len();
    (!indices.is_empty()).then(|| SceneMesh {
        parts: vec![MeshPart { name: "cut".into(), start: 0, count: indices.len() as u32, material }],
        positions: positions.into(),
        normals: vec![[0.0, 0.0, 1.0]; n].into(),
        uvs: vec![[0.0; 2]; n].into(),
        indices: indices.into(),
        ..SceneMesh::default()
    })
}

impl Assembly {
    /// Makes of its scene what is there at a stage.
    pub fn apply(&self, scene: &mut Scene, stage: Stage) {
        let all = std::mem::take(&mut scene.nodes);
        let mut lamps: HashMap<Handle, Stand> = HashMap::new();
        let amber = scene.materials.len() as u32;
        let mut cut_any = false;
        for (i, mut n) in all.into_iter().enumerate() {
            let stand = self.stand(i, stage);
            if n.category == Category3d::Lighting {
                lamps.entry(n.handle).or_insert(stand);
            }
            match stand {
                Stand::Gone => continue,
                Stand::There => {}
                Stand::At(m) => n.transform = m.mul(&n.transform),
                Stand::UpTo(h) => {
                    let Some(m) = scene.meshes.get(n.mesh as usize).cloned() else { continue };
                    let place = n.transform;
                    n.mesh = scene.meshes.len() as u32;
                    scene.meshes.push(Arc::new(below(&m, &place, h)));
                    if let Some(c) = cap(&m, &place, h, amber) {
                        cut_any = true;
                        let own = Node { mesh: scene.meshes.len() as u32, transform: Mat4::IDENTITY, ..n.clone() };
                        scene.meshes.push(Arc::new(c));
                        scene.nodes.push(own);
                    }
                }
            }
            scene.nodes.push(n);
        }
        if cut_any {
            scene.materials.push(cut_material());
        }
        // A lamp shines from where it is.
        scene.lights.retain_mut(|l| match lamps.get(&l.handle) {
            Some(Stand::Gone) => false,
            Some(Stand::At(m)) => {
                l.transform = m.mul(&l.transform);
                true
            }
            _ => true,
        });
    }
}

/// Makes of the scene of a drawing what is there at a stage, the lines of its plan included.
pub fn built(d: &Drawing, scene: &mut Scene, stage: Stage) {
    if stage.plan > 0.0 {
        draw_plan(d, scene);
    }
    Assembly::new(scene).apply(scene, stage);
}

#[cfg(test)]
#[path = "built_tests.rs"]
mod tests;
