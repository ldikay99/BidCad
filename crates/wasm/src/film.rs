//! The images of a video of the 3D view, each drawn at the exact place of its camera and complete
//! before it is taken: a [`View3d`] of its own, so that the person's view stays free meanwhile.
//! `packages/engine-client/src/video/videoWorker.ts` drives it.

use std::sync::Arc;

use bidcad_engine::doc::Track3d;
use bidcad_engine::geom::Vec3;
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo};
use bidcad_render_gpu::view3d::{Film3d, Lens3d, Look3d, MOST_SHOTS, Options3d, View3d};
use bidcad_render_gpu::{Canvas, Rgba};
use bidcad_scene::tour::{Assembly, Pose, Tracks};
use serde::Deserialize;

use crate::hands3d::Hands;
use crate::scene3d::{Making, SLICE_MS};
use crate::tour3d::view_pose;
use crate::view3d::{dress, style_of};

/// How the view that is filmed looks.
#[derive(Clone, Debug, Deserialize)]
pub struct Look {
    pub view: p::View3dInfo,
    /// Colours of the layers ([`p::Film3dFile::layers`]).
    #[serde(default)]
    pub layers: Vec<(String, [u8; 3])>,
    #[serde(default)]
    pub theme: Option<p::CanvasTheme>,
    /// What opens in it and how it is built ([`p::Film3dFile::tracks`]).
    #[serde(default)]
    pub tracks: String,
    #[serde(default)]
    pub parts: Parts,
}

/// What the images of a video of a lit style have. Each part takes time: a quick draft leaves some out.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Parts {
    pub shadows: bool,
    /// The patterns of materials, else their plain colours.
    pub patterns: bool,
    /// Darker corners and contacts.
    pub contact: bool,
    /// Layers and movement of living materials.
    pub living: bool,
    /// Light around what is brighter than white.
    pub glow: bool,
    /// What is out of focus is blurred, where the camera has an f-number.
    pub lens: bool,
    /// Pictures that are added up to one image, for smoother edges and shadows.
    pub pictures: usize,
}

impl Default for Parts {
    fn default() -> Self {
        Parts { shadows: true, patterns: true, contact: true, living: true, glow: true, lens: true, pictures: 1 }
    }
}

/// Seconds in which the brightness follows most of the way from a room to the outside.
const ADAPTS: f64 = 0.45;
/// Lines are as wide as on a screen this tall.
const SCREEN: f64 = 1080.0;

/// The sky of a clear day, above and at the horizon.
const SKY: (Rgba, Rgba) = (Rgba::rgb(0x86, 0xb4, 0xe0), Rgba::rgb(0xdd, 0xe8, 0xf0));

/// The camera of an image and the last numbers of it: stops, height and side of the sun, 1 for a new shot.
fn pose_of(q: &[f64]) -> Result<(Pose, [f64; 4]), ErrorInfo> {
    let &[x, y, z, azimuth, elevation, distance, fov, roll, focus, blur, stops, altitude, side, cut, _moved] = q else {
        return Err(ErrorInfo::new(ErrorCode::BadParams, format!("A camera has {} numbers.", p::FILM_NUMBERS)));
    };
    if q.iter().any(|v| !v.is_finite()) {
        return Err(ErrorInfo::new(ErrorCode::BadParams, "A camera has numbers only."));
    }
    Ok((Pose { eye: Vec3::new(x, y, z), azimuth, elevation, distance, fov, roll, focus, blur }, [stops, altitude, side, cut]))
}

pub struct Filming {
    pub view: View3d,
    making: Making,
    hands: Hands,
    tracks: Tracks,
    /// The order in which the model is built, where the tour does.
    built: Option<Assembly>,
    parts: Parts,
    /// Seconds from the first image.
    time: f64,
}

impl Filming {
    /// `scene`: what `view3d.scene` answers. Sizes in pixels.
    pub fn new(scene: &[u8], look: &Look, width: u32, height: u32) -> Result<Filming, ErrorInfo> {
        let scene = bidcad_raytrace::scene_from_bytes(scene).map_err(|e| ErrorInfo::new(ErrorCode::BadParams, e.to_string()))?;
        let mut view = View3d::default();
        let dpr = (f64::from(width.min(height)) / SCREEN).max(1.0);
        view.resize(Canvas::new(f64::from(width) / dpr, f64::from(height) / dpr, dpr));
        if let Some(t) = &look.theme {
            view.set_theme(&crate::render::theme_from(t));
        }
        let info = &look.view;
        view.set_layer_colors(&look.layers.iter().map(|(l, c)| (l.clone(), Rgba::rgb(c[0], c[1], c[2]))).collect::<Vec<_>>());
        view.set_scene(Arc::new(scene));
        let style = serde_json::to_value(info.style).unwrap_or_default();
        view.set_style(style_of(style.as_str().unwrap_or_default()).0);
        // The page counts in the units of the drawing.
        let k = info.metres_per_unit;
        let at = |v: p::Point3| Vec3::new(v.x * k, v.y * k, v.z * k);
        let section_box = info.section_box.map(|b| (at(b.min), at(b.max)));
        let section_plane = info.section_plane.map(|q| (at(q.point), Vec3::new(q.normal.x, q.normal.y, q.normal.z)));
        dress(&mut view, section_box, section_plane, &info.hidden, &info.options);
        // A film of a sunny house has a sky whatever the colours of the interface are, and the grid is
        // there to draw with.
        if view.style().lit() {
            view.set_look(Look3d { top: SKY.0, bottom: SKY.1, ..view.look() });
            let (o, w) = (view.options(), look.parts);
            view.set_options(Options3d {
                grid: false,
                shadows: o.shadows && w.shadows,
                contact_shading: o.contact_shading && w.contact,
                living: w.living,
                ..o
            });
        }
        let tracks = Tracks::new(&serde_json::from_str::<Vec<Track3d>>(&look.tracks).unwrap_or_default());
        let mut hands = Hands::default();
        if tracks.opens() {
            hands.follow(&mut view);
            hands.show(&mut view, &tracks, 0.0, true);
        }
        // Of the scene with its doors as they are filmed.
        let built = tracks.builds().then(|| Assembly::new(view.scene()));
        Ok(Filming { view, making: Making::default(), hands, tracks, built, parts: look.parts, time: 0.0 })
    }

    /// The camera of the next image, `seconds` after the last one, and its light (`view3d.film`).
    pub fn place(&mut self, q: &[f64], seconds: f64) -> Result<(), ErrorInfo> {
        let (at, [stops, altitude, side, cut]) = pose_of(q)?;
        let pose = view_pose(&self.view, &at);
        let c = self.view.camera_mut();
        c.set_pose(pose);
        c.lean(at.roll);
        let lens = Lens3d { focus: at.sharp(), opening: at.opening() };
        self.view.set_lens(self.parts.lens.then_some(lens));
        let shots = vec![((pose, at.roll), None); self.parts.pictures.clamp(1, MOST_SHOTS)];
        self.view.set_film(self.view.style().lit().then_some(Film3d { shots, glow: self.parts.glow }));
        self.view.set_daylight(altitude, side, stops);
        // A new shot is another picture: nothing is left of the light of the last one.
        self.view.adapt_by(if cut > 0.5 { 1.0 } else { (1.0 - (-seconds.max(0.0) / ADAPTS).exp()) as f32 });
        // What moves by itself goes on through a cut.
        if seconds.is_finite() {
            self.time += seconds.max(0.0);
        }
        self.view.set_time(self.time);
        // Every image is a picture of its own, with all of its shadows.
        self.hands.show(&mut self.view, &self.tracks, self.time, true);
        if let Some(all) = &self.built {
            let stage = self.tracks.stage(self.time);
            self.view.build_up(|i| all.stand(i, stage));
        }
        self.view.mark_dirty();
        self.making.look_for_images();
        Ok(())
    }

    /// The shutter of the image just placed at `q` closes when the camera is at `until`, and opened when it was as
    /// far on the other side: what it passes is blurred along its way.
    pub fn sweep(&mut self, q: &[f64], until: &[f64]) -> Result<(), ErrorInfo> {
        let ((a, _), (b, _)) = (pose_of(q)?, pose_of(until)?);
        if !self.view.style().lit() {
            return Ok(());
        }
        let between = |t: f64| {
            let m = |a: f64, b: f64| a + (b - a) * t;
            let at = Pose {
                eye: a.eye + (b.eye - a.eye) * t,
                azimuth: m(a.azimuth, b.azimuth),
                elevation: m(a.elevation, b.elevation),
                distance: m(a.distance, b.distance),
                fov: m(a.fov, b.fov),
                roll: m(a.roll, b.roll),
                ..a
            };
            (view_pose(&self.view, &at), at.roll)
        };
        let n = self.parts.pictures.clamp(1, MOST_SHOTS);
        let at = |i: usize| between(i as f64 / n as f64 - 1.0);
        let shots = (0..n).map(|i| (at(2 * i + 1), Some(at(2 * i + 2)))).collect();
        self.view.set_film(Some(Film3d { shots, glow: self.parts.glow }));
        Ok(())
    }

    /// Make the images of the materials in view for a while. True when none is missing.
    pub fn prepare(&mut self) -> bool {
        if !self.parts.patterns {
            return true;
        }
        self.making.make_images(&mut self.view, SLICE_MS);
        !self.making.wants_images()
    }
}

#[cfg(target_arch = "wasm32")]
mod bindings {
    use bidcad_protocol::{ErrorCode, ErrorInfo};
    use bidcad_render_gpu::{Gpu, Presented};
    use serde::Serialize;
    use wasm_bindgen::prelude::*;

    use super::{Filming, Look};

    fn fail(message: impl Into<String>) -> JsValue {
        let e = ErrorInfo::new(ErrorCode::Unsupported, message.into());
        e.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).unwrap_or(JsValue::NULL)
    }

    /// The 3D view drawn for a video, into a canvas of the worker.
    #[wasm_bindgen]
    pub struct Film {
        inner: Filming,
        gpu: Gpu,
    }

    #[wasm_bindgen]
    impl Film {
        /// `gpu`: `"webgl"` for WebGL2, else WebGPU where there is one.
        pub async fn open(
            canvas: web_sys::OffscreenCanvas,
            scene: Vec<u8>,
            look: JsValue,
            width: u32,
            height: u32,
            gpu: String,
        ) -> Result<Film, JsValue> {
            crate::bindings::install_panic_hook();
            let look: Look = serde_wasm_bindgen::from_value(look).map_err(|e| fail(e.to_string()))?;
            let mut inner = Filming::new(&scene, &look, width, height).map_err(|e| fail(e.message))?;
            drop(scene);
            let target = move || bidcad_render_gpu::wgpu::SurfaceTarget::OffscreenCanvas(canvas.clone());
            let choice = crate::render::backend_choice(Some(&gpu));
            let gpu = bidcad_render_gpu::connect(&target, choice, (width, height), true).await.map_err(|e| fail(e.to_string()))?;
            inner.view.mark_dirty();
            Ok(Film { inner, gpu })
        }

        /// What draws: the interface and the card.
        #[wasm_bindgen(getter, js_name = drawnWith)]
        pub fn drawn_with(&self) -> String {
            format!("{} on {}", self.gpu.info.backend, self.gpu.info.adapter)
        }

        /// The camera of the next image (the numbers of `view3d.film`), `seconds` after the last, and where it is
        /// when the shutter closes; nothing: it stands still.
        pub fn place(&mut self, pose: &[f64], until: &[f64], seconds: f64) -> Result<(), JsValue> {
            self.inner.place(pose, seconds).map_err(|e| fail(e.message))?;
            if until.is_empty() { Ok(()) } else { self.inner.sweep(pose, until).map_err(|e| fail(e.message)) }
        }

        /// Draw what there is of it. True when it is complete and in the canvas, to be taken at once.
        pub fn draw(&mut self) -> Result<bool, JsValue> {
            if !self.inner.prepare() {
                return Ok(false);
            }
            let stats = self.inner.view.draw(&mut self.gpu, None, crate::render::now()).map_err(|e| fail(e.to_string()))?;
            Ok(matches!(stats.presented, Presented::Frame) && stats.waiting == 0)
        }
    }
}

#[cfg(test)]
#[path = "film_tests.rs"]
mod tests;
