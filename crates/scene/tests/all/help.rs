//! Drawings and measurements shared by the tests.

use bidcad_doc::{Category3d, Drawing, EntityKind, Handle, Model3d, Profile3d, Shape3d, Space};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_mesh::TriMesh;
use bidcad_scene::{Scene, SceneMesh};

/// A drawing in metres.
pub fn metres() -> Drawing {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    d
}

pub fn put(d: &mut Drawing, m: Model3d) -> Handle {
    d.add(&Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap()
}

pub fn model(shape: Shape3d) -> Model3d {
    Model3d::new("Thing", Category3d::Generic, shape)
}

pub fn at(x: f64, y: f64, z: f64) -> Mat4 {
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]] }
}

pub fn line(p: &[(f64, f64)]) -> Vec<PolyVertex> {
    p.iter().map(|(x, y)| PolyVertex::new(Vec2::new(*x, *y))).collect()
}

pub fn profile(p: &[(f64, f64)]) -> Profile3d {
    Profile3d { outer: line(p), holes: Vec::new() }
}

/// A mesh of the scene as a kernel mesh, points at the same place joined.
pub fn solid(m: &SceneMesh) -> TriMesh {
    let points = m.positions.iter().map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z))).collect();
    let tris = m.indices.as_chunks::<3>().0.to_vec();
    let mut t = TriMesh::from_triangles(points, tris, 0).unwrap();
    t.weld(1e-5).unwrap();
    t
}

/// Checks what every renderer relies on, and returns the volume of everything.
pub fn check(s: &Scene) -> f64 {
    let mut total = 0.0;
    for m in &s.meshes {
        assert_eq!(m.positions.len(), m.normals.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        assert!(m.indices.iter().all(|i| (*i as usize) < m.positions.len()));
        assert!(m.positions.iter().chain(&m.normals).flatten().chain(m.uvs.iter().flatten()).all(|v| v.is_finite()));
        assert!(m.normals.iter().all(|[x, y, z]| (x * x + y * y + z * z - 1.0).abs() < 1e-3));
        let mut next = 0;
        for p in &m.parts {
            assert_eq!(p.start, next);
            assert!(p.count > 0 && (p.material as usize) < s.materials.len());
            next += p.count;
        }
        assert_eq!(next as usize, m.indices.len());
        // Normals point to the same side as the winding of the triangles.
        for t in m.indices.as_chunks::<3>().0 {
            let p = t.map(|i| m.positions[i as usize].map(f64::from));
            let v = p.map(|[x, y, z]| Vec3::new(x, y, z));
            let n = (v[1] - v[0]).cross(v[2] - v[0]);
            let q = t.map(|i| m.normals[i as usize].map(f64::from)).iter().fold(Vec3::ZERO, |s, [x, y, z]| s + Vec3::new(*x, *y, *z));
            assert!(n.len() < 1e-9 || n.dot(q) > 0.0, "a normal looks inside");
        }
    }
    let mut used = vec![false; s.materials.len()];
    s.meshes.iter().flat_map(|m| &m.parts).for_each(|p| used[p.material as usize] = true);
    assert!(used.iter().all(|u| *u), "only used materials are listed");
    for n in &s.nodes {
        let [a, b, c, _] = n.transform.m;
        let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
        assert!((det - 1.0).abs() < 1e-9, "nodes only turn and move: {det}");
        total += solid(&s.meshes[n.mesh as usize]).volume();
    }
    total
}

/// Volume of one part over all objects.
pub fn part_area(s: &Scene, name: &str) -> f64 {
    let mut area = 0.0;
    for n in &s.nodes {
        let m = &s.meshes[n.mesh as usize];
        for p in m.parts.iter().filter(|p| p.name == name) {
            for t in m.indices[p.start as usize..(p.start + p.count) as usize].as_chunks::<3>().0 {
                let v = t.map(|i| m.positions[i as usize].map(f64::from)).map(|[x, y, z]| Vec3::new(x, y, z));
                area += (v[1] - v[0]).cross(v[2] - v[0]).len() / 2.0;
            }
        }
    }
    area
}
