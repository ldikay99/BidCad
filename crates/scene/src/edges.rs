//! How far the points of a triangle are from the outer edges of its object, for what is worn off
//! there ([`crate::layer`]).
//!
//! In the plane of a triangle the distance to a line changes evenly, so three numbers at its
//! corners say it for every point between them. Each triangle keeps the [`KEPT`] nearest edges
//! of the flat face it belongs to, not only its own: two triangles of one wall meet without a seam.

use std::collections::HashMap;

use bidcad_geom::Vec3;

use crate::SceneMesh;
use crate::layer::NO_EDGE;

pub const KEPT: usize = 4;
/// Signed distances of a corner to the kept edges; take the size of what lies between corners.
pub type Corner = [f32; KEPT];
pub const NONE: [Corner; 3] = [[NO_EDGE; KEPT]; 3];

/// Corners closer than this (metres) are one.
const SAME: f64 = 1e-5;
/// Cosine of the bend from which on an edge can be worn, 25 degrees.
const SHARP: f64 = 0.906;
/// Triangles of one face are looked through up to this many.
const FACE: usize = 48;

/// For every triangle of the mesh; empty when no part is `wanted` (by its material).
pub fn distances(mesh: &SceneMesh, wanted: impl Fn(u32) -> bool) -> Vec<[Corner; 3]> {
    let count = mesh.indices.len() / 3;
    let mut want = vec![false; count];
    for p in mesh.parts.iter().filter(|p| wanted(p.material)) {
        let to = (p.start as usize).saturating_add(p.count as usize) / 3;
        want.iter_mut().take(to).skip(p.start as usize / 3).for_each(|w| *w = true);
    }
    if !want.contains(&true) {
        return Vec::new();
    }
    let at = |i: u32| mesh.positions.get(i as usize).map_or(Vec3::ZERO, |p| Vec3::new(p[0].into(), p[1].into(), p[2].into()));
    let mut ids: HashMap<[i64; 3], u32> = HashMap::new();
    let mut tris: Vec<([Vec3; 3], [u32; 3], Vec3)> = Vec::with_capacity(count);
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = t.map(at);
        let id = p.map(|p| {
            let next = ids.len() as u32;
            *ids.entry([p.x, p.y, p.z].map(|x| (x / SAME).round() as i64)).or_insert(next)
        });
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let l = n.len();
        tris.push((p, id, if l > 0.0 && l.is_finite() { n * (1.0 / l) } else { Vec3::ZERO }));
    }
    // The triangles at each side.
    let mut sides: HashMap<(u32, u32), [u32; 3]> = HashMap::with_capacity(count * 2);
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    for (i, (_, id, n)) in tris.iter().enumerate() {
        if *n == Vec3::ZERO {
            continue;
        }
        for k in 0..3 {
            let s = sides.entry(key(id[k], id[(k + 1) % 3])).or_insert([u32::MAX, u32::MAX, 0]);
            match s[2] {
                0 => s[0] = i as u32,
                1 => s[1] = i as u32,
                _ => {}
            }
            s[2] += 1;
        }
    }
    let across = |t: usize, k: usize| -> Option<(usize, u32)> {
        let (_, id, _) = tris.get(t)?;
        let s = sides.get(&key(id[k], id[(k + 1) % 3]))?;
        let other = if s[0] as usize == t { s[1] } else { s[0] };
        Some((other as usize, s[2]))
    };
    let worn = |t: usize, k: usize| -> bool {
        let Some((p, _, n)) = tris.get(t) else { return false };
        match across(t, k) {
            Some((_, 1)) => true,
            Some((o, 2)) => tris.get(o).is_some_and(|(q, _, m)| {
                // The other face falls away behind this one: an outer edge.
                n.dot(*m) < SHARP
                    && q.iter().map(|q| (*q - p[k]).dot(*n)).fold(f64::MAX, f64::min) < -SAME
                    && q.iter().all(|q| (*q - p[k]).dot(*n) < SAME * 10.0)
            }),
            _ => false,
        }
    };
    let mut out = vec![NONE; count];
    let (mut face, mut found): (Vec<usize>, Vec<(f64, [f64; 3])>) = (Vec::new(), Vec::new());
    for (i, slot) in out.iter_mut().enumerate().filter(|(i, _)| want.get(*i) == Some(&true)) {
        let Some((p, _, n)) = tris.get(i).filter(|t| t.2 != Vec3::ZERO) else { continue };
        face.clear();
        found.clear();
        face.push(i);
        let mut next = 0;
        while let Some(&t) = face.get(next) {
            next += 1;
            let Some((q, _, m)) = tris.get(t) else { continue };
            for k in 0..3 {
                if worn(t, k) {
                    let (a, b) = (q[k], q[(k + 1) % 3]);
                    let along = b - a;
                    let l = along.len();
                    let inward = m.cross(along) * (1.0 / l.max(1e-12));
                    let d = p.map(|p| (p - a).dot(inward));
                    let (lo, hi) = (d.iter().copied().fold(f64::MAX, f64::min), d.iter().copied().fold(f64::MIN, f64::max));
                    // A line that runs on through the triangle is an edge of another corner.
                    if t != i && lo < -SAME && hi > SAME {
                        continue;
                    }
                    let near = p.iter().map(|p| {
                        let s = ((*p - a).dot(along) / (l * l).max(1e-12)).clamp(0.0, 1.0);
                        (*p - (a + along * s)).len()
                    });
                    let near = near.fold(f64::MAX, f64::min).min([a, b].iter().map(|e| from_triangle(*e, p)).fold(f64::MAX, f64::min));
                    found.push((near, d));
                } else if let Some((o, 2)) = across(t, k)
                    && face.len() < FACE
                    && !face.contains(&o)
                    && tris.get(o).is_some_and(|t| t.2.dot(*n) > 0.999)
                {
                    face.push(o);
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (e, (_, d)) in found.iter().take(KEPT).enumerate() {
            for (corner, d) in slot.iter_mut().zip(d) {
                corner[e] = *d as f32;
            }
        }
    }
    out
}

/// Distance of a point to a triangle of the same plane; zero inside.
fn from_triangle(e: Vec3, p: &[Vec3; 3]) -> f64 {
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    let mut out = f64::MAX;
    let mut inside = true;
    for k in 0..3 {
        let (a, b) = (p[k], p[(k + 1) % 3]);
        let along = b - a;
        inside &= n.cross(along).dot(e - a) >= 0.0;
        let s = ((e - a).dot(along) / along.dot(along).max(1e-12)).clamp(0.0, 1.0);
        out = out.min((e - (a + along * s)).len());
    }
    if inside { 0.0 } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshPart;

    /// Distance in the middle of a triangle's corners weighed by `w`.
    fn at(c: &[Corner; 3], w: [f32; 3]) -> f32 {
        (0..KEPT).map(|e| (0..3).map(|k| c[k][e] * w[k]).sum::<f32>().abs()).fold(f32::MAX, f32::min)
    }

    fn mesh(positions: Vec<[f32; 3]>, indices: Vec<u32>) -> SceneMesh {
        let parts = vec![MeshPart { count: indices.len() as u32, ..MeshPart::default() }];
        SceneMesh { positions: positions.into(), indices: indices.into(), parts, ..SceneMesh::default() }
    }

    #[test]
    fn a_box_is_worn_at_all_its_edges_and_not_along_its_diagonals() {
        let p: Vec<[f32; 3]> = (0..8).map(|i| [(i & 1) as f32 * 4.0, (i >> 1 & 1) as f32, (i >> 2) as f32]).collect();
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let m = mesh(p.clone(), quads.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect());
        let d = distances(&m, |_| true);
        assert_eq!(d.len(), 12);
        for (t, d) in m.indices.chunks(3).zip(&d) {
            for w in [[0.4, 0.4, 0.2], [0.9, 0.05, 0.05], [0.05, 0.05, 0.9], [0.33, 0.33, 0.34], [0.05, 0.9, 0.05]] {
                let q: Vec<f32> = (0..3).map(|k| t.iter().zip(w).map(|(i, w)| p[*i as usize][k] * w).sum()).collect();
                // Distance to the nearest edge of the face the point is on.
                let mut inner: Vec<f32> = q.iter().zip([4.0f32, 1.0, 1.0]).map(|(x, l)| x.min(l - x)).collect();
                inner.sort_by(f32::total_cmp);
                assert!((at(d, w) - inner[1]).abs() < 1e-4, "{q:?}: {} for {}", at(d, w), inner[1]);
            }
        }
        assert!(distances(&m, |_| false).is_empty());
    }

    #[test]
    fn inner_corners_and_broken_meshes_have_no_edge() {
        // A step seen from inside: two faces that rise from their common side.
        let m = mesh(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], vec![0, 1, 2, 1, 0, 3, 0, 0, 0, 9, 9, 9]);
        let d = distances(&m, |_| true);
        // The common side is inner: the others are open rims.
        assert!(at(&d[0], [0.5, 0.5, 0.0]) > 0.3);
        assert_eq!(d[2], NONE);
        let odd = mesh(vec![[f32::NAN; 3], [f32::INFINITY; 3], [1e30; 3]], vec![0, 1, 2]);
        assert_eq!(distances(&odd, |_| true).len(), 1);
    }
}
