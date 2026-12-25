//! The handle on what is selected, natively: a table and a tower in metres.

use bidcad_protocol::{self as p, ExtRequest, PointerKind::*, Request};
use bidcad_render_gpu::handle::{Axis, Part};
use serde_json::{Value, json};

use super::*;
use crate::view3d::tests::*;

const RING: Part = Part::Turn(Axis::Z);

fn select(f: &mut Facade, handles: &[&str]) {
    ok(f, Request::SelectionSet(p::HandlesParams { handles: handles.iter().map(|h| (*h).to_string()).collect() }));
    go(f);
}

fn go(f: &mut Facade) {
    let now = f.view3d.clock + 1000.0;
    f.frame(now);
    f.after_frame();
}

fn grip(f: &mut Facade) -> Option<Subject> {
    f.view3d.grips(&f.session, None).into_iter().next()
}

fn part(f: &mut Facade, part: Part) -> [f64; 2] {
    let on = grip(f).unwrap();
    on.grip.place(f.view3d.view.camera(), part).unwrap_or_else(|| panic!("{part:?} is not there"))
}

/// Where a point shows that is so far from the foot of what is selected, from where a part is taken.
fn beyond(f: &mut Facade, taken: Part, by: [f64; 3]) -> ([f64; 2], [f64; 2]) {
    let (from, on) = (part(f, taken), grip(f).unwrap());
    let (c, by) = (f.view3d.view.camera(), Vec3::new(by[0], by[1], by[2]));
    let at = on.grip.seat(c).unwrap();
    // The point of the part under the pointer, in the plane through the handle that has the way it goes.
    let (r, n) = (Eye::ray(c, from), by.cross(c.towards(at).cross(by)));
    let taken = r.origin + r.dir * ((at - r.origin).dot(n) / r.dir.dot(n));
    (from, c.project(taken + by).unwrap().0)
}

fn corner(f: &mut Facade, h: &str) -> [f64; 3] {
    let v = object(f, h);
    let b = &v["min"];
    [0, 1, 2].map(|i| b[i].as_f64().unwrap_or_else(|| panic!("{v}")))
}

fn object(f: &mut Facade, h: &str) -> Value {
    exec(f, "model3d.get", json!({ "handles": [h] }))["objects"][0].clone()
}

fn undo(f: &mut Facade) {
    let was = selection(f);
    exec(f, "undo", json!({}));
    let was: Vec<&str> = was.iter().map(String::as_str).collect();
    select(f, &was);
}

#[test]
fn what_is_selected_has_a_handle_and_nothing_else_has_one() {
    let (mut f, [a, b]) = facade();
    go(&mut f);
    assert!(f.view3d.view.handle().is_empty());
    select(&mut f, &[&a]);
    assert!(!f.view3d.view.handle().is_empty());
    let at = |f: &mut Facade| grip(f).unwrap().grip.at;
    assert_eq!(at(&mut f), Vec3::new(1.5, 1.0, 0.0));
    // Several have one, in their middle.
    select(&mut f, &[&a, &b]);
    assert_eq!(at(&mut f), Vec3::new(5.5, 1.0, 0.0));
    // A command has the pointer for itself, and whoever walks sees where they go.
    ok(&mut f, Request::CmdLine(p::TextParams { text: "line".into() }));
    go(&mut f);
    assert!(f.view3d.view.handle().is_empty());
    ok(&mut f, Request::CmdCancel);
    select(&mut f, &[&a]);
    assert!(!f.view3d.view.handle().is_empty());
    ext(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() })).unwrap();
    go(&mut f);
    assert!(f.view3d.view.handle().is_empty());
}

#[test]
fn an_arrow_moves_it_in_one_step_and_undo_takes_it_back() {
    let (mut f, [a, b]) = facade();
    select(&mut f, &[&a]);
    let builds = f.view3d.making.builds;
    let (from, to) = beyond(&mut f, Part::Move(Axis::X), [2.0, 0.0, 0.0]);
    pointer(&mut f, Down, from, 0);
    pointer(&mut f, Move, [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0], -1);
    pointer(&mut f, Move, to, -1);
    go(&mut f);
    // It is there at once, and nothing was made anew or written.
    assert!(f.view3d.view.carries());
    let h = bidcad_engine::doc::Handle(u64::from_str_radix(&a, 16).unwrap());
    let x = f.view3d.view.bounds_of(&[h]).unwrap().0.x;
    assert!((1.7..2.4).contains(&x), "{x}");
    assert_eq!((f.view3d.making.builds, corner(&mut f, &a)), (builds, [0.0; 3]));
    pointer(&mut f, Up, to, 0);
    go(&mut f);
    let now = corner(&mut f, &a);
    assert!((now[0] - x).abs() < 1e-5 && now[1] == 0.0 && now[2] == 0.0, "{now:?} {x}");
    // Steps people count in, and not what a pixel happens to be.
    assert!((now[0] * 1000.0 - (now[0] * 1000.0).round()).abs() < 1e-9, "{now:?}");
    assert!(!f.view3d.view.carries() && f.view3d.making.builds > builds);
    assert_eq!((selection(&f), corner(&mut f, &b)[0]), (vec![a.clone()], 10.0));
    undo(&mut f);
    assert_eq!(corner(&mut f, &a), [0.0; 3]);
}

#[test]
fn up_and_freely_on_the_floor() {
    let (mut f, [a, _]) = facade();
    select(&mut f, &[&a]);
    let (from, to) = beyond(&mut f, Part::Move(Axis::Z), [0.0, 0.0, 1.0]);
    drag(&mut f, 0, from, to);
    let now = corner(&mut f, &a);
    assert!(now[0] == 0.0 && now[1] == 0.0 && now[2] > 0.7 && now[2] < 1.4, "{now:?}");
    undo(&mut f);
    let (from, to) = beyond(&mut f, Part::Free, [1.0, -2.0, 0.0]);
    drag(&mut f, 0, from, to);
    let now = corner(&mut f, &a);
    assert!((now[0] - 1.0).abs() < 0.1 && (now[1] + 2.0).abs() < 0.1 && now[2] == 0.0, "{now:?}");
}

#[test]
fn the_ring_turns_it_by_fifteen_degrees_about_its_middle() {
    let (mut f, [a, _]) = facade();
    select(&mut f, &[&a]);
    // A quarter of the ring: from its place next to the eye round to the right.
    let on = grip(&mut f).unwrap();
    let c = f.view3d.view.camera();
    let seat = on.grip.seat(c).unwrap();
    let unit = c.pixel_size(c.depth(seat));
    let ring = |deg: f64| c.project(seat + Vec3::new(deg.to_radians().cos(), deg.to_radians().sin(), 0.0) * (102.0 * unit)).unwrap().0;
    let way: Vec<[f64; 2]> = (0..=9).map(|i| ring(225.0 + 10.0 * f64::from(i))).collect();
    pointer(&mut f, Down, way[0], 0);
    way.iter().for_each(|q| {
        pointer(&mut f, Move, *q, -1);
    });
    pointer(&mut f, Up, way[9], 0);
    go(&mut f);
    // 3 x 2 about (1.5, 1) is 2 x 3 now.
    let now = corner(&mut f, &a);
    assert!((now[0] - 0.5).abs() < 1e-9 && (now[1] + 0.5).abs() < 1e-9, "{now:?}");
    let v = object(&mut f, &a);
    assert_eq!(v["rotation"].as_f64().map(f64::round), Some(90.0), "{v}");
    undo(&mut f);
    assert_eq!(corner(&mut f, &a), [0.0; 3]);
}

#[test]
fn escape_puts_it_back_and_it_stays_selected() {
    let (mut f, [a, _]) = facade();
    select(&mut f, &[&a]);
    let before = Arc::clone(&f.session.state().unwrap().doc);
    for by_key in [true, false] {
        let (from, to) = beyond(&mut f, Part::Move(Axis::Y), [0.0, 2.0, 0.0]);
        pointer(&mut f, Down, from, 0);
        pointer(&mut f, Move, to, -1);
        assert!(f.view3d.view.carries());
        if by_key {
            key(&mut f, "Escape")
        } else {
            drop(ok(&mut f, Request::CmdCancel))
        }
        assert!(!f.view3d.view.carries() && !f.view3d.hold.held());
        // The button is still down: nothing comes of it any more.
        pointer(&mut f, Move, [to[0] + 60.0, to[1]], -1);
        pointer(&mut f, Up, [to[0] + 60.0, to[1]], 0);
        assert_eq!((selection(&f), corner(&mut f, &a)), (vec![a.clone()], [0.0; 3]));
    }
    // Without a selection there is nothing to pull.
    let (from, to) = beyond(&mut f, Part::Move(Axis::Y), [0.0, 2.0, 0.0]);
    pointer(&mut f, Down, from, 0);
    pointer(&mut f, Move, to, -1);
    select(&mut f, &[]);
    assert!(!f.view3d.view.carries());
    pointer(&mut f, Up, to, 0);
    assert_eq!(corner(&mut f, &a), [0.0; 3]);
    assert!(Arc::ptr_eq(&f.session.state().unwrap().doc, &before), "the drawing never changed");
}

fn key(f: &mut Facade, k: &str) {
    let v = json!({ "kind": "down", "key": k, "code": k, "modifiers": { "shift": false, "ctrl": false, "alt": false }, "repeat": false });
    ok(f, Request::InputKey(serde_json::from_value::<p::KeyEvent>(v).unwrap()));
}

#[test]
fn a_click_on_the_handle_is_for_what_is_behind_it() {
    let (mut f, [a, b]) = facade();
    select(&mut f, &[&a]);
    // The tower is not under it, the table is.
    let q = part(&mut f, Part::Free);
    click(&mut f, q);
    assert_eq!(selection(&f), std::slice::from_ref(&a));
    let top = px(&f, 10.5, 0.5, 5.0);
    click(&mut f, top);
    assert_eq!(selection(&f), [a.clone(), b]);
    // The pointer on a part lights it up and leaves alone what is behind it.
    select(&mut f, &[&a]);
    let plain = f.view3d.view.handle().clone();
    let q = part(&mut f, RING);
    pointer(&mut f, Move, q, -1);
    assert!(*f.view3d.view.handle() != plain && f.view3d.input.hovered.is_none());
    pointer(&mut f, Move, [5.0, 5.0], -1);
    assert!(*f.view3d.view.handle() == plain);
}

#[test]
fn a_finger_takes_it_and_another_one_changes_nothing() {
    let (mut f, [a, _]) = facade();
    select(&mut f, &[&a]);
    let touch = |f: &mut Facade, kind, at: [f64; 2], id: i32| {
        let e = p::PointerEvent { pointer: Some(p::PointerType::Touch), pointer_id: Some(id), ..event(kind, at, 0) };
        send(f, e);
    };
    let pose = f.view3d.view.camera().pose();
    let (from, to) = beyond(&mut f, Part::Move(Axis::X), [1.0, 0.0, 0.0]);
    // A bit beside it: a finger is not a needle.
    let from = [from[0], from[1] + 12.0];
    touch(&mut f, Down, from, 1);
    touch(&mut f, Move, to, 1);
    touch(&mut f, Down, [30.0, 30.0], 2);
    touch(&mut f, Move, [300.0, 300.0], 2);
    touch(&mut f, Up, [300.0, 300.0], 2);
    touch(&mut f, Up, to, 1);
    assert!(corner(&mut f, &a)[0] > 0.5);
    assert_eq!(f.view3d.view.camera().pose(), pose, "the view stays");
    undo(&mut f);
    // Beside the handle a finger turns the view as ever.
    touch(&mut f, Down, [40.0, 500.0], 1);
    touch(&mut f, Move, [100.0, 500.0], 1);
    touch(&mut f, Move, [140.0, 500.0], 1);
    touch(&mut f, Up, [140.0, 500.0], 1);
    assert!(f.view3d.view.camera().pose() != pose);
}

#[test]
fn several_turn_about_their_common_middle() {
    let (mut f, [a, b]) = facade();
    select(&mut f, &[&a, &b]);
    let on = grip(&mut f).unwrap();
    let mut h = Held {
        flat: false,
        metres: 1.0,
        pull: Pull::new(&on.grip, f.view3d.view.camera(), RING, [400.0, 300.0]).unwrap(),
        on,
        from: [0.0; 2],
        finger: None,
        moved: true,
        by: [180.0, 0.0],
        size: None,
        asks: false,
        text: None,
        way: None,
        copy: false,
        caught: Vec::new(),
        near: None,
        ghost: Vec::new(),
        body: None,
        with: None,
        room: None,
    };
    let (id, ask) = h.command(1.0).unwrap();
    assert_eq!((id, ask["at"].clone()), ("3drotate", json!([5.5, 1.0, 0.0])));
    exec(&mut f, id, ask);
    let (a, b) = (corner(&mut f, &a), corner(&mut f, &b));
    assert!((a[0] - 8.0).abs() < 1e-9 && b[0].abs() < 1e-9, "{a:?} {b:?}");
    h.by = [0.0; 2];
    assert!(h.command(1.0).is_none(), "nothing came of it");
}

#[test]
fn numbers_are_written_the_way_people_do() {
    let s: Vec<f64> = [0.003, 0.0004, 0.05, 0.051, 7.0, 1.0, 1234.0].map(step).to_vec();
    assert_eq!(s, [0.005, 0.0005, 0.05, 0.1, 10.0, 1.0, 2000.0]);
    assert_eq!((rounded(0.30000000000000004, 0.1), rounded(-0.01, 0.1), rounded(1234.4, 5.0)), (0.3, 0.0, 1235.0));
    assert!(step(f64::NAN).is_finite() && step(0.0) > 0.0 && step(f64::INFINITY).is_finite());
    let _: Value = json!(rounded(0.1 + 0.2, 0.05));
}

fn typed(f: &mut Facade, keys: &str) {
    keys.chars().for_each(|c| key(f, &c.to_string()));
}

/// Pull a part of the handle on what is selected and keep it in the hand.
/// Where the pointer is then.
fn take(f: &mut Facade, taken: Part, by: [f64; 3], modifiers: p::Modifiers) -> [f64; 2] {
    let (from, to) = beyond(f, taken, by);
    pointer(f, Down, from, 0);
    send(f, p::PointerEvent { modifiers, ..event(Move, to, -1) });
    to
}

fn hint(f: &Facade) -> p::HandleHint {
    f.view3d.handle_hint().unwrap()
}

#[test]
fn a_number_typed_is_exactly_that_number() {
    let (mut f, [a, _]) = facade();
    select(&mut f, &[&a]);
    for (by, text, at) in
        [([2.0, 0.0, 0.0], "1.23457", 1.23457), ([-2.0, 0.0, 0.0], "0,7", -0.7), ([-2.0, 0.0, 0.0], "+30cm", 0.3), ([1.0, 0.0, 0.0], "-2", -2.0)]
    {
        take(&mut f, Part::Move(Axis::X), by, Default::default());
        typed(&mut f, text);
        assert_eq!((hint(&f).text.as_deref(), hint(&f).by), (Some(text), Some(vec![at])));
        // The pointer may go on: the number counts.
        pointer(&mut f, Move, [400.0, 300.0], -1);
        key(&mut f, "Enter");
        assert_eq!(corner(&mut f, &a), [at, 0.0, 0.0], "{text}");
        pointer(&mut f, Up, [400.0, 300.0], 0);
        assert_eq!(corner(&mut f, &a), [at, 0.0, 0.0], "letting go does nothing more");
        undo(&mut f);
    }
    // Nonsense is shown as such, and what the pointer says counts until it is a number.
    take(&mut f, Part::Move(Axis::X), [2.0, 0.0, 0.0], Default::default());
    typed(&mut f, "1x");
    assert!(hint(&f).wrong && hint(&f).by.unwrap()[0] > 1.0);
    key(&mut f, "Backspace");
    assert_eq!(hint(&f).by, Some(vec![1.0]));
    ok(&mut f, Request::CmdCancel);
    pointer(&mut f, Up, [400.0, 300.0], 0);
    assert_eq!(corner(&mut f, &a), [0.0; 3]);
    // An angle, and two numbers in a plane.
    let q = part(&mut f, RING);
    pointer(&mut f, Down, q, 0);
    pointer(&mut f, Move, [q[0] + 30.0, q[1]], -1);
    typed(&mut f, "90");
    key(&mut f, "Enter");
    assert_eq!(object(&mut f, &a)["rotation"].as_f64().map(f64::round), Some(90.0));
    undo(&mut f);
    take(&mut f, Part::Free, [1.0, 1.0, 0.0], Default::default());
    typed(&mut f, "1.5,-0.25");
    key(&mut f, "Enter");
    assert_eq!(corner(&mut f, &a), [1.5, -0.25, 0.0]);
}

#[test]
fn it_comes_to_its_neighbour_unless_somebody_wants_it_free() {
    let (mut f, [a, b]) = facade();
    select(&mut f, &[&a]);
    // The table ends at 3, the tower begins at 10.
    take(&mut f, Part::Move(Axis::X), [6.96, 0.0, 0.0], Default::default());
    let h = hint(&f);
    assert!(h.caught && h.by == Some(vec![7.0]), "{h:?}");
    pointer(&mut f, Up, [0.0; 2], 0);
    undo(&mut f);
    let free = p::Modifiers { ctrl: true, ..Default::default() };
    take(&mut f, Part::Move(Axis::X), [6.9637, 0.0, 0.0], free);
    let h = hint(&f);
    assert!(!h.caught && h.by.as_ref().is_some_and(|b| (b[0] - 6.9637).abs() < 1e-4), "{h:?}");
    ok(&mut f, Request::CmdCancel);
    pointer(&mut f, Up, [0.0; 2], 0);
    // On top of it, from above.
    exec(&mut f, "3dmove", json!({ "handles": [a], "by": [10, 0, 6] }));
    select(&mut f, &[&a]);
    take(&mut f, Part::Move(Axis::Z), [0.0, 0.0, -1.03], Default::default());
    assert_eq!((hint(&f).caught, hint(&f).by), (true, Some(vec![-1.0])));
    assert_eq!(corner(&mut f, &b), [10.0, 0.0, 0.0]);
}

#[test]
fn alt_or_c_moves_a_copy() {
    let (mut f, [a, _]) = facade();
    for by_key in [false, true] {
        select(&mut f, &[&a]);
        take(&mut f, Part::Move(Axis::Y), [0.0, -3.0, 0.0], p::Modifiers { alt: !by_key, ..Default::default() });
        if by_key {
            key(&mut f, "c");
        }
        assert!(hint(&f).copy && !f.view3d.hold.ghost().is_empty());
        typed(&mut f, "3");
        key(&mut f, "Enter");
        pointer(&mut f, Up, [0.0; 2], 0);
        let new = selection(&f);
        assert!(new.len() == 1 && new[0] != a, "the copy is selected: {new:?}");
        assert_eq!((corner(&mut f, &a), corner(&mut f, &new[0])), ([0.0; 3], [0.0, -3.0, 0.0]));
        exec(&mut f, "undo", json!({}));
        go(&mut f);
        exec(&mut f, "model3d.get", json!({ "handles": [a] }));
        assert_eq!(f.session.doc().unwrap().model.iter().count(), 2, "one step");
    }
}

fn ask(f: &mut Facade, q: Value) {
    ext(f, ExtRequest::View3dHandle(serde_json::from_value(q).unwrap())).unwrap();
    go(f);
}

#[test]
fn a_click_on_a_part_asks_for_a_number() {
    let (mut f, [a, _]) = facade();
    select(&mut f, &[&a]);
    for (act, at) in [("done", 0.5), ("drop", 0.0)] {
        let q = part(&mut f, Part::Move(Axis::Y));
        click(&mut f, q);
        assert!(hint(&f).asks.is_some() && !f.view3d.hold.held());
        ask(&mut f, json!({ "text": "0.5" }));
        assert!(f.view3d.view.carries() && hint(&f).by == Some(vec![0.5]));
        ask(&mut f, json!({ "act": act }));
        assert_eq!((selection(&f), corner(&mut f, &a)), (vec![a.clone()], [0.0, at, 0.0]));
        assert!(!f.view3d.view.carries() && f.view3d.handle_hint().is_none_or(|h| h.asks.is_none()));
        undo(&mut f);
    }
    exec(&mut f, "undo", json!({}));
}

#[test]
fn the_parts_are_those_one_wants_and_along_the_object() {
    let (mut f, [a, _]) = facade();
    exec(&mut f, "3drotate", json!({ "handles": [a], "angle": 30 }));
    select(&mut f, &[&a]);
    let has = |f: &mut Facade, q: Part| grip(f).is_some_and(|h| h.grip.place(f.view3d.view.camera(), q).is_some());
    for (mode, moves, turns) in [("select", false, false), ("move", true, false), ("turn", false, true), ("all", true, true)] {
        ask(&mut f, json!({ "mode": mode }));
        assert_eq!((has(&mut f, Part::Move(Axis::X)), has(&mut f, RING)), (moves, turns), "{mode}");
    }
    // What was under the pointer is not told of any more when it is gone.
    let at = part(&mut f, RING);
    pointer(&mut f, Move, at, -1);
    assert_eq!(hint(&f).part, p::HandlePart::TurnZ);
    f.handle3d(&p::Handle3dParams { mode: Some(p::HandleMode::Move), ..Default::default() }).unwrap();
    assert!(f.cursor.as_ref().unwrap().handle.is_none());
    ask(&mut f, json!({ "mode": "all", "ownAxes": true }));
    take(&mut f, Part::Move(Axis::X), [2.0, 1.0, 0.0], Default::default());
    typed(&mut f, "2");
    let before = corner(&mut f, &a);
    key(&mut f, "Enter");
    let now = corner(&mut f, &a);
    let (s, c) = 30f64.to_radians().sin_cos();
    assert!((now[0] - before[0] - 2.0 * c).abs() < 1e-9 && (now[1] - before[1] - 2.0 * s).abs() < 1e-9, "{now:?}");
}

/// A camera that looks north from the south of the table.
fn with_camera(f: &mut Facade) -> String {
    let v = exec(f, "camera", json!({ "name": "Kitchen", "from": [1, -4, 2], "to": [1, 4, 2] }));
    let h = v["handle"].as_str().unwrap().to_string();
    ext(f, ExtRequest::View3dOptions(p::View3dOptions { cameras: p::Cameras3d::All, ..Default::default() })).unwrap();
    select(f, &[&h]);
    h
}

/// Where a camera is and what it looks at.
fn camera_at(f: &mut Facade, h: &str) -> ([f64; 3], [f64; 3]) {
    let b = f.view3d.body_of(&f.session, Who::Saved(Handle::parse_hex(h).unwrap())).unwrap();
    let tidy = |v: Vec3| [v.x, v.y, v.z].map(|c| (c * 1e9).round() / 1e9 + 0.0);
    (tidy(b.eye), tidy(b.target))
}

#[test]
fn a_camera_has_a_handle_for_its_place_and_one_for_what_it_looks_at() {
    let (mut f, _) = facade();
    let h = with_camera(&mut f);
    let was = camera_at(&mut f, &h);
    let on: Vec<On> = f.view3d.grips(&f.session, None).into_iter().map(|q| q.on).collect();
    assert!(matches!(on.as_slice(), [On::Camera(What::Eye(_)), On::Camera(What::Target(_))]), "{on:?}");
    // Its place goes with what it looks at or without: as the drag of its point does.
    take(&mut f, Part::Move(Axis::Z), [0.0, 0.0, 1.0], Default::default());
    typed(&mut f, "0.123");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    let now = camera_at(&mut f, &h);
    assert!((now.0[2] - 2.123).abs() < 1e-9 && (now.0[0], now.0[1]) == (was.0[0], was.0[1]), "{now:?}");
    undo(&mut f);
    assert_eq!(camera_at(&mut f, &h), was);
    // It turns about itself: a quarter to the left looks west.
    let q = part(&mut f, RING);
    pointer(&mut f, Down, q, 0);
    pointer(&mut f, Move, [q[0] + 30.0, q[1]], -1);
    typed(&mut f, "+90");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    let (eye, to) = camera_at(&mut f, &h);
    assert_eq!(eye, was.0);
    assert!(to[0] < eye[0] - 1.0 && (to[1] - eye[1]).abs() < 1e-6, "{to:?}");
    undo(&mut f);
    // Escape leaves it as it was.
    take(&mut f, Part::Move(Axis::X), [1.0, 0.0, 0.0], Default::default());
    key(&mut f, "Escape");
    pointer(&mut f, Up, [0.0; 2], 0);
    assert_eq!((camera_at(&mut f, &h), selection(&f)), (was, vec![h]));
}

#[test]
fn a_camera_never_tilts_over() {
    let (mut f, _) = facade();
    let h = with_camera(&mut f);
    let q = part(&mut f, Part::Turn(Axis::X));
    pointer(&mut f, Down, q, 0);
    pointer(&mut f, Move, [q[0], q[1] - 30.0], -1);
    typed(&mut f, "+200");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    let (eye, to) = camera_at(&mut f, &h);
    let v = Vec3::new(to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]);
    assert!(v.y > 0.0 && (v.z / v.len()).asin().to_degrees() > 88.0, "{v:?}");
}

/// Two walls with a corner at (5, 6), a door in the first and a window beside it.
fn walls(f: &mut Facade) -> [String; 2] {
    let mut wall = |a: [f64; 2], b: [f64; 2]| {
        exec(f, "wall", json!({ "points": [a, b], "thickness": 0.2, "height": 2.7 }))["handles"][0].as_str().unwrap().to_string()
    };
    let l = [wall([0.0, 6.0], [5.0, 6.0]), wall([5.0, 6.0], [5.0, 10.0])];
    exec(f, "door", json!({ "wall": l[0], "offset": 1.0, "width": 0.9 }));
    exec(f, "window", json!({ "wall": l[0], "offset": 3.0, "width": 1.0, "sill": 0.9, "height": 1.2 }));
    exec(f, "view3d.camera", json!({ "eye": [2.5, -4, 4], "target": [2.5, 6, 1] }));
    go(f);
    go(f);
    l
}

fn openings(f: &mut Facade, h: &str) -> Vec<(f64, f64)> {
    let v = exec(f, "opening.list", json!({ "wall": h }));
    v["openings"].as_array().unwrap().iter().map(|o| (o["offset"].as_f64().unwrap(), o["sill"].as_f64().unwrap())).collect()
}

#[test]
fn a_door_slides_along_its_wall_and_does_not_leave_it() {
    let (mut f, _) = facade();
    let [a, _] = walls(&mut f);
    let at = px(&f, 1.45, 5.9, 1.0);
    click(&mut f, at);
    assert_eq!((selection(&f), grip(&mut f).unwrap().on), (vec![a.clone()], On::Opening(Handle::parse_hex(&a).unwrap(), 0)));
    let grips = f.session.grips_of(Handle::parse_hex(&a).unwrap()).unwrap().len();
    assert!(f.grips3d().len() < grips, "its own grips are not under the arrow");
    assert_eq!(grip(&mut f).unwrap().grip.at, Vec3::new(1.45, 6.0, 0.0));
    take(&mut f, Part::Move(Axis::X), [0.5, 0.0, 0.0], Default::default());
    typed(&mut f, "0.4");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    go(&mut f);
    assert_eq!(openings(&mut f, &a), [(1.4, 0.0), (3.0, 0.9)]);
    // It is still the one in the hand; the window stops it, and so does the end of the wall.
    for (by, to) in [(4.0, 2.1), (-4.0, 0.0)] {
        let at = take(&mut f, Part::Move(Axis::X), [by, 0.0, 0.0], Default::default());
        assert!(hint(&f).caught);
        pointer(&mut f, Up, at, 0);
        go(&mut f);
        let now = openings(&mut f, &a)[0].0;
        assert!((now - to).abs() < 1e-9, "{now} {to}");
    }
    exec(&mut f, "undo", json!({}));
    go(&mut f);
    assert!((openings(&mut f, &a)[0].0 - 2.1).abs() < 1e-9, "one step each");
    // A window goes up as well, but not out of the wall.
    let at = px(&f, 3.5, 5.9, 1.5);
    select(&mut f, &[]);
    click(&mut f, at);
    let at = take(&mut f, Part::Move(Axis::Z), [0.0, 0.0, 3.0], Default::default());
    pointer(&mut f, Up, at, 0);
    assert!((openings(&mut f, &a)[1].1 - 1.5).abs() < 1e-9, "{:?}", openings(&mut f, &a));
    // The wall itself, clicked where it is only wall.
    let at = px(&f, 0.3, 5.9, 2.5);
    select(&mut f, &[]);
    click(&mut f, at);
    assert!(matches!(grip(&mut f).unwrap().on, On::Things(_)));
}

#[test]
fn a_wall_takes_its_corner_along_while_it_is_pulled() {
    let (mut f, _) = facade();
    let [a, b] = walls(&mut f);
    select(&mut f, &[&a]);
    take(&mut f, Part::Move(Axis::Y), [0.0, -1.0, 0.0], Default::default());
    typed(&mut f, "1");
    let h = Handle::parse_hex(&b).unwrap();
    let low = f.view3d.view.bounds_of(&[h]).unwrap().0.y;
    assert!((low - 4.9).abs() < 0.11, "the corner is seen where it will be: {low}");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    go(&mut f);
    let now = f.view3d.view.bounds_of(&[h]).unwrap().0.y;
    assert!((now - low).abs() < 0.11, "{now} {low}");
    assert_eq!(openings(&mut f, &a), [(1.0, 0.0), (3.0, 0.9)]);
}

#[test]
fn a_lamp_is_aimed_by_what_it_shines_at() {
    let (mut f, _) = facade();
    let v = exec(&mut f, "light", json!({ "kind": "spot", "at": [5, -3, 4], "target": [5, 1, 0], "power": 20 }));
    exec(&mut f, "view3d.camera", json!({ "eye": [1, -9, 6], "target": [5, 0, 1] }));
    go(&mut f);
    let h = v["handle"].as_str().unwrap().to_string();
    select(&mut f, &[&h]);
    let on: Vec<On> = f.view3d.grips(&f.session, None).into_iter().map(|q| q.on).collect();
    let id = Handle::parse_hex(&h).unwrap();
    assert_eq!(on, [On::Things(vec![id]), On::Aim(id)]);
    let aim = f.view3d.grips(&f.session, None).pop().unwrap();
    let from = aim.grip.place(f.view3d.view.camera(), Part::Move(Axis::X)).unwrap();
    pointer(&mut f, Down, from, 0);
    pointer(&mut f, Move, [from[0] + 60.0, from[1]], -1);
    typed(&mut f, "+2");
    assert!(f.view3d.view.carries());
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    let to = f.view3d.aim_held(&f.session, None).unwrap().grip.at;
    assert!((to - Vec3::new(7.0, 1.0, 0.0)).len() < 1e-6, "{to:?}");
    assert!((Vec3::new(5.0, -3.0, 4.0) - f.view3d.grips(&f.session, None)[0].grip.at).len() < 0.5, "the lamp stays");
}

/// The same drawing as the plan.
fn plan(f: &mut Facade) {
    exec(f, "view3d", json!({ "on": false }));
    exec(f, "zoom", json!({ "mode": "center", "center": [2, 0], "height": 24 }));
    let now = f.view3d.clock + 1000.0;
    f.frame(now);
}

fn eye_flat(f: &Facade) -> FlatEye {
    FlatEye::of(&f.session, f.view3d.metres_of(&f.session)).unwrap()
}

/// Pull a part of the handle over the plan, metres.
fn take_flat(f: &mut Facade, taken: Part, by: [f64; 2]) -> [f64; 2] {
    let eye = eye_flat(f);
    let on = f.view3d.grips(&f.session, Some(eye)).remove(0);
    let from = on.grip.place(&eye, taken).unwrap();
    let to = [from[0] + by[0] / eye.pixel, from[1] - by[1] / eye.pixel];
    pointer(f, Down, from, 0);
    pointer(f, Move, to, -1);
    to
}

#[test]
fn a_line_of_the_plan_is_moved_copied_and_turned() {
    let (mut f, _) = facade();
    plan(&mut f);
    let h = exec(&mut f, "line", json!({ "points": [[0, -4], [4, -4]] }));
    let h = h["handle"].as_str().or_else(|| h["handles"][0].as_str()).unwrap_or_else(|| panic!("{h}")).to_string();
    let ends = |f: &Facade, h: &str| match &f.session.doc().unwrap().entity(Handle::parse_hex(h).unwrap()).unwrap().kind {
        EntityKind::Line(l) => [l.a.x, l.a.y, l.b.x, l.b.y].map(|v| (v * 1e9).round() / 1e9),
        k => panic!("{k:?}"),
    };
    select(&mut f, &[&h]);
    assert_eq!(f.renderer.handle.grips.len(), 1);
    take_flat(&mut f, Part::Move(Axis::Y), [0.0, 1.5]);
    let drag = f.plan_drag().unwrap().0;
    assert_eq!((drag.handles.len(), drag.matrix.e), (1, 0.0));
    assert!(drag.matrix.f > 1.0 && f.renderer.handle.held.is_some());
    typed(&mut f, "1.25");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    assert_eq!((ends(&f, &h), selection(&f)), ([0.0, -2.75, 4.0, -2.75], vec![h.clone()]));
    undo(&mut f);
    assert_eq!(ends(&f, &h), [0.0, -4.0, 4.0, -4.0]);
    // Escape puts it back.
    let to = take_flat(&mut f, Part::Plane(Axis::Z), [1.0, 1.0]);
    ok(&mut f, Request::CmdCancel);
    pointer(&mut f, Up, to, 0);
    assert_eq!((ends(&f, &h), selection(&f)), ([0.0, -4.0, 4.0, -4.0], vec![h.clone()]));
    // A copy, and a quarter of a turn about its middle.
    take_flat(&mut f, Part::Move(Axis::X), [1.0, 0.0]);
    key(&mut f, "c");
    typed(&mut f, "6");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    let new = selection(&f);
    assert_eq!((ends(&f, &h), ends(&f, &new[0])), ([0.0, -4.0, 4.0, -4.0], [6.0, -4.0, 10.0, -4.0]));
    select(&mut f, &[&h]);
    take_flat(&mut f, RING, [0.0, 1.0]);
    typed(&mut f, "90");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    assert_eq!(ends(&f, &h), [2.0, -6.0, 2.0, -2.0]);
}

#[test]
fn over_the_plan_a_click_is_for_what_is_under_the_handle() {
    let (mut f, [a, _]) = facade();
    plan(&mut f);
    select(&mut f, &[&a]);
    let eye = eye_flat(&f);
    let on = f.view3d.grips(&f.session, Some(eye)).remove(0);
    let at = on.grip.place(&eye, Part::Move(Axis::Y)).unwrap();
    click(&mut f, at);
    assert!(f.session.pending_window.is_some(), "a selection window begins there as anywhere");
    assert_eq!(corner(&mut f, &a), [0.0; 3]);
    // While a command asks for something it is out of the way.
    ok(&mut f, Request::CmdCancel);
    select(&mut f, &[&a]);
    ok(&mut f, Request::CmdLine(p::TextParams { text: "line".into() }));
    go(&mut f);
    assert!(f.renderer.handle.grips.is_empty());
}

#[test]
fn a_thing_and_a_camera_are_moved_from_the_plan() {
    let (mut f, [a, _]) = facade();
    let v = exec(&mut f, "camera", json!({ "from": [4, -4, 1.6], "to": [0, 0, 1.6] }));
    let c = v["handle"].as_str().unwrap().to_string();
    ext(&mut f, ExtRequest::View3dOptions(p::View3dOptions { cameras: p::Cameras3d::All, ..Default::default() })).unwrap();
    plan(&mut f);
    select(&mut f, &[&a]);
    take_flat(&mut f, Part::Move(Axis::X), [-2.0, 0.0]);
    typed(&mut f, "0.123456");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    assert_eq!(corner(&mut f, &a), [-0.123456, 0.0, 0.0]);
    select(&mut f, &[&c]);
    let eye = eye_flat(&f);
    let on: Vec<On> = f.view3d.grips(&f.session, Some(eye)).into_iter().map(|q| q.on).collect();
    assert_eq!(on.len(), 2, "its place and what it looks at: {on:?}");
    take_flat(&mut f, Part::Move(Axis::Y), [0.0, -1.0]);
    typed(&mut f, "2");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    let EntityKind::Model3d(m) = &f.session.doc().unwrap().entity(Handle::parse_hex(&c).unwrap()).unwrap().kind else { panic!() };
    assert!((m.origin() - Vec3::new(4.0, -6.0, 1.6)).len() < 1e-9, "{:?}", m.origin());
}

#[test]
fn a_side_is_pulled_to_the_size_that_is_typed() {
    let (mut f, [a, b]) = facade();
    ask(&mut f, json!({ "mode": "size" }));
    select(&mut f, &[&a]);
    let top = |f: &mut Facade, h: &str| object(f, h)["max"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let on = grip(&mut f).unwrap().grip;
    assert!(!on.parts.any() && on.ends.is_some());
    let side = Part::Size(Axis::X, true);
    // A pull has round sizes, and the drawn object goes with it.
    let from = part(&mut f, side);
    let c = f.view3d.view.camera();
    let to = c.project(Vec3::new(4.02, 1.0, 0.5)).unwrap().0;
    pointer(&mut f, Down, from, 0);
    pointer(&mut f, Move, to, -1);
    let h = hint(&f);
    assert_eq!((h.part, h.size), (p::HandlePart::SizeX, Some(4.0)));
    let id = Handle::parse_hex(&a).unwrap();
    assert!((f.view3d.view.bounds_of(&[id]).unwrap().1.x - 4.0).abs() < 1e-3);
    // The size itself, and with a sign how much more.
    for (text, x) in [("2.345", 2.345), ("+0.5", 3.5), ("-1", 2.0)] {
        if !f.view3d.hold.held() {
            let from = part(&mut f, side);
            pointer(&mut f, Down, from, 0);
            pointer(&mut f, Move, [from[0] + 20.0, from[1]], -1);
        }
        typed(&mut f, text);
        assert_eq!(hint(&f).size, Some(x));
        key(&mut f, "Enter");
        pointer(&mut f, Up, [0.0; 2], 0);
        assert_eq!((corner(&mut f, &a), top(&mut f, &a)), ([0.0; 3], vec![x, 2.0, 1.0]), "{text}");
        undo(&mut f);
        assert_eq!(top(&mut f, &a), [3.0, 2.0, 1.0], "one step");
    }
    // Several have no size together, and there are no sides over the plan.
    select(&mut f, &[&a, &b]);
    assert!(grip(&mut f).unwrap().grip.ends.is_none());
}

#[test]
fn over_the_plan_of_a_drawing_without_3d_steps_and_turns_are_its_own() {
    // The 3D view was never open: nothing of it says how long a unit is.
    let mut f = Facade::default();
    f.renderer.draws3d = true;
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: W, height: H, dpr: 1.0 }));
    let h = exec(&mut f, "line", json!({ "points": [[100, 100], [300, 100]] }));
    let h = h["handle"].as_str().or_else(|| h["handles"][0].as_str()).unwrap().to_string();
    exec(&mut f, "zoom", json!({ "mode": "center", "center": [200, 100], "height": 600 }));
    let now = f.view3d.clock + 1000.0;
    f.frame(now);
    let k = f.view3d.metres_of(&f.session);
    assert!((k - 1.0).abs() > 0.1, "{k}");
    select(&mut f, &[&h]);
    take_flat(&mut f, Part::Move(Axis::X), [50.3 * k, 0.0]);
    let by = hint(&f).by.unwrap()[0];
    assert!((by / 5.0 - (by / 5.0).round()).abs() < 1e-9 && (by - 50.3).abs() < 6.0, "{by}");
    ok(&mut f, Request::CmdCancel);
    pointer(&mut f, Up, [10.0; 2], 0);
    take_flat(&mut f, RING, [0.0, 10.0 * k]);
    typed(&mut f, "90");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    let EntityKind::Line(l) = &f.session.doc().unwrap().entity(Handle::parse_hex(&h).unwrap()).unwrap().kind else { panic!() };
    assert_eq!([l.a.x, l.a.y, l.b.x, l.b.y].map(|v| (v * 1e6).round() / 1e6), [200.0, 0.0, 200.0, 200.0]);
}

/// A tour of two stops, seen from beside its way; what its keys are at.
fn with_tour(f: &mut Facade) -> String {
    let stops = json!([{ "from": [0, -4, 1.6], "to": [0, 9, 1.6], "seconds": 4 }, { "from": [6, -4, 1.6], "to": [0, 9, 1.6] }]);
    let h = exec(f, "model3d.tour.new", json!({ "stops": stops }))["handle"].as_str().unwrap().to_string();
    exec(f, "view3d.camera", json!({ "eye": [3, -16, 12], "target": [3, 0, 1] }));
    go(f);
    let q = p::Tour3dParams { tour: Some(h.clone()), look: Some(p::TourLook::Free), action: p::Tour3dAction::Show, ..Default::default() };
    ext(f, ExtRequest::View3dTour(q)).unwrap();
    go(f);
    h
}

fn stops(f: &mut Facade, h: &str) -> Vec<([f64; 3], [f64; 3], f64)> {
    let three = |v: &Value| [0, 1, 2].map(|i| (v[i].as_f64().unwrap() * 1e6).round() / 1e6);
    let v = exec(f, "model3d.tour.keys", json!({ "tour": h }));
    v["keys"].as_array().unwrap().iter().map(|k| (three(&k["position"]), three(&k["target"]), k["time"].as_f64().unwrap())).collect()
}

#[test]
fn a_stop_of_a_route_is_moved_and_turned_and_its_key_keeps_its_time() {
    let (mut f, _) = facade();
    let h = with_tour(&mut f);
    let at = px(&f, 6.0, -4.0, 1.6);
    click(&mut f, at);
    assert_eq!(f.view3d.tours.shown().unwrap().keys, [2]);
    let on: Vec<On> = f.view3d.grips(&f.session, None).into_iter().map(|q| q.on).collect();
    assert_eq!(on, [On::Camera(What::Eye(Who::Key(1))), On::Camera(What::Target(Who::Key(1)))]);
    take(&mut f, Part::Move(Axis::X), [-1.0, 0.0, 0.0], Default::default());
    assert!(f.view3d.view.peek().is_some(), "what it sees is in the picture");
    typed(&mut f, "1.25");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    go(&mut f);
    let first = ([0.0, -4.0, 1.6], [0.0, 9.0, 1.6], 0.0);
    assert_eq!(stops(&mut f, &h), [first, ([4.75, -4.0, 1.6], [0.0, 9.0, 1.6], 4.0)]);
    assert_eq!(f.view3d.tours.shown().unwrap().keys, [2], "it is still chosen");
    exec(&mut f, "undo", json!({}));
    go(&mut f);
    assert_eq!(stops(&mut f, &h)[1].0, [6.0, -4.0, 1.6]);
    // Its ring turns what it looks at, and nothing else.
    take(&mut f, RING, [1.0, 0.0, 0.0], Default::default());
    typed(&mut f, "90");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [0.0; 2], 0);
    go(&mut f);
    let turned = stops(&mut f, &h)[1];
    assert_eq!((turned.0, turned.2), ([6.0, -4.0, 1.6], 4.0));
    let way = [turned.1[0] - 6.0, turned.1[1] + 4.0];
    assert!((way[0] * -6.0 + way[1] * 13.0).abs() < 1e-4 && way[0] < 0.0, "a quarter of a turn to the left: {way:?}");
    exec(&mut f, "undo", json!({}));
    // The same from the plan.
    plan(&mut f);
    take_flat(&mut f, Part::Move(Axis::Y), [0.0, 1.0]);
    typed(&mut f, "2");
    key(&mut f, "Enter");
    pointer(&mut f, Up, [10.0; 2], 0);
    assert_eq!(stops(&mut f, &h), [first, ([6.0, -2.0, 1.6], [0.0, 9.0, 1.6], 4.0)]);
}

#[test]
fn beside_the_plan_the_number_is_asked_for_where_the_click_was() {
    let (mut f, [a, _]) = facade();
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: 1400.0, height: 700.0, dpr: 1.0 }));
    exec(&mut f, "view3d.split", json!({ "on": true }));
    exec(&mut f, "zoom", json!({ "mode": "center", "center": [1.5, 1], "height": 12 }));
    select(&mut f, &[&a]);
    go(&mut f);
    go(&mut f);
    let halves = f.halves.layout.unwrap();
    let at = part(&mut f, Part::Move(Axis::X));
    let at = [at[0] + halves.model.x, at[1] + halves.model.y];
    assert!(halves.model.x > 100.0);
    click(&mut f, at);
    let asks = f.told_handle().and_then(|h| h.asks).unwrap();
    assert!((asks[0] - at[0]).hypot(asks[1] - at[1]) < 2.0, "{asks:?} {at:?}");
}
