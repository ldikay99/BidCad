//! The classes JavaScript sees.

use std::sync::Once;

use bidcad_raytrace_gpu::{COMMON_ROOM, Kernel, Part, Session, View, room_of, shader};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(text: &str);
}

fn fail(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

/// The source of a kernel: 0 cells, 1 flow, 2 trace, 3 shade, 4 args, 5 denoise, 6 grade,
/// 7 reuse, 8 finish. `living` and `copies`: for scenes that say so of themselves ([`CardScene`]).
#[wasm_bindgen(js_name = kernelSource)]
pub fn kernel_source(which: u32, living: bool, copies: bool) -> String {
    Kernel::ALL.get(which as usize).map(|k| shader(*k, living, copies)).unwrap_or_default()
}

/// A scene packed for the card. Any number of views share it.
#[wasm_bindgen]
pub struct CardScene {
    inner: Session,
    /// The bytes of the last [`CardScene::at`], one change after the other.
    changed: Vec<u8>,
}

fn hook() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| std::panic::set_hook(Box::new(|i| console_error(&i.to_string()))));
}

#[wasm_bindgen]
impl CardScene {
    /// `scene` as the engine sends it; `room`: bytes of a buffer that a kernel of this card may
    /// see; what every card allows when nothing is said.
    #[wasm_bindgen(constructor)]
    pub fn new(scene: &[u8], room: Option<f64>) -> Result<CardScene, JsError> {
        hook();
        Ok(CardScene { inner: Session::for_room(scene, room.map_or(COMMON_ROOM, room_of)).map_err(fail)?, changed: Vec::new() })
    }

    /// For the film of a tour in which something moves. `scene`: with all that does in it; `tracks`: those of the tour, as
    /// JSON.
    #[wasm_bindgen(js_name = forFilm)]
    pub fn for_film(scene: &[u8], room: Option<f64>, tracks: &str) -> Result<CardScene, JsError> {
        hook();
        Ok(CardScene { inner: Session::for_film(scene, room.map_or(COMMON_ROOM, room_of), tracks).map_err(fail)?, changed: Vec::new() })
    }

    /// The film at a moment, seconds. First 1 when the light is another, then for each part of a buffer that is: which one,
    /// where it begins and how many bytes of `takeChanges` go there. Nothing: the scene has to be opened anew.
    pub fn at(&mut self, time: f64) -> Option<Vec<u32>> {
        let m = self.inner.at(time)?;
        let mut out = vec![u32::from(m.relit)];
        self.changed.clear();
        for c in m.changes {
            out.extend([c.buffer, c.at, u32::try_from(c.bytes.len()).ok()?]);
            self.changed.extend(c.bytes);
        }
        Some(out)
    }

    #[wasm_bindgen(js_name = takeChanges)]
    pub fn take_changes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.changed)
    }

    /// Cells to look around in, the row of the table where they go, the rows of each, triangles.
    pub fn counts(&self) -> Vec<u32> {
        self.inner.counts().to_vec()
    }

    /// It has materials with layers: `shade` must be compiled for them.
    pub fn living(&self) -> bool {
        self.inner.living()
    }

    /// It has forms stored once for many objects: the kernels must be compiled for that.
    pub fn copies(&self) -> bool {
        self.inner.copies()
    }

    /// The bytes of a buffer: 0 table, 1 nodes, 2 triangles, 3 skins. Each can be taken once.
    #[wasm_bindgen(js_name = takeBuffer)]
    pub fn take_buffer(&mut self, which: u32) -> Vec<u8> {
        self.inner.take_buffer(which)
    }

    /// Names of the scene's cameras.
    pub fn cameras(&self) -> Vec<String> {
        self.inner.cameras()
    }

    /// Take the cameras of `scene` when nothing else differs; `false`: pack it anew.
    pub fn retake(&mut self, scene: &[u8]) -> Result<bool, JsError> {
        self.inner.retake(scene).map_err(fail)
    }
}

/// One picture of a scene.
#[wasm_bindgen]
pub struct CardView {
    inner: View,
}

#[wasm_bindgen]
impl CardView {
    /// `camera`: 0 the active one, 1 from outside, 2 inside a room, from 3 on those of the scene.
    #[wasm_bindgen(constructor)]
    pub fn new(scene: &CardScene, camera: u32, width: u32, height: u32, fixed: bool) -> Result<CardView, JsError> {
        Ok(CardView { inner: View::new(&scene.inner, camera, width, height, fixed).map_err(fail)? })
    }

    /// From anywhere: eye, target and up (metres), field of view (radians), width of a parallel
    /// projection or 0, factor of the exposure, metres to what is sharp, radius of the lens's opening or 0.
    pub fn look(scene: &CardScene, pose: &[f64], width: u32, height: u32, fixed: bool) -> Result<CardView, JsError> {
        Ok(CardView { inner: View::look(&scene.inner, pose, width, height, fixed).map_err(fail)? })
    }

    /// Where the camera is when the shutter closes, as `look` takes it.
    #[wasm_bindgen(js_name = setUntil)]
    pub fn set_until(&mut self, scene: &CardScene, pose: &[f64]) -> Result<(), JsError> {
        self.inner.set_until(&scene.inner, pose).map_err(fail)
    }

    /// All rays go through the same place in their pixels, 0 to 1.
    #[wasm_bindgen(js_name = setAim)]
    pub fn set_aim(&mut self, x: f64, y: f64) {
        self.inner.set_aim(x, y);
    }

    /// Count light as another view of the scene does, so that what was remembered stays right.
    #[wasm_bindgen(js_name = shareLevel)]
    pub fn share_level(&mut self, of: &CardView) {
        self.inner.share_level(&of.inner);
    }

    /// Show another moment than that of the scene, seconds.
    #[wasm_bindgen(js_name = setTime)]
    pub fn set_time(&mut self, time: f64) {
        self.inner.set_time(time);
    }

    /// The settings of the kernels for samples `from` to `to` of a part of the picture.
    #[expect(clippy::too_many_arguments, reason = "plain numbers are the cheapest way across")]
    pub fn settings(
        &self,
        scene: &CardScene,
        seed: u32,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        from: u32,
        to: u32,
        paths: u32,
        cache: bool,
        clean: f32,
    ) -> Vec<u32> {
        self.inner.settings(&scene.inner, seed, &Part { x, y, width, height, from, to, paths, cache, clean }).to_vec()
    }

    /// The numbers to develop with, from every `step`-th pixel as the card measured them.
    pub fn grade(&self, measured: &[f32], step: u32) -> Vec<f32> {
        self.inner.grade(measured, step)
    }

    /// It counts light as `of` does, or near enough that what was found with that stays right.
    pub fn agrees(&self, of: &CardView) -> bool {
        self.inner.agrees(&of.inner)
    }

    /// The light of one unit of the film.
    pub fn unit(&self) -> f32 {
        self.inner.unit()
    }

    /// Learn how bright the scene is from the light of a small trial picture.
    #[wasm_bindgen(js_name = setLevel)]
    pub fn set_level(&mut self, light: &[f32]) {
        self.inner.set_level(light);
    }
}
