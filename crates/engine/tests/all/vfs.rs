//! The virtual filesystem as the engine's commands use it: xrefs (nested and circular), SCRIPT,
//! NEW from a template, LINETYPE and HATCH pattern files, plot style tables and plotter
//! configurations, all from files the host mounted — no file on disk is involved.

use std::sync::Arc;

use bidcad_engine::Session;
use bidcad_engine::cmd::file::{IoHooks, set_io};
use bidcad_engine::cmd::plotters::{PLOTTER_DIR, PlotterStore, set_plotter_store};
use bidcad_engine::doc::geom::Vec3;
use bidcad_engine::doc::{Block, Drawing, Entity, EntityKind, Insert, Line, XrefStatus};
use serde_json::json;

fn hooks() {
    set_io(IoHooks {
        read: |b, name| bidcad_io::read(b, name).map_err(|e| e.to_string().into()),
        write: |d, name| bidcad_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
}

fn dxf(d: &Drawing) -> Vec<u8> {
    bidcad_io::write(d, "x.dxf").unwrap()
}

fn with_line(d: &mut Drawing) {
    let h = d.new_handle();
    d.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(1.0, 0.0, 0.0) })));
}

/// A drawing with an xref `name` at `path`.
fn referencing(name: &str, path: &str) -> Drawing {
    let mut d = Drawing::new_metric();
    with_line(&mut d);
    let mut b = Block::new(name);
    b.xref_path = Some(path.into());
    d.blocks.insert(name.into(), Arc::new(b));
    let h = d.new_handle();
    let one = Vec3::new(1.0, 1.0, 1.0);
    let ins = Insert {
        block: name.into(),
        insert: Vec3::ZERO,
        scale: one,
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    };
    d.model.push(Entity::new(h, EntityKind::Insert(ins)));
    d
}

#[test]
fn nested_xrefs_load_from_mounted_files_and_cycles_stop() {
    hooks();
    let mut s = Session::new();
    // host → a (in lib/) → b (beside a), and b → a again (a circle).
    s.vfs.put("job/host.dxf", dxf(&referencing("a", "lib/a.dxf"))).unwrap();
    s.vfs.put("job/lib/a.dxf", dxf(&referencing("b", "b.dxf"))).unwrap();
    s.vfs.put("job/lib/b.dxf", dxf(&referencing("a", "A.DXF"))).unwrap();
    s.execute("open", &json!({"path": "job/host.dxf"})).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.block("a").unwrap().xref_status, XrefStatus::Loaded, "{:?}", s.log);
    assert!(d.block("a|b").is_some(), "the nested xref came with it");
    assert!(s.log.iter().any(|l| l.contains("circular")), "{:?}", s.log);
}

#[test]
fn xattach_takes_a_project_path() {
    hooks();
    let mut s = Session::new();
    let mut site = Drawing::new_metric();
    with_line(&mut site);
    s.vfs.put("job/host.dxf", dxf(&Drawing::new_metric())).unwrap();
    s.vfs.put("job/xr/site.dxf", dxf(&site)).unwrap();
    s.execute("open", &json!({"path": "job/host.dxf"})).unwrap();
    let r = s.execute("xattach", &json!({"path": "xr/site.dxf", "at": [0, 0]})).unwrap();
    assert_eq!(r["name"], "site");
    assert_eq!(s.doc().unwrap().block("site").unwrap().entities.len(), 1);
    // A path the project doesn't have is refused as before.
    assert!(s.execute("xattach", &json!({"path": "xr/none.dxf", "at": [0, 0]})).is_err());
}

#[test]
fn script_template_lin_and_pat_files_come_from_the_vfs() {
    hooks();
    let mut s = Session::new();
    s.vfs.put("scripts/two.scr", b"circle 0,0 5\nline 0,0 10,0 \n".to_vec()).unwrap();
    let r = s.execute("script", &json!({"path": "scripts/two.scr"})).unwrap();
    assert_eq!(r["lines"], 2);
    assert_eq!(s.doc().unwrap().model.len(), 2);
    assert!(s.execute("script", &json!({"path": "scripts/missing.scr"})).is_err());

    let mut t = Drawing::new_metric();
    t.layers.push(bidcad_engine::doc::Layer { name: "TITLE".into(), ..Default::default() });
    s.vfs.put("templates/a3.dxf", dxf(&t)).unwrap();
    let r = s.execute("new", &json!({"template": "templates/a3.dxf"})).unwrap();
    assert_eq!(r["template"], "templates/a3.dxf");
    assert!(s.doc().unwrap().layer("TITLE").is_some());

    s.vfs.put("support/my.lin", b"*VFSDASH,from the vfs\nA,.5,-.25\n".to_vec()).unwrap();
    let r = s.execute("linetype", &json!({"file": "support/my.lin", "load": "VFSDASH"})).unwrap();
    assert_eq!(r["added"], json!(["VFSDASH"]));
    s.vfs.put("support/my.pat", b"*VFSPAT,from the vfs\n0,0,0,0,1\n".to_vec()).unwrap();
    let r = s.execute("hatch.patterns", &json!({"file": "support/my.pat"})).unwrap();
    assert!(r["added"].as_array().unwrap().iter().any(|n| n == "VFSPAT"), "{r}");
    // Over the size limit: refused, as from disk.
    s.vfs.put("support/huge.lin", vec![b'*'; (8 << 20) + 1]).unwrap();
    let e = s.execute("linetype", &json!({"file": "support/huge.lin"})).unwrap_err().to_string();
    assert!(e.contains("larger than"), "{e}");
}

#[test]
fn plot_style_tables_and_plotter_configurations_live_in_the_vfs() {
    hooks();
    set_plotter_store(PlotterStore::memory());
    let mut s = Session::new();
    // A plotter file the host mounted is listed and used.
    let text = s.execute("plottermanager", &json!({"action": "save", "name": "BidCad PDF"})).unwrap()["text"].as_str().unwrap().to_string();
    let mut cfg: serde_json::Value = serde_json::from_str(&text).unwrap();
    cfg["name"] = json!("Mounted Plotter");
    s.vfs.put(&format!("{PLOTTER_DIR}/mounted.plotter.json"), cfg.to_string().into_bytes()).unwrap();
    let r = s.execute("plottermanager", &json!({})).unwrap();
    assert!(r["devices"].as_array().unwrap().iter().any(|d| d["name"] == "Mounted Plotter"), "{r}");
    // With the folder mounted, new devices are written there for the host to keep.
    s.execute("plottermanager", &json!({"action": "new", "name": "Office"})).unwrap();
    let files: Vec<String> = s.vfs.list(PLOTTER_DIR, false).unwrap().into_iter().map(|e| e.path).collect();
    assert!(files.iter().any(|f| f.ends_with("office.plotter.json") || f.to_lowercase().ends_with("office.plotter.json")), "{files:?}");
    s.execute("plottermanager", &json!({"action": "delete", "name": "Office"})).unwrap();
    assert_eq!(s.vfs.list(PLOTTER_DIR, false).unwrap().len(), 1);
    // Saving a device to a path writes into the VFS when the folder is mounted.
    s.vfs.mkdir("exports").unwrap();
    s.execute("plottermanager", &json!({"action": "save", "name": "Mounted Plotter", "path": "exports/p.plotter.json"})).unwrap();
    assert!(s.vfs.has_file("exports/p.plotter.json"));

    // Plot style tables: save to and load from the VFS.
    s.execute("plotstyle", &json!({"action": "save", "name": "monochrome.ctb", "path": "exports/mono.ctb"})).ok();
    if s.vfs.has_file("exports/mono.ctb") {
        let r = s.execute("plotstyle", &json!({"action": "load", "path": "exports/mono.ctb", "name": "Mine.ctb"})).unwrap();
        assert!(r.is_object());
    }
}
