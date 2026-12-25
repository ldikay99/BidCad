//! Cameras that are seen, chosen and dragged, natively.

use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ExtRequest, Request, ResultValue};
use bidcad_render_gpu::marks::Tone;
use serde_json::{Value, json};

use crate::Facade;

fn exec(f: &mut Facade, id: &str, params: Value) -> Value {
    let out = f.handle(1, Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params }), None).response;
    match out.ok {
        Some(ResultValue::Json(v)) => v,
        other => panic!("{id}: {other:?} {:?}", out.err),
    }
}

fn ext(f: &mut Facade, r: ExtRequest) {
    let out = f.handle_ext(1, r, None).response;
    assert!(out.err.is_none(), "{:?}", out.err);
}

fn go(f: &mut Facade, now: f64) {
    f.frame(now);
    f.after_frame();
}

/// A wall of 10 m in metres, and a tour of 4 s that goes through it, seen from above by who looks freely.
fn facade() -> (Facade, String) {
    let mut f = Facade::default();
    f.renderer.draws3d = true;
    let size = p::ResizeEvent { width: 800.0, height: 600.0, dpr: 1.0 };
    assert!(f.handle(1, Request::InputResize(size), None).response.err.is_none());
    exec(&mut f, "setvar", json!({"name": "INSUNITS", "value": 6}));
    exec(&mut f, "box", json!({"at": [-5, 2], "to": [5, 2.2], "height": 3}));
    let stops = json!([{ "from": [0, 0, 1.6], "to": [0, 9, 1.6], "seconds": 4 }, { "from": [0, 6, 1.6], "to": [0, 9, 1.6] }]);
    let v = exec(&mut f, "model3d.tour.new", json!({ "stops": stops }));
    let h = v["handle"].as_str().unwrap().to_string();
    exec(&mut f, "view3d", json!({"on": true}));
    exec(&mut f, "view3d.camera", json!({ "eye": [8, -8, 12], "target": [0, 3, 1] }));
    go(&mut f, 1000.0);
    let q = p::Tour3dParams { tour: Some(h.clone()), look: Some(p::TourLook::Free), action: p::Tour3dAction::Show, ..Default::default() };
    ext(&mut f, ExtRequest::View3dTour(q));
    go(&mut f, 1016.0);
    (f, h)
}

/// Every place of the way, and the corners of the wall, are in the picture.
fn all_in_sight(f: &Facade) -> bool {
    let c = f.view3d.view.camera();
    let way = (0..=6).map(|y| Vec3::new(0.0, f64::from(y), 1.6));
    way.chain([Vec3::new(-5.0, 2.0, 0.0), Vec3::new(5.0, 2.2, 3.0)])
        .all(|v| c.project(v).is_some_and(|(q, depth)| depth > 0.0 && (0.0..=800.0).contains(&q[0]) && (0.0..=600.0).contains(&q[1])))
}

#[test]
fn who_steps_out_of_the_camera_sees_its_way() {
    let (mut f, h) = facade();
    let eye = |f: &Facade| f.view3d.view.camera().eye();
    // It was in sight from there: nothing moved.
    assert!((eye(&f) - Vec3::new(8.0, -8.0, 12.0)).len() < 1e-6);
    let look = |f: &mut Facade, look: p::TourLook, still: Option<bool>| {
        let q =
            p::Tour3dParams { tour: Some(h.clone()), look: Some(look), time: Some(4.0), still, action: p::Tour3dAction::Show, ..Default::default() };
        ext(f, ExtRequest::View3dTour(q));
    };
    // At its end the way is behind the camera.
    look(&mut f, p::TourLook::Camera, None);
    assert!((eye(&f) - Vec3::new(0.0, 6.0, 1.6)).len() < 1e-6);
    look(&mut f, p::TourLook::Free, Some(true));
    assert!(!f.view3d.view.camera().moving());
    assert!(all_in_sight(&f));
    // Back through the camera, and out again in one move.
    look(&mut f, p::TourLook::Camera, None);
    assert!((eye(&f) - Vec3::new(0.0, 6.0, 1.6)).len() < 1e-6);
    look(&mut f, p::TourLook::Free, None);
    assert!(f.view3d.view.camera().moving());
    go(&mut f, 1100.0);
    assert!(f.view3d.view.camera().moving());
    go(&mut f, 3000.0);
    assert!(!f.view3d.view.camera().moving());
    assert!(all_in_sight(&f));
    // Asked again, it stays where the person has it.
    let was = eye(&f);
    look(&mut f, p::TourLook::Free, Some(true));
    assert!((eye(&f) - was).len() < 1e-9);
}

#[test]
fn the_sight_of_a_camera_beside_the_eye_is_no_bar_across_the_picture() {
    let (mut f, _) = facade();
    let quiet = |f: &Facade| f.view3d.view.marks().lines.iter().any(|l| l.tone == Tone::Quiet);
    ext(&mut f, ExtRequest::View3dTour(p::Tour3dParams { keys: Some(vec![1]), action: p::Tour3dAction::Show, ..Default::default() }));
    go(&mut f, 1100.0);
    assert!(quiet(&f));
    exec(&mut f, "view3d.camera", json!({ "eye": [2, 0, 1.6], "target": [2, 9, 1.6] }));
    // The view goes there in one move.
    go(&mut f, 1200.0);
    go(&mut f, 3000.0);
    assert!((f.view3d.view.camera().eye() - Vec3::new(2.0, 0.0, 1.6)).len() < 1e-6);
    assert!(!quiet(&f));
    // The plan has it all the same.
    assert!(f.view3d.cams.plan.lines.iter().any(|l| l.tone == Tone::Quiet));
}

#[test]
fn the_way_is_out_of_sight_while_somebody_walks() {
    let (mut f, _) = facade();
    assert!(!f.view3d.view.path().is_empty() && !f.view3d.view.marks().is_empty());
    let walk = |f: &mut Facade, on: bool| ext(f, ExtRequest::View3dWalk(p::Walk3dParams { on, ..Default::default() }));
    walk(&mut f, true);
    go(&mut f, 1100.0);
    assert!(f.view3d.view.path().is_empty() && f.view3d.view.marks().is_empty());
    walk(&mut f, false);
    go(&mut f, 1200.0);
    assert!(!f.view3d.view.path().is_empty() && !f.view3d.view.marks().is_empty());
}

fn event(kind: p::PointerKind, at: [f64; 2], time: f64, alt: bool) -> Request {
    let v = json!({ "kind": kind, "x": at[0], "y": at[1], "button": 0, "time": time, "modifiers": { "shift": false, "ctrl": false, "alt": alt } });
    Request::InputPointer(serde_json::from_value(v).unwrap())
}

fn send(f: &mut Facade, r: Request) {
    let out = f.handle(1, r, None).response;
    assert!(out.err.is_none(), "{:?}", out.err);
}

fn drag(f: &mut Facade, from: [f64; 2], to: [f64; 2], alt: bool) {
    send(f, event(p::PointerKind::Down, from, 0.0, alt));
    for i in 1..=4 {
        let k = f64::from(i) / 4.0;
        send(f, event(p::PointerKind::Move, [from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k], 0.0, alt));
    }
    send(f, event(p::PointerKind::Up, to, 0.0, alt));
}

fn click(f: &mut Facade, at: [f64; 2], time: f64) {
    send(f, event(p::PointerKind::Down, at, time, false));
    send(f, event(p::PointerKind::Up, at, time + 20.0, false));
}

fn px(f: &Facade, v: Vec3) -> [f64; 2] {
    f.view3d.view.mark_at(v).unwrap()
}

fn keys(f: &mut Facade, h: &str) -> Vec<Value> {
    exec(f, "model3d.tour.keys", json!({ "tour": h }))["keys"].as_array().unwrap().clone()
}

fn near(v: &Value, to: [f64; 3], within: f64) -> bool {
    v.as_array().unwrap().iter().zip(to).all(|(a, b)| (a.as_f64().unwrap() - b).abs() < within)
}

#[test]
fn the_way_shows_its_seconds_and_the_wall_it_goes_through() {
    let (f, _) = facade();
    let way = f.view3d.view.path();
    assert_eq!(way.dots.len(), 4);
    let red: Vec<_> = way.lines.iter().filter(|l| l.tone == Tone::Warning).collect();
    assert!((1..=2).contains(&red.len()), "{}", red.len());
    assert!(red.iter().all(|l| l.a.y < 2.21 && l.b.y > 1.99));
    // The plan shows the same.
    assert!(f.renderer.marks.lines.len() >= way.lines.len());
}

#[test]
fn a_key_is_chosen_and_dragged() {
    let (mut f, h) = facade();
    let at = px(&f, Vec3::new(0.0, 6.0, 1.6));
    click(&mut f, at, 1000.0);
    assert_eq!(f.view3d.tours.shown().unwrap().keys, [2]);
    let to = px(&f, Vec3::new(2.0, 5.0, 1.6));
    drag(&mut f, at, to, false);
    let k = keys(&mut f, &h);
    assert!(near(&k[1]["position"], [2.0, 5.0, 1.6], 0.01) && near(&k[1]["target"], [0.0, 9.0, 1.6], 1e-9), "{:?}", k[1]);
    assert_eq!(f.view3d.tours.shown().unwrap().keys, [2]);
    // One step back.
    exec(&mut f, "undo", json!({}));
    assert!(near(&keys(&mut f, &h)[1]["position"], [0.0, 6.0, 1.6], 1e-9));
    // With Alt it goes up and nowhere else.
    go(&mut f, 2000.0);
    drag(&mut f, at, [at[0], at[1] - 60.0], true);
    let k = keys(&mut f, &h);
    let z = k[1]["position"][2].as_f64().unwrap();
    assert!(z > 2.0 && near(&k[1]["position"], [0.0, 6.0, z], 1e-6), "{:?}", k[1]);
}

#[test]
fn whoever_moves_a_camera_sees_what_it_sees() {
    let (mut f, _) = facade();
    let (at, to) = (px(&f, Vec3::new(0.0, 6.0, 1.6)), px(&f, Vec3::new(2.0, 5.0, 1.6)));
    let e = |kind, at| event(kind, at, 1000.0, false);
    send(&mut f, e(p::PointerKind::Down, at));
    assert!(f.view3d.view.peek().is_none());
    send(&mut f, e(p::PointerKind::Move, to));
    let (camera, [x, y, w, h]) = f.view3d.view.peek().unwrap();
    assert!((camera.eye() - Vec3::new(2.0, 5.0, 1.6)).len() < 0.01, "{:?}", camera.eye());
    let target = camera.pose().target;
    assert!((target - Vec3::new(0.0, 9.0, 1.6)).len() < 1e-6, "{target:?}");
    // In the view, and not over the camera itself.
    let c = f.view3d.view.camera().canvas();
    assert!(x >= 0.0 && y >= 0.0 && x + w < c.css_width && y + h < c.css_height && (w / h - 16.0 / 9.0).abs() < 0.02);
    assert!(!(to[0] < x + w && (y..y + h).contains(&to[1])));
    // Beside the controls at the left edge, whatever they are said to be, and still in the view.
    for (left, least) in [(150.0, 158.0), (1.0e9, 0.0), (f64::NAN, 0.0), (-5.0, 0.0), (0.0, 0.0)] {
        f.handle3d(&p::Handle3dParams { left: Some(left), ..Default::default() }).unwrap();
        send(&mut f, e(p::PointerKind::Move, [to[0] + 1.0, to[1]]));
        let [x, _, w, _] = f.view3d.view.peek().unwrap().1;
        assert!(x >= least && x + w < c.css_width, "{left}: {x}");
        send(&mut f, e(p::PointerKind::Move, to));
    }
    send(&mut f, e(p::PointerKind::Up, to));
    go(&mut f, 2000.0);
    assert!(f.view3d.view.peek().is_none());
}

#[test]
fn the_way_bends_to_the_pointer() {
    let (mut f, h) = facade();
    let (from, to) = (Vec3::new(0.0, 3.0, 1.6), Vec3::new(3.0, 3.0, 1.6));
    let (a, b) = (px(&f, from), px(&f, to));
    // While it is dragged everybody sees it, and the drawing does not change.
    send(&mut f, event(p::PointerKind::Down, a, 0.0, false));
    send(&mut f, event(p::PointerKind::Move, b, 0.0, false));
    assert!(f.view3d.view.path().lines.iter().any(|l| (l.a - to).len() < 0.6), "bent");
    assert_eq!(keys(&mut f, &h).len(), 2);
    // Escape gives it up.
    send(&mut f, Request::CmdCancel);
    assert!(f.view3d.view.path().lines.iter().all(|l| l.a.x.abs() < 1e-6));
    send(&mut f, event(p::PointerKind::Up, b, 0.0, false));
    assert_eq!(keys(&mut f, &h).len(), 2);
    drag(&mut f, a, b, false);
    let k = keys(&mut f, &h);
    assert_eq!(k.len(), 3);
    assert!(near(&k[1]["position"], [3.0, 3.0, 1.6], 0.02) && (k[1]["time"].as_f64().unwrap() - 2.0).abs() < 0.1, "{:?}", k[1]);
    assert_eq!(f.view3d.tours.shown().unwrap().keys, [2]);
    exec(&mut f, "undo", json!({}));
    assert_eq!(keys(&mut f, &h).len(), 2);
}

#[test]
fn handles_change_target_lens_and_height() {
    let (mut f, h) = facade();
    let eye = px(&f, Vec3::new(0.0, 0.0, 1.6));
    click(&mut f, eye, 1000.0);
    let target = px(&f, Vec3::new(0.0, 9.0, 1.6));
    let to = px(&f, Vec3::new(1.0, 8.0, 1.6));
    drag(&mut f, target, to, false);
    assert!(near(&keys(&mut f, &h)[0]["target"], [1.0, 8.0, 1.6], 0.02));
    exec(&mut f, "undo", json!({}));
    go(&mut f, 2000.0);
    let above = px(&f, Vec3::new(0.0, 0.0, 1.6 + super::ABOVE));
    drag(&mut f, above, [above[0], above[1] - 40.0], false);
    let k = keys(&mut f, &h);
    assert!(k[0]["position"][2].as_f64().unwrap() > 1.8 && k[0]["position"][1].as_f64().unwrap().abs() < 1e-6, "{:?}", k[0]);
    exec(&mut f, "undo", json!({}));
    go(&mut f, 3000.0);
    let had = keys(&mut f, &h)[0]["lens"].as_f64().unwrap();
    let edge = super::Body::new(Vec3::new(0.0, 0.0, 1.6), Vec3::new(0.0, 9.0, 1.6), bidcad_scene::tour::fov_of(had), 0.0, String::new()).edge();
    let (a, b) = (px(&f, edge), px(&f, edge + Vec3::new(0.3, 0.0, 0.0)));
    drag(&mut f, a, b, false);
    assert!(keys(&mut f, &h)[0]["lens"].as_f64().unwrap() < had * 0.8);
}

#[test]
fn a_double_click_looks_through_a_camera() {
    let (mut f, _) = facade();
    let at = px(&f, Vec3::new(0.0, 6.0, 1.6));
    click(&mut f, at, 1000.0);
    click(&mut f, at, 1200.0);
    let t = f.view3d.tours.shown().unwrap();
    assert_eq!((t.look, f.view3d.tours.time()), (p::TourLook::Camera, Some(4.0)));
    assert!((f.view3d.view.camera().eye() - Vec3::new(0.0, 6.0, 1.6)).len() < 1e-6);
}

#[test]
fn saved_cameras_are_dragged_in_the_view_and_in_the_plan() {
    let (mut f, _) = facade();
    let v = exec(&mut f, "camera", json!({ "from": [4, -4, 1.6], "to": [0, 0, 1.6] }));
    let h = v["handle"].as_str().unwrap().to_string();
    ext(&mut f, ExtRequest::View3dOptions(p::View3dOptions { cameras: p::Cameras3d::All, ..Default::default() }));
    go(&mut f, 2000.0);
    let origin = |f: &Facade| {
        let d = f.session.doc().unwrap();
        match &d.entity(bidcad_engine::doc::Handle::parse_hex(&h).unwrap()).unwrap().kind {
            bidcad_engine::doc::EntityKind::Model3d(m) => m.origin(),
            _ => panic!(),
        }
    };
    let (a, b) = (px(&f, Vec3::new(4.0, -4.0, 1.6)), px(&f, Vec3::new(3.0, -5.0, 1.6)));
    drag(&mut f, a, b, false);
    assert!((origin(&f) - Vec3::new(3.0, -5.0, 1.6)).len() < 0.02, "{:?}", origin(&f));
    // The same in the plan, where up and down is another matter.
    exec(&mut f, "view3d", json!({"on": false}));
    exec(&mut f, "zoom", json!({"mode": "extents"}));
    f.delta();
    let (view, size) = (f.session.state().unwrap().view(), f.session.pixel_size());
    let on = |x: f64, y: f64| [400.0 + (x - view.center.x) / size, 300.0 - (y - view.center.y) / size];
    drag(&mut f, on(3.0, -5.0), on(5.0, -5.0), false);
    assert!((origin(&f) - Vec3::new(5.0, -5.0, 1.6)).len() < 0.1, "{:?}", origin(&f));
    // Off, nothing is there to be taken or seen.
    ext(&mut f, ExtRequest::View3dOptions(p::View3dOptions { cameras: p::Cameras3d::None, path: false, ..Default::default() }));
    f.delta();
    assert!(f.renderer.marks.is_empty());
}

#[test]
fn a_click_on_the_way_moves_the_playhead() {
    let (mut f, _) = facade();
    let at = px(&f, Vec3::new(0.0, 3.0, 1.6));
    click(&mut f, at, 1000.0);
    assert!((f.view3d.tours.time().unwrap() - 2.0).abs() < 0.1, "{:?}", f.view3d.tours.time());
    assert!(!f.view3d.on_tour());
}
