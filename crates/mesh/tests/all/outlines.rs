use bidcad_geom::{Mat3, PolyVertex, Vec2};
use bidcad_mesh::Outline;

use crate::{near, v2};

fn poly(p: &[(f64, f64)]) -> Vec<Vec2> {
    p.iter().map(|(x, y)| v2(*x, *y)).collect()
}

fn tri_area(o: &Outline) -> f64 {
    let (p, t) = o.triangulate().unwrap();
    t.iter().map(|t| (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]) / 2.0).inspect(|a| assert!(*a > 0.0)).sum()
}

#[test]
fn dirty_outlines_are_cleaned() {
    let want = Outline::polygon(&poly(&[(0., 0.), (4., 0.), (4., 3.), (0., 3.)])).unwrap();
    assert_eq!(want.area(), 12.0);
    for dirty in [
        // Clockwise.
        poly(&[(0., 3.), (4., 3.), (4., 0.), (0., 0.)]),
        // Closing point and duplicates.
        poly(&[(0., 0.), (0., 0.), (4., 0.), (4., 1e-12), (4., 3.), (0., 3.), (0., 0.)]),
        // Points in line.
        poly(&[(0., 0.), (1., 0.), (2., 0.), (4., 0.), (4., 1.), (4., 3.), (0., 3.)]),
        // A spike outwards, one inwards, one along a side.
        poly(&[(0., 0.), (4., 0.), (4., 1.), (9., 1.), (4., 1.), (4., 3.), (0., 3.)]),
        poly(&[(0., 0.), (4., 0.), (4., 1.), (2., 1.), (4., 1.), (4., 3.), (0., 3.)]),
        poly(&[(0., 0.), (4., 0.), (4., 5.), (4., 3.), (0., 3.)]),
    ] {
        let o = Outline::polygon(&dirty).unwrap();
        assert_eq!(o.outer().len(), 4, "{:?}", o.outer());
        near(o.area(), 12.0, 1e-12);
        near(tri_area(&o), 12.0, 1e-12);
    }
}

#[test]
fn a_keyhole_becomes_a_hole() {
    // The classic way to draw a hole with a single polyline: a cut there and back.
    let o = Outline::polygon(&poly(&[
        (0., 0.),
        (10., 0.),
        (10., 10.),
        (0., 10.),
        (0., 5.),
        (3., 5.),
        (3., 7.),
        (6., 7.),
        (6., 3.),
        (3., 3.),
        (3., 5.),
        (0., 5.),
    ]))
    .unwrap();
    assert_eq!(o.holes().len(), 1);
    assert_eq!(o.area(), 88.0);
    assert_eq!(tri_area(&o), 88.0);
}

#[test]
fn boundaries_that_touch_are_kept_apart() {
    // The outline touches itself in a point.
    let o = Outline::polygon(&poly(&[(0., 0.), (2., 0.), (2., 2.), (4., 2.), (4., 4.), (2., 4.), (2., 2.), (0., 2.)])).unwrap();
    assert_eq!(o.area(), 8.0);
    assert_eq!(tri_area(&o), 8.0);
    // A corner touching a side from inside.
    let o = Outline::polygon(&poly(&[(0., 0.), (6., 0.), (6., 4.), (4., 4.), (3., 0.), (2., 4.), (0., 4.)])).unwrap();
    near(tri_area(&o), 20.0, 1e-12);
    // A hole flush with the border makes a notch.
    let o = Outline::from_loops(&poly(&[(0., 0.), (6., 0.), (6., 4.), (0., 4.)]), &[poly(&[(2., 0.), (3., 0.), (3., 2.), (2., 2.)])]).unwrap();
    assert!(o.holes().is_empty());
    assert_eq!(o.area(), 22.0);
    // Holes that overlap become one.
    let o = Outline::from_loops(
        &poly(&[(0., 0.), (9., 0.), (9., 9.), (0., 9.)]),
        &[poly(&[(1., 1.), (4., 1.), (4., 4.), (1., 4.)]), poly(&[(3., 3.), (6., 3.), (6., 6.), (3., 6.)])],
    )
    .unwrap();
    assert_eq!(o.holes().len(), 1);
    assert_eq!(o.area(), 81.0 - 17.0);
}

#[test]
fn bad_outlines_are_explained() {
    let error = |outer: &[(f64, f64)], holes: &[&[(f64, f64)]]| {
        Outline::from_loops(&poly(outer), &holes.iter().map(|h| poly(h)).collect::<Vec<_>>()).unwrap_err().to_string()
    };
    let square = [(0., 0.), (4., 0.), (4., 4.), (0., 4.)];
    assert_eq!(error(&[(0., 0.), (4., 4.), (4., 0.), (0., 4.)], &[]), "the outline crosses itself near (2, 2)");
    assert!(error(&square, &[&[(3., 1.), (6., 1.), (6., 2.), (3., 2.)]]).starts_with("a hole crosses the outline near (4, "));
    assert!(error(&square, &[&[(7., 1.), (8., 1.), (8., 2.)]]).starts_with("a hole lies outside the outline"));
    assert_eq!(error(&[(0., 0.), (4., 0.), (2., 0.)], &[]), "the outline does not enclose an area");
    assert_eq!(error(&[], &[]), "the outline does not enclose an area");
    assert_eq!(error(&[(1., 1.), (1., 1.)], &[]), "the outline does not enclose an area");
}

#[test]
fn arcs_follow_the_tolerance() {
    let circle = [PolyVertex::with_bulge(v2(-3., 0.), 1.0), PolyVertex::with_bulge(v2(3., 0.), 1.0)];
    for tol in [0.5, 0.01, 1e-4] {
        let o = Outline::new(&circle, &[], tol).unwrap();
        let short = std::f64::consts::PI * 9.0 - o.area();
        assert!(short > 0.0 && short < tol * 6.0 * std::f64::consts::PI);
        assert!(o.outer().iter().all(|p| (p.len() - 3.0).abs() < 1e-12));
    }
    // A rounded rectangle has its exact straight sides.
    let b = (std::f64::consts::PI / 8.0).tan();
    let v = |x: f64, y: f64, b: f64| PolyVertex::with_bulge(v2(x, y), b);
    let o = Outline::new(
        &[v(1., 0., 0.), v(9., 0., b), v(10., 1., 0.), v(10., 4., b), v(9., 5., 0.), v(1., 5., b), v(0., 4., 0.), v(0., 1., b)],
        &[],
        1e-5,
    )
    .unwrap();
    near(o.area(), 50.0 - 4.0 + std::f64::consts::PI, 1e-5);
    assert_eq!(o.bounds(), (v2(0., 0.), v2(10., 5.)));
}

#[test]
fn offsets_both_ways() {
    let o = Outline::rectangle(v2(0., 0.), v2(10., 6.)).unwrap();
    let grown = o.offset(1.5).unwrap();
    assert_eq!(grown.len(), 1);
    assert_eq!(grown[0].bounds(), (v2(-1.5, -1.5), v2(11.5, 7.5)));
    assert_eq!(grown[0].area(), 13.0 * 9.0);
    assert_eq!(o.offset(-1.0).unwrap()[0].area(), 32.0);
    assert!(o.offset(-3.0).unwrap().is_empty());
    assert!(o.offset(-5.0).unwrap().is_empty());
    // A reentrant corner, and a hole that closes when the region grows.
    let u = Outline::from_loops(
        &poly(&[(0., 0.), (20., 0.), (20., 20.), (12., 20.), (12., 12.), (8., 12.), (8., 20.), (0., 20.)]),
        &[poly(&[(4., 4.), (6., 4.), (6., 6.), (4., 6.)])],
    )
    .unwrap();
    let g = u.offset(1.0).unwrap();
    assert_eq!(g.len(), 1);
    assert!(g[0].holes().is_empty());
    assert_eq!(g[0].area(), 22.0 * 22.0 - 2.0 * 8.0);
    // The slot of the U closes and leaves no trace.
    let g = u.offset(2.0).unwrap();
    assert_eq!(g[0].area(), 24.0 * 24.0);
    // Shrinking a dumbbell gives two pieces.
    let d = Outline::polygon(&poly(&[
        (0., 0.),
        (4., 0.),
        (4., 1.),
        (8., 1.),
        (8., 0.),
        (12., 0.),
        (12., 4.),
        (8., 4.),
        (8., 2.),
        (4., 2.),
        (4., 4.),
        (0., 4.),
    ]))
    .unwrap();
    let s = d.offset(-0.75).unwrap();
    assert_eq!(s.len(), 2);
    near(s.iter().map(Outline::area).sum(), 2.0 * 2.5 * 2.5, 1e-12);
}

#[test]
fn random_offsets_stay_at_their_distance() {
    // Star shapes with a fixed generator: every vertex of the offset is at the distance from the
    // nearest side's line, and nothing of it is closer to the outline.
    let mut state = 0x1234_5678_9abc_def1u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    for round in 0..300 {
        let n = 5 + (next() * 30.0) as usize;
        let p: Vec<Vec2> =
            (0..n).map(|i| Vec2::polar(Vec2::ZERO, 3.0 + 7.0 * next(), std::f64::consts::TAU * (i as f64 + 0.8 * next()) / n as f64)).collect();
        let o = Outline::polygon(&p).unwrap();
        for d in [0.2, 0.7, 1.5] {
            let inner = o.offset(-d).unwrap_or_else(|e| panic!("round {round}, {d}: {e}"));
            for i in &inner {
                near(tri_area(i), i.area(), 1e-9);
                for q in i.outer() {
                    let l = o.outer();
                    let gap = (0..l.len()).map(|k| bidcad_geom::Line::new(l[k], l[(k + 1) % l.len()]).dist(*q)).fold(f64::INFINITY, f64::min);
                    assert!(gap > d - 1e-6, "round {round}: {gap} < {d}");
                }
            }
            let outer = o.offset(d).unwrap_or_else(|e| panic!("round {round}, {d}: {e}"));
            assert_eq!(outer.len(), 1);
            assert!(outer[0].area() > o.area());
            assert!(o.outer().iter().all(|q| outer[0].contains(*q)));
        }
        let roof = bidcad_mesh::extrude_to_ridge(&o, 0.6).unwrap_or_else(|e| panic!("round {round}: {e}"));
        assert!(roof.check().is_closed());
    }
}

#[test]
fn thousands_of_points() {
    // A gear with 4000 points and 100 round holes.
    let outer: Vec<Vec2> =
        (0..4000).map(|i| Vec2::polar(Vec2::ZERO, if i % 4 < 2 { 100.0 } else { 104.0 }, std::f64::consts::TAU * f64::from(i) / 4000.0)).collect();
    let holes: Vec<Vec<Vec2>> = (0..100)
        .map(|i| Outline::circle(v2(f64::from(i % 10) * 12.0 - 54.0, f64::from(i / 10) * 12.0 - 54.0), 4.0, 1e-3).unwrap().outer().to_vec())
        .collect();
    let o = Outline::from_loops(&outer, &holes).unwrap();
    assert_eq!(o.holes().len(), 100);
    near(tri_area(&o), o.area(), 1e-12);
    let c = o.centroid();
    assert!(c.len() < 1e-1);
    assert!(o.contains(v2(0., 0.)) && !o.contains(v2(-54., -54.)));
}

#[test]
fn moved_and_mirrored() {
    let o = Outline::from_loops(&poly(&[(0., 0.), (6., 0.), (6., 4.), (0., 4.)]), &[poly(&[(1., 1.), (2., 1.), (2., 2.)])]).unwrap();
    let m = o.transformed(&Mat3::mirror(v2(0., 0.), v2(0., 1.))).unwrap();
    assert_eq!(m.area(), o.area());
    assert_eq!(m.bounds(), (v2(-6., 0.), v2(0., 4.)));
    assert!(bidcad_geom::shoelace(m.outer()) > 0.0);
}
