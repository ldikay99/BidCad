//! Opening things behind the facade, natively: in the 3D view, on foot, and together with undo.

use std::sync::Arc;

use bidcad_engine::doc::{Drawing, EntityKind, Shape3d};
use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ExtRequest, Request};
use serde_json::json;

use crate::Facade;
use crate::view3d::tests::*;

const EAST: f64 = std::f64::consts::FRAC_PI_2;

/// One wall along x with a door in it, seen from the south.
fn one(door: serde_json::Value) -> Facade {
    let (mut f, _) = facade();
    exec(&mut f, "selectall", json!({}));
    exec(&mut f, "erase", json!({}));
    let wall = exec(&mut f, "wall", json!({"points": [[0, 0], [6, 0]], "thickness": 0.2, "height": 2.7}));
    let mut door = door;
    door["wall"] = wall["handle"].clone();
    let id = if door["kind"].as_str().is_some_and(|k| k.contains("indow")) { "window" } else { "door" };
    exec(&mut f, id, door);
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    f.frame(1500.0);
    f.view3d.turn(0.0, 0.2, false);
    f.view3d.fit();
    frames(&mut f, 0.6);
    f
}

fn frames(f: &mut Facade, seconds: f64) {
    let from = f.view3d.clock;
    for i in 1..=(seconds * 60.0) as usize {
        f.frame(from + i as f64 * 1000.0 / 60.0);
    }
}

fn twice(f: &mut Facade, at: [f64; 2], time: f64, shift: bool) {
    use p::PointerKind::{Down, Up};
    for (kind, after) in [(Down, 0.0), (Up, 50.0), (Down, 150.0), (Up, 200.0)] {
        let mut e = p::PointerEvent { time: time + after, ..event(kind, at, 0) };
        e.modifiers.shift = shift;
        send(f, e);
    }
}

/// How open the doors and windows are in the drawing.
fn drawn(d: &Drawing) -> Vec<Vec<f64>> {
    let of = |s: &Shape3d| match s {
        Shape3d::Wall { openings, .. } => openings.iter().map(|o| if o.each.is_empty() { vec![o.open] } else { o.each.clone() }).collect(),
        _ => Vec::new(),
    };
    d.model.iter().flat_map(|e| if let EntityKind::Model3d(m) = &e.kind { of(&m.shape) } else { Vec::new() }).collect()
}

fn hint(f: &mut Facade, at: [f64; 2]) -> Option<p::HandHint> {
    pointer(f, p::PointerKind::Move, at, -1).cursor.and_then(|c| c.hand)
}

#[test]
fn hands3d_a_double_click_opens_the_door_in_the_drawing_and_undo_closes_it() {
    let mut f = one(json!({"offset": 2.0, "width": 1.0, "height": 2.1}));
    let door = px(&f, 2.5, 0.0, 1.0);
    let h = hint(&mut f, door).unwrap();
    assert_eq!((h.act, h.near), (p::HandAct::Open, false));
    twice(&mut f, door, 5000.0, false);
    assert_eq!(drawn(f.session.doc().unwrap()), [[1.0]], "the drawing has it at once");
    // The view goes there softly.
    f.frame(f.view3d.clock + 16.0);
    assert!(f.view3d.hands.now()[0] < 0.05 && f.view3d.hands.moving() && f.wants_frame());
    let mut last = f.view3d.hands.now()[0];
    for i in 1..80 {
        f.frame(f.view3d.clock + 16.0);
        let now = f.view3d.hands.now()[0];
        assert!((-1e-9..0.1).contains(&(now - last)), "{i}: {last} {now}");
        last = now;
        if !f.view3d.hands.moving() {
            assert!((20..50).contains(&i), "half a second: {i} frames");
            break;
        }
    }
    assert_eq!(last, 1.0);
    // The leaf stands where the drawing has it, and is still the wall's.
    let leaf = px(&f, 2.5, 0.0, 1.0);
    assert!(hint(&mut f, leaf).is_none(), "one looks through");
    exec(&mut f, "undo", json!({}));
    assert_eq!(drawn(f.session.doc().unwrap()), [[0.0]]);
    f.frame(f.view3d.clock + 16.0);
    assert!(f.view3d.hands.now()[0] > 0.9 && f.view3d.hands.moving());
    frames(&mut f, 1.0);
    f.after_frame();
    assert_eq!(f.view3d.hands.now(), [0.0]);
    assert!(!f.view3d.hands.moving() && !f.wants_frame(), "nothing goes on: {:?}", f.view3d.frame_stats());
}

#[test]
fn hands3d_a_leaf_or_with_shift_the_whole_door() {
    let double = || one(json!({"offset": 2.0, "width": 1.6, "height": 2.1, "kind": "doubleDoor"}));
    let mut f = double();
    let (active, passive) = (px(&f, 2.3, 0.0, 1.0), px(&f, 3.3, 0.0, 1.0));
    twice(&mut f, active, 5000.0, false);
    assert_eq!(drawn(f.session.doc().unwrap()), [[1.0, 0.0]]);
    // The passive leaf takes the other with it.
    let mut g = double();
    twice(&mut g, passive, 5000.0, false);
    let all = drawn(g.session.doc().unwrap());
    assert!(all[0].iter().all(|s| *s > 0.1), "{all:?}");
    let mut g = double();
    twice(&mut g, active, 5000.0, true);
    let all = drawn(g.session.doc().unwrap());
    assert!(all == [[1.0]] || all == [[1.0, 1.0]], "{all:?}");
}

fn selected(f: &Facade) -> Vec<String> {
    f.session.selection().iter().map(|h| h.hex()).collect()
}

#[test]
fn hands3d_a_double_click_that_opens_leaves_the_selection_as_it_was() {
    let mut f = one(json!({"offset": 2.0, "width": 1.0, "height": 2.1}));
    let post = exec(&mut f, "box", json!({"at": [1.0, 3.0], "to": [1.4, 3.4], "height": 1}));
    let post = post["handle"].as_str().unwrap().to_owned();
    let door = px(&f, 2.5, 0.0, 1.0);
    for (had, shift) in [(vec![], false), (vec![post.clone()], false), (vec![post.clone()], true)] {
        ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: had.clone() }));
        frames(&mut f, 0.1);
        let at = f.view3d.clock + 5000.0;
        let before = drawn(f.session.doc().unwrap());
        twice(&mut f, door, at, shift);
        assert_ne!(drawn(f.session.doc().unwrap()), before, "{had:?}: it opens");
        assert_eq!(selected(&f), had, "shift {shift}");
        exec(&mut f, "undo", json!({}));
        frames(&mut f, 1.0);
    }
    // One click selects the wall, as ever, and shows its grips; two clicks on a grip at the foot of
    // the door are for the door.
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    // There is a gap under the leaf: its lowest place that the pointer finds.
    let all = (1..12).map(|i| px(&f, 2.5, 0.0, f64::from(i) * 0.01)).collect::<Vec<_>>();
    let foot = all.into_iter().find(|at| hint(&mut f, *at).is_some()).unwrap();
    assert_eq!(hint(&mut f, foot).map(|h| h.act), Some(p::HandAct::Open));
    click(&mut f, foot);
    assert_eq!(selected(&f).len(), 1);
    assert!(f.grip3d(foot).is_some(), "a grip is there");
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    let at = f.view3d.clock + 9000.0;
    twice(&mut f, foot, at, false);
    assert_eq!((drawn(f.session.doc().unwrap()), selected(&f)), (vec![vec![1.0]], vec![]));
    assert!(!f.session.prompting());
}

/// How wide what is lit up is, along the wall, metres.
fn lit(f: &Facade) -> f64 {
    let s = f.view3d.view.scene();
    let xs = f.view3d.view.lit().iter().flat_map(|n| {
        let n = &s.nodes[*n];
        s.meshes[n.mesh as usize].positions.iter().map(|p| n.transform.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))).x)
    });
    let (lo, hi) = xs.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    (hi - lo).max(0.0)
}

#[test]
fn hands3d_the_pointer_lights_the_leaf_that_moves_and_not_its_wall() {
    let mut f = one(json!({"offset": 2.0, "width": 1.6, "height": 2.1, "kind": "doubleDoor"}));
    let (first, wall) = (px(&f, 2.3, 0.0, 1.0), px(&f, 5.0, 0.0, 1.5));
    let objects = f.view3d.hands.objects(&f.view3d.view);
    let whole = |f: &Facade| f.view3d.input.hovered.is_some();
    hint(&mut f, wall);
    assert!(whole(&f) && lit(&f) == 0.0, "a wall without a door under the pointer is one object");
    hint(&mut f, first);
    frames(&mut f, 0.1);
    f.after_frame();
    assert!(!whole(&f) && (0.6..0.85).contains(&lit(&f)), "one leaf: {}", lit(&f));
    assert_eq!(f.view3d.hands.objects(&f.view3d.view), objects, "a leaf is not an object more");
    assert!(!f.wants_frame(), "and it rests");
    // With Shift both of them.
    let mut e = event(p::PointerKind::Move, first, -1);
    e.modifiers.shift = true;
    send(&mut f, e);
    assert!((1.4..1.65).contains(&lit(&f)), "the whole door: {}", lit(&f));
    // While it moves nothing is lit, and then what the pointer is on is looked at anew, though the
    // pointer rests: it is told what a click would do now.
    hint(&mut f, first);
    let at = f.view3d.clock + 5000.0;
    twice(&mut f, first, at, false);
    f.after_frame();
    frames(&mut f, 0.1);
    assert!(f.view3d.hands.moving() && lit(&f) == 0.0);
    frames(&mut f, 1.0);
    let now = f.after_frame().1.and_then(|d| d.cursor);
    let there = hint(&mut f, first);
    assert_eq!(now.map(|c| c.hand), Some(there), "as if the pointer had moved");
    // Over the sky there is nothing, and nothing is said of the door any more.
    let leaf = px(&f, 3.3, 0.0, 1.0);
    assert!(hint(&mut f, leaf).is_some());
    let sky = pointer(&mut f, p::PointerKind::Move, [400.0, 2.0], -1).cursor;
    assert!(sky.is_some_and(|c| c.hand.is_none() && c.hovered.is_none()));
    // It leaves, and nothing is lit.
    hint(&mut f, leaf);
    assert!(lit(&f) > 0.5);
    pointer(&mut f, p::PointerKind::Leave, [0.0, 0.0], -1);
    assert_eq!(lit(&f), 0.0);
}

#[test]
fn hands3d_a_fixed_window_does_not_open_and_says_nothing() {
    let mut f = one(json!({"offset": 2.0, "width": 1.0, "height": 1.2, "sill": 0.9, "kind": "fixedWindow"}));
    let doc = Arc::clone(&f.session.state().unwrap().doc);
    let glass = px(&f, 2.3, 0.0, 1.3);
    assert!(hint(&mut f, glass).is_none());
    twice(&mut f, glass, 5000.0, false);
    assert!(Arc::ptr_eq(&doc, &f.session.state().unwrap().doc), "it goes there, as before");
    assert!(f.view3d.view.camera().moving());
}

/// In the house of [`house`], on foot before the door of the wall between the rooms.
fn before_the_door(x: f64) -> Facade {
    let (mut f, _) = house();
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    stand(&mut f, x, 2.5, EAST);
    f
}

fn stand(f: &mut Facade, x: f64, y: f64, azimuth: f64) {
    let c = f.view3d.view.camera_mut();
    c.set_pose(bidcad_render_gpu::view3d::Pose3d { azimuth, elevation: 0.0, ..c.pose() });
    c.stand(Vec3::new(x, y, 0.0));
    frames(f, 0.1);
}

fn press(f: &mut Facade, kind: p::KeyKind, code: &str) {
    let k = p::KeyEvent { kind, key: code.into(), code: code.into(), modifiers: p::Modifiers::default(), repeat: false, half: None };
    ok(f, Request::InputKey(k));
}

#[test]
fn hands3d_on_foot_a_click_opens_for_the_walk_and_leaves_the_drawing() {
    let mut f = before_the_door(6.3);
    let doc = Arc::clone(&f.session.state().unwrap().doc);
    let door = px(&f, 7.9, 2.5, 1.2);
    let h = hint(&mut f, door).unwrap();
    assert_eq!((h.act, h.near), (p::HandAct::Open, true));
    click(&mut f, door);
    assert!(!f.view3d.on_a_trip(), "within reach it opens and nobody goes");
    frames(&mut f, 1.0);
    assert_eq!(f.view3d.hands.opened(), [1.0]);
    // It stays open far away, and the drawing knows nothing of it.
    stand(&mut f, 2.0, 1.0, EAST);
    frames(&mut f, 1.0);
    assert_eq!(f.view3d.hands.opened(), [1.0]);
    assert!(Arc::ptr_eq(&doc, &f.session.state().unwrap().doc));
    // The key does it as well, for what is in the middle of the view.
    stand(&mut f, 6.3, 2.5, EAST);
    pointer(&mut f, p::PointerKind::Leave, [0.0, 0.0], -1);
    // Through the open door the middle is empty: at the leaf then.
    let leaf = f.view3d.hands.middle(0).unwrap();
    let eye = f.view3d.view.camera().eye();
    let to = leaf - eye;
    stand(&mut f, eye.x, eye.y, to.x.atan2(to.y));
    press(&mut f, p::KeyKind::Down, "KeyE");
    press(&mut f, p::KeyKind::Up, "KeyE");
    frames(&mut f, 1.0);
    assert_eq!(f.view3d.hands.opened(), [0.0], "closed again");
    assert!((f.view3d.view.camera().pose().azimuth - to.x.atan2(to.y)).abs() < 1e-6, "and nobody turned");
    // The walk ends: all as drawn.
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams::default()));
    assert!(f.view3d.hands.now().iter().all(|s| *s == 0.0) && !f.view3d.hands.moving());
}

#[test]
fn hands3d_a_leaf_stops_at_a_person_and_a_person_at_a_leaf() {
    let mut f = before_the_door(6.3);
    let door = px(&f, 7.9, 2.5, 1.2);
    click(&mut f, door);
    frames(&mut f, 1.0);
    // Whoever stands where the leaf comes back is not hit: it waits, and needs no frames for it.
    let open = f.view3d.hands.middle(0).unwrap();
    let side = if open.x > 8.0 { 1.0 } else { -1.0 };
    let between = Vec3::new(8.0 + side * 0.45, 2.5, 0.0);
    stand(&mut f, between.x, between.y, (open.x - between.x).atan2(open.y - between.y));
    press(&mut f, p::KeyKind::Down, "KeyE");
    press(&mut f, p::KeyKind::Up, "KeyE");
    frames(&mut f, 1.5);
    let now = f.view3d.hands.opened()[0];
    assert!((0.1..0.99).contains(&now) && !f.view3d.hands.moving(), "{now}");
    assert!(f.view3d.hands.push(between).is_none(), "it does not touch");
    // They go away, and it goes on.
    stand(&mut f, 4.0, 1.0, EAST);
    frames(&mut f, 1.0);
    assert_eq!(f.view3d.hands.opened(), [0.0]);
    // Open again, nobody walks through the leaf.
    stand(&mut f, 6.3, 2.5, EAST);
    let door = px(&f, 7.9, 2.5, 1.2);
    click(&mut f, door);
    frames(&mut f, 1.0);
    let leaf = f.view3d.hands.middle(0).unwrap();
    let (along, from) = ((leaf.y - 2.5).signum(), Vec3::new(leaf.x, 2.5, 0.0));
    stand(&mut f, from.x, from.y, if along > 0.0 { 0.0 } else { std::f64::consts::PI });
    press(&mut f, p::KeyKind::Down, "KeyW");
    let clock = f.view3d.clock;
    for i in 1..180 {
        f.frame(clock + f64::from(i) * 1000.0 / 60.0);
        let feet = f.view3d.view.camera().eye().xy().to3(0.0);
        assert!(f.view3d.hands.push(feet).is_none_or(|by| by.len() < 0.05), "{i}: {feet:?}");
    }
    press(&mut f, p::KeyKind::Up, "KeyW");
}

/// A closet and a lamp in the first room of [`house`], on foot before them.
fn before_the_closet() -> (Facade, Vec3) {
    let (mut f, _) = house();
    exec(&mut f, "component", json!({"id": "wardrobe", "at": [2.0, 4.6], "rotation": 180}));
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    stand(&mut f, 2.0, 2.6, 0.0);
    frames(&mut f, 0.5);
    (f, Vec3::new(2.0, 4.0, 1.2))
}

/// The closet as it is in the view.
fn closet(f: &Facade) -> std::sync::Arc<bidcad_scene::SceneMesh> {
    let s = f.view3d.view.scene();
    let m = s.meshes.iter().find(|m| m.movers.iter().any(|m| m.name == "door"));
    Arc::clone(m.unwrap_or_else(|| panic!("{:?}", s.meshes.iter().flat_map(|m| m.movers.iter().map(|m| m.name)).collect::<Vec<_>>())))
}

#[test]
fn hands3d_a_closet_on_foot_has_an_inside_only_while_it_is_open() {
    let (mut f, front) = before_the_closet();
    let doc = Arc::clone(&f.session.state().unwrap().doc);
    let shut = closet(&f).indices.len();
    let at = px(&f, front.x - 0.2, front.y, front.z);
    assert_eq!(hint(&mut f, at).unwrap().act, p::HandAct::Open);
    click(&mut f, at);
    frames(&mut f, 1.5);
    assert!(f.view3d.hands.now().contains(&1.0), "{:?}", f.view3d.hands.now());
    let open = closet(&f).indices.len();
    assert!(open > shut, "{open} and {shut}: there are clothes in it");
    assert!(Arc::ptr_eq(&doc, &f.session.state().unwrap().doc), "nothing is changed in the drawing");
    // The house around it is the one it was, and nobody lost the floor.
    assert!((f.view3d.view.camera().eye().xy() - bidcad_engine::geom::Vec2::new(2.0, 2.6)).len() < 0.05);
    // The walk ends: closed, and its inside is gone.
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams::default()));
    frames(&mut f, 1.5);
    assert!(f.view3d.hands.now().iter().all(|s| *s == 0.0));
    assert_eq!(closet(&f).indices.len(), shut);
    assert!(!f.view3d.wishes.remake && !f.view3d.hands.moving());
    // The page has been told where the camera went: then nothing is left to do.
    f.after_frame();
    assert!(!f.wants_frame(), "and it rests");
}

#[test]
fn hands3d_a_drawn_change_wins_over_what_was_opened_on_foot() {
    let (mut f, front) = before_the_closet();
    let at = px(&f, front.x - 0.2, front.y, front.z);
    click(&mut f, at);
    frames(&mut f, 1.5);
    let h = f.session.doc().unwrap().model.iter().find_map(|e| match &e.kind {
        EntityKind::Model3d(m) if matches!(&m.shape, Shape3d::Component { .. }) => Some(e.handle),
        _ => None,
    });
    exec(&mut f, "model3d.open", json!({"object": format!("{:X}", h.unwrap().0), "share": 0.5, "all": true}));
    frames(&mut f, 1.5);
    let now = f.view3d.hands.now();
    assert!(now.iter().any(|s| (*s - 0.5).abs() < 1e-9) && now.iter().all(|s| *s <= 0.5), "{now:?}");
    exec(&mut f, "undo", json!({}));
    frames(&mut f, 1.5);
    assert!(f.view3d.hands.now().iter().all(|s| *s == 0.0), "{:?}", f.view3d.hands.now());
}

#[test]
fn hands3d_a_lamp_gives_light_when_it_is_switched_on() {
    let (mut f, _) = house();
    exec(&mut f, "component", json!({"id": "lamp.floor", "at": [2.0, 4.0], "params": {"on": 0}}));
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    stand(&mut f, 2.0, 2.8, 0.0);
    frames(&mut f, 0.5);
    let lights = |f: &Facade| f.view3d.view.scene().lights.iter().map(|l| l.power).sum::<f64>();
    let dark = lights(&f);
    let at = px(&f, 2.0, 4.0, 0.9);
    assert_eq!(hint(&mut f, at).unwrap().act, p::HandAct::SwitchOn);
    click(&mut f, at);
    frames(&mut f, 1.0);
    assert!(lights(&f) > dark, "{} and {dark}", lights(&f));
    assert_eq!(hint(&mut f, at).unwrap().act, p::HandAct::SwitchOff);
    click(&mut f, at);
    frames(&mut f, 1.0);
    assert_eq!(lights(&f), dark);
}
