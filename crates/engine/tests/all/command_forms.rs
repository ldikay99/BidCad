//! P5.9 W6: commands whose JSON form needs parameters ask for them when a person types the
//! command or picks it from a menu (names with defaults, clickable keywords, a picked table cell,
//! conditional questions), state refusals are plain sentences, and parameter errors that already
//! read as sentences are shown without the technical prefix. Every form is one undo step and the
//! JSON forms never prompt.

use bidcad_doc::{EntityKind, Handle};
use bidcad_engine::{EngineError, Input, Session};
use bidcad_geom::Vec2;
use serde_json::json;

fn undo_steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

fn last(s: &Session) -> String {
    s.log.last().cloned().unwrap_or_default()
}

fn no_param_errors(s: &Session) {
    assert!(!s.log.iter().any(|l| l.contains("invalid parameters for")), "{:?}", s.log);
}

fn header_i64(s: &Session, var: &str, default: i64) -> i64 {
    s.doc().unwrap().header.i64(var, default)
}

/// A point inside cell (row, col) of the table `h`.
fn cell_point(s: &Session, h: Handle, row: usize, col: usize) -> Vec2 {
    let t = table_of(s, h);
    let x = t.insert.x + t.col_widths[..col].iter().sum::<f64>() + t.col_widths[col] / 2.0;
    let y = t.insert.y - t.row_heights[..row].iter().sum::<f64>() - t.row_heights[row] / 2.0;
    let p = Vec2::new(x, y);
    assert_eq!(t.cell_at_point(p), Some((row, col)));
    p
}

/// The file formats, as the hosts install them.
fn hooks() {
    bidcad_engine::cmd::file::set_io(bidcad_engine::cmd::file::IoHooks {
        read: |b, name| bidcad_io::read(b, name).map_err(|e| e.to_string().into()),
        write: |d, name| bidcad_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
}

fn table(s: &mut Session) -> Handle {
    let r = s.execute("table", &json!({"at": [0, 60], "rows": 3, "cols": 3})).unwrap();
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    s.set_selection(Vec::new());
    h
}

fn table_of(s: &Session, h: Handle) -> bidcad_doc::Table {
    match s.doc().unwrap().entity(h).map(|e| e.kind.clone()) {
        Some(EntityKind::Table(t)) => t,
        other => panic!("{other:?}"),
    }
}

#[test]
fn typed_color_asks_with_the_current_colour_and_keywords() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    s.cmdline("color").unwrap();
    let p = s.prompt_text();
    assert!(p.contains("Enter default object color") && p.contains("ByLayer/ByBlock") && p.contains("<ByLayer>"), "{p}");
    // A colour the command can't use is explained in plain words and asked again.
    s.cmdline("notacolour").unwrap();
    assert!(last(&s).starts_with("Requires a color name"), "{}", last(&s));
    assert!(s.running.is_some());
    s.cmdline("red").unwrap();
    assert!(s.running.is_none());
    assert_eq!(header_i64(&s, "CECOLOR", 256), 1);
    assert_eq!(undo_steps(&s), steps + 1, "one undo step");
    // The keyword, clicked.
    s.start("color").unwrap();
    assert!(s.prompt_text().contains("<1>"), "{}", s.prompt_text());
    s.input(Input::Keyword("ByBlock".into())).unwrap();
    assert_eq!(header_i64(&s, "CECOLOR", 256), 0);
    no_param_errors(&s);
    // The JSON form never prompts.
    assert!(matches!(s.execute("color", &json!({})), Err(EngineError::BadParams { .. })));
    assert!(s.running.is_none());
}

#[test]
fn typed_lineweight_takes_millimetres_or_a_keyword() {
    let mut s = Session::new();
    s.cmdline("lweight").unwrap();
    assert!(s.prompt_text().contains("<ByLayer>"), "{}", s.prompt_text());
    s.cmdline("abc").unwrap();
    assert!(last(&s).starts_with("Requires a number or one of: ByLayer, ByBlock, Default."), "{}", last(&s));
    s.cmdline("0.35").unwrap();
    assert!(s.running.is_none());
    assert_eq!(header_i64(&s, "CELWEIGHT", -1), 35);
    s.cmdline("lw").unwrap();
    assert!(s.prompt_text().contains("<0.35>"), "{}", s.prompt_text());
    s.cmdline("bylayer").unwrap();
    assert_eq!(header_i64(&s, "CELWEIGHT", 0), -1);
}

#[test]
fn layer_names_are_asked_for_and_refusals_are_asked_again() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    s.cmdline("layer.new").unwrap();
    assert!(s.prompt_text().contains("Enter name for new layer"));
    s.cmdline("Walls").unwrap();
    assert!(s.doc().unwrap().layer("Walls").is_some());
    assert_eq!(undo_steps(&s), steps + 1);
    s.cmdline("layer.delete").unwrap();
    s.cmdline("0").unwrap();
    assert!(s.running.is_some(), "a layer that can't be deleted is asked again");
    assert!(last(&s).starts_with("Cannot delete layer 0"), "{}", last(&s));
    no_param_errors(&s);
    s.cmdline("Walls").unwrap();
    assert!(s.running.is_none());
    assert!(s.doc().unwrap().layer("Walls").is_none());
}

#[test]
fn styles_are_created_made_current_renamed_and_deleted_by_name() {
    let mut s = Session::new();
    s.cmdline("dimstyle").unwrap();
    s.cmdline("Arch").unwrap();
    assert!(s.prompt_text().contains("Make it the current dimension style?") && s.prompt_text().contains("<Yes>"), "{}", s.prompt_text());
    s.cmdline("N").unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().header.str("DIMSTYLE", ""), "Standard");
    s.cmdline("dimstyle.current").unwrap();
    assert!(s.prompt_text().contains("<Standard>"), "{}", s.prompt_text());
    s.cmdline("Arch").unwrap();
    assert_eq!(s.doc().unwrap().header.str("DIMSTYLE", ""), "Arch");
    s.cmdline("dimstyle.rename").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("Plans").unwrap();
    assert_eq!(s.doc().unwrap().header.str("DIMSTYLE", ""), "Plans");

    s.cmdline("style").unwrap();
    s.cmdline("Notes").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().header.str("TEXTSTYLE", ""), "Notes");
    s.cmdline("style.current").unwrap();
    s.cmdline("Standard").unwrap();
    s.cmdline("style.delete").unwrap();
    s.cmdline("Notes").unwrap();
    assert!(s.running.is_none());
    assert!(!s.doc().unwrap().text_styles.iter().any(|t| t.name == "Notes"));
    no_param_errors(&s);
}

#[test]
fn table_commands_take_a_picked_cell() {
    let mut s = Session::new();
    let h = table(&mut s);
    let rows = table_of(&s, h).cells.len();
    let steps = undo_steps(&s);
    s.start("table.set").unwrap();
    assert!(s.prompt_text().contains("Select a table cell"));
    // A point outside every table is explained and asked again.
    s.input(Input::Point(Vec2::new(-500.0, -500.0))).unwrap();
    assert!(last(&s).contains("No table cell there"), "{}", last(&s));
    s.input(Input::Point(cell_point(&s, h, rows - 1, 1))).unwrap();
    s.cmdline("Hello there").unwrap();
    assert!(s.running.is_none());
    assert_eq!(table_of(&s, h).cells[rows - 1][1].text, "Hello there");
    assert_eq!(undo_steps(&s), steps + 1);

    s.start("table.insertrow").unwrap();
    s.input(Input::Point(cell_point(&s, h, rows - 1, 0))).unwrap();
    assert_eq!(table_of(&s, h).cells.len(), rows + 1);
    s.start("table.deleterow").unwrap();
    s.input(Input::Point(cell_point(&s, h, rows, 0))).unwrap();
    assert_eq!(table_of(&s, h).cells.len(), rows);

    // Merge: two corners in either order.
    let steps = undo_steps(&s);
    s.start("table.merge").unwrap();
    s.input(Input::Point(cell_point(&s, h, rows - 1, 2))).unwrap();
    assert!(s.prompt_text().contains("Select the opposite corner cell"));
    s.input(Input::Point(cell_point(&s, h, rows - 2, 1))).unwrap();
    assert!(s.running.is_none(), "{:?}", s.log);
    assert_eq!(undo_steps(&s), steps + 1);
    let merged = s.execute("table.unmerge", &json!({"handle": h.hex(), "row": rows - 2, "col": 1}));
    assert!(merged.is_ok());
    no_param_errors(&s);
}

#[test]
fn table_formula_asks_only_what_the_chosen_function_needs() {
    let mut s = Session::new();
    let h = table(&mut s);
    let rows = table_of(&s, h).cells.len();
    s.start("table.formula").unwrap();
    s.input(Input::Point(cell_point(&s, h, rows - 1, 0))).unwrap();
    assert!(s.prompt_text().contains("Sum/Average/Count"), "{}", s.prompt_text());
    s.input(Input::Keyword("Equation".into())).unwrap();
    assert!(s.prompt_text().contains("Enter the equation"), "{}", s.prompt_text());
    s.cmdline("A3*2").unwrap();
    assert!(s.running.is_none(), "{:?}", s.log);
    // Sum asks for an optional range instead.
    s.start("table.formula").unwrap();
    s.input(Input::Point(cell_point(&s, h, rows - 1, 1))).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("Enter the range"), "{}", s.prompt_text());
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none(), "{:?}", s.log);
    no_param_errors(&s);
}

#[test]
fn document_switch_counts_drawings_from_one() {
    let mut s = Session::new();
    s.execute("new", &json!({})).unwrap();
    assert_eq!(s.active, 1);
    s.cmdline("document.switch").unwrap();
    assert!(s.prompt_text().contains("<1>"), "{}", s.prompt_text());
    s.cmdline("0").unwrap();
    assert!(last(&s).contains("start at 1"), "{}", last(&s));
    s.cmdline("1").unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.active, 0);
    // The JSON form keeps counting from 0.
    s.execute("document.switch", &json!({"index": 1})).unwrap();
    assert_eq!(s.active, 1);
}

#[test]
fn wblock_asks_for_objects_only_without_a_block_name() {
    hooks();
    let dir = crate::support::TempDir::new("w6-wblock");
    let mut s = Session::new();
    let l = s.execute("line", &json!({"points": [[0, 0], [5, 5]]})).unwrap()["handles"][0].as_str().unwrap().to_string();
    s.set_selection(Vec::new());
    let path = dir.join("part.dxf").to_string_lossy().into_owned();
    s.cmdline("wblock").unwrap();
    s.cmdline(&path).unwrap();
    assert!(s.prompt_text().contains("press Enter to select objects"), "{}", s.prompt_text());
    s.cmdline("").unwrap();
    assert!(s.prompt_text().contains("Select objects"), "{}", s.prompt_text());
    s.input(Input::Pick(vec![Handle::parse_hex(&l).unwrap()])).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("Specify insertion base point <0"), "{}", s.prompt_text());
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none(), "{:?}", s.log);
    assert!(std::path::Path::new(&path).exists());
    no_param_errors(&s);
}

#[test]
fn open_asks_for_a_file_even_with_no_drawing_open() {
    hooks();
    let mut s = Session::new();
    s.vfs.put("w6/in.dxf", bidcad_io::write(&bidcad_doc::Drawing::new_metric(), "in.dxf").unwrap()).unwrap();
    s.execute("closeall", &json!({})).unwrap();
    assert!(s.docs.is_empty());
    s.cmdline("open").unwrap();
    assert!(s.prompt_text().contains("Enter name of drawing to open"), "{}", s.prompt_text());
    // A file that isn't there is explained and asked again.
    s.cmdline("w6/missing.dxf").unwrap();
    assert!(s.running.is_some());
    no_param_errors(&s);
    s.cmdline("w6/in.dxf").unwrap();
    assert!(s.running.is_none(), "{:?}", s.log);
    assert_eq!(s.docs.len(), 1);
    // Esc with no drawing open leaves nothing behind.
    s.execute("closeall", &json!({})).unwrap();
    s.start("open").unwrap();
    s.cancel();
    assert!(s.running.is_none() && s.docs.is_empty());
}

#[test]
fn grip_commands_typed_by_name_start_the_grip_edit_in_their_mode() {
    let mut s = Session::new();
    let l = s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap()["handles"][0].as_str().unwrap().to_string();
    let h = Handle::parse_hex(&l).unwrap();
    for (id, mode) in
        [("grip.move", "MOVE"), ("grip.rotate", "ROTATE"), ("grip.scale", "SCALE"), ("grip.mirror", "MIRROR"), ("grip.stretch", "STRETCH")]
    {
        s.set_selection(vec![h]);
        s.start(id).unwrap();
        assert!(s.prompt_text().contains("Select grip"), "{id}: {}", s.prompt_text());
        s.input(Input::Point(Vec2::new(10.0, 0.0))).unwrap();
        s.input(Input::Enter).unwrap();
        assert!(s.prompt_text().contains(&format!("** {mode} **")), "{id}: {}", s.prompt_text());
        s.cancel();
        assert!(s.running.is_none());
    }
}

#[test]
fn lisp_typed_by_name_evaluates_the_expression() {
    let mut s = Session::new();
    s.cmdline("lisp").unwrap();
    s.cmdline("(+ 1 2)").unwrap();
    assert!(s.running.is_none());
    assert_eq!(last(&s), "3");
}

#[test]
fn view_set_defaults_to_the_current_view() {
    let mut s = Session::new();
    let before = s.state().unwrap().view();
    s.cmdline("view.set").unwrap();
    s.cmdline("").unwrap();
    assert!(s.prompt_text().contains("Enter view height <"), "{}", s.prompt_text());
    s.cmdline("50").unwrap();
    assert!(s.running.is_none());
    let after = s.state().unwrap().view();
    assert!((after.center.x - before.center.x).abs() < 1e-9 && (after.height - 50.0).abs() < 1e-9, "{after:?}");
}

#[test]
fn state_refusals_are_plain_sentences() {
    let mut s = Session::new();
    for (id, words) in [
        ("compare.next", "run COMPARE first"),
        ("compare.previous", "run COMPARE first"),
        ("pspace", "switch to a layout tab first"),
        ("mspace", "switch to a layout tab first"),
        ("properties.set", "Nothing is selected"),
        ("qsave", "save it with SAVEAS first"),
        ("viewport.set", "select a viewport first"),
    ] {
        let e = s.start(id).unwrap_err();
        assert!(matches!(e, EngineError::Refused { .. }), "{id}: {e:?}");
        let m = e.to_string();
        assert!(m.contains(words) && !m.contains("invalid parameters"), "{id}: {m}");
        assert!(s.running.is_none());
    }
    // PSPACE documents no parameters: its JSON form is a refusal, not a parameter error.
    assert!(matches!(s.execute("pspace", &json!({})), Err(EngineError::Refused { .. })));
}

#[test]
fn parameter_errors_that_read_as_sentences_have_no_technical_prefix() {
    let mut s = Session::new();
    // A sentence for people: shown as it is.
    let e = s.execute("counttable", &json!({"at": [0, 0]})).unwrap_err();
    assert!(matches!(e, EngineError::BadParams { .. }));
    assert_eq!(e.to_string(), "No block references in model space.");
    // A technical message: names the command.
    let e = s.execute("layer.new", &json!({})).unwrap_err();
    assert!(e.to_string().starts_with("invalid parameters for `layer.new`:"), "{e}");
    // At a prompt, a refused answer is a sentence and the question is asked again.
    s.start("isodraft").unwrap();
    s.input(Input::Text("1".into())).unwrap();
    assert_eq!(last(&s), "Invalid option. Choose Orthographic, Left, Top or Right.");
    assert!(s.running.is_some());
    s.cancel();
    s.start("audit").unwrap();
    s.input(Input::Text("1".into())).unwrap();
    assert_eq!(last(&s), "Answer Yes or No.");
    s.cancel();
    no_param_errors(&s);
}

#[test]
fn dimstyle_override_typed_asks_like_dimoverride() {
    let mut s = Session::new();
    s.start("dimstyle.override").unwrap();
    assert!(s.running.is_some());
    assert!(!s.prompt_text().is_empty());
    s.cancel();
}

#[test]
fn every_new_form_starts_and_cancels_without_a_trace() {
    for id in [
        "blocks.dynamic",
        "blocks.reference",
        "blocks.reference.grip",
        "blocks.reference.grips",
        "blocks.reference.set",
        "find",
        "layer.apply",
        "layer.set",
        "layerstate.delete",
        "layerstate.rename",
        "layerstate.restore",
        "layout.copy",
        "layout.delete",
        "layout.rename",
        "lisp.entdel",
        "lisp.entmake",
        "lisp.entmod",
        "saveas",
        "table.cellstyle",
        "table.deletecol",
        "table.insertcol",
        "table.unmerge",
        "vports.activate",
        "grip.option",
    ] {
        let mut s = Session::new();
        s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
        s.set_selection(Vec::new());
        let (doc, steps) = (s.state().unwrap().doc.clone(), undo_steps(&s));
        s.start(id).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(s.running.is_some(), "{id} asks");
        assert!(!s.prompt_text().trim().is_empty(), "{id}");
        no_param_errors(&s);
        s.cancel();
        assert!(s.running.is_none(), "{id}");
        assert!(std::sync::Arc::ptr_eq(&doc, &s.state().unwrap().doc), "{id} changed the drawing");
        assert_eq!(undo_steps(&s), steps, "{id}");
        // The JSON form still refuses missing parameters and never prompts.
        assert!(s.execute(id, &serde_json::Value::Null).is_err(), "{id}");
        assert!(s.running.is_none(), "{id}");
    }
}
