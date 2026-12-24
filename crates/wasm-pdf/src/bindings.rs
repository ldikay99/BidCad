//! The classes JavaScript sees. Answers are JSON of the types in `bidcad-protocol`; an error's text is its code,
//! a line break and the message for people.

use std::sync::Once;

use bidcad_pdf::{Document, PdfError};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(text: &str);

    /// Hears how far a sheet is.
    pub type Listener;
    #[wasm_bindgen(method)]
    fn progress(this: &Listener, share: f64);
    /// `PdfProgress` of a conversion.
    #[wasm_bindgen(method)]
    fn stage(this: &Listener, progress: &str);
}

fn fail(e: PdfError) -> JsError {
    JsError::new(&format!("{}\n{e}", e.code()))
}

fn json(v: &impl serde::Serialize) -> Result<String, JsError> {
    serde_json::to_string(v).map_err(|e| JsError::new(&format!("failed\n{e}")))
}

/// An open PDF file.
#[wasm_bindgen]
pub struct PdfFile {
    inner: Document,
}

#[wasm_bindgen]
impl PdfFile {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>, password: Option<String>) -> Result<PdfFile, JsError> {
        static HOOK: Once = Once::new();
        HOOK.call_once(|| std::panic::set_hook(Box::new(|i| console_error(&i.to_string()))));
        Ok(PdfFile { inner: Document::open(bytes, password.as_deref()).map_err(fail)? })
    }

    /// `PdfSheets` without its sheets.
    pub fn summary(&self) -> Result<String, JsError> {
        json(&self.inner.summary())
    }

    /// `PdfSheet` number `sheet`, 1 the first.
    pub fn sheet(&self, sheet: u32, listener: &Listener) -> Result<String, JsError> {
        let mut told = 0.0;
        let found = self.inner.sheet(sheet, &mut |share| {
            if share - told >= 0.05 {
                told = share;
                listener.progress(share);
            }
            true
        });
        json(&found.map_err(fail)?)
    }

    /// The sheets that `options` (`PdfImportOptions`) names, packed for the command `pdf.import`.
    pub fn convert(&self, options: &str, listener: &Listener) -> Result<Vec<u8>, JsError> {
        let options: bidcad_pdf::PdfImportOptions = serde_json::from_str(options).map_err(|e| JsError::new(&format!("failed\n{e}")))?;
        let (mut doing, mut told) = (None, 0.0);
        let plans = self.inner.convert(&options, &mut |p| {
            if doing != Some((p.sheet, p.stage)) || p.fraction - told >= 0.02 {
                (doing, told) = (Some((p.sheet, p.stage)), p.fraction);
                listener.stage(&serde_json::to_string(&p).unwrap_or_default());
            }
            true
        });
        bidcad_pdf::plan::pack(&plans.map_err(fail)?).map_err(|e| JsError::new(&format!("failed\n{e}")))
    }

    /// A small picture, its longer side `side` pixels.
    pub fn picture(&self, sheet: u32, side: u32) -> Result<SheetPixels, JsError> {
        let p = self.inner.picture(sheet, side).map_err(fail)?;
        Ok(SheetPixels { width: p.width, height: p.height, rgba: p.rgba })
    }
}

#[wasm_bindgen]
pub struct SheetPixels {
    pub width: u32,
    pub height: u32,
    rgba: Vec<u8>,
}

#[wasm_bindgen]
impl SheetPixels {
    /// The pixels, once.
    #[wasm_bindgen(js_name = takePixels)]
    pub fn take_pixels(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rgba)
    }
}
