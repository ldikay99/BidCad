//! The facade through wasm-bindgen, in a dedicated worker of headless Chromium (the same kind of
//! environment as production). Run with the wasm-bindgen test runner of the pinned version and a
//! chromedriver matching the installed Chrome:
//! `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner CHROMEDRIVER=~/.local/bin/chromedriver
//! cargo test -p bidcad-wasm --target wasm32-unknown-unknown --test web`.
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

#[wasm_bindgen_test]
fn hello_reports_the_protocol_version() {
    let h: bidcad_protocol::Hello = serde_wasm_bindgen::from_value(Engine::hello().unwrap()).unwrap();
    assert_eq!(h.protocol_version, bidcad_protocol::PROTOCOL_VERSION);
}
