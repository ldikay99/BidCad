//! Follow-ups of the QA1 fixes: OPEN reports a file the reader refused with its stable code and
//! no parameter wording (QA1-014), SYSVARS and GETVAR report on the command history (QA1-005),
//! NEW takes the paper of its sheets, edits that would reach beyond the safe coordinate range are
//! refused (QA1-023), a failed command leaves nothing half done, the prompts of the commands
//! declared in their own specs, F5 reports the isometric plane, every library hatch pattern comes
//! with its line families and the HATCH preview shows its text islands (QA1-030).

use bidcad_engine::cmd::file::{IoHooks, ReadFailure, base64_encode, set_io};
use bidcad_engine::doc::{Drawing, EntityKind, Hatch};
use bidcad_engine::geom::Vec2;
use bidcad_engine::{EngineError, Input, Session};
use serde_json::json;

fn refusing_reader(bytes: &[u8], _name: &str) -> Result<Drawing, ReadFailure> {
    if bytes.is_empty() {
        return Err(ReadFailure::new("file.empty", "The file is empty."));
    }
    if bytes.starts_with(b"0\nSECTION") {
        return Ok(Drawing::new_metric());
    }
    Err(ReadFailure::new("file.not-drawing", "The file is not a DXF drawing."))
}

fn install_reader() {
    set_io(IoHooks { read: refusing_reader, write: |_, _| Err("no writer in this test".into()), plot: None });
}

#[test]
fn open_reports_the_readers_code_and_sentence_not_a_parameter_error() {
    install_reader();
    let mut s = Session::new();
    let docs = s.docs.len();
    for (bytes, code, sentence) in
        [(&b""[..], "file.empty", "The file is empty."), (&b"garbage"[..], "file.not-drawing", "The file is not a DXF drawing.")]
    {
        let r = s.execute("open", &json!({ "data": base64_encode(bytes), "name": "x.dxf" }));
        match r {
            Err(EngineError::FileRead { cmd, code: c, message }) => {
                assert_eq!(cmd, "open");
                assert_eq!(c.as_deref(), Some(code));
                assert_eq!(message, sentence);
            }
            other => panic!("expected a file error, got {other:?}"),
        }
        let e = s.execute("open", &json!({ "data": base64_encode(bytes), "name": "x.dxf" })).unwrap_err();
        assert_eq!(e.to_string(), sentence, "no `invalid parameters for` wording");
        // The host's own byte-open half says the same.
        let Err(EngineError::FileRead { code: c, .. }) = bidcad_engine::cmd::file::read_data(bytes, "x.dxf") else { panic!("read_data") };
        assert_eq!(c.as_deref(), Some(code));
    }
    assert_eq!(s.docs.len(), docs, "nothing was opened");
    assert!(bidcad_engine::cmd::file::read_data(b"0\nSECTION\n", "x.dxf").is_ok());
}

#[test]
fn sysvars_answers_with_a_readable_list_and_typed_it_prints_it() {
    let mut s = Session::new();
    let v = s.execute("sysvars", &json!({})).unwrap();
    let msg = v["message"].as_str().unwrap();
    assert!(msg.lines().any(|l| l.starts_with("OSMODE") && l.trim_end().len() > "OSMODE".len()), "{msg}");
    assert!(msg.lines().count() > 10, "{msg}");
    // The variables themselves are still there by name.
    assert!(v.get("OSMODE").is_some());
    s.cmdline("sysvars").unwrap();
    let at = s.log.iter().rposition(|l| l == "Command: SYSVARS").unwrap();
    assert!(s.log[at + 1..].iter().any(|l| l.starts_with("OSMODE")), "{:?}", &s.log[at..]);
}

#[test]
fn getvar_typed_without_a_name_asks_for_it() {
    let mut s = Session::new();
    s.cmdline("getvar").unwrap();
    assert!(s.prompt_text().contains("Enter variable name"), "{}", s.prompt_text());
    s.cmdline("osmode").unwrap();
    assert!(s.running.is_none());
    assert!(s.log.iter().any(|l| l.starts_with("OSMODE = ")), "{:?}", s.log);
    s.cmdline("getvar nosuchvar").unwrap();
    assert!(s.log.last().unwrap().contains("Unknown variable NOSUCHVAR"), "{:?}", s.log.last());
    // The JSON form never prompts and says the same.
    let v = s.execute("getvar", &json!({ "name": "osmode" })).unwrap();
    assert_eq!(v["name"], "OSMODE");
    assert!(v["message"].as_str().unwrap().starts_with("OSMODE = "));
}

#[test]
fn f5_reports_the_new_isometric_plane() {
    let mut s = Session::new();
    // F5 runs the JSON form directly, as the function keys do.
    let v = s.execute("isoplane", &json!({})).unwrap();
    let plane = v["plane"].as_str().unwrap().to_string();
    assert_eq!(s.log.last().map(String::as_str), Some(format!("<Isoplane {plane}>").as_str()));
    // Typed, it is reported once.
    let n = s.log.len();
    s.cmdline("isoplane top").unwrap();
    assert_eq!(s.log.iter().skip(n).filter(|l| l.starts_with("<Isoplane")).count(), 1, "{:?}", &s.log[n..]);
}

#[test]
fn new_takes_the_paper_of_its_sheets_and_stays_unchanged() {
    let mut s = Session::new();
    let r = s.execute("new", &json!({ "units": "metric", "paper": "A3", "landscape": false })).unwrap();
    let i = r["index"].as_u64().unwrap() as usize;
    let st = &s.docs[i];
    assert!(!st.is_dirty(), "a new drawing has nothing to save");
    assert!(st.undo.is_empty());
    assert!(!st.doc.layouts.is_empty());
    for l in &st.doc.layouts {
        assert!(l.page.paper.contains("A3"), "{}", l.page.paper);
        assert!(!l.page.landscape, "{}", l.name);
        assert!((l.page.width_mm - 297.0).abs() < 1.0 && (l.page.height_mm - 420.0).abs() < 1.0, "{:?}", l.page);
    }
    // Landscape alone keeps the paper the drawing comes with.
    let r = s.execute("new", &json!({ "landscape": true })).unwrap();
    let i = r["index"].as_u64().unwrap() as usize;
    assert!(s.docs[i].doc.layouts.iter().all(|l| l.page.landscape));
    // A paper the engine doesn't know is refused before anything is made.
    let n = s.docs.len();
    for bad in [json!({ "paper": "Z9" }), json!({ "paper": 4 }), json!({ "landscape": "yes" })] {
        assert!(matches!(s.execute("new", &bad), Err(EngineError::BadParams { .. })), "{bad}");
    }
    assert_eq!(s.docs.len(), n);
}

#[test]
fn moving_scaling_or_copying_beyond_the_safe_range_is_refused() {
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let before = s.doc().unwrap().clone();
    for (id, p) in [
        ("move", json!({ "delta": [1e300, 0] })),
        ("move", json!({ "delta": [2e12, 0] })),
        ("copy", json!({ "delta": [0, 1e300] })),
        ("scale", json!({ "base": [0, 0], "factor": 1e300 })),
    ] {
        s.execute("selectall", &json!({})).unwrap();
        let e = s.execute(id, &p).unwrap_err();
        assert!(e.to_string().contains("drawing units") && e.to_string().contains("Nothing was changed"), "{id}: {e}");
        assert_eq!(*s.doc().unwrap(), before, "{id} changed the drawing");
    }
    assert!(s.state().unwrap().undo.len() <= 1, "no undo step for refused edits");
    // Within the range it still moves.
    s.execute("selectall", &json!({})).unwrap();
    s.execute("move", &json!({ "delta": [1e9, 0] })).unwrap();
}

#[test]
fn a_failed_array_leaves_its_objects_and_no_block_behind() {
    let mut s = Session::new();
    let line = s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let h = line["handle"].as_str().or_else(|| line["handles"][0].as_str()).unwrap().to_string();
    let before = s.doc().unwrap().clone();
    let undo = s.state().unwrap().undo.len();
    // The array reference would reach 9 x 5e11 = 4.5e12, beyond the safe range: refused when added.
    let r = s.execute("arrayrect", &json!({ "handles": [h], "rows": 1, "cols": 10, "rowSpacing": 1, "colSpacing": 5e11, "associative": true }));
    assert!(r.is_err(), "{r:?}");
    let d = s.doc().unwrap();
    assert_eq!(*d, before, "the line is back and no block is left");
    assert_eq!(d.blocks.len(), before.blocks.len());
    assert_eq!(s.state().unwrap().undo.len(), undo);
}

#[test]
fn prompted_commands_start_with_their_own_prompts() {
    let mut s = Session::new();
    for (id, prompt) in [
        ("radius.measure", "Select arc or circle"),
        ("angle.measure", "Specify angle vertex"),
        ("dimtedit.home", "Select dimension"),
        ("dimtedit.left", "Select dimension"),
        ("dimtedit.center", "Select dimension"),
        ("dimtedit.right", "Select dimension"),
        ("breakatpoint", "Select object"),
        ("leader", "Specify leader start point"),
    ] {
        let spec = bidcad_engine::cmd::find_command(id).unwrap();
        assert!(spec.interactive.is_some(), "{id}");
        s.start(id).unwrap();
        assert!(s.prompt_text().contains(prompt), "{id}: {}", s.prompt_text());
        s.cancel();
        assert!(s.running.is_none());
    }
    // Answered, LEADER draws one leader in one undo step.
    s.cmdline("leader 0,0 10,10").unwrap();
    s.input(Input::Enter).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Leader(_))).count(), 1);
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().model.len(), 0);
}

#[test]
fn every_library_pattern_comes_with_its_line_families() {
    let mut s = Session::new();
    let v = s.execute("hatch.patterns", &json!({})).unwrap();
    let standard = v["standard"].as_array().unwrap();
    for name in ["ANSI31", "ANSI32", "ANSI33", "ANSI34", "ANSI35", "ANSI36", "ANSI37", "ANSI38", "SQUARE", "HONEY", "ZIGZAG", "AR-CONC", "AR-SAND"] {
        let p = standard.iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("{name} missing"));
        let lines = p["lines"].as_array().unwrap();
        assert!(!lines.is_empty(), "{name}");
        for l in lines {
            assert!(l["angle"].is_number() && l["origin"].as_array().unwrap().len() == 2 && l["delta"].as_array().unwrap().len() == 2, "{name}: {l}");
            assert!(l["dashes"].is_array(), "{name}: {l}");
        }
        assert!(p["description"].is_string());
    }
    let solid = standard.iter().find(|p| p["name"] == "SOLID").unwrap();
    assert_eq!(solid["lines"], json!([]));
}

#[test]
fn hatch_preview_leaves_room_for_the_text_inside() {
    let mut s = Session::new();
    s.execute("rectang", &json!({ "p1": [0, 0], "p2": [100, 60] })).unwrap();
    s.execute("text", &json!({ "at": [40, 28], "text": "ROOM", "height": 5 })).unwrap();
    s.start("hatch").unwrap();
    s.input(Input::Point(Vec2::new(10.0, 10.0))).unwrap();
    let preview = s.preview(Vec2::new(12.0, 12.0));
    let hatches: Vec<Hatch> = preview.iter().filter_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some(h.clone()) } else { None }).collect();
    assert_eq!(hatches.len(), 1, "{preview:?}");
    assert!(hatches[0].loops.iter().any(|l| !l.outer), "the text island is shown: {:?}", hatches[0].loops);
    // The hatch made matches its preview.
    s.input(Input::Enter).unwrap();
    let made = s.doc().unwrap().model.iter().find_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some(h.clone()) } else { None }).unwrap();
    assert_eq!(made.loops.len(), hatches[0].loops.len());
}
