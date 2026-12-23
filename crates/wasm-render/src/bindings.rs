//! The classes JavaScript sees.

use std::sync::Once;

use bidcad_doc::Grade3d;
use bidcad_raytrace::{Error, Light, Source};
use wasm_bindgen::Clamped;
use wasm_bindgen::prelude::*;

use crate::measure::Measure;
use crate::session::{Picture, Prepared, Settings, Tracer, View};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(text: &str);

    /// Where a prepared scene is: memory of the page.
    pub type Shared;

    /// Copy the bytes from place `at` on into a view of the module's memory; false when there are
    /// not as many.
    #[wasm_bindgen(method)]
    fn read(this: &Shared, at: f64, into: &mut [u8]) -> bool;

    #[wasm_bindgen(method)]
    fn write(this: &Shared, at: f64, bytes: &[u8]);

    /// Who wants to know how far something is.
    pub type Listener;

    /// The finished share, 0 to 1.
    #[wasm_bindgen(method)]
    fn progress(this: &Listener, share: f32);
}

fn fail(e: Error) -> JsError {
    JsError::new(&e.to_string())
}

struct Reading<'a> {
    from: &'a Shared,
    at: f64,
}

impl Source for Reading<'_> {
    fn read(&mut self, into: &mut [u8]) -> bool {
        let good = self.from.read(self.at, into);
        self.at += into.len() as f64;
        good
    }
}

fn tell_of_panics() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| std::panic::set_hook(Box::new(|i| console_error(&i.to_string()))));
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
    /// The finished picture will be denoised: fewer samples are enough where it is calm.
    pub denoise: bool,
}

#[wasm_bindgen]
impl RenderOptions {
    #[wasm_bindgen(constructor)]
    #[expect(clippy::new_without_default, reason = "made from JavaScript only")]
    pub fn new() -> RenderOptions {
        let s = Settings::default();
        RenderOptions {
            width: s.width,
            height: s.height,
            samples: s.samples,
            seed: s.seed,
            interior: false,
            exterior: false,
            fixed_exposure: false,
            denoise: true,
        }
    }

    fn settings(&self) -> Settings {
        let view = match (self.interior, self.exterior) {
            (true, _) => View::Interior,
            (_, true) => View::Exterior,
            _ => View::Active,
        };
        let o = self;
        Settings { width: o.width, height: o.height, samples: o.samples, seed: o.seed, view, fixed_exposure: o.fixed_exposure, denoise: o.denoise }
    }
}

/// A scene made ready, to be written where all workers of the render can read it.
#[wasm_bindgen]
pub struct PreparedScene(Prepared);

#[wasm_bindgen]
impl PreparedScene {
    /// `scene` as the engine sends it. `listener` hears how far it is.
    #[wasm_bindgen(constructor)]
    pub fn new(scene: Vec<u8>, options: &RenderOptions, listener: &Listener) -> Result<PreparedScene, JsError> {
        tell_of_panics();
        Prepared::new(scene, &options.settings(), &mut |k| listener.progress(k)).map(PreparedScene).map_err(fail)
    }

    /// Bytes it needs.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> f64 {
        self.0.len() as f64
    }

    pub fn write(&self, to: &Shared) {
        let mut at = 0.0;
        self.0.write(&mut |b| {
            to.write(at, b);
            at += b.len() as f64;
        });
    }
}

/// Traces the tasks of a render.
#[wasm_bindgen]
pub struct PathTracer(Tracer);

#[wasm_bindgen]
impl PathTracer {
    /// `options` as for the prepared scene, with the size and samples given.
    #[wasm_bindgen(constructor)]
    pub fn new(scene: &Shared, options: &RenderOptions) -> Result<PathTracer, JsError> {
        tell_of_panics();
        Tracer::open(&mut Reading { from: scene, at: 0.0 }, &options.settings()).map(PathTracer).map_err(fail)
    }

    /// Take the light that came with a round.
    pub fn remember(&mut self, light: &[u8]) -> Result<(), JsError> {
        self.0.remember(light).map_err(fail)
    }

    /// Nothing will be traced any more, only noise removed: free the scene.
    pub fn forget(&mut self) {
        self.0.forget();
    }

    /// Do a task of [`PictureMaker`]: the answer is for its `merge`.
    pub fn work(&self, task: Vec<u8>) -> Result<Vec<u8>, JsError> {
        self.0.work(task).map_err(fail)
    }
}

/// Says what to do next and keeps the picture.
#[wasm_bindgen]
pub struct PictureMaker(Picture);

#[wasm_bindgen]
impl PictureMaker {
    #[wasm_bindgen(constructor)]
    pub fn new(scene: &Shared, options: &RenderOptions) -> Result<PictureMaker, JsError> {
        tell_of_panics();
        Picture::open(&mut Reading { from: scene, at: 0.0 }, &options.settings()).map(PictureMaker).map_err(fail)
    }

    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.0.width()
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.0.height()
    }

    /// Go on to the next tasks, once all of the last ones are merged. How many there are; none in
    /// the last round when no noise is to be removed.
    #[wasm_bindgen(js_name = nextRound)]
    pub fn next_round(&mut self) -> Result<usize, JsError> {
        self.0.next_round().map_err(fail)
    }

    /// Take no more samples: how many tasks are left, once all given out are merged.
    #[wasm_bindgen(js_name = lastRound)]
    pub fn last_round(&mut self) -> Result<usize, JsError> {
        self.0.last_round().map_err(fail)
    }

    /// The round only removes noise.
    #[wasm_bindgen(getter)]
    pub fn last(&self) -> bool {
        self.0.last()
    }

    /// Task `i` of the round. Those of the last round are large: take one when a worker is free.
    pub fn task(&self, i: usize) -> Vec<u8> {
        self.0.task(i)
    }

    /// What part of the whole work task `i` is.
    pub fn share(&self, i: usize) -> f32 {
        self.0.share(i)
    }

    /// Samples that every pixel has once task `i` and those before it are merged.
    pub fn brings(&self, i: usize) -> u32 {
        self.0.brings(i)
    }

    /// What every tracer has to `remember` before it begins with this round, if anything.
    pub fn light(&mut self) -> Option<Vec<u8>> {
        self.0.light()
    }

    pub fn merge(&mut self, part: &[u8]) -> Result<(), JsError> {
        self.0.merge(part).map_err(fail)
    }

    /// The finished share of the work, 0 to 1.
    #[wasm_bindgen(getter)]
    pub fn progress(&self) -> f32 {
        self.0.progress()
    }

    /// The light of the picture so far, eight bytes a pixel (half floats: red, green, blue, and how much of it
    /// shows something), for a `Darkroom`.
    pub fn kept(&self, denoise: bool) -> Vec<u8> {
        self.0.kept(denoise).2
    }

    /// What is done with the light of the pictures from now on, as JSON.
    #[wasm_bindgen(js_name = setGrade)]
    pub fn set_grade(&mut self, json: &str) {
        self.0.set_grade(json);
    }

    /// The picture so far: at first a sketch of it, smaller than the picture.
    pub fn image(&self, denoise: bool) -> Pixels {
        let (width, height, rgba) = self.0.image(denoise);
        Pixels { width, height, rgba }
    }
}

/// A picture for an `ImageData`.
#[wasm_bindgen]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    rgba: Vec<u8>,
}

#[wasm_bindgen]
impl Pixels {
    /// The colours, once.
    pub fn take(&mut self) -> Clamped<Vec<u8>> {
        Clamped(std::mem::take(&mut self.rgba))
    }
}

/// Makes pictures of one kept light, whenever the grade changes: nothing is traced again.
#[wasm_bindgen]
pub struct Darkroom(bidcad_raytrace::Darkroom);

#[wasm_bindgen]
impl Darkroom {
    /// `light`: eight bytes a pixel, as [`PictureMaker::kept`] and the card give them.
    #[wasm_bindgen(constructor)]
    pub fn new(width: u32, height: u32, light: &[u8]) -> Result<Darkroom, JsError> {
        tell_of_panics();
        let light = Light::from_bytes(width, height, light).ok_or_else(|| JsError::new("not the light of a picture of this size"))?;
        Ok(Darkroom(bidcad_raytrace::Darkroom::new(light)))
    }

    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.0.light().width
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.0.light().height
    }

    /// The same picture smaller, at most `side` pixels along its longer side.
    pub fn smaller(&self, side: u32) -> Darkroom {
        Darkroom(bidcad_raytrace::Darkroom::new(self.0.light().small(side)))
    }

    /// For a transparent background: its edges without the sky that shone through them.
    #[wasm_bindgen(js_name = cutOut)]
    pub fn cut_out(&self) -> Darkroom {
        Darkroom(bidcad_raytrace::Darkroom::new(self.0.light().cut_out()))
    }

    /// The picture with a grade (JSON), for an `ImageData`. `seed` changes the grain.
    pub fn picture(&mut self, grade: &str, seed: u32) -> Clamped<Vec<u8>> {
        Clamped(self.0.picture(&Grade3d::read(grade), seed))
    }

    /// The same finer, 65535 the brightest, four numbers a pixel: the fourth is how much of it shows something.
    pub fn deep(&mut self, grade: &str, seed: u32) -> Vec<u16> {
        self.0.deep(&Grade3d::read(grade), seed).into_flattened()
    }

    /// A grade (JSON) with exposure and white as they are best for this picture.
    pub fn automatic(&self, grade: &str) -> String {
        self.0.corrected(&Grade3d::parse(grade)).text()
    }
}

/// A small picture of a material (JSON, as `model3d.materials` lists it) on a `"ball"` or a `"wall"`.
#[wasm_bindgen(js_name = materialPicture)]
pub fn material_picture(material: &str, shape: &str, side: u32, time: f64) -> Result<Pixels, JsError> {
    tell_of_panics();
    let i = crate::materials::material_image(material, shape, side, time).map_err(fail)?;
    Ok(Pixels { width: i.width, height: i.height, rgba: i.rgba })
}

/// Measures how fast this computer traces.
#[wasm_bindgen]
pub struct SpeedTest(Measure);

#[wasm_bindgen]
impl SpeedTest {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<SpeedTest, JsError> {
        tell_of_panics();
        Measure::new().map(SpeedTest).map_err(fail)
    }

    /// Trace a little more; returns how many paths.
    pub fn step(&mut self) -> Result<u32, JsError> {
        self.0.step().map_err(fail)
    }
}
