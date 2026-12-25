//! The facade, natively: every request kind, the deltas, files, input events and hostile params.

use bidcad_protocol::{self as p, ErrorCode, Request, ResultValue, StateDelta};
use serde_json::json;

use crate::Facade;

fn call(f: &mut Facade, r: Request) -> p::Response {
    let kind = r.result_kind();
    let out = f.handle(1, r, None);
    if let Some(ok) = &out.response.ok {
        assert_eq!(ok.kind(), kind, "result kind");
    }
    out.response
}

fn ok(f: &mut Facade, r: Request) -> (ResultValue, StateDelta) {
    let m = r.method();
    let resp = call(f, r);
    match resp.ok {
        Some(v) => (v, resp.delta),
        None => panic!("{m} failed: {:?}", resp.err),
    }
}

fn fail(f: &mut Facade, r: Request) -> p::ErrorInfo {
    let m = r.method();
    let resp = call(f, r);
    resp.err.unwrap_or_else(|| panic!("{m} should fail"))
}

fn line(text: &str) -> Request {
    Request::CmdLine(p::TextParams { text: text.into() })
}

fn exec(id: &str, params: serde_json::Value) -> Request {
    Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params })
}

fn entities(f: &Facade) -> usize {
    f.session.doc().map(|d| d.model.iter().count()).unwrap_or(0)
}

fn pointer(kind: p::PointerKind, x: f64, y: f64, button: i16) -> Request {
    Request::InputPointer(p::PointerEvent {
        kind,
        x,
        y,
        button,
        buttons: 0,
        modifiers: p::Modifiers::default(),
        world: None,
        time: 0.0,
        pointer: None,
        pointer_id: None,
    })
}

#[test]
fn every_host_hook_is_installed_at_init() {
    let _f = Facade::default();
    assert!(crate::hooks::installed(), "set_io, set_write_as, set_entity_codec and set_deliver");
}

#[test]
fn the_first_delta_carries_the_whole_state() {
    let mut f = Facade::default();
    let (v, d) = ok(&mut f, Request::EngineHello);
    match v {
        ResultValue::Hello(h) => assert_eq!(h.protocol_version, p::PROTOCOL_VERSION),
        other => panic!("{other:?}"),
    }
    assert_eq!(d.revision, 1);
    assert_eq!(d.active_doc, Some(Some(0)));
    assert_eq!(d.docs.as_ref().map(Vec::len), Some(1));
    assert_eq!(d.prompt.as_ref().map(|p| p.text.as_str()), Some("Command:"));
    assert!(d.settings_changed);
    // Nothing changed: same revision, empty delta.
    let (_, d) = ok(&mut f, Request::SelectionGet);
    assert_eq!(d.revision, 1);
    assert!(d.docs.is_none() && d.prompt.is_none() && d.log_append.is_empty() && d.committed.is_empty());
}

#[test]
fn a_line_at_the_command_line_bumps_the_revision_and_is_committed_then_undone() {
    let mut f = Facade::default();
    let (_, d0) = ok(&mut f, Request::EngineHello);
    let (_, d) = ok(&mut f, line("line 0,0 10,0 10,10"));
    assert!(d.revision > d0.revision);
    assert!(d.log_append.iter().any(|l| l.contains("LINE")), "{:?}", d.log_append);
    assert_eq!(d.running, Some(Some("line".into())));
    assert!(d.docs.as_ref().is_some_and(|docs| docs[0].dirty && docs[0].entities == 2));
    let (_, d) = ok(&mut f, Request::CmdInput(p::CmdInputParams { input: p::Input::Enter }));
    assert_eq!(d.running, Some(None));
    match d.committed.as_slice() {
        [p::Committed::Interactive { name, inputs, .. }] => {
            assert_eq!(name, "line");
            assert_eq!(inputs.first(), Some(&p::Input::Point(p::Point::new(0.0, 0.0))));
        }
        other => panic!("{other:?}"),
    }
    let rev = d.revision;
    let (_, d) = ok(&mut f, exec("u", json!({})));
    assert!(d.revision > rev);
    assert_eq!(entities(&f), 0);
    assert!(matches!(d.committed.as_slice(), [p::Committed::Execute { id, snapshot: true, .. }] if id == "u"), "{:?}", d.committed);
}

#[test]
fn save_reopen_and_snapshot_round_trip() {
    let mut f = Facade::default();
    ok(&mut f, exec("circle", json!({"center": [0, 0], "radius": 5})));
    let out = f.handle(2, Request::DocSave(p::DocSaveParams { name: None, version: Some(p::DxfVersion::R2013), binary: false }), None);
    let saved = out.bytes.expect("bytes");
    match out.response.ok {
        Some(ResultValue::Saved(s)) => {
            assert_eq!(s.name, "Drawing1.dxf");
            assert_eq!(s.byte_length as usize, saved.len());
            assert_eq!(s.mime, "image/vnd.dxf");
        }
        other => panic!("{other:?}"),
    }
    let docs = out.response.delta.docs.expect("the save changed the document");
    assert!(!docs[0].dirty);
    assert_eq!(docs[0].title, "Drawing1.dxf");

    // Reopen the bytes: a second document with the circle, clean.
    let out = f.handle(3, Request::DocOpen(p::DocOpenParams { name: "copy.dxf".into(), title: None, restore: false, path: None }), Some(&saved));
    assert!(matches!(out.response.ok, Some(ResultValue::Opened(p::Opened { index: 1, .. }))), "{:?}", out.response);
    assert_eq!(entities(&f), 1);
    assert_eq!(out.response.delta.active_doc, Some(Some(1)));
    assert!(out.response.delta.tables_changed.is_some_and(|t| t.layers && t.blocks), "another document: refetch tables");

    // Snapshot both documents and restore them into a fresh facade.
    ok(&mut f, exec("circle", json!({"center": [9, 9], "radius": 1})));
    let out = f.handle(4, Request::DocSnapshot, None);
    let data = out.bytes.expect("snapshot bytes");
    let Some(ResultValue::Snapshot(snap)) = out.response.ok else { panic!("{:?}", out.response) };
    assert_eq!(snap.active, Some(1));
    assert_eq!(snap.docs.len(), 2);
    assert!(snap.docs[1].dirty);
    // A snapshot does not save anything.
    assert!(f.session.state().unwrap().is_dirty());
    let mut g = Facade::default();
    for part in &snap.docs {
        let bytes = &data[part.offset as usize..(part.offset + part.length) as usize];
        let out = g.handle(
            5,
            Request::DocOpen(p::DocOpenParams {
                name: part.name.clone(),
                title: Some(part.title.clone()),
                restore: part.dirty,
                path: part.path.clone(),
            }),
            Some(bytes),
        );
        assert!(out.response.err.is_none(), "{:?}", out.response.err);
    }
    let restored = &g.session.docs[2];
    assert_eq!(restored.title, "copy.dxf");
    assert!(restored.is_dirty(), "restored work is unsaved");
    assert_eq!(restored.doc.model.iter().count(), 2);
}

#[test]
fn a_drawing_opened_from_the_virtual_filesystem_keeps_its_path_through_a_snapshot() {
    let mut f = Facade::default();
    ok(&mut f, exec("circle", json!({"center": [0, 0], "radius": 2})));
    let out = f.handle(1, Request::DocSave(p::DocSaveParams { name: Some("site.dxf".into()), version: None, binary: false }), None);
    let saved = out.bytes.expect("bytes");
    f.session.vfs.put("plans/site.dxf", saved).unwrap();
    ok(&mut f, exec("open", json!({"path": "plans/site.dxf"})));
    let out = f.handle(2, Request::DocSnapshot, None);
    let Some(ResultValue::Snapshot(snap)) = out.response.ok else { panic!("{:?}", out.response) };
    let part = snap.docs.last().unwrap();
    assert_eq!(part.path.as_deref(), Some("plans/site.dxf"));
    let data = out.bytes.unwrap();
    let mut g = Facade::default();
    let bytes = &data[part.offset as usize..(part.offset + part.length) as usize];
    let open = p::DocOpenParams { name: part.name.clone(), title: Some(part.title.clone()), restore: part.dirty, path: part.path.clone() };
    let out = g.handle(3, Request::DocOpen(open), Some(bytes));
    assert!(out.response.err.is_none(), "{:?}", out.response.err);
    let docs = out.response.delta.docs.unwrap();
    assert_eq!(docs.last().unwrap().path.as_deref(), Some("plans/site.dxf"));
    // A path longer than any VFS path is refused.
    let long = p::DocOpenParams { name: "a.dxf".into(), title: None, restore: false, path: Some("x".repeat(p::MAX_VFS_PATH + 1)) };
    assert_eq!(g.handle(4, Request::DocOpen(long), Some(bytes)).response.err.map(|e| e.code), Some(ErrorCode::TooLarge));
}

#[test]
fn bad_files_are_errors() {
    let mut f = Facade::default();
    let open = |name: &str| Request::DocOpen(p::DocOpenParams { name: name.into(), title: None, restore: false, path: None });
    assert_eq!(fail(&mut f, open("a.dxf")).code, ErrorCode::Protocol, "no bytes");
    let out = f.handle(1, open("a.dxf"), Some(b"0\nSECTION\n2\nENTITIES\n0\nHATCH\n91\n999999999\n"));
    let _ = out.response; // a damaged file may open with notes or fail; it must not panic
    let out = f.handle(1, open("a.dxf"), Some(&[0xFF; 64]));
    assert!(out.response.err.is_some_and(|e| e.code == ErrorCode::Io));
    let e = fail(&mut f, Request::DocSave(p::DocSaveParams { name: Some("a.png".into()), version: None, binary: false }));
    assert_eq!(e.code, ErrorCode::BadParams);
}

/// QA1-014 end to end: a file the reader refuses reaches the UI as an `io` error with the
/// reader's stable code as its `reason` and a plain sentence, never a parameter error.
#[test]
fn unreadable_files_carry_the_readers_stable_code() {
    let mut f = Facade::default();
    let open = |name: &str| Request::DocOpen(p::DocOpenParams { name: name.into(), title: None, restore: false, path: None });
    let docs = f.session.docs.len();
    for (name, bytes, reason) in [
        ("empty.dxf", &b""[..], "file.empty"),
        ("garbage.dxf", &b"this is not a drawing\nat all\n"[..], "file.not-drawing"),
        ("cut.dxf", &b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n"[..], "file.truncated"),
        ("notes.txt", &b"hello"[..], "file.unsupported-type"),
    ] {
        let e = f.handle(1, open(name), Some(bytes)).response.err.unwrap_or_else(|| panic!("{name} opened"));
        assert_eq!(e.code, ErrorCode::Io, "{name}: {e:?}");
        assert_eq!(e.reason.as_deref(), Some(reason), "{name}: {e:?}");
        assert_eq!(e.command.as_deref(), Some("open"), "{name}");
        assert!(!e.message.contains("invalid parameters"), "{name}: {}", e.message);
        // The reason goes over the wire; an error without one leaves the key out.
        let wire = serde_json::to_value(&e).unwrap();
        assert_eq!(wire["reason"], reason);
    }
    assert_eq!(f.session.docs.len(), docs);
    let e = fail(&mut f, open("a.dxf"));
    assert!(serde_json::to_value(&e).unwrap().get("reason").is_none(), "{e:?}");
    // Every code the readers define maps to a reason a person reads.
    for code in bidcad_io::ReadError::ALL {
        assert!(code.code().starts_with("file."), "{code:?}");
    }
}

#[test]
fn journal_records_replay_into_a_fresh_engine() {
    let mut f = Facade::default();
    let mut records = Vec::new();
    for r in [line("line 0,0 5,5 "), exec("circle", json!({"center": [1, 1], "radius": 2})), line("rectang 0,0 3,3")] {
        let (_, d) = ok(&mut f, r);
        records.extend(d.committed);
    }
    assert_eq!(records.len(), 3, "{records:?}");
    let mut g = Facade::default();
    for rec in records {
        // Through JSON, as the journal stores them.
        let rec: p::Committed = serde_json::from_value(serde_json::to_value(&rec).unwrap()).unwrap();
        let (_, d) = ok(&mut g, Request::JournalReplay(p::ReplayParams { record: rec }));
        assert!(d.committed.is_empty(), "a replay is not journaled again");
    }
    assert_eq!(entities(&g), entities(&f));
}

#[test]
fn pointer_clicks_place_points_through_the_view() {
    let mut f = Facade::default();
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: 800.0, height: 600.0, dpr: 2.0 }));
    assert_eq!(f.renderer.size, Some((800.0, 600.0, 2.0)));
    ok(&mut f, Request::ViewSet(p::ViewSetParams { center: p::Point::new(0.0, 0.0), height: 60.0 }));
    ok(&mut f, line("line"));
    // The canvas centre is the view centre; 10 px is 1 unit.
    ok(&mut f, pointer(p::PointerKind::Down, 400.0, 300.0, 0));
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Move, 500.0, 200.0, -1));
    let c = d.cursor.expect("a move reports the cursor");
    assert!((c.world.x - 10.0).abs() < 1e-9 && (c.world.y - 10.0).abs() < 1e-9, "{c:?}");
    assert!(f.renderer.last_preview > 0, "the rubber band reaches the renderer");
    ok(&mut f, pointer(p::PointerKind::Down, 500.0, 200.0, 0));
    ok(&mut f, pointer(p::PointerKind::Down, 0.0, 0.0, 2)); // secondary click = Enter
    assert!(f.session.running.is_none());
    let d = f.session.doc().unwrap();
    let l = d.model.iter().next().unwrap();
    match &l.kind {
        bidcad_engine::doc::EntityKind::Line(l) => {
            assert!(l.a.xy().near(bidcad_engine::geom::Vec2::new(0.0, 0.0), 1e-6), "{l:?}");
            assert!(l.b.xy().near(bidcad_engine::geom::Vec2::new(10.0, 10.0), 1e-6), "{l:?}");
        }
        other => panic!("{other:?}"),
    }
    // An idle click on the line selects it.
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Down, 450.0, 250.0, 0));
    assert_eq!(d.selection.map(|s| s.len()), Some(1));
    // Escape clears it.
    let (_, d) = ok(
        &mut f,
        Request::InputKey(p::KeyEvent {
            kind: p::KeyKind::Down,
            key: "Escape".into(),
            code: String::new(),
            modifiers: p::Modifiers::default(),
            repeat: false,
            half: None,
        }),
    );
    assert_eq!(d.selection, Some(vec![]));
}

#[test]
fn press_and_drag_selects_with_a_window() {
    let mut f = Facade::default();
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: 800.0, height: 600.0, dpr: 1.0 }));
    ok(&mut f, Request::ViewSet(p::ViewSetParams { center: p::Point::new(0.0, 0.0), height: 60.0 }));
    ok(&mut f, exec("circle", json!({"center": [0, 0], "radius": 1})));
    ok(&mut f, pointer(p::PointerKind::Down, 300.0, 400.0, 0));
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Up, 500.0, 200.0, 0));
    assert_eq!(d.selection.map(|s| s.len()), Some(1));
}

/// 800 x 600 CSS px showing (-40,-30)..(40,30): world (x, y) is pixel (400 + 10x, 300 - 10y).
fn framed() -> Facade {
    let mut f = Facade::default();
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: 800.0, height: 600.0, dpr: 1.0 }));
    ok(&mut f, Request::ViewSet(p::ViewSetParams { center: p::Point::new(0.0, 0.0), height: 60.0 }));
    f
}

fn px(x: f64, y: f64) -> (f64, f64) {
    (400.0 + 10.0 * x, 300.0 - 10.0 * y)
}

fn handle_of(v: &ResultValue) -> String {
    match v {
        ResultValue::Json(j) => j["handle"].as_str().or_else(|| j["handles"][0].as_str()).unwrap_or_default().to_string(),
        other => panic!("{other:?}"),
    }
}

fn line_end(f: &Facade, h: &str) -> (f64, f64) {
    let h = bidcad_protocol::map::handle(h).unwrap();
    match &f.session.doc().unwrap().entity(h).unwrap().kind {
        bidcad_engine::doc::EntityKind::Line(l) => (l.b.x, l.b.y),
        other => panic!("{other:?}"),
    }
}

#[test]
fn dragging_a_cold_grip_stretches_the_object_in_one_step() {
    let mut f = framed();
    let (v, _) = ok(&mut f, exec("line", json!({"points": [[0, 0], [10, 0]]})));
    let h = handle_of(&v);
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![h.clone()] }));
    let (gx, gy) = px(10.0, 0.0);
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Down, gx + 1.0, gy, 0));
    assert_eq!(d.running, Some(Some("grip".into())), "a press on the grip makes it hot");
    assert!(d.prompt.as_ref().is_some_and(|p| p.text.contains("** STRETCH **")), "{:?}", d.prompt);
    ok(&mut f, pointer(p::PointerKind::Move, gx + 50.0, gy, -1));
    let (tx, ty) = px(20.0, 0.0);
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Up, tx, ty, 0));
    assert_eq!(d.running, Some(None));
    assert!(matches!(d.committed.as_slice(), [p::Committed::Interactive { origin: p::Origin::Grip { .. }, .. }]), "{:?}", d.committed);
    let (x, y) = line_end(&f, &h);
    assert!((x - 20.0).abs() < 1e-6 && y.abs() < 1e-6, "({x}, {y})");
}

fn touch(kind: p::PointerKind, x: f64, y: f64) -> Request {
    Request::InputPointer(p::PointerEvent {
        kind,
        x,
        y,
        button: 0,
        buttons: 0,
        modifiers: p::Modifiers::default(),
        world: None,
        time: 0.0,
        pointer: Some(p::PointerType::Touch),
        pointer_id: None,
    })
}

#[test]
fn a_finger_picks_and_grabs_grips_further_away_than_a_mouse() {
    let mut f = framed();
    ok(&mut f, exec("line", json!({"points": [[0, 0], [10, 0]]})));
    let (mx, my) = px(5.0, 0.0);
    // 12 px above the line: outside the mouse's pick box, inside a finger's.
    ok(&mut f, pointer(p::PointerKind::Down, mx, my - 12.0, 0));
    ok(&mut f, pointer(p::PointerKind::Up, mx, my - 12.0, 0));
    assert!(f.session.selection().is_empty(), "a mouse 12 px away picks nothing");
    // The click opened a two-click selection window; forget it.
    f.session.pending_window = None;
    let (_, d) = ok(&mut f, touch(p::PointerKind::Down, mx, my - 12.0));
    ok(&mut f, touch(p::PointerKind::Up, mx, my - 12.0));
    assert_eq!(d.selection.map(|s| s.len()), Some(1), "a finger 12 px away picks the line");
    // 10 px diagonal from the end grip: a mouse misses it, a finger makes it hot.
    let (gx, gy) = px(10.0, 0.0);
    ok(&mut f, pointer(p::PointerKind::Move, gx + 10.0, gy - 10.0, -1));
    assert!(f.session.grip_at(f.session.cursor).is_none(), "a mouse misses the grip");
    let (_, d) = ok(&mut f, touch(p::PointerKind::Down, gx + 10.0, gy - 10.0));
    assert!(d.prompt.as_ref().is_some_and(|p| p.text.contains("** STRETCH **")), "{:?}", d.prompt);
    // A mouse event afterwards is back to the mouse's reach.
    ok(&mut f, pointer(p::PointerKind::Move, gx, gy, -1));
    assert!(!f.session.touch_pointer);
}

#[test]
fn clicking_a_grip_leaves_it_hot_until_the_next_click() {
    let mut f = framed();
    let (v, _) = ok(&mut f, exec("line", json!({"points": [[0, 0], [10, 0]]})));
    let h = handle_of(&v);
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![h.clone()] }));
    let (gx, gy) = px(10.0, 0.0);
    ok(&mut f, pointer(p::PointerKind::Down, gx, gy, 0));
    ok(&mut f, pointer(p::PointerKind::Up, gx + 1.0, gy, 0));
    assert!(f.session.running.is_some(), "a click (no drag) keeps the grip hot");
    // Space cycles the grip modes; the prompt shows the mode.
    let (_, d) = ok(&mut f, Request::CmdInput(p::CmdInputParams { input: p::Input::Enter }));
    assert!(d.prompt.as_ref().is_some_and(|p| p.text.contains("** MOVE **")), "{:?}", d.prompt);
    let (tx, ty) = px(10.0, 5.0);
    ok(&mut f, pointer(p::PointerKind::Down, tx, ty, 0));
    assert!(f.session.running.is_none());
    let (x, y) = line_end(&f, &h);
    assert!((x - 10.0).abs() < 1e-6 && (y - 5.0).abs() < 1e-6, "MOVE moved the line: ({x}, {y})");
}

#[test]
fn grip_start_answers_a_grip_menu_option() {
    let mut f = framed();
    let (v, _) = ok(&mut f, exec("line", json!({"points": [[0, 0], [10, 0]]})));
    let h = handle_of(&v);
    ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: vec![h.clone()] }));
    // Hovering the end grip offers its menu.
    let (gx, gy) = px(10.0, 0.0);
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Move, gx, gy, -1));
    let grip = d.cursor.and_then(|c| c.grip).expect("the end grip has options");
    assert_eq!(grip.handle, h);
    assert!(grip.menu.iter().any(|m| m.keyword == "Lengthen" && m.label == "Lengthen"), "{:?}", grip.menu);
    let (_, d) = ok(&mut f, Request::GripStart(p::GripStartParams { handle: h.clone(), index: grip.index, keyword: Some("Lengthen".into()) }));
    assert!(d.prompt.as_ref().is_some_and(|p| p.text.contains("LENGTHEN")), "{:?}", d.prompt);
    ok(&mut f, Request::CmdLine(p::TextParams { text: "5".into() }));
    let (x, _) = line_end(&f, &h);
    assert!((x - 15.0).abs() < 1e-6, "{x}");
    // Hostile params are refused, not trapped.
    fail(&mut f, Request::GripStart(p::GripStartParams { handle: "zz".into(), index: 0, keyword: None }));
    fail(&mut f, Request::GripStart(p::GripStartParams { handle: h, index: 99, keyword: None }));
}

#[test]
fn a_lasso_replaces_the_press_window_and_selects_what_it_encloses() {
    let mut f = framed();
    ok(&mut f, exec("circle", json!({"center": [0, 0], "radius": 1})));
    ok(&mut f, exec("circle", json!({"center": [20, 0], "radius": 1})));
    // No press, no window to turn into a lasso.
    fail(&mut f, Request::SelectionLasso(p::LassoParams::default()));
    let (sx, sy) = px(-3.0, -3.0);
    ok(&mut f, pointer(p::PointerKind::Down, sx, sy, 0));
    assert!(f.session.pending_window.is_some());
    ok(&mut f, Request::SelectionLasso(p::LassoParams::default()));
    assert!(f.session.pending_window.is_none(), "the lasso replaces the window");
    let path: Vec<p::Point> = [(-3.0, -3.0), (3.0, -3.0), (3.0, 3.0), (-3.0, 3.0)]
        .into_iter()
        .map(|(x, y)| {
            let (a, b) = px(x, y);
            p::Point::new(a, b)
        })
        .collect();
    let (_, d) = ok(&mut f, Request::SelectionLasso(p::LassoParams { points: path.clone(), crossing: false, shift: false }));
    assert_eq!(d.selection.map(|s| s.len()), Some(1));
    // The release after the lasso does not close a window.
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Up, sx, sy, 0));
    assert!(d.selection.is_none());
    // Hostile paths.
    let nan = vec![p::Point::new(f64::NAN, 0.0); 3];
    fail(&mut f, Request::SelectionLasso(p::LassoParams { points: nan, crossing: false, shift: false }));
    let huge = vec![p::Point::new(1.0, 1.0); bidcad_engine::interact::MAX_LASSO_POINTS + 1];
    assert_eq!(fail(&mut f, Request::SelectionLasso(p::LassoParams { points: huge, crossing: true, shift: false })).code, ErrorCode::TooLarge);
}

#[test]
fn overlapping_objects_offer_a_cycling_list() {
    let mut f = framed();
    let (a, _) = ok(&mut f, exec("line", json!({"points": [[-5, 0], [5, 0]]})));
    let (b, _) = ok(&mut f, exec("line", json!({"points": [[0, -5], [0, 5]]})));
    let (a, b) = (handle_of(&a), handle_of(&b));
    let (cx, cy) = px(0.0, 0.0);
    // Selection cycling off: a click picks one.
    ok(&mut f, pointer(p::PointerKind::Move, cx, cy, -1));
    let (ResultValue::Candidates(all), _) = ok(&mut f, Request::SelectionCycle) else { panic!() };
    assert_eq!(all.len(), 2, "Shift+Space lists both under the cursor");
    assert!(all.iter().all(|c| c.kind == "Line" && c.layer == "0"));
    ok(&mut f, Request::SettingsSet(p::SettingsSetParams { values: json!({"selectionCycling": true}), theme: None }));
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Move, cx, cy, -1));
    assert!(d.cursor.is_some_and(|c| c.cycling), "the badge marks overlapping objects");
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Down, cx, cy, 0));
    let list = d.cycling.expect("a click on overlapping objects lists them");
    assert_eq!(list.candidates.len(), 2);
    assert!(d.selection.is_none(), "nothing picked yet");
    ok(&mut f, pointer(p::PointerKind::Up, cx, cy, 0));
    let (_, d) = ok(&mut f, Request::SelectionPickCycled(p::PickCycledParams { handle: b.clone(), shift: false }));
    assert_eq!(d.selection, Some(vec![b]));
    assert!(!f.session.selection().iter().any(|h| bidcad_protocol::map::hex(*h) == a));
    fail(&mut f, Request::SelectionPickCycled(p::PickCycledParams { handle: "not hex".into(), shift: false }));
}

#[test]
fn deltas_carry_the_view_when_it_changes() {
    let mut f = Facade::default();
    let (_, d) = ok(&mut f, Request::EngineHello);
    assert!(d.view.is_some(), "the first delta maps the canvas");
    let (_, d) = ok(&mut f, Request::SelectionGet);
    assert!(d.view.is_none(), "unchanged");
    let (_, d) = ok(&mut f, Request::InputResize(p::ResizeEvent { width: 640.0, height: 480.0, dpr: 1.0 }));
    assert_eq!(d.view.as_ref().map(|v| v.viewport_width), Some(640.0));
    let (_, d) = ok(
        &mut f,
        Request::InputWheel(p::WheelEvent {
            x: 10.0,
            y: 10.0,
            delta_x: 0.0,
            delta_y: -100.0,
            delta_mode: 0,
            modifiers: p::Modifiers::default(),
            trackpad: false,
        }),
    );
    assert!(d.view.is_some(), "a wheel zoom moves it");
}

#[test]
fn the_cursor_reports_the_polar_tracking_path() {
    let mut f = framed();
    ok(&mut f, line("line 0,0"));
    // Along +X from the base point: polar tracking at 0°.
    let (x, y) = px(3.5, 0.05);
    let (_, d) = ok(&mut f, pointer(p::PointerKind::Move, x, y, -1));
    let c = d.cursor.expect("cursor");
    let t = c.track.expect("on the polar path");
    assert_eq!(t.name, "Polar");
    assert_eq!(t.distance, "3.5000");
    assert_eq!(t.angle, "0°");
}

#[test]
fn wheel_zoom_and_pan_change_the_view() {
    let mut f = Facade::default();
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: 800.0, height: 600.0, dpr: 1.0 }));
    let (ResultValue::View(v0), _) = ok(&mut f, Request::ViewSet(p::ViewSetParams { center: p::Point::new(0.0, 0.0), height: 60.0 })) else {
        panic!()
    };
    ok(
        &mut f,
        Request::InputWheel(p::WheelEvent {
            x: 400.0,
            y: 300.0,
            delta_x: 0.0,
            delta_y: -100.0,
            delta_mode: 0,
            modifiers: p::Modifiers::default(),
            trackpad: false,
        }),
    );
    let (ResultValue::View(v1), _) = ok(&mut f, Request::ViewGet) else { panic!() };
    assert!(v1.height < v0.height, "scrolling up zooms in");
    let (ResultValue::View(v2), _) = ok(&mut f, Request::ViewPan(p::ViewPanParams { dx: 100.0, dy: 0.0, half: None })) else { panic!() };
    assert!(v2.center.x < v1.center.x, "dragging right moves the drawing right");
    // Middle-button drag pans as well.
    ok(&mut f, pointer(p::PointerKind::Down, 100.0, 100.0, 1));
    ok(&mut f, pointer(p::PointerKind::Move, 100.0, 150.0, -1));
    ok(&mut f, pointer(p::PointerKind::Up, 100.0, 150.0, 1));
    let (ResultValue::View(v3), _) = ok(&mut f, Request::ViewGet) else { panic!() };
    assert!(v3.center.y > v2.center.y);
    let (ResultValue::View(v4), _) = ok(&mut f, Request::ViewZoom(p::ViewZoomParams { factor: 2.0, about: None, half: None })) else { panic!() };
    assert!((v4.height - v3.height / 2.0).abs() < 1e-9);
    ok(&mut f, exec("circle", json!({"center": [100, 100], "radius": 1})));
    let (ResultValue::View(v5), _) = ok(&mut f, Request::ViewZoomExtents) else { panic!() };
    assert!((v5.center.x - 100.0).abs() < 1e-6);
    assert!(f.renderer.scene_changes > 0);
}

fn timed(kind: p::PointerKind, x: f64, y: f64, button: i16, time: f64) -> Request {
    Request::InputPointer(p::PointerEvent {
        kind,
        x,
        y,
        button,
        buttons: 0,
        modifiers: p::Modifiers::default(),
        world: None,
        time,
        pointer: None,
        pointer_id: None,
    })
}

fn view(f: &mut Facade) -> p::View {
    match ok(f, Request::ViewGet).0 {
        ResultValue::View(v) => v,
        other => panic!("{other:?}"),
    }
}

/// The drawing point under CSS pixel (`x`, `y`) of view `v`.
fn under(v: &p::View, x: f64, y: f64) -> (f64, f64) {
    let px = v.height / v.viewport_height;
    (v.center.x + (x - v.viewport_width / 2.0) * px, v.center.y - (y - v.viewport_height / 2.0) * px)
}

#[test]
fn navigation_keeps_the_point_under_the_cursor_and_redraws_each_step() {
    let mut f = Facade::default();
    ok(&mut f, Request::InputResize(p::ResizeEvent { width: 800.0, height: 600.0, dpr: 2.0 }));
    ok(&mut f, Request::ViewSet(p::ViewSetParams { center: p::Point::new(10.0, 20.0), height: 60.0 }));
    // Wheel zoom about the cursor: the drawing point under it stays put.
    let v0 = view(&mut f);
    let before = under(&v0, 600.0, 150.0);
    let scenes = f.renderer.scene_changes;
    let wheel = |dy: f64| {
        Request::InputWheel(p::WheelEvent {
            x: 600.0,
            y: 150.0,
            delta_x: 0.0,
            delta_y: dy,
            delta_mode: 0,
            modifiers: p::Modifiers::default(),
            trackpad: false,
        })
    };
    ok(&mut f, wheel(-120.0));
    assert!(f.renderer.scene_changes > scenes, "a wheel step redraws at once");
    let v1 = view(&mut f);
    assert!(v1.height < v0.height);
    let after = under(&v1, 600.0, 150.0);
    assert!((after.0 - before.0).abs() < 1e-9 && (after.1 - before.1).abs() < 1e-9, "{before:?} {after:?}");
    ok(&mut f, wheel(120.0));
    let v2 = view(&mut f);
    assert!((v2.height - v0.height).abs() < 1e-9 * v0.height, "zooming back out returns to the same height");
    // Middle-drag pan: the point under the cursor follows it exactly.
    let grab = under(&v2, 300.0, 300.0);
    ok(&mut f, timed(p::PointerKind::Down, 300.0, 300.0, 1, 1000.0));
    let scenes = f.renderer.scene_changes;
    ok(&mut f, timed(p::PointerKind::Move, 350.0, 280.0, -1, 1016.0));
    assert!(f.renderer.scene_changes > scenes, "each pan step redraws at once");
    ok(&mut f, timed(p::PointerKind::Move, 420.0, 260.0, -1, 1032.0));
    ok(&mut f, timed(p::PointerKind::Up, 420.0, 260.0, 1, 1048.0));
    let v3 = view(&mut f);
    let now_under = under(&v3, 420.0, 260.0);
    assert!((now_under.0 - grab.0).abs() < 1e-9 && (now_under.1 - grab.1).abs() < 1e-9, "{grab:?} {now_under:?}");
    // A double click of the middle button zooms to the extents.
    ok(&mut f, exec("circle", json!({"center": [500, 500], "radius": 2})));
    ok(&mut f, timed(p::PointerKind::Down, 100.0, 100.0, 1, 5000.0));
    ok(&mut f, timed(p::PointerKind::Up, 100.0, 100.0, 1, 5050.0));
    ok(&mut f, timed(p::PointerKind::Down, 101.0, 100.0, 1, 5200.0));
    let v4 = view(&mut f);
    assert!((v4.center.x - 500.0).abs() < 1e-6 && (v4.center.y - 500.0).abs() < 1e-6, "{v4:?}");
    // Two presses far apart in time stay pans.
    ok(&mut f, timed(p::PointerKind::Up, 101.0, 100.0, 1, 5210.0));
    ok(&mut f, timed(p::PointerKind::Down, 100.0, 100.0, 1, 9000.0));
    ok(&mut f, timed(p::PointerKind::Up, 100.0, 100.0, 1, 9010.0));
    ok(&mut f, timed(p::PointerKind::Down, 100.0, 100.0, 1, 9800.0));
    assert_eq!(view(&mut f).center, v4.center);
}

/// QA1-022: a middle-button drag keeps the grabbed drawing point under the pointer for the whole
/// drag and at the release, even when the main thread coalesced the last moves away (the release
/// then carries the only copy of the final position), at any pixel ratio and zoom.
#[test]
fn a_middle_drag_keeps_the_grabbed_point_under_the_pointer_to_the_release() {
    for dpr in [1.0, 1.25, 2.0] {
        for height in [0.01, 60.0, 2.5e6] {
            let mut f = Facade::default();
            ok(&mut f, Request::InputResize(p::ResizeEvent { width: 801.5, height: 603.25, dpr }));
            ok(&mut f, Request::ViewSet(p::ViewSetParams { center: p::Point::new(1234.5, -987.25), height }));
            let at = |v: &p::View, x: f64, y: f64, grab: (f64, f64), what: &str| {
                let now = under(v, x, y);
                let tol = 1e-9 * height.max(1.0);
                assert!((now.0 - grab.0).abs() < tol && (now.1 - grab.1).abs() < tol, "dpr {dpr} height {height} {what}: {grab:?} {now:?}");
            };
            let grab = under(&view(&mut f), 210.25, 330.5);
            ok(&mut f, timed(p::PointerKind::Down, 210.25, 330.5, 1, 1000.0));
            // Fractional steps, the way a pointer at a fractional pixel ratio reports them.
            let steps = [(230.75, 321.5), (262.5, 310.25), (301.0, 297.75)];
            for (i, (x, y)) in steps.into_iter().enumerate() {
                ok(&mut f, timed(p::PointerKind::Move, x, y, -1, 1016.0 + 16.0 * i as f64));
                at(&view(&mut f), x, y, grab, "during the drag");
            }
            // Two more moves never reached the engine; the release is further on.
            ok(&mut f, timed(p::PointerKind::Up, 352.5, 271.0, 1, 1100.0));
            at(&view(&mut f), 352.5, 271.0, grab, "after the release");
            // The pan is over: moving now does not pan.
            let rest = view(&mut f);
            ok(&mut f, timed(p::PointerKind::Move, 500.0, 100.0, -1, 1200.0));
            assert_eq!(view(&mut f).center, rest.center);
            // A pan that leaves the canvas follows the pointer to the edge.
            let grab = under(&rest, 400.0, 300.0);
            ok(&mut f, timed(p::PointerKind::Down, 400.0, 300.0, 1, 9000.0));
            ok(&mut f, timed(p::PointerKind::Leave, 801.5, 250.0, -1, 9016.0));
            at(&view(&mut f), 801.5, 250.0, grab, "after leaving");
        }
    }
}

#[test]
fn the_query_says_what_a_dimension_measures() {
    let mut f = Facade::default();
    ok(&mut f, exec("dimlinear", json!({"p1": [0, 0], "p2": [30, 0], "at": [15, 5]})));
    let h = f.session.doc().unwrap().model.iter().next().unwrap().handle.hex();
    let ask = p::QueryEntitiesParams { handles: Some(vec![h]), limit: None };
    let (ResultValue::Entities(e), _) = ok(&mut f, Request::QueryEntities(ask)) else { panic!() };
    assert_eq!(e.entities[0].fields["measurement"], 30.0, "{:?}", e.entities[0].fields);
}

#[test]
fn selection_entities_and_tables_queries() {
    let mut f = Facade::default();
    ok(&mut f, exec("layer.new", json!({"name": "Walls", "current": true})));
    ok(&mut f, exec("circle", json!({"center": [0, 0], "radius": 1})));
    ok(&mut f, exec("line", json!({"points": [[0, 0], [1, 1]]})));
    let hs: Vec<String> = f.session.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    let mut asked = hs.clone();
    asked.push("FFFFFF".into());
    let (_, d) = ok(&mut f, Request::SelectionSet(p::HandlesParams { handles: asked }));
    assert_eq!(d.selection.as_ref().map(Vec::len), Some(2), "unknown handles are dropped");
    let (ResultValue::Entities(e), _) = ok(&mut f, Request::QueryEntities(p::QueryEntitiesParams::default())) else { panic!() };
    assert_eq!(e.count, 2);
    assert_eq!(e.common.layer.as_deref(), Some("Walls"));
    assert_eq!(e.kinds.len(), 2);
    assert_eq!(e.entities[0].fields["type"], "circle");
    let (ResultValue::Entities(e), _) =
        ok(&mut f, Request::QueryEntities(p::QueryEntitiesParams { handles: Some(vec![hs[0].clone(), "ABCDEF".into()]), limit: Some(0) }))
    else {
        panic!()
    };
    assert_eq!((e.count, e.entities.len(), e.missing.as_slice()), (1, 0, &["ABCDEF".to_string()][..]));
    let (ResultValue::Tables(t), _) = ok(&mut f, Request::QueryTables) else { panic!() };
    assert!(t.layers.iter().any(|l| l.name == "Walls" && l.current));
    assert_eq!(t.current.layer, "Walls");
    let (_, d) = ok(&mut f, exec("layer.new", json!({"name": "Doors"})));
    assert!(d.tables_changed.is_some_and(|t| t.layers && !t.blocks));
    let (ResultValue::Tables(t2), _) = ok(&mut f, Request::QueryTables) else { panic!() };
    assert_eq!(t2.revisions.layers, t.revisions.layers + 1, "the layers counter is a cache key");
    assert_eq!(t2.revisions.blocks, t.revisions.blocks);
    let (ResultValue::Commands(c), _) = ok(&mut f, Request::RegistryCommands) else { panic!() };
    assert!(c.iter().any(|c| c.id == "line" && c.interactive && c.enabled));
}

#[test]
fn settings_get_and_set() {
    let mut f = Facade::default();
    let (ResultValue::Settings(s0), _) = ok(&mut f, Request::SettingsGet) else { panic!() };
    let theme = p::CanvasTheme { background: "#22282f".into(), ..p::CanvasTheme::default() };
    let (ResultValue::Settings(s1), d) = ok(
        &mut f,
        Request::SettingsSet(p::SettingsSetParams { values: json!({"orthomode": !s0.drafting.orthomode}), theme: Some(Box::new(theme.clone())) }),
    ) else {
        panic!()
    };
    assert_ne!(s1.drafting.orthomode, s0.drafting.orthomode);
    assert!(d.settings_changed);
    assert_eq!(f.renderer.theme.as_ref(), Some(&theme));
    for bad in [json!({"nope": 1}), json!({"orthomode": "x"}), json!([1]), json!({"pickbox": -1}), json!({"aperture": 1e9})] {
        let e = fail(&mut f, Request::SettingsSet(p::SettingsSetParams { values: bad.clone(), theme: None }));
        assert_eq!(e.code, ErrorCode::BadParams, "{bad}");
    }
    assert_eq!(f.session.settings.orthomode, s1.drafting.orthomode, "a rejected change changes nothing");
}

#[test]
fn documents_are_created_switched_and_closed_by_commands() {
    let mut f = Facade::default();
    let (_, d) = ok(&mut f, Request::DocNew(p::DocNewParams { metric: true }));
    assert_eq!(d.active_doc, Some(Some(1)));
    assert_eq!(d.committed.len(), 1, "doc.new is journaled as the `new` command");
    let (_, d) = ok(&mut f, Request::DocActivate(p::DocIndexParams { index: 0 }));
    assert_eq!(d.active_doc, Some(Some(0)));
    assert_eq!(fail(&mut f, Request::DocActivate(p::DocIndexParams { index: 9 })).code, ErrorCode::BadParams);
    let (_, d) = ok(&mut f, Request::DocClose(p::DocCloseParams { index: None }));
    assert_eq!(d.docs.map(|d| d.len()), Some(1));
    ok(&mut f, Request::DocClose(p::DocCloseParams { index: None }));
    let (_, d) = ok(&mut f, Request::EngineHello);
    let _ = d;
    assert_eq!(fail(&mut f, Request::ViewGet).code, ErrorCode::NoDocument);
}

#[test]
fn hostile_params_are_errors_not_panics() {
    let mut f = Facade::default();
    let nan = f64::NAN;
    let cases = vec![
        pointer(p::PointerKind::Move, nan, 0.0, -1),
        pointer(p::PointerKind::Down, 0.0, f64::INFINITY, 0),
        Request::InputPointer(p::PointerEvent {
            kind: p::PointerKind::Down,
            x: 0.0,
            y: 0.0,
            button: 0,
            buttons: 1,
            modifiers: p::Modifiers::default(),
            world: Some(p::Point::new(nan, 1.0)),
            time: 0.0,
            pointer: Some(p::PointerType::Touch),
            pointer_id: None,
        }),
        Request::InputWheel(p::WheelEvent {
            x: 0.0,
            y: 0.0,
            delta_x: 0.0,
            delta_y: nan,
            delta_mode: 0,
            modifiers: p::Modifiers::default(),
            trackpad: false,
        }),
        Request::InputResize(p::ResizeEvent { width: -1.0, height: 10.0, dpr: 1.0 }),
        Request::InputResize(p::ResizeEvent { width: 10.0, height: 10.0, dpr: 0.0 }),
        Request::ViewSet(p::ViewSetParams { center: p::Point::new(0.0, 0.0), height: -1.0 }),
        Request::ViewSet(p::ViewSetParams { center: p::Point::new(nan, 0.0), height: 1.0 }),
        Request::ViewZoom(p::ViewZoomParams { factor: 0.0, about: None, half: None }),
        Request::ViewPan(p::ViewPanParams { dx: f64::INFINITY, dy: 0.0, half: None }),
        Request::SelectionSet(p::HandlesParams { handles: vec!["zz".into()] }),
        Request::CmdInput(p::CmdInputParams { input: p::Input::Point(p::Point::new(nan, 0.0)) }),
        Request::CmdInput(p::CmdInputParams { input: p::Input::Pick(vec!["".into()]) }),
        line(&"x".repeat(p::limits::MAX_TEXT_BYTES + 1)),
        Request::CmdStart(p::CmdStartParams { name: "nosuchcommand".into() }),
        exec("nosuchcommand", json!({})),
        exec("circle", json!({"center": [0, 0], "radius": "big"})),
        Request::JournalReplay(p::ReplayParams {
            record: p::Committed::Interactive {
                name: "line".into(),
                pickfirst: vec!["nothex".into()],
                inputs: vec![],
                origin: p::Origin::Command,
                snapshot: false,
            },
        }),
        Request::QueryEntities(p::QueryEntitiesParams { handles: Some(vec!["-1".into()]), limit: None }),
    ];
    for r in cases {
        let m = r.method();
        let resp = call(&mut f, r);
        assert!(resp.err.is_some(), "{m} must be refused");
    }
    // The engine still works.
    ok(&mut f, line("circle 0,0 1"));
    assert_eq!(entities(&f), 1);
}

#[test]
fn the_test_hook_is_unsupported_without_the_feature() {
    if crate::TEST_HOOKS {
        return;
    }
    let mut f = Facade::default();
    assert_eq!(fail(&mut f, Request::DebugCrash).code, ErrorCode::Unsupported);
    assert_eq!(fail(&mut f, Request::DebugHang).code, ErrorCode::Unsupported);
}

#[test]
fn delivered_files_wait_in_the_outbox() {
    let mut f = Facade::default();
    let deliver = bidcad_engine::cmd::file::deliver().expect("the deliver hook");
    deliver("plan.dxf", "image/vnd.dxf", b"0\nEOF\n").unwrap();
    let files = f.take_deliveries();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "plan.dxf");
    assert!(f.take_deliveries().is_empty());
}

#[test]
fn canvas_theme_tokens_reach_the_renderer_theme() {
    use bidcad_render_gpu::parse_css_color;
    let t = p::CanvasTheme {
        background: "#101820".into(),
        paper: Some("#fefefe".into()),
        paper_surround: Some("#404040".into()),
        window_stroke: Some("#0000ff".into()),
        crossing_stroke: Some("#00ff00".into()),
        grip_hover: Some("#ff00ff".into()),
        ..p::CanvasTheme::default()
    };
    let theme = crate::render::theme_from(&t);
    assert_eq!(Some(theme.background), parse_css_color("#101820"));
    assert_eq!(Some(theme.paper), parse_css_color("#fefefe"));
    assert_eq!(Some(theme.paper_surround), parse_css_color("#404040"));
    assert_eq!(Some(theme.window_stroke), parse_css_color("#0000ff"));
    assert_eq!(Some(theme.crossing_stroke), parse_css_color("#00ff00"));
    assert_eq!(Some(theme.grip_hover), parse_css_color("#ff00ff"));
    // Absent or unparsable tokens keep the built-in colours of the background's lightness.
    let dark = bidcad_render_gpu::Theme::dark();
    let theme =
        crate::render::theme_from(&p::CanvasTheme { background: "#000".into(), paper: Some("not a colour".into()), ..p::CanvasTheme::default() });
    assert_eq!(theme.paper, dark.paper);
    assert_eq!(theme.window_stroke, dark.window_stroke);
}

#[test]
fn canvas_options_choose_the_backend_and_multisampling() {
    use crate::render::{backend_choice, msaa_wanted};
    use bidcad_render_gpu::BackendChoice;
    assert_eq!(backend_choice(Some("webgl")), BackendChoice::WebGl);
    assert_eq!(backend_choice(Some(" WebGL2 ")), BackendChoice::WebGl);
    assert_eq!(backend_choice(Some("webgpu")), BackendChoice::Auto);
    assert_eq!(backend_choice(Some("auto")), BackendChoice::Auto);
    assert_eq!(backend_choice(Some("nonsense")), BackendChoice::Auto);
    assert_eq!(backend_choice(None), BackendChoice::Auto);
    assert!(msaa_wanted(None, None));
    assert!(msaa_wanted(Some(4.0), None));
    assert!(!msaa_wanted(Some(1.0), None));
    assert!(!msaa_wanted(None, Some(false)));
    assert!(msaa_wanted(None, Some(true)));
}

#[test]
fn frame_stats_become_the_frame_event() {
    let s =
        bidcad_render_gpu::FrameStats { frames: 7, list_builds: 2, build_ms: 3.5, prims: 10, verts: 40, upload_bytes: 1 << 20, ..Default::default() };
    let f = crate::render::frame_stats(&s, 65536.0);
    assert_eq!((f.frames, f.list_builds, f.build_ms, f.prims, f.verts, f.upload_bytes), (7.0, 2.0, 3.5, 10.0, 40.0, 1_048_576.0));
    assert_eq!(f.heap_bytes, 65536.0);
    assert_eq!(crate::render::frame_stats(&s, f64::NAN).heap_bytes, 0.0, "never NaN on the wire");
    let v = serde_json::to_value(p::WorkerMessage::Frame(f)).unwrap();
    assert_eq!(v["type"], "frame");
    assert_eq!(v["listBuilds"], 2.0);
}

#[test]
fn lisp_routines_are_pumped_by_ticks() {
    let mut f = Facade::default();
    assert_eq!(f.tick(), (None, false), "idle: no tick needed");
    ok(&mut f, line("(command \"circle\" \"0,0\" \"3\")"));
    // Whether or not the routine yielded, ticking until idle ends it.
    for _ in 0..100 {
        if !f.busy() {
            break;
        }
        f.tick();
    }
    assert!(!f.busy());
    assert_eq!(entities(&f), 1);
}

/// QA1-009: the in-place MTEXT editor over the protocol: the delta opens it after the two corners,
/// `mtext.update` keeps the draft, `mtext.commit` creates the text (one committed record, one undo
/// step), `mtext.cancel` closes it without one, and the delta reports the editor closed.
#[test]
fn mtext_in_place_edit_opens_updates_commits_and_cancels() {
    let mut f = Facade::default();
    let (_, d) = ok(&mut f, line("mtext 0,10 40,0"));
    let edit = d.mtext_edit.flatten().expect("the editor opens");
    assert_eq!((edit.at.x, edit.at.y), (0.0, 10.0));
    assert!((edit.width - 40.0).abs() < 1e-9);
    assert!(edit.text_height > 0.0 && edit.contents.is_empty());
    let (_, d) = ok(&mut f, Request::MTextUpdate(p::MTextContentsParams { contents: "Room\n101".into() }));
    assert_eq!(d.mtext_edit.flatten().map(|e| e.contents), Some("Room\\P101".into()), "the draft is reported");
    let before = entities(&f);
    let (_, d) = ok(&mut f, Request::MTextCommit(p::MTextCommitParams::default()));
    assert_eq!(d.mtext_edit, Some(None), "the editor closed");
    assert_eq!(d.running, Some(None));
    assert_eq!(d.committed.len(), 1, "one committed record");
    assert_eq!(entities(&f), before + 1);
    ok(&mut f, line("u"));
    assert_eq!(entities(&f), before, "one undo step");

    // Cancel: nothing is created.
    ok(&mut f, line("mtext 0,10 40,0"));
    let (_, d) = ok(&mut f, Request::MTextCancel);
    assert_eq!(d.mtext_edit, Some(None));
    assert_eq!(entities(&f), before);

    // Without an editor (or with hostile text) the requests are refused, never a trap.
    let e = fail(&mut f, Request::MTextCommit(p::MTextCommitParams { contents: Some("x".into()) }));
    assert_eq!(e.code, ErrorCode::Other);
    ok(&mut f, line("mtext 0,10 40,0"));
    let huge = "x".repeat(bidcad_protocol::limits::MAX_TEXT_BYTES + 1);
    let e = fail(&mut f, Request::MTextUpdate(p::MTextContentsParams { contents: huge }));
    assert_eq!(e.code, ErrorCode::TooLarge);
    // Through JSON, as the worker receives it.
    let r: Request = serde_json::from_value(json!({"method": "mtext.commit", "params": {"contents": "Done"}})).unwrap();
    ok(&mut f, r);
    assert_eq!(entities(&f), before + 1);
}
