//! W8: engine gaps found by the dialogs and the print work. The command-line forms of the commands
//! the workbench answers with a dialog when typed alone (-VIEW with its window pick, -EXPORT), the
//! QuickCalc menu leaf, PARAMETERS deleting several names at once in one undo step, -XREF Reload of
//! relative paths in a drawing without a file, CECOLOR_RGB checked before new objects take it, and
//! NEW's paper on the model page as well as the layouts.

use std::sync::Arc;

use bidcad_engine::cmd::file::{IoHooks, set_io};
use bidcad_engine::cmd::find_command;
use bidcad_engine::doc::color::{Color, Rgb};
use bidcad_engine::doc::geom::Vec3;
use bidcad_engine::doc::{Drawing, Entity, EntityKind, Line, XrefStatus};
use bidcad_engine::{EngineError, Input, Session};
use bidcad_geom::Vec2;
use serde_json::{Value, json};

// ---------------- 1. -VIEW and the other command-line forms ----------------

#[test]
fn dash_view_is_the_command_line_form_of_view() {
    let spec = find_command("-view").expect("-view is registered");
    assert!(spec.interactive.is_some(), "-view prompts");
    assert!(spec.menu.is_empty(), "-view is typed, not a menu item");
    assert!(find_command("view").is_some_and(|c| c.interactive.is_some()), "VIEW keeps its prompts for hosts without the dialog");

    let mut s = Session::new();
    s.start("-view").unwrap();
    let p = s.prompt_text();
    assert!(p.contains("Enter an option") && p.contains("Save") && p.contains("Window"), "{p}");
    s.cancel();
    assert!(s.running.is_none());

    // Typed on one line it saves the view on screen.
    s.cmdline("-view s Front").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert!(s.doc().unwrap().views.iter().any(|v| v.name == "Front"), "{:?}", s.log);

    // Its JSON form is VIEW's.
    let r = s.execute("-view", &json!({ "option": "list" })).unwrap();
    assert_eq!(r["views"].as_array().map(Vec::len), Some(1), "{r}");
}

#[test]
fn dash_view_window_picks_a_rectangle_and_saves_it() {
    let mut s = Session::new();
    s.start("-view").unwrap();
    s.input(Input::Keyword("Window".into())).unwrap();
    assert!(s.prompt_text().contains("Enter view name to save"), "{}", s.prompt_text());
    s.input(Input::Text("Detail".into())).unwrap();
    assert!(s.prompt_text().contains("Specify first corner"), "{}", s.prompt_text());
    s.input(Input::Point(Vec2::new(10.0, 20.0))).unwrap();
    let p = s.current_prompt().expect("asks for the opposite corner");
    assert!(p.message.contains("Specify opposite corner"), "{}", p.message);
    // A window's corner: ortho and polar never bend the rectangle.
    assert!(p.corner, "the opposite corner is a window corner");
    assert!(!s.preview(Vec2::new(40.0, 30.0)).is_empty(), "the window is shown while picking");
    s.input(Input::Point(Vec2::new(40.0, 30.0))).unwrap();
    assert!(s.running.is_none());
    let v = s.doc().unwrap().views.iter().find(|v| v.name == "Detail").cloned().expect("saved");
    assert!((v.center.x - 25.0).abs() < 1e-9 && (v.center.y - 25.0).abs() < 1e-9, "{:?}", v.center);
    assert!((v.width - 30.0).abs() < 1e-9 && (v.height - 10.0).abs() < 1e-9, "{} x {}", v.width, v.height);
    // One undo step for the saved view.
    s.undo().unwrap();
    assert!(s.doc().unwrap().views.is_empty());

    // Typed on one line, with the corners.
    s.cmdline("-view w North 0,0 100,50").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    let v = s.doc().unwrap().views.iter().find(|v| v.name == "North").cloned().expect("saved");
    assert!((v.width - 100.0).abs() < 1e-9 && (v.height - 50.0).abs() < 1e-9);
}

#[test]
fn dash_export_prompts_like_export() {
    let spec = find_command("-export").expect("-export is registered");
    assert!(spec.interactive.is_some() && spec.menu.is_empty());
    let mut s = Session::new();
    s.start("-export").unwrap();
    assert!(s.prompt_text().contains("Export as which format?"), "{}", s.prompt_text());
    s.cancel();
    assert!(s.running.is_none());
}

/// The commands the workbench opens a dialog for when typed alone at `Command:` (its `TYPED_KINDS`),
/// and where their prompts are reached instead.
#[test]
fn every_typed_dialog_command_keeps_a_command_line_form() {
    for (id, prompts) in [
        ("view", "-view"),
        ("export", "-export"),
        ("vports", "-vports"),
        ("pagesetup", "-pagesetup"),
        ("plotstyle", "-plotstyle"),
        ("stylesmanager", "-stylesmanager"),
        ("xref", "-xref"),
        // XATTACH's file prompt is -XREF's Attach option.
        ("xattach", "-xref"),
    ] {
        assert!(find_command(id).is_some(), "{id}");
        let c = find_command(prompts).unwrap_or_else(|| panic!("{prompts} is registered"));
        assert!(c.interactive.is_some(), "{prompts} prompts");
    }
    let mut s = Session::new();
    s.start("-xref").unwrap();
    s.input(Input::Keyword("Attach".into())).unwrap();
    assert!(s.prompt_text().contains("Enter name of file to attach"), "{}", s.prompt_text());
    s.cancel();
}

// ---------------- 2. QuickCalc's menu leaf ----------------

#[test]
fn quickcalc_menu_leaf_is_its_name() {
    let cal = find_command("cal").unwrap();
    assert_eq!(cal.label, "QuickCalc");
    assert_eq!(cal.menu, &["Tools", "Inquiry", "QuickCalc"]);
}

// ---------------- 3. PARAMETERS deletes several names ----------------

fn parameters(s: &Session) -> Vec<String> {
    s.doc().unwrap().parametric.parameters.iter().map(|p| p.name.clone()).collect()
}

fn with_parameters() -> Session {
    let mut s = Session::new();
    for (name, expr) in [("a", "10"), ("b", "a*2"), ("c", "b+1"), ("d", "5")] {
        s.execute("parameters", &json!({ "name": name, "expr": expr })).unwrap();
    }
    assert_eq!(parameters(&s), ["a", "b", "c", "d"]);
    s
}

#[test]
fn parameters_deletes_dependent_names_together_in_one_undo_step() {
    let mut s = with_parameters();
    let undo_before = s.state().unwrap().undo.len();
    // `a` is listed first although `b` uses it: the whole set goes at once.
    let r = s.execute("parameters", &json!({ "delete": ["a", "b", "c"] })).unwrap();
    assert_eq!(parameters(&s), ["d"], "{r}");
    assert_eq!(r["deleted"], json!(["a", "b", "c"]), "{r}");
    assert_eq!(s.state().unwrap().undo.len(), undo_before + 1, "one undo step");
    s.undo().unwrap();
    assert_eq!(parameters(&s), ["a", "b", "c", "d"]);
    // The single-name form still works, and so does a comma-separated list.
    s.execute("parameters", &json!({ "delete": "d" })).unwrap();
    assert_eq!(parameters(&s), ["a", "b", "c"]);
    s.execute("parameters", &json!({ "delete": "c, b" })).unwrap();
    assert_eq!(parameters(&s), ["a"]);
}

#[test]
fn parameters_says_which_name_blocks_which_and_deletes_nothing() {
    let mut s = with_parameters();
    let before = s.doc().unwrap().clone();
    let e = s.execute("parameters", &json!({ "delete": ["a"] })).unwrap_err().to_string();
    assert!(e.contains("`a` is used by `b`"), "{e}");
    let e = s.execute("parameters", &json!({ "delete": ["a", "b"] })).unwrap_err().to_string();
    assert!(e.contains("`b` is used by `c`"), "{e}");
    assert!(!e.contains("`a` is used"), "a is only used by names deleted with it: {e}");
    let e = s.execute("parameters", &json!({ "delete": ["a", "zz"] })).unwrap_err().to_string();
    assert!(e.contains("no parameter `zz`"), "{e}");
    assert_eq!(*s.doc().unwrap(), before, "a refused delete changes nothing");
}

#[test]
fn parameters_delete_refuses_dimensional_names_and_hostile_lists() {
    let mut s = with_parameters();
    let line = s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let h = line["handle"].as_str().or_else(|| line["handles"][0].as_str()).unwrap().to_string();
    s.execute("dimconstraint", &json!({ "type": "horizontal", "h1": h, "expr": "c" })).unwrap();
    let name = s.doc().unwrap().constraints.iter().find(|c| c.kind.is_dimensional()).map(|c| c.name.clone()).unwrap();
    let before = s.doc().unwrap().clone();
    let e = s.execute("parameters", &json!({ "delete": [name.as_str()] })).unwrap_err().to_string();
    assert!(e.contains("dimensional constraint"), "{e}");
    // A user parameter a constraint's expression uses is blocked by that constraint.
    let e = s.execute("parameters", &json!({ "delete": ["c"] })).unwrap_err().to_string();
    assert!(e.contains(&format!("`c` is used by `{name}`")), "{e}");
    let many: Vec<Value> = (0..100_000).map(|i| json!(format!("p{i}"))).collect();
    for p in [json!({ "delete": [] }), json!({ "delete": [1, null] }), json!({ "delete": "" }), json!({ "delete": 5 }), json!({ "delete": many })] {
        let r = s.execute("parameters", &p);
        assert!(matches!(r, Err(EngineError::BadParams { .. } | EngineError::Other(_))), "{p}: {r:?}");
    }
    assert_eq!(*s.doc().unwrap(), before);
}

// ---------------- 4. relative xref paths in a drawing without a file ----------------

fn hooks() {
    set_io(IoHooks {
        read: |b, name| bidcad_io::read(b, name).map_err(|e| e.to_string().into()),
        write: |d, name| bidcad_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
}

fn drawing_with_lines(n: usize) -> Vec<u8> {
    let mut d = Drawing::new_metric();
    for i in 0..n {
        let h = d.new_handle();
        let y = i as f64;
        d.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::new(0.0, y, 0.0), b: Vec3::new(1.0, y, 0.0) })));
    }
    bidcad_io::write(&d, "x.dxf").unwrap()
}

fn xref_objects(s: &Session, name: &str) -> usize {
    s.doc().unwrap().block(name).map_or(0, |b| b.entities.len())
}

#[test]
fn reload_finds_relative_xrefs_of_a_drawing_without_a_file() {
    hooks();
    let mut s = Session::new();
    assert!(s.state().unwrap().path.is_none(), "an unsaved drawing");
    s.vfs.put("parts/a.dxf", drawing_with_lines(1)).unwrap();
    s.vfs.put("parts/b.dxf", drawing_with_lines(1)).unwrap();
    s.execute("xattach", &json!({ "path": "parts/a.dxf" })).unwrap();
    s.execute("xattach", &json!({ "path": "./parts\\b.dxf" })).unwrap();
    assert_eq!(xref_objects(&s, "a"), 1);
    // The files change; Reload reads them again from where they were attached.
    s.vfs.put("parts/a.dxf", drawing_with_lines(3)).unwrap();
    s.vfs.put("parts/b.dxf", drawing_with_lines(2)).unwrap();
    let r = s.execute("-xref", &json!({ "option": "reload" })).unwrap();
    for x in r["xrefs"].as_array().unwrap() {
        assert_eq!(x["status"], "Loaded", "{r} {:?}", s.log);
    }
    assert_eq!(xref_objects(&s, "a"), 3);
    assert_eq!(xref_objects(&s, "b"), 2);
    assert_eq!(s.doc().unwrap().block("a").unwrap().xref_status, XrefStatus::Loaded);
    // Typed, the same.
    s.vfs.put("parts/a.dxf", drawing_with_lines(4)).unwrap();
    s.cmdline("-xref r a").unwrap();
    assert_eq!(xref_objects(&s, "a"), 4, "{:?}", s.log);
    // The palette's list finds the file too.
    let list = s.execute("xref", &json!({})).unwrap();
    assert!(list["xrefs"].as_array().unwrap().iter().all(|x| x["foundAt"].is_string()), "{list}");
}

#[test]
fn reload_of_an_unsaved_drawing_never_climbs_above_the_root() {
    hooks();
    let mut s = Session::new();
    s.vfs.put("lib/a.dxf", drawing_with_lines(1)).unwrap();
    s.execute("xattach", &json!({ "path": "lib/a.dxf" })).unwrap();
    // A stored path that climbs above where the drawing's files are is not followed.
    let d = s.doc_mut().unwrap();
    let b = d.blocks.get_mut("a").unwrap();
    Arc::make_mut(b).xref_path = Some("../lib/a.dxf".into());
    let r = s.execute("-xref", &json!({ "option": "reload" })).unwrap();
    assert_ne!(r["xrefs"][0]["status"], "Loaded", "{r}");
    assert_eq!(xref_objects(&s, "a"), 0);
}

// ---------------- 5. CECOLOR_RGB is checked before new objects take it ----------------

fn last_color(s: &Session) -> Color {
    s.doc().unwrap().model.last().unwrap().common.color
}

#[test]
fn new_objects_ignore_an_out_of_range_true_colour() {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "CECOLOR", "value": 3 })).unwrap();
    for bad in [0x100_0000_i64, -1, i64::MAX, i64::MIN] {
        s.doc_mut().unwrap().header.set_i64("CECOLOR_RGB", bad);
        s.execute("line", &json!({ "points": [[0, 0], [1, 1]] })).unwrap();
        assert_eq!(last_color(&s), Color::from_aci(3), "CECOLOR_RGB {bad:#x}: CECOLOR applies");
        // GETVAR and PROPERTIES agree: there is no true colour.
        assert_eq!(s.execute("getvar", &json!({ "name": "CECOLOR_RGB" })).unwrap()["value"], Value::Null);
        // COLOR's prompt offers CECOLOR, not a colour made of the stray bits.
        s.start("color").unwrap();
        let p = s.prompt_text();
        assert!(p.contains("<3>"), "{p}");
        s.cancel();
    }
    s.doc_mut().unwrap().header.set_i64("CECOLOR_RGB", 0x12_3456);
    s.execute("line", &json!({ "points": [[0, 0], [1, 1]] })).unwrap();
    assert_eq!(last_color(&s), Color::True(Rgb::from_u32(0x12_3456)));
}

// ---------------- 6. NEW's paper and the page setups ----------------

#[test]
fn new_paper_applies_to_the_model_page_and_every_layout() {
    let mut s = Session::new();
    let r = s.execute("new", &json!({ "units": "metric", "paper": "A3", "landscape": false })).unwrap();
    let i = r["index"].as_u64().unwrap() as usize;
    s.execute("line", &json!({ "points": [[0, 0], [100, 50]] })).unwrap();
    let d = s.docs[i].doc.clone();
    // The model page: A3 portrait, otherwise the default model page (extents, fitted, centred).
    let model = d.model_page_or_default();
    let default = d.default_model_page();
    assert!(model.paper.contains("A3"), "{model:?}");
    assert!(!model.landscape);
    assert!((model.width_mm - 297.0).abs() < 1.0 && (model.height_mm - 420.0).abs() < 1.0, "{model:?}");
    assert_eq!((model.plot_area.as_str(), model.scale_to_fit, model.center), (default.plot_area.as_str(), default.scale_to_fit, default.center));
    // PAGESETUP lists the same for the model page and the layouts.
    let list = s.execute("pagesetup", &json!({ "action": "list" })).unwrap();
    assert!(list["model"]["paper"].as_str().unwrap().contains("A3"), "{}", list["model"]);
    assert_eq!(list["model"]["landscape"], false);
    for l in list["layouts"].as_array().unwrap() {
        assert!(l["page"]["paper"].as_str().unwrap().contains("A3"), "{l}");
        assert_eq!(l["page"]["landscape"], false, "{l}");
    }
    // PREVIEW (what PLOT uses) plots model space and the layouts on that paper.
    for layout in ["Model", "Layout1"] {
        let p = s.execute("preview", &json!({ "layout": layout, "width": 100 })).unwrap();
        assert!(p["paper"].as_str().unwrap().contains("A3"), "{layout}: {}", p["paper"]);
        assert!(p["height"].as_u64().unwrap() > p["width"].as_u64().unwrap(), "{layout}: portrait");
    }
    // Named page setups saved from the new drawing's pages keep its paper: one of model space
    // for model space, one of a layout for the layouts.
    s.execute("pagesetup", &json!({ "action": "save", "name": "Model A3", "layout": "Model" })).unwrap();
    s.execute("pagesetup", &json!({ "action": "save", "name": "Sheet A3", "layout": "Layout1" })).unwrap();
    s.execute("pagesetup", &json!({ "layout": "Model", "paper": "A4", "landscape": true })).unwrap();
    s.execute("pagesetup", &json!({ "layout": "Layout1", "paper": "A4", "landscape": true })).unwrap();
    s.execute("pagesetup", &json!({ "action": "apply", "name": "Model A3", "layout": "Model" })).unwrap();
    s.execute("pagesetup", &json!({ "action": "apply", "name": "Sheet A3", "layout": "Layout1" })).unwrap();
    let model = s.doc().unwrap().model_page_or_default();
    assert!(model.paper.contains("A3") && !model.landscape, "{model:?}");
    let l1 = s.doc().unwrap().layout("Layout1").unwrap().page.clone();
    assert!(l1.paper.contains("A3") && !l1.landscape, "{l1:?}");

    // Without a paper the model page stays the default (no page setup of its own).
    let r = s.execute("new", &json!({ "units": "metric" })).unwrap();
    let i = r["index"].as_u64().unwrap() as usize;
    assert!(s.docs[i].doc.model_page.is_none());
    // Landscape alone turns the default model page too.
    let r = s.execute("new", &json!({ "units": "imperial", "landscape": false })).unwrap();
    let i = r["index"].as_u64().unwrap() as usize;
    let d = &s.docs[i].doc;
    assert!(!d.model_page_or_default().landscape);
    assert_eq!(d.model_page_or_default().paper, d.default_model_page().paper);
    assert!(!s.docs[i].is_dirty(), "still nothing to save");
}
