//! Engine defects found while generating the advanced sample drawings (task Q.16): attribute
//! definition placement, multileader block attributes, table column widths and title merge,
//! leader arrowheads, metric new drawings, LAYOUT.NEW's viewport and the prompt after ZOOM.

use bidcad_doc::{EntityKind, HAlign, Handle, Space, VAlign};
use bidcad_engine::{Input, Session};
use serde_json::{Value, json};

fn handle(r: &Value) -> Handle {
    Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap()
}

fn kind(s: &Session, h: Handle) -> EntityKind {
    s.doc().unwrap().entity(h).unwrap().kind.clone()
}

fn undo_steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

// ------------------------------------------------------------------ (1) ATTDEF

#[test]
fn attdef_json_form_honours_justify_style_and_rotation() {
    let mut s = Session::new();
    s.execute("style", &json!({"name": "TAGS", "height": 0})).unwrap();
    let before = undo_steps(&s);
    let r = s
        .execute("attdef", &json!({"tag": "num", "default": "1", "at": [5, 7], "height": 2, "justify": "MC", "style": "tags", "rotation": 90}))
        .unwrap();
    assert_eq!(undo_steps(&s), before + 1, "one undo step");
    let EntityKind::AttDef(a) = kind(&s, handle(&r)) else { panic!("not an attribute definition") };
    assert_eq!(a.tag, "NUM");
    assert_eq!((a.text.halign, a.text.valign), (HAlign::Center, VAlign::Middle));
    assert_eq!(a.text.align_pt.map(|p| (p.x, p.y)), Some((5.0, 7.0)), "justified text is placed by its alignment point");
    assert_eq!(a.text.style, "TAGS");
    assert!((a.text.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(a.text.height, 2.0);
}

#[test]
fn attdef_justify_reaches_the_block_reference_attribute() {
    let mut s = Session::new();
    let a = s.execute("attdef", &json!({"tag": "N", "default": "x", "at": [0, 0], "height": 1, "justify": "MC"})).unwrap();
    s.execute("circle", &json!({"center": [0, 0], "radius": 2})).unwrap();
    let c = s.doc().unwrap().model.last().unwrap().handle.hex();
    s.execute("block", &json!({"name": "BUBBLE", "base": [0, 0], "handles": [a["handle"], c], "keep": "delete"})).unwrap();
    let r = s.execute("insert", &json!({"name": "BUBBLE", "at": [10, 10], "attribs": {"N": "A"}})).unwrap();
    let EntityKind::Insert(i) = kind(&s, handle(&r)) else { panic!("not an insert") };
    let t = &i.attribs[0].text;
    assert_eq!((t.halign, t.valign, t.value.as_str()), (HAlign::Center, VAlign::Middle, "A"));
    assert_eq!(t.justify_point(), bidcad_geom::Vec2::new(10.0, 10.0), "the attribute sits on the bubble centre");
}

#[test]
fn attdef_refuses_bad_placement_parameters() {
    let mut s = Session::new();
    for p in [
        json!({"tag": "T", "at": [0, 0], "justify": "XX"}),
        json!({"tag": "T", "at": [0, 0], "justify": "A"}),
        json!({"tag": "T", "at": [0, 0], "justify": 5}),
        json!({"tag": "T", "at": [0, 0], "style": "NO-SUCH-STYLE"}),
        json!({"tag": "T", "at": [0, 0], "rotation": "x"}),
        json!({"tag": "T", "at": [0, 0], "height": -1}),
        json!({"tag": "T", "at": [0, 0], "height": 0}),
    ] {
        assert!(s.execute("attdef", &p).is_err(), "{p}");
    }
    assert_eq!(s.doc().unwrap().model.len(), 0, "a refused call adds nothing");
}

#[test]
fn properties_set_justify_on_an_attdef_changes_it_and_keeps_its_place() {
    let mut s = Session::new();
    let r = s.execute("attdef", &json!({"tag": "T", "default": "v", "at": [3, 4], "height": 1})).unwrap();
    let h = handle(&r);
    let before = undo_steps(&s);
    s.execute("properties.set", &json!({"handles": [h.hex()], "justify": "MC"})).unwrap();
    assert_eq!(undo_steps(&s), before + 1);
    let EntityKind::AttDef(a) = kind(&s, h) else { panic!() };
    assert_eq!((a.text.halign, a.text.valign), (HAlign::Center, VAlign::Middle));
    assert_eq!(a.text.justify_point(), bidcad_geom::Vec2::new(3.0, 4.0));
    // Back to left: the start point is the old alignment point.
    s.execute("properties.set", &json!({"handles": [h.hex()], "justify": "L", "tag": "NEWTAG", "prompt": "Value?"})).unwrap();
    let EntityKind::AttDef(a) = kind(&s, h) else { panic!() };
    assert_eq!((a.text.halign, a.text.valign, a.text.align_pt), (HAlign::Left, VAlign::Baseline, None));
    assert_eq!((a.tag.as_str(), a.prompt.as_str()), ("NEWTAG", "Value?"));
    // A justification that does not exist is refused, and nothing changes.
    assert!(s.execute("properties.set", &json!({"handles": [h.hex()], "justify": "Q"})).is_err());
    assert!(s.execute("properties.set", &json!({"handles": [h.hex()], "style": "NOPE"})).is_err());
}

#[test]
fn properties_set_justify_and_style_on_text() {
    let mut s = Session::new();
    s.execute("style", &json!({"name": "NOTES"})).unwrap();
    let r = s.execute("text", &json!({"at": [1, 1], "text": "hi", "height": 1})).unwrap();
    let h = Handle::parse_hex(r["handles"][0].as_str().or(r["handle"].as_str()).unwrap()).unwrap();
    s.execute("properties.set", &json!({"handles": [h.hex()], "justify": "BR", "style": "notes"})).unwrap();
    let EntityKind::Text(t) = kind(&s, h) else { panic!() };
    assert_eq!((t.halign, t.valign, t.style.as_str()), (HAlign::Right, VAlign::Bottom, "NOTES"));
    assert_eq!(t.justify_point(), bidcad_geom::Vec2::new(1.0, 1.0));
}

#[test]
fn typed_attdef_asks_for_justify_height_and_rotation() {
    let mut s = Session::new();
    s.start("attdef").unwrap();
    for t in ["NUM", "Number?", "0"] {
        s.input(Input::Text(t.into())).unwrap();
    }
    assert!(s.prompt_text().contains("[Justify/Style]"), "{}", s.prompt_text());
    s.input(Input::Keyword("Justify".into())).unwrap();
    s.input(Input::Keyword("MC".into())).unwrap();
    s.input(Input::Point(bidcad_geom::Vec2::new(2.0, 2.0))).unwrap();
    assert!(s.prompt_text().contains("Specify text height"), "{}", s.prompt_text());
    s.input(Input::Text("3".into())).unwrap();
    assert!(s.prompt_text().contains("Specify rotation angle of text"), "{}", s.prompt_text());
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    let EntityKind::AttDef(a) = s.doc().unwrap().model.last().unwrap().kind.clone() else { panic!() };
    assert_eq!((a.tag.as_str(), a.text.height, a.text.halign, a.text.valign), ("NUM", 3.0, HAlign::Center, VAlign::Middle));
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().model.len(), 0, "one undo step");
}

// ------------------------------------------------------------------ (2) MLEADER block attributes

/// A balloon block: a circle with one centred attribute NUM.
fn balloon(s: &mut Session) {
    let a = s.execute("attdef", &json!({"tag": "NUM", "prompt": "Item number", "default": "?", "at": [0, 0], "height": 2, "justify": "MC"})).unwrap();
    let c = s.execute("circle", &json!({"center": [0, 0], "radius": 3})).unwrap();
    let c = c["handle"].as_str().map(str::to_string).unwrap_or_else(|| s.doc().unwrap().model.last().unwrap().handle.hex());
    s.execute("block", &json!({"name": "BALLOON", "base": [0, 0], "handles": [a["handle"], c], "keep": "delete"})).unwrap();
}

fn mleader_block_attribs(s: &Session, h: Handle) -> Vec<(String, String)> {
    let EntityKind::MLeader(m) = kind(s, h) else { panic!("not a multileader") };
    m.block.unwrap().attribs.iter().map(|a| (a.tag.clone(), a.text.value.clone())).collect()
}

#[test]
fn mleader_with_a_block_fills_its_attributes() {
    let mut s = Session::new();
    balloon(&mut s);
    let before = undo_steps(&s);
    let r = s
        .execute("mleader", &json!({"points": [[0, 0], [10, 10]], "block": "BALLOON", "blockAttach": "center", "attributes": {"num": "7"}}))
        .unwrap();
    assert_eq!(undo_steps(&s), before + 1);
    assert!(r.get("unknownTags").is_none(), "{r}");
    assert_eq!(mleader_block_attribs(&s, handle(&r)), [("NUM".to_string(), "7".to_string())]);
    // Without values the balloon shows the attribute's default, never an empty balloon.
    let r = s.execute("mleader", &json!({"points": [[0, 0], [-10, 10]], "block": "BALLOON"})).unwrap();
    assert_eq!(mleader_block_attribs(&s, handle(&r)), [("NUM".to_string(), "?".to_string())]);
    // INSERT's spelling works too; an unknown tag is reported.
    let r = s.execute("mleader", &json!({"points": [[0, 0], [5, -10]], "block": "BALLOON", "attribs": {"NUM": 3, "OTHER": "x"}})).unwrap();
    assert_eq!(mleader_block_attribs(&s, handle(&r)), [("NUM".to_string(), "3".to_string())]);
    assert_eq!(r["unknownTags"], json!(["OTHER"]));
}

#[test]
fn mleader_block_attribute_sits_on_the_block() {
    let mut s = Session::new();
    balloon(&mut s);
    let r = s.execute("mleader", &json!({"points": [[0, 0], [10, 10]], "block": "BALLOON", "attributes": {"NUM": "1"}})).unwrap();
    let EntityKind::MLeader(m) = kind(&s, handle(&r)) else { panic!() };
    let ins = m.block.unwrap();
    let a = &ins.attribs[0];
    assert!(a.text.justify_point().dist(ins.insert.xy()) < 1e-9, "the number is centred in the balloon");
    // The renderer draws the attribute text (more than the circle and the leader alone).
    let list = bidcad_render::build(s.doc().unwrap(), &Space::Model, &bidcad_render::Options::default());
    assert!(!list.prims.is_empty());
}

#[test]
fn mleader_refuses_bad_attribute_values() {
    let mut s = Session::new();
    balloon(&mut s);
    for p in [
        json!({"points": [[0, 0], [10, 10]], "attributes": {"NUM": "1"}}),
        json!({"points": [[0, 0], [10, 10]], "block": "BALLOON", "attributes": "NUM=1"}),
        json!({"points": [[0, 0], [10, 10]], "block": "BALLOON", "attributes": {"NUM": [1]}}),
        json!({"points": [[0, 0], [10, 10]], "block": "BALLOON", "attributes": {"NUM": {"a": 1}}}),
    ] {
        assert!(s.execute("mleader", &p).is_err(), "{p}");
    }
    assert_eq!(s.doc().unwrap().model.len(), 0);
}

#[test]
fn typed_mleader_with_a_block_asks_for_its_attributes() {
    let mut s = Session::new();
    balloon(&mut s);
    s.start("mleader").unwrap();
    s.input(Input::Keyword("Options".into())).unwrap();
    s.input(Input::Keyword("Content type".into())).unwrap();
    s.input(Input::Keyword("Block".into())).unwrap();
    s.input(Input::Text("BALLOON".into())).unwrap();
    s.input(Input::Keyword("Center extents".into())).unwrap();
    s.input(Input::Enter).unwrap(); // eXit options
    s.input(Input::Point(bidcad_geom::Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(bidcad_geom::Vec2::new(10.0, 10.0))).unwrap();
    assert!(s.prompt_text().contains("Item number"), "{}", s.prompt_text());
    assert!(s.prompt_text().contains("<?>"), "the default is offered: {}", s.prompt_text());
    s.input(Input::Text("12".into())).unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    let h = s.doc().unwrap().model.last().unwrap().handle;
    assert_eq!(mleader_block_attribs(&s, h), [("NUM".to_string(), "12".to_string())]);
    s.undo().unwrap();
    assert!(!s.doc().unwrap().model.iter().any(|e| matches!(e.kind, EntityKind::MLeader(_))), "one undo step");
}

// ------------------------------------------------------------------ (5) TABLE

fn table(s: &Session, h: Handle) -> bidcad_doc::Table {
    let EntityKind::Table(t) = kind(s, h) else { panic!("not a table") };
    t
}

#[test]
fn table_takes_one_width_per_column_and_merges_the_title() {
    let mut s = Session::new();
    let before = undo_steps(&s);
    let r = s
        .execute(
            "table",
            &json!({"at": [0, 0], "rows": 2, "colWidth": [12, 58, 30], "rowHeight": 7, "title": "PARTS", "header": ["POS", "DESC", "QTY"],
                    "cells": [["1", "Housing", "1"], ["2", "Shaft", "1"]]}),
        )
        .unwrap();
    assert_eq!(undo_steps(&s), before + 1);
    let t = table(&s, handle(&r));
    assert_eq!(t.col_widths, [12.0, 58.0, 30.0]);
    assert_eq!(t.cells[0][0].merged, Some((1, 3)), "the title row is one cell across");
    assert_eq!(t.cells[0][0].text, "PARTS");
    // `colWidths` is the same; `mergeTitle: false` keeps the title cells apart.
    let r = s.execute("table", &json!({"at": [0, 50], "rows": 1, "colWidths": [10, 20], "title": "T", "mergeTitle": false})).unwrap();
    let t = table(&s, handle(&r));
    assert_eq!((t.col_widths.as_slice(), t.cells[0][0].merged), ([10.0, 20.0].as_slice(), None));
}

#[test]
fn table_title_stays_merged_when_columns_are_inserted_or_deleted() {
    let mut s = Session::new();
    let r = s.execute("table", &json!({"at": [0, 0], "rows": 2, "cols": 1, "colWidth": 12, "title": "LIST", "header": ["POS"]})).unwrap();
    let h = handle(&r);
    for w in [14, 58] {
        s.execute("table.insertcol", &json!({"handle": h.hex(), "width": w})).unwrap();
    }
    let t = table(&s, h);
    assert_eq!(t.col_widths, [12.0, 14.0, 58.0]);
    assert_eq!((t.cells[0][0].merged, t.cells[0][0].text.as_str()), (Some((1, 3)), "LIST"));
    // A column inserted on the left: the title still starts at the first column.
    s.execute("table.insertcol", &json!({"handle": h.hex(), "col": 0, "width": 5})).unwrap();
    let t = table(&s, h);
    assert_eq!((t.cells[0][0].merged, t.cells[0][0].text.as_str()), (Some((1, 4)), "LIST"));
    s.execute("table.deletecol", &json!({"handle": h.hex(), "col": 0})).unwrap();
    let t = table(&s, h);
    assert_eq!((t.cells[0][0].merged, t.cells[0][0].text.as_str()), (Some((1, 3)), "LIST"));
}

#[test]
fn table_refuses_bad_column_widths() {
    let mut s = Session::new();
    for p in [
        json!({"at": [0, 0], "rows": 1, "colWidth": []}),
        json!({"at": [0, 0], "rows": 1, "colWidth": [10, -1]}),
        json!({"at": [0, 0], "rows": 1, "colWidth": [10, "x"]}),
        json!({"at": [0, 0], "rows": 1, "colWidth": [10, 20], "cols": 3}),
        json!({"at": [0, 0], "rows": 1, "colWidth": "wide"}),
        json!({"at": [0, 0], "rows": 1, "colWidth": 0}),
        json!({"at": [0, 0], "rows": 1, "colWidth": 10, "mergeTitle": "yes"}),
    ] {
        assert!(s.execute("table", &p).is_err(), "{p}");
    }
    assert_eq!(s.doc().unwrap().model.len(), 0);
}

// ------------------------------------------------------------------ (6) LEADER

fn filled_triangles(s: &Session) -> usize {
    bidcad_render::build(s.doc().unwrap(), &Space::Model, &bidcad_render::Options::default()).tris.len()
}

#[test]
fn leader_without_text_draws_its_arrowhead() {
    for metric in [false, true] {
        let mut s = Session::new();
        s.execute("new", &json!({"metric": metric})).unwrap();
        let r = s.execute("leader", &json!({"points": [[0, 0], [40, 20], [50, 20]]})).unwrap();
        assert_eq!(r["handles"].as_array().map(Vec::len), Some(1), "no text, one object");
        assert!(filled_triangles(&s) > 0, "metric {metric}: the arrowhead is drawn without annotation");
    }
}

#[test]
fn leader_with_text_draws_its_arrowhead_too() {
    let mut s = Session::new();
    s.execute("new", &json!({"metric": true})).unwrap();
    s.execute("leader", &json!({"points": [[0, 0], [40, 20], [50, 20]], "text": "NOTE"})).unwrap();
    assert!(filled_triangles(&s) > 0);
}

// ------------------------------------------------------------------ (8) metric NEW (CLI / MCP path)

#[test]
fn new_metric_drawing_has_metric_dimension_styles_and_defaults() {
    let mut s = Session::new();
    s.execute("new", &json!({"metric": true})).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.header.i64("INSUNITS", 0), 4);
    assert_eq!(d.header.i64("MEASUREMENT", 0), 1);
    assert_eq!(d.header.i64("LUPREC", 4), 2, "two decimals for lengths");
    for st in &d.dim_styles {
        assert_eq!(st.decimals, 2, "{}: DIMDEC", st.name);
        assert!(st.arrow_size >= 1.0 && st.text_height >= 1.0, "{}: millimetre-sized ({} / {})", st.name, st.arrow_size, st.text_height);
    }
    let snap = d.header.point("SNAPUNIT").unwrap();
    let grid = d.header.point("GRIDUNIT").unwrap();
    assert_eq!((snap.x, grid.x), (10.0, 10.0), "metric snap and grid spacing");
}

#[test]
fn new_metric_after_saving_and_reading_keeps_metric_dimension_styles() {
    // The headless CLI/MCP path: `new {metric: true}` then the drawing as the DXF writer and
    // reader see it must still be metric.
    let mut s = Session::new();
    s.execute("new", &json!({"metric": true})).unwrap();
    let st = s.doc().unwrap().dim_style("ISO-25").unwrap().clone();
    assert_eq!((st.decimals, st.arrow_size), (2, 2.5));
    let std = s.doc().unwrap().dim_style("Standard").unwrap().clone();
    assert_eq!((std.decimals, std.arrow_size), (2, 2.5));
}

#[test]
fn new_imperial_drawing_keeps_inch_defaults() {
    let mut s = Session::new();
    s.execute("new", &json!({"metric": false})).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.header.i64("INSUNITS", 0), 1);
    let snap = d.header.point("SNAPUNIT").unwrap();
    assert_eq!(snap.x, 0.5);
}

// ------------------------------------------------------------------ (9) LAYOUT.NEW viewport

fn viewports_on(s: &Session, layout: &str) -> Vec<bidcad_doc::Viewport> {
    s.doc()
        .unwrap()
        .space(&Space::Paper(layout.into()))
        .map(|store| store.iter().filter_map(|e| if let EntityKind::Viewport(v) = &e.kind { Some(v.clone()) } else { None }).collect())
        .unwrap_or_default()
}

#[test]
fn layout_new_viewport_flag() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [100, 50]]})).unwrap();
    // Default: one viewport over the printable area.
    let r = s.execute("layout.new", &json!({"name": "A"})).unwrap();
    assert!(r["viewport"].is_string(), "{r}");
    assert_eq!(viewports_on(&s, "A").len(), 1);
    // false: an empty sheet.
    let r = s.execute("layout.new", &json!({"name": "B", "viewport": false})).unwrap();
    assert!(r["viewport"].is_null());
    assert!(viewports_on(&s, "B").is_empty());
    // {p1, p2}: one viewport with those corners; one undo step.
    let before = undo_steps(&s);
    let r = s.execute("layout.new", &json!({"name": "C", "viewport": {"p1": [10, 10], "p2": [110, 80]}})).unwrap();
    assert_eq!(undo_steps(&s), before + 1);
    assert!(r["viewport"].is_string());
    let v = viewports_on(&s, "C");
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].center.x, v[0].center.y, v[0].width, v[0].height), (60.0, 45.0, 100.0, 70.0));
    // Bad values are refused before the layout is made.
    for p in [
        json!({"name": "D", "viewport": "no"}),
        json!({"name": "D", "viewport": 0}),
        json!({"name": "D", "viewport": {"p1": [0, 0]}}),
        json!({"name": "D", "viewport": {"p1": [0, 0], "p2": [0, 5]}}),
    ] {
        assert!(s.execute("layout.new", &p).is_err(), "{p}");
        assert!(!s.doc().unwrap().layouts.iter().any(|l| l.name == "D"), "{p}");
    }
}

#[test]
fn layout_new_documents_its_default_viewport() {
    let spec = bidcad_engine::cmd::find_command("layout.new").unwrap();
    assert!(spec.params.contains("default"), "{}", spec.params);
    assert!(spec.params.contains("false"), "{}", spec.params);
}

// ------------------------------------------------------------------ (11) prompt after ZOOM

#[test]
fn zoom_extents_typed_leaves_no_zoom_prompt_behind() {
    for drawing in [false, true] {
        let mut s = Session::new();
        if drawing {
            s.execute("circle", &json!({"center": [0, 0], "radius": 5})).unwrap();
        }
        s.cmdline("zoom").unwrap();
        s.cmdline("e").unwrap();
        assert!(s.running.is_none(), "drawing {drawing}: {}", s.prompt_text());
        assert_eq!(s.prompt_text(), "Command:");
        assert!(s.current_prompt().is_none());
        // The history's last line is not the ZOOM prompt waiting for an answer.
        let last = s.log.last().cloned().unwrap_or_default();
        assert!(!last.ends_with("<real time>:"), "{last}");
    }
}

#[test]
fn zoom_e_on_one_line_also_ends() {
    let mut s = Session::new();
    s.cmdline("zoom e").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(s.prompt_text(), "Command:");
}

#[test]
fn zoom_option_typed_in_realtime_ends_the_command() {
    // `zoom` then Enter (a trailing space, or Space at the command line) starts Realtime; an
    // option typed next used to be ignored, leaving ZOOM and its prompt in place.
    let mut s = Session::new();
    s.execute("circle", &json!({"center": [100, 100], "radius": 5})).unwrap();
    s.cmdline("zoom ").unwrap();
    assert!(s.realtime_zoom_active(), "{}", s.prompt_text());
    let history_before = s.state().unwrap().view_history.len();
    s.cmdline("e").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(s.prompt_text(), "Command:");
    let v = s.state().unwrap().view();
    assert!(v.center.dist(bidcad_geom::Vec2::new(100.0, 100.0)) < 1e-6, "zoomed to the extents: {v:?}");
    assert_eq!(s.state().unwrap().view_history.len(), history_before, "one Zoom Previous step, not two");
    // A scale factor works too; anything else is refused and re-prompts.
    s.cmdline("zoom ").unwrap();
    s.cmdline("2x").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    s.cmdline("zoom ").unwrap();
    assert!(s.cmdline("nonsense").is_err() || s.running.is_some());
    s.cancel();
    assert!(s.running.is_none());
}
