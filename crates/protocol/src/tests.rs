use serde_json::json;

use super::*;
use bidcad_engine as engine;

/// One request of every method.
fn samples() -> Vec<Request> {
    vec![
        Request::EngineHello,
        Request::DocNew(DocNewParams { metric: true }),
        Request::DocOpen(DocOpenParams { name: "a.dxf".into(), title: Some("A".into()), restore: true, path: Some("plans/a.dxf".into()) }),
        Request::DocSave(DocSaveParams { name: Some("b.dxf".into()), version: Some(DxfVersion::R2010), binary: false }),
        Request::DocSnapshot,
        Request::DocActivate(DocIndexParams { index: 1 }),
        Request::DocClose(DocCloseParams { index: None }),
        Request::CmdExecute(CmdExecuteParams { id: "circle".into(), params: json!({"center": [0, 0], "radius": 1}) }),
        Request::CmdStart(CmdStartParams { name: "line".into() }),
        Request::CmdLine(TextParams { text: "line 0,0 1,1".into() }),
        Request::CmdScript(TextParams { text: "circle 0,0 1\n".into() }),
        Request::CmdInput(CmdInputParams { input: Input::Pick(vec!["2A".into()]) }),
        Request::CmdCancel,
        Request::MTextUpdate(MTextContentsParams { contents: "Room\n101".into() }),
        Request::MTextCommit(MTextCommitParams { contents: Some("Room\\P101".into()) }),
        Request::MTextCancel,
        Request::InputPointer(PointerEvent {
            kind: PointerKind::Down,
            x: 10.0,
            y: 20.0,
            button: 0,
            buttons: 1,
            modifiers: Modifiers { shift: true, ..Modifiers::default() },
            world: Some(Point::new(1.0, 2.0)),
            time: 12.5,
            pointer: Some(PointerType::Touch),
            pointer_id: None,
        }),
        Request::InputWheel(WheelEvent {
            x: 1.0,
            y: 2.0,
            delta_x: 0.0,
            delta_y: -100.0,
            delta_mode: 0,
            modifiers: Modifiers::default(),
            trackpad: false,
        }),
        Request::InputKey(KeyEvent {
            kind: KeyKind::Down,
            key: "Escape".into(),
            code: "Escape".into(),
            modifiers: Modifiers::default(),
            repeat: false,
            half: None,
        }),
        Request::InputResize(ResizeEvent { width: 800.0, height: 600.0, dpr: 2.0 }),
        Request::ViewGet,
        Request::ViewSet(ViewSetParams { center: Point::new(0.0, 0.0), height: 10.0 }),
        Request::ViewZoomExtents,
        Request::ViewZoom(ViewZoomParams { factor: 2.0, about: None, half: None }),
        Request::ViewPan(ViewPanParams { dx: 5.0, dy: -5.0, half: None }),
        Request::SelectionGet,
        Request::SelectionSet(HandlesParams { handles: vec!["1F".into()] }),
        Request::SelectionLasso(LassoParams { points: vec![Point::new(1.0, 2.0), Point::new(5.0, 2.0)], crossing: true, shift: false }),
        Request::SelectionCycle,
        Request::SelectionPickCycled(PickCycledParams { handle: "2B".into(), shift: true }),
        Request::GripStart(GripStartParams { handle: "2B".into(), index: 2, keyword: Some("Lengthen".into()) }),
        Request::QueryEntities(QueryEntitiesParams { handles: None, limit: Some(10) }),
        Request::QueryTables,
        Request::RegistryCommands,
        Request::SettingsGet,
        Request::SettingsSet(SettingsSetParams { values: json!({"orthomode": true}), theme: Some(Box::default()) }),
        Request::JournalReplay(ReplayParams {
            record: Committed::Interactive {
                name: "line".into(),
                pickfirst: vec![],
                inputs: vec![Input::Point(Point::new(0.0, 0.0)), Input::Enter],
                origin: Origin::Command,
                snapshot: false,
            },
        }),
        Request::DebugCrash,
        Request::DebugHang,
    ]
}

#[test]
fn every_method_is_listed_once_with_its_result_kind() {
    let s = samples();
    assert_eq!(s.len(), METHODS.len(), "a sample per method");
    for r in &s {
        let v = serde_json::to_value(r).unwrap();
        assert_eq!(v["method"], r.method(), "{v}");
        assert_eq!(METHODS.iter().filter(|(m, _)| *m == r.method()).count(), 1, "{}", r.method());
    }
    let kinds =
        ["none", "hello", "json", "opened", "saved", "snapshot", "view", "handles", "entities", "tables", "commands", "settings", "candidates"];
    for (_, k) in METHODS {
        assert!(kinds.contains(k), "{k} is a ResultValue kind");
    }
}

#[test]
fn envelopes_round_trip_through_json() {
    for (i, r) in samples().into_iter().enumerate() {
        let e = Envelope { id: i as u32, request: r };
        let text = serde_json::to_string(&e).unwrap();
        let back: Envelope = serde_json::from_str(&text).unwrap();
        assert_eq!(back, e, "{text}");
    }
}

#[test]
fn envelopes_parse_as_the_client_writes_them() {
    let e: Envelope = serde_json::from_value(json!({"id": 7, "method": "cmd.cancel"})).unwrap();
    assert_eq!(e, Envelope { id: 7, request: Request::CmdCancel });
    let e: Envelope = serde_json::from_value(json!({"id": 1, "method": "cmd.line", "params": {"text": "circle 0,0 5"}})).unwrap();
    assert_eq!(e.request, Request::CmdLine(TextParams { text: "circle 0,0 5".into() }));
    // Optional params may be left out.
    let e: Envelope = serde_json::from_value(json!({"id": 2, "method": "doc.new", "params": {}})).unwrap();
    assert_eq!(e.request, Request::DocNew(DocNewParams { metric: false }));
    let e: Envelope = serde_json::from_value(json!({"id": 3, "method": "cmd.execute", "params": {"id": "regen"}})).unwrap();
    assert_eq!(e.request, Request::CmdExecute(CmdExecuteParams { id: "regen".into(), params: serde_json::Value::Null }));
    let e: Envelope = serde_json::from_value(json!({"id": 4, "method": "input.pointer", "params": {"kind": "move", "x": 1, "y": 2}})).unwrap();
    match e.request {
        Request::InputPointer(p) => assert_eq!((p.button, p.buttons, p.world, p.pointer), (-1, 0, None, None)),
        other => panic!("{other:?}"),
    }
    let e: Envelope =
        serde_json::from_value(json!({"id": 5, "method": "input.pointer", "params": {"kind": "down", "x": 1, "y": 2, "pointer": "touch"}})).unwrap();
    match e.request {
        Request::InputPointer(p) => assert_eq!(p.pointer, Some(PointerType::Touch)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn malformed_requests_are_errors_not_panics() {
    for v in [
        json!({"id": 1, "method": "no.such"}),
        json!({"id": 1}),
        json!({"method": "cmd.cancel"}),
        json!({"id": -1, "method": "cmd.cancel"}),
        json!({"id": 1, "method": "cmd.line", "params": {"text": 5}}),
        json!({"id": 1, "method": "cmd.line"}),
        json!({"id": 1, "method": "view.set", "params": {"center": {"x": 0}, "height": 1}}),
        json!({"id": 1, "method": "cmd.input", "params": {"input": {"kind": "point", "value": {"x": "a", "y": 1}}}}),
        json!({"id": 1, "method": "input.pointer", "params": {"kind": "down", "x": 1, "y": 2, "pointer": "finger"}}),
        json!({"id": 1, "method": "input.pointer", "params": {"kind": "down", "x": 1, "y": 2, "pointer": 3}}),
        json!({"id": 1, "method": "input.pointer", "params": {"kind": "down", "x": 1, "y": 2, "pointer": {"touch": true}}}),
        json!(null),
        json!([1, 2]),
    ] {
        assert!(serde_json::from_value::<Envelope>(v.clone()).is_err(), "{v}");
    }
}

#[test]
fn delta_fields_distinguish_absent_null_and_values() {
    let d = StateDelta { revision: 3, ..StateDelta::default() };
    let v = serde_json::to_value(&d).unwrap();
    assert!(v.get("activeDoc").is_none() && v.get("running").is_none() && v.get("prompt").is_none(), "{v}");
    let d = StateDelta { revision: 4, active_doc: Some(None), running: Some(Some("line".into())), ..StateDelta::default() };
    let v = serde_json::to_value(&d).unwrap();
    assert_eq!(v["activeDoc"], serde_json::Value::Null);
    assert_eq!(v["running"], "line");
    let back: StateDelta = serde_json::from_value(v).unwrap();
    assert_eq!(back, d);
    let back: StateDelta = serde_json::from_value(json!({"revision": 1, "running": null})).unwrap();
    assert_eq!(back.running, Some(None));
}

#[test]
fn worker_messages_are_tagged_by_type() {
    let m = WorkerMessage::Response(Box::new(Response { id: 9, ok: Some(ResultValue::None), err: None, delta: StateDelta::default() }));
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["type"], "response");
    assert_eq!(v["id"], 9);
    assert_eq!(v["ok"]["kind"], "none");
    assert_eq!(serde_json::from_value::<WorkerMessage>(v).unwrap(), m);
    let m = WorkerMessage::Ready { protocol_version: PROTOCOL_VERSION, engine_version: "0.1.0".into(), test_hooks: false };
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["type"], "ready");
    assert_eq!(v["protocolVersion"], PROTOCOL_VERSION);
}

#[test]
fn handles_are_validated_hex() {
    assert_eq!(map::handle("2a").unwrap().0, 0x2A);
    for bad in ["", " ", "zz", "-1", "12345678901234567", "1 2", "0x1F"] {
        assert!(map::handle(bad).is_err(), "{bad:?}");
    }
    assert_eq!(map::hex(engine::doc::Handle(0xABC)), "ABC");
}

#[test]
fn inputs_from_the_client_are_checked() {
    for bad in [
        Input::Point(Point::new(f64::NAN, 0.0)),
        Input::Point(Point::new(0.0, f64::INFINITY)),
        Input::Deferred(Deferred {
            mode: 256,
            curve: SnapCurve::Circle { center: Point::new(0.0, 0.0), radius: f64::NAN },
            at: Point::new(0.0, 0.0),
        }),
        Input::Pick(vec!["nothex".into()]),
        Input::Text("x".repeat(limits::MAX_TEXT_BYTES + 1)),
    ] {
        assert!(engine::Input::try_from(bad.clone()).is_err(), "{bad:?}");
    }
    let ok = engine::Input::try_from(Input::Pick(vec!["1F".into()])).unwrap();
    assert_eq!(ok, engine::Input::Pick(vec![engine::doc::Handle(0x1F)]));
}

#[test]
fn committed_records_convert_both_ways() {
    let e = engine::Committed::Interactive {
        name: "line".into(),
        pickfirst: vec![engine::doc::Handle(0x10)],
        inputs: vec![engine::Input::Point(engine::geom::Vec2::new(1.0, 2.0)), engine::Input::Enter],
        origin: engine::track::Origin::Grip { hot: vec![(engine::doc::Handle(0x10), 2)] },
        snapshot: true,
    };
    let p = Committed::from(e.clone());
    let v = serde_json::to_value(&p).unwrap();
    assert_eq!(v["pickfirst"], json!(["10"]));
    assert_eq!(v["origin"], json!({"kind": "grip", "hot": [{"handle": "10", "index": 2}]}));
    let back = engine::Committed::try_from(serde_json::from_value::<Committed>(v).unwrap()).unwrap();
    assert_eq!(back, e);
    let e = engine::Committed::Execute { id: "circle".into(), params: json!({"radius": 1}), pickfirst: vec![], snapshot: false };
    assert_eq!(engine::Committed::try_from(Committed::from(e.clone())).unwrap(), e);
}

#[test]
fn drawing_records_convert_both_ways_and_the_head_stands_alone() {
    let mut s = engine::Session::new();
    s.set_records(true);
    let uid = s.docs[0].uid;
    s.name_drawing(uid, "plan-7", 0, 0).unwrap();
    s.execute("line", &json!({"points": [[0, 0], [1, 2]]})).unwrap();
    s.execute("u", &json!({})).unwrap();
    let records = s.take_records();
    assert_eq!(records.len(), 2);
    for r in &records {
        let v = serde_json::to_value(DrawingRecord::from(r.clone())).unwrap();
        assert_eq!((&v["head"]["format"], &v["head"]["drawing"]), (&json!(1), &json!("plan-7")));
        assert!(v["body"].is_string());
        let back = engine::record::Record::try_from(serde_json::from_value::<DrawingRecord>(v).unwrap()).unwrap();
        assert_eq!(back, *r);
    }
    let v = serde_json::to_value(DrawingRecord::from(records[1].clone())).unwrap();
    assert_eq!((&v["head"]["seq"], &v["head"]["step"], &v["head"]["kind"]), (&json!(2), &json!(2), &json!({"is": "undo", "steps": 1})));
    assert_eq!(v["head"]["before"], json!(records[0].head.after.to_string()));
    let w = s.whole_drawing(uid).unwrap();
    assert_eq!(engine::record::Whole::try_from(WholeDrawing::from(w.clone())).unwrap(), w);
    let mut bad = DrawingRecord::from(records[0].clone());
    bad.head.after = "nonsense".into();
    assert!(engine::record::Record::try_from(bad).is_err());
}

#[test]
fn engine_prompts_and_errors_map() {
    let mut s = engine::Session::new();
    s.start("line").unwrap();
    let p = Prompt::from(s.current_prompt().unwrap());
    assert!(p.accept.point && p.message.contains("point"), "{p:?}");
    let e = map::error(&s.execute("nope", &serde_json::Value::Null).unwrap_err());
    assert_eq!(e.code, ErrorCode::UnknownCommand);
    assert_eq!(e.command.as_deref(), Some("nope"));
    let infos: Vec<CommandInfo> = engine::command_specs().iter().map(|c| c.info(&s).into()).collect();
    assert!(infos.iter().any(|c| c.id == "line" && c.interactive));
}

#[test]
fn refusals_and_sentences_keep_their_codes_without_the_technical_prefix() {
    let mut s = engine::Session::new();
    // A state refusal: like a disabled command, the reason as a plain sentence.
    let e = map::error(&s.execute("compare.next", &serde_json::json!({})).unwrap_err());
    assert_eq!((e.code, e.command.as_deref()), (ErrorCode::Disabled, Some("compare.next")));
    assert_eq!(e.message, "There is no comparison: run COMPARE first.");
    // Who stops a command is not told of an error, and an AI knows that nothing changed.
    let e = map::error(&engine::EngineError::Cancelled("model3d.tour.film".into()));
    assert_eq!((e.code, e.command.as_deref()), (ErrorCode::Cancelled, Some("model3d.tour.film")));
    assert_eq!(e.message, "Film of the Model was cancelled. Nothing changed.");
    // A refusal of the PDF commands keeps its code and sentence and says its reason.
    let points = serde_json::json!({"points": [[0, 0], [1, 0]], "length": 1});
    let e = map::error(&s.execute("pdf.scale", &points).unwrap_err());
    assert_eq!((e.code, e.command.as_deref(), e.reason.as_deref()), (ErrorCode::Disabled, Some("pdf.scale"), Some("pdf-scale-no-sheet")));
    assert_eq!(e.message, "There is no sheet of a PDF file in this drawing.");
    let e = map::error(&s.execute("pdf.import", &serde_json::json!({"sheets": vec![1; 201]})).unwrap_err());
    assert_eq!((e.code, e.reason.as_deref()), (ErrorCode::BadParams, Some("pdf-too-many-sheets")));
    // A parameter error that reads as a sentence keeps its code and drops the prefix.
    let e = map::error(&s.execute("counttable", &serde_json::json!({"at": [0, 0]})).unwrap_err());
    assert_eq!((e.code, e.message.as_str()), (ErrorCode::BadParams, "No block references in model space."));
    // A technical one names the command.
    let e = map::error(&s.execute("layer.new", &serde_json::json!({})).unwrap_err());
    assert_eq!(e.code, ErrorCode::BadParams);
    assert!(e.message.starts_with("invalid parameters for `layer.new`"), "{}", e.message);
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("bidcad-protocol-{tag}-{}", std::process::id()))
}

#[test]
fn typescript_export_is_complete_and_has_no_bigint() {
    let dir = temp_dir("export");
    let _ = std::fs::remove_dir_all(&dir);
    let files = export_typescript(&dir).unwrap();
    for f in ["StateDelta.ts", "Request.ts", "Envelope.ts", "Response.ts", "WorkerMessage.ts", "Committed.ts", "Input.ts", "methods.ts", "index.ts"] {
        assert!(files.iter().any(|n| n == f), "{f} in {files:?}");
    }
    for f in &files {
        let text = std::fs::read_to_string(dir.join(f)).unwrap();
        assert!(!text.contains("bigint"), "{f} exposes a 64-bit integer:\n{text}");
        assert!(text.starts_with(export::HEADER) && !text.contains("github.com"), "{f}: {text}");
    }
    let index = std::fs::read_to_string(dir.join("index.ts")).unwrap();
    assert!(index.contains("export type * from \"./StateDelta\";") && index.contains("serde_json/JsonValue"), "{index}");
    let methods = std::fs::read_to_string(dir.join("methods.ts")).unwrap();
    for (m, k) in METHODS {
        assert!(methods.contains(&format!("\"{m}\": \"{k}\"")), "{m}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `cargo xtask types` runs this test with `BIDCAD_TS_OUT` set to the output folder.
#[test]
fn export_typescript_to_env_dir() {
    if let Ok(dir) = std::env::var("BIDCAD_TS_OUT") {
        export_typescript(std::path::Path::new(&dir)).unwrap();
    }
}

#[test]
fn new_cursor_and_delta_fields_are_optional_on_the_wire() {
    // An older worker's cursor (no track, grip or cycling) still parses.
    let c: Cursor = serde_json::from_value(json!({
        "world": {"x": 1, "y": 2}, "snapped": {"x": 1, "y": 2}, "snap": null, "tracking": false, "wait": false
    }))
    .unwrap();
    assert!(c.track.is_none() && c.grip.is_none() && !c.cycling);
    let v = serde_json::to_value(StateDelta::default()).unwrap();
    assert!(v.get("view").is_none() && v.get("cycling").is_none(), "{v}");
    let p: LassoParams = serde_json::from_value(json!({"points": []})).unwrap();
    assert!(p.points.is_empty() && !p.crossing && !p.shift);
}

#[test]
fn the_plan_and_the_3d_view_side_by_side_are_told_only_when_they_are() {
    let mut info = View3dInfo::default();
    assert!(serde_json::to_value(&info).unwrap().get("split").is_none());
    info.split = Some(Split3dInfo {
        shown: true,
        model: CanvasRect { x: 403.0, y: 0.0, width: 397.0, height: 600.0 },
        direction: SplitDirection::Rows,
        active: Half3d::Model,
        ..Split3dInfo::default()
    });
    let v = serde_json::to_value(&info).unwrap();
    assert_eq!((&v["split"]["active"], &v["split"]["direction"], &v["split"]["model"]["x"]), (&json!("model"), &json!("rows"), &json!(403.0)));
    assert_eq!(serde_json::from_value::<View3dInfo>(v).unwrap(), info);
    // Requests of a client that knows nothing about it mean the view in use.
    let q: ViewPanParams = serde_json::from_value(json!({"dx": 1, "dy": 2})).unwrap();
    assert_eq!(q.half, None);
    let q: ViewZoomParams = serde_json::from_value(json!({"factor": 2, "half": "model"})).unwrap();
    assert_eq!(q.half, Some(Half3d::Model));
}
