//! PAGESETUP import: named page setups read from another drawing file through the real DXF
//! reader, and model space plots that follow the model page setup.

use bidcad_doc::{Drawing, NamedPageSetup, PageSetup};
use bidcad_engine::Session;
use bidcad_engine::cmd::file::{IoHooks, ReadFailure, base64_encode, set_io};
use serde_json::json;

fn read(bytes: &[u8], name: &str) -> Result<Drawing, ReadFailure> {
    bidcad_io::read(bytes, name).map_err(|e| ReadFailure::from(e.to_string()))
}

fn plot(d: &Drawing, space: &bidcad_doc::Space, opts: &serde_json::Value) -> Result<Vec<u8>, String> {
    bidcad_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())
}

fn hooks() {
    set_io(IoHooks { read, write: |d, _| Ok(bidcad_io::write_dxf(d).into_bytes()), plot: Some(plot) });
}

/// A drawing file with three named page setups.
fn source_file() -> String {
    let mut d = Drawing::new_metric();
    let a3 = PageSetup { paper: "ISO A3 (297.00 x 420.00 MM)".into(), width_mm: 297.0, height_mm: 420.0, ..PageSetup::default() };
    d.page_setups.push(NamedPageSetup::new("Office A3", false, a3.clone()));
    d.page_setups.push(NamedPageSetup::new("Check A4", false, PageSetup::default()));
    d.page_setups.push(NamedPageSetup::new("Model A3", true, PageSetup { scale_to_fit: true, plot_area: "extents".into(), ..a3 }));
    base64_encode(bidcad_io::write_dxf(&d).as_bytes())
}

#[test]
fn import_reads_named_setups_from_another_drawing() {
    hooks();
    let mut s = Session::new();
    let data = source_file();
    // Only the names asked for; an unknown name is an error and imports nothing.
    assert!(s.execute("pagesetup", &json!({"action": "import", "data": data, "names": ["Office A3", "Nope"]})).is_err());
    assert!(s.doc().unwrap().page_setups.is_empty());
    let r = s.execute("pagesetup", &json!({"action": "import", "data": data, "names": ["office a3"]})).unwrap();
    assert_eq!(r["imported"], json!(["Office A3"]));
    let undo_steps = s.state().unwrap().undo.len();
    // All of them: the one already there is skipped unless `replace`.
    let r = s.execute("pagesetup", &json!({"action": "import", "data": data})).unwrap();
    assert_eq!((r["imported"].clone(), r["skipped"].clone()), (json!(["Check A4", "Model A3"]), json!(["Office A3"])));
    assert_eq!(s.state().unwrap().undo.len(), undo_steps + 1, "one undo step");
    let r = s.execute("pagesetup", &json!({"action": "import", "data": data, "replace": true})).unwrap();
    assert_eq!(r["imported"].as_array().unwrap().len(), 3);
    assert!(s.doc().unwrap().page_setup("Model A3").is_some_and(|p| p.model));
    // Applying an imported setup to a layout and to model space.
    s.execute("pagesetup", &json!({"action": "apply", "name": "Office A3", "layout": "Layout1"})).unwrap();
    assert_eq!(s.doc().unwrap().layout("Layout1").unwrap().page.width_mm, 297.0);
    s.execute("pagesetup", &json!({"action": "apply", "name": "Model A3", "layout": "Model"})).unwrap();
    // Bad files and parameters are refused.
    assert!(s.execute("pagesetup", &json!({"action": "import", "data": "!!"})).is_err());
    assert!(s.execute("pagesetup", &json!({"action": "import", "data": base64_encode(b"not a drawing at all"), "fileName": "x.dxf"})).is_err());
    assert!(s.execute("pagesetup", &json!({"action": "import", "data": data, "names": "Office A3"})).is_err());
}

#[test]
fn model_space_plots_follow_the_model_page_setup() {
    hooks();
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [100, 50]]})).unwrap();
    s.execute("pagesetup", &json!({"layout": "Model", "paper": "A3", "landscape": false})).unwrap();
    let r = s.execute("exportpdf", &json!({"layout": "Model"})).unwrap();
    let bytes = bidcad_engine::cmd::file::base64_decode(r["data"].as_str().unwrap()).unwrap();
    let (w, h) = bidcad_io::pdf::media_sizes(&bytes)[0];
    assert_eq!(((w * 25.4 / 72.0).round(), (h * 25.4 / 72.0).round()), (297.0, 420.0));
    // A layout plots its stored window: the plotter gets no window and finds it in the page setup.
    s.execute("pagesetup", &json!({"layout": "Layout1", "plotArea": "window", "window": [[0, 0], [50, 40]], "scaleToFit": true})).unwrap();
    assert!(s.execute("plot", &json!({"layout": "Layout1"})).is_ok());
    assert!(s.execute("plot", &json!({"layout": "Layout1", "plotArea": "window"})).is_ok(), "stored window");
}
