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

fn part(f: &mut Facade, part: Part) -> [f64; 2] {
    let on = f.view3d.grip(&f.session).unwrap();
    on.grip.place(f.view3d.view.camera(), part).unwrap_or_else(|| panic!("{part:?} is not there"))
}

/// Where a point shows that is so far from the foot of what is selected, from where a part is taken.
fn beyond(f: &mut Facade, taken: Part, by: [f64; 3]) -> ([f64; 2], [f64; 2]) {
    let (from, on) = (part(f, taken), f.view3d.grip(&f.session).unwrap());
    let (c, at) = (f.view3d.view.camera(), on.grip.at);
    let (a, b) = (c.project(at).unwrap().0, c.project(at + Vec3::new(by[0], by[1], by[2])).unwrap().0);
    (from, [from[0] + b[0] - a[0], from[1] + b[1] - a[1]])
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
    let at = |f: &mut Facade| f.view3d.grip(&f.session).unwrap().grip.at;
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
    let on = f.view3d.grip(&f.session).unwrap();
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
    let on = f.view3d.grip(&f.session).unwrap();
    let mut h = Held {
        pull: Pull::new(&on.grip, f.view3d.view.camera(), RING, [400.0, 300.0]).unwrap(),
        on,
        from: [0.0; 2],
        finger: None,
        moved: true,
        by: [180.0, 0.0],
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
