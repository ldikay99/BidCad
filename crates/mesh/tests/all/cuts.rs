use std::f64::consts::{FRAC_PI_4, PI, TAU};

use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::*;
use proptest::prelude::*;

use crate::booleans::{Placed, crooked, placed};
use crate::{block, closed, near, shift, solid, turn, v2, v3};

#[test]
fn a_box_is_cut_and_capped() {
    let b = block(v3(0., 0., 0.), v3(4., 3., 2.)).with_part(5);
    let low = cut_by_plane(&b, &Plane::horizontal(0.5)).unwrap();
    solid(&low);
    near(low.volume(), 6.0, 1e-12);
    assert_eq!(low.parts(), [5]);
    // The other half.
    let high = cut_by_plane(&b, &Plane::new(v3(0., 0., 0.5), v3(0., 0., -3.0))).unwrap();
    solid(&high);
    near(high.volume(), 18.0, 1e-12);
    // Along a diagonal of two faces, through existing corners.
    let half = cut_by_plane(&b, &Plane::new(Vec3::ZERO, v3(3., -4., 0.))).unwrap();
    solid(&half);
    near(half.volume(), 12.0, 1e-12);
    // Across a corner.
    let c = cut_by_plane(&b, &Plane::new(v3(1., 0., 0.), v3(1., 1., 1.))).unwrap();
    solid(&c);
    near(c.volume(), 1.0 / 6.0, 1e-12);
}

#[test]
fn planes_that_touch_or_miss() {
    let b = block(v3(0., 0., 0.), v3(4., 3., 2.));
    for (z, volume) in [(-1.0, 0.0), (0.0, 0.0), (2.0, 24.0), (3.0, 24.0)] {
        let m = cut_by_plane(&b, &Plane::horizontal(z)).unwrap();
        assert!(m.check().is_closed());
        assert_eq!(m.volume(), volume, "at {z}");
        assert_eq!(m.is_empty(), volume == 0.0);
    }
    // The section of a wall at exactly its top is the wall, that of a slab lying on the plane is
    // nothing.
    assert_eq!(section(&b, &Plane::horizontal(2.0)).unwrap().len(), 1);
    assert!(section(&b, &Plane::horizontal(0.0)).unwrap().is_empty());
    assert!(section(&b, &Plane::horizontal(9.0)).unwrap().is_empty());
}

#[test]
fn both_halves_make_the_whole() {
    let tol = 1e-3;
    let solids = [
        sphere(2.0, tol).unwrap(),
        torus(3.0, 1.0, tol).unwrap(),
        cylinder(2.0, 1.0, 3.0, tol).unwrap(),
        extrude(
            &Outline::from_loops(&[v2(0., 0.), v2(5., 0.), v2(5., 5.), v2(0., 5.)], &[vec![v2(1., 1.), v2(2., 1.), v2(2., 4.), v2(1., 4.)]]).unwrap(),
            3.0,
            0.1,
        )
        .unwrap(),
    ];
    for (i, m) in solids.iter().enumerate() {
        for k in 0..12 {
            let a = f64::from(k) * 0.7;
            // Many of these go through the centre and along symmetry planes.
            let n = [v3(1., 0., 0.), v3(0., 1., 0.), Vec3::Z, v3(1., 1., 0.), v3(a.cos(), a.sin(), 0.3), v3(0.2, a.cos(), a.sin())][k as usize % 6];
            let at = v3(0.0, 0.0, if k < 6 { 0.0 } else { 0.35 });
            let (p, q) = (cut_by_plane(m, &Plane::new(at, n)).unwrap(), cut_by_plane(m, &Plane::new(at, -n)).unwrap());
            closed(&p);
            closed(&q);
            assert!(
                (p.volume() + q.volume() - m.volume()).abs() < 1e-9 * m.volume(),
                "solid {i}, plane {k}: {} + {} of {}",
                p.volume(),
                q.volume(),
                m.volume()
            );
            // The cut face is the section.
            let area: f64 = section(m, &Plane::new(at, n)).unwrap().iter().map(|s| s.outline.area()).sum();
            assert!((p.area() + q.area() - m.area() - 2.0 * area).abs() < 1e-7 * m.area(), "solid {i}, plane {k}");
        }
    }
}

#[test]
fn a_floor_plan_section() {
    // A room of four walls (one solid with a hole), a column of another part.
    let mut house = extrude(
        &Outline::from_loops(
            &[v2(0., 0.), v2(5000., 0.), v2(5000., 4000.), v2(0., 4000.)],
            &[vec![v2(200., 200.), v2(4800., 200.), v2(4800., 3800.), v2(200., 3800.)]],
        )
        .unwrap(),
        2700.0,
        0.0,
    )
    .unwrap()
    .with_part(1);
    house.append(&block(v3(2000., 2000., 0.), v3(2300., 2300., 2700.)).with_part(2)).unwrap();
    let door = block(v3(1000., 0., 0.), v3(1900., 200., 2100.)).with_part(1);
    let s = section(&subtract(&house, &door).unwrap(), &Plane::horizontal(1200.0)).unwrap();
    let mut parts: Vec<(u16, f64, usize)> = s.iter().map(|s| (s.part, s.outline.area(), s.outline.holes().len())).collect();
    parts.sort_by_key(|p| p.0);
    assert_eq!(parts, [(1, 5000.0 * 4000.0 - 4600.0 * 3600.0 - 900.0 * 200.0, 0), (2, 90000.0, 0)]);
    // Walls keep only their real corners: the triangulation leaves no trace.
    let wall = s.iter().find(|s| s.part == 1).unwrap();
    assert_eq!(wall.outline.outer().len(), 12);
    // Above the door the walls run all around.
    let s = section(&subtract(&house, &door).unwrap(), &Plane::horizontal(2400.0)).unwrap();
    assert_eq!(s.iter().find(|s| s.part == 1).unwrap().outline.holes().len(), 1);
}

#[test]
fn section_coordinates_are_upright() {
    let b = block(v3(1., 2., 3.), v3(4., 7., 5.));
    // Looking north (the normal points to the viewer in the south): x to the right, z up.
    let p = Plane::new(v3(0., 4., 0.), v3(0., -1., 0.));
    let s = section(&b, &p).unwrap();
    assert_eq!(s[0].outline.bounds(), (v2(1., 3.), v2(4., 5.)));
    assert_eq!(p.lift(v2(1., 3.)), v3(1., 4., 3.));
    assert_eq!(p.flatten(v3(4., 9., 5.)), v2(4., 5.));
    let plan = section(&b, &Plane::horizontal(4.0)).unwrap();
    assert_eq!(plan[0].outline.bounds(), (v2(1., 2.), v2(4., 7.)));
}

#[test]
fn a_section_box() {
    let m = sphere(5.0, 1e-3).unwrap();
    let c = clip_to_box(&m, v3(0., 0., 0.), v3(9., 9., 9.)).unwrap();
    solid(&c);
    near(c.volume(), m.volume() / 8.0, 1e-9);
    let inner = clip_to_box(&m, v3(-1., -1., -1.), v3(1., 1., 1.)).unwrap();
    solid(&inner);
    near(inner.volume(), 8.0, 1e-12);
    assert!(clip_to_box(&m, v3(6., 6., 6.), v3(7., 7., 7.)).unwrap().is_empty());
    assert!(clip_to_box(&m, v3(1., 0., 0.), v3(1., 7., 7.)).is_err());
}

#[test]
fn solids_that_touch_in_the_cutting_plane() {
    // Two blocks that meet the plane in faces sharing an edge, and one with a face in it.
    let mut m = block(v3(0., 0., 0.), v3(1., 1., 2.));
    m.append(&block(v3(1., 1., 0.), v3(2., 2., 2.))).unwrap();
    m.append(&block(v3(0., 1., 1.), v3(1., 2., 2.))).unwrap();
    let c = cut_by_plane(&m, &Plane::horizontal(1.0)).unwrap();
    assert!(c.check().is_closed());
    near(c.volume(), 2.0, 1e-12);
    assert_eq!(section(&m, &Plane::horizontal(1.0)).unwrap().len(), 2);
    let s: f64 = section(&m, &Plane::horizontal(1.5)).unwrap().iter().map(|s| s.outline.area()).sum();
    near(s, 3.0, 1e-12);
}

#[test]
fn open_meshes_are_cut_too() {
    // A sheet: the upper side of a box alone.
    let sheet = Outline::rectangle(v2(0., 0.), v2(4., 4.)).unwrap().to_mesh().unwrap();
    let c = cut_by_plane(&sheet, &Plane::new(v3(1., 0., 0.), v3(1., 0., 0.))).unwrap();
    near(c.area(), 4.0, 1e-12);
    assert!(section(&sheet, &Plane::new(v3(1., 0., 0.), v3(1., 0., 0.))).unwrap().is_empty());
}

#[test]
fn many_random_cuts() {
    let base = extrude(
        &Outline::polygon(
            &(0..14).map(|i| Vec2::polar(Vec2::ZERO, if i % 2 == 0 { 5.0 } else { 2.5 }, TAU * f64::from(i) / 14.0)).collect::<Vec<_>>(),
        )
        .unwrap(),
        4.0,
        0.2,
    )
    .unwrap();
    for k in 0..200 {
        let a = f64::from(k);
        let mut m = base.clone();
        let mut volume = m.volume();
        for j in 0..5 {
            let b = a * 0.37 + f64::from(j) * 1.3;
            let n = v3(b.cos(), b.sin(), (b * 3.1).sin());
            m = cut_by_plane(&m, &Plane::new(v3(0.0, 0.0, 2.0) + n * 1.5, n)).unwrap();
            assert!(m.check().is_closed(), "{k}, {j}");
            assert!(m.volume() <= volume * (1.0 + 1e-12) && m.volume() > 10.0);
            volume = m.volume();
        }
    }
    // A turned cylinder cut on the level: an ellipse.
    let c = cylinder(1.0, 1.0, 10.0, 1e-4).unwrap().transformed(&shift(0., 0., -5.)).unwrap().transformed(&turn(v3(1., 0., 0.), FRAC_PI_4)).unwrap();
    let s = section(&c, &Plane::horizontal(0.0)).unwrap();
    near(s[0].outline.area(), PI * 2f64.sqrt(), 1e-3);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, failure_persistence: None, ..ProptestConfig::default() })]

    /// Planes on the same grid as the solids, so they often contain faces, edges and corners.
    #[test]
    fn combined_solids_are_cut_in_two(solids in prop::collection::vec(placed(), 1..5), way in 0usize..6, at in -4i8..5) {
        let m = boolean(Op::Union, &TriMesh::new(), &solids.iter().map(Placed::mesh).collect::<Vec<_>>()).unwrap();
        let n = [v3(1., 0., 0.), v3(0., 1., 0.), Vec3::Z, v3(1., 1., 0.), v3(0., 1., -1.), v3(1., 2., 2.)][way];
        let k = crooked();
        let o = k.apply(Vec3::ZERO);
        for (m, p) in [
            (m.clone(), Plane::new(n * (0.5 * f64::from(at) / n.dot(n)), n)),
            (m.transformed(&k).unwrap(), Plane::new(k.apply(n * (0.5 * f64::from(at) / n.dot(n))), k.apply(n) - o)),
        ] {
            let q = Plane::new(p.origin, -p.normal);
            let (a, b) = (cut_by_plane(&m, &p).unwrap(), cut_by_plane(&m, &q).unwrap());
            prop_assert!(a.check().is_closed() && b.check().is_closed());
            prop_assert!((a.volume() + b.volume() - m.volume()).abs() < 1e-8 * m.volume(), "{} + {} of {}", a.volume(), b.volume(), m.volume());
            // The cut faces, less what was surface before, are the sections.
            let area = |p: &Plane| section(&m, p).unwrap().iter().map(|s| s.outline.area()).sum::<f64>();
            let new = a.area() + b.area() - m.area();
            let both = area(&p) + area(&q);
            prop_assert!(new <= both + 1e-6 * m.area() && new >= -1e-6 * m.area(), "{new} of {both}");
        }
    }
}
