//! The added methods natively: fonts, and the virtual filesystem feeding an xref and a LISP file
//! (no disk file is involved, as in the browser).

use std::sync::Arc;

use bidcad_engine::doc::geom::Vec3;
use bidcad_engine::doc::{Block, Drawing, Entity, EntityKind, Insert, Line, XrefStatus};
use bidcad_protocol::{self as p, ErrorCode, ExtRequest, Request, ResultValue, VfsListParams, VfsPathParams};
use serde_json::{Value, json};

use crate::Facade;

fn ext(f: &mut Facade, r: ExtRequest, bytes: Option<&[u8]>) -> (Option<Value>, Option<p::ErrorInfo>, Option<Vec<u8>>) {
    let out = f.handle_ext(9, r, bytes);
    assert_eq!(out.response.id, 9);
    let ok = out.response.ok.map(|v| match v {
        ResultValue::Json(v) => v,
        other => panic!("added methods answer json: {other:?}"),
    });
    (ok, out.response.err, out.bytes)
}

fn put(f: &mut Facade, path: &str, bytes: &[u8]) {
    let (ok, err, _) = ext(f, ExtRequest::VfsPut(VfsPathParams { path: path.into() }), Some(bytes));
    assert!(err.is_none(), "{path}: {err:?}");
    assert_eq!(ok.unwrap()["byteLength"], json!(bytes.len()));
}

fn exec(f: &mut Facade, id: &str, params: Value) -> Value {
    let out = f.handle(1, Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params }), None);
    match out.response.ok {
        Some(ResultValue::Json(v)) => v,
        _ => panic!("{id} failed: {:?}", out.response.err),
    }
}

fn dxf(d: &Drawing, name: &str) -> Vec<u8> {
    bidcad_io::write(d, name).unwrap()
}

/// A drawing with one line, and a host that references `path` as xref `site`.
fn site_and_host(path: &str) -> (Drawing, Drawing) {
    let mut site = Drawing::new_metric();
    let h = site.new_handle();
    site.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(10.0, 0.0, 0.0) })));
    let mut host = Drawing::new_metric();
    let mut b = Block::new("site");
    b.xref_path = Some(path.into());
    host.blocks.insert("site".into(), Arc::new(b));
    let h = host.new_handle();
    host.model.push(Entity::new(
        h,
        EntityKind::Insert(Insert {
            block: "site".into(),
            insert: Vec3::ZERO,
            scale: Vec3::new(1.0, 1.0, 1.0),
            rotation: 0.0,
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        }),
    ));
    (site, host)
}

#[test]
fn an_xref_loads_from_the_virtual_filesystem() {
    let mut f = Facade::default();
    let (site, host) = site_and_host("../shared/site.dxf");
    put(&mut f, "proj/shared/site.dxf", &dxf(&site, "site.dxf"));
    put(&mut f, "proj/plans/host.dxf", &dxf(&host, "host.dxf"));
    let r = exec(&mut f, "open", json!({"path": "proj/plans/host.dxf"}));
    assert!(r["index"].is_number(), "{r}");
    let d = f.session.doc().unwrap();
    let b = d.block("site").unwrap();
    assert_eq!(b.xref_status, XrefStatus::Loaded, "{:?}", f.session.log);
    assert_eq!(b.entities.len(), 1);
    // Reloading after the file changed in the VFS picks the new version up.
    let mut bigger = site.clone();
    let h = bigger.new_handle();
    bigger.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(0.0, 5.0, 0.0) })));
    put(&mut f, "/proj/shared/SITE.DXF", &dxf(&bigger, "site.dxf"));
    exec(&mut f, "-xref", json!({"option": "reload", "names": ["site"]}));
    assert_eq!(f.session.doc().unwrap().block("site").unwrap().entities.len(), 2);
    // Removed from the VFS: not found (the drawing still opens, the xref is reported).
    let (ok, _, _) = ext(&mut f, ExtRequest::VfsRemove(VfsPathParams { path: "proj/shared".into() }), None);
    assert_eq!(ok.unwrap()["removed"], json!(1));
    let r = exec(&mut f, "-xref", json!({"option": "reload", "names": ["site"]}));
    assert_eq!(r["xrefs"][0]["status"], json!(XrefStatus::NotFound.label()), "{r}");
}

#[test]
fn an_xref_path_leaving_the_project_is_not_followed() {
    let mut f = Facade::default();
    let (site, host) = site_and_host("../../outside/site.dxf");
    put(&mut f, "outside/site.dxf", &dxf(&site, "site.dxf"));
    put(&mut f, "proj/host.dxf", &dxf(&host, "host.dxf"));
    exec(&mut f, "open", json!({"path": "proj/host.dxf"}));
    let b = f.session.doc().unwrap().block("site").unwrap();
    assert_ne!(b.xref_status, XrefStatus::Loaded);
    assert!(b.entities.is_empty());
}

#[test]
fn a_lisp_file_loads_reads_and_writes_through_the_virtual_filesystem() {
    let mut f = Facade::default();
    put(&mut f, "lisp/util.lsp", b"(defun double (x) (* 2 x))\n(setq loaded T)\n");
    put(&mut f, "data/in.txt", b"first\nsecond\n");
    let r = exec(&mut f, "lisp", json!({"code": "(load \"lisp/util.lsp\") (double 21)"}));
    assert_eq!(r["value"], json!("42"), "{r}");
    let r = exec(&mut f, "lisp", json!({"code": "(findfile \"LISP/UTIL.LSP\")"}));
    assert_eq!(r["value"], json!("\"LISP/UTIL.LSP\""), "{r}");
    let r = exec(&mut f, "lisp", json!({"code": "(findfile \"lisp/none.lsp\")"}));
    assert_eq!(r["value"], json!("nil"));
    let code = "(setq f (open \"data/in.txt\" \"r\")) (setq a (read-line f)) (close f) \
                (setq g (open \"data/out.txt\" \"w\")) (write-line (strcat a \"!\") g) (close g) a";
    let r = exec(&mut f, "lisp", json!({ "code": code }));
    assert_eq!(r["value"], json!("\"first\""), "{r}");
    let (ok, err, bytes) = ext(&mut f, ExtRequest::VfsGet(VfsPathParams { path: "data/out.txt".into() }), None);
    assert!(err.is_none(), "{err:?}");
    assert_eq!(ok.unwrap()["byteLength"], json!(7));
    assert_eq!(bytes.unwrap(), b"first!\n");
    // APPLOAD of a VFS path.
    put(&mut f, "lisp/cmd.lsp", b"(defun c:hello () (princ \"hello from the VFS\") (princ))");
    exec(&mut f, "appload", json!({"path": "lisp/cmd.lsp"}));
    let out = f.handle(2, Request::CmdLine(p::TextParams { text: "hello".into() }), None);
    assert!(out.response.delta.log_append.iter().any(|l| l.contains("hello from the VFS")), "{:?}", out.response.delta.log_append);
}

#[test]
fn listing_mkdir_and_hostile_requests() {
    let mut f = Facade::default();
    put(&mut f, "a/b/c.txt", b"x");
    let (ok, err, _) = ext(&mut f, ExtRequest::VfsMkdir(VfsPathParams { path: "a/empty".into() }), None);
    assert!(err.is_none() && ok.is_some());
    let (ok, _, _) = ext(&mut f, ExtRequest::VfsList(VfsListParams { dir: Some("a".into()), recursive: false }), None);
    let ok = ok.unwrap();
    let paths: Vec<&str> = ok["entries"].as_array().unwrap().iter().filter_map(|e| e["path"].as_str()).collect();
    assert_eq!(paths, vec!["a/b", "a/empty"]);
    assert_eq!((ok["files"].clone(), ok["bytes"].clone()), (json!(1), json!(1)));
    let (ok, _, _) = ext(&mut f, ExtRequest::VfsList(VfsListParams::default()), None);
    assert_eq!(ok.unwrap()["entries"].as_array().unwrap().len(), 1);

    let long = "x/".repeat(3000);
    for (r, bytes, code) in [
        (ExtRequest::VfsPut(VfsPathParams { path: "no-bytes.txt".into() }), None, ErrorCode::Protocol),
        (ExtRequest::VfsPut(VfsPathParams { path: "../escape.txt".into() }), Some(&b"x"[..]), ErrorCode::BadParams),
        (ExtRequest::VfsPut(VfsPathParams { path: "/".into() }), Some(&b"x"[..]), ErrorCode::BadParams),
        (ExtRequest::VfsPut(VfsPathParams { path: "a/b".into() }), Some(&b"x"[..]), ErrorCode::BadParams),
        (ExtRequest::VfsPut(VfsPathParams { path: long.clone() }), Some(&b"x"[..]), ErrorCode::TooLarge),
        (ExtRequest::VfsGet(VfsPathParams { path: "missing.txt".into() }), None, ErrorCode::Io),
        (ExtRequest::VfsGet(VfsPathParams { path: "a\u{0}b".into() }), None, ErrorCode::Io),
        (ExtRequest::VfsList(VfsListParams { dir: Some("a/b/c.txt".into()), recursive: false }), None, ErrorCode::BadParams),
        (ExtRequest::VfsRemove(VfsPathParams { path: "../..".into() }), None, ErrorCode::BadParams),
        (ExtRequest::VfsMkdir(VfsPathParams { path: "a/b/c.txt/d".into() }), None, ErrorCode::BadParams),
    ] {
        let m = r.method();
        let (ok, err, out) = ext(&mut f, r, bytes);
        assert!(ok.is_none() && out.is_none(), "{m}");
        assert_eq!(err.map(|e| e.code), Some(code), "{m}");
    }
    // Nothing above changed the filesystem.
    assert_eq!(f.session.vfs.usage(), (1, 1));
}

#[test]
fn fonts_are_listed() {
    let mut f = Facade::default();
    let (ok, err, _) = ext(&mut f, ExtRequest::RegistryFonts, None);
    assert!(err.is_none());
    let list: p::FontList = serde_json::from_value(ok.unwrap()).unwrap();
    assert_eq!(list.stroke, bidcad_engine::cmd::help::font_list()["stroke"]);
    assert!(list.registered.iter().all(|n| !n.is_empty()));
}

#[test]
fn layers_and_entities_carry_resolved_colours_and_transparency() {
    let mut f = Facade::default();
    exec(&mut f, "layer.new", json!({"name": "Red", "color": 1, "current": true}));
    exec(&mut f, "line", json!({"points": [[0, 0], [1, 0]]}));
    let out = f.handle(3, Request::QueryTables, None);
    let Some(ResultValue::Tables(t)) = out.response.ok else { panic!("{:?}", out.response.err) };
    let red = t.layers.iter().find(|l| l.name == "Red").unwrap();
    assert_eq!(red.rgb.as_deref(), Some("#ff0000"));
    let h = f.session.doc().unwrap().model.last().unwrap().handle.hex();
    let out = f.handle(4, Request::QueryEntities(p::QueryEntitiesParams { handles: Some(vec![h]), limit: None }), None);
    let Some(ResultValue::Entities(e)) = out.response.ok else { panic!("{:?}", out.response.err) };
    assert_eq!(e.entities[0].rgb.as_deref(), Some("#ff0000"), "ByLayer through layer Red");
    assert_eq!(e.entities[0].transparency.as_deref(), Some("ByLayer"));
    assert_eq!(e.common.rgb.as_deref(), Some("#ff0000"));
    assert_eq!(e.common.transparency.as_deref(), Some("ByLayer"));
    // Making a layer current is a layer-table change in the delta.
    let out = f.handle(5, Request::CmdExecute(p::CmdExecuteParams { id: "layer.current".into(), params: json!({"name": "0"}) }), None);
    assert!(out.response.delta.tables_changed.is_some_and(|t| t.layers), "{:?}", out.response.delta.tables_changed);
}
