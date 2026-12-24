//! Walking by hand: walls, corners, doors, stairs, holes, and values nobody expects.

use std::sync::Arc;

use bidcad_doc::*;
use bidcad_geom::{Vec2, Vec3};
use bidcad_scene::walk::{Floors, Survey};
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

fn survey(d: &Drawing) -> (Floors, Arc<Scene>) {
    let scene = Arc::new(build(d, &BuildOptions::default()));
    let mut s = Survey::new(d, Arc::clone(&scene), Vec3::new(1.0, 1.0, 0.0), false).unwrap();
    while !s.step() {}
    (s.finish().unwrap(), scene)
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

/// Seconds of one frame after another: even ones, and those of a busy machine.
fn uneven(slowest: f64) -> impl Iterator<Item = f64> {
    let mut n = 7_u32;
    std::iter::repeat_with(move || {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let part = f64::from((n >> 16) & 0x7fff) / 32768.0;
        0.016 + (slowest - 0.016) * part
    })
}

/// The sine from which on one slides along a wall at full pace, and the one up to which one stands still.
const SLIDES: (f64, f64) = (0.21, 0.15);

#[test]
fn who_keeps_walking_against_something_comes_to_rest() {
    let mut d = rooms(vec![opening(OpeningKind::Hole, 1.5, 0.9)]);
    table(&mut d, 2.5, 2.5);
    let (f, ..) = survey(&d);
    let mut restless = Vec::new();
    for slowest in [0.016, 0.06, 0.12, 0.25] {
        for deg in 0..180 {
            let a = f64::from(deg * 2 + 1).to_radians();
            let dir = Vec2::new(a.cos(), a.sin());
            let (mut p, mut time, mut moved) = (v(1.4, 1.2), 0.0, 0.0);
            for s in uneven(slowest) {
                let q = f.slide(p, dir * (1.4 * s));
                assert!((q - p).xy().dot(dir) >= -1e-12, "never back: {p:?} {q:?}");
                if q != p {
                    moved = time;
                }
                (p, time) = (q, time + s);
                if time > 30.0 {
                    break;
                }
            }
            // Just past standing still one slides slowly, and may still be on the way to the corner.
            let slow = (SLIDES.1..SLIDES.0).contains(&dir.x.abs().min(dir.y.abs()));
            if moved > 28.0 && !slow {
                restless.push((slowest, deg * 2 + 1, p));
            }
        }
    }
    assert!(restless.is_empty(), "{} of 720: {restless:?}", restless.len());
}

#[test]
fn walls_are_not_sticky_and_sliding_begins_softly() {
    let (f, ..) = survey(&rooms(vec![]));
    for slowest in [0.016, 0.06, 0.12, 0.25] {
        let mut before = 0.0;
        for deg in 0..=80 {
            // So many degrees off square to the wall at x = 4, from where that wall stops one.
            let a = f64::from(deg).to_radians();
            let dir = Vec2::new(a.cos(), a.sin());
            // Turned there, one settles by a millimetre or two.
            let start = go(&f, go(&f, v(3.0, 1.0), (1.0, 0.0), 3.0), (dir.x, dir.y), 0.3);
            let (mut p, mut time, mut paces) = (start, 0.0, Vec::new());
            for s in uneven(slowest) {
                let q = f.slide(p, dir * (1.4 * s));
                paces.push((q.y - p.y) / s);
                (p, time) = (q, time + s);
                if time > 1.2 {
                    break;
                }
            }
            let (pace, full) = ((p.y - start.y) / time, 1.4 * a.sin());
            assert!((p.x - start.x).abs() < 0.03, "{deg}: beside the wall {p:?}");
            if deg <= 8 {
                assert!(pace.abs() < 1e-3, "{slowest}, {deg}: stands still: {pace}");
            } else if deg >= 15 {
                assert!((pace - full).abs() < 0.05 * full, "{slowest}, {deg}: {pace} of {full}");
            }
            assert!(pace >= before - 0.01 && pace - before < 0.13, "{slowest}, {deg}: from {before} to {pace} by one degree");
            let (lo, hi) = paces.iter().fold((f64::MAX, 0.0_f64), |(l, h), p| (l.min(*p), h.max(*p)));
            assert!(hi - lo < 0.12, "{slowest}, {deg}: evenly: {lo} to {hi}");
            before = pace;
        }
    }
}

#[test]
fn a_door_met_aslant_is_walked_through() {
    use OpeningKind::*;
    let (mut stuck, mut all) = (Vec::new(), 0);
    for (kind, wide) in [(Door, 0.8), (Hole, 0.9), (DoubleDoor, 1.4)] {
        let (f, ..) = survey(&rooms(vec![opening(kind, 2.0 - wide / 2.0, wide)]));
        // Wherever a narrow body passes the frame.
        let most = wide / 2.0 - 0.2;
        for (off, deg) in [-1.0, -0.5, 0.0, 0.5, 1.0].iter().flat_map(|o| (-25..=25).step_by(2).map(move |a| (o * most, a))) {
            let a = f64::from(deg).to_radians();
            let dir = Vec2::new(a.cos(), a.sin());
            let from = Vec2::new(4.0, 2.0 + off) - dir * 1.2;
            for slowest in [0.016, 0.12, 0.25] {
                let (mut p, mut time) = (from.to3(0.0), 0.0);
                for s in uneven(slowest) {
                    (p, time) = (f.slide(p, dir * (1.4 * s)), time + s);
                    if time > 3.0 {
                        break;
                    }
                }
                all += 1;
                if p.x <= 4.5 {
                    stuck.push(format!("{kind:?} {off:.2} m beside, {deg} degrees, {slowest}: {:.2} {:.2}", p.x, p.y));
                }
            }
        }
    }
    assert!(stuck.is_empty(), "{} of {all}: {stuck:#?}", stuck.len());
}

#[test]
fn shut_doors_let_through_and_furniture_does_not() {
    use OpeningKind::*;
    for (kind, wide) in [(Door, 0.8), (Door, 0.7), (DoubleDoor, 1.4), (SlidingDoor, 0.9), (GlassSlider, 2.4), (GarageDoor, 2.4), (Hole, 0.9)] {
        let mut d = rooms(vec![opening(kind, 1.0, wide)]);
        table(&mut d, 1.5, 2.5);
        let (f, scene) = survey(&d);
        // The pane that moves is the second one: the way is in that half.
        let y = if kind == GlassSlider { 1.0 + wide * 0.75 } else { 1.0 + wide / 2.0 };
        let p = go(&f, v(2.9, y), (1.0, 0.0), 5.0);
        assert!(p.x > 6.0, "{kind:?} {wide}: {p:?}");
        assert_eq!(scene.meshes.iter().all(|m| m.movers.is_empty()), kind == Hole);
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
    let (f, scene) = survey(&d);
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

/// Every centimetre along a line: the place somebody at `from` would stand, which is where the way ends.
fn along(f: &Floors, from: Vec3, a: Vec3, dir: Vec2, metres: f64) -> Vec<(Vec3, Vec3)> {
    (0..=(metres * 100.0).round() as i32)
        .map(|i| {
            let at = a + (dir * (f64::from(i) * 0.01)).to3(0.0);
            let place = f.near(at, 0.55, Some(from)).unwrap_or_else(|| panic!("no place at {at:?}"));
            let end = f.way(from, place).and_then(|w| w.last().copied()).unwrap_or_else(|| panic!("no way to {place:?}"));
            assert!((end - place).len() < 1e-9, "pointed at {at:?}, shown {place:?}, gone to {end:?}");
            (at, place)
        })
        .collect()
}

#[test]
fn a_place_is_exactly_where_it_is_asked_for_and_the_way_ends_there() {
    let mut d = rooms(vec![opening(OpeningKind::Hole, 1.5, 0.9)]);
    table(&mut d, 1.5, 2.5);
    let (f, ..) = survey(&d);
    let from = v(1.0, 1.0);
    // Over the edges of several columns, slanting, and close to the feet: never on a grid.
    for (a, dir) in [(v(1.7, 1.2), Vec2::new(1.0, 0.0)), (v(1.0, 1.0), Vec2::new(0.8, 0.6)), (v(5.0, 1.0), Vec2::new(0.0, 1.0))] {
        for (at, place) in along(&f, from, a, dir, 0.6) {
            assert!((place - at).len() < 1e-6, "asked for {at:?}, got {place:?}");
        }
    }
    // Towards a wall it stays away from it, as far as somebody stands from one.
    let wall = along(&f, from, v(2.0, 1.0), Vec2::new(0.0, -1.0), 0.92);
    assert!(wall.iter().all(|(at, p)| (p.xy() - at.xy()).len() < 0.45 && p.y > 0.3 && f.room(*p) > 0.3), "{wall:?}");
    assert!(wall.iter().any(|(at, p)| (*p - *at).len() > 0.1) && wall.iter().any(|(at, p)| (*p - *at).len() < 1e-6));
}

#[test]
fn a_place_on_a_stair_is_on_its_tread() {
    let mut d = metres();
    d.scene3d.ground = false;
    slab(&mut d, &[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)], vec![], 0.0);
    let stair = Shape3d::Stair { kind: StairKind::Straight, width: 1.6, run: 4.0, height: 2.8, steps: 16, railing: false };
    put(&mut d, Model3d { placement: at(3.0, 1.0, 0.0), ..Model3d::new("Stair", Category3d::Stair, stair) });
    let (f, ..) = survey(&d);
    // The middle of the seventh tread of 0.25 m, 7/16 of the height up.
    let tread = Vec3::new(3.8, 2.625, 2.8 * 7.0 / 16.0);
    let found = along(&f, v(3.8, 0.5), tread - Vec3::new(0.15, 0.0, 0.0), Vec2::new(1.0, 0.0), 0.3);
    assert!(found.iter().all(|(at, p)| (p.xy() - at.xy()).len() < 1e-6 && (p.z - at.z).abs() < 0.02), "{found:?}");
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
    assert!(Survey::new(&metres(), Arc::new(Scene::default()), Vec3::ZERO, false).is_none());
}

#[test]
fn leaves_come_out_of_their_wall_and_move_as_the_drawing_has_them() {
    use OpeningKind::*;
    for (kind, wide, n) in [(Door, 0.8, 1), (DoubleDoor, 1.6, 2), (SlidingDoor, 0.9, 1), (GlassSlider, 2.4, 1), (GarageDoor, 2.4, 4)] {
        for (hinge_end, swing_right, open) in [(false, false, 0.0), (true, false, 0.3), (false, true, 0.0), (true, true, 0.5)] {
            let drawn = |open: f64| {
                let mut d = metres();
                wall(&mut d, (1.0, 2.0), (5.0, 5.0), vec![Opening3d { hinge_end, swing_right, open, ..opening(kind, 1.0, wide) }]);
                let s = build(&d, &BuildOptions::default());
                let n = s.nodes.iter().find(|n| n.category == Category3d::Wall).unwrap();
                (Arc::clone(&s.meshes[n.mesh as usize]), n.transform)
            };
            let ((mesh, node), (wide_open, there)) = (drawn(open), drawn(1.0));
            let made = mesh.apart().unwrap();
            assert!(made.pieces.len() >= n, "{kind:?}: {}", made.pieces.len());
            let count = |m: &bidcad_scene::SceneMesh| m.indices.len();
            assert_eq!(count(&made.rest) + made.pieces.iter().map(|l| count(&l.1)).sum::<usize>(), count(&mesh));
            assert!(made.rest.parts.iter().all(|p| p.name != "leaf"), "{kind:?}: all of it moves");
            assert_eq!(made.rest.edges.len() + made.pieces.iter().map(|l| l.1.edges.len()).sum::<usize>(), mesh.edges.len());
            // Open, it is where the same wall drawn open has it.
            let (all, now, then) = (points(&wide_open), mesh.drawn(), wide_open.drawn());
            for (i, m) in &made.pieces {
                let go = node.mul(&mesh.pieces[*i].motion(&now, &then));
                for p in points(m).into_iter().map(|p| go.apply(p)) {
                    assert!(all.iter().any(|q| (there.apply(*q) - p).len() < 2e-3), "{kind:?} {hinge_end} {swing_right} {open}: {p:?}");
                }
                let rest = mesh.pieces[*i].motion(&now, &now).apply(Vec3::new(3.0, 4.0, 1.0));
                assert!((rest - Vec3::new(3.0, 4.0, 1.0)).len() < 1e-9);
            }
        }
    }
}

#[test]
fn a_door_drawn_open_stands_where_it_is_and_a_closed_one_opens() {
    // Through a door that is closed, one goes: it opens. Its leaf is not there to walk into.
    let through = |open: f64| {
        let (f, _) = survey(&rooms(vec![Opening3d { open, ..opening(OpeningKind::Door, 1.5, 1.0) }]));
        go(&f, v(3.0, 2.0), (1.0, 0.0), 2.5)
    };
    assert!(through(0.0).x > 4.8 && through(1.0).x > 4.8);
    // What stands wide open is walked round.
    let (f, scene) = survey(&rooms(vec![Opening3d { open: 1.0, ..opening(OpeningKind::Door, 1.5, 1.0) }]));
    let node = scene.nodes.iter().find(|n| scene.meshes[n.mesh as usize].movers.len() == 1).unwrap();
    let mesh = &scene.meshes[node.mesh as usize];
    let slab = bidcad_scene::moving::Slab::of(mesh, &mesh.pieces[0]).unwrap().at(&node.transform, &mesh.drawn());
    let middle = slab.outline.iter().fold(Vec2::ZERO, |a, b| a + *b) * (1.0 / slab.outline.len() as f64);
    let side = if middle.x > 4.0 { 1.0 } else { -1.0 };
    let from = v(4.0 + side * 0.6, middle.y + 1.0);
    let end = go(&f, from, (0.0, -1.0), 2.0);
    assert!(slab.push(end.xy(), 0.1).is_none(), "{end:?} is not in {slab:?}");
}

fn points(m: &bidcad_scene::SceneMesh) -> Vec<Vec3> {
    m.positions.iter().map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z))).collect()
}

#[test]
fn a_large_model_is_looked_at_near_the_feet_first_and_its_edge_is_no_end() {
    let mut d = metres();
    d.scene3d.ground = false;
    slab(&mut d, &[(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)], vec![], 0.0);
    // Far above somebody there is another floor.
    slab(&mut d, &[(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)], vec![], 40.0);
    let scene = Arc::new(build(&d, &BuildOptions::default()));
    let look = |at: Vec3, first: bool| {
        let mut s = Survey::new(&d, Arc::clone(&scene), at, first).unwrap();
        while !s.step() {}
        s.finish().unwrap()
    };
    let corner = Vec3::new(1.0, 1.0, 0.0);
    let f = look(corner, true);
    assert!(f.under(Vec3::new(8.0, 8.0, 0.1), 1.0).is_some() && f.under(Vec3::new(20.0, 8.0, 0.1), 1.0).is_none());
    assert!(f.ends_near(corner), "there is more to look at");
    let f = look(corner, false);
    assert!(f.under(Vec3::new(25.0, 8.0, 0.1), 1.0).is_some() && f.under(Vec3::new(5.0, 5.0, 40.1), 1.0).is_none());
    assert!(!f.ends_near(corner), "behind the edge of the model there is nothing");
    assert!(f.ends_near(Vec3::new(25.0, 5.0, 0.0)) && f.ends_near(Vec3::new(1.0, 1.0, 7.0)));
    // Up there somebody has a floor as well.
    let f = look(corner + Vec3::Z * 40.0, false);
    assert!(f.under(Vec3::new(5.0, 5.0, 40.1), 1.0).is_some() && !f.ends_near(corner + Vec3::Z * 40.0));
}

#[test]
fn a_first_look_at_a_house_leaves_the_ground_far_around_it_for_later() {
    let mut d = rooms(vec![opening(OpeningKind::Door, 1.5, 0.9)]);
    d.scene3d.ground = true;
    let scene = Arc::new(build(&d, &BuildOptions::default()));
    let look = |first: bool| {
        let mut s = Survey::new(&d, Arc::clone(&scene), v(1.0, 1.0), first).unwrap();
        while !s.step() {}
        s.finish().unwrap()
    };
    let (near, all) = (look(true), look(false));
    assert!(near.is_part() && near.ends_near(v(1.0, 1.0)) && !all.is_part() && !all.ends_near(v(1.0, 1.0)));
    // The rooms are known at once, and it is known what is not.
    assert!(near.way(v(1.0, 1.0), v(5.5, 3.0)).is_some());
    assert!(near.knows(v(5.5, 3.0)) && !near.knows(v(20.0, 3.0)) && all.knows(v(20.0, 3.0)));
}
