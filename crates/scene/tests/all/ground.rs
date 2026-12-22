//! Where the ground plane is left out.

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Drawing, Model3d, Shape3d, StairKind, WallSide};
use bidcad_geom::{Mat4, Vec2, point_in_polygon, shoelace};
use bidcad_scene::{BuildOptions, Scene, build, ground};

use crate::help::*;

/// A drawing in metres with the ground at -0.15.
fn site() -> Drawing {
    let mut d = metres();
    d.scene3d.ground_level = -0.15;
    d
}

fn thing(category: Category3d, shape: Shape3d, placement: Mat4) -> Model3d {
    Model3d { placement, ..Model3d::new("Thing", category, shape) }
}

fn slab(p: &[(f64, f64)], thickness: f64) -> Shape3d {
    Shape3d::Slab { profile: profile(p), thickness }
}

fn made(d: &Drawing) -> Scene {
    let s = build(d, &BuildOptions::default());
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    s
}

fn open(s: &Scene, x: f64, y: f64) -> bool {
    s.ground_openings.iter().any(|o| point_in_polygon(o, Vec2::new(x, y)))
}

fn total(s: &Scene) -> f64 {
    s.ground_openings.iter().map(|o| shoelace(o)).sum()
}

const SQUARE: [(f64, f64); 4] = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];

#[test]
fn a_pool_opens_the_ground_over_its_water_and_not_beyond_its_edge() {
    for (z, turn) in [(-0.12, 0.0f64), (-0.15, 0.6), (0.0, 2.0)] {
        let mut d = site();
        let params = BTreeMap::from([("w".to_string(), 6.0), ("d".to_string(), 3.0)]);
        let (s, c) = turn.sin_cos();
        let mut m = at(20.0, -7.0, z);
        (m.m[0][0], m.m[0][1], m.m[1][0], m.m[1][1]) = (c, -s, s, c);
        put(&mut d, thing(Category3d::Site, Shape3d::Component { id: "pool".into(), params }, m));
        let r = made(&d);
        assert_eq!(r.ground_openings.len(), 1, "z {z}");
        let to = |x: f64, y: f64| (20.0 + c * x - s * y, -7.0 + s * x + c * y);
        // Everywhere the water can be seen, up to the coping, and nowhere outside the coping.
        for (x, y, inside) in [(0.0, 1.5, true), (-2.6, 0.4, true), (2.6, 2.6, true), (0.0, -0.05, false), (3.05, 1.5, false), (0.0, 3.05, false)] {
            let p = to(x, y);
            assert_eq!(open(&r, p.0, p.1), inside, "z {z} at {x}, {y}");
        }
        assert!((5.4 * 2.4 - 0.4..=6.0 * 3.0).contains(&total(&r)), "{}", total(&r));
    }
}

#[test]
fn a_light_well_a_sunken_terrace_and_a_basement_are_open() {
    // A light well: a box hollowed from above.
    let hollow = |b: f64| Shape3d::Boolean {
        op: bidcad_doc::BoolOp::Subtract,
        base: Box::new(bidcad_doc::Placed3d { shape: Shape3d::Box { size: v(2.0, 1.2, 2.0) }, placement: Mat4::IDENTITY }),
        tools: vec![bidcad_doc::Placed3d { shape: Shape3d::Box { size: v(1.6, 0.8, 3.0) }, placement: at(0.2, 0.2, b) }],
    };
    let mut d = site();
    put(&mut d, thing(Category3d::Foundation, hollow(0.2), at(0.0, 0.0, -1.9)));
    let s = made(&d);
    assert_eq!(s.ground_openings.len(), 1);
    assert!((total(&s) - 1.6 * 0.8).abs() < 1e-6);
    // The same ring without a bottom is a fence around the lawn.
    let mut d = site();
    put(&mut d, thing(Category3d::Site, hollow(-0.5), at(0.0, 0.0, -1.9)));
    assert!(made(&d).ground_openings.is_empty());

    // A terrace one step down, and one that lies on the ground.
    for (z, n) in [(-0.45, 1), (-0.15, 0), (-0.02, 0)] {
        let mut d = site();
        put(&mut d, thing(Category3d::Site, slab(&SQUARE, 0.1), at(5.0, 5.0, z)));
        let s = made(&d);
        assert_eq!(s.ground_openings.len(), n, "top at {z}");
        assert!((total(&s) - 12.0 * n as f64).abs() < 1e-6);
    }

    // A basement: its floor, and walls that stand on it.
    let mut d = site();
    put(&mut d, thing(Category3d::Floor, slab(&SQUARE, 0.25), at(0.0, 0.0, -2.7)));
    let wall = Shape3d::Wall { path: line(&SQUARE), closed: true, thickness: 0.3, height: 2.7, side: WallSide::Center, openings: Vec::new() };
    put(&mut d, thing(Category3d::Wall, wall, at(0.0, 0.0, -2.7)));
    let s = made(&d);
    assert!(open(&s, 2.0, 1.5) && !open(&s, 4.1, 1.5));

    // Outside stairs down to it: the ground does not cover the lower steps.
    let stair = Shape3d::Stair { kind: StairKind::Straight, width: 1.0, height: 2.7, run: 4.0, steps: 15, railing: false };
    put(&mut d, thing(Category3d::Stair, stair, at(4.5, -2.0, -2.7)));
    let s = made(&d);
    let mid = Vec2::new(4.5, -1.5);
    let near = [-0.4, 0.0, 0.4].into_iter().filter(|x| open(&s, mid.x + x, mid.y)).count();
    assert!(near >= 1, "{:?}", s.ground_openings);
}

#[test]
fn what_is_buried_stays_buried() {
    let mut d = site();
    // Footings, a foundation slab wider than the house, a tank, a column and the floor above.
    put(&mut d, thing(Category3d::Foundation, slab(&[(-1.0, -1.0), (5.0, -1.0), (5.0, 4.0), (-1.0, 4.0)], 0.4), at(0.0, 0.0, -0.4)));
    put(&mut d, thing(Category3d::Site, Shape3d::Cylinder { radius: 1.0, top_radius: 1.0, height: 2.0 }, at(9.0, 0.0, -3.0)));
    put(&mut d, thing(Category3d::Structure, Shape3d::Box { size: v(0.3, 0.3, 4.0) }, at(1.0, 1.0, -1.0)));
    put(&mut d, thing(Category3d::Floor, slab(&SQUARE, 0.25), at(0.0, 0.0, 0.0)));
    assert!(made(&d).ground_openings.is_empty());
    // Without ground there is nothing to open.
    put(&mut d, thing(Category3d::Floor, slab(&SQUARE, 0.25), at(0.0, 0.0, -2.0)));
    assert_eq!(made(&d).ground_openings.len(), 1);
    d.scene3d.ground = false;
    assert!(made(&d).ground_openings.is_empty());
}

#[test]
fn openings_that_overlap_become_one_and_are_cut_out_of_the_plate() {
    let mut d = site();
    put(&mut d, thing(Category3d::Site, slab(&SQUARE, 0.1), at(0.0, 0.0, -1.0)));
    put(&mut d, thing(Category3d::Site, slab(&SQUARE, 0.1), at(2.0, 1.0, -1.2)));
    put(&mut d, thing(Category3d::Site, slab(&SQUARE, 0.1), at(20.0, 1.0, -1.2)));
    let s = made(&d);
    assert_eq!(s.ground_openings.len(), 2);
    let area = 12.0 * 3.0 - 2.0 * 2.0;
    assert!((total(&s) - area).abs() < 1e-6, "{}", total(&s));
    assert!(s.ground_openings.iter().all(|o| shoelace(o) > 0.0), "counter-clockwise");

    let (points, tris) = ground::plate(&s.ground_openings, Vec2::new(-50.0, -50.0), Vec2::new(50.0, 50.0));
    let mut sum = 0.0;
    for t in &tris {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let twice = (b - a).cross(c - a);
        assert!(twice > 0.0, "faces up");
        sum += twice / 2.0;
        assert!(!open(&s, (a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0));
    }
    assert!((sum - (10_000.0 - area)).abs() < 1e-6);
}

#[test]
fn hostile_openings_do_no_harm() {
    let nan = vec![Vec2::new(f64::NAN, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)];
    let cross = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)];
    for o in [vec![], vec![vec![]], vec![nan.clone()], vec![cross], vec![vec![Vec2::ZERO; 9]], vec![nan; 3]] {
        let (points, tris) = ground::plate(&o, Vec2::new(-9.0, -9.0), Vec2::new(9.0, 9.0));
        assert!(!tris.is_empty() && tris.iter().flatten().all(|i| (*i as usize) < points.len()));
    }
    let mut d = site();
    d.scene3d.ground_level = f64::NAN;
    put(&mut d, thing(Category3d::Site, slab(&SQUARE, 0.1), at(0.0, 0.0, -1.0)));
    assert_eq!(made(&d).ground_openings.len(), 1);
    assert_eq!(ground::material(&Scene::default()).name, "grass");
}

fn v(x: f64, y: f64, z: f64) -> bidcad_geom::Vec3 {
    bidcad_geom::Vec3::new(x, y, z)
}
