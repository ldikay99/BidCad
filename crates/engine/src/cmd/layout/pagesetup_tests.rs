use serde_json::json;

use crate::{Input, Session};

fn steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

#[test]
fn named_setups_save_list_rename_delete_each_one_undo_step() {
    let mut s = Session::new();
    s.execute("pagesetup", &json!({"layout": "Layout1", "paper": "A3", "landscape": true})).unwrap();
    let n0 = steps(&s);
    let r = s.execute("pagesetup", &json!({"action": "save", "name": " A3 check ", "layout": "Layout1"})).unwrap();
    assert_eq!((r["name"].as_str(), r["model"].as_bool()), (Some("A3 check"), Some(false)));
    assert_eq!(r["page"]["name"], "A3 check");
    assert!(r["papers"].is_array() && r["plotStyleTables"].is_array(), "choices come with every answer");
    assert_eq!(steps(&s), n0 + 1);
    // Saved from model space: a model space setup.
    s.execute("pagesetup", &json!({"action": "save", "name": "Model A4", "layout": "Model"})).unwrap();
    let list = s.execute("pagesetup", &json!({"action": "list"})).unwrap();
    let named = list["named"].as_array().unwrap();
    assert_eq!(named.len(), 2);
    assert_eq!((named[1]["name"].as_str(), named[1]["model"].as_bool()), (Some("Model A4"), Some(true)));
    assert_eq!(list["current"], "Model");
    assert_eq!(list["layouts"].as_array().unwrap().len(), 2);
    assert_eq!(list["model"]["plotArea"], "extents");
    assert!(list["devices"].is_array() && list["plotStyleMode"].is_string());
    // A listing records no undo step.
    assert_eq!(steps(&s), n0 + 2);
    // Duplicates need `replace`; bad names are refused.
    assert!(s.execute("pagesetup", &json!({"action": "save", "name": "a3 CHECK"})).is_err());
    s.execute("pagesetup", &json!({"action": "save", "name": "a3 CHECK", "layout": "Layout1", "replace": true})).unwrap();
    for bad in [
        json!({"action": "save"}),
        json!({"action": "save", "name": ""}),
        json!({"action": "save", "name": "a/b"}),
        json!({"action": "save", "name": 5}),
    ] {
        assert!(s.execute("pagesetup", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.doc().unwrap().page_setups.len(), 2);
    // Rename: layouts the setup was applied to follow the name.
    s.execute("pagesetup", &json!({"action": "apply", "name": "a3 check", "layout": "Layout1"})).unwrap();
    s.execute("pagesetup", &json!({"action": "rename", "name": "A3 CHECK", "to": "A3 final"})).unwrap();
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.name, "A3 final");
    assert!(s.execute("pagesetup", &json!({"action": "rename", "name": "A3 final", "to": "Model A4"})).is_err(), "taken");
    assert!(s.execute("pagesetup", &json!({"action": "rename", "name": "nope", "to": "x"})).is_err());
    // Delete: the layout keeps its settings and forgets the name.
    let before = steps(&s);
    let r = s.execute("pagesetup", &json!({"action": "delete", "name": "a3 final"})).unwrap();
    assert_eq!(r["deleted"], json!(["A3 final"]));
    assert_eq!(steps(&s), before + 1);
    let page = &s.doc().unwrap().layout("Layout1").unwrap().page;
    assert!(page.name.is_empty() && page.width_mm == 297.0);
    assert!(s.execute("pagesetup", &json!({"action": "delete", "name": "a3 final"})).is_err());
    assert!(s.execute("pagesetup", &json!({"action": "nonsense"})).is_err());
    // Undo walks back one action at a time.
    s.undo().unwrap();
    assert!(s.doc().unwrap().page_setup("A3 final").is_some());
    s.undo().unwrap();
    assert!(s.doc().unwrap().page_setup("A3 check").is_some());
}

#[test]
fn apply_copies_the_settings_to_a_layout_or_model_space() {
    let mut s = Session::new();
    s.execute("pagesetup", &json!({"layout": "Layout1", "paper": "A3", "plotStyleTable": "monochrome.ctb", "upsideDown": true})).unwrap();
    s.execute("pagesetup", &json!({"action": "save", "name": "Mono A3", "layout": "Layout1"})).unwrap();
    let r = s.execute("pagesetup", &json!({"action": "apply", "name": "mono a3", "layout": "Layout2"})).unwrap();
    assert_eq!((r["layout"].as_str(), r["page"]["name"].as_str()), (Some("Layout2"), Some("Mono A3")));
    let p2 = s.doc().unwrap().layout("Layout2").unwrap().page.clone();
    assert!(p2.width_mm == 297.0 && p2.plot_style_table == "monochrome.ctb" && p2.upside_down && p2.name == "Mono A3");
    // One undo step puts the old page setup back.
    s.undo().unwrap();
    assert!(s.doc().unwrap().layout("Layout2").unwrap().page.name.is_empty());
    s.redo().unwrap();
    // Applying it again changes nothing: no step.
    let n = steps(&s);
    s.execute("pagesetup", &json!({"action": "apply", "name": "Mono A3", "layout": "Layout2"})).unwrap();
    assert_eq!(steps(&s), n);
    // Editing the layout directly forgets the name; sending the same values keeps it.
    s.execute("pagesetup", &json!({"layout": "Layout2", "upsideDown": true})).unwrap();
    assert_eq!(s.doc().unwrap().layout("Layout2").unwrap().page.name, "Mono A3");
    s.execute("pagesetup", &json!({"layout": "Layout2", "upsideDown": false})).unwrap();
    assert!(s.doc().unwrap().layout("Layout2").unwrap().page.name.is_empty());
    // Layout setups do not apply to model space, nor model ones to layouts.
    assert!(s.execute("pagesetup", &json!({"action": "apply", "name": "Mono A3", "layout": "Model"})).is_err());
    s.execute("pagesetup", &json!({"layout": "Model", "paper": "A2", "scaleToFit": false, "scale": "1:100"})).unwrap();
    s.execute("pagesetup", &json!({"action": "save", "name": "Big model", "layout": "model"})).unwrap();
    assert!(s.execute("pagesetup", &json!({"action": "apply", "name": "Big model", "layout": "Layout1"})).is_err());
    s.execute("pagesetup", &json!({"layout": "Model", "paper": "A4"})).unwrap();
    s.execute("pagesetup", &json!({"action": "apply", "name": "Big model"})).unwrap();
    let m = s.doc().unwrap().model_page.clone().unwrap();
    assert_eq!((m.width_mm, m.scale_to_fit, m.scale, m.name.as_str()), (420.0, false, 0.01, "Big model"));
    assert!(s.execute("pagesetup", &json!({"action": "apply", "name": "missing"})).is_err());
    assert!(s.execute("pagesetup", &json!({"action": "apply"})).is_err());
}

#[test]
fn model_page_set_and_report() {
    let mut s = Session::new();
    // Nothing stored yet: the report shows the default, and asking stores nothing.
    let r = s.execute("pagesetup", &json!({"layout": "Model"})).unwrap();
    assert_eq!((r["layout"].as_str(), r["page"]["scaleToFit"].as_bool()), (Some("Model"), Some(true)));
    assert!(s.doc().unwrap().model_page.is_none());
    // The Model tab with no layout and no settings: every page setup.
    assert!(s.execute("pagesetup", &json!({})).unwrap()["named"].is_array());
    let n = steps(&s);
    s.execute("pagesetup", &json!({"layout": "MODEL", "paper": "A3", "landscape": false, "plotArea": "limits", "center": false})).unwrap();
    assert_eq!(steps(&s), n + 1);
    let m = s.doc().unwrap().model_page.clone().unwrap();
    assert!(m.width_mm == 297.0 && !m.landscape && m.plot_area == "limits" && !m.center);
    // Model space has no "layout" plot area.
    assert!(s.execute("pagesetup", &json!({"layout": "Model", "plotArea": "layout"})).is_err());
    assert_eq!(s.doc().unwrap().model_page.as_ref().unwrap().plot_area, "limits");
    s.undo().unwrap();
    assert!(s.doc().unwrap().model_page.is_none());
}

#[test]
fn dash_pagesetup_prompts_edit_save_apply() {
    let mut s = Session::new();
    s.start("-pagesetup").unwrap();
    assert!(s.prompt_text().contains("Enter an option or [Edit/Save/Apply/Rename/Delete/?] <Edit>"), "{}", s.prompt_text());
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("Enter an output device name"), "{}", s.prompt_text());
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("Enter paper size"), "{}", s.prompt_text());
    let _ = s.input(Input::Text("Z99".into()));
    assert!(s.running.is_some(), "a wrong paper re-prompts");
    s.input(Input::Text("A3".into())).unwrap();
    s.input(Input::Keyword("Portrait".into())).unwrap();
    assert!(s.prompt_text().contains("Plot upside down? [Yes/No] <No>"), "{}", s.prompt_text());
    s.input(Input::Keyword("Yes".into())).unwrap();
    assert!(s.prompt_text().contains("[Display/Extents/Limits/Window]"), "model space: {}", s.prompt_text());
    s.input(Input::Keyword("Window".into())).unwrap();
    s.input(Input::Point(bidcad_geom::Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(bidcad_geom::Vec2::new(100.0, 50.0))).unwrap();
    assert!(s.prompt_text().contains("Enter plot scale"), "{}", s.prompt_text());
    let _ = s.input(Input::Text("bad".into()));
    assert!(s.prompt_text().contains("Enter plot scale"), "a bad scale re-prompts");
    s.input(Input::Text("1:50".into())).unwrap();
    s.input(Input::Keyword("No".into())).unwrap();
    s.input(Input::Text(".".into())).unwrap();
    assert!(s.prompt_text().contains("Plot with lineweights?"), "{}", s.prompt_text());
    let n = steps(&s);
    s.input(Input::Keyword("No".into())).unwrap();
    assert!(s.running.is_none());
    assert_eq!(steps(&s), n + 1, "one undo step");
    let m = s.doc().unwrap().model_page.clone().unwrap();
    assert!(m.width_mm == 297.0 && !m.landscape && m.upside_down && !m.center && !m.lineweights && !m.scale_to_fit);
    assert_eq!((m.plot_area.as_str(), m.window, m.scale), ("window", Some([0.0, 0.0, 100.0, 50.0]), 0.02));
    // Save and apply by name from the command line.
    s.cmdline("-pagesetup save Plan").unwrap();
    assert!(s.doc().unwrap().page_setup("Plan").is_some_and(|p| p.model));
    s.cmdline("-pagesetup").unwrap();
    s.cmdline("rename").unwrap();
    s.cmdline("plan").unwrap();
    s.cmdline("Plan2").unwrap();
    assert!(s.doc().unwrap().page_setup("Plan2").is_some());
    s.execute("pagesetup", &json!({"layout": "Model", "paper": "A4"})).unwrap();
    s.cmdline("-pagesetup apply Plan2").unwrap();
    assert_eq!(s.doc().unwrap().model_page.as_ref().unwrap().width_mm, 297.0);
    s.cmdline("-pagesetup delete Plan2").unwrap();
    assert!(s.doc().unwrap().page_setups.is_empty());
    // ? lists; Esc leaves everything alone.
    s.cmdline("-pagesetup ?").unwrap();
    assert!(s.running.is_none());
    s.start("-pagesetup").unwrap();
    s.input(Input::Enter).unwrap();
    s.input(Input::Enter).unwrap();
    s.input(Input::Text("A2".into())).unwrap();
    s.input(Input::Cancel).unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().model_page.as_ref().unwrap().width_mm, 297.0);
}

#[test]
fn dash_pagesetup_in_a_layout_offers_the_layout_area() {
    let mut s = Session::new();
    s.execute("layout.set", &json!({"name": "Layout1"})).unwrap();
    s.start("-pagesetup").unwrap();
    for _ in 0..5 {
        s.input(Input::Enter).unwrap();
    }
    assert!(s.prompt_text().contains("[Layout/Display/Extents/Limits/Window] <Layout>"), "{}", s.prompt_text());
    s.input(Input::Keyword("Extents".into())).unwrap();
    for _ in 0..4 {
        s.input(Input::Enter).unwrap();
    }
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.plot_area, "extents");
}

#[test]
fn hostile_pagesetup_params_never_crash() {
    let mut s = Session::new();
    for p in [
        json!({"action": 5}),
        json!({"action": "save", "name": "x".repeat(10_000)}),
        json!({"action": "delete", "names": "x"}),
        json!({"action": "delete", "names": [1, 2]}),
        json!({"action": "delete", "names": []}),
        json!({"action": "import"}),
        json!({"action": "import", "data": "%%%"}),
        json!({"action": "rename", "name": "a"}),
        json!({"action": "apply", "name": "a", "layout": "nope"}),
        json!({"layout": "Model", "window": [[0, 0], [1e308, 1]]}),
        json!({"layout": "Model", "scale": "0:0"}),
    ] {
        let r = s.execute("pagesetup", &p);
        assert!(!matches!(r, Err(crate::EngineError::Internal(..))), "{p}: {r:?}");
    }
    assert!(s.doc().unwrap().page_setups.is_empty() && s.doc().unwrap().model_page.is_none());
}
