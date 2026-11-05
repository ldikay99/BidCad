//! The wasm-bindgen face of the export worker ([`crate::export`]): the `Exporter` class the
//! export worker's message loop (`packages/engine-client/src/exportWorker.ts`) calls.
//!
//! Every method returns a typed error (`{ code, message, command, reason }`, the protocol's
//! `ErrorInfo`) instead of throwing anything else, so the worker can always answer.

use bidcad_protocol::{ErrorCode, ErrorInfo};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::export::{ExportJob, Exporter as Inner};

fn to_js<T: Serialize>(v: &T) -> JsValue {
    v.serialize(&serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true).serialize_missing_as_null(true))
        .unwrap_or_else(|e| JsValue::from_str(&e.to_string()))
}

fn fail(e: &ErrorInfo) -> JsValue {
    to_js(e)
}

/// The export worker's engine: one session holding the snapshot being exported.
#[wasm_bindgen]
pub struct Exporter {
    inner: Inner,
}

impl Default for Exporter {
    fn default() -> Self {
        Exporter::new()
    }
}

#[wasm_bindgen]
impl Exporter {
    /// An exporter with no drawing; installs the panic hook and the engine's host hooks.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Exporter {
        crate::bindings::install_panic_hook();
        Exporter { inner: Inner::new() }
    }

    /// Register a font for the exports' text (the export worker has its own font registry).
    #[wasm_bindgen(js_name = registerFont)]
    pub fn register_font(&mut self, name: &str, aliases: Vec<String>, bytes: &[u8]) -> Result<JsValue, JsValue> {
        self.inner.register_font(name, aliases, bytes).map(|r| to_js(&r)).map_err(|e| fail(&e))
    }

    /// Read the snapshot (`name` gives its format): `{ layouts, modelEntities }`.
    pub fn open(&mut self, bytes: &[u8], name: &str) -> Result<JsValue, JsValue> {
        self.inner.open(bytes, name).map(|l| to_js(&l)).map_err(|e| fail(&e))
    }

    /// Make the file `job` (`{ format, params }`) asks for: `{ bytes: Uint8Array, mime, layout,
    /// paper }` (`paper` only for the `print` job, else null).
    pub fn render(&mut self, job: JsValue) -> Result<JsValue, JsValue> {
        let job: ExportJob =
            serde_wasm_bindgen::from_value(job).map_err(|e| fail(&ErrorInfo::new(ErrorCode::Protocol, format!("malformed export job: {e}"))))?;
        let r = self.inner.render(&job).map_err(|e| fail(&e))?;
        let out = js_sys::Object::new();
        let set = |k: &str, v: &JsValue| js_sys::Reflect::set(&out, &JsValue::from_str(k), v).map(|_| ());
        set("bytes", &js_sys::Uint8Array::from(r.bytes.as_slice()).into())?;
        set("mime", &JsValue::from_str(r.mime))?;
        set("layout", &JsValue::from_str(&r.layout))?;
        // A print job's paper (`{ widthMm, heightMm, landscape, pages }`), else null.
        set("paper", &r.paper.as_ref().map_or(JsValue::NULL, to_js))?;
        Ok(out.into())
    }

    /// Drop the loaded drawing.
    pub fn clear(&mut self) {
        self.inner.clear();
    }
}
