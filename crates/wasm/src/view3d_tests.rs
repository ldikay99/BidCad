//! The 3D view behind the facade, natively: a drawing of boxes, without a device.

use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ErrorCode, ExtRequest, Request, ResultValue, StateDelta};
use serde_json::{Value, json};

use crate::Facade;

const W: f64 = 800.0;
const H: f64 = 600.0;

fn ok(f: &mut Facade, r: Request) -> (ResultValue, StateDelta) {
    let m = r.method();
    let out = f.handle(1, r, None).response;
    match out.ok {
        Some(v) => (v, out.delta),
        None => panic!("{m} failed: {:?}", out.err),
    }
}

fn exec(f: &mut Facade, id: &str, params: Value) -> Value {
    match ok(f, Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params })).0 {
        ResultValue::Json(v) => v,
        other => panic!("{other:?}"),
    }
}

fn ext(f: &mut Facade, r: ExtRequest) -> Result<Value, p::ErrorInfo> {
    let out = f.handle_ext(1, r, None).response;
    match (out.ok, out.err) {
        (Some(ResultValue::Json(v)), None) => Ok(v),
        (_, Some(e)) => Err(e),
        other => panic!("{other:?}"),
    }
}

fn status(f: &mut Facade, r: ExtRequest) -> p::View3dStatus {
    serde_json::from_value(ext(f, r).unwrap()).unwrap()
}

/// Two boxes in metres seen from the south west: a table (3 x 2, 1 high) and a tower at (10, 0).
fn facade() -> (Facade, [String; 2]) {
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

fn event(kind: p::PointerKind, at: [f64; 2], button: i16) -> p::PointerEvent {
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

fn send(f: &mut Facade, e: p::PointerEvent) -> StateDelta {
    ok(f, Request::InputPointer(e)).1
}

fn pointer(f: &mut Facade, kind: p::PointerKind, at: [f64; 2], button: i16) -> StateDelta {
    send(f, event(kind, at, button))
}

fn click(f: &mut Facade, at: [f64; 2]) -> StateDelta {
    pointer(f, p::PointerKind::Down, at, 0);
    pointer(f, p::PointerKind::Up, at, 0)
}

fn drag(f: &mut Facade, button: i16, a: [f64; 2], b: [f64; 2]) {
    pointer(f, p::PointerKind::Down, a, button);
    pointer(f, p::PointerKind::Move, b, -1);
    pointer(f, p::PointerKind::Up, b, button);
}

/// Where a point of the scene (metres) shows.
fn px(f: &Facade, x: f64, y: f64, z: f64) -> [f64; 2] {
    f.view3d.view.camera().project(Vec3::new(x, y, z)).unwrap().0
}

fn near(a: [f64; 2], b: [f64; 2], tolerance: f64) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < tolerance
}

fn selection(f: &Facade) -> Vec<String> {
    f.session.selection().iter().map(|h| h.hex()).collect()
}

fn entity(f: &mut Facade, handle: &str) -> Value {
    let q = p::QueryEntitiesParams { handles: Some(vec![handle.to_string()]), limit: None };
    match ok(f, Request::QueryEntities(q)).0 {
        ResultValue::Entities(e) => e.entities[0].fields.clone(),
        other => panic!("{other:?}"),
    }
}

/// The corner of the newest object, drawing units.
fn newest_corner(f: &Facade) -> [f64; 3] {
    let e = f.session.doc().unwrap().model.iter().last().unwrap().clone();
    match &e.kind {
        bidcad_engine::doc::EntityKind::Model3d(m) => [m.placement.m[0][3], m.placement.m[1][3], m.placement.m[2][3]],
        k => panic!("{k:?}"),
    }
}

#[test]
fn view3d_turns_on_builds_once_and_turns_off() {
    let (mut f, _) = facade();
    assert_eq!((f.view3d.builds, f.renderer.frames3d), (1, 1));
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
    assert_eq!(f.view3d.builds, 1);
    // A new object does.
    exec(&mut f, "box", json!({"at": [5, 5], "to": [6, 6], "height": 1}));
    f.frame(1048.0);
    assert_eq!(f.view3d.builds, 2);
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
    let wheel =
        |delta_y| Request::InputWheel(p::WheelEvent { x: at[0], y: at[1], delta_x: 0.0, delta_y, delta_mode: 0, modifiers: p::Modifiers::default() });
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
    send(&mut f, e);
    assert_eq!(selection(&f), std::slice::from_ref(&tower));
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
    let esc = p::KeyEvent { kind: p::KeyKind::Down, key: "Escape".into(), code: "Escape".into(), modifiers: p::Modifiers::default(), repeat: false };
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
    pointer(&mut f, p::PointerKind::Down, [5.0, 5.0], 2);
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
    let s = status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true }));
    assert!(s.view.walking && (s.camera.eye.z - 1.6).abs() < 1e-6 && s.camera.elevation == 0.0, "{:?}", s.camera);
    let key = |kind, code: &str| {
        Request::InputKey(p::KeyEvent { kind, key: "w".into(), code: code.into(), modifiers: p::Modifiers::default(), repeat: false })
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
    assert!((gone - 0.9).abs() < 0.02, "half a second at 1.8 m/s: {gone}");
    // Escape ends the walk; so does a view a command asks for.
    let esc = p::KeyEvent { kind: p::KeyKind::Down, key: "Escape".into(), code: "Escape".into(), modifiers: p::Modifiers::default(), repeat: false };
    let (_, d) = ok(&mut f, Request::InputKey(esc));
    assert!(!d.view3d.unwrap().walking);
    status(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true }));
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
    assert!(pinched.azimuth == turned.azimuth && (turned.distance / pinched.distance - 2.0).abs() < 1e-6, "{pinched:?}");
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
        (ExtRequest::View3dScene(p::Scene3dParams { camera: Some("nobody".into()), hidden: false }), ErrorCode::BadParams),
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
    let less = f.handle_ext(1, ExtRequest::View3dScene(p::Scene3dParams { camera: None, hidden: true }), None).bytes.unwrap();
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
