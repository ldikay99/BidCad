//! The plan and the 3D view side by side, natively: 800 x 600, or whatever the window becomes.

use bidcad_engine::cmd::SplitView;
use bidcad_engine::geom::Vec2;
use bidcad_protocol::{self as p, ExtRequest, Half3d, PointerKind, Request, ResultValue, StateDelta};
use serde_json::{Value, json};

use super::{GAP, Layout, MIN_ALONG, layout};
use crate::Facade;
use crate::view3d::tests::{H, W, click, drag, entity, event, exec, ext, facade, grove, newest_corner, ok, pointer, px, selection, send};

const LEFT: [f64; 2] = [200.0, 300.0];

/// The clock of the frames, `ms` later.
fn tick(ms: f64) -> f64 {
    thread_local!(static NOW: std::cell::Cell<f64> = const { std::cell::Cell::new(1000.0) });
    NOW.with(|n| {
        n.set(n.get() + ms);
        n.get()
    })
}

/// The drawing of [`facade`] with both halves, the plan on the left and in use.
fn split() -> (Facade, [String; 2]) {
    let (mut f, handles) = facade();
    exec(&mut f, "view3d", json!({"on": false}));
    f.frame(tick(16.0));
    exec(&mut f, "zoom.extents", json!({}));
    exec(&mut f, "view3d.split", json!({"on": true}));
    settle(&mut f);
    (f, handles)
}

#[track_caller]
fn settle(f: &mut Facade) {
    for _ in 0..40 {
        f.frame(tick(400.0));
        f.after_frame();
        if !f.wants_frame() {
            return;
        }
    }
    let (v, c) = (&f.view3d, f.view3d.view.camera());
    panic!(
        "never idle: moving {} building {} held {} keys {} redraw {} {:?}",
        c.moving(),
        v.making.building(),
        v.held,
        v.keys_held(),
        v.view.needs_redraw(),
        f.renderer
    );
}

fn l(f: &Facade) -> Layout {
    f.halves.layout.unwrap()
}

/// Where a point of the plan is on the canvas.
fn plan_px(f: &Facade, x: f64, y: f64) -> [f64; 2] {
    let (v, r) = (f.session.state().unwrap().view(), l(f).plan);
    let k = v.height / r.height;
    [r.x + r.width / 2.0 + (x - v.center.x) / k, r.y + r.height / 2.0 - (y - v.center.y) / k]
}

/// Where a point of the scene is on the canvas.
fn model_px(f: &Facade, x: f64, y: f64, z: f64) -> [f64; 2] {
    let (q, r) = (px(f, x, y, z), l(f).model);
    [q[0] + r.x, q[1] + r.y]
}

fn info(f: &mut Facade) -> p::View3dInfo {
    serde_json::from_value(ext(f, ExtRequest::View3dInfo).unwrap()["view"].clone()).unwrap()
}

fn drawn(f: &Facade) -> (u32, u32, u32) {
    (f.renderer.frames2d, f.renderer.frames3d, f.renderer.composed)
}

fn resize(f: &mut Facade, width: f64, height: f64, dpr: f64) -> StateDelta {
    ok(f, Request::InputResize(p::ResizeEvent { width, height, dpr })).1
}

fn typed(f: &mut Facade, text: &str) {
    ok(f, Request::CmdLine(p::TextParams { text: text.into() }));
}

fn key(f: &mut Facade, kind: p::KeyKind, key: &str, code: &str) {
    ok(f, Request::InputKey(p::KeyEvent { kind, key: key.into(), code: code.into(), modifiers: p::Modifiers::default(), repeat: false, half: None }));
}

// ---------------- the layout ----------------

#[test]
fn halves_are_whole_device_pixels_and_fill_the_canvas() {
    for (w, h) in [(1440.0, 800.0), (801.0, 333.0), (390.0, 640.0), (1000.4, 1000.7), (640.0, 306.0)] {
        for dpr in [1.0, 1.25, 1.5, 2.0, 3.0] {
            for ratio in [0.1, 0.37, 0.5, 0.9] {
                for direction in ["auto", "columns", "rows"] {
                    for swap in [false, true] {
                        let how = SplitView { ratio, swap, direction, active: "plan" };
                        let l = layout(w, h, dpr, &how).unwrap_or_else(|| panic!("{w} x {h}: {how:?}"));
                        let [a, b] = l.device;
                        let (along, across) = if l.stacked { (3, 2) } else { (2, 3) };
                        let whole = [(w * dpr).round() as u32, (h * dpr).round() as u32];
                        let gap = (GAP * dpr).round() as u32;
                        assert_eq!(a[along] + b[along] + gap, whole[usize::from(l.stacked)], "{w} x {h} at {dpr}: {how:?} {l:?}");
                        assert!(a[across] == b[across] && a[across] == whole[usize::from(!l.stacked)]);
                        assert!(a[along].min(b[along]) >= (MIN_ALONG * dpr) as u32, "{l:?}");
                        let first = |r: [u32; 4]| r[0] + r[1] == 0;
                        assert_eq!((first(a), first(b)), (!swap, swap));
                        assert!((l.plan.width * dpr - f64::from(a[2])).abs() < 1e-6);
                        // Every point of the canvas is in one of them.
                        let at = |r: p::CanvasRect| l.at(r.x + r.width / 2.0, r.y + r.height / 2.0);
                        assert_eq!((at(l.plan), at(l.model)), (Half3d::Plan, Half3d::Model));
                    }
                }
            }
        }
    }
}

#[test]
fn wide_canvases_go_side_by_side_tall_ones_one_above_the_other_and_small_ones_not_at_all() {
    let how = SplitView::default();
    assert!(!layout(1200.0, 700.0, 1.0, &how).unwrap().stacked);
    assert!(layout(390.0, 640.0, 3.0, &how).unwrap().stacked, "a phone held upright");
    assert!(!layout(740.0, 250.0, 3.0, &how).unwrap().stacked, "and on its side");
    // What was asked for does not leave two usable halves: the other way does.
    let rows = SplitView { direction: "rows", ..how };
    assert!(!layout(740.0, 250.0, 1.0, &rows).unwrap().stacked);
    for (w, h) in [(390.0, 260.0), (900.0, 150.0), (100.0, 900.0), (1.0, 1.0)] {
        assert_eq!(layout(w, h, 1.0, &how), None, "{w} x {h}");
    }
}

// ---------------- in, out, and what is drawn ----------------

#[test]
fn split_shows_both_and_a_half_that_did_not_change_is_not_drawn_again() {
    let (mut f, _) = split();
    let i = info(&mut f);
    let s = i.split.unwrap();
    assert!(i.on && s.shown && !s.stacked && s.active == Half3d::Plan, "{s:?}");
    assert_eq!((s.plan.width + s.model.width + GAP, s.plan.height), (W, H));
    assert_eq!(f.session.viewport_px, (s.plan.width, H));
    let c = f.view3d.view.camera().canvas();
    assert_eq!((c.css_width, c.css_height), (s.model.width, H));
    let made = f.view3d.making.builds;
    // Idle draws nothing.
    let before = drawn(&f);
    f.frame(tick(16.0));
    assert!(!f.wants_frame());
    assert_eq!(drawn(&f), before);
    // The crosshair in the plan is no news for the 3D view.
    pointer(&mut f, PointerKind::Move, [60.0, 40.0], -1);
    settle(&mut f);
    let now = drawn(&f);
    assert_eq!((now.0, now.1, now.2), (before.0 + 1, before.1, before.2 + 1));
    // Orbiting is none for the plan (which loses its crosshair first).
    pointer(&mut f, PointerKind::Move, [600.0, 60.0], -1);
    settle(&mut f);
    let before = drawn(&f);
    drag(&mut f, 1, [600.0, 60.0], [660.0, 90.0]);
    settle(&mut f);
    let now = drawn(&f);
    assert_eq!((now.0, now.1, now.2), (before.0, before.1 + 1, before.2 + 1));
    // An edit is news for both, without asking.
    exec(&mut f, "box", json!({"at": [5, 5], "to": [6, 6], "height": 1}));
    settle(&mut f);
    assert!(drawn(&f).0 > now.0 && drawn(&f).1 > now.1);
    assert_eq!(f.view3d.making.builds, made + 1, "one scene for both");
}

#[test]
fn split_goes_in_and_out_from_everywhere() {
    let (mut f, _) = facade();
    // From the 3D view: that half stays in use.
    exec(&mut f, "view3d.split", json!({}));
    assert_eq!(info(&mut f).split.unwrap().active, Half3d::Model);
    // 3D alone, the plan alone, the same command.
    exec(&mut f, "view3d", json!({"on": true}));
    let i = info(&mut f);
    assert!(i.on && i.split.is_none() && f.in3d() && f.halves.layout.is_none());
    assert_eq!(f.view3d.view.camera().canvas().css_width, W);
    exec(&mut f, "view3d.split", json!({}));
    exec(&mut f, "view3d", json!({"on": false}));
    assert!(!info(&mut f).on && !f.shows3d());
    assert_eq!(f.session.viewport_px, (W, H));
    exec(&mut f, "view3d.split", json!({"active": "plan", "on": true}));
    let (_, d) = ok(&mut f, Request::CmdExecute(p::CmdExecuteParams { id: "view3d.split".into(), params: json!({}) }));
    assert!(!d.view3d.unwrap().on);
    settle(&mut f);
    assert_eq!(f.renderer.halves, None);
}

#[test]
fn split_keeps_in_view_what_was_and_gives_the_views_back() {
    for (w, h) in [(800.0, 600.0), (1500.0, 500.0), (500.0, 900.0)] {
        let (mut f, _) = facade();
        resize(&mut f, w, h, 1.0);
        exec(&mut f, "view3d.fit", json!({}));
        settle(&mut f);
        let camera = f.view3d.view.camera().pose();
        exec(&mut f, "view3d", json!({"on": false}));
        exec(&mut f, "zoom.extents", json!({}));
        let v = f.session.state().unwrap().view();
        let scale = v.height / h;
        exec(&mut f, "view3d.split", json!({"on": true}));
        settle(&mut f);
        for (x, y) in [(0.0, 0.0), (11.0, 2.0)] {
            assert_eq!(l(&f).at(plan_px(&f, x, y)[0], plan_px(&f, x, y)[1]), Half3d::Plan, "{w} x {h}");
            let (q, r) = (model_px(&f, x, y, 0.0), l(&f).model);
            assert!(q[0] >= r.x && q[0] <= r.x + r.width && q[1] >= r.y && q[1] <= r.y + r.height, "{w} x {h}: {q:?} {r:?}");
        }
        // The divider uncovers more of the plan at the same scale.
        let now = f.session.pixel_size();
        exec(&mut f, "view3d.split", json!({"ratio": 0.6}));
        assert!((f.session.pixel_size() - now).abs() < 1e-9, "{w} x {h}");
        exec(&mut f, "view3d.split", json!({"ratio": 0.5, "swap": true}));
        exec(&mut f, "view3d.split", json!({"on": false}));
        let back = f.session.state().unwrap().view();
        assert!(back.center == v.center && (back.height / h - scale).abs() < 1e-9 * scale, "{back:?} {v:?}");
        exec(&mut f, "view3d", json!({"on": true}));
        settle(&mut f);
        let p = f.view3d.view.camera().pose();
        assert!((p.distance - camera.distance).abs() < 1e-6 && (p.target - camera.target).len() < 1e-6, "{p:?} {camera:?}");
    }
}

#[test]
fn split_in_and_out_again_and_again_looks_from_the_same_place() {
    for first in ["asked", "seen"] {
        let (mut f, _) = facade();
        exec(&mut f, "view3d", json!({"on": false}));
        // A drawing just opened: everything is to be shown as soon as there is a picture.
        exec(&mut f, "view3d.fit", json!({}));
        if first == "seen" {
            settle(&mut f);
        }
        let mut both = Vec::new();
        let mut alone = Vec::new();
        for _ in 0..4 {
            exec(&mut f, "view3d.split", json!({"on": true}));
            settle(&mut f);
            both.push(f.view3d.view.camera().pose().distance);
            exec(&mut f, "view3d", json!({"on": false}));
            settle(&mut f);
            exec(&mut f, "view3d", json!({"on": true}));
            settle(&mut f);
            alone.push(f.view3d.view.camera().pose().distance);
            exec(&mut f, "view3d", json!({"on": false}));
            settle(&mut f);
        }
        let same = |v: &[f64]| v.iter().all(|d| (d - v[0]).abs() < 1e-6 * v[0]);
        assert!(same(&both) && same(&alone) && both[0] > alone[0], "{first}: {both:?} {alone:?}");
    }
}

// ---------------- the pointer ----------------

#[test]
fn split_pointers_go_to_the_half_they_are_in() {
    let (mut f, [table, tower]) = split();
    // The plan, in its own pixels.
    let q = plan_px(&f, 0.0, 1.0);
    let d = click(&mut f, q);
    assert_eq!((selection(&f), d.view3d.is_none()), (vec![table.clone()], true));
    assert!(f.session.cursor.dist(Vec2::new(0.0, 1.0)) < 1e-6);
    // The 3D view, in its own: it is in use now.
    let q = model_px(&f, 10.5, 0.5, 5.0);
    let d = click(&mut f, q);
    assert_eq!(selection(&f), [table, tower], "chosen in either, chosen in both");
    assert_eq!(d.view3d.map(|v| v.split.unwrap().active), None, "the press said it already");
    assert!(f.in3d());
    // The wheel zooms what it is over, whichever is in use.
    let (plan, camera) = (f.session.state().unwrap().view(), f.view3d.view.camera().pose());
    let wheel = |x: f64| {
        Request::InputWheel(p::WheelEvent {
            x,
            y: 300.0,
            delta_x: 0.0,
            delta_y: -120.0,
            delta_mode: 0,
            modifiers: p::Modifiers::default(),
            trackpad: false,
        })
    };
    ok(&mut f, wheel(LEFT[0]));
    let zoomed = f.session.state().unwrap().view();
    assert!(zoomed.height < plan.height && f.view3d.view.camera().pose() == camera && f.in3d());
    ok(&mut f, wheel(600.0));
    assert!(f.session.state().unwrap().view() == zoomed && f.view3d.view.camera().pose() != camera);
}

#[test]
fn split_drags_stay_in_the_half_they_began_in() {
    let (mut f, [table, _]) = split();
    let camera = f.view3d.view.camera().pose();
    // A window of the plan that ends over the 3D view.
    let a = plan_px(&f, -0.5, 2.5);
    pointer(&mut f, PointerKind::Down, a, 0);
    pointer(&mut f, PointerKind::Move, [700.0, 400.0], -1);
    pointer(&mut f, PointerKind::Up, [700.0, 590.0], 0);
    assert!(selection(&f).contains(&table), "{:?}", selection(&f));
    assert!(f.session.pending_window.is_none() && f.view3d.view.camera().pose() == camera && !f.in3d());
    // An orbit that ends over the plan, with another button on the way.
    let view = f.session.state().unwrap().view();
    pointer(&mut f, PointerKind::Down, [650.0, 50.0], 1);
    pointer(&mut f, PointerKind::Down, [500.0, 60.0], 2);
    pointer(&mut f, PointerKind::Move, [120.0, 90.0], -1);
    pointer(&mut f, PointerKind::Up, [120.0, 90.0], 2);
    pointer(&mut f, PointerKind::Up, [100.0, 90.0], 1);
    assert!(f.view3d.view.camera().pose() != camera && f.view3d.input.drag.is_none());
    assert_eq!(f.session.state().unwrap().view(), view);
    // Afterwards the pointer is where it is.
    pointer(&mut f, PointerKind::Move, LEFT, -1);
    assert_eq!(f.halves.over, Some(Half3d::Plan));
    // A release that got lost holds nothing for ever.
    pointer(&mut f, PointerKind::Down, [650.0, 50.0], 1);
    pointer(&mut f, PointerKind::Down, LEFT, 1);
    pointer(&mut f, PointerKind::Move, [220.0, 300.0], -1);
    pointer(&mut f, PointerKind::Up, [220.0, 300.0], 1);
    assert!(f.session.state().unwrap().view() != view, "the plan was panned");
}

#[test]
fn split_fingers_belong_to_the_half_of_the_first() {
    let (mut f, _) = split();
    let finger = |f: &mut Facade, kind: PointerKind, id: i32, at: [f64; 2]| {
        send(f, p::PointerEvent { pointer: Some(p::PointerType::Touch), pointer_id: Some(id), ..event(kind, at, 0) })
    };
    let (view, camera) = (f.session.state().unwrap().view(), f.view3d.view.camera().pose());
    finger(&mut f, PointerKind::Down, 1, [500.0, 300.0]);
    finger(&mut f, PointerKind::Down, 2, [380.0, 300.0]);
    finger(&mut f, PointerKind::Move, 2, [300.0, 300.0]);
    finger(&mut f, PointerKind::Up, 1, [500.0, 300.0]);
    finger(&mut f, PointerKind::Up, 2, [300.0, 300.0]);
    assert!(f.view3d.view.camera().pose() != camera && f.session.state().unwrap().view() == view);
    assert!(!f.halves.held());
    // The one that is taken away by the system, too.
    finger(&mut f, PointerKind::Down, 3, [500.0, 300.0]);
    finger(&mut f, PointerKind::Leave, 3, [500.0, 300.0]);
    assert!(!f.halves.held() && f.halves.over.is_none());
}

#[test]
fn split_hover_is_shared_and_costs_the_other_half_a_frame_only_when_it_changes() {
    let (mut f, [table, tower]) = split();
    let name = |h: Option<bidcad_engine::doc::Handle>| h.map(|h| h.hex());
    let q = plan_px(&f, 0.0, 0.5);
    pointer(&mut f, PointerKind::Move, q, -1);
    assert_eq!(name(f.view3d.input.hovered), Some(table));
    settle(&mut f);
    let before = drawn(&f).1;
    let q = plan_px(&f, 0.0, 0.6);
    pointer(&mut f, PointerKind::Move, q, -1);
    settle(&mut f);
    assert_eq!(drawn(&f).1, before, "the same object");
    // Over the 3D view: the plan marks it, once.
    let q = model_px(&f, 10.5, 0.5, 5.0);
    pointer(&mut f, PointerKind::Move, q, -1);
    assert_eq!(name(f.renderer.last_hover), Some(tower.clone()));
    assert_eq!(f.renderer.last_cursor, None, "no crosshair in the half without the pointer");
    let overlays = f.renderer.overlays;
    pointer(&mut f, PointerKind::Move, [q[0] + 1.0, q[1]], -1);
    assert_eq!(f.renderer.overlays, overlays);
    // Gone from the canvas: gone from both.
    pointer(&mut f, PointerKind::Leave, q, -1);
    assert_eq!((name(f.renderer.last_hover), name(f.view3d.input.hovered)), (None, None));
}

// ---------------- commands ----------------

#[test]
fn split_a_command_of_the_plan_goes_on_while_somebody_looks_around_in_3d() {
    let (mut f, _) = split();
    typed(&mut f, "line");
    let q = plan_px(&f, -2.0, -2.0);
    click(&mut f, q);
    let camera = f.view3d.view.camera().pose();
    drag(&mut f, 0, [600.0, 80.0], [690.0, 120.0]);
    drag(&mut f, 1, [600.0, 80.0], [640.0, 120.0]);
    assert!(f.view3d.view.camera().pose() != camera);
    assert!(f.session.prompting() && !f.in3d(), "the plan stays in use");
    // The next point of the plan.
    let q = plan_px(&f, 4.0, -2.0);
    click(&mut f, q);
    // And one on the 3D view, which is in use then: the tower's foot.
    f.session.settings.osmode = 1;
    let q = model_px(&f, 10.0, 0.0, 0.0);
    click(&mut f, q);
    assert!(f.in3d() && f.session.prompting());
    ok(&mut f, Request::CmdCancel);
    let mut lines: Vec<_> = f.session.doc().unwrap().model.iter().map(|e| e.kind.clone()).collect();
    let lines = lines.split_off(lines.len() - 2);
    match &lines[..] {
        [bidcad_engine::doc::EntityKind::Line(a), bidcad_engine::doc::EntityKind::Line(b)] => {
            assert!((a.a.x + 2.0).abs() < 0.02 && (a.b.x - 4.0).abs() < 0.02, "{a:?}");
            assert!((b.b.x - 10.0).abs() < 1e-6 && b.b.y.abs() < 1e-6, "{b:?}");
        }
        k => panic!("{k:?}"),
    }
}

#[test]
fn split_comes_and_goes_in_the_middle_of_things() {
    let (mut f, _) = split();
    let toggle = |f: &mut Facade, on: bool| {
        exec(f, "view3d.split", json!({"on": on}));
        f.frame(tick(16.0));
    };
    // Of a command.
    typed(&mut f, "box");
    typed(&mut f, "20,0");
    toggle(&mut f, false);
    assert!(f.session.prompting());
    toggle(&mut f, true);
    typed(&mut f, "21,1");
    typed(&mut f, "2");
    assert!(newest_corner(&f)[0] == 20.0 && !f.session.prompting(), "{:?}", f.session.log);
    // Of an orbit.
    pointer(&mut f, PointerKind::Down, [600.0, 80.0], 1);
    pointer(&mut f, PointerKind::Move, [640.0, 80.0], -1);
    toggle(&mut f, false);
    pointer(&mut f, PointerKind::Move, [650.0, 80.0], -1);
    pointer(&mut f, PointerKind::Up, [650.0, 80.0], 1);
    toggle(&mut f, true);
    assert!(f.view3d.input.drag.is_none() && f.pan.is_none() && !f.halves.held());
    // Of a selection window, in either half.
    pointer(&mut f, PointerKind::Down, [30.0, 30.0], 0);
    toggle(&mut f, false);
    pointer(&mut f, PointerKind::Up, [90.0, 90.0], 0);
    ok(&mut f, Request::CmdCancel);
    toggle(&mut f, true);
    ext(&mut f, ExtRequest::View3dTool(p::Tool3dParams { tool: p::Tool3d::Select })).unwrap();
    pointer(&mut f, PointerKind::Down, [600.0, 30.0], 0);
    pointer(&mut f, PointerKind::Move, [700.0, 90.0], -1);
    toggle(&mut f, false);
    pointer(&mut f, PointerKind::Up, [700.0, 90.0], 0);
    toggle(&mut f, true);
    assert!(!f.view3d.input.cancel_window());
    ext(&mut f, ExtRequest::View3dTool(p::Tool3dParams { tool: p::Tool3d::Turn })).unwrap();
    // Of a walk.
    ext(&mut f, ExtRequest::View3dWalk(p::Walk3dParams { on: true, ..Default::default() })).unwrap();
    key(&mut f, p::KeyKind::Down, "w", "KeyW");
    assert!(f.in3d() && f.view3d.walking && f.view3d.held != 0);
    toggle(&mut f, false);
    assert!(!f.view3d.walking && f.view3d.held == 0 && !f.shows3d());
    toggle(&mut f, true);
    // Undo and redo.
    let n = f.session.doc().unwrap().model.len();
    for (id, left) in [("u", n - 1), ("redo", n)] {
        exec(&mut f, id, json!({}));
        settle(&mut f);
        assert_eq!((f.session.doc().unwrap().model.len(), f.view3d.view.scene().nodes.len()), (left, left));
        assert!(l(&f).plan.width > 0.0);
    }
}

#[test]
fn split_the_divider_moves_during_a_command_and_keeps_both_usable() {
    let (mut f, _) = split();
    typed(&mut f, "line");
    let q = plan_px(&f, -2.0, -2.0);
    click(&mut f, q);
    for i in 0..=40 {
        let r = f64::from(i) / 40.0;
        exec(&mut f, "view3d.split", json!({"ratio": r}));
        f.frame(tick(16.0));
        let l = l(&f);
        assert!(l.plan.width.min(l.model.width) >= MIN_ALONG, "{r}: {l:?}");
        assert_eq!(f.renderer.halves, Some(l));
    }
    assert!(f.session.prompting());
    let q = plan_px(&f, 0.0, -2.0);
    click(&mut f, q);
    assert!(f.session.cursor.dist(Vec2::new(0.0, -2.0)) < 0.02, "{:?}", f.session.cursor);
}

#[test]
fn split_the_keyboard_goes_to_the_half_in_use() {
    let (mut f, _) = split();
    let (view, camera) = (f.session.state().unwrap().view(), f.view3d.view.camera().pose());
    key(&mut f, p::KeyKind::Down, "ArrowRight", "ArrowRight");
    assert_eq!((f.view3d.keys_held(), f.view3d.view.camera().pose()), (0, camera));
    ok(&mut f, Request::ViewZoom(p::ViewZoomParams { factor: 2.0, about: None, half: None }));
    assert!((f.session.state().unwrap().view().height - view.height / 2.0).abs() < 1e-9);
    exec(&mut f, "view3d.split", json!({"active": "model"}));
    key(&mut f, p::KeyKind::Down, "ArrowRight", "ArrowRight");
    assert!(f.view3d.keys_held() != 0 && f.view3d.view.camera().pose() != camera);
    // Going to the other half lets go of them.
    exec(&mut f, "view3d.split", json!({"active": "plan"}));
    assert_eq!(f.view3d.keys_held(), 0);
    // A button of the 3D view held down moves it while the plan is in use.
    let camera = f.view3d.view.camera().pose();
    let held = p::KeyEvent {
        kind: p::KeyKind::Down,
        key: "ArrowUp".into(),
        code: "ArrowUp".into(),
        modifiers: p::Modifiers::default(),
        repeat: false,
        half: Some(Half3d::Model),
    };
    ok(&mut f, Request::InputKey(held.clone()));
    for _ in 0..5 {
        f.frame(tick(16.0));
    }
    assert!(f.view3d.view.camera().pose() != camera && f.view3d.keys_held() != 0 && !f.in3d());
    ok(&mut f, Request::InputKey(p::KeyEvent { kind: p::KeyKind::Up, ..held }));
    assert_eq!(f.view3d.keys_held(), 0);
    // A control over a half says which one it is for.
    let (view, camera) = (f.session.state().unwrap().view(), f.view3d.view.camera().pose());
    ok(&mut f, Request::ViewZoom(p::ViewZoomParams { factor: 2.0, about: None, half: Some(Half3d::Model) }));
    ok(&mut f, Request::ViewPan(p::ViewPanParams { dx: 20.0, dy: 0.0, half: Some(Half3d::Model) }));
    assert!(f.session.state().unwrap().view() == view && f.view3d.view.camera().pose() != camera && !f.in3d());
    exec(&mut f, "view3d.split", json!({"active": "model"}));
    ok(&mut f, Request::ViewPan(p::ViewPanParams { dx: 20.0, dy: 0.0, half: Some(Half3d::Plan) }));
    assert!(f.session.state().unwrap().view() != view);
}

// ---------------- documents, spaces, sizes ----------------

#[test]
fn split_belongs_to_the_drawing_and_survives_going_to_others() {
    let (mut f, _) = split();
    let view = f.session.state().unwrap().view();
    let camera = f.view3d.view.camera().pose();
    ok(&mut f, Request::DocNew(p::DocNewParams { metric: true }));
    settle(&mut f);
    assert!(!f.shows3d() && f.session.viewport_px == (W, H) && f.renderer.halves.is_none());
    // A drawing without any 3D object: an empty half, not a failure.
    exec(&mut f, "view3d.split", json!({}));
    settle(&mut f);
    let i = info(&mut f);
    assert!(i.on && i.objects == 0 && i.split.unwrap().shown);
    click(&mut f, [600.0, 300.0]);
    drag(&mut f, 1, [600.0, 80.0], [640.0, 120.0]);
    ok(&mut f, Request::DocActivate(p::DocIndexParams { index: 0 }));
    settle(&mut f);
    assert!(f.shows3d() && f.view3d.view.scene().nodes.len() == 2);
    assert_eq!(f.session.state().unwrap().view(), view);
    assert!((f.view3d.view.camera().pose().distance - camera.distance).abs() < 1e-6);
    ok(&mut f, Request::DocClose(p::DocCloseParams { index: Some(0) }));
    settle(&mut f);
    assert!(f.shows3d() && f.view3d.view.scene().nodes.is_empty());
    ok(&mut f, Request::DocClose(p::DocCloseParams { index: None }));
    f.frame(tick(16.0));
    assert!(!f.shows3d() && f.renderer.halves.is_none() && !f.wants_frame());
}

#[test]
fn split_a_sheet_or_a_block_has_what_it_needs() {
    let (mut f, _) = split();
    let view = f.session.state().unwrap().view();
    exec(&mut f, "layout.set", json!({"name": "Layout1"}));
    settle(&mut f);
    let i = info(&mut f);
    assert!(!i.on && !i.split.unwrap().shown && f.session.viewport_px == (W, H) && f.renderer.halves.is_none());
    click(&mut f, [600.0, 300.0]);
    exec(&mut f, "layout.set", json!({"name": "Model"}));
    settle(&mut f);
    assert!(f.shows3d() && l(&f).plan.width < W && f.session.state().unwrap().view() == view);
    // The block editor shows its block in both.
    exec(&mut f, "bedit", json!({"name": "Chair", "create": true}));
    settle(&mut f);
    assert!(f.shows3d() && f.view3d.view.scene().nodes.is_empty(), "{:?}", f.session.log);
    exec(&mut f, "box", json!({"at": [0, 0], "to": [1, 1], "height": 1}));
    settle(&mut f);
    assert_eq!(f.view3d.view.scene().nodes.len(), 1);
    exec(&mut f, "bclose", json!({"save": false}));
    settle(&mut f);
    assert!(f.shows3d() && f.view3d.view.scene().nodes.len() == 2);
}

#[test]
fn split_shrinks_to_the_half_in_use_and_comes_back() {
    let (mut f, _) = split();
    for dpr in [1.0, 1.25, 2.0] {
        for (w, h, both) in
            [(1440.0, 800.0, true), (420.0, 700.0, true), (290.0, 280.0, false), (1.0, 1.0, false), (0.0, 0.0, false), (800.0, 600.0, true)]
        {
            for active in ["plan", "model"] {
                exec(&mut f, "view3d.split", json!({"active": active}));
                let d = resize(&mut f, w, h, dpr);
                f.frame(tick(16.0));
                pointer(&mut f, PointerKind::Move, [w / 2.0, h / 2.0], -1);
                drag(&mut f, 1, [w / 3.0, h / 3.0], [w / 2.0, h / 2.0]);
                if w < 1.0 {
                    continue;
                }
                assert_eq!(f.halves.layout.is_some(), both, "{w} x {h}");
                assert_eq!(f.shows3d(), both || active == "model");
                if let Some(v) = d.view {
                    assert_eq!(v.narrow, !both);
                }
                assert!(f.session.state().unwrap().view().height.is_finite());
            }
        }
    }
    assert!(info(&mut f).split.unwrap().shown);
}

#[test]
fn split_points_on_the_canvas_are_told_in_its_pixels() {
    let (mut f, [table, _]) = split();
    let d = ok(&mut f, Request::CmdExecute(p::CmdExecuteParams { id: "view3d.split".into(), params: json!({"swap": true}) })).1;
    let o = d.view.unwrap().origin.unwrap();
    assert_eq!((o.x, o.y), (l(&f).plan.x, 0.0));
    assert!(o.x > 390.0);
    // A lasso around the table.
    f.session.set_selection(Vec::new());
    let points = [(-1.0, -1.0), (4.0, -1.0), (4.0, 3.0), (-1.0, 3.0)].map(|(x, y)| plan_px(&f, x, y)).map(|q| p::Point { x: q[0], y: q[1] });
    ok(&mut f, Request::SelectionLasso(p::LassoParams { points: points.to_vec(), crossing: false, shift: false }));
    assert_eq!(selection(&f), [table]);
}

#[test]
fn split_renders_from_the_camera_of_the_3d_half() {
    let (mut f, _) = split();
    assert!(!f.in3d(), "even while the plan is in use");
    let (_, _) = (ext(&mut f, ExtRequest::View3dScene(p::Scene3dParams::default())).unwrap(), ());
    let eye = f.view3d.view.camera().eye();
    drag(&mut f, 1, [600.0, 80.0], [700.0, 120.0]);
    assert!((f.view3d.view.camera().eye() - eye).len() > 0.01);
    let got = ext(&mut f, ExtRequest::View3dScene(p::Scene3dParams::default())).unwrap();
    assert_eq!(got["camera"], Value::from(""), "the view, not a camera of the drawing");
}

#[test]
fn split_an_object_moved_in_the_plan_moves_in_3d() {
    let (mut f, [table, _]) = split();
    let q = plan_px(&f, 0.0, 1.0);
    click(&mut f, q);
    settle(&mut f);
    typed(&mut f, "move");
    typed(&mut f, "0,0");
    let to = plan_px(&f, 0.0, 6.0);
    pointer(&mut f, PointerKind::Move, to, -1);
    typed(&mut f, "0,6");
    settle(&mut f);
    assert_eq!(entity(&mut f, &table)["placement"]["m"][1][3], json!(6.0));
    let h = f.session.doc().unwrap().model.iter().next().unwrap().handle;
    let b = f.view3d.view.bounds_of(&[h]).unwrap();
    assert!((b.0.y - 6.0).abs() < 1e-6, "{b:?}");
    // And seen there: a click on it in 3D finds it at its new place.
    f.session.set_selection(Vec::new());
    let q = model_px(&f, 1.5, 7.0, 1.0);
    click(&mut f, q);
    assert_eq!(selection(&f), [table]);
}

#[test]
fn split_draws_both_again_for_a_new_canvas_picture() {
    let (mut f, _) = split();
    let before = drawn(&f);
    f.view3d.view.mark_dirty();
    f.renderer.stale = true;
    settle(&mut f);
    let now = drawn(&f);
    assert_eq!((now.0, now.1, now.2), (before.0 + 1, before.1 + 1, before.2 + 1), "one picture for both");
    let _: ResultValue = ok(&mut f, Request::ViewGet).0;
}

#[test]
fn split_goes_on_while_a_large_scene_is_built_in_slices() {
    let (mut f, said) = grove();
    exec(&mut f, "view3d", json!({"on": false}));
    exec(&mut f, "view3d.split", json!({"on": true}));
    f.frame(tick(16.0));
    assert!(f.view3d.making.building() && f.renderer.halves.is_some(), "both halves show before the 3D is ready");
    let plan = f.renderer.frames2d;
    assert!(plan > 0);
    // Slices of the scene do not draw the plan again.
    for _ in 0..3 {
        f.frame(tick(16.0));
    }
    assert!(f.view3d.making.building() && f.renderer.frames2d == plan);
    // The plan is edited, the divider moved and the split left and entered meanwhile.
    let q = plan_px(&f, 0.0, 1.0);
    click(&mut f, q);
    assert_eq!(selection(&f).len(), 1);
    typed(&mut f, "move");
    typed(&mut f, "0,0");
    typed(&mut f, "0,3");
    exec(&mut f, "view3d.split", json!({"ratio": 0.4}));
    f.frame(tick(16.0));
    exec(&mut f, "view3d.split", json!({"on": false}));
    f.frame(tick(16.0));
    exec(&mut f, "view3d.split", json!({"on": true}));
    let mut frames = 0;
    while f.view3d.making.building() {
        f.frame(tick(16.0));
        frames += 1;
        assert!(frames < 400, "never ready");
    }
    settle(&mut f);
    assert_eq!(said.borrow().last(), Some(&None), "nothing is waited for any more");
    let whole = bidcad_scene::build(f.session.doc().unwrap(), &bidcad_scene::BuildOptions::default());
    assert_eq!(f.view3d.view.scene().nodes.len(), whole.nodes.len());
}

/// The point of it all: a wall drawn in the plan is moved there, and the model made from that plan moves
/// beside it without being asked.
#[test]
fn split_a_model_that_follows_its_plan_moves_with_it() {
    let (mut f, _) = facade();
    exec(&mut f, "view3d", json!({"on": false}));
    ok(&mut f, Request::DocNew(p::DocNewParams { metric: true }));
    exec(&mut f, "setvar", json!({"name": "INSUNITS", "value": 6}));
    let mut wall = |x0: f64, y0: f64, x1: f64, y1: f64| {
        exec(&mut f, "pline", json!({"vertices": [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], "closed": true}));
        f.session.doc().unwrap().model.iter().last().unwrap().handle.hex()
    };
    wall(0.0, 0.0, 9.0, 7.0);
    wall(0.2, 0.2, 8.8, 6.8);
    let inner = wall(2.0, 3.0, 7.0, 3.12);
    exec(&mut f, "model3d.fromplan", json!({"units": "m", "roof": "none", "cameras": false, "lamps": false, "layers": {"*": "wall"}}));
    exec(&mut f, "model3d.follow", json!({"on": true}));
    exec(&mut f, "zoom.extents", json!({}));
    exec(&mut f, "view3d.split", json!({"on": true}));
    settle(&mut f);
    // How far along y the free wall stands in the picture of the 3D view.
    let stands = |f: &Facade| {
        let v = &f.view3d.view;
        let free = |b: &(bidcad_engine::geom::Vec3, bidcad_engine::geom::Vec3)| b.0.x > 1.5 && b.1.x < 7.5 && b.1.y - b.0.y < 0.3 && b.1.z > 2.0;
        v.scene().nodes.iter().filter_map(|n| v.bounds_of(&[n.handle])).find(free).map(|b| (b.0.y + b.1.y) / 2.0)
    };
    assert!((stands(&f).expect("the free wall is there") - 3.06).abs() < 0.02);
    let before = drawn(&f);
    // Picked and moved in the plan half as a person does.
    let (on, to) = (plan_px(&f, 4.0, 3.0), plan_px(&f, 4.0, 4.5));
    click(&mut f, on);
    let model: Vec<String> = selection(&f);
    exec(&mut f, "move", json!({"handles": [inner], "from": [0, 0], "to": [0, 1.5]}));
    pointer(&mut f, PointerKind::Move, to, -1);
    settle(&mut f);
    assert!((stands(&f).expect("still there") - 4.56).abs() < 0.02, "{:?} (picked {model:?})", stands(&f));
    let now = drawn(&f);
    assert!(now.0 > before.0 && now.1 > before.1, "both halves were drawn again: {before:?} {now:?}");
    // One undo takes both back.
    exec(&mut f, "undo", json!({}));
    settle(&mut f);
    assert!((stands(&f).expect("back") - 3.06).abs() < 0.02);
}
