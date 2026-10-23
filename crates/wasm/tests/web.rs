//! The facade through wasm-bindgen, in a dedicated worker of headless Chromium (the same kind of
//! environment as production). Run with the wasm-bindgen test runner of the pinned version and a
//! chromedriver matching the installed Chrome:
//! `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner CHROMEDRIVER=~/.local/bin/chromedriver
//! cargo test -p bidcad-wasm --target wasm32-unknown-unknown --features test-hooks --test web`.
//! `webdriver.json` (next to this crate's manifest) gives headless Chrome a software WebGPU
//! adapter and software WebGL2, so both renderer backends run without a GPU.
#![cfg(target_arch = "wasm32")]

use bidcad_protocol::{ErrorCode, Response, ResultValue, WorkerMessage};
use bidcad_wasm::Engine;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_dedicated_worker);

fn js(text: &str) -> JsValue {
    js_sys::JSON::parse(text).unwrap()
}

/// Send a request; the response and the bytes that came with it.
fn send(e: &mut Engine, request: &str, bytes: Option<Vec<u8>>) -> (Response, Option<Vec<u8>>) {
    let msg = e.request(js(request), bytes).expect("request never throws");
    let out = js_sys::Reflect::get(&msg, &JsValue::from_str("bytes"))
        .ok()
        .and_then(|b| b.dyn_into::<js_sys::ArrayBuffer>().ok())
        .map(|b| js_sys::Uint8Array::new(&b).to_vec());
    match serde_wasm_bindgen::from_value::<WorkerMessage>(msg).expect("a worker message") {
        WorkerMessage::Response(r) => (*r, out),
        other => panic!("{other:?}"),
    }
}

fn ok(e: &mut Engine, request: &str) -> Response {
    let (r, _) = send(e, request, None);
    assert!(r.err.is_none(), "{request}: {:?}", r.err);
    r
}

#[wasm_bindgen_test]
fn hooks_are_installed_at_init() {
    let _e = Engine::new();
    assert!(Engine::hooks_installed());
}

#[wasm_bindgen_test]
fn new_drawing_line_undo_save_reopen() {
    let mut e = Engine::new();
    let r = ok(&mut e, r#"{"id": 1, "method": "doc.new", "params": {"metric": true}}"#);
    assert_eq!(r.id, 1);
    let r0 = r.delta.revision;

    let r = ok(&mut e, r#"{"id": 2, "method": "cmd.line", "params": {"text": "line 0,0 10,0 10,10"}}"#);
    assert!(r.delta.revision > r0, "revision increments");
    assert!(r.delta.log_append.iter().any(|l| l.contains("LINE")));
    let r = ok(&mut e, r#"{"id": 3, "method": "cmd.input", "params": {"input": {"kind": "enter"}}}"#);
    assert_eq!(r.delta.committed.len(), 1, "{:?}", r.delta.committed);
    let r1 = r.delta.revision;
    assert_eq!(r.delta.docs.as_ref().map(|d| d[1].entities), Some(2));

    let r = ok(&mut e, r#"{"id": 4, "method": "cmd.execute", "params": {"id": "u", "params": {}}}"#);
    assert!(r.delta.revision > r1);
    assert_eq!(r.delta.docs.as_ref().map(|d| d[1].entities), Some(0));
    let r = ok(&mut e, r#"{"id": 5, "method": "cmd.execute", "params": {"id": "redo", "params": {}}}"#);
    assert_eq!(r.delta.docs.as_ref().map(|d| d[1].entities), Some(2));

    let (r, bytes) = send(&mut e, r#"{"id": 6, "method": "doc.save", "params": {"version": "R2010"}}"#, None);
    let bytes = bytes.expect("the DXF bytes");
    assert!(matches!(r.ok, Some(ResultValue::Saved(ref s)) if s.byte_length as usize == bytes.len()), "{r:?}");
    assert!(String::from_utf8_lossy(&bytes).contains("AC1024"), "saved as R2010");

    let (r, _) = send(&mut e, r#"{"id": 7, "method": "doc.open", "params": {"name": "again.dxf"}}"#, Some(bytes));
    assert!(matches!(r.ok, Some(ResultValue::Opened(ref o)) if o.index == 2), "{r:?}");
    assert_eq!(r.delta.docs.as_ref().map(|d| d[2].entities), Some(2));
    assert_eq!(r.delta.active_doc, Some(Some(2)));
}

#[wasm_bindgen_test]
fn bad_requests_answer_with_errors() {
    let mut e = Engine::new();
    let (r, _) = send(&mut e, r#"{"id": 9, "method": "no.such"}"#, None);
    assert_eq!(r.id, 9);
    assert_eq!(r.err.map(|x| x.code), Some(ErrorCode::Protocol));
    let (r, _) = send(&mut e, r#"{"id": 10, "method": "cmd.line", "params": {"text": 3}}"#, None);
    assert_eq!(r.err.map(|x| x.code), Some(ErrorCode::Protocol));
    // DWG needs the server in the browser build.
    let (r, b) = send(&mut e, r#"{"id": 11, "method": "doc.save", "params": {"name": "a.dwg"}}"#, None);
    assert!(b.is_none());
    assert_eq!(r.err.map(|x| x.code), Some(ErrorCode::Unsupported));
    // A hostile file is an error, not a trap.
    let (r, _) = send(&mut e, r#"{"id": 12, "method": "doc.open", "params": {"name": "x.dxf"}}"#, Some(vec![0xFF; 100]));
    assert!(r.err.is_some());
    ok(&mut e, r#"{"id": 13, "method": "cmd.line", "params": {"text": "circle 0,0 1"}}"#);
}

/// The value of a `cmd.execute` / added-method answer (`{ kind: "json", value }`).
fn json_value(r: &Response) -> serde_json::Value {
    match &r.ok {
        Some(ResultValue::Json(v)) => v.clone(),
        other => panic!("{other:?} / {:?}", r.err),
    }
}

#[wasm_bindgen_test]
fn an_xref_and_a_lisp_file_load_from_the_virtual_filesystem() {
    use bidcad_engine::doc::geom::Vec3;
    use bidcad_engine::doc::{Block, Drawing, Entity, EntityKind, Insert, Line};
    let mut e = Engine::new();
    // The referenced drawing and a host that names it relative to its own folder.
    let mut site = Drawing::new_metric();
    let h = site.new_handle();
    site.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(5.0, 0.0, 0.0) })));
    let mut host = Drawing::new_metric();
    let mut b = Block::new("site");
    b.xref_path = Some("../xr/site.dxf".into());
    host.blocks.insert("site".into(), std::sync::Arc::new(b));
    let h = host.new_handle();
    let one = Vec3::new(1.0, 1.0, 1.0);
    let ins = Insert {
        block: "site".into(),
        insert: Vec3::ZERO,
        scale: one,
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    };
    host.model.push(Entity::new(h, EntityKind::Insert(ins)));
    let (r, _) =
        send(&mut e, r#"{"id": 1, "method": "vfs.put", "params": {"path": "/job/xr/site.dxf"}}"#, Some(bidcad_io::write(&site, "site.dxf").unwrap()));
    assert!(r.err.is_none(), "{:?}", r.err);
    let (r, _) = send(
        &mut e,
        r#"{"id": 2, "method": "vfs.put", "params": {"path": "/job/plans/host.dxf"}}"#,
        Some(bidcad_io::write(&host, "host.dxf").unwrap()),
    );
    assert!(r.err.is_none(), "{:?}", r.err);
    ok(&mut e, r#"{"id": 3, "method": "cmd.execute", "params": {"id": "open", "params": {"path": "/job/plans/host.dxf"}}}"#);
    let r = ok(&mut e, r#"{"id": 4, "method": "cmd.execute", "params": {"id": "-xref", "params": {"option": "?"}}}"#);
    let v = json_value(&r);
    assert_eq!(v["xrefs"][0]["status"], "Loaded", "{v}");

    let (r, _) = send(&mut e, r#"{"id": 5, "method": "vfs.put", "params": {"path": "lisp/util.lsp"}}"#, Some(b"(defun triple (x) (* 3 x))".to_vec()));
    assert!(r.err.is_none(), "{:?}", r.err);
    let r = ok(&mut e, r#"{"id": 6, "method": "cmd.execute", "params": {"id": "lisp", "params": {"code": "(load \"lisp/util.lsp\") (triple 14)"}}}"#);
    assert_eq!(json_value(&r)["value"], "42");

    let (r, bytes) = send(&mut e, r#"{"id": 7, "method": "vfs.get", "params": {"path": "LISP/UTIL.LSP"}}"#, None);
    assert!(r.err.is_none(), "{:?}", r.err);
    assert_eq!(bytes.as_deref(), Some(&b"(defun triple (x) (* 3 x))"[..]));
    let r = ok(&mut e, r#"{"id": 8, "method": "vfs.list", "params": {"recursive": true}}"#);
    assert!(json_value(&r)["entries"].as_array().is_some_and(|a| a.len() >= 6));
    let r = ok(&mut e, r#"{"id": 9, "method": "registry.fonts"}"#);
    assert!(json_value(&r)["system"].as_array().is_some_and(Vec::is_empty), "no system fonts in the browser");
    // Malformed added-method requests are errors.
    let (r, _) = send(&mut e, r#"{"id": 10, "method": "vfs.put", "params": {"path": "x"}}"#, None);
    assert_eq!(r.err.map(|x| x.code), Some(ErrorCode::Protocol));
    let (r, _) = send(&mut e, r#"{"id": 11, "method": "vfs.get", "params": {}}"#, None);
    assert_eq!(r.err.map(|x| x.code), Some(ErrorCode::Protocol));
}

/// The bundled Liberation Sans, as the browser host fetches it from `apps/web/public/fonts`.
const LIBERATION_SANS: &[u8] = include_bytes!("../../../apps/web/public/fonts/LiberationSans-Regular.ttf");

/// The committed records of a response, as JSON for `journal.replay`.
fn records(r: &Response) -> Vec<String> {
    r.delta.committed.iter().map(|c| serde_json::to_string(c).unwrap()).collect()
}

#[wasm_bindgen_test]
fn mounted_files_and_fonts_replay_into_a_fresh_engine() {
    use bidcad_engine::doc::geom::Vec3;
    use bidcad_engine::doc::{Drawing, Entity, EntityKind, Line};
    let mut site = Drawing::new_metric();
    let h = site.new_handle();
    site.model.push(Entity::new(h, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(5.0, 0.0, 0.0) })));
    let site = bidcad_io::write(&site, "site.dxf").unwrap();
    let put = r#"{"id": 1, "method": "vfs.put", "params": {"path": "proj/shared/site.dxf"}}"#;
    let font = r#"{"id": 2, "method": "fonts.register", "params": {"name": "LiberationSans-Regular.ttf", "aliases": ["bidcad replay sans"]}}"#;

    // The first engine: what the client journals (the mounted file, the font, the commands).
    let mut a = Engine::new();
    assert!(send(&mut a, put, Some(site.clone())).0.err.is_none());
    assert!(send(&mut a, font, Some(LIBERATION_SANS.to_vec())).0.err.is_none());
    let mut journal = Vec::new();
    journal.extend(records(&ok(
        &mut a,
        r#"{"id": 3, "method": "cmd.execute", "params": {"id": "xattach", "params": {"path": "proj/shared/site.dxf"}}}"#,
    )));
    journal.extend(records(&ok(
        &mut a,
        r#"{"id": 4, "method": "cmd.execute", "params": {"id": "style", "params": {"name": "Sans", "font": "bidcad replay sans", "current": true}}}"#,
    )));
    journal.extend(records(&ok(
        &mut a,
        r#"{"id": 5, "method": "cmd.execute", "params": {"id": "text", "params": {"at": [0, 0], "text": "Site", "height": 2}}}"#,
    )));
    assert_eq!(journal.len(), 3, "{journal:?}");

    // A fresh engine (a respawned worker): the environment first, then the records.
    let mut b = Engine::new();
    assert!(send(&mut b, put, Some(site)).0.err.is_none());
    assert!(send(&mut b, font, Some(LIBERATION_SANS.to_vec())).0.err.is_none());
    for (i, rec) in journal.iter().enumerate() {
        let r = ok(&mut b, &format!(r#"{{"id": {}, "method": "journal.replay", "params": {{"record": {rec}}}}}"#, 10 + i));
        assert!(r.delta.errors.is_empty(), "{rec}: {:?}", r.delta.errors);
    }
    let r = ok(&mut b, r#"{"id": 20, "method": "cmd.execute", "params": {"id": "-xref", "params": {"option": "?"}}}"#);
    assert_eq!(json_value(&r)["xrefs"][0]["status"], "Loaded", "{}", json_value(&r));
    let r = ok(&mut b, r#"{"id": 21, "method": "cmd.execute", "params": {"id": "entities", "params": {}}}"#);
    assert_eq!(json_value(&r)["count"], 2);
    let r = ok(&mut b, r#"{"id": 22, "method": "fonts.needs"}"#);
    assert_eq!(json_value(&r)["families"], serde_json::json!([]), "the replayed style finds its font");
}

#[wasm_bindgen_test]
async fn a_text_in_a_liberation_style_is_drawn_with_the_registered_font() {
    let (mut e, canvas) = engine_with_canvas(320, 240, true).await;
    ok(
        &mut e,
        r#"{"id": 2, "method": "cmd.execute", "params": {"id": "style", "params": {"name": "Sans", "font": "bidcad web sans.ttf", "current": true}}}"#,
    );
    ok(&mut e, r#"{"id": 3, "method": "cmd.execute", "params": {"id": "text", "params": {"at": [0, 0], "text": "HEMBW", "height": 10}}}"#);
    ok(&mut e, r#"{"id": 4, "method": "cmd.execute", "params": {"id": "mtext", "params": {"at": [0, -20], "text": "مرحبا", "height": 5}}}"#);
    ok(&mut e, r#"{"id": 5, "method": "view.zoomExtents"}"#);
    // The browser has no system fonts: the style's font and the Arabic script are reported.
    let r = ok(&mut e, r#"{"id": 6, "method": "fonts.needs"}"#);
    let needs = json_value(&r);
    assert!(needs["families"].as_array().unwrap().iter().any(|f| f["name"] == "bidcad web sans.ttf"), "{needs}");
    assert_eq!(needs["scripts"], serde_json::json!(["arabic"]), "{needs}");
    e.render_frame(now());
    let stroke = (painted_pixels(&canvas, DARK_BG), stat(&e, "verts"));

    let (r, _) = send(
        &mut e,
        r#"{"id": 7, "method": "fonts.register", "params": {"name": "LiberationSans-Regular.ttf", "aliases": ["bidcad web sans"]}}"#,
        Some(LIBERATION_SANS.to_vec()),
    );
    let v = json_value(&r);
    assert_eq!(v["family"], "Liberation Sans", "{v}");
    assert!(e.wants_frame(), "registering a font redraws");
    e.render_frame(now());
    let outline = (painted_pixels(&canvas, DARK_BG), stat(&e, "verts"));
    assert!(outline.1 != stroke.1, "the text was tessellated again with the font: {stroke:?} -> {outline:?}");
    assert!(outline.0 > stroke.0, "filled glyphs paint more than strokes: {stroke:?} -> {outline:?}");
    let r = ok(&mut e, r#"{"id": 8, "method": "fonts.needs"}"#);
    assert!(!json_value(&r)["families"].as_array().unwrap().iter().any(|f| f["name"] == "bidcad web sans.ttf"));
}

#[wasm_bindgen_test]
fn hello_reports_the_protocol_version() {
    let h: bidcad_protocol::Hello = serde_wasm_bindgen::from_value(Engine::hello().unwrap()).unwrap();
    assert_eq!(h.protocol_version, bidcad_protocol::PROTOCOL_VERSION);
}

// ---------------- the GPU renderer ----------------

fn now() -> f64 {
    js_sys::global().unchecked_into::<web_sys::WorkerGlobalScope>().performance().map_or(0.0, |p| p.now())
}

async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |resolve, _| {
        let scope = js_sys::global().unchecked_into::<web_sys::WorkerGlobalScope>();
        let _ = scope.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

fn stats(e: &Engine) -> String {
    e.frame_stats().ok().and_then(|v| js_sys::JSON::stringify(&v).ok()).map(String::from).unwrap_or_default()
}

fn stat(e: &Engine, key: &str) -> f64 {
    e.frame_stats().ok().and_then(|v| js_sys::Reflect::get(&v, &JsValue::from_str(key)).ok()).and_then(|v| v.as_f64()).unwrap_or(f64::NAN)
}

/// The engine's sample drawing as DXF bytes (made in code: synthetic, no third-party file).
fn sample_dxf() -> Vec<u8> {
    bidcad_io::write(&bidcad_engine::sample::default_sample(), "sample.dxf").unwrap()
}

/// A generated drawing of `n` entities: a grid of lines and circles.
fn generated_dxf(n: usize) -> Vec<u8> {
    use bidcad_engine::cmd::helpers::{circle, line};
    use bidcad_engine::doc::{Common, Drawing, Space};
    use bidcad_engine::geom::Vec2;
    let mut d = Drawing::new_metric();
    let side = (n as f64).sqrt().ceil() as usize;
    for i in 0..n {
        let (x, y) = ((i % side) as f64 * 10.0, (i / side) as f64 * 10.0);
        let kind = if i % 4 == 0 { circle(Vec2::new(x + 5.0, y + 5.0), 3.0) } else { line(Vec2::new(x, y), Vec2::new(x + 8.0, y + 6.0)) };
        d.add(&Space::Model, Common::default(), kind).unwrap();
    }
    bidcad_io::write(&d, "generated.dxf").unwrap()
}

/// An engine drawing into a `w` x `h` offscreen canvas, connected to the GPU.
async fn engine_with_canvas(w: u32, h: u32, webgl: bool) -> (Engine, web_sys::OffscreenCanvas) {
    let mut e = Engine::new();
    let canvas = web_sys::OffscreenCanvas::new(w, h).unwrap();
    e.configure_gpu(webgl, true);
    e.attach_canvas(canvas.clone());
    ok(&mut e, &format!(r#"{{"id": 1, "method": "input.resize", "params": {{"width": {w}, "height": {h}, "dpr": 1}}}}"#));
    // A software GPU (SwiftShader in headless Chrome) may still be busy with an earlier test's
    // frames: wait up to half a minute.
    for _ in 0..3000 {
        if e.gpu_ready() {
            break;
        }
        e.render_frame(now());
        sleep(10).await;
    }
    assert!(e.gpu_ready(), "no GPU: {}", stats(&e));
    (e, canvas)
}

/// Pixels of the canvas's current image that differ from `bg`.
fn painted_pixels(canvas: &web_sys::OffscreenCanvas, bg: [u8; 3]) -> usize {
    let (w, h) = (canvas.width(), canvas.height());
    let bitmap = canvas.transfer_to_image_bitmap().unwrap();
    let probe = web_sys::OffscreenCanvas::new(w, h).unwrap();
    let ctx: web_sys::OffscreenCanvasRenderingContext2d = probe.get_context("2d").unwrap().unwrap().unchecked_into();
    ctx.draw_image_with_image_bitmap(&bitmap, 0.0, 0.0).unwrap();
    let data = ctx.get_image_data(0.0, 0.0, f64::from(w), f64::from(h)).unwrap().data();
    data.as_chunks::<4>().0.iter().filter(|p| p.iter().zip(bg).any(|(a, b)| a.abs_diff(b) > 24)).count()
}

const DARK_BG: [u8; 3] = [0x22, 0x28, 0x2f];

#[wasm_bindgen_test]
async fn renders_the_sample_drawing_into_an_offscreen_canvas() {
    let (mut e, canvas) = engine_with_canvas(320, 240, false).await;
    let (r, _) = send(&mut e, r#"{"id": 2, "method": "doc.open", "params": {"name": "sample.dxf"}}"#, Some(sample_dxf()));
    assert!(r.err.is_none(), "{:?}", r.err);
    ok(&mut e, r#"{"id": 3, "method": "view.zoomExtents"}"#);
    assert!(e.wants_frame(), "opening and zooming ask for a frame");
    e.render_frame(now());
    assert!(stat(&e, "frames") >= 1.0 && stat(&e, "prims") > 10.0, "{}", stats(&e));
    let n = painted_pixels(&canvas, DARK_BG);
    assert!(n > 500, "the canvas shows the drawing: {n} pixels painted; {}", stats(&e));
    // Nothing changed: no frame wanted.
    assert!(!e.wants_frame());
    // A pan only moves the uniform: no rebuild.
    let builds = stat(&e, "listBuilds");
    ok(&mut e, r#"{"id": 4, "method": "view.pan", "params": {"dx": 12, "dy": -7}}"#);
    assert!(e.wants_frame());
    e.render_frame(now());
    assert_eq!(stat(&e, "listBuilds"), builds);
}

#[wasm_bindgen_test]
async fn renders_with_webgl2_when_asked() {
    let (mut e, canvas) = engine_with_canvas(240, 180, true).await;
    send(&mut e, r#"{"id": 2, "method": "doc.open", "params": {"name": "sample.dxf"}}"#, Some(sample_dxf()));
    ok(&mut e, r#"{"id": 3, "method": "view.zoomExtents"}"#);
    e.render_frame(now());
    assert!(stats(&e).contains(r#""backend":"webgl2""#), "{}", stats(&e));
    assert!(painted_pixels(&canvas, DARK_BG) > 300, "{}", stats(&e));
}

#[wasm_bindgen_test]
async fn wheel_zoom_and_middle_drag_pan_redraw_at_once() {
    let (mut e, _canvas) = engine_with_canvas(320, 240, false).await;
    send(&mut e, r#"{"id": 2, "method": "doc.open", "params": {"name": "sample.dxf"}}"#, Some(sample_dxf()));
    ok(&mut e, r#"{"id": 3, "method": "view.zoomExtents"}"#);
    e.render_frame(now());
    let frames = stat(&e, "frames");
    ok(&mut e, r#"{"id": 4, "method": "input.wheel", "params": {"x": 100, "y": 80, "deltaX": 0, "deltaY": -100, "deltaMode": 0}}"#);
    assert!(e.wants_frame(), "a wheel zoom asks for a frame");
    e.render_frame(now());
    ok(&mut e, r#"{"id": 5, "method": "input.pointer", "params": {"kind": "down", "x": 100, "y": 80, "button": 1, "buttons": 4, "time": 1}}"#);
    ok(&mut e, r#"{"id": 6, "method": "input.pointer", "params": {"kind": "move", "x": 140, "y": 90, "button": -1, "buttons": 4, "time": 2}}"#);
    assert!(e.wants_frame(), "a middle-drag pan asks for a frame");
    e.render_frame(now());
    assert_eq!(stat(&e, "frames"), frames + 2.0);
}

#[cfg(feature = "test-hooks")]
#[wasm_bindgen_test]
async fn a_lost_device_is_recovered() {
    let (mut e, canvas) = engine_with_canvas(200, 150, false).await;
    send(&mut e, r#"{"id": 2, "method": "doc.open", "params": {"name": "sample.dxf"}}"#, Some(sample_dxf()));
    ok(&mut e, r#"{"id": 3, "method": "view.zoomExtents"}"#);
    e.render_frame(now());
    let before = stat(&e, "frames");
    e.lose_gpu();
    // The loss is reported asynchronously; frames notice it and reconnect.
    let mut recovered = false;
    for _ in 0..600 {
        e.render_frame(now());
        if e.gpu_ready() && stat(&e, "frames") > before && !e.wants_frame() {
            recovered = true;
            break;
        }
        sleep(10).await;
    }
    assert!(recovered, "{} {:?}", stats(&e), e.take_notes());
    e.invalidate();
    e.render_frame(now());
    assert!(painted_pixels(&canvas, DARK_BG) > 200, "drawn again after recovery: {}", stats(&e));
}

/// Frame-time and rebuild numbers (printed to the console).
#[wasm_bindgen_test]
async fn frame_times_on_the_sample_and_a_generated_100k_drawing() {
    for (name, bytes) in [("sample", sample_dxf()), ("generated-100k", generated_dxf(100_000))] {
        let (mut e, _canvas) = engine_with_canvas(1280, 800, false).await;
        let t = now();
        let (r, _) = send(&mut e, &format!(r#"{{"id": 2, "method": "doc.open", "params": {{"name": "{name}.dxf"}}}}"#), Some(bytes));
        assert!(r.err.is_none(), "{:?}", r.err);
        ok(&mut e, r#"{"id": 3, "method": "view.zoomExtents"}"#);
        let open_ms = now() - t;
        let t = now();
        e.render_frame(now());
        let first_ms = now() - t;
        let (build, mesh, upload) = (stat(&e, "buildMs"), stat(&e, "meshMs"), stat(&e, "uploadMs"));
        // Pans: uniforms only.
        let mut pan = Vec::new();
        for i in 0..60 {
            ok(&mut e, &format!(r#"{{"id": {}, "method": "view.pan", "params": {{"dx": 3, "dy": 1}}}}"#, 10 + i));
            let t = now();
            e.render_frame(now());
            pan.push(now() - t);
        }
        // Pointer moves: crosshair, hover pick and overlays.
        let mut hover = Vec::new();
        for i in 0..60 {
            let x = 200 + i * 5;
            ok(
                &mut e,
                &format!(
                    r#"{{"id": {}, "method": "input.pointer", "params": {{"kind": "move", "x": {x}, "y": 300, "button": -1, "buttons": 0, "time": {i}}}}}"#,
                    100 + i
                ),
            );
            let t = now();
            e.render_frame(now());
            hover.push(now() - t);
        }
        // A zoom into another band, rebuilt once the view rests.
        ok(&mut e, r#"{"id": 300, "method": "view.zoom", "params": {"factor": 4}}"#);
        e.render_frame(now());
        sleep(150).await;
        let t = now();
        e.render_frame(now());
        let rezoom_ms = now() - t;
        let rebuild = stat(&e, "buildMs");
        // An edit: rebuilt at once. (The pointer leaves first: picking right after an edit of a
        // large drawing hits an engine spatial-index bug, reported separately.)
        ok(&mut e, r#"{"id": 299, "method": "input.pointer", "params": {"kind": "leave", "x": 0, "y": 0}}"#);
        ok(&mut e, r#"{"id": 301, "method": "cmd.line", "params": {"text": "circle 0,0 5"}}"#);
        let t = now();
        e.render_frame(now());
        let edit_ms = now() - t;
        let med = |v: &[f64]| {
            let mut s = v.to_vec();
            s.sort_by(f64::total_cmp);
            s.get(s.len() / 2).copied().unwrap_or(f64::NAN)
        };
        let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
        wasm_bindgen_test::console_log!(
            "FRAMES {name}: prims {} verts {} | open {open_ms:.1} ms | first frame {first_ms:.1} ms (build {build:.1}, mesh {mesh:.1}, upload {upload:.1}) | pan median {:.2} ms max {:.2} | pointer median {:.2} ms max {:.2} | zoom-band rebuild frame {rezoom_ms:.1} ms (build {rebuild:.1}) | edit frame {edit_ms:.1} ms | {}",
            stat(&e, "prims"),
            stat(&e, "verts"),
            med(&pan),
            max(&pan),
            med(&hover),
            max(&hover),
            stats(&e)
        );
    }
}
