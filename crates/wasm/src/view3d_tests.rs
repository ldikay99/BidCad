//! The 3D view behind the facade, natively: a drawing of boxes, without a device.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use bidcad_engine::doc::Category3d;
use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ErrorCode, ExtRequest, Request, ResultValue, StateDelta};
use serde_json::{Value, json};

use crate::Facade;

pub(crate) const W: f64 = 800.0;
pub(crate) const H: f64 = 600.0;

pub(crate) fn ok(f: &mut Facade, r: Request) -> (ResultValue, StateDelta) {
    let m = r.method();
    let out = f.handle(1, r, None).response;
    match out.ok {
        Some(v) => (v, out.delta),
        None => panic!("{m} failed: {:?}", out.err),
    }
}

pub(crate) fn exec(f: &mut Facade, id: &str, params: Value) -> Value {
    match ok(f, Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params })).0 {
        ResultValue::Json(v) => v,
        other => panic!("{other:?}"),
    }
}

pub(crate) fn ext(f: &mut Facade, r: ExtRequest) -> Result<Value, p::ErrorInfo> {
    let out = f.handle_ext(1, r, None).response;
    match (out.ok, out.err) {
        (Some(ResultValue::Json(v)), None) => Ok(v),
        (_, Some(e)) => Err(e),
        other => panic!("{other:?}"),
    }
}

pub(crate) fn status(f: &mut Facade, r: ExtRequest) -> p::View3dStatus {
    serde_json::from_value(ext(f, r).unwrap()).unwrap()
}

/// Two boxes in metres seen from the south west: a table (3 x 2, 1 high) and a tower at (10, 0).
pub(crate) fn facade() -> (Facade, [String; 2]) {
    let mut f = Facade::default();
    f.renderer.draws3d = true;
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: W, height: H, dpr: 1.0 }));
    exec(&mut f, "setvar", json!({"name": "INSUNITS", "value": 6}));
    let handle = |v: Value| v.get("handle").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| panic!("{v}"));
    let a = handle(exec(&mut f, "box", json!({"at": [0, 0], "to": [3, 2], "height": 1})));
    let b = handle(exec(&mut f, "box", json!({"at": [10, 0], "to": [11, 1], "height": 5})));
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    exec(&mut f, "view3d", json!({"on": true}));
    f.frame(1000.0);
    f.after_frame();
    (f, [a, b])
}

pub(crate) fn event(kind: p::PointerKind, at: [f64; 2], button: i16) -> p::PointerEvent {
    p::PointerEvent {
        kind,
        x: at[0],
        y: at[1],
        button,
        buttons: 0,
        modifiers: p::Modifiers::default(),
        world: None,
        time: 0.0,
        pointer: None,
        pointer_id: None,
    }
}

pub(crate) fn send(f: &mut Facade, e: p::PointerEvent) -> StateDelta {
    ok(f, Request::InputPointer(e)).1
}

pub(crate) fn pointer(f: &mut Facade, kind: p::PointerKind, at: [f64; 2], button: i16) -> StateDelta {
    send(f, event(kind, at, button))
}

pub(crate) fn click(f: &mut Facade, at: [f64; 2]) -> StateDelta {
    pointer(f, p::PointerKind::Down, at, 0);
    pointer(f, p::PointerKind::Up, at, 0)
}

pub(crate) fn drag(f: &mut Facade, button: i16, a: [f64; 2], b: [f64; 2]) {
    pointer(f, p::PointerKind::Down, a, button);
    pointer(f, p::PointerKind::Move, b, -1);
    pointer(f, p::PointerKind::Up, b, button);
}

/// Where a point of the scene (metres) shows.
pub(crate) fn px(f: &Facade, x: f64, y: f64, z: f64) -> [f64; 2] {
    f.view3d.view.camera().project(Vec3::new(x, y, z)).unwrap().0
}

pub(crate) fn near(a: [f64; 2], b: [f64; 2], tolerance: f64) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < tolerance
}

pub(crate) fn selection(f: &Facade) -> Vec<String> {
    f.session.selection().iter().map(|h| h.hex()).collect()
}

pub(crate) fn entity(f: &mut Facade, handle: &str) -> Value {
    let q = p::QueryEntitiesParams { handles: Some(vec![handle.to_string()]), limit: None };
    match ok(f, Request::QueryEntities(q)).0 {
        ResultValue::Entities(e) => e.entities[0].fields.clone(),
        other => panic!("{other:?}"),
    }
}

/// The corner of the newest object, drawing units.
pub(crate) fn newest_corner(f: &Facade) -> [f64; 3] {
    let e = f.session.doc().unwrap().model.iter().last().unwrap().clone();
    match &e.kind {
        bidcad_engine::doc::EntityKind::Model3d(m) => [m.placement.m[0][3], m.placement.m[1][3], m.placement.m[2][3]],
        k => panic!("{k:?}"),
    }
}

#[test]
fn view3d_turns_on_builds_once_and_turns_off() {
    let (mut f, _) = facade();
    assert_eq!((f.view3d.making.builds, f.renderer.frames3d), (1, 1));
    // Nothing changed: no frame wanted, nothing sent.
    f.frame(1016.0);
    assert!(!f.wants_frame(), "an idle view uses no CPU");
    assert_eq!((f.renderer.frames3d, f.after_frame()), (1, (None, None)));
    // Moving the camera makes no scene.
    drag(&mut f, 1, [400.0, 300.0], [500.0, 340.0]);
    assert!(f.wants_frame());
    f.frame(1032.0);
    let (camera, delta) = f.after_frame();
    assert!(camera.is_some() && delta.is_none());
    assert_eq!(f.view3d.making.builds, 1);
    // A new object does.
    exec(&mut f, "box", json!({"at": [5, 5], "to": [6, 6], "height": 1}));
    f.frame(1048.0);
    assert_eq!(f.view3d.making.builds, 2);
    let info = f.after_frame().1.unwrap().view3d.unwrap();
    assert!(info.on && info.objects == 3 && info.metres_per_unit == 1.0, "{info:?}");
    // Back to the plan: the plan's renderer draws again.
    let before = f.renderer.scene_changes;
    let (_, d) = ok(&mut f, Request::CmdExecute(p::CmdExecuteParams { id: "view3d".into(), params: json!({"on": false}) }));
    assert!(!d.view3d.unwrap().on);
    assert!(f.renderer.scene_changes > before);
    f.frame(1064.0);
    let frames = f.renderer.frames3d;
    f.frame(1080.0);
    assert_eq!(f.renderer.frames3d, frames);
}

#[test]
fn view3d_never_shows_in_a_layout() {
    let (mut f, _) = facade();
    ok(&mut f, Request::CmdLine(p::TextParams { text: "layout s Layout1".into() }));
    if f.session.layout_space() == bidcad_engine::doc::Space::Model {
        exec(&mut f, "space.set", json!({"layout": "Layout1"}));
    }
    assert!(!f.in3d());
    let (_, d) = ok(&mut f, Request::CmdCancel);
    assert!(d.view3d.is_none_or(|v| !v.on));
}

#[test]
fn view3d_middle_drag_orbits_around_what_it_grabs_and_the_engine_follows() {
    let (mut f, _) = facade();
    let corner = px(&f, 0.0, 0.0, 1.0);
    let grab = [corner[0] + 1.0, corner[1] + 1.0];
    let before = f.view3d.view.camera().pose();
    let held = f.view3d.view.pick(grab).unwrap().point;
    drag(&mut f, 1, grab, [grab[0] + 90.0, grab[1] - 30.0]);
    let after = f.view3d.view.camera().pose();
    assert!((after.azimuth - before.azimuth).abs() > 0.2 && after.elevation < before.elevation, "{after:?}");
    assert!(near(px(&f, held.x, held.y, held.z), grab, 1e-6), "the point grabbed stays");
    let v = exec(&mut f, "view3d.get", json!({}));
    assert_eq!(v["azimuth"].as_f64(), Some(after.azimuth));
    // Shift slides: the point follows the hand.
    let mut e = event(p::PointerKind::Down, grab, 1);
    e.modifiers.shift = true;
    send(&mut f, e);
    pointer(&mut f, p::PointerKind::Up, [grab[0] + 50.0, grab[1] + 20.0], 1);
    assert!(near(px(&f, held.x, held.y, held.z), [grab[0] + 50.0, grab[1] + 20.0], 1e-6));
}

#[test]
fn view3d_wheel_zooms_to_the_cursor_and_a_double_click_shows_everything() {
    let (mut f, _) = facade();
    let at = px(&f, 1.5, 1.0, 1.0);
    let wheel = |delta_y| {
        Request::InputWheel(p::WheelEvent {
            x: at[0],
            y: at[1],
            delta_x: 0.0,
            delta_y,
            delta_mode: 0,
            modifiers: p::Modifiers::default(),
            trackpad: false,
        })
    };
    let d0 = f.view3d.view.camera().pose().distance;
    for _ in 0..4 {
        ok(&mut f, wheel(-100.0));
    }
    assert!(f.view3d.view.camera().pose().distance < d0 * 0.9);
    assert!(near(px(&f, 1.5, 1.0, 1.0), at, 1e-3), "{:?}", px(&f, 1.5, 1.0, 1.0));
    let mut e = event(p::PointerKind::Down, [10.0, 10.0], 1);
    e.time = 5000.0;
    send(&mut f, e.clone());
    e.time = 5100.0;
    send(&mut f, e);
    f.frame(6000.0);
    f.frame(9000.0);
    for c in [[0.0, 0.0, 0.0], [11.0, 1.0, 5.0], [3.0, 2.0, 1.0]] {
        let q = px(&f, c[0], c[1], c[2]);
        assert!((0.0..=W).contains(&q[0]) && (0.0..=H).contains(&q[1]), "{q:?}");
    }
}

#[test]
fn view3d_picks_windows_and_highlights() {
    let (mut f, [table, tower]) = facade();
    let (on_table, on_tower) = (px(&f, 1.5, 1.0, 1.0), px(&f, 10.5, 0.5, 5.0));
    let d = pointer(&mut f, p::PointerKind::Move, on_table, -1);
    let c = d.cursor.unwrap();
    assert_eq!(c.hovered.unwrap().handle, table);
    let q = c.point3d.unwrap();
    assert!((q.x - 1.5).abs() < 0.02 && (q.z - 1.0).abs() < 1e-6, "{q:?}");
    let d = click(&mut f, on_table);
    assert_eq!(selection(&f), std::slice::from_ref(&table), "{d:?}");
    click(&mut f, on_tower);
    assert_eq!(selection(&f), [table.clone(), tower.clone()]);
    let mut e = event(p::PointerKind::Down, on_table, 0);
    e.modifiers.shift = true;
    send(&mut f, e.clone());
    e.kind = p::PointerKind::Up;
    send(&mut f, e);
    assert_eq!(selection(&f), std::slice::from_ref(&tower));
    status(&mut f, ExtRequest::View3dTool(p::Tool3dParams { tool: p::Tool3d::Select }));
    // A window drawn from empty space to the right takes only what is entirely inside.
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    let (lo, hi) = (px(&f, 10.0, 0.0, 0.0), px(&f, 11.0, 1.0, 5.0));
    let ends = ([lo[0].min(hi[0]) - 60.0, hi[1].min(lo[1]) - 30.0], [lo[0].max(hi[0]) + 60.0, lo[1].max(hi[1]) + 60.0]);
    drag(&mut f, 0, ends.0, ends.1);
    assert_eq!(selection(&f), std::slice::from_ref(&tower));
    // To the left what it touches, too; two clicks do as well as a drag.
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    click(&mut f, [W - 2.0, H - 2.0]);
    click(&mut f, [2.0, 2.0]);
    assert_eq!(selection(&f).len(), 2);
    // Escape drops an open window and nothing else.
    click(&mut f, [2.0, 2.0]);
    let esc = p::KeyEvent {
        kind: p::KeyKind::Down,
        key: "Escape".into(),
        code: "Escape".into(),
        modifiers: p::Modifiers::default(),
        repeat: false,
        half: None,
    };
    ok(&mut f, Request::InputKey(esc));
    assert_eq!(selection(&f).len(), 2);
    pointer(&mut f, p::PointerKind::Move, on_table, -1);
    assert!(f.view3d.view.over().window.is_none());
}

#[test]
fn view3d_lists_what_lies_behind_the_cursor() {
    let (mut f, [table, tower]) = facade();
    exec(&mut f, "view3d.camera", json!({"eye": [-10, 0.5, 0.5], "target": [0, 0.5, 0.5]}));
    pointer(&mut f, p::PointerKind::Move, [W / 2.0, H / 2.0], -1);
    match ok(&mut f, Request::SelectionCycle).0 {
        ResultValue::Candidates(c) => assert_eq!(c.iter().map(|c| c.handle.as_str()).collect::<Vec<_>>(), [table, tower]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn view3d_draws_a_box_on_a_box_and_on_the_ground() {
    let (mut f, _) = facade();
    ok(&mut f, Request::CmdStart(p::CmdStartParams { name: "box".into() }));
    // The first corner snaps to the corner of the table's top: exact, and at its height.
    let at = px(&f, 0.0, 0.0, 1.0);
    let d = pointer(&mut f, p::PointerKind::Move, [at[0] + 3.0, at[1] + 2.0], -1);
    assert_eq!(d.cursor.unwrap().snap.unwrap().name, "Endpoint");
    click(&mut f, [at[0] + 3.0, at[1] + 2.0]);
    // The rubber band lies on the table.
    let b = px(&f, 1.0, 0.5, 1.0);
    pointer(&mut f, p::PointerKind::Move, b, -1);
    let lines = &f.view3d.view.over().lines;
    assert!(lines.len() >= 4 && lines.iter().flatten().all(|v| (v.z - 1.0).abs() < 1e-9), "{lines:?}");
    click(&mut f, b);
    ok(&mut f, Request::CmdInput(p::CmdInputParams { input: p::Input::Text("0.4".into()) }));
    assert!(!f.session.prompting(), "{:?}", f.session.prompt_text());
    assert_eq!(newest_corner(&f), [0.0, 0.0, 1.0]);
    // On the ground, away from everything.
    ok(&mut f, Request::CmdStart(p::CmdStartParams { name: "box".into() }));
    let g = px(&f, 5.0, -3.0, 0.0);
    click(&mut f, g);
    let g = px(&f, 6.0, -2.0, 0.0);
    click(&mut f, g);
    ok(&mut f, Request::CmdInput(p::CmdInputParams { input: p::Input::Text("1".into()) }));
    let c = newest_corner(&f);
    assert!((c[0] - 5.0).abs() < 1e-4 && (c[1] + 3.0).abs() < 1e-4 && c[2] == 0.0, "{c:?}");
}

#[test]
fn view3d_moves_an_object_with_a_ghost_and_pulls_a_grip() {
    let (mut f, [table, tower]) = facade();
    let top = px(&f, 10.5, 0.5, 5.0);
    ok(&mut f, Request::CmdStart(p::CmdStartParams { name: "move".into() }));
    click(&mut f, top);
    ok(&mut f, Request::CmdInput(p::CmdInputParams { input: p::Input::Enter }));
    let from = px(&f, 10.0, 0.0, 5.0).map(|v| v + 1.0);
    click(&mut f, from);
    let to = px(&f, 10.0, 2.0, 5.0);
    pointer(&mut f, p::PointerKind::Move, to, -1);
    assert!(f.view3d.view.over().lines.len() >= 12, "the box's edges and the rubber band");
    click(&mut f, to);
    let m = entity(&mut f, &tower)["placement"].clone();
    assert!((m["m"][1][3].as_f64().or(m[1][3].as_f64()).unwrap_or(f64::NAN) - 2.0).abs() < 1e-3, "{m}");
    // The table's grips stand at its foot.
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![table.clone()] }));
    pointer(&mut f, p::PointerKind::Move, [2.0, 2.0], -1);
    assert!(!f.view3d.view.over().grips.is_empty());
    let g = f.view3d.view.over().grips[0].0;
    let at = px(&f, g.x, g.y, g.z);
    pointer(&mut f, p::PointerKind::Down, at, 0);
    assert_eq!(f.session.running.as_ref().map(|r| r.id.clone()).as_deref(), Some("grip"));
    let before = entity(&mut f, &table);
    let there = px(&f, g.x - 1.0, g.y - 1.0, g.z);
    pointer(&mut f, p::PointerKind::Up, there, 0);
    assert!(!f.session.prompting());
    assert_ne!(entity(&mut f, &table), before);
}

#[test]
fn view3d_walks_with_keys_and_stops() {
    let (mut f, _) = facade();
    let before = f.view3d.view.camera().pose();
    let s = status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    assert!(s.view.walking && (s.camera.eye.z - 1.6).abs() < 1e-6 && (0.09..0.3).contains(&s.camera.elevation), "a little down: {:?}", s.camera);
    let key = |kind, code: &str| {
        Request::InputKey(p::KeyEvent { kind, key: "w".into(), code: code.into(), modifiers: p::Modifiers::default(), repeat: false, half: None })
    };
    f.frame(2000.0);
    ok(&mut f, key(p::KeyKind::Down, "KeyW"));
    assert!(f.wants_frame());
    let from = f.view3d.view.camera().eye();
    for i in 1..=10 {
        f.frame(2000.0 + f64::from(i) * 50.0);
    }
    ok(&mut f, key(p::KeyKind::Up, "KeyW"));
    let gone = (f.view3d.view.camera().eye() - from).len();
    assert!((gone - 1.8 * 0.467).abs() < 0.02, "nine frames of 50 ms and a first short one at 1.8 m/s: {gone}");
    // Escape ends the walk; so does a view a command asks for.
    let esc = p::KeyEvent {
        kind: p::KeyKind::Down,
        key: "Escape".into(),
        code: "Escape".into(),
        modifiers: p::Modifiers::default(),
        repeat: false,
        half: None,
    };
    let (_, d) = ok(&mut f, Request::InputKey(esc));
    assert!(!d.view3d.unwrap().walking);
    f.frame(2600.0);
    f.frame(3000.0);
    assert_eq!(f.view3d.view.camera().pose(), before, "back where it was");
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    exec(&mut f, "view3d.standard", json!({"view": "top"}));
    f.frame(3000.0);
    f.frame(4000.0);
    assert!(!f.view3d.walking);
    assert!((f.view3d.view.camera().pose().elevation - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}

#[test]
fn view3d_fingers_turn_slide_pinch_and_tap() {
    let (mut f, [table, _]) = facade();
    let touch = |kind, id, at: [f64; 2]| p::PointerEvent {
        pointer: Some(p::PointerType::Touch),
        pointer_id: Some(id),
        ..event(kind, at, if kind == p::PointerKind::Move { -1 } else { 0 })
    };
    let at = px(&f, 1.5, 1.0, 1.0);
    send(&mut f, touch(p::PointerKind::Down, 1, at));
    send(&mut f, touch(p::PointerKind::Up, 1, at));
    assert_eq!(selection(&f), [table]);
    let before = f.view3d.view.camera().pose();
    send(&mut f, touch(p::PointerKind::Down, 1, [100.0, 100.0]));
    send(&mut f, touch(p::PointerKind::Move, 1, [160.0, 100.0]));
    send(&mut f, touch(p::PointerKind::Move, 1, [200.0, 100.0]));
    let turned = f.view3d.view.camera().pose();
    assert!(turned.azimuth != before.azimuth && turned.distance == before.distance);
    send(&mut f, touch(p::PointerKind::Down, 2, [300.0, 100.0]));
    send(&mut f, touch(p::PointerKind::Move, 2, [400.0, 100.0]));
    let pinched = f.view3d.view.camera().pose();
    let away = |q: bidcad_render_gpu::view3d::Pose3d| (bidcad_render_gpu::view3d::Camera3d::new(q).eye() - Vec3::new(5.5, 1.0, 2.5)).len();
    assert!(pinched.azimuth == turned.azimuth && away(pinched) < away(turned) * 0.7, "{pinched:?}");
    send(&mut f, touch(p::PointerKind::Up, 2, [400.0, 100.0]));
    send(&mut f, touch(p::PointerKind::Up, 1, [200.0, 100.0]));
    assert!(f.view3d.input.drag.is_none());
}

#[test]
fn view3d_sections_hides_and_refuses_nonsense() {
    let (mut f, [table, _]) = facade();
    let v = |x, y, z| p::Point3 { x, y, z };
    let q = p::Section3dParams { r#box: Some(p::Box3 { min: v(0.0, 0.0, 0.0), max: v(4.0, 4.0, 0.5) }), plane: None };
    let s = status(&mut f, ExtRequest::View3dSection(q));
    assert_eq!(s.view.section_box, q.r#box);
    let hidden = p::Hidden3d { handles: vec![table.clone()], ..p::Hidden3d::default() };
    let s = status(&mut f, ExtRequest::View3dHide(hidden.clone()));
    assert_eq!(s.view.hidden, hidden);
    let at = px(&f, 1.5, 1.0, 0.5);
    assert!(f.view3d.view.pick(at).is_none_or(|h| h.handle.hex() != table));
    let options = p::View3dOptions { grid: false, exposure: 1.0, ..p::View3dOptions::default() };
    assert_eq!(status(&mut f, ExtRequest::View3dOptions(options)).view.options, options);
    for (r, code) in [
        (ExtRequest::View3dSection(p::Section3dParams { r#box: None, plane: Some(p::Plane3::default()) }), ErrorCode::BadParams),
        (
            ExtRequest::View3dSection(p::Section3dParams { r#box: Some(p::Box3 { min: v(f64::NAN, 0.0, 0.0), max: v(1.0, 1.0, 1.0) }), plane: None }),
            ErrorCode::Protocol,
        ),
        (ExtRequest::View3dHide(p::Hidden3d { categories: vec!["unicorn".into()], ..p::Hidden3d::default() }), ErrorCode::BadParams),
        (ExtRequest::View3dHide(p::Hidden3d { handles: vec!["zz".into()], ..p::Hidden3d::default() }), ErrorCode::BadParams),
        (ExtRequest::View3dOptions(p::View3dOptions { edge_width: f32::INFINITY, ..options }), ErrorCode::BadParams),
        (ExtRequest::View3dOrbit(p::Orbit3dParams { right: f64::INFINITY, up: 0.0 }), ErrorCode::Protocol),
        (
            ExtRequest::View3dScene(p::Scene3dParams {
                camera: Some("nobody".into()),
                hidden: false,
                shape: None,
                moment: None,
                film: None,
                view: None,
            }),
            ErrorCode::BadParams,
        ),
        (ExtRequest::View3dExport(p::Export3dParams { params: json!([1]) }), ErrorCode::BadParams),
        (ExtRequest::View3dExport(p::Export3dParams { params: json!({"format": "dance"}) }), ErrorCode::BadParams),
    ] {
        let m = r.method();
        assert_eq!(ext(&mut f, r).unwrap_err().code, code, "{m}");
    }
    // The state of a drawing stays with it.
    ok(&mut f, Request::DocNew(p::DocNewParams { metric: true }));
    exec(&mut f, "view3d", json!({"on": true}));
    assert_eq!(status(&mut f, ExtRequest::View3dInfo).view.hidden, p::Hidden3d::default());
    ok(&mut f, Request::DocActivate(p::DocIndexParams { index: 0 }));
    assert_eq!(status(&mut f, ExtRequest::View3dInfo).view.hidden, hidden);
    // Pointers anywhere, in any order, over every prompt.
    for name in ["wall", "box", "move", "line", "cylinder"] {
        ok(&mut f, Request::CmdStart(p::CmdStartParams { name: name.into() }));
        for at in [[1e12, -1e12], [-5.0, 0.0], [400.0, 300.0], [400.0, 300.0], [f64::MAX, f64::MAX]] {
            for button in 0..3 {
                for kind in [p::PointerKind::Move, p::PointerKind::Down, p::PointerKind::Up, p::PointerKind::Leave] {
                    f.handle(1, Request::InputPointer(event(kind, at, button)), None);
                }
            }
        }
        ok(&mut f, Request::CmdCancel);
        assert!(f.view3d.view.camera().eye().is_finite());
    }
}

#[test]
fn view3d_sends_the_scene_with_the_view_as_its_camera() {
    let (mut f, _) = facade();
    let out = f.handle_ext(1, ExtRequest::View3dScene(p::Scene3dParams::default()), None);
    let bytes = out.bytes.unwrap();
    let Some(ResultValue::Json(v)) = out.response.ok else { panic!("{:?}", out.response.err) };
    let file: p::Scene3dFile = serde_json::from_value(v).unwrap();
    assert_eq!((file.byte_length as usize, file.triangles, file.camera.as_str()), (bytes.len(), 24.0, ""));
    let scene = bidcad_raytrace::scene_from_bytes(&bytes).unwrap();
    let c = bidcad_raytrace::active_camera(&scene, 1.5);
    let eye = f.view3d.view.camera().eye();
    assert!((c.transform.m[0][3] - eye.x).abs() < 1e-9 && (c.transform.m[2][3] - eye.z).abs() < 1e-9);
    let hidden = p::Hidden3d { categories: vec!["generic".into(), "structure".into()], ..p::Hidden3d::default() };
    status(&mut f, ExtRequest::View3dHide(hidden));
    let less = f
        .handle_ext(
            1,
            ExtRequest::View3dScene(p::Scene3dParams { camera: None, hidden: true, shape: None, moment: None, film: None, view: None }),
            None,
        )
        .bytes
        .unwrap();
    assert!(less.len() < bytes.len());
}

#[test]
fn view3d_exports_every_file_of_a_format() {
    let (mut f, _) = facade();
    for (format, most) in [("glb", 1), ("stl", 1), ("blender", 2), ("obj", 2)] {
        let out = f.handle_ext(1, ExtRequest::View3dExport(p::Export3dParams { params: json!({"format": format}) }), None);
        let (Some(ResultValue::Json(v)), Some(bytes)) = (out.response.ok, out.bytes) else { panic!("{:?}", out.response.err) };
        let list: p::Exported3d = serde_json::from_value(v).unwrap();
        assert!(list.files.len() == most && list.problems.is_empty(), "{format}: {list:?}");
        let mut at = 0;
        for x in &list.files {
            assert_eq!(x.offset, at);
            at += x.length;
        }
        assert_eq!(at as usize, bytes.len());
    }
}

fn key(kind: p::KeyKind, key: &str, code: &str, shift: bool) -> Request {
    let modifiers = p::Modifiers { shift, ..p::Modifiers::default() };
    Request::InputKey(p::KeyEvent { kind, key: key.into(), code: code.into(), modifiers, repeat: false, half: None })
}

fn tap(f: &mut Facade, name: &str, code: &str, shift: bool) {
    ok(f, key(p::KeyKind::Down, name, code, shift));
    ok(f, key(p::KeyKind::Up, name, code, shift));
}

fn pose(f: &Facade) -> bidcad_render_gpu::view3d::Pose3d {
    f.view3d.view.camera().pose()
}

fn wheel(at: [f64; 2], delta_x: f64, delta_y: f64, trackpad: bool, ctrl: bool) -> Request {
    let modifiers = p::Modifiers { ctrl, ..p::Modifiers::default() };
    Request::InputWheel(p::WheelEvent { x: at[0], y: at[1], delta_x, delta_y, delta_mode: 0, modifiers, trackpad })
}

#[test]
fn view3d_primary_drag_turns_and_a_click_still_selects() {
    let (mut f, [table, _]) = facade();
    let grab = px(&f, 1.5, 1.0, 1.0);
    let before = pose(&f);
    // Pressing alone does nothing; three pixels are still a click.
    pointer(&mut f, p::PointerKind::Down, grab, 0);
    assert!(selection(&f).is_empty());
    pointer(&mut f, p::PointerKind::Move, [grab[0] + 3.0, grab[1]], -1);
    pointer(&mut f, p::PointerKind::Up, [grab[0] + 3.0, grab[1]], 0);
    assert_eq!((selection(&f), pose(&f)), (vec![table.clone()], before));
    // Beside the handle on what is selected now.
    let grab = px(&f, 2.9, 1.9, 1.0);
    let held = f.view3d.view.pick(grab).unwrap().point;
    drag(&mut f, 0, grab, [grab[0] + 120.0, grab[1] + 40.0]);
    assert!((pose(&f).azimuth - before.azimuth).abs() > 0.2 && pose(&f).elevation > before.elevation);
    assert!(near(px(&f, held.x, held.y, held.z), grab, 1e-6), "the point grabbed stays");
    assert_eq!(selection(&f), [table], "a drag selects nothing");
    assert!(f.view3d.view.over().window.is_none() && f.view3d.view.over().pointer.is_none());
    // The last move may only come with the release.
    let before = pose(&f);
    pointer(&mut f, p::PointerKind::Down, grab, 0);
    pointer(&mut f, p::PointerKind::Up, [grab[0] - 80.0, grab[1]], 0);
    assert!((pose(&f).azimuth - before.azimuth).abs() > 0.2);
    // A click on nothing clears the selection.
    click(&mut f, [3.0, 3.0]);
    assert!(selection(&f).is_empty() && f.view3d.view.over().window.is_none());
}

#[test]
fn view3d_secondary_drag_slides_and_its_click_is_the_hosts() {
    let (mut f, _) = facade();
    let grab = px(&f, 1.5, 1.0, 1.0);
    let held = f.view3d.view.pick(grab).unwrap().point;
    let before = pose(&f);
    drag(&mut f, 2, grab, [grab[0] + 70.0, grab[1] - 25.0]);
    assert!(near(px(&f, held.x, held.y, held.z), [grab[0] + 70.0, grab[1] - 25.0], 1e-6));
    assert_eq!((pose(&f).azimuth, pose(&f).elevation), (before.azimuth, before.elevation));
    ok(&mut f, Request::CmdStart(p::CmdStartParams { name: "move".into() }));
    let q = px(&f, 1.5, 1.0, 1.0);
    click(&mut f, q);
    let asked = f.session.prompt_text();
    let now = pose(&f);
    click_with(&mut f, 2, [300.0, 200.0]);
    assert_eq!((f.session.prompt_text(), pose(&f)), (asked, now), "the host decides between Enter and the menu");
}

fn click_with(f: &mut Facade, button: i16, at: [f64; 2]) {
    pointer(f, p::PointerKind::Down, at, button);
    pointer(f, p::PointerKind::Up, at, button);
}

#[test]
fn view3d_drags_move_the_view_while_a_command_asks_for_a_point() {
    let (mut f, _) = facade();
    ok(&mut f, Request::CmdStart(p::CmdStartParams { name: "box".into() }));
    let (before, asked) = (pose(&f), f.session.prompt_text());
    drag(&mut f, 0, [400.0, 300.0], [470.0, 300.0]);
    assert!(pose(&f) != before && f.session.prompt_text() == asked, "a drag gives no point");
    let q = px(&f, 5.0, -3.0, 0.0);
    click(&mut f, q);
    assert_ne!(f.session.prompt_text(), asked, "a click does");
}

#[test]
fn view3d_shift_and_the_select_tool_draw_windows() {
    let (mut f, [table, tower]) = facade();
    // From the middle of an object, too: the press alone decides nothing.
    let mut e = event(p::PointerKind::Down, px(&f, 1.5, 1.0, 1.0), 0);
    e.modifiers.shift = true;
    let before = pose(&f);
    send(&mut f, e.clone());
    (e.kind, e.x, e.y) = (p::PointerKind::Move, 2.0, 2.0);
    send(&mut f, e.clone());
    assert!(f.view3d.view.over().window.is_some());
    e.kind = p::PointerKind::Up;
    send(&mut f, e);
    assert!(selection(&f).contains(&table) && pose(&f) == before, "{:?}", selection(&f));
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![] }));
    let s = status(&mut f, ExtRequest::View3dTool(p::Tool3dParams { tool: p::Tool3d::Select }));
    assert_eq!(s.view.tool, p::Tool3d::Select);
    drag(&mut f, 0, [W - 2.0, H - 2.0], [2.0, 2.0]);
    assert_eq!((selection(&f), pose(&f)), (vec![table, tower], before));
    // The other tools: up comes closer, sliding holds the point.
    status(&mut f, ExtRequest::View3dTool(p::Tool3dParams { tool: p::Tool3d::Zoom }));
    let away = |f: &Facade| (f.view3d.view.camera().eye() - Vec3::new(1.5, 1.0, 1.0)).len();
    let (at, d) = (px(&f, 1.5, 1.0, 1.0), away(&f));
    drag(&mut f, 0, at, [at[0], at[1] - 60.0]);
    assert!(away(&f) < d * 0.7 && near(px(&f, 1.5, 1.0, 1.0), at, 0.5));
    status(&mut f, ExtRequest::View3dTool(p::Tool3dParams { tool: p::Tool3d::Slide }));
    let before = pose(&f);
    drag(&mut f, 0, at, [at[0] + 40.0, at[1]]);
    assert!(pose(&f).azimuth == before.azimuth && pose(&f).target != before.target);
}

#[test]
fn view3d_double_click_goes_to_an_object() {
    let (mut f, [table, _]) = facade();
    let at = px(&f, 1.5, 1.0, 1.0);
    let away = |f: &Facade| (f.view3d.view.camera().eye() - Vec3::new(1.5, 1.0, 1.0)).len();
    let d = away(&f);
    for (i, kind) in [p::PointerKind::Down, p::PointerKind::Up, p::PointerKind::Down, p::PointerKind::Up].into_iter().enumerate() {
        let mut e = event(kind, at, 0);
        e.time = 5000.0 + i as f64 * 60.0;
        send(&mut f, e);
    }
    f.frame(6000.0);
    f.frame(9000.0);
    assert!(away(&f) < d * 0.8, "{} of {d}", away(&f));
    assert_eq!(selection(&f), [table]);
}

#[test]
fn view3d_zooming_stops_in_front_of_what_it_points_at_and_nobody_gets_lost() {
    let (mut f, _) = facade();
    let at = px(&f, 1.5, 1.0, 1.0);
    for _ in 0..200 {
        ok(&mut f, wheel(at, 0.0, -100.0, false, false));
    }
    let eye = f.view3d.view.camera().eye();
    let gap = (eye - Vec3::new(1.5, 1.0, 1.0)).len();
    assert!((0.1..0.3).contains(&gap), "{gap}");
    for _ in 0..400 {
        ok(&mut f, wheel([5.0, 5.0], 0.0, 100.0, false, false));
    }
    let eye = f.view3d.view.camera().eye().len();
    assert!(eye < 200.0, "{eye}");
    for _ in 0..200 {
        ok(&mut f, wheel([400.0, 300.0], 90.0, 0.0, true, false));
    }
    assert!(f.view3d.view.camera().pose().target.len() < 200.0);
    // Turning from above never goes under the model.
    drag(&mut f, 0, [400.0, 300.0], [400.0, -5000.0]);
    assert!(f.view3d.view.camera().eye().z >= 0.0);
    tap(&mut f, "Home", "Home", false);
    f.frame(20_000.0);
    f.frame(30_000.0);
    for c in [[0.0, 0.0, 0.0], [11.0, 1.0, 5.0]] {
        let q = px(&f, c[0], c[1], c[2]);
        assert!((0.0..=W).contains(&q[0]) && (0.0..=H).contains(&q[1]), "{q:?}");
    }
}

#[test]
fn view3d_two_fingers_on_a_trackpad_slide_and_a_pinch_zooms() {
    let (mut f, _) = facade();
    let at = px(&f, 1.5, 1.0, 1.0);
    let held = f.view3d.view.pick(at).unwrap().point;
    let before = pose(&f);
    ok(&mut f, wheel(at, 30.0, -12.0, true, false));
    assert!(near(px(&f, held.x, held.y, held.z), [at[0] - 30.0, at[1] + 12.0], 1e-6));
    assert_eq!(pose(&f).azimuth, before.azimuth);
    let away = |f: &Facade| (f.view3d.view.camera().eye() - held).len();
    let d = away(&f);
    let q = px(&f, held.x, held.y, held.z);
    ok(&mut f, wheel(q, 0.0, -120.0, true, true));
    assert!(away(&f) < d * 0.95);
}

#[test]
fn view3d_keys_turn_slide_zoom_and_go_to_the_selection() {
    let (mut f, [_, tower]) = facade();
    f.frame(2000.0);
    let before = pose(&f);
    ok(&mut f, key(p::KeyKind::Down, "ArrowLeft", "ArrowLeft", false));
    let tapped = pose(&f);
    assert!(tapped.azimuth != before.azimuth, "a tap shows at once");
    assert!(f.wants_frame());
    f.frame(2016.0);
    f.frame(2116.0);
    ok(&mut f, key(p::KeyKind::Up, "ArrowLeft", "ArrowLeft", false));
    let held = pose(&f);
    let turned = |a: f64, b: f64| (a - b).abs();
    assert!(turned(held.azimuth, tapped.azimuth) > turned(tapped.azimuth, before.azimuth), "holding goes on");
    f.frame(2200.0);
    assert_eq!(pose(&f), held, "and stops with the key");
    // The way of the arrow, as the hand.
    let at = px(&f, 1.5, 1.0, 1.0);
    ok(&mut f, key(p::KeyKind::Down, "ArrowRight", "ArrowRight", true));
    ok(&mut f, key(p::KeyKind::Up, "ArrowRight", "ArrowRight", false));
    assert!(px(&f, 1.5, 1.0, 1.0)[0] > at[0] && pose(&f).azimuth == held.azimuth);
    let d = pose(&f).distance;
    tap(&mut f, "+", "Equal", true);
    let closer = pose(&f).distance;
    tap(&mut f, "-", "Minus", false);
    assert!(closer < d && pose(&f).distance > closer);
    // F without a selection is not for the view.
    let before = pose(&f);
    tap(&mut f, "f", "KeyF", false);
    f.frame(3000.0);
    assert_eq!(pose(&f), before);
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![tower] }));
    tap(&mut f, "f", "KeyF", false);
    f.frame(4000.0);
    f.frame(8000.0);
    assert!((pose(&f).target - Vec3::new(10.5, 0.5, 2.5)).len() < 1.0, "{:?}", pose(&f));
    assert_eq!(f.view3d.keys_held(), 0);
}

/// A house of two rooms in metres: a hall 8 x 5 and a bedroom 4 x 5 behind a wall with a door.
pub(crate) fn house() -> (Facade, [String; 2]) {
    let (mut f, _) = facade();
    exec(&mut f, "selectall", json!({}));
    exec(&mut f, "erase", json!({}));
    let wall = |f: &mut Facade, a: [f64; 2], b: [f64; 2]| {
        let v = exec(f, "wall", json!({"points": [a, b], "thickness": 0.2, "height": 2.7}));
        v.get("handle").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| panic!("{v}"))
    };
    wall(&mut f, [0.0, 0.0], [12.0, 0.0]);
    wall(&mut f, [12.0, 0.0], [12.0, 5.0]);
    wall(&mut f, [12.0, 5.0], [0.0, 5.0]);
    wall(&mut f, [0.0, 5.0], [0.0, 0.0]);
    let middle = wall(&mut f, [8.0, 0.0], [8.0, 5.0]);
    exec(&mut f, "door", json!({"wall": middle, "offset": 2.0, "width": 1.0, "height": 2.1}));
    let floor = |f: &mut Facade, a: [f64; 2], b: [f64; 2]| {
        let v = exec(f, "floor", json!({"outline": [a, [b[0], a[1]], b, [a[0], b[1]]]}));
        exec(f, "ceiling", json!({"outline": [a, [b[0], a[1]], b, [a[0], b[1]]]}));
        v.get("handle").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| panic!("{v}"))
    };
    let rooms = [floor(&mut f, [0.0, 0.0], [8.0, 5.0]), floor(&mut f, [8.0, 0.0], [12.0, 5.0])];
    f.frame(1500.0);
    (f, rooms)
}

#[test]
fn view3d_goes_inside_the_largest_room_and_jumps_to_another() {
    let (mut f, [hall, bedroom]) = house();
    let list: p::Rooms3d = serde_json::from_value(ext(&mut f, ExtRequest::View3dRooms).unwrap()).unwrap();
    assert_eq!(list.rooms.iter().map(|r| (r.handle.clone(), r.area.round())).collect::<Vec<_>>(), [(hall, 40.0), (bedroom.clone(), 20.0)]);
    let s = status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    let e = s.camera.eye;
    assert!(s.view.walking && (0.4..7.6).contains(&e.x) && (0.4..4.6).contains(&e.y) && (e.z - 1.6).abs() < 0.05, "{e:?}");
    // The longest view of a long room is along it.
    assert!(s.camera.forward.x.abs() > 0.8, "{:?}", s.camera.forward);
    let s = status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, room: Some(bedroom), ..Default::default() }));
    assert!((8.4..11.6).contains(&s.camera.eye.x), "{:?}", s.camera.eye);
    let wrong = ExtRequest::View3dWalk(p::Walk3dParams { on: true, room: Some("FFFF".into()), ..Default::default() });
    assert_eq!(ext(&mut f, wrong).unwrap_err().code, ErrorCode::BadParams);
    assert!(f.view3d.walking);
}

#[test]
fn view3d_walls_stop_a_walker_and_doors_let_them_through() {
    let (mut f, _) = house();
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() }));
    let mut walk = |from: [f64; 2], azimuth: f64| {
        let c = f.view3d.view.camera_mut();
        c.set_pose(bidcad_render_gpu::view3d::Pose3d { azimuth, ..c.pose() });
        c.stand(Vec3::new(from[0], from[1], 0.0));
        for _ in 0..60 {
            f.view3d.stride(bidcad_render_gpu::view3d::WalkInput { forward: 1.0, ..Default::default() }, 0.05);
        }
        f.view3d.view.camera().eye()
    };
    let east = std::f64::consts::FRAC_PI_2;
    let e = walk([6.0, 1.0], east);
    assert!((7.4..7.75).contains(&e.x), "the wall stops: {e:?}");
    let e = walk([6.0, 2.5], east);
    assert!(e.x > 9.0, "the door does not: {e:?}");
    // Slanting into a wall goes along it.
    let e = walk([5.0, 1.0], east * 0.5);
    assert!(e.y > 3.0 && e.x < 7.75, "{e:?}");
}

/// What the main thread hears of long work.
fn heard(f: &mut Facade) -> Rc<RefCell<Vec<Option<p::Loading>>>> {
    let list = Rc::new(RefCell::new(Vec::new()));
    let to = Rc::clone(&list);
    f.view3d.loading.listen(Box::new(move |l| to.borrow_mut().push(l)));
    list
}

#[test]
fn a_search_for_shots_is_told_before_it_begins() {
    let (mut f, _) = facade();
    let list = heard(&mut f);
    // Whether there is anything to film here is not the point.
    let ask = p::CmdExecuteParams { id: "model3d.tour.film".into(), params: json!({}) };
    let _ = f.handle(1, Request::CmdExecute(ask), None);
    let mut told: Vec<_> = list.borrow().iter().map(|l| l.map(|l| l.stage)).collect();
    assert_eq!(list.borrow()[0].map(|l| l.total), Some(0));
    told.dedup();
    assert_eq!(told, [Some(p::LoadingStage::Filming), None]);
}

#[test]
fn the_page_stops_the_work_it_was_told_of() {
    let (mut f, _) = facade();
    let list = heard(&mut f);
    let orbit = |f: &mut Facade| {
        list.borrow_mut().clear();
        let ask = p::CmdExecuteParams { id: "model3d.tour.orbit".into(), params: json!({}) };
        let out = f.handle(1, Request::CmdExecute(ask), None).response;
        (out, list.borrow().clone())
    };
    // No memory is shared: it is told how far the work is, and nothing stops it.
    let (out, told) = orbit(&mut f);
    assert!(out.ok.is_some() && told.iter().flatten().all(|l| l.stop.is_none()));
    let shares: Vec<_> = told.iter().flatten().filter(|l| l.total > 0).map(|l| (l.done, l.total)).collect();
    assert!(!shares.is_empty() && shares.windows(2).all(|w| w[0].0 < w[1].0 && w[1].0 <= 100 && w[1].1 == 100), "{shares:?}");
    assert_eq!(told.last(), Some(&None));
    // It is: whoever writes the number of this work into it stops it.
    let flag = Rc::new(Cell::new(0));
    let read = Rc::clone(&flag);
    f.view3d.loading.stopped_by(Box::new(move || read.get()));
    let (out, told) = orbit(&mut f);
    let number = told.iter().flatten().find_map(|l| l.stop).unwrap();
    assert!(out.ok.is_some(), "the number of nothing");
    flag.set(number);
    let (out, _) = orbit(&mut f);
    assert!(out.ok.is_some(), "the number of work that is over");
    flag.set(number + 2);
    let before = f.session.doc().unwrap().model.iter().count();
    let (out, told) = orbit(&mut f);
    let e = out.err.unwrap();
    assert_eq!((e.code, e.command.as_deref()), (ErrorCode::Cancelled, Some("model3d.tour.orbit")));
    assert!(out.delta.committed.is_empty() && f.session.doc().unwrap().model.iter().count() == before);
    assert_eq!((told.iter().flatten().filter(|l| l.stop.is_some()).count(), told.last()), (1, Some(&None)));
    // A command that is not known to take long says so when it does.
    list.borrow_mut().clear();
    ok(&mut f, Request::CmdScript(p::TextParams { text: "model3d.tour.orbit\n\n\n\n\n".into() }));
    let mut stages: Vec<_> = list.borrow().iter().map(|l| l.map(|l| l.stage)).collect();
    stages.dedup();
    assert_eq!(stages, [Some(p::LoadingStage::Working), None]);
}

thread_local! {
    static TIME: Cell<f64> = const { Cell::new(1.0) };
}

/// A table, a tower, a wall, 50 different boxes and 50 equal trees, turned on in 3D but not drawn yet.
pub(crate) fn grove() -> (Facade, Rc<RefCell<Vec<Option<p::Loading>>>>) {
    let (mut f, _) = facade();
    exec(&mut f, "view3d", json!({"on": false}));
    f.frame(1100.0);
    exec(&mut f, "wall", json!({"points": [[0, -5], [60, -5]], "thickness": 0.2, "height": 2.7}));
    for i in 0..50 {
        exec(&mut f, "component", json!({"id": "tree", "at": [i * 4, 20]}));
        exec(&mut f, "box", json!({"at": [i, 10], "to": [f64::from(i) + 0.5, 10.5], "height": 0.5 + f64::from(i) * 0.01}));
    }
    // Every object takes a while.
    f.view3d.making.clock = || {
        TIME.with(|t| {
            t.set(t.get() + 5.0);
            t.get()
        })
    };
    let list = heard(&mut f);
    exec(&mut f, "view3d", json!({"on": true}));
    (f, list)
}

#[test]
fn view3d_large_scenes_arrive_in_parts_and_say_so() {
    let (mut f, list) = grove();
    let has = |f: &Facade, c: Category3d| f.view3d.view.scene().nodes.iter().any(|n| n.category == c);
    let mut frames = 0;
    let mut walls_first = false;
    while frames == 0 || f.view3d.making.building() {
        f.frame(2000.0 + f64::from(frames) * 16.0);
        frames += 1;
        assert!(frames < 200);
        walls_first |= has(&f, Category3d::Wall) && f.view3d.making.stage() == p::LoadingStage::Scene;
        if frames == 1 {
            let first = list.borrow()[0].expect("said when it starts");
            assert!(first.stage == p::LoadingStage::Scene && first.done < 10 && first.total > 50, "{first:?}");
            let (_, d) = f.after_frame();
            assert!(d.unwrap().view3d.unwrap().building && f.wants_frame());
        }
    }
    assert!(walls_first && frames > 5, "{frames}");
    f.frame(3000.0);
    let said = list.borrow().clone();
    assert!(said.iter().flatten().any(|l| l.stage == p::LoadingStage::Plants && l.done > 0), "{said:?}");
    let stages: Vec<_> = said.iter().flatten().map(|l| l.stage as u8).collect();
    assert!(stages.is_sorted(), "the trees begin when all the rest is there: {said:?}");
    assert_eq!(said.last(), Some(&None), "and then nothing");
    // In parts or at once: the same scene.
    let whole = bidcad_scene::build(f.session.doc().unwrap(), &bidcad_scene::BuildOptions::default());
    let names = |s: &bidcad_scene::Scene| s.nodes.iter().map(|n| (n.handle, s.meshes[n.mesh as usize].indices.len())).collect::<Vec<_>>();
    assert_eq!(names(f.view3d.view.scene()), names(&whole));
    assert!(!f.view3d.info(&f.session, &f.renderer, true, None).building);
}

#[test]
fn view3d_is_being_prepared_until_a_picture_shows_the_model() {
    use p::LoadingStage::Scene;
    let (mut f, list) = grove();
    (f.renderer.draws3d, f.renderer.warming) = (true, u32::MAX);
    let mut frames = 0;
    let mut run = |f: &mut Facade| {
        f.frame(2000.0 + f64::from(frames) * 16.0);
        frames += 1;
        assert!(frames < 300);
    };
    let mut ready = 0;
    while ready < 5 {
        run(&mut f);
        ready += u32::from(!f.view3d.making.building());
        let now = list.borrow().last().copied().flatten().expect("the sky alone is not the end");
        assert!(now.stage == Scene && now.done == 0, "{now:?}");
        assert!(f.wants_frame());
    }
    f.renderer.warming = 0;
    // The first picture with the model ends it.
    run(&mut f);
    assert_eq!(list.borrow().last(), Some(&None));
    // Shown again: the same, and something that is out of the picture is not waited for.
    exec(&mut f, "view3d", json!({"on": false}));
    run(&mut f);
    exec(&mut f, "view3d", json!({"on": true}));
    f.renderer.warming = 2;
    run(&mut f);
    run(&mut f);
    assert_eq!(list.borrow().last().copied().flatten().map(|l| l.stage), Some(Scene));
    run(&mut f);
    assert_eq!(list.borrow().last(), Some(&None));
}

#[test]
fn view3d_of_an_empty_drawing_prepares_nothing() {
    let mut f = Facade::default();
    let list = heard(&mut f);
    (f.renderer.draws3d, f.renderer.warming) = (true, 3);
    exec(&mut f, "view3d", json!({"on": true}));
    for i in 0..6 {
        f.frame(1000.0 + f64::from(i) * 16.0);
    }
    assert_eq!(list.borrow().last().copied().flatten().map(|l| l.stage), None);
}

#[test]
fn view3d_parts_end_when_the_plan_is_shown_and_when_all_is_needed() {
    let (mut f, list) = grove();
    f.frame(2000.0);
    exec(&mut f, "view3d", json!({"on": false}));
    f.frame(2016.0);
    assert_eq!(list.borrow().last(), Some(&None), "nobody waits for a view that is not shown");
    exec(&mut f, "view3d", json!({"on": true}));
    f.frame(2032.0);
    assert!(f.view3d.making.building());
    // Edits go on meanwhile, and what is shown stays.
    let shown = f.view3d.view.scene().nodes.len();
    exec(&mut f, "box", json!({"at": [0, 30], "to": [1, 31], "height": 1}));
    f.frame(2048.0);
    assert!(f.view3d.view.scene().nodes.len() >= shown);
    // A picture is made of all of it.
    let (file, _) = f.view3d.scene_for_render(&f.session, &p::Scene3dParams::default()).unwrap();
    assert!(!f.view3d.making.building() && file.triangles > 104.0 * 12.0, "{}", file.triangles);
}

#[test]
fn files_and_models_say_what_they_wait_for() {
    use p::LoadingStage as L;
    let (mut f, _) = facade();
    let list = heard(&mut f);
    let stages = |list: &Rc<RefCell<Vec<Option<p::Loading>>>>| {
        std::mem::take(&mut *list.borrow_mut()).into_iter().map(|l| l.map(|l| l.stage)).collect::<Vec<_>>()
    };
    let saved = f.handle(1, Request::DocSave(p::DocSaveParams { name: Some("a.dxf".into()), version: None, binary: false }), None).bytes.unwrap();
    assert_eq!(stages(&list), [Some(L::Saving), None]);
    let open = |name: &str| Request::DocOpen(p::DocOpenParams { name: name.into(), path: None, title: None, restore: false });
    assert!(f.handle(2, open("a.dxf"), Some(&saved)).response.err.is_none());
    f.frame(2000.0);
    let said = stages(&list);
    assert_eq!((said[0], said[1], said.last()), (Some(L::Reading), Some(L::Building), Some(&None)), "{said:?}");
    assert!(f.handle(3, open("b.dxf"), Some(b"no drawing")).response.err.is_some());
    assert_eq!(stages(&list), [Some(L::Reading), None], "a refused file ends the message too");
    exec(&mut f, "model3d.fromplan", json!({"preview": true}));
    assert_eq!(stages(&list), [], "looking at a plan makes nothing");
    f.handle(4, Request::CmdStart(p::CmdStartParams { name: "import3d".into() }), None);
    f.handle(5, Request::CmdInput(p::CmdInputParams { input: p::Input::Text("/none.glb".into()) }), None);
    assert_eq!(stages(&list), [Some(L::Importing), None], "the file named to a running command");
}

#[test]
fn a_vertical_picture_is_the_middle_of_the_view() {
    let camera = |fov: f64, ortho: f64| bidcad_scene::SceneCamera {
        name: String::new(),
        handle: bidcad_engine::doc::Handle(0),
        transform: bidcad_engine::geom::Mat4::IDENTITY,
        fov,
        ortho,
        exposure: 1.0,
        focus: 0.0,
        opening: 0.0,
    };
    let view = 16.0 / 9.0;
    let seen = |shape: Option<f64>| {
        let mut c = camera(1.2, 8.0);
        super::narrow(&mut c, shape, view);
        ((c.fov / 2.0).tan(), c.ortho)
    };
    let (across, wide) = seen(None);
    for (shape, k) in [(9.0 / 16.0, 81.0 / 256.0), (1.0, 9.0 / 16.0), (view, 1.0), (21.0 / 9.0, 1.0)] {
        let (a, w) = seen(Some(shape));
        assert!((a - across * k).abs() < 1e-12 && (w - wide * k).abs() < 1e-12, "{shape}");
        // As tall as the view, or less for a wide one.
        assert!(a / shape <= across / view + 1e-12);
    }
    for broken in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(seen(Some(broken)), (across, wide));
    }
}

#[test]
fn a_picture_can_be_made_again_from_the_same_view() {
    let (mut f, _) = facade();
    f.frame(2000.0);
    let ask = |f: &mut Facade, view: Option<Vec<f64>>, shape: Option<f64>| {
        let q = p::Scene3dParams { view, shape, ..Default::default() };
        f.view3d.scene_for_render(&f.session, &q)
    };
    let (first, bytes) = ask(&mut f, None, Some(0.5)).unwrap();
    let view = first.view.clone().unwrap();
    // Somebody looks elsewhere meanwhile.
    exec(&mut f, "view3d", json!({"direction": "top"}));
    f.frame(9000.0);
    assert_ne!(ask(&mut f, None, Some(0.5)).unwrap().1, bytes);
    let (again, same) = ask(&mut f, Some(view.clone()), Some(0.5)).unwrap();
    assert_eq!((again.view, same == bytes), (first.view, true));
    let broken = |i: usize, x: f64| {
        let mut v = view.clone();
        v[i] = x;
        v
    };
    for v in [vec![], vec![0.0; 19], vec![1.0; 20], broken(0, 9.0), broken(3, f64::NAN), broken(3, 1e300), broken(16, 7.0), broken(18, 0.0)] {
        assert!(ask(&mut f, Some(v), None).is_err());
    }
}

#[test]
fn view3d_renders_reuse_the_scene_of_the_view() {
    let (mut f, _) = facade();
    let render = |f: &mut Facade| f.handle_ext(1, ExtRequest::View3dScene(p::Scene3dParams::default()), None).bytes.unwrap();
    let first = render(&mut f);
    assert_eq!(render(&mut f), first);
    assert_eq!(f.view3d.making.builds, 1, "nothing changed: nothing is made again");
    // A scene that is half made is finished first: a render shows everything.
    exec(&mut f, "box", json!({"at": [5, 5], "to": [6, 6], "height": 1}));
    let doc = std::sync::Arc::clone(&f.session.state().unwrap().doc);
    f.view3d.making.start(&mut f.view3d.view, &doc, true);
    assert!(f.view3d.making.building() && f.view3d.making.objects() == 1);
    let whole = bidcad_raytrace::scene_from_bytes(&render(&mut f)).unwrap();
    assert_eq!(whole.nodes.len(), 3);
    assert!(!f.view3d.making.building());
}

fn mode(f: &mut Facade, params: Value) -> p::View3dInfo {
    let r = Request::CmdExecute(p::CmdExecuteParams { id: "view3d.mode".into(), params });
    ok(f, r).1.view3d.unwrap()
}

#[test]
fn view3d_modes_change_the_look_and_the_grid_and_are_told() {
    let (mut f, _) = facade();
    let first = f.view3d.info(&f.session, &f.renderer, true, None);
    assert_eq!((first.mode, first.style), (p::View3dMode::Materials, p::View3dStyle::Shaded));
    let seen = |m: &str| json!({"mode": m});
    let solid = mode(&mut f, seen("solid"));
    assert_eq!((solid.mode, solid.style, solid.options.grid), (p::View3dMode::Solid, p::View3dStyle::Flat, true));
    let lines = mode(&mut f, json!({"mode": "wireframe", "hiddenLines": "gone"}));
    assert_eq!((lines.mode, lines.style), (p::View3dMode::Wireframe, p::View3dStyle::VisibleLines));
    // Each mode keeps its own look, and nothing of this makes the scene again.
    assert_eq!(mode(&mut f, seen("rendered")).style, p::View3dStyle::Shaded);
    assert_eq!(mode(&mut f, seen("solid")).style, p::View3dStyle::Flat);
    assert_eq!(mode(&mut f, seen("wireframe")).style, p::View3dStyle::VisibleLines);
    assert_eq!(f.view3d.making.builds, 1);
}

#[test]
fn view3d_pictures_show_in_rendered_only_and_never_a_stale_one() {
    use bidcad_render_gpu::view3d::Picture3d;
    let picture = || Picture3d::Pixels { width: 4, height: 3, rgba: vec![255; 48] };
    let (mut f, _) = facade();
    let mut now = 1000.0;
    // A frame, and the number of what it shows.
    let mut frame = |f: &mut Facade| {
        now += 16.0;
        f.frame(now);
        let heard = f.after_frame().0;
        let c = f.view3d.camera();
        assert_eq!((c.width, c.height), (W as u32, H as u32));
        (heard.map(|h| h.turn), c.turn, c.scene)
    };
    let (_, turn, _) = frame(&mut f);
    assert!(!f.show_picture(picture(), turn), "only the realistic mode asks for pictures");
    mode(&mut f, json!({"mode": "rendered"}));
    let (_, turn, scene) = frame(&mut f);
    assert!(f.show_picture(picture(), turn));
    assert!(f.wants_frame(), "it is drawn");
    // Drawn, and the selection too: it stays.
    assert_eq!(frame(&mut f).1, turn);
    let at = px(&f, 1.5, 1.0, 1.0);
    click(&mut f, at);
    assert_eq!((frame(&mut f).1, selection(&f).len()), (turn, 1));
    assert!(f.view3d.view.has_picture());
    // A line of the plan is no change of the model.
    exec(&mut f, "line", json!({"points": [[20, 20], [30, 20]]}));
    frame(&mut f);
    assert_eq!(frame(&mut f).1, turn);
    // Another object is; so are taking it back and turning the view. The page hears of each.
    let (mut last, mut model) = (turn, scene);
    let changes: [fn(&mut Facade); 3] = [
        |f| drop(exec(f, "box", json!({"at": [5, 5], "to": [6, 6], "height": 1}))),
        |f| drop(ok(f, Request::CmdLine(p::TextParams { text: "u".into() }))),
        |f| drag(f, 1, [400.0, 300.0], [500.0, 340.0]),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        change(&mut f);
        let (heard, turn, now) = frame(&mut f);
        assert!(turn != last && heard == Some(turn), "change {i}: {heard:?} {turn}");
        assert_eq!(now != model, i < 2, "change {i}: turning is no other model");
        model = now;
        assert!(!f.show_picture(picture(), last) && !f.view3d.view.has_picture(), "change {i}");
        assert!(f.show_picture(picture(), turn));
        last = turn;
    }
    // Another mode, a layout and the plan show none.
    mode(&mut f, json!({"mode": "materials"}));
    frame(&mut f);
    assert!(!f.view3d.view.has_picture());
    mode(&mut f, json!({"mode": "rendered"}));
    let (_, turn, _) = frame(&mut f);
    assert!(f.show_picture(picture(), turn));
    exec(&mut f, "view3d", json!({"on": false}));
    f.frame(9000.0);
    assert!(!f.view3d.view.has_picture() && !f.show_picture(picture(), turn));
}
