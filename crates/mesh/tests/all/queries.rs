use bidcad_geom::{Mat4, Vec3};
use bidcad_mesh::*;

use crate::{block, near, shift, solid, turn, v2, v3};

#[test]
fn open_and_bad_edges_are_counted() {
    let mut b = block(v3(0., 0., 0.), v3(1., 1., 1.));
    assert_eq!(b.check(), Check { open_edges: 0, bad_edges: 0 });
    b.tris.pop();
    b.part.pop();
    assert_eq!(b.check(), Check { open_edges: 3, bad_edges: 0 });
    assert!(!b.check().is_closed());
    // Two boxes sharing an edge are closed but the edge has four triangles.
    let m = union(&block(v3(0., 0., 0.), v3(1., 1., 1.)), &block(v3(1., 1., 0.), v3(2., 2., 1.))).unwrap();
    assert!(m.check().is_closed() && !m.check().is_manifold());
    assert_eq!(m.check().bad_edges, 1);
    // One triangle the wrong way round.
    let mut b = block(v3(0., 0., 0.), v3(1., 1., 1.));
    b.tris[0].swap(0, 1);
    assert!(!b.check().is_closed());
    assert_eq!(TriMesh::new().check(), Check::default());
}

#[test]
fn far_from_the_origin_the_volume_stays_exact() {
    let b = block(v3(3e8, -2e8, 1e5), v3(3e8 + 4000.0, -2e8 + 200.0, 1e5 + 2700.0));
    near(b.volume(), 4000.0 * 200.0 * 2700.0, 1e-9);
    let c = b.centroid().unwrap();
    assert!((c - v3(3e8 + 2000.0, -2e8 + 100.0, 1e5 + 1350.0)).len() < 1e-4);
    let w = subtract(&b, &block(v3(3e8 + 1000.0, -2e8, 1e5), v3(3e8 + 1900.0, -2e8 + 200.0, 1e5 + 2100.0))).unwrap();
    solid(&w);
    near(w.volume(), 200.0 * (4000.0 * 2700.0 - 900.0 * 2100.0), 1e-9);
}

#[test]
fn rays_and_points() {
    let b = block(v3(0., 0., 0.), v3(4., 3., 2.));
    let h = Bvh::new(&b).unwrap();
    let hit = h.ray(v3(1., 1., 10.), v3(0., 0., -2.), f64::INFINITY).unwrap();
    assert_eq!((hit.t, hit.point, hit.normal), (4.0, v3(1., 1., 2.), Vec3::Z));
    assert!(b.triangle(hit.tri as usize).unwrap().iter().all(|p| p.z == 2.0));
    // Limits, directions and misses.
    assert!(h.ray(v3(1., 1., 10.), v3(0., 0., -2.), 3.9).is_none());
    assert!(h.ray(v3(1., 1., 10.), Vec3::Z, f64::INFINITY).is_none());
    assert!(h.ray(v3(9., 1., 10.), v3(0., 0., -1.), f64::INFINITY).is_none());
    // From inside the far side is hit.
    assert_eq!(h.ray(v3(1., 1., 1.), v3(1., 0., 0.), f64::INFINITY).unwrap().normal, v3(1., 0., 0.));
    // Exactly through the edge between the two triangles of a face, and through a corner.
    assert!(h.ray(v3(2., 1.5, 9.), v3(0., 0., -1.), f64::INFINITY).is_some());
    assert!(h.ray(v3(0., 0., 9.), v3(0., 0., -1.), f64::INFINITY).is_some());
    assert!(h.contains(v3(1., 1., 1.)) && !h.contains(v3(1., 1., 2.1)) && !h.contains(v3(-1., 1., 1.)));
    for bad in [v3(f64::NAN, 0., 0.), v3(f64::INFINITY, 0., 0.)] {
        assert!(!h.contains(bad));
        assert!(h.ray(bad, Vec3::Z, 1.0).is_none() && h.ray(Vec3::ZERO, bad, 1.0).is_none());
    }
    assert!(h.ray(Vec3::ZERO, Vec3::ZERO, 1.0).is_none());
    let nothing = Bvh::new(&TriMesh::new()).unwrap();
    assert!(!nothing.contains(Vec3::ZERO) && nothing.ray(Vec3::ZERO, Vec3::Z, 9.0).is_none());
}

#[test]
fn rays_find_the_same_as_looking_at_every_triangle() {
    let m = torus(5.0, 2.0, 0.01).unwrap();
    let h = Bvh::new(&m).unwrap();
    for i in 0..2000 {
        let a = f64::from(i);
        let o = v3((a * 0.7).sin() * 9.0, (a * 1.3).cos() * 9.0, (a * 2.1).sin() * 4.0);
        let d = v3((a * 0.3).cos(), (a * 0.9).sin(), (a * 1.7).cos());
        // The torus as a formula tells inside from outside, away from its surface.
        let ring = (o.x.hypot(o.y) - 5.0).hypot(o.z);
        if (ring - 2.0).abs() > 0.02 {
            assert_eq!(h.contains(o), ring < 2.0, "{o:?}");
        }
        let near = (0..m.tris.len())
            .filter_map(|t| {
                let [a, b, c] = m.triangle(t).unwrap();
                let n = (b - a).cross(c - a);
                let t = n.dot(a - o) / n.dot(d);
                let p = o + d * t;
                let inside = [(a, b), (b, c), (c, a)].iter().all(|(a, b)| (*b - *a).cross(p - *a).dot(n) >= 0.0);
                (t >= 0.0 && inside).then_some(t)
            })
            .fold(f64::INFINITY, f64::min);
        match h.ray(o, d, f64::INFINITY) {
            Some(hit) => assert!((hit.t - near).abs() < 1e-9, "{i}: {} {near}", hit.t),
            None => assert!(near.is_infinite(), "{i}"),
        }
    }
}

#[test]
fn moving_and_mirroring() {
    let w = wedge(v3(2., 3., 4.)).unwrap().with_part(4);
    let m = w.transformed(&shift(5., 6., 7.).mul(&turn(v3(1., 2., 3.), 1.1))).unwrap();
    solid(&m);
    near(m.volume(), 12.0, 1e-12);
    let mut mirror = Mat4::IDENTITY;
    mirror.m[0][0] = -1.0;
    let m = w.transformed(&mirror).unwrap();
    solid(&m);
    near(m.volume(), 12.0, 1e-12);
    assert_eq!(m.parts(), [4]);
    let mut scale = Mat4::IDENTITY;
    (scale.m[0][0], scale.m[1][1]) = (2.0, 0.5);
    near(w.transformed(&scale).unwrap().volume(), 12.0, 1e-12);
}

#[test]
fn soup_becomes_a_solid() {
    // Every triangle with its own three points, slightly apart.
    let b = block(v3(0., 0., 0.), v3(1., 1., 1.));
    let mut soup = TriMesh::new();
    for i in 0..b.tris.len() {
        let e = 1e-8 * i as f64;
        let n = soup.points.len() as u32;
        soup.points.extend(b.triangle(i).unwrap().map(|p| p + v3(e, -e, e)));
        soup.tris.push([n, n + 1, n + 2]);
        soup.part.push(0);
    }
    assert_eq!(soup.check().open_edges, 36);
    soup.weld(1e-6).unwrap();
    solid(&soup);
    assert_eq!(soup.points.len(), 8);
}

#[test]
fn triangles_without_area_are_removed_and_the_mesh_stays_closed() {
    // A box whose top edge has an extra point in the middle, with a flat triangle to fill it.
    let p = [v3(0., 0., 0.), v3(2., 0., 0.), v3(0., 2., 0.), v3(0., 0., 2.), v3(1., 1., 0.)];
    let tris = vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 4, 3], [4, 2, 3], [1, 2, 4]];
    let mut m = TriMesh::from_triangles(p.to_vec(), tris, 1).unwrap();
    assert!(m.check().is_closed());
    m.remove_degenerate(1e-9).unwrap();
    solid(&m);
    near(m.volume(), 8.0 / 6.0, 1e-12);
    // Such input is also fine for booleans.
    let p2 = [v3(0., 0., 0.), v3(2., 0., 0.), v3(0., 2., 0.), v3(0., 0., 2.), v3(1., 1., 0.)];
    let raw = TriMesh::from_triangles(p2.to_vec(), vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 4, 3], [4, 2, 3], [1, 2, 4]], 1).unwrap();
    let c = intersect(&raw, &block(v3(-1., -1., -1.), v3(3., 3., 1.))).unwrap();
    solid(&c);
    near(c.volume(), 8.0 / 6.0 - 1.0 / 6.0, 1e-12);
}

#[test]
fn separate_pieces() {
    let mut m = block(v3(0., 0., 0.), v3(1., 1., 1.)).with_part(1);
    m.append(&block(v3(5., 0., 0.), v3(7., 1., 1.)).with_part(2)).unwrap();
    m.append(&sphere(0.25, 0.01).unwrap().with_part(3)).unwrap();
    let p = m.pieces();
    assert_eq!(p.len(), 3);
    near(p.iter().map(TriMesh::volume).sum(), m.volume(), 1e-12);
    for x in &p {
        solid(x);
        assert_eq!(x.parts().len(), 1);
    }
    // A wall cut in two by a gap.
    let two = subtract(&block(v3(0., 0., 0.), v3(9., 1., 3.)), &block(v3(4., 0., 0.), v3(5., 1., 3.))).unwrap();
    assert_eq!(two.pieces().len(), 2);
    assert!(TriMesh::new().pieces().is_empty());
}

#[test]
fn a_flat_region_as_a_mesh() {
    let m = Outline::from_loops(&[v2(0., 0.), v2(4., 0.), v2(4., 4.), v2(0., 4.)], &[vec![v2(1., 1.), v2(2., 1.), v2(2., 2.), v2(1., 2.)]])
        .unwrap()
        .to_mesh()
        .unwrap();
    near(m.area(), 15.0, 1e-12);
    assert_eq!(m.check(), Check { open_edges: 8, bad_edges: 0 });
}
