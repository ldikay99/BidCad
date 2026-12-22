//! The classes JavaScript sees.

use std::sync::Once;

use bidcad_raytrace::{Error, Tile};
use wasm_bindgen::Clamped;
use wasm_bindgen::prelude::*;

use crate::session::{Session, Settings, View};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(text: &str);
}

fn fail(e: Error) -> JsError {
    JsError::new(&e.to_string())
}

/// What to render. A size or number of samples of 0 takes the scene's own.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct RenderOptions {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seed: u32,
    /// Look through an automatic camera inside a room instead of the active one.
    pub interior: bool,
    /// Look at the whole model from outside instead of through the active camera.
    pub exterior: bool,
    /// The same brightness for every picture instead of one measured from it.
    #[wasm_bindgen(js_name = fixedExposure)]
    pub fixed_exposure: bool,
}

#[wasm_bindgen]
impl RenderOptions {
    #[wasm_bindgen(constructor)]
    #[expect(clippy::new_without_default, reason = "made from JavaScript only")]
    pub fn new() -> RenderOptions {
        let s = Settings::default();
        RenderOptions { width: s.width, height: s.height, samples: s.samples, seed: s.seed, interior: false, exterior: false, fixed_exposure: false }
    }
}

/// One scene being rendered.
#[wasm_bindgen]
pub struct PathTracer {
    inner: Session,
}

#[wasm_bindgen]
impl PathTracer {
    /// `scene` as the engine sends it.
    #[wasm_bindgen(constructor)]
    pub fn new(scene: &[u8], options: &RenderOptions) -> Result<PathTracer, JsError> {
        static HOOK: Once = Once::new();
        HOOK.call_once(|| std::panic::set_hook(Box::new(|i| console_error(&i.to_string()))));
        let view = match (options.interior, options.exterior) {
            (true, _) => View::Interior,
            (_, true) => View::Exterior,
            _ => View::Active,
        };
        let o = options;
        let s = Settings { width: o.width, height: o.height, samples: o.samples, seed: o.seed, view, fixed_exposure: o.fixed_exposure };
        Ok(PathTracer { inner: Session::new(scene, &s).map_err(fail)? })
    }

    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.inner.width()
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.inner.height()
    }

    /// The whole render as work: x, y, width, height, first sample, end sample, and so on.
    pub fn jobs(&self) -> Vec<u32> {
        self.inner.jobs()
    }

    /// Take samples `first` to `end` (not included) of a part of the image, as bytes for `merge`.
    #[wasm_bindgen(js_name = renderTile)]
    pub fn render_tile(&self, x: u32, y: u32, width: u32, height: u32, first: u32, end: u32) -> Result<Vec<u8>, JsError> {
        self.inner.render_tile(Tile { x, y, width, height }, first, end).map_err(fail)
    }

    /// Add a part made by any worker with the same scene and options.
    pub fn merge(&mut self, part: &[u8]) -> Result<(), JsError> {
        self.inner.merge(part).map_err(fail)
    }

    /// Samples that every pixel has so far.
    #[wasm_bindgen(getter)]
    pub fn samples(&self) -> u32 {
        self.inner.samples()
    }

    /// The picture so far, ready for an `ImageData`.
    pub fn image(&self, denoise: bool) -> Result<Clamped<Vec<u8>>, JsError> {
        self.inner.image(denoise).map(Clamped).map_err(fail)
    }

    /// Forget what was merged.
    pub fn clear(&mut self) {
        self.inner.clear();
    }
}
