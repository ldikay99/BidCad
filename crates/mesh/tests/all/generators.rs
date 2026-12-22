use std::f64::consts::{FRAC_PI_2, PI, TAU};

use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_mesh::*;

use crate::{closed, near, shift, solid, turn, v2, v3};

#[test]
fn box_wedge_and_their_exact_volumes() {
    let b = cuboid(v3(2.0, 3.0, 4.0)).unwrap();
    solid(&b);
    assert_eq!(b.tris.len(), 12);
    assert_eq!(b.volume(), 24.0);
    assert_eq!(b.area(), 52.0);
    assert_eq!(b.centroid(), Some(v3(1.0, 1.5, 2.0)));
    assert_eq!(b.bounds(), Some((Vec3::ZERO, v3(2.0, 3.0, 4.0))));

    let w = wedge(v3(2.0, 3.0, 4.0)).unwrap();
    solid(&w);
    assert_eq!(w.volume(), 12.0);
    // Full height at x = 0.
    let c = w.centroid().unwrap();
    assert!((c - v3(2.0 / 3.0, 1.5, 4.0 / 3.0)).len() < 1e-12);
}

#[test]
fn round_primitives_approach_their_volume() {
    // The volume of an inscribed shape is short by no more than the surface times the tolerance.
    let tol = 1e-3;
    let check = |m: TriMesh, volume: f64| {
        solid(&m);
        assert!(m.volume() <= volume * (1.0 + 1e-12) && m.volume() > volume - m.area() * tol * 1.5, "{} of {volume}", m.volume());
    };
    check(cylinder(5.0, 5.0, 10.0, tol).unwrap(), PI * 250.0);
    check(cylinder(5.0, 0.0, 9.0, tol).unwrap(), PI * 75.0);
    check(cylinder(0.0, 5.0, 9.0, tol).unwrap(), PI * 75.0);
    check(cylinder(5.0, 2.0, 9.0, tol).unwrap(), PI * 3.0 * (25.0 + 10.0 + 4.0));
    check(sphere(3.0, tol).unwrap(), 4.0 / 3.0 * PI * 27.0);
    check(torus(10.0, 2.0, tol).unwrap(), TAU * 10.0 * PI * 4.0);
}

#[test]
fn round_primitives_reach_their_full_size() {
    for (m, lo, hi) in [
        (cylinder(5.0, 5.0, 2.0, 0.5).unwrap(), v3(-5.0, -5.0, 0.0), v3(5.0, 5.0, 2.0)),
        (sphere(5.0, 0.5).unwrap(), v3(-5.0, -5.0, -5.0), v3(5.0, 5.0, 5.0)),
        (torus(5.0, 1.0, 0.5).unwrap(), v3(-6.0, -6.0, -1.0), v3(6.0, 6.0, 1.0)),
    ] {
        assert_eq!(m.bounds(), Some((lo, hi)));
    }
}

#[test]
fn circles_get_a_sane_number_of_pieces() {
    assert_eq!(circle_segments(1.0, 100.0), 16);
    assert_eq!(circle_segments(1e9, 1e-9), 1024);
    for r in [3.0, 250.0, 4000.0] {
        for tol in [0.1, 1.0, 2.5] {
            let n = circle_segments(r, tol);
            assert_eq!(n % 4, 0);
            assert!(n == 1024 || r * (1.0 - (PI / f64::from(n)).cos()) <= tol * (1.0 + 1e-9));
        }
    }
}

#[test]
fn pyramids_stand_on_a_side_facing_the_viewer() {
    let half = 3.0;
    let p = pyramid(4, half * 2f64.sqrt(), 0.0, 5.0).unwrap();
    solid(&p);
    near(p.volume(), 36.0 * 5.0 / 3.0, 1e-12);
    let (lo, hi) = p.bounds().unwrap();
    assert!((lo - v3(-half, -half, 0.0)).len() < 1e-12 && (hi - v3(half, half, 5.0)).len() < 1e-12);

    let hexagon = 6.0 * 0.5 * 4.0 * (TAU / 6.0).sin();
    let prism = pyramid(6, 2.0, 2.0, 3.0).unwrap();
    solid(&prism);
    near(prism.volume(), hexagon * 3.0, 1e-12);
    // A frustum is the pyramid without its tip.
    let f = pyramid(6, 2.0, 1.0, 3.0).unwrap();
    solid(&f);
    near(f.volume(), 3.0 / 3.0 * hexagon * (1.0 + 0.25 + 0.5), 1e-12);
}

fn ell() -> Outline {
    Outline::polygon(&[v2(0., 0.), v2(6., 0.), v2(6., 2.), v2(2., 2.), v2(2., 5.), v2(0., 5.)]).unwrap()
}

fn plate_with_hole() -> Outline {
    Outline::from_loops(&[v2(0., 0.), v2(10., 0.), v2(10., 8.), v2(0., 8.)], &[vec![v2(3., 3.), v2(6., 3.), v2(6., 5.), v2(3., 5.)]]).unwrap()
}

#[test]
fn straight_extrusions() {
    for (o, area) in [(ell(), 18.0), (plate_with_hole(), 74.0)] {
        let m = extrude(&o, 3.0, 0.0).unwrap();
        solid(&m);
        near(m.volume(), area * 3.0, 1e-12);
        let down = extrude(&o, -3.0, 0.0).unwrap();
        solid(&down);
        near(down.volume(), area * 3.0, 1e-12);
        assert_eq!(down.bounds().unwrap().0.z, -3.0);
    }
}

#[test]
fn an_arc_wall_from_bulges() {
    // A half ring: outer radius 5, inner 4.
    let v = |x: f64, y: f64, b: f64| PolyVertex::with_bulge(v2(x, y), b);
    let o = Outline::new(&[v(5., 0., 1.), v(-5., 0., 0.), v(-4., 0., -1.), v(4., 0., 0.)], &[], 1e-4).unwrap();
    let m = extrude(&o, 2.0, 0.0).unwrap();
    solid(&m);
    near(m.volume(), PI * 9.0, 1e-4);
}

#[test]
fn tapered_square_is_a_frustum() {
    let o = Outline::rectangle(v2(-2.0, -2.0), v2(2.0, 2.0)).unwrap();
    let m = extrude(&o, 3.0, (1.0f64 / 3.0).atan()).unwrap();
    solid(&m);
    near(m.volume(), 3.0 / 3.0 * (16.0 + 4.0 + 8.0), 1e-12);
    // Outwards.
    let m = extrude(&o, 3.0, -(1.0f64 / 3.0).atan()).unwrap();
    solid(&m);
    near(m.volume(), 16.0 + 36.0 + 24.0, 1e-12);
    assert_eq!(m.bounds().unwrap().1.z, 3.0);
}

#[test]
fn an_exact_taper_ends_in_an_apex_or_ridge() {
    let square = Outline::rectangle(v2(-2.0, -2.0), v2(2.0, 2.0)).unwrap();
    let m = extrude(&square, 2.0, PI / 4.0).unwrap();
    solid(&m);
    assert_eq!(m.points.len(), 5);
    near(m.volume(), 32.0 / 3.0, 1e-12);

    let long = Outline::rectangle(v2(0.0, 0.0), v2(10.0, 4.0)).unwrap();
    let m = extrude(&long, 2.0, PI / 4.0).unwrap();
    solid(&m);
    assert_eq!(m.points.len(), 6);
    near(m.volume(), 4.0 * 6.0 + 32.0 / 3.0, 1e-12);

    // A circle becomes a cone.
    let c = Outline::circle(v2(1.0, 1.0), 3.0, 1e-3).unwrap();
    let n = c.outer().len() as f64;
    let inradius = 3.0 * (PI / n).cos();
    let m = extrude(&c, inradius, PI / 4.0).unwrap();
    solid(&m);
    assert_eq!(m.points.len(), c.outer().len() + 1);
    near(m.volume(), c.area() * inradius / 3.0, 1e-9);

    // A little higher would have to be cut off at its own tip.
    let e = extrude(&square, 2.5, PI / 4.0).unwrap_err();
    assert!(e.to_string().contains("closes at a height of 2.000000"), "{e}");
}

#[test]
fn a_tapered_ell_follows_its_offset() {
    // Volume between sections, by Simpson's rule on the exact (quadratic) section areas.
    let o = ell();
    let area = |d: f64| if d == 0.0 { o.area() } else { o.offset(-d).unwrap().iter().map(Outline::area).sum() };
    let m = extrude(&o, 1.6, (0.5f64).atan()).unwrap();
    solid(&m);
    near(m.volume(), 1.6 / 6.0 * (area(0.0) + 4.0 * area(0.4) + area(0.8)), 1e-9);
    // Beyond the point where both arms have become ridges.
    let roof = extrude_to_ridge(&o, PI / 4.0).unwrap();
    solid(&roof);
    near(roof.bounds().unwrap().1.z, 1.0, 1e-12);
}

#[test]
fn parts_of_an_outline_may_close_before_the_top() {
    // Two rooms joined by a narrow corridor: the corridor ends in a ridge, the rooms go on.
    let p = [(0., 0.), (4., 0.), (4., 1.), (8., 1.), (8., 0.), (12., 0.), (12., 4.), (8., 4.), (8., 2.), (4., 2.), (4., 4.), (0., 4.)];
    let o = Outline::polygon(&p.map(|(x, y)| v2(x, y))).unwrap();
    let m = extrude(&o, 1.0, PI / 4.0).unwrap();
    solid(&m);
    let roof = extrude_to_ridge(&o, PI / 4.0).unwrap();
    closed(&roof);
    near(roof.bounds().unwrap().1.z, 2.0, 1e-12);
    // Holes get wider as the solid gets thinner.
    let m = extrude(&plate_with_hole(), 1.0, PI / 4.0).unwrap();
    solid(&m);
    let sections = |d: f64| (10.0 - 2.0 * d) * (8.0 - 2.0 * d) - (3.0 + 2.0 * d) * (2.0 + 2.0 * d);
    near(m.volume(), (sections(0.0) + 4.0 * sections(0.5) + sections(1.0)) / 6.0, 1e-12);
}

#[test]
fn hip_roof_volume() {
    let o = Outline::rectangle(v2(0.0, 0.0), v2(12.0, 8.0)).unwrap();
    let slope = 30f64.to_radians();
    let m = extrude_to_ridge(&o, slope).unwrap();
    solid(&m);
    let h = 4.0 * slope.tan();
    near(m.volume(), 4.0 * 8.0 * h / 2.0 + 64.0 * h / 3.0, 1e-12);
    near(m.bounds().unwrap().1.z, h, 1e-12);
}

#[test]
fn revolutions_follow_pappus() {
    let o = Outline::rectangle(v2(3.0, 0.0), v2(5.0, 4.0)).unwrap();
    let tol = 1e-4;
    let full = revolve(&o, TAU, tol).unwrap();
    solid(&full);
    near(full.volume(), TAU * 4.0 * 8.0, 1e-4);
    for angle in [0.3, FRAC_PI_2, PI, 5.0, -FRAC_PI_2] {
        let m = revolve(&o, angle, tol).unwrap();
        solid(&m);
        near(m.volume(), f64::abs(angle) * 4.0 * 8.0, 1e-4);
    }
    // A quarter turn to the left ends at +Y.
    let quarter = revolve(&o, FRAC_PI_2, tol).unwrap();
    let (lo, hi) = quarter.bounds().unwrap();
    assert!((lo - Vec3::ZERO).len() < 1e-12 && (hi - v3(5.0, 5.0, 4.0)).len() < 1e-9);
}

#[test]
fn revolutions_that_touch_the_axis_have_no_flat_triangles() {
    // A cylinder, a cone and a sphere made by turning.
    let tol = 1e-3;
    let sheet = Outline::rectangle(v2(0.0, 0.0), v2(2.0, 3.0)).unwrap();
    let m = revolve(&sheet, TAU, tol).unwrap();
    solid(&m);
    near(m.volume(), PI * 12.0, 1e-3);
    let cone = Outline::polygon(&[v2(0., 0.), v2(2., 0.), v2(0., 3.)]).unwrap();
    let m = revolve(&cone, TAU, tol).unwrap();
    solid(&m);
    near(m.volume(), PI * 4.0, 1e-3);
    let ball = Outline::new(&[PolyVertex::with_bulge(v2(0., -2.), 1.0), PolyVertex::new(v2(0., 2.))], &[], tol).unwrap();
    for angle in [TAU, 1.0, PI] {
        let m = revolve(&ball, angle, tol).unwrap();
        solid(&m);
        near(m.volume(), angle / TAU * 4.0 / 3.0 * PI * 8.0, 2e-3);
    }
    let e = revolve(&Outline::rectangle(v2(-1.0, 0.0), v2(2.0, 3.0)).unwrap(), TAU, tol).unwrap_err();
    assert!(e.to_string().contains("positive side of the axis"));
}

#[test]
fn mitred_sweeps_have_the_volume_of_their_path() {
    // For a profile centred on the path, volume = area x length, whatever the corners.
    let path = SweepPath::new([v3(0., 0., 0.), v3(10., 0., 0.), v3(10., 8., 0.), v3(10., 8., 6.), v3(4., 2., 9.)]);
    let length = 10.0 + 8.0 + 6.0 + (36.0f64 + 36.0 + 9.0).sqrt();
    let d = duct(&path, 0.8, 0.4, 0.01).unwrap();
    solid(&d);
    near(d.volume(), 0.32 * length, 1e-12);
    assert_eq!(d.tris.len(), 4 * 4 * 2 + 4);
    let t = tube(&path, 0.5, 1e-3).unwrap();
    solid(&t);
    near(t.volume(), PI * 0.25 * length, 4e-3);
    // A hollow profile: a pipe with a wall.
    let ring = Outline::from_loops(
        Outline::circle(Vec2::ZERO, 0.5, 1e-3).unwrap().outer(),
        &[Outline::circle(Vec2::ZERO, 0.4, 1e-3).unwrap().outer().to_vec()],
    )
    .unwrap();
    let p = sweep(&ring, &path, 1e-3).unwrap();
    solid(&p);
    near(p.volume(), ring.area() * length, 1e-12);
}

#[test]
fn a_duct_starts_with_its_height_up() {
    let d = duct(&SweepPath::new([v3(0., 0., 0.), v3(5., 0., 0.)]), 0.8, 0.4, 0.01).unwrap();
    let (lo, hi) = d.bounds().unwrap();
    assert!((lo - v3(0., -0.4, -0.2)).len() < 1e-12 && (hi - v3(5., 0.4, 0.2)).len() < 1e-12);
    // A profile to the right of the path in its own x is on the left of a walker.
    let o = Outline::rectangle(v2(1.0, 0.0), v2(2.0, 0.5)).unwrap();
    let m = sweep(&o, &SweepPath::new([v3(0., 0., 0.), v3(5., 0., 0.)]), 0.01).unwrap();
    assert_eq!(m.bounds(), Some((v3(0., 1., 0.), v3(5., 2., 0.5))));
}

#[test]
fn rounded_corners_and_closed_paths() {
    let square = [v3(0., 0., 1.), v3(10., 0., 1.), v3(10., 10., 1.), v3(0., 10., 1.)];
    let sharp = tube(&SweepPath::new(square).closed(), 0.5, 1e-3).unwrap();
    solid(&sharp);
    near(sharp.volume(), PI * 0.25 * 40.0, 4e-3);
    let round = tube(&SweepPath::new(square).closed().rounded(2.0), 0.5, 1e-3).unwrap();
    solid(&round);
    near(round.volume(), PI * 0.25 * (4.0 * 6.0 + TAU * 2.0), 4e-3);
    // More rounding than fits becomes as much as fits: a ring.
    let ring = tube(&SweepPath::new(square).closed().rounded(100.0), 0.5, 1e-3).unwrap();
    solid(&ring);
    near(ring.volume(), PI * 0.25 * TAU * 5.0, 4e-3);
    // An open pipe with a bend exactly as tight as the pipe.
    let tight = tube(&SweepPath::new(&square[..3]).rounded(0.5), 0.5, 1e-3).unwrap();
    assert!(tight.check().is_closed());
    // A closed path in space comes back turned; the pipe still closes.
    let loops = SweepPath::new([v3(0., 0., 0.), v3(10., 0., 3.), v3(10., 10., -2.), v3(0., 10., 6.)]).closed();
    let m = duct(&loops, 0.5, 0.3, 1e-3).unwrap();
    solid(&m);
}

#[test]
fn impossible_paths_are_explained() {
    let back = SweepPath::new([v3(0., 0., 0.), v3(10., 0., 0.), v3(3., 0., 0.)]);
    assert!(tube(&back, 0.5, 0.01).unwrap_err().to_string().contains("doubles back"));
    let tight = SweepPath::new([v3(0., 0., 0.), v3(1., 0., 0.), v3(1., 1., 0.), v3(0., 1., 0.)]);
    assert!(tube(&tight, 1.5, 0.01).unwrap_err().to_string().contains("too tightly"));
    assert!(tube(&SweepPath::new([v3(1., 1., 1.), v3(1., 1., 1.)]), 0.5, 0.01).is_err());
}

fn at(o: &Outline, m: Mat4) -> LoftSection {
    LoftSection { outline: o.clone(), placement: m }
}

#[test]
fn ruled_lofts_are_exact() {
    let base = Outline::rectangle(v2(-3.0, -2.0), v2(3.0, 2.0)).unwrap();
    let top = Outline::rectangle(v2(-1.0, -1.0), v2(1.0, 1.0)).unwrap();
    let m = loft(&[at(&base, Mat4::IDENTITY), at(&top, shift(0., 0., 5.))], true, 0.01).unwrap();
    solid(&m);
    assert_eq!(m.tris.len(), 12, "corners go to corners");
    // Prismatoid with corresponding corners: Simpson's rule is exact.
    near(m.volume(), 5.0 / 6.0 * (24.0 + 4.0 * 4.0 * 3.0 + 4.0), 1e-12);
    // Downwards gives the same solid upside down.
    let m = loft(&[at(&base, Mat4::IDENTITY), at(&top, shift(0., 0., -5.))], true, 0.01).unwrap();
    solid(&m);
    near(m.volume(), 5.0 / 6.0 * (24.0 + 48.0 + 4.0), 1e-12);
}

#[test]
fn square_to_round() {
    let base = Outline::rectangle(v2(-4.0, -2.0), v2(4.0, 2.0)).unwrap();
    let top = Outline::circle(Vec2::ZERO, 2.0, 1e-3).unwrap();
    let m = loft(&[at(&base, Mat4::IDENTITY), at(&top, shift(0., 0., 5.))], false, 1e-3).unwrap();
    solid(&m);
    assert!(m.volume() > 5.0 * top.area() && m.volume() < 5.0 * base.area());
    // Both ends keep their exact outline.
    for (z, area) in [(1e-6, base.area()), (5.0 - 1e-6, top.area())] {
        let cut: f64 = section(&m, &Plane::horizontal(z)).unwrap().iter().map(|s| s.outline.area()).sum();
        near(cut, area, 1e-5);
    }
}

#[test]
fn smooth_lofts_pass_through_every_section() {
    let c = |r: f64| Outline::circle(Vec2::ZERO, r, 1e-3).unwrap();
    let small = Outline::regular_for_test(5, 1.0);
    let s = [at(&c(2.0), Mat4::IDENTITY), at(&small, shift(0.5, 0., 3.)), at(&c(2.5), shift(0., 0., 7.)), at(&c(1.0), shift(0., 1., 9.))];
    let m = loft(&s, false, 1e-2).unwrap();
    solid(&m);
    for (o, z) in [(&small, 3.0), (&c(2.5), 7.0)] {
        let cut: f64 = section(&m, &Plane::horizontal(z)).unwrap().iter().map(|s| s.outline.area()).sum();
        near(cut, o.area(), 1e-9);
    }
    let ruled = loft(&s, true, 1e-2).unwrap();
    solid(&ruled);
    assert!(ruled.tris.len() < m.tris.len());
    // Around a corner, with sections that face each other the wrong way round.
    let bend = [
        at(&c(1.0), Mat4::IDENTITY),
        at(&c(1.0), shift(1., 0., 4.).mul(&turn(v3(0., 1., 0.), 0.8))),
        at(&c(1.0), shift(5., 0., 6.).mul(&turn(v3(0., 1., 0.), FRAC_PI_2 + PI))),
    ];
    solid(&loft(&bend, false, 1e-2).unwrap());
}

trait ForTest {
    fn regular_for_test(n: u32, r: f64) -> Outline;
}
impl ForTest for Outline {
    fn regular_for_test(n: u32, r: f64) -> Outline {
        Outline::polygon(&(0..n).map(|i| Vec2::polar(Vec2::ZERO, r, TAU * f64::from(i) / f64::from(n))).collect::<Vec<_>>()).unwrap()
    }
}
