//! Fewer triangles for what is small on the screen, in large scenes only.
//!
//! A mesh of many triangles gets simpler copies: all its corners inside one cell of a grid become
//! one, in their middle. The copy for a size on the screen has cells of a pixel, so its corners are
//! a fraction of a pixel from where they belong. Only what stands free has copies: in a wall a
//! fraction of a pixel decides which of two layers is in front. A copy that would lose thin parts,
//! or close the gaps between them, is not used.
//! Pictures of the path tracer and exports never see these: they have the scene.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bidcad_engine::doc::Category3d;
use bidcad_engine::geom::Vec3;
use bidcad_scene::{MeshPart, SceneMesh};

/// Triangles in all nodes of a scene from which on it counts as large. A furnished house has less.
const LARGE: u64 = 1_500_000;
/// A mesh with fewer triangles than this is drawn as it is.
const MIN_TRIANGLES: usize = 300;
/// Cells across the copies of a mesh, from the finest on.
const CELLS: [f64; 5] = [128.0, 64.0, 32.0, 16.0, 8.0];
/// A copy is taken when its cells are at most so many pixels, and kept up to the second value:
/// nothing changes back and forth while the view turns.
const TAKE: f64 = 1.0;
const KEEP: f64 = 1.25;
/// From each side a copy covers as much as the mesh, up to this part of it: otherwise thin parts were
/// lost or grew together.
const COVER: f64 = 0.25;
/// The same for a side that hardly counts, as part of all sides.
const COVER_ALL: f64 = 0.03;

/// Index ranges with their material.
pub(super) type Ranges = Vec<(u32, u32, u32)>;

/// Levels of detail: 0 is the mesh itself.
pub(super) const LEVELS: usize = CELLS.len() + 1;

pub(super) fn large(triangles: u64) -> bool {
    triangles >= LARGE
}

pub(super) fn worth(m: &SceneMesh) -> bool {
    m.indices.len() / 3 >= MIN_TRIANGLES
}

/// Things that nothing is built onto.
pub(super) fn stands_free(c: Category3d) -> bool {
    use Category3d::*;
    matches!(c, Generic | Furniture | Fixture | Appliance | Lighting | Vegetation | Vehicle | Decoration)
}

/// The block of 32 m something is in, near ones close to each other in a list by this number.
pub(super) fn quarter(center: Vec3) -> u64 {
    let spread = |v: f64| {
        let v = ((v / 32.0).floor() + 32768.0).clamp(0.0, 65535.0) as u64;
        (0..16).fold(0, |out, i| out | (v >> i & 1) << (2 * i))
    };
    spread(center.x) | spread(center.y) << 1
}

/// The level for something `px` pixels across that has level `now`.
pub(super) fn level(px: f64, now: u8) -> u8 {
    let fits = |(i, cells): &(usize, &f64)| px <= **cells * if *i < usize::from(now) { KEEP } else { TAKE };
    CELLS.iter().enumerate().take_while(fits).count() as u8
}

/// The copies of a mesh.
#[derive(Default)]
pub(super) struct Details {
    steps: Vec<Arc<SceneMesh>>,
    /// For each level the number of its copy, from 1; 0 for the mesh itself.
    of: [u8; LEVELS],
}

impl Details {
    pub fn new(m: &SceneMesh, size: f64) -> Details {
        let mut d = Details::default();
        let whole = cover(m);
        let least = whole.iter().sum::<f64>() * COVER_ALL;
        let same = |c: &SceneMesh| cover(c).iter().zip(whole).all(|(c, w)| (c - w).abs() <= (w * COVER).max(least));
        for (i, cells) in CELLS.iter().enumerate() {
            let last = d.steps.last().map_or(m, |s| &**s);
            let copy = merged(last, size / cells).filter(|c| c.indices.len() * 3 <= last.indices.len() * 2 && same(c));
            if let Some(c) = copy {
                d.steps.push(Arc::new(c));
            }
            if let Some(n) = d.of.get_mut(i + 1) {
                *n = d.steps.len() as u8;
            }
        }
        d
    }

    /// The number of the copy that stands for a level.
    pub fn of(&self, level: u8) -> u8 {
        self.of.get(usize::from(level)).copied().unwrap_or(0)
    }

    pub fn step(&self, number: u8) -> Option<&Arc<SceneMesh>> {
        self.steps.get(usize::from(number).checked_sub(1)?)
    }

    pub fn steps(&self) -> &[Arc<SceneMesh>] {
        &self.steps
    }
}

type P = [f32; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The area of all triangles as seen along x, y and z.
fn cover(m: &SceneMesh) -> [f64; 3] {
    let at = |i: u32| m.positions.get(i as usize).copied();
    let area = |t: &[u32; 3]| {
        let (a, b, c) = (at(t[0])?, at(t[1])?, at(t[2])?);
        let (u, v) = (sub(b, a), sub(c, a));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        Some(n.map(|v| f64::from(v.abs())))
    };
    m.indices.as_chunks::<3>().0.iter().filter_map(area).fold([0.0; 3], |s, a| [s[0] + a[0], s[1] + a[1], s[2] + a[2]])
}

/// The mesh with the corners in each cell of a grid made one. `None` when it has bad numbers.
fn merged(m: &SceneMesh, cell: f64) -> Option<SceneMesh> {
    if !(cell.is_finite() && cell > 0.0) || !m.positions.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let k = 1.0 / cell;
    let key = |p: &P| p.map(|v| (f64::from(v) * k).floor() as i32);
    // Every cell with the sum of its corners; a corner of the copy for each way the surface faces there.
    let mut cells: HashMap<[i32; 3], u32> = HashMap::new();
    let mut middle: Vec<([f64; 3], f64)> = Vec::new();
    let mut corners: HashMap<(u32, u8), u32> = HashMap::new();
    let mut out = SceneMesh::default();
    let mut cell_of: Vec<u32> = Vec::new();
    let mut place = Vec::with_capacity(m.positions.len());
    for (i, p) in m.positions.iter().enumerate() {
        let c = *cells.entry(key(p)).or_insert_with(|| {
            middle.push(([0.0; 3], 0.0));
            middle.len() as u32 - 1
        });
        if let Some((sum, n)) = middle.get_mut(c as usize) {
            sum.iter_mut().zip(p).for_each(|(s, v)| *s += f64::from(*v));
            *n += 1.0;
        }
        let n = m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
        let [x, y, z] = n.map(f32::abs);
        let face = if x > y && x > z { u8::from(n[0] < 0.0) } else { 2 + u8::from(y > z) * 2 + u8::from(if y > z { n[1] } else { n[2] } < 0.0) };
        let to = *corners.entry((c, face)).or_insert_with(|| {
            out.positions.push([0.0; 3]);
            out.normals.push([0.0; 3]);
            out.uvs.push(m.uvs.get(i).copied().unwrap_or_default());
            cell_of.push(c);
            cell_of.len() as u32 - 1
        });
        if let Some(sum) = out.normals.get_mut(to as usize) {
            sum.iter_mut().zip(n).for_each(|(s, v)| *s += v);
        }
        place.push(to);
    }
    for (p, c) in out.positions.iter_mut().zip(&cell_of) {
        let (sum, n) = middle.get(*c as usize).copied()?;
        *p = sum.map(|v| (v / n) as f32);
    }
    for n in &mut out.normals {
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        *n = if l > 1e-6 { n.map(|v| v / l) } else { [0.0, 0.0, 1.0] };
    }
    let whole = [MeshPart { name: String::new(), start: 0, count: m.indices.len() as u32, material: 0 }];
    let mut seen = HashSet::new();
    for part in if m.parts.is_empty() { &whole[..] } else { &m.parts[..] } {
        let start = out.indices.len() as u32;
        let from = m.indices.get(part.start as usize..).unwrap_or(&[]);
        for t in from.get(..part.count as usize).unwrap_or(from).as_chunks::<3>().0 {
            let [Some(a), Some(b), Some(c)] = t.map(|i| place.get(i as usize).copied()) else { continue };
            let at = [a, b, c].map(|i| cell_of.get(i as usize).copied().unwrap_or(0));
            if at[0] == at[1] || at[1] == at[2] || at[2] == at[0] {
                continue;
            }
            // Once, whichever corner it begins with.
            let [p, q, r] = at;
            if seen.insert([[p, q, r], [q, r, p], [r, p, q]].into_iter().min()) {
                out.indices.extend([a, b, c]);
            }
        }
        let count = out.indices.len() as u32 - start;
        // One without triangles stays: the materials of an object are counted by parts.
        if !m.parts.is_empty() {
            out.parts.push(MeshPart { name: String::new(), start, count, material: part.material });
        }
    }
    let mut lines = HashSet::new();
    for e in &m.edges {
        let ends = e.map(|p| cells.get(&key(&p)).copied());
        let [Some(a), Some(b)] = ends else { continue };
        if a != b && lines.insert((a.min(b), a.max(b))) {
            out.edges.push(*e);
        }
    }
    Some(out)
}
