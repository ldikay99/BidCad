//! Walking by hand: walls, corners, doors, stairs, holes, and values nobody expects.

use std::sync::Arc;

use bidcad_doc::*;
use bidcad_geom::{Vec2, Vec3};
use bidcad_scene::walk::{Floors, Leaf, Survey, doors, leaves, split};
use bidcad_scene::{BuildOptions, Scene, build};

use crate::help::*;

fn wall(d: &mut Drawing, a: (f64, f64), b: (f64, f64), openings: Vec<Opening3d>) -> Handle {
    let shape = Shape3d::Wall { path: line(&[a, b]), closed: false, thickness: 0.15, height: 2.7, side: WallSide::Center, openings };
    put(d, Model3d::new("Wall", Category3d::Wall, shape))
}

fn slab(d: &mut Drawing, outer: &[(f64, f64)], holes: Vec<Vec<(f64, f64)>>, z: f64) {
    let mut p = profile(outer);
    p.holes = holes.iter().map(|h| line(h)).collect();
    let m = Model3d { placement: at(0.0, 0.0, z), ..Model3d::new("Floor", Category3d::Floor, Shape3d::Slab { profile: p, thickness: 0.2 }) };
    put(d, m);
}

fn opening(kind: OpeningKind, offset: f64, width: f64) -> Opening3d {
    Opening3d { kind, offset, width, height: 2.1, ..Default::default() }
}

/// Two rooms of 4 x 4 with a wall between them, a table in the first, no ground.
fn rooms(between: Vec<Opening3d>) -> Drawing {
    let mut d = metres();
    d.scene3d.ground = false;
    wall(&mut d, (0.0, 0.0), (8.0, 0.0), vec![]);
    wall(&mut d, (8.0, 0.0), (8.0, 4.0), vec![]);
    wall(&mut d, (8.0, 4.0), (0.0, 4.0), vec![]);
    wall(&mut d, (0.0, 4.0), (0.0, 0.0), vec![]);
    wall(&mut d, (4.0, 0.0), (4.0, 4.0), between);
    slab(&mut d, &[(0.0, 0.0), (8.0, 0.0), (8.0, 4.0), (0.0, 4.0)], vec![], 0.0);
    d
}

fn table(d: &mut Drawing, x: f64, y: f64) {
    let m = Model3d { placement: at(x, y, 0.0), ..Model3d::new("Table", Category3d::Furniture, Shape3d::Box { size: Vec3::new(1.0, 1.0, 0.75) }) };
    put(d, m);
}

fn survey(d: &Drawing) -> (Floors, Arc<Scene>, Arc<Vec<Leaf>>) {
    let scene = Arc::new(build(d, &BuildOptions::default()));
    let list = Arc::new(leaves(d, &doors(d)));
    let mut s = Survey::new(d, Arc::clone(&scene), Arc::clone(&list), Vec2::new(1.0, 1.0)).unwrap();
    while !s.step() {}
    (s.finish().unwrap(), scene, list)
}

/// Walks `metres` towards a direction in steps of a frame.
fn go(f: &Floors, from: Vec3, dir: (f64, f64), metres: f64) -> Vec3 {
    let step = Vec2::new(dir.0, dir.1).normalized() * 0.03;
    (0..(metres / 0.03) as usize).fold(from, |p, _| f.slide(p, step))
}

fn v(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

#[test]
fn walls_stop_and_one_slides_along_them() {
    let (f, ..) = survey(&rooms(vec![]));
    let p = go(&f, v(1.0, 1.0), (1.0, 0.0), 9.0);
    assert!((3.55..3.85).contains(&p.x) && (p.y - 1.0).abs() < 0.05, "in front of the wall: {p:?}");
    // Slanting into it: along it, at the full speed of that part of the step, without a jerk.
    let mut last = v(2.0, 0.8);
    for i in 0..90 {
        let q = f.slide(last, Vec2::new(0.02, 0.02));
        assert!((q - last).len() < 0.05, "{i}: {last:?} {q:?}");
        assert!(i < 88 || (q.y - last.y - 0.02).abs() < 0.01, "{last:?} {q:?}");
        last = q;
    }
    assert!((3.5..3.85).contains(&last.x) && last.y > 2.3, "{last:?}");
    // Into a corner, whatever way: there it ends, inside.
    for a in 0..36 {
        let a = f64::from(a) * std::f64::consts::TAU / 36.0;
        let p = go(&f, v(1.5, 2.0), (a.cos(), a.sin()), 12.0);
        assert!((0.15..3.85).contains(&p.x) && (0.15..3.85).contains(&p.y) && p.z.abs() < 0.01, "{a}: {p:?}");
    }
    // A step as long as the house does not jump over a wall either.
    assert!(f.slide(v(1.0, 1.0), Vec2::new(500.0, 0.0)).x < 3.9);
}

#[test]
fn shut_doors_let_through_and_furniture_does_not() {
    use OpeningKind::*;
    for (kind, wide) in [(Door, 0.8), (Door, 0.7), (DoubleDoor, 1.4), (SlidingDoor, 0.9), (GlassSlider, 2.4), (GarageDoor, 2.4), (Hole, 0.9)] {
        let mut d = rooms(vec![opening(kind, 1.0, wide)]);
        table(&mut d, 1.5, 2.5);
        let (f, _, list) = survey(&d);
        // The pane that moves is the second one: the way is in that half.
        let y = if kind == GlassSlider { 1.0 + wide * 0.75 } else { 1.0 + wide / 2.0 };
        let p = go(&f, v(2.9, y), (1.0, 0.0), 5.0);
        assert!(p.x > 6.0, "{kind:?} {wide}: {p:?}");
        assert_eq!(list.is_empty(), kind == Hole);
        // Beside the door it is a wall.
        assert!(go(&f, v(3.0, 3.7), (1.0, 0.0), 3.0).x < 3.9);
        // The table stops, and the way goes round it.
        assert!(go(&f, v(2.0, 1.2), (0.0, 1.0), 3.0).y < 2.45);
        let way = f.way(v(2.0, 1.8), v(2.0, 3.75)).unwrap();
        assert!(way.iter().all(|p| !(1.45..2.55).contains(&p.x) || !(2.45..3.5).contains(&p.y)), "{way:?}");
        // And from room to room, never closer to anything than a person can.
        let way = f.way(v(0.6, 3.5), v(7.0, 3.5)).unwrap();
        assert!(way.iter().all(|p| f.room(*p) > 0.12) && (way.last().unwrap().x - 7.0).abs() < 0.2);
        assert!(way.windows(2).all(|w| (w[1] - w[0]).len() < 0.25));
    }
    // Without a door there is no way.
    let (f, ..) = survey(&rooms(vec![opening(Window, 1.0, 1.0)]));
    assert!(f.way(v(1.0, 1.0), v(6.0, 1.0)).is_none() && f.near(v(6.0, 1.0), 0.5, Some(v(1.0, 1.0))).is_none());
    assert!(f.near(v(6.0, 1.0), 0.5, None).is_some());
}

#[test]
fn stairs_go_up_and_down_and_nobody_falls() {
    let mut d = metres();
    d.scene3d.ground = false;
    slab(&mut d, &[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)], vec![], 0.0);
    // The upper floor has a hole for the stair.
    slab(&mut d, &[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)], vec![vec![(2.9, 0.9), (4.1, 0.9), (4.1, 4.9), (2.9, 4.9)]], 2.8);
    let stair = Shape3d::Stair { kind: StairKind::Straight, width: 1.0, run: 4.0, height: 2.8, steps: 16, railing: false };
    put(&mut d, Model3d { placement: at(3.0, 1.0, 0.0), ..Model3d::new("Stair", Category3d::Stair, stair) });
    let (f, scene, _) = survey(&d);
    let b = scene.nodes.iter().find(|n| n.category == Category3d::Stair).unwrap();
    assert!(b.handle != Handle(0));
    let up = go(&f, v(3.5, 0.4), (0.0, 1.0), 8.0);
    assert!((up.z - 2.8).abs() < 0.02 && up.y > 5.0, "{up:?}");
    let down = go(&f, up, (0.0, -1.0), 8.0);
    assert!(down.z.abs() < 0.02 && down.y < 1.0, "{down:?}");
    // The other end of the stair, by itself.
    let box2 = (Vec2::new(2.0, 0.0), Vec2::new(5.0, 6.0));
    let way = f.climb(v(1.0, 3.0), box2, |z| z > 2.7).unwrap();
    assert!((way.last().unwrap().z - 2.8).abs() < 0.02 && way.windows(2).all(|w| (w[1].z - w[0].z).abs() < 0.4));
    // Round the hole and at the edge of the floor there is nothing to fall into.
    for a in 0..48 {
        let a = f64::from(a) * std::f64::consts::TAU / 48.0;
        let p = go(&f, Vec3::new(6.0, 3.0, 2.8), (a.cos(), a.sin()), 12.0);
        assert!((p.z - 2.8).abs() < 0.02 && (0.0..8.0).contains(&p.x) && (0.0..6.0).contains(&p.y), "{a}: {p:?}");
        let p = go(&f, v(6.0, 3.0), (a.cos(), a.sin()), 12.0);
        assert!((-0.01..2.81).contains(&p.z) && (0.0..8.0).contains(&p.x) && (0.0..6.0).contains(&p.y), "{a}: {p:?}");
    }
}

#[test]
fn values_nobody_expects_do_nothing() {
    let (f, ..) = survey(&rooms(vec![]));
    let p = v(1.0, 1.0);
    for s in [f64::NAN, f64::INFINITY, 0.0] {
        assert_eq!(f.slide(p, Vec2::new(s, 0.0)), p);
    }
    let odd = [Vec3::new(f64::NAN, 0.0, 0.0), Vec3::new(1e300, -1e300, 0.0), v(-1e6, 0.0), Vec3::new(1.0, 1.0, 1e9)];
    for o in odd {
        assert!(f.under(o, 3.0).is_none() && f.way(p, o).is_none() && f.way(o, p).is_none() && f.near(o, 2.0, None).is_none());
        let q = f.slide(o, Vec2::new(1.0, 1.0));
        assert!(q == o || !o.is_finite());
        assert!(f.room(o) <= 0.0);
    }
    assert!(Survey::new(&metres(), Arc::new(Scene::default()), Arc::default(), Vec2::ZERO).is_none());
}

#[test]
fn leaves_come_out_of_their_wall_and_move_out_of_the_way() {
    use OpeningKind::*;
    for (kind, wide, n) in [(Door, 0.8, 1), (DoubleDoor, 1.6, 2), (SlidingDoor, 0.9, 1), (GlassSlider, 2.4, 1), (GarageDoor, 2.4, 1)] {
        for (hinge_end, swing_right, open) in [(false, false, 0.0), (true, false, 0.3), (false, true, 0.0), (true, true, 0.5)] {
            let mut d = metres();
            wall(&mut d, (1.0, 2.0), (5.0, 5.0), vec![Opening3d { hinge_end, swing_right, open, ..opening(kind, 1.0, wide) }]);
            let s = build(&d, &BuildOptions::default());
            let node = s.nodes.iter().find(|n| n.category == Category3d::Wall).unwrap();
            let mesh = &s.meshes[node.mesh as usize];
            let list = leaves(&d, &doors(&d));
            let made = split(node, mesh, &list).unwrap();
            assert_eq!(made.leaves.len(), n, "{kind:?}");
            let count = |m: &bidcad_scene::SceneMesh| m.indices.len();
            assert_eq!(count(&made.wall) + made.leaves.iter().map(|l| count(&l.1)).sum::<usize>(), count(mesh));
            assert!(made.wall.parts.iter().all(|p| p.name != "leaf"), "{kind:?}: all of it moves");
            assert_eq!(made.wall.edges.len() + made.leaves.iter().map(|l| l.1.edges.len()).sum::<usize>(), mesh.edges.len());
            // Open, it is where the same wall drawn open has it.
            let mut wide_open = metres();
            wall(&mut wide_open, (1.0, 2.0), (5.0, 5.0), vec![Opening3d { hinge_end, swing_right, open: 1.0, ..opening(kind, 1.0, wide) }]);
            let t = build(&wide_open, &BuildOptions::default());
            let all: Vec<Vec3> = points(&t.meshes[t.nodes.iter().find(|n| n.category == Category3d::Wall).unwrap().mesh as usize]);
            if kind == GarageDoor {
                continue;
            }
            for (i, m) in &made.leaves {
                let go = list[*i].motion(1.0);
                assert!(m.positions.len() > 20);
                for p in points(m).into_iter().map(|p| go.apply(node.transform.apply(p))) {
                    assert!(all.iter().any(|q| (t.nodes[0].transform.apply(*q) - p).len() < 2e-3), "{kind:?} {hinge_end} {swing_right}: {p:?}");
                }
                let rest = list[*i].motion(list[*i].rest);
                assert!((rest.apply(Vec3::new(3.0, 4.0, 1.0)) - Vec3::new(3.0, 4.0, 1.0)).len() < 1e-9);
            }
        }
    }
}

fn points(m: &bidcad_scene::SceneMesh) -> Vec<Vec3> {
    m.positions.iter().map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z))).collect()
}
