//! Integration tests of the mesh kernel, in one binary.

mod booleans;
mod cuts;
mod generators;
mod hostile;
mod outlines;
mod queries;
mod shading;
mod timings;

use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_mesh::TriMesh;

pub fn v2(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

pub fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

pub fn shift(x: f64, y: f64, z: f64) -> Mat4 {
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]] }
}

/// Turn around an axis through the origin.
pub fn turn(axis: Vec3, angle: f64) -> Mat4 {
    let a = axis.normalized();
    let (s, c) = angle.sin_cos();
    let k = 1.0 - c;
    Mat4 {
        m: [
            [c + a.x * a.x * k, a.x * a.y * k - a.z * s, a.x * a.z * k + a.y * s, 0.0],
            [a.y * a.x * k + a.z * s, c + a.y * a.y * k, a.y * a.z * k - a.x * s, 0.0],
            [a.z * a.x * k - a.y * s, a.z * a.y * k + a.x * s, c + a.z * a.z * k, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

/// A box between two corners.
pub fn block(a: Vec3, b: Vec3) -> TriMesh {
    bidcad_mesh::cuboid(b - a).unwrap().transformed(&shift(a.x, a.y, a.z)).unwrap()
}

#[track_caller]
pub fn near(got: f64, want: f64, rel: f64) {
    assert!((got - want).abs() <= rel * want.abs().max(1e-300), "got {got}, want {want}");
}

/// Closed, every edge between exactly two triangles, no slivers.
#[track_caller]
pub fn solid(m: &TriMesh) {
    let c = m.check();
    assert!(c.is_manifold(), "{c:?} in a mesh of {} triangles", m.tris.len());
    no_slivers(m);
}

/// Closed; edges may be shared by more than two triangles.
#[track_caller]
pub fn closed(m: &TriMesh) {
    let c = m.check();
    assert!(c.is_closed(), "{c:?} in a mesh of {} triangles", m.tris.len());
    no_slivers(m);
}

/// No triangle is thinner than the coincidence tolerance.
#[track_caller]
pub fn no_slivers(m: &TriMesh) {
    let tol = bidcad_mesh::coincidence([m]);
    for i in 0..m.tris.len() {
        let [a, b, c] = m.triangle(i).unwrap();
        let long = (b - a).len().max((c - b).len()).max((a - c).len());
        let height = (b - a).cross(c - a).len() / long;
        assert!(height > tol, "triangle {i} is {height} high and {long} long: {a:?} {b:?} {c:?}");
    }
    t_junctions(m);
}

/// No edge runs along a longer edge: neighbouring faces meet in the same corners. (A corner of one
/// solid may touch an edge of another; that leaves no gap.)
#[track_caller]
pub fn t_junctions(m: &TriMesh) {
    if m.tris.len() > 3000 {
        return;
    }
    let tol = bidcad_mesh::coincidence([m]);
    let mut edges: Vec<(u32, u32)> = m.tris.iter().flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)]).filter(|(a, b)| a < b).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut ends = edges.clone();
    ends.extend(edges.iter().map(|(a, b)| (*b, *a)));
    ends.sort_unstable();
    let at = |i: u32| m.points[i as usize];
    let mut used: Vec<u32> = ends.iter().map(|e| e.0).collect();
    used.dedup();
    for (a, b) in edges {
        let (p, d) = (at(a), at(b) - at(a));
        // Position along the edge and distance from its line.
        let along = |r: Vec3| {
            let t = (r - p).dot(d) / d.dot(d);
            (t, (p + d * t - r).len())
        };
        for v in used.iter().filter(|v| **v != a && **v != b) {
            let (t, off) = along(at(*v));
            if t > 0.0 && t < 1.0 && off <= tol {
                let first = ends.partition_point(|e| e.0 < *v);
                for (_, w) in ends[first..].iter().take_while(|e| e.0 == *v) {
                    let (s, off) = along(at(*w));
                    assert!(off > tol || s == t, "edge {:?} {:?} runs along {p:?} {:?}", at(*v), at(*w), at(b));
                }
            }
        }
    }
}
