//! Walking behind the facade, natively: clicks, keys, sticks, doors, storeys, and wrong values.

use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ErrorCode, ExtRequest, Request};
use serde_json::json;

use crate::Facade;
use crate::view3d::tests::*;

fn walk(q: p::Walk3dParams) -> ExtRequest {
    ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..q })
}

/// The house with somebody at a place who looks in a direction (clockwise from +Y).
fn standing(at: [f64; 2], azimuth: f64) -> Facade {
    let (mut f, _) = house();
    status(&mut f, walk(p::Walk3dParams::default()));
    place(&mut f, at, azimuth);
    f.frame(2000.0);
    f
}

fn place(f: &mut Facade, at: [f64; 2], azimuth: f64) {
    let c = f.view3d.view.camera_mut();
    c.set_pose(bidcad_render_gpu::view3d::Pose3d { azimuth, ..c.pose() });
    c.stand(Vec3::new(at[0], at[1], 0.0));
}

/// Frames for some seconds; what the eye did in each of them.
fn frames(f: &mut Facade, seconds: f64) -> Vec<Vec3> {
    let from = f.view3d.clock;
    (1..=(seconds * 60.0) as usize)
        .map(|i| {
            f.frame(from + i as f64 * 1000.0 / 60.0);
            f.view3d.view.camera().eye()
        })
        .collect()
}

fn key(kind: p::KeyKind, code: &str) -> Request {
    Request::InputKey(p::KeyEvent { kind, key: code.into(), code: code.into(), modifiers: p::Modifiers::default(), repeat: false, half: None })
}

const EAST: f64 = std::f64::consts::FRAC_PI_2;

#[test]
fn walk3d_starts_inside_and_looks_into_the_room() {
    let (mut f, _) = house();
    // A main door, into the hall.
    exec(&mut f, "selectall", json!({}));
    let front = f.session.selection().iter().map(|h| h.hex()).find(|h| {
        let e = entity(&mut f, h);
        e.to_string().contains("wall") && f.view3d.view.bounds_of(&[bidcad_engine::doc::Handle::parse_hex(h).unwrap()]).is_some_and(|b| b.1.y < 0.2)
    });
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    exec(&mut f, "door", json!({"wall": front.unwrap(), "offset": 3.0, "width": 0.9, "height": 2.1}));
    f.frame(1600.0);
    let s = status(&mut f, walk(p::Walk3dParams::default()));
    let e = s.camera.eye;
    assert!((e.x - 3.45).abs() < 0.3 && (0.5..1.6).contains(&e.y) && (e.z - 1.6).abs() < 1e-6, "just inside the door: {e:?}");
    assert!(s.camera.forward.y > 0.2, "into the room: {:?}", s.camera.forward);
    let w = s.view.walk.unwrap();
    assert_eq!((w.fly, w.pace, w.eyes, w.going), (false, 1.8, 1.6, false));
}

#[test]
fn walk3d_a_click_goes_through_the_door_which_opens_and_closes() {
    let mut f = standing([5.0, 1.0], EAST);
    // The door is shut: a click on it leads behind it.
    let door = px(&f, 7.9, 2.5, 1.0);
    pointer(&mut f, p::PointerKind::Move, door, -1);
    assert!(f.view3d.view.over().lines.len() > 28 && !f.view3d.view.over().fill.is_empty(), "a ring with an arrow");
    assert!(f.view3d.input.hovered.is_none());
    click(&mut f, door);
    assert!(f.view3d.on_a_trip() && f.wants_frame() && selection(&f).is_empty());
    let mut widest = 0.0f64;
    let mut last = f.view3d.view.camera().eye();
    let from = f.view3d.clock;
    for i in 1..400 {
        f.frame(from + f64::from(i) * 1000.0 / 60.0);
        let eye = f.view3d.view.camera().eye();
        assert!((eye - last).len() < 0.08 && (eye.z - 1.6).abs() < 0.02, "softly: {last:?} {eye:?}");
        last = eye;
        let open = f.view3d.hands.opened().iter().copied().fold(0.0, f64::max);
        if (eye.x - 8.0).abs() < 0.2 {
            assert!(open > 0.9, "it is open where one goes through: {open}");
        }
        widest = widest.max(open);
    }
    assert!(last.x > 8.5 && widest == 1.0 && !f.view3d.on_a_trip(), "{last:?}");
    let looks = f.view3d.view.camera().basis().forward;
    assert!(looks.x > 0.9, "the way one went: {looks:?}");
    // Behind them it is shut again, and nobody needs a frame any more.
    place(&mut f, [11.0, 4.0], EAST);
    frames(&mut f, 2.0);
    assert!(f.view3d.hands.opened().iter().all(|o| *o == 0.0));
    assert!(!f.view3d.walks_on() && !f.view3d.hands.moving());
    // The view has its own doors only while somebody walks.
    let nodes = f.view3d.view.scene().nodes.len();
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams::default()));
    assert_eq!(f.view3d.view.scene().nodes.len(), nodes - 1);
}

/// Point at a pixel; the middle of the ring there.
fn ring(f: &mut Facade, at: [f64; 2]) -> Vec3 {
    pointer(f, p::PointerKind::Move, at, -1);
    let around: Vec<Vec3> = f.view3d.view.over().lines.iter().take(28).map(|l| l[0]).collect();
    assert_eq!(around.len(), 28, "a ring at {at:?}");
    around.iter().fold(Vec3::ZERO, |a, b| a + *b) * (1.0 / 28.0)
}

/// Click there; where the feet end.
fn went(f: &mut Facade, at: [f64; 2]) -> Vec3 {
    click(f, at);
    assert!(f.view3d.on_a_trip(), "a click at {at:?} walks");
    let e = *frames(f, 6.0).last().unwrap();
    assert!(!f.view3d.on_a_trip());
    Vec3::new(e.x, e.y, e.z - 1.6)
}

#[test]
fn walk3d_the_ring_follows_every_move_and_a_click_goes_exactly_there() {
    let mut f = standing([2.0, 2.5], EAST);
    // Two centimetres at a time over the edges of several columns: every move is a new picture.
    let mut last = Vec3::ZERO;
    for i in 0..30 {
        let floor = [4.5 + f64::from(i) * 0.003, 2.2 + f64::from(i) * 0.02];
        let at = px(&f, floor[0], floor[1], 0.0);
        let r = ring(&mut f, at);
        assert!((r.xy() - bidcad_engine::geom::Vec2::new(floor[0], floor[1])).len() < 1e-3, "{i}: pointed at {floor:?}, ring {r:?}");
        assert!((r - last).len() > 0.01, "{i}: the ring stays behind at {r:?}");
        last = r;
    }
    // On a column's edge, in its middle, close to a wall, and at the wall itself: the click goes to the ring.
    for floor in [[4.5, 2.5, 0.0], [4.537, 2.263, 0.0], [5.0, 0.2, 0.0], [6.0, 0.1, 1.0], [7.9, 4.0, 1.2]] {
        place(&mut f, [2.0, 2.5], EAST);
        frames(&mut f, 0.1);
        let at = px(&f, floor[0], floor[1], floor[2]);
        let r = ring(&mut f, at);
        assert!((0.3..4.7).contains(&r.y) && (0.3..7.7).contains(&r.x), "inside the room: {r:?}");
        let e = went(&mut f, at);
        assert!((e.xy() - r.xy()).len() < 1e-3 && e.z.abs() < 0.02, "pointed at {floor:?}, ring {r:?}, gone to {e:?}");
    }
}

#[test]
fn walk3d_the_ring_on_a_stair_leads_to_its_other_end() {
    let (mut f, _) = house();
    // Five steps towards +X in the middle of the room, up to a landing.
    exec(&mut f, "stair", json!({"at": [3.5, 3.0], "rotation": -90.0, "width": 1.2, "run": 1.5, "height": 0.8, "steps": 5, "railing": false}));
    exec(&mut f, "box", json!({"at": [5.0, 1.5], "to": [7.5, 3.3], "height": 0.8}));
    f.frame(1700.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    place(&mut f, [1.0, 2.4], EAST);
    f.frame(2000.0);
    let mut last = Vec3::ZERO;
    for i in 0..10 {
        // The third tread, a centimetre further each time.
        let at = px(&f, 4.25, 2.2 + f64::from(i) * 0.01, 0.48);
        let hit = f.view3d.view.pick(at).unwrap();
        let r = ring(&mut f, at);
        assert!((r - hit.point).len() < 0.02 && (r - last).len() > 0.005, "{i}: {r:?} {hit:?}");
        assert!(f.view3d.view.over().lines.len() > 28, "with an arrow");
        last = r;
    }
    let at = px(&f, 4.25, 2.3, 0.48);
    let e = went(&mut f, at);
    assert!((e.z - 0.8).abs() < 0.02 && e.x > 4.9, "up the stair: {e:?}");
}

#[test]
fn walk3d_keys_stop_at_walls_and_end_a_way() {
    let mut f = standing([6.0, 1.0], EAST);
    ok(&mut f, key(p::KeyKind::Down, "KeyW"));
    let e = *frames(&mut f, 3.0).last().unwrap();
    assert!((7.4..7.8).contains(&e.x), "the wall stops: {e:?}");
    ok(&mut f, key(p::KeyKind::Up, "KeyW"));
    // Q and E turn, or fly by choice: nothing within reach opens here.
    let turned = |f: &Facade| f.view3d.view.camera().pose().azimuth;
    let a = turned(&f);
    ok(&mut f, key(p::KeyKind::Down, "KeyE"));
    frames(&mut f, 0.5);
    ok(&mut f, key(p::KeyKind::Up, "KeyE"));
    assert!((turned(&f) - a - 0.85).abs() < 0.1, "{}", turned(&f) - a);
    status(&mut f, ExtRequest::View3dMovement(p::Movement3d { side_keys: p::SideKeys3d::Rise, ..Default::default() }));
    ok(&mut f, key(p::KeyKind::Down, "KeyE"));
    let up = *frames(&mut f, 3.0).last().unwrap();
    ok(&mut f, key(p::KeyKind::Up, "KeyE"));
    assert!(up.z > 4.0 && f.view3d.walk.fly, "through the ceiling: {up:?}");
    // On foot again: down to a floor.
    status(&mut f, walk(p::Walk3dParams { fly: Some(false), ..Default::default() }));
    let e = *frames(&mut f, 3.0).last().unwrap();
    assert!((e.z - 1.6).abs() < 0.05 || (e.z - 4.3).abs() < 0.3, "{e:?}");
    // A key ends a way that is being walked.
    let mut f = standing([2.0, 1.0], EAST);
    let floor = px(&f, 6.0, 1.0, 0.0);
    click(&mut f, floor);
    assert!(f.view3d.on_a_trip());
    frames(&mut f, 0.3);
    ok(&mut f, key(p::KeyKind::Down, "KeyS"));
    let e = frames(&mut f, 0.5);
    ok(&mut f, key(p::KeyKind::Up, "KeyS"));
    assert!(!f.view3d.on_a_trip() && e.last().unwrap().x < e[0].x);
}

/// Holds W for 30 seconds of frames up to `slowest` ms long; how long before the end the eye still moved, seconds.
fn hold_forward(f: &mut Facade, slowest: f64) -> f64 {
    ok(f, key(p::KeyKind::Down, "KeyW"));
    let (from, mut n, mut now, mut moved) = (f.view3d.clock, 7_u32, 0.0, 0.0);
    let mut last = f.view3d.view.camera().eye();
    while now < 30_000.0 {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
        now += 16.0 + (slowest - 16.0) * f64::from((n >> 16) & 0x7fff) / 32768.0;
        f.frame(from + now);
        let eye = f.view3d.view.camera().eye();
        if (eye - last).len() > 1e-9 {
            moved = now;
        }
        last = eye;
    }
    ok(f, key(p::KeyKind::Up, "KeyW"));
    (now - moved) / 1000.0
}

#[test]
fn walk3d_a_key_held_against_something_ends_in_rest() {
    // Square to a wall and aslant, into corners, and beside a door that stands open.
    let mut restless = Vec::new();
    for slowest in [17.0, 60.0, 150.0, 300.0] {
        let mut f = small_room(760.0, 520.0);
        for deg in [0, 2, 5, 8, 15, 45, 88, 91, 183, 225, 268, 275, 356] {
            place(&mut f, [2.0, 2.0], f64::from(deg).to_radians());
            frames(&mut f, 0.1);
            let rest = hold_forward(&mut f, slowest);
            let e = f.view3d.view.camera().eye();
            assert!((0.2..5.8).contains(&e.x) && (0.2..4.3).contains(&e.y), "inside: {e:?}");
            if rest < 2.0 {
                restless.push(("room", slowest, deg, e));
            }
        }
        // The way of the browser's test: to the floor, to the wall, back a bit, and against it.
        let mut f = small_room(692.0, 512.0);
        for up in [0.8, 0.35] {
            click(&mut f, [346.0, 512.0 * up]);
            frames(&mut f, 5.0);
        }
        ok(&mut f, key(p::KeyKind::Down, "KeyS"));
        frames(&mut f, 0.7);
        ok(&mut f, key(p::KeyKind::Up, "KeyS"));
        let looks = f.view3d.view.camera().pose().azimuth.to_degrees();
        if hold_forward(&mut f, slowest) < 2.0 {
            restless.push(("as in the browser", slowest, looks.round() as i32, f.view3d.view.camera().eye()));
        }
        let mut f = standing([7.0, 2.5], EAST);
        ok(&mut f, key(p::KeyKind::Down, "KeyE"));
        ok(&mut f, key(p::KeyKind::Up, "KeyE"));
        frames(&mut f, 2.0);
        for deg in [60, 75, 85, 90, 97, 110, 130] {
            place(&mut f, [6.0, 2.5], f64::from(deg).to_radians());
            frames(&mut f, 0.1);
            if hold_forward(&mut f, slowest) < 2.0 {
                restless.push(("door", slowest, deg, f.view3d.view.camera().eye()));
            }
        }
    }
    assert!(restless.is_empty(), "{}: {restless:?}", restless.len());
}

/// One room of 6 m by 4.5 m under a bare slab, which is what the view from outside looks at, shown in a drawing area of this size.
fn small_room(width: f64, height: f64) -> Facade {
    let (mut f, _) = facade();
    exec(&mut f, "selectall", json!({}));
    exec(&mut f, "erase", json!({}));
    ok(&mut f, Request::InputResize(p::ResizeEvent { width, height, dpr: 1.0 }));
    exec(&mut f, "wall", json!({"points": [[0, 0], [6, 0], [6, 4.5], [0, 4.5]], "close": true, "thickness": 0.2, "height": 2.7}));
    exec(&mut f, "floor", json!({"outline": [[0, 0], [6, 0], [6, 4.5], [0, 4.5]]}));
    exec(&mut f, "floor", json!({"outline": [[0, 0], [6, 0], [6, 4.5], [0, 4.5]], "elevation": 2.9}));
    f.frame(1600.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    f
}

#[test]
fn walk3d_every_click_ahead_walks_in_any_shape_of_the_picture() {
    for (w, h) in [(540.0, 400.0), (900.0, 380.0), (760.0, 520.0), (1600.0, 900.0), (390.0, 640.0)] {
        // Floor from well above the tools at the lower edge, though the wall is near.
        let mut f = small_room(w, h);
        let size = format!("{w} x {h}");
        let eye = f.view3d.view.camera().eye();
        assert!((eye.z - 1.6).abs() < 0.02, "{size}: inside, not on the roof: {eye:?}");
        let floor = f.view3d.view.pick([w * 0.5, h * 0.72]).unwrap_or_else(|| panic!("{size}: no floor {:?}", f.view3d.view.camera().pose()));
        assert!(floor.point.z.abs() < 0.01 && floor.distance > 1.7, "{size}: {floor:?}");
        // The first click counts, also when nobody knows yet where one can walk.
        let from = f.view3d.view.camera().eye();
        click(&mut f, [w * 0.5, h * 0.72]);
        let e = *frames(&mut f, 4.0).last().unwrap();
        assert!((e.xy() - floor.point.xy()).len() < 0.35 && (e - from).xy().len() > 0.8, "{size}: {from:?} {e:?} {floor:?}");
        // The wall and the ceiling ahead lead there as well, and nothing is selected.
        for (up, what) in [(0.4, "wall"), (0.03, "above")] {
            place(&mut f, [1.0, 1.0], 0.95);
            frames(&mut f, 0.1);
            let hit = f.view3d.view.pick([w * 0.5, h * up]).unwrap_or_else(|| panic!("{size}: no {what}"));
            click(&mut f, [w * 0.5, h * up]);
            assert!(f.view3d.on_a_trip() && selection(&f).is_empty(), "{size}: {what}");
            let e = *frames(&mut f, 5.0).last().unwrap();
            assert!((e.xy() - hit.point.xy()).len() < 1.0, "{size}, {what}: {e:?} {hit:?}");
            assert!((e.z - 1.6).abs() < 0.02 && (0.2..5.8).contains(&e.x) && (0.2..4.3).contains(&e.y), "inside: {e:?}");
            // On arriving there is floor in the picture again.
            assert!(f.view3d.view.camera().pose().elevation > 0.08);
        }
        // Leaving gives the view its lens back.
        let before = f.view3d.before.unwrap();
        status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams::default()));
        frames(&mut f, 1.5);
        assert_eq!(f.view3d.view.camera().pose().fov, before.fov);
    }
}

#[test]
fn walk3d_on_an_open_terrace_one_looks_along_its_floor() {
    let mut f = small_room(540.0, 400.0);
    let roof = f.session.doc().ok().and_then(|d| d.model.iter().last().map(|e| e.handle.hex())).unwrap();
    // Asked for by name the roof is a place like any other.
    status(&mut f, walk(p::Walk3dParams { room: Some(roof), ..Default::default() }));
    let eye = f.view3d.view.camera().eye();
    let floor = f.view3d.view.pick([270.0, 288.0]).unwrap();
    assert!((eye.z - 4.5).abs() < 0.02 && (floor.point.z - 2.9).abs() < 0.01, "{eye:?} {floor:?}");
}

#[test]
fn walk3d_starts_under_the_sky_beside_hollow_buildings() {
    let (mut f, _) = facade();
    exec(&mut f, "selectall", json!({}));
    exec(&mut f, "erase", json!({}));
    // Blocks of a city without a room in them: walls and a roof, and a street around each.
    for x in 0..3 {
        for y in 0..3 {
            let (a, b) = (f64::from(x) * 30.0, f64::from(y) * 30.0);
            exec(
                &mut f,
                "wall",
                json!({"points": [[a, b], [a + 20.0, b], [a + 20.0, b + 20.0], [a, b + 20.0]], "close": true, "thickness": 0.3, "height": 15}),
            );
            exec(&mut f, "box", json!({"at": [a, b, 15], "to": [a + 20.0, b + 20.0], "height": 0.3}));
        }
    }
    f.frame(1600.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    let eye = f.view3d.view.camera().eye();
    let inside = |v: f64| (0..3).any(|i| (f64::from(i) * 30.0 - 0.5..f64::from(i) * 30.0 + 20.5).contains(&v));
    assert!(!(inside(eye.x) && inside(eye.y)) && (eye.z - 1.6).abs() < 0.02, "in the street: {eye:?}");
    let ahead = f.view3d.view.camera().basis().forward;
    let wall = f.view3d.view.pick_ray(bidcad_render_gpu::view3d::Ray { origin: eye, dir: ahead });
    assert!(wall.is_none_or(|h| h.distance > 3.0), "not at a wall: {wall:?}");
}

#[test]
fn walk3d_a_click_far_off_starts_at_once_and_goes_on_all_the_way() {
    let (mut f, _) = facade();
    exec(&mut f, "selectall", json!({}));
    exec(&mut f, "erase", json!({}));
    exec(&mut f, "floor", json!({"outline": [[0, 0], [60, 0], [60, 60], [0, 60]]}));
    f.frame(1600.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    // Clicked before anything is known of the floor.
    let c = f.view3d.view.camera();
    let from = c.eye();
    let far = from.xy() + c.basis().forward.xy().normalized() * 20.0;
    assert!((1.0..59.0).contains(&far.x) && (1.0..59.0).contains(&far.y), "on the slab: {from:?} {far:?}");
    let at = px(&f, far.x, far.y, 0.0);
    click(&mut f, at);
    let clock = f.view3d.clock;
    f.frame(clock + 16.0);
    assert!(f.view3d.on_a_trip(), "the first look is enough to start");
    // The rest is looked at sooner than what nobody waits for, and at once near the edge of the first look.
    assert_eq!(f.view3d.walk_slice(true), 10.0);
    let (feet, pose) = (f.view3d.walk.feet, f.view3d.view.camera().pose());
    place(&mut f, [from.x + 5.5, from.y], EAST);
    assert_eq!(f.view3d.walk_slice(true), 30.0);
    f.view3d.view.camera_mut().set_pose(pose);
    f.view3d.walk.feet = feet;
    let (mut last, mut before) = (f.view3d.view.camera().eye(), 0.0);
    for i in 2..900 {
        f.frame(clock + f64::from(i) * 16.0);
        let eye = f.view3d.view.camera().eye();
        let by = (eye - last).len();
        assert!((by - before).abs() < 0.03, "{i}: no jerk when more is known: {before} {by}");
        (last, before) = (eye, by);
    }
    assert!((last.xy() - far).len() < 0.5 && !f.view3d.on_a_trip(), "{from:?} to {far:?}: {last:?}");
}

#[test]
fn walk3d_a_second_walk_knows_the_floor_at_once() {
    let mut f = standing([2.0, 1.0], EAST);
    let leave = ExtRequest::View3dWalk(p::Walk3dParams::default());
    status(&mut f, leave);
    frames(&mut f, 1.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    // Clicked before the first picture, and known in it.
    let (w, h) = (W * 0.5, H * 0.75);
    click(&mut f, [w, h]);
    assert!(!f.view3d.on_a_trip());
    frames(&mut f, 0.04);
    assert!(f.view3d.on_a_trip());
    // Another model has another floor.
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams::default()));
    exec(&mut f, "box", json!({"at": [3, 0.2], "to": [3.4, 4.8], "height": 2.6}));
    frames(&mut f, 1.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    place(&mut f, [2.0, 2.5], EAST);
    f.frame(f.view3d.clock + 500.0);
    ok(&mut f, key(p::KeyKind::Down, "KeyW"));
    let e = *frames(&mut f, 2.0).last().unwrap();
    assert!(e.x < 3.0, "the new wall stops: {e:?}");
}

#[test]
fn walk3d_furniture_is_walked_round_and_stood_in_front_of() {
    let (mut f, _) = house();
    let table = exec(&mut f, "box", json!({"at": [3.5, 1.5], "to": [4.5, 3.5], "height": 0.8}));
    let table = table["handle"].as_str().unwrap().to_string();
    let chair = exec(&mut f, "component", json!({"id": "chair.dining", "at": [6.5, 2.5]}));
    f.frame(1700.0);
    status(&mut f, walk(p::Walk3dParams::default()));
    place(&mut f, [1.0, 2.5], EAST);
    f.frame(2000.0);
    // Straight ahead the table stops.
    ok(&mut f, key(p::KeyKind::Down, "ArrowUp"));
    let e = *frames(&mut f, 3.0).last().unwrap();
    ok(&mut f, key(p::KeyKind::Up, "ArrowUp"));
    assert!(e.x < 3.45, "{e:?}");
    // A click on the table goes to it, on the near side; with Ctrl it selects. A click on the
    // floor behind goes round it.
    place(&mut f, [1.0, 2.5], EAST);
    frames(&mut f, 0.1);
    let on = px(&f, 4.0, 2.5, 0.8);
    click(&mut f, on);
    assert!(f.view3d.on_a_trip() && selection(&f).is_empty());
    let e = *frames(&mut f, 4.0).last().unwrap();
    assert!((2.6..3.3).contains(&e.x) && (e.y - 2.5).abs() < 0.4, "before the table: {e:?}");
    place(&mut f, [1.0, 2.5], EAST);
    frames(&mut f, 0.1);
    let ctrl = p::Modifiers { ctrl: true, ..Default::default() };
    for kind in [p::PointerKind::Down, p::PointerKind::Up] {
        send(&mut f, p::PointerEvent { modifiers: ctrl, ..event(kind, on, 0) });
    }
    assert_eq!((selection(&f), f.view3d.on_a_trip()), (vec![table], false));
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    status(&mut f, walk(p::Walk3dParams { to: Some(p::Point3 { x: 5.5, y: 2.5, z: 0.0 }), ..Default::default() }));
    let way = frames(&mut f, 6.0);
    assert!(way.iter().all(|e| !((3.5..4.5).contains(&e.x) && (1.5..3.5).contains(&e.y))), "not through it");
    assert!((way.last().unwrap().x - 5.5).abs() < 0.2, "{:?}", way.last());
    // Twice on the chair: in front of it, looking at it.
    let chair = chair["handle"].as_str().map(|h| bidcad_engine::doc::Handle::parse_hex(h).unwrap()).unwrap();
    let (lo, hi) = f.view3d.view.bounds_of(&[chair]).unwrap();
    let middle = (lo + hi) * 0.5;
    place(&mut f, [5.2, 4.2], 2.4);
    frames(&mut f, 0.1);
    let at = px(&f, middle.x, middle.y, lo.z + 0.46);
    for (kind, time) in [(p::PointerKind::Down, 5000.0), (p::PointerKind::Up, 5050.0), (p::PointerKind::Down, 5200.0), (p::PointerKind::Up, 5250.0)] {
        send(&mut f, p::PointerEvent { time, ..event(kind, at, 0) });
    }
    assert!(f.view3d.on_a_trip());
    frames(&mut f, 5.0);
    let c = f.view3d.view.camera();
    let (away, looks) = (middle - c.eye(), c.basis().forward);
    assert!((0.7..3.0).contains(&away.xy().len()) && away.normalized().dot(looks) > 0.97, "{away:?} {looks:?}");
}

#[test]
fn walk3d_goes_from_storey_to_storey() {
    let (mut f, [hall, _]) = house();
    let slab = |f: &mut Facade, z: f64| {
        exec(f, "floor", json!({"outline": [[0, 0], [5, 0], [5, 5], [0, 5]], "elevation": z}));
    };
    slab(&mut f, 3.0);
    f.frame(1700.0);
    let s = status(&mut f, walk(p::Walk3dParams { room: Some(hall), storey: Some(1), ..Default::default() }));
    assert!(s.view.walk.is_some());
    let e = *frames(&mut f, 1.0).last().unwrap();
    let w = status(&mut f, ExtRequest::View3dInfo).view.walk.unwrap();
    assert!((e.z - 4.6).abs() < 0.05 && !w.above && w.below, "{e:?} {w:?}");
    let up = ext(&mut f, walk(p::Walk3dParams { storey: Some(1), ..Default::default() }));
    assert_eq!(up.unwrap_err().code, ErrorCode::BadParams);
    // The upper storey as a plan: one room, and its size.
    let plan: p::Plan3d = serde_json::from_value(ext(&mut f, ExtRequest::View3dPlan).unwrap()).unwrap();
    assert!((plan.z - 3.0).abs() < 1e-9 && plan.rooms.len() == 1 && plan.max == [5.0, 5.0], "{plan:?}");
    status(&mut f, walk(p::Walk3dParams { storey: Some(-1), ..Default::default() }));
    frames(&mut f, 1.0);
    let plan: p::Plan3d = serde_json::from_value(ext(&mut f, ExtRequest::View3dPlan).unwrap()).unwrap();
    assert_eq!((plan.rooms.len(), plan.walls.len()), (2, 6), "the wall with a door is two pieces: {plan:?}");
    // The plan jumps, whatever is in between.
    status(&mut f, walk(p::Walk3dParams { to: Some(p::Point3 { x: 10.0, y: 1.0, z: 0.0 }), jump: Some(true), ..Default::default() }));
    let e = *frames(&mut f, 1.0).last().unwrap();
    assert!((e.x - 10.0).abs() < 0.3 && (e.z - 1.6).abs() < 0.02, "{e:?}");
}

#[test]
fn walk3d_sticks_mouse_wheel_and_heights() {
    let mut f = standing([2.0, 2.5], EAST);
    status(&mut f, ExtRequest::View3dSteer(p::Steer3dParams { walk: Some([0.5, 0.0]), ..Default::default() }));
    let e = *frames(&mut f, 1.0).last().unwrap();
    assert!((e.x - 2.9).abs() < 0.06, "half a stick is half the speed: {e:?}");
    status(&mut f, ExtRequest::View3dSteer(p::Steer3dParams { walk: Some([0.0, 0.0]), look: Some([1.0, 0.0]), ..Default::default() }));
    let a = f.view3d.view.camera().pose().azimuth;
    frames(&mut f, 0.5);
    assert!(f.view3d.view.camera().pose().azimuth - a > 0.5);
    status(&mut f, ExtRequest::View3dSteer(p::Steer3dParams { look: Some([0.0, 0.0]), mouse: Some([100.0, 0.0]), ..Default::default() }));
    assert!(!f.view3d.walks_on());
    // The wheel changes the speed; two fingers look around and stay where they are.
    let wheel = |f: &mut Facade, dx: f64, dy: f64, trackpad: bool| {
        let e =
            p::WheelEvent { x: 400.0, y: 300.0, delta_x: dx, delta_y: dy, delta_mode: Default::default(), modifiers: Default::default(), trackpad };
        ok(f, Request::InputWheel(e));
    };
    wheel(&mut f, 0.0, -120.0, false);
    assert!(f.view3d.walk.pace > 1.8);
    let (eye, a) = (f.view3d.view.camera().eye(), f.view3d.view.camera().pose().azimuth);
    wheel(&mut f, 40.0, 0.0, true);
    assert!(f.view3d.view.camera().pose().azimuth > a && (f.view3d.view.camera().eye() - eye).len() < 1e-9);
    // Sitting down takes a moment.
    status(&mut f, walk(p::Walk3dParams { eyes: Some(1.15), pace: Some(0.9), ..Default::default() }));
    assert!(f.wants_frame());
    let e = *frames(&mut f, 1.0).last().unwrap();
    assert!((e.z - 1.15).abs() < 0.01, "{e:?}");
    assert!(!f.view3d.walks_on());
    // The horizon stays level, whatever the hand does.
    drag(&mut f, 0, [100.0, 100.0], [700.0, 500.0]);
    assert!(f.view3d.view.camera().basis().right.z.abs() < 1e-12);
}

#[test]
fn walk3d_wrong_values_are_refused_and_change_nothing() {
    let (mut f, _) = facade();
    let nan = f64::NAN;
    // Nobody walks: a stick moves nothing.
    status(&mut f, ExtRequest::View3dSteer(p::Steer3dParams { walk: Some([1.0, 1.0]), ..Default::default() }));
    assert!(!f.view3d.walking && !f.view3d.walks_on());
    let bad = [
        walk(p::Walk3dParams { pace: Some(nan), ..Default::default() }),
        walk(p::Walk3dParams { eyes: Some(f64::INFINITY), ..Default::default() }),
        walk(p::Walk3dParams { to: Some(p::Point3 { x: nan, y: 0.0, z: 0.0 }), ..Default::default() }),
        walk(p::Walk3dParams { to: Some(p::Point3 { x: 1e12, y: 0.0, z: 0.0 }), jump: Some(true), ..Default::default() }),
        walk(p::Walk3dParams { storey: Some(i32::MIN), ..Default::default() }),
        ExtRequest::View3dSteer(p::Steer3dParams { mouse: Some([nan, 0.0]), ..Default::default() }),
        ExtRequest::View3dMovement(p::Movement3d { turn: 0.0, ..Default::default() }),
        ExtRequest::View3dMovement(p::Movement3d { look: nan, ..Default::default() }),
    ];
    for r in bad {
        let m = format!("{r:?}");
        let code = ext(&mut f, r).unwrap_err().code;
        assert!(matches!(code, ErrorCode::BadParams | ErrorCode::Protocol), "{m}");
        assert!(f.view3d.view.camera().eye().is_finite());
    }
    status(&mut f, walk(p::Walk3dParams { pace: Some(1e9), eyes: Some(-5.0), ..Default::default() }));
    assert_eq!((f.view3d.walk.pace, f.view3d.walk.eyes), (p::PACE_3D.1, p::EYES_3D.0));
}

#[test]
fn view3d_goes_home_back_and_forward() {
    let (mut f, _) = facade();
    let first = f.view3d.view.camera().pose();
    let go = |to| ExtRequest::View3dGo(p::Go3dParams { to });
    f.frame(1016.0);
    drag(&mut f, 0, [400.0, 300.0], [520.0, 340.0]);
    f.frame(2000.0);
    f.frame(2016.0);
    let turned = f.view3d.view.camera().pose();
    let s = status(&mut f, go(p::Go3dTo::Back));
    assert_eq!((s.camera.moving, s.view.trail), (true, Some(p::Trail3d { back: false, forward: true })));
    for i in 0..40 {
        f.frame(2032.0 + f64::from(i) * 16.0);
    }
    let same = |f: &Facade, q: bidcad_render_gpu::view3d::Pose3d| {
        let c = f.view3d.view.camera().pose();
        (c.target - q.target).len() < 1e-6 && (c.azimuth - q.azimuth).abs() < 1e-6
    };
    assert!(same(&f, first));
    let s = status(&mut f, go(p::Go3dTo::Forward));
    assert_eq!(s.view.trail, Some(p::Trail3d { back: true, forward: false }));
    for i in 0..40 {
        f.frame(3000.0 + f64::from(i) * 16.0);
    }
    assert!(same(&f, turned));
    status(&mut f, go(p::Go3dTo::Home));
    f.frame(4000.0);
    f.frame(5000.0);
    assert!((f.view3d.view.camera().pose().azimuth - std::f64::consts::FRAC_PI_4).abs() < 1e-6);
}
