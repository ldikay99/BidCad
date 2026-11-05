//! PAGESETUP: the plot style table and "Display plot styles" of a layout.

use bidcad_engine::Session;
use serde_json::json;

#[test]
fn pagesetup_sets_table_and_display_flag() {
    let mut s = Session::new();
    let r = s.execute("pagesetup", &json!({"layout": "Layout1", "plotStyleTable": "monochrome.ctb", "displayPlotStyles": true})).unwrap();
    assert_eq!(r["page"]["plotStyleTable"], "monochrome.ctb");
    assert_eq!(r["page"]["showPlotStyles"], true);
    let page = &s.doc().unwrap().layout("Layout1").unwrap().page;
    assert!(page.show_plot_styles && page.plot_style_table == "monochrome.ctb");
    // The report lists the built-in tables.
    let report = s.execute("pagesetup", &json!({})).unwrap();
    let tables: Vec<&str> = report["plotStyleTables"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert!(tables.contains(&"monochrome.ctb") && tables.contains(&"grayscale.ctb"), "{tables:?}");
    s.execute("pagesetup", &json!({"layout": "Layout1", "displayPlotStyles": false})).unwrap();
    assert!(!s.doc().unwrap().layout("Layout1").unwrap().page.show_plot_styles);
}

#[test]
fn plotstyle_sets_objects_and_the_current_style() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    let handle = s.doc().unwrap().model.last().unwrap().handle;
    let h = handle.hex();
    // No name: a report.
    let r = s.execute("plotstyle", &json!({})).unwrap();
    assert_eq!(r["current"], "ByLayer");
    assert!(r["styles"].as_array().unwrap().iter().any(|v| v == "Normal"));
    // An object's style.
    let r = s.execute("plotstyle", &json!({"name": "Black", "handles": [h]})).unwrap();
    assert_eq!(r["changed"], 1);
    assert_eq!(s.doc().unwrap().entity(handle).unwrap().common.plot_style, "Black");
    // Nothing selected: the current style for new objects.
    s.execute("select", &json!({"handles": []})).ok();
    s.execute("plotstyle", &json!({"name": "byblock"})).unwrap();
    s.execute("line", &json!({"points": [[0, 1], [10, 1]]})).unwrap();
    let h2 = s.doc().unwrap().model.last().unwrap().handle;
    assert_eq!(s.doc().unwrap().entity(h2).unwrap().common.plot_style, "ByBlock");
    assert!(s.execute("plotstyle", &json!({"name": "  "})).is_err());
    assert!(s.execute("plotstyle", &json!({"name": 5})).is_err());
    // A layer's plot style.
    s.execute("layer.set", &json!({"name": "0", "plotStyle": "Thick"})).unwrap();
    assert_eq!(s.doc().unwrap().layer("0").unwrap().plot_style, "Thick");
    assert!(s.execute("layer.set", &json!({"name": "0", "plotStyle": "ByLayer"})).is_err());
}

#[test]
fn stylesmanager_creates_edits_saves_and_loads_tables() {
    let mut s = Session::new();
    let list = s.execute("stylesmanager", &json!({})).unwrap();
    let names: Vec<&str> = list["tables"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"monochrome.ctb") && names.contains(&"default.stb"), "{names:?}");
    // A new named table gets its extension and Normal.
    let r = s.execute("stylesmanager", &json!({"action": "new", "name": "office", "kind": "named"})).unwrap();
    assert_eq!(r["name"], "office.stb");
    let r = s
        .execute(
            "stylesmanager",
            &json!({"action": "set", "name": "office.stb", "style": {"name": "Pen 5", "color": "#00ff00", "screening": 40, "lineweight": 0.35, "linetype": "HIDDEN", "end": "round"}}),
        )
        .unwrap();
    let pen = r["styles"].as_array().unwrap().iter().find(|v| v["name"] == "Pen 5").unwrap().clone();
    assert_eq!(
        (pen["color"].as_str(), pen["screening"].as_u64(), pen["lineweight"].as_u64(), pen["end"].as_str()),
        (Some("#00ff00"), Some(40), Some(35), Some("round"))
    );
    // Bad edits are refused.
    for bad in [
        json!({"name": "Pen 5", "screening": 101}),
        json!({"name": "Pen 5", "color": "green"}),
        json!({"name": "Pen 5", "lineweight": 9}),
        json!({"name": "Pen 5", "join": "zigzag"}),
    ] {
        assert!(s.execute("stylesmanager", &json!({"action": "set", "name": "office.stb", "style": bad})).is_err(), "{bad}");
    }
    assert!(s.execute("stylesmanager", &json!({"action": "set", "name": "office.stb", "removeStyle": "Normal"})).is_err());
    // Editing a built-in keeps a copy in the drawing; colour-dependent styles are Color_n.
    s.execute("stylesmanager", &json!({"action": "set", "name": "monochrome.ctb", "style": {"name": "Color_1", "color": null}})).unwrap();
    assert_eq!(s.doc().unwrap().plot_style_tables.len(), 2);
    assert!(s.execute("stylesmanager", &json!({"action": "set", "name": "monochrome.ctb", "style": {"name": "Pen"}})).is_err());
    // Save as text, delete, load back.
    let text = s.execute("stylesmanager", &json!({"action": "save", "name": "office.stb"})).unwrap()["text"].as_str().unwrap().to_string();
    s.execute("stylesmanager", &json!({"action": "delete", "name": "office.stb"})).unwrap();
    assert!(s.execute("stylesmanager", &json!({"action": "get", "name": "office.stb"})).is_err());
    s.execute("stylesmanager", &json!({"action": "load", "text": text})).unwrap();
    let got = s.execute("stylesmanager", &json!({"action": "get", "name": "office.stb"})).unwrap();
    assert_eq!(got["inDrawing"], true);
    assert!(got["styles"].as_array().unwrap().iter().any(|v| v["name"] == "Pen 5"));
    assert!(s.execute("stylesmanager", &json!({"action": "load", "text": "{\"x\": 1}"})).is_err());
    assert!(s.execute("stylesmanager", &json!({"action": "delete", "name": "grayscale.ctb"})).is_err(), "built-ins stay");
    assert!(s.execute("stylesmanager", &json!({"action": "explode"})).is_err());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = std::env::temp_dir().join(format!("bidcad-pstyle-{}.stb.json", std::process::id()));
        let p = path.to_string_lossy().to_string();
        s.execute("stylesmanager", &json!({"action": "save", "name": "office.stb", "path": p})).unwrap();
        s.execute("stylesmanager", &json!({"action": "load", "path": p, "name": "copy.stb"})).unwrap();
        assert!(s.execute("stylesmanager", &json!({"action": "get", "name": "copy.stb"})).is_ok());
        let _ = std::fs::remove_file(&path);
    }
    // Undo takes a table edit back.
    s.execute("undo", &json!({})).unwrap();
}

// ---------- the Plot Style manager's commands (P6.3) ----------

use bidcad_engine::Input;
use serde_json::Value;

fn sm(s: &mut Session, p: Value) -> Value {
    let mut q = p.clone();
    if q.get("action").is_none() {
        q["action"] = json!("list");
    }
    s.execute("stylesmanager", &q).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn undo_steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

#[test]
fn list_reports_tables_mode_and_layout_assignments_in_stable_shapes() {
    let mut s = Session::new();
    let r = sm(&mut s, json!({}));
    assert_eq!(r["mode"], "colorDependent");
    let first = &r["tables"][0];
    for k in ["name", "description", "kind", "styles", "inDrawing", "builtin", "usedBy"] {
        assert!(first.get(k).is_some(), "table summary has `{k}`: {first}");
    }
    let layout = &r["layouts"][0];
    assert_eq!(
        (layout["name"].as_str(), layout["plotStyleTable"].as_str(), layout["displayPlotStyles"].as_bool()),
        (Some("Layout1"), Some("None"), Some(false))
    );
    let got = sm(&mut s, json!({"action": "get", "name": "monochrome.ctb"}));
    for k in ["name", "description", "kind", "styles", "inDrawing", "builtin", "usedBy"] {
        assert!(got.get(k).is_some(), "get has `{k}`");
    }
    assert_eq!(got["styles"].as_array().unwrap().len(), 255);
    assert_eq!(got["styles"][0]["color"], "#000000");
    assert_eq!(undo_steps(&s), 0, "reading changes nothing");
}

#[test]
fn copy_rename_edit_by_aci_assign_and_delete_are_one_undo_step_each() {
    let mut s = Session::new();
    // Copy a built-in: the extension is added.
    let r = sm(&mut s, json!({"action": "copy", "name": "monochrome.ctb", "to": "office"}));
    assert_eq!((r["name"].as_str(), r["inDrawing"].as_bool(), r["kind"].as_str()), (Some("office.ctb"), Some(true), Some("colorDependent")));
    assert_eq!(undo_steps(&s), 1);
    assert!(s.execute("stylesmanager", &json!({"action": "copy", "name": "monochrome.ctb", "to": "grayscale.ctb"})).is_err(), "names are unique");
    assert!(s.execute("stylesmanager", &json!({"action": "copy", "name": "monochrome.ctb", "to": "x.stb"})).is_err(), "extension matches the kind");
    // Edit colour 1 and colour 5 by ACI in one step.
    let r = sm(
        &mut s,
        json!({"action": "set", "name": "office.ctb", "styles": [
            {"aci": 1, "color": "#ff0000", "lineweight": 0.5, "dither": false, "pen": 4, "virtualPen": 12, "adaptive": false},
            {"aci": 5, "screening": 30, "grayscale": true}
        ], "scaleFactor": 2, "applyFactor": true}),
    );
    assert_eq!(undo_steps(&s), 2);
    let c1 = &r["styles"][0];
    assert_eq!(
        (
            c1["color"].as_str(),
            c1["lineweight"].as_u64(),
            c1["dither"].as_bool(),
            c1["pen"].as_u64(),
            c1["virtualPen"].as_u64(),
            c1["adaptive"].as_bool()
        ),
        (Some("#ff0000"), Some(50), Some(false), Some(4), Some(12), Some(false))
    );
    assert_eq!((r["styles"][4]["screening"].as_u64(), r["styles"][4]["grayscale"].as_bool()), (Some(30), Some(true)));
    assert_eq!((r["scaleFactor"].as_f64(), r["applyFactor"].as_bool()), (Some(2.0), Some(true)));
    // Invalid edits change nothing (all or none).
    for bad in [json!([{"aci": 0}]), json!([{"aci": 256}]), json!([{"aci": 2, "color": "#00ff00"}, {"aci": 3, "pen": 33}]), json!("x"), json!([5])] {
        assert!(s.execute("stylesmanager", &json!({"action": "set", "name": "office.ctb", "styles": bad})).is_err(), "{bad}");
    }
    let c2 = sm(&mut s, json!({"action": "get", "name": "office.ctb"}))["styles"][1].clone();
    assert_eq!(c2["color"], "#000000", "the failed batch left colour 2 alone");
    assert_eq!(undo_steps(&s), 2);
    // Assign to the layout; the warning-free case.
    let r = sm(&mut s, json!({"action": "assign", "name": "office.ctb", "layout": "Layout1"}));
    assert_eq!((r["layout"].as_str(), r["plotStyleTable"].as_str()), (Some("Layout1"), Some("office.ctb")));
    assert!(r["warnings"].as_array().unwrap().is_empty());
    assert_eq!(undo_steps(&s), 3);
    sm(&mut s, json!({"action": "assign", "name": "office.ctb", "layout": "Layout1"}));
    assert_eq!(undo_steps(&s), 3, "assigning the same table again is no change");
    assert!(s.execute("stylesmanager", &json!({"action": "assign", "name": "nope.ctb"})).is_err());
    assert!(s.execute("stylesmanager", &json!({"action": "assign", "name": "office.ctb", "layout": "Model"})).is_err());
    // Rename carries the layout assignment along.
    let r = sm(&mut s, json!({"action": "rename", "name": "office.ctb", "to": "studio"}));
    assert_eq!((r["name"].as_str(), r["from"].as_str()), (Some("studio.ctb"), Some("office.ctb")));
    assert_eq!(r["layouts"], json!(["Layout1"]));
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.plot_style_table, "studio.ctb");
    assert!(s.execute("stylesmanager", &json!({"action": "rename", "name": "grayscale.ctb", "to": "g"})).is_err(), "built-ins can't be renamed");
    // Delete reports the layouts still naming it.
    let r = sm(&mut s, json!({"action": "delete", "name": "studio.ctb"}));
    assert_eq!(r["usedBy"], json!(["Layout1"]));
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1);
    // Each change undoes on its own.
    s.undo().unwrap();
    assert!(sm(&mut s, json!({"action": "get", "name": "studio.ctb"}))["inDrawing"].as_bool().unwrap());
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.plot_style_table, "office.ctb");
}

#[test]
fn named_tables_rename_styles_and_mode_mismatches_warn() {
    let mut s = Session::new();
    sm(&mut s, json!({"action": "new", "name": "pens.stb"}));
    sm(&mut s, json!({"action": "set", "name": "pens.stb", "style": {"name": "Pen 1", "color": "#0000ff"}}));
    let r = sm(&mut s, json!({"action": "set", "name": "pens.stb", "renameStyle": {"from": "Pen 1", "to": "Blue"}}));
    assert!(r["styles"].as_array().unwrap().iter().any(|v| v["name"] == "Blue" && v["color"] == "#0000ff"));
    assert!(s.execute("stylesmanager", &json!({"action": "set", "name": "pens.stb", "renameStyle": {"from": "Normal", "to": "X"}})).is_err());
    assert!(s.execute("stylesmanager", &json!({"action": "set", "name": "pens.stb", "style": {"aci": 3}})).is_err(), "named tables pick by name");
    // A named table in a colour-dependent drawing: allowed, with a warning.
    let r = sm(&mut s, json!({"action": "assign", "name": "pens.stb"}));
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1, "{r}");
    let r = s.execute("plotstyle", &json!({"name": "Blue"})).unwrap();
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1);
    // Switch the drawing to named plot styles.
    let r = sm(&mut s, json!({"action": "mode", "mode": "named"}));
    assert_eq!((r["mode"].as_str(), r["changed"].as_bool()), (Some("named"), Some(true)));
    assert_eq!(s.doc().unwrap().header.i64("PSTYLEMODE", 1), 0);
    assert_eq!(sm(&mut s, json!({"action": "mode"}))["mode"], "named");
    assert!(sm(&mut s, json!({"action": "assign", "name": "pens.stb"}))["warnings"].as_array().unwrap().is_empty());
    assert!(s.execute("plotstyle", &json!({"name": "Blue"})).unwrap()["warnings"].as_array().unwrap().is_empty());
    assert!(s.execute("stylesmanager", &json!({"action": "mode", "mode": "both"})).is_err());
    let r = sm(&mut s, json!({"action": "mode", "mode": "colorDependent"}));
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1, "Layout1 plots with a named table");
}

#[test]
fn tables_save_and_load_in_the_compressed_and_text_forms() {
    let mut s = Session::new();
    sm(&mut s, json!({"action": "copy", "name": "grayscale.ctb", "to": "shop.ctb"}));
    sm(&mut s, json!({"action": "set", "name": "shop.ctb", "style": {"aci": 2, "lineweight": 0.7, "linetype": "HIDDEN"}}));
    let r = sm(&mut s, json!({"action": "save", "name": "shop.ctb", "format": "binary"}));
    assert_eq!(r["format"], "binary");
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1, "HIDDEN is not one of the format's linetypes");
    let data = r["data"].as_str().unwrap().to_string();
    let text = sm(&mut s, json!({"action": "save", "name": "shop.ctb", "format": "text"}))["text"].as_str().unwrap().to_string();
    assert!(text.contains("aci_table_available=TRUE"));
    let loaded = sm(&mut s, json!({"action": "load", "data": data, "name": "again.ctb"}));
    assert_eq!((loaded["name"].as_str(), loaded["format"].as_str(), loaded["inDrawing"].as_bool()), (Some("again.ctb"), Some("binary"), Some(true)));
    let again = sm(&mut s, json!({"action": "get", "name": "again.ctb"}));
    assert_eq!(again["styles"][1]["lineweight"], 70);
    assert!(again["styles"][1]["grayscale"].as_bool().unwrap());
    let from_text = sm(&mut s, json!({"action": "load", "text": text, "name": "plain"}));
    assert_eq!((from_text["name"].as_str(), from_text["format"].as_str()), (Some("plain.ctb"), Some("text")));
    // Garbage is refused with a message, never an internal error.
    for bad in [json!({"data": "!!!"}), json!({"data": "AAAA"}), json!({"text": "plot_style{\n"}), json!({})] {
        let mut p = bad.clone();
        p["action"] = json!("load");
        let r = s.execute("stylesmanager", &p);
        assert!(matches!(r, Err(bidcad_engine::EngineError::BadParams { .. })), "{bad}: {r:?}");
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = std::env::temp_dir().join(format!("bidcad-pstyle-{}.ctb", std::process::id()));
        let p = path.to_string_lossy().to_string();
        let r = sm(&mut s, json!({"action": "save", "name": "shop.ctb", "path": p}));
        assert_eq!(r["format"], "binary", "a .ctb path saves the compressed form");
        assert!(std::fs::read(&path).unwrap().starts_with(b"PIAFILEVERSION_"));
        let r = sm(&mut s, json!({"action": "load", "path": p}));
        assert_eq!(r["name"].as_str().unwrap(), path.file_name().unwrap().to_string_lossy());
        let _ = std::fs::remove_file(&path);
    }
}

#[test]
fn typed_plotstyle_and_stylesmanager_prompt_for_their_options() {
    let mut s = Session::new();
    s.start("-plotstyle").unwrap();
    assert!(s.prompt_text().contains("[?/Current]"), "{}", s.prompt_text());
    s.input(Input::Keyword("?".into())).unwrap();
    assert!(s.log.iter().any(|l| l.contains("Plot styles: ByLayer, ByBlock")));
    s.input(Input::Keyword("Current".into())).unwrap();
    assert!(s.prompt_text().contains("Set current plot style"));
    s.input(Input::Text("Thick".into())).unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().header.str("CPLOTSTYLE", ""), "Thick");
    assert!(s.log.iter().any(|l| l.starts_with("Warning:")), "named style in a colour-dependent drawing");

    s.start("-stylesmanager").unwrap();
    assert!(s.prompt_text().contains("[?/Assign/Mode]"), "{}", s.prompt_text());
    s.input(Input::Keyword("Assign".into())).unwrap();
    assert!(s.prompt_text().contains("<None>"), "{}", s.prompt_text());
    assert!(s.input(Input::Text("nope.ctb".into())).is_err() || s.running.is_some(), "an unknown table re-prompts");
    assert!(s.running.is_some());
    s.input(Input::Text("monochrome.ctb".into())).unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.plot_style_table, "monochrome.ctb");
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.plot_style_table, "");
    s.start("-stylesmanager").unwrap();
    s.input(Input::Keyword("Mode".into())).unwrap();
    s.input(Input::Keyword("Named".into())).unwrap();
    assert_eq!(s.doc().unwrap().header.i64("PSTYLEMODE", 1), 0);
    s.start("-stylesmanager").unwrap();
    s.cancel();
    assert!(s.running.is_none());
}

#[test]
fn plot_preview_applies_the_plot_style_table() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [100, 0], [100, 60]]})).unwrap();
    let h = s.doc().unwrap().model.last().unwrap().handle.hex();
    s.execute("properties.set", &json!({"handles": [h], "color": 1})).unwrap();
    let preview = |s: &mut Session, p: Value| s.execute("preview", &p).unwrap()["data"].as_str().unwrap().to_string();
    let plain = preview(&mut s, json!({"width": 300}));
    let mono = preview(&mut s, json!({"width": 300, "plotStyleTable": "monochrome.ctb"}));
    assert_ne!(plain, mono, "the table changes the preview");
    assert_eq!(plain, preview(&mut s, json!({"width": 300, "plotStyleTable": "None"})));
    // Upside-down turns the preview too.
    assert_ne!(plain, preview(&mut s, json!({"width": 300, "upsideDown": true})));
    assert_eq!(plain, preview(&mut s, json!({"width": 300, "upsideDown": false})));
}

#[test]
fn every_table_edit_marks_the_drawing_modified_and_is_undoable() {
    let mut s = Session::new();
    let edits = [
        json!({"action": "new", "name": "a.ctb"}),
        json!({"action": "set", "name": "a.ctb", "style": {"aci": 1, "color": "#123456"}}),
        json!({"action": "copy", "name": "a.ctb", "to": "b.ctb"}),
        json!({"action": "rename", "name": "b.ctb", "to": "c.ctb"}),
        json!({"action": "assign", "name": "c.ctb"}),
        json!({"action": "load", "text": bidcad_doc::PlotStyleTable::builtin("default.stb").unwrap().to_file_text(), "name": "d.stb"}),
        json!({"action": "mode", "mode": "named"}),
        json!({"action": "delete", "name": "a.ctb"}),
    ];
    assert!(!s.state().unwrap().is_dirty(), "a new drawing starts unmodified");
    for (i, p) in edits.iter().enumerate() {
        let before = s.state().unwrap().revision;
        s.execute("stylesmanager", p).unwrap_or_else(|e| panic!("{p}: {e}"));
        let st = s.state().unwrap();
        assert!(st.is_dirty(), "{p} marks the drawing modified");
        assert!(st.revision > before, "{p} bumps the revision (the UI redraws)");
        assert_eq!(st.undo.len(), i + 1, "{p} is one undo step");
        assert_eq!(st.undo.last().map(|u| u.label.as_str()), Some("Plot Style Manager..."));
    }
    // Undoing all of them gives the drawing back unmodified.
    for _ in 0..edits.len() {
        s.undo().unwrap();
    }
    assert!(!s.state().unwrap().is_dirty());
}
