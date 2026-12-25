//! The images of a video: the 3D view, drawn at the exact place of the camera with the light of the
//! moment. It looks as the video of the 3D view in the browser (`crates/wasm/src/film.rs`).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use bidcad_doc::Drawing;
use bidcad_doc::color::Color;
use bidcad_engine::cmd::{Video, VideoDevice, VideoQuality};
use bidcad_render_gpu::view3d::{Device3d, Film3d, Lens3d, Look3d, Offscreen, Options3d, Place3d, Pose3d, Style3d, Textures3d, View3d};
use bidcad_render_gpu::{Canvas, Rgba};
use bidcad_scene::pattern;
use bidcad_scene::tour::{Assembly, Pose, draw_plan};
use bidcad_scene::{BuildOptions, build};

use crate::opens::Opens;

/// Seconds in which the brightness follows most of the way from a room to the outside.
const ADAPTS: f64 = 0.45;
/// How much of the time of an image the shutter of a film camera is open.
const SHUTTER: f64 = 0.5;
/// Lines are as wide as on a screen this tall.
const SCREEN: f64 = 1080.0;
/// Side of the images made of the patterns of materials, pixels.
const PATTERN: u32 = 512;
/// The sky of a clear day, above and at the horizon.
const SKY: (Rgba, Rgba) = (Rgba::rgb(0x86, 0xb4, 0xe0), Rgba::rgb(0xdd, 0xe8, 0xf0));

/// Stopped by somebody.
pub const STOPPED: &str = "stopped";

pub struct Shooting {
    screen: Offscreen,
    view: View3d,
    /// Where the last cut was looked for, seconds of the tour.
    last: f64,
    cuts: Vec<f64>,
    opens: Opens,
    /// The order in which the model is built, where the tour does.
    built: Option<Assembly>,
    parts: Parts,
}

/// What the images have. Each part takes time: a quality is a choice of them and nothing else.
struct Parts {
    shadows: bool,
    /// Darker corners and contacts.
    contact: bool,
    /// The patterns of materials, else their plain colours.
    patterns: bool,
    /// Layers and movement of living materials.
    living: bool,
    /// What is out of focus is blurred, where the camera has an f-number.
    lens: bool,
    /// Light around what is brighter than white.
    glow: bool,
    /// What the camera passes is blurred along its way.
    motion: bool,
}

impl Parts {
    fn of(q: VideoQuality) -> Parts {
        let all = Parts { shadows: true, contact: true, patterns: true, living: true, lens: true, glow: true, motion: true };
        match q {
            VideoQuality::Draft => Parts { shadows: false, contact: false, patterns: false, living: false, lens: false, glow: false, motion: false },
            VideoQuality::Fast => Parts { contact: false, glow: false, motion: false, ..all },
            VideoQuality::High | VideoQuality::Realistic => all,
        }
    }

    fn options(&self) -> Options3d {
        Options3d { shadows: self.shadows, contact_shading: self.contact, living: self.living, grid: false, ..Options3d::default() }
    }
}

fn layers(d: &Drawing) -> Vec<(String, Rgba)> {
    let of = |c: Color| {
        let c = c.resolve(c, Color::Index(7));
        Rgba::rgb(c.0, c.1, c.2)
    };
    d.layers.iter().map(|l| (l.name.clone(), of(l.color))).collect()
}

/// Images of all the patterns in the scene, made on every processor but one.
fn dress(view: &mut View3d, stopped: &(dyn Fn() -> bool + Sync)) {
    let uses: Vec<usize> = view.pattern_uses().iter().map(|u| u.material).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1)).clamp(1, uses.len().max(1));
    let scene = Arc::clone(view.scene());
    let next = AtomicUsize::new(0);
    let (send, made) = mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..threads {
            let (send, scene, uses, next) = (send.clone(), &scene, &uses, &next);
            s.spawn(move || {
                while !stopped()
                    && let Some(i) = uses.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let Some(m) = scene.materials.get(*i) else { continue };
                    let b = pattern::bake(m, PATTERN);
                    let t = Textures3d {
                        width: b.width,
                        height: b.height,
                        color: b.base_color,
                        roughness: b.roughness_metallic.as_chunks::<4>().0.iter().map(|c| c[1]).collect(),
                        normal: b.normal,
                        size: b.size.map(|v| v as f32),
                    };
                    if send.send((*i, t)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(send);
        for (i, t) in made {
            view.set_textures(i, t);
        }
    });
}

/// A place of the tour as the view counts it.
fn place(v: &Video, at: &Pose) -> Place3d {
    // A picture narrower than the camera sees less across.
    let shape = f64::from(v.width) / f64::from(v.height);
    let mut across = (at.fov / 2.0).tan();
    across *= bidcad_scene::share_across(shape, bidcad_scene::SAVED_SHAPE);
    // The view counts its angle across the larger side, a tour across the width.
    across /= shape.min(1.0);
    let fov = 2.0 * across.atan();
    let pose = Pose3d { target: at.target(), distance: at.distance, azimuth: at.azimuth, elevation: at.elevation, fov, parallel: false };
    (pose, at.roll)
}

impl Shooting {
    pub fn new(v: &Video, stopped: &(dyn Fn() -> bool + Sync)) -> Result<Shooting, String> {
        let which = match v.device {
            VideoDevice::Auto => Device3d::Auto,
            VideoDevice::Card => Device3d::Card,
            VideoDevice::Processor => Device3d::Processor,
        };
        let screen = Offscreen::open((v.width, v.height), which).map_err(|e| e.to_string())?;
        let mut view = View3d::default();
        let (w, h) = (f64::from(v.width), f64::from(v.height));
        let dpr = (w.min(h) / SCREEN).max(1.0);
        view.resize(Canvas::new(w / dpr, h / dpr, dpr));
        view.set_layer_colors(&layers(&v.doc));
        // What the tour opens is made with its inside.
        let mut scene = build(&v.doc, &BuildOptions { by_hand: v.tracks.by_hand(&v.doc, None), ..BuildOptions::default() });
        let opens = Opens::new(&mut scene, &v.tracks);
        if v.tracks.draws_plan() {
            draw_plan(&v.doc, &mut scene);
        }
        let built = v.tracks.builds().then(|| Assembly::new(&scene));
        view.set_scene(Arc::new(scene));
        view.set_style(Style3d::Shaded);
        let parts = Parts::of(v.quality);
        view.set_options(parts.options());
        view.set_look(Look3d { top: SKY.0, bottom: SKY.1, ..view.look() });
        if parts.patterns && !stopped() {
            dress(&mut view, stopped);
        }
        if stopped() {
            return Err(STOPPED.into());
        }
        Ok(Shooting { screen, view, last: -1.0, cuts: v.motion.jumps(), opens, built, parts })
    }

    /// What draws, for the person.
    pub fn name(&self) -> String {
        if self.screen.card {
            format!("the graphics card ({})", self.screen.name)
        } else {
            format!("the processor, because no graphics card can be used ({}): much slower than a card", self.screen.name)
        }
    }

    /// Draw the view at a moment of the tour, `seconds` after the last image.
    fn draw(&mut self, v: &Video, time: f64, seconds: f64) -> Result<(), String> {
        let at = v.motion.at(time);
        let (pose, roll) = place(v, &at);
        let c = self.view.camera_mut();
        c.set_pose(pose);
        c.lean(roll);
        let lens = Lens3d { focus: at.sharp(), opening: at.opening() };
        self.view.set_lens(self.parts.lens.then_some(lens));
        // Where the camera is when the shutter closes, or when it opened: the blur is the same on both sides. Not
        // across a cut.
        let half = SHUTTER / 2.0 / f64::from(v.fps);
        let same = |a: f64, b: f64| b >= 0.0 && !self.cuts.iter().any(|j| a.min(b) < *j && *j <= a.max(b));
        let end = [time + half, time - half].into_iter().find(|t| self.parts.motion && same(time, *t));
        let film = Film3d { shots: vec![((pose, roll), end.map(|t| place(v, &v.motion.at(t))))], glow: self.parts.glow };
        self.view.set_film((self.parts.motion || self.parts.glow || self.parts.lens).then_some(film));
        let (light, set) = (v.tracks.at(time), &v.doc.scene3d);
        self.view.set_daylight(
            light.sun_altitude.unwrap_or(set.sun_altitude),
            light.sun_azimuth.unwrap_or(set.sun_azimuth),
            light.exposure.unwrap_or(set.exposure),
        );
        for (node, place) in self.opens.at(&v.tracks, time) {
            self.view.move_node(node, &place, true);
        }
        if let Some(all) = &self.built {
            let stage = v.tracks.stage(time);
            self.view.build_up(|i| all.stand(i, stage));
        }
        // A new shot is another picture: nothing is left of the light of the last one.
        let cut = self.last < 0.0 || self.cuts.iter().any(|j| self.last < *j && *j <= time);
        self.last = time;
        self.view.adapt_by(if cut { 1.0 } else { (1.0 - (-seconds / ADAPTS).exp()) as f32 });
        self.view.set_time(time);
        self.view.mark_dirty();
        self.screen.draw(&mut self.view).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Image `i` of the video. An earlier one comes back once enough are on their way.
    pub fn shoot(&mut self, v: &Video, i: u32) -> Result<Option<Vec<u8>>, String> {
        let each = 1.0 / f64::from(v.fps);
        self.draw(v, v.from + f64::from(i) * each, each)?;
        self.screen.shoot().map_err(|e| e.to_string())
    }

    /// The next image is not looked at as one that follows the last.
    pub fn jump(&mut self) {
        self.last = -1.0;
    }

    /// One moment alone, as a photograph: rows from the top, four bytes a pixel.
    pub fn still(&mut self, v: &Video, time: f64) -> Result<Vec<u8>, String> {
        self.jump();
        self.draw(v, time, 0.0)?;
        self.screen.picture().map_err(|e| e.to_string())
    }

    /// The next of the images that are still on their way.
    pub fn rest(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.screen.next_shot().map_err(|e| e.to_string())
    }
}
