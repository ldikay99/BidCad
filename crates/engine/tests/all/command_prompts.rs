//! QA1-004 / QA1-013 / QA1-008: commands a person types or picks from a menu ask for what they
//! need (objects, points, a name, an option) instead of answering with a parameter error; the
//! command line names the command, not its internal registry id; HATCH explains typed text it
//! cannot take. The JSON forms keep refusing missing parameters and never prompt.

use bidcad_doc::{EntityKind, Handle};
use bidcad_engine::{EngineError, Input, Session};
use bidcad_geom::Vec2;
use serde_json::json;

fn undo_steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

fn clayer(s: &Session) -> String {
    s.doc().unwrap().header.str("CLAYER", "0")
}

fn handles(s: &Session) -> Vec<Handle> {
    s.doc().unwrap().model.iter().map(|e| e.handle).collect()
}

fn log_has(s: &Session, text: &str) -> bool {
    s.log.iter().any(|l| l.contains(text))
}

fn last(s: &Session) -> String {
    s.log.last().cloned().unwrap_or_default()
}

fn no_param_errors(s: &Session) {
    assert!(!s.log.iter().any(|l| l.contains("invalid parameters for")), "{:?}", s.log);
}

/// A session with layers 0, A and B, a line on A and a circle on B.
fn two_layers() -> (Session, Handle, Handle) {
    let mut s = Session::new();
    s.execute("layer.new", &json!({"name": "A"})).unwrap();
    s.execute("layer.new", &json!({"name": "B"})).unwrap();
    s.execute("layer.current", &json!({"name": "A"})).unwrap();
    s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    s.execute("layer.current", &json!({"name": "B"})).unwrap();
    s.execute("circle", &json!({"center": [5, 5], "radius": 3})).unwrap();
    s.execute("layer.current", &json!({"name": "0"})).unwrap();
    let hs = handles(&s);
    s.set_selection(Vec::new());
    (s, hs[0], hs[1])
}

#[test]
fn every_prompted_command_starts_cancels_and_keeps_its_json_form_strict() {
    for id in bidcad_engine::ask::prompted_ids() {
        let mut s = Session::new();
        s.start(id).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(s.running.is_some(), "{id} prompts");
        assert!(s.current_prompt().is_some(), "{id}");
        no_param_errors(&s);
        s.cancel();
        assert!(s.running.is_none(), "{id}");
        // Programmatic calls never prompt: missing parameters are still an error.
        let mut s = Session::new();
        assert!(s.execute(id, &json!({})).is_err(), "{id} JSON form with no parameters");
        assert!(s.running.is_none(), "{id}");
    }
}

#[test]
fn make_current_asks_for_the_layer_name_with_the_current_one_as_default() {
    let (mut s, ..) = two_layers();
    let steps = undo_steps(&s);
    s.cmdline("layer.current").unwrap();
    assert!(s.prompt_text().contains("Enter the name of the layer to make current <0>"), "{}", s.prompt_text());
    // An unknown name is explained and asked again; the command keeps running.
    s.cmdline("NOPE").unwrap();
    let e = last(&s);
    assert!(e.contains("No layer `NOPE`."), "{e}");
    assert!(s.running.is_some());
    assert!(s.prompt_text().contains("Enter the name of the layer to make current"));
    s.cmdline("B").unwrap();
    assert!(s.running.is_none());
    assert_eq!(clayer(&s), "B");
    assert_eq!(undo_steps(&s), steps + 1, "one undo step");
    // The JSON form is unchanged.
    assert!(matches!(s.execute("layer.current", &json!({})), Err(EngineError::BadParams { .. })));
    // Typed with its alias, Enter keeps the current layer.
    s.cmdline("clayer").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert_eq!(clayer(&s), "B");
}

#[test]
fn layer_tools_select_objects_then_act_in_one_step() {
    let (mut s, line, circle) = two_layers();
    // LAYMCUR: one pick makes its layer current.
    s.start("laymcur").unwrap();
    assert!(s.prompt_text().contains("Select object whose layer will become current"), "{}", s.prompt_text());
    s.input(Input::Pick(vec![circle])).unwrap();
    assert!(s.running.is_none());
    assert_eq!(clayer(&s), "B");
    assert!(log_has(&s, "B is now the current layer."));
    assert!(s.selection().is_empty(), "picked objects are not left selected");
    // With a pickfirst selection it acts at once.
    s.set_selection(vec![line]);
    s.start("laymcur").unwrap();
    assert!(s.running.is_none());
    assert_eq!(clayer(&s), "A");
    // LAYISO: select, Enter, the other layers turn off.
    s.set_selection(Vec::new());
    let steps = undo_steps(&s);
    s.start("layiso").unwrap();
    s.input(Input::Pick(vec![line])).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    assert!(!s.doc().unwrap().layer("B").unwrap().on);
    assert_eq!(undo_steps(&s), steps + 1);
    // LAYUNISO restores them; once nothing is isolated it says so (no error, no undo step).
    s.cmdline("layuniso").unwrap();
    assert!(s.doc().unwrap().layer("B").unwrap().on);
    let steps = undo_steps(&s);
    s.execute("layuniso", &json!({})).unwrap();
    s.cmdline("layuniso").unwrap();
    assert!(log_has(&s, "No isolated layers."), "{:?}", s.log);
    assert_eq!(undo_steps(&s), steps, "nothing to restore makes no undo step");
    no_param_errors(&s);
}

#[test]
fn layer_match_takes_the_destination_from_an_object_or_a_name() {
    let (mut s, line, circle) = two_layers();
    s.start("laymch").unwrap();
    assert!(s.prompt_text().contains("Select objects to be changed"));
    s.input(Input::Pick(vec![line])).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("Select object on destination layer or [Name]"), "{}", s.prompt_text());
    s.input(Input::Pick(vec![circle])).unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().entity(line).unwrap().common.layer, "B");
    // By name.
    s.start("laymch").unwrap();
    s.input(Input::Pick(vec![line])).unwrap();
    s.input(Input::Enter).unwrap();
    s.cmdline("N").unwrap();
    assert!(s.prompt_text().contains("Enter layer name"));
    s.cmdline("0").unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().entity(line).unwrap().common.layer, "0");
}

#[test]
fn layer_state_limits_and_base_prompt_for_their_values() {
    let mut s = Session::new();
    s.cmdline("layerstate.save").unwrap();
    assert!(s.prompt_text().contains("Enter new layer state name"));
    s.cmdline("Plan view").unwrap();
    assert!(s.running.is_none());
    assert!(s.doc().unwrap().layer_states.iter().any(|st| st.name == "Plan view"));

    let steps = undo_steps(&s);
    s.cmdline("limits").unwrap();
    assert!(s.prompt_text().contains("Specify lower left corner <"), "{}", s.prompt_text());
    s.cmdline("-5,-5").unwrap();
    assert!(s.prompt_text().contains("Specify upper right corner"));
    s.cmdline("100,50").unwrap();
    assert!(s.running.is_none());
    assert_eq!(undo_steps(&s), steps + 1);
    let limmax = s.execute("getvar", &json!({"name": "LIMMAX"})).unwrap();
    assert!(limmax.to_string().contains("100"), "{limmax}");

    s.cmdline("base 5,7").unwrap();
    assert!(s.running.is_none());
    let insbase = s.execute("getvar", &json!({"name": "INSBASE"})).unwrap();
    assert!(insbase.to_string().contains('7'), "{insbase}");
    no_param_errors(&s);
}

#[test]
fn inquiry_break_dimension_and_leader_prompts() {
    let (mut s, line, circle) = two_layers();
    s.start("radius.measure").unwrap();
    assert!(s.prompt_text().contains("Select arc or circle"));
    s.input(Input::Pick(vec![circle])).unwrap();
    assert!(s.running.is_none());
    assert!(log_has(&s, "Radius = 3.0000"), "{:?}", s.log);

    s.cmdline("angle.measure 0,0 10,0 0,10").unwrap();
    assert!(s.running.is_none());
    assert!(log_has(&s, "90"), "{:?}", s.log);

    let steps = undo_steps(&s);
    s.start("breakatpoint").unwrap();
    s.input(Input::Pick(vec![line])).unwrap();
    assert!(s.prompt_text().contains("Specify break point"));
    s.input(Input::Point(Vec2::new(4.0, 0.0))).unwrap();
    assert!(s.running.is_none());
    let lines = s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Line(_))).count();
    assert_eq!(lines, 2, "the line was broken in two");
    assert_eq!(undo_steps(&s), steps + 1);

    s.start("dimtedit.home").unwrap();
    assert!(s.prompt_text().contains("Select dimension"));
    s.cancel();

    let before = s.doc().unwrap().model.len();
    s.start("leader").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(Vec2::new(5.0, 5.0))).unwrap();
    assert!(!s.preview(Vec2::new(8.0, 5.0)).is_empty(), "rubber band");
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("Enter first line of annotation text"));
    s.input(Input::Text("NOTE".into())).unwrap();
    assert!(s.running.is_none());
    assert!(s.doc().unwrap().model.len() > before);
    no_param_errors(&s);
}

#[test]
fn import_export_and_datalink_ask_for_files() {
    let mut s = Session::new();
    s.cmdline("import").unwrap();
    assert!(s.prompt_text().contains("Enter the name of the DXF or DWG file to import"), "{}", s.prompt_text());
    s.cancel();
    s.cmdline("export").unwrap();
    assert!(s.prompt_text().contains("Export as which format? [Dxf/dWg/Svg/Png/pdF] <Dxf>"), "{}", s.prompt_text());
    // Text that is no option is explained.
    s.cmdline("zip").unwrap();
    assert!(last(&s).contains("Choose one of"), "{}", last(&s));
    s.cmdline("F").unwrap();
    assert!(s.prompt_text().contains("Enter the file name <"), "{}", s.prompt_text());
    assert!(s.prompt_text().contains(".pdf>"), "{}", s.prompt_text());
    s.cancel();
    s.cmdline("datalink").unwrap();
    assert!(s.prompt_text().contains("Select a table"));
    s.cancel();
    no_param_errors(&s);
}

#[test]
fn prompts_and_echoes_name_the_command_not_its_registry_id() {
    let mut s = Session::new();
    s.start("arc.sce").unwrap();
    assert!(s.prompt_text().starts_with("ARC Specify start point of arc"), "{}", s.prompt_text());
    assert!(log_has(&s, "Command: ARC"));
    assert!(!s.log.iter().any(|l| l.contains("ARC.SCE")), "{:?}", s.log);
    s.cancel();
    s.start("zoom.window").unwrap();
    assert!(s.prompt_text().starts_with("ZOOM "), "{}", s.prompt_text());
    s.cancel();
    s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
    let all = handles(&s);
    s.set_selection(all);
    s.start("erase.selection").unwrap();
    assert!(log_has(&s, "Command: ERASE"), "{:?}", s.log);
    assert!(!s.log.iter().any(|l| l.contains("ERASE.SELECTION")), "{:?}", s.log);
    // Dashed command-line forms keep their dash.
    assert_eq!(bidcad_engine::command_name("-layer"), "-LAYER");
    assert_eq!(bidcad_engine::command_name("circle.ttr"), "CIRCLE");
    assert_eq!(bidcad_engine::command_name("line"), "LINE");
    // A family that is no command itself is not a name for anybody.
    assert_eq!(bidcad_engine::command_name("model3d.tour.film"), "Film of the Building");
    s.start("model3d.tour.film").unwrap();
    assert!(log_has(&s, "Command: Film of the Building"), "{:?}", s.log);
    assert!(!s.log.iter().any(|l| l.contains("MODEL3D")), "{:?}", s.log);
    s.cancel();
}

#[test]
fn hatch_explains_typed_text_instead_of_reading_it_as_a_pattern() {
    let mut s = Session::new();
    s.execute("rectang", &json!({"p1": [0, 0], "p2": [10, 10]})).unwrap();
    s.cmdline("hatch").unwrap();
    assert!(s.prompt_text().contains("Pick internal point"));
    s.cmdline("45").unwrap();
    let msg = last(&s);
    assert!(!s.log.iter().any(|l| l.contains("Unknown pattern")), "{:?}", s.log);
    assert!(msg.contains("type C") && msg.contains("type A"), "{msg}");
    assert!(s.running.is_some(), "the command keeps running");
    assert!(log_has(&s, "Pick internal point or [Select objects/Undo/seTtings/Pattern/sCale/Angle/Origin/sEparate]: 45"), "{:?}", s.log);
    s.cmdline("banana").unwrap();
    assert!(last(&s).contains("Pick an internal point, or enter one of"), "{}", last(&s));
    // A pattern name still sets the pattern (the picker sends names as text).
    s.cmdline("ansi31").unwrap();
    assert_eq!(s.doc().unwrap().header.str("HPNAME", ""), "ANSI31");
    // Scale: a bad value is refused and asked again; a good one is taken.
    s.cmdline("C").unwrap();
    s.cmdline("-2").unwrap();
    assert!(last(&s).contains("positive"), "{}", last(&s));
    assert!(s.prompt_text().contains("Specify a scale for the hatch pattern"), "{}", s.prompt_text());
    s.cmdline("2").unwrap();
    assert!((s.doc().unwrap().header.f64("HPSCALE", 0.0) - 2.0).abs() < 1e-12);
    // Angle.
    s.cmdline("A").unwrap();
    s.cmdline("abc").unwrap();
    assert!(last(&s).contains("Requires a numeric angle."), "{}", last(&s));
    assert!(s.prompt_text().contains("Specify an angle for the hatch pattern"));
    s.cmdline("30").unwrap();
    // Pattern sub-prompt: an unknown name is asked again.
    s.cmdline("P").unwrap();
    s.cmdline("NOPE").unwrap();
    assert!(last(&s).contains("Unknown pattern NOPE"), "{}", last(&s));
    assert!(s.prompt_text().contains("Enter a pattern name"));
    s.cmdline("").unwrap();
    // The hatch is still made by picking inside the rectangle.
    s.input(Input::Point(Vec2::new(5.0, 5.0))).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    assert!(s.doc().unwrap().model.iter().any(|e| matches!(e.kind, EntityKind::Hatch(_))));
}
