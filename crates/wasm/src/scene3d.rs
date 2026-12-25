//! What the 3D view shows is made here, a slice of time in every frame, so that requests are
//! answered in between: the scene of the drawing ([`bidcad_scene::Steps`]), walls, floors and roofs
//! first, and then the images of its materials, small ones first.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_engine::doc::{Drawing, Handle};
use bidcad_protocol::LoadingStage;
use bidcad_render_gpu::Rgba;
use bidcad_render_gpu::view3d::{PatternUse, Textures3d, View3d, pattern_key};
use bidcad_scene::moving::ByHand;
use bidcad_scene::pattern::Baking;
use bidcad_scene::tour::draw_plan;
use bidcad_scene::{BuildOptions, Cache, Scene, Steps};

use crate::render::now;

/// Time given to this work in one frame, ms: alone, and beside a moving camera or an upload.
pub(crate) const SLICE_MS: f64 = 28.0;
pub(crate) const SHARED_MS: f64 = 10.0;
/// The most in a frame that takes long anyway, for its picture: half of it, and nobody waits longer.
pub(crate) const SLOW_MS: f64 = 100.0;
/// For a request that waits: most edits are ready in this time.
pub(crate) const QUICK_MS: f64 = 8.0;
/// Between two pictures of a scene that is being made, ms.
const SHOW_MS: f64 = 150.0;
/// How long the last state of an edited drawing stays before parts of the new one show, ms.
const HOLD_MS: f64 = 400.0;
/// Sides of the images made of a material's pattern, pixels. The first ones are there at once but
/// miss joints and threads; the next are fair wherever a pattern does not show large; in the end
/// every pattern in view has the last.
const SIDES: [u32; 3] = [128, 256, 512];
/// Rows of an image between two looks at the clock.
const ROWS: u32 = 4;

/// Makes scenes and images for a [`View3d`].
pub(crate) struct Making {
    /// Solids made for earlier scenes.
    cache: Cache,
    run: Option<Run>,
    /// The image being made: of which pattern, and its rows so far.
    image: Option<(u64, Baking)>,
    /// Images may be missing.
    images: bool,
    /// Scenes completed.
    pub builds: u32,
    /// Working time of the last one, ms.
    pub scene_ms: f64,
    /// How long the last two pictures took until the next frame, ms.
    pictures: [f64; 2],
    /// What is open in the view only.
    pub by_hand: BTreeMap<Handle, ByHand>,
    /// With the lines of its plan, for a tour in which they are drawn; and how many the last scene has.
    pub plan: bool,
    pub lines: usize,
    /// The time, ms: another one in tests.
    pub clock: fn() -> f64,
}

impl Default for Making {
    fn default() -> Self {
        Making {
            cache: Cache::default(),
            run: None,
            image: None,
            images: false,
            builds: 0,
            scene_ms: 0.0,
            pictures: [0.0; 2],
            by_hand: BTreeMap::new(),
            plan: false,
            lines: 0,
            clock: now,
        }
    }
}

/// A scene that is being made.
struct Run {
    doc: Arc<Drawing>,
    steps: Steps,
    started: f64,
    spent: f64,
    /// When a part of it was shown last, and how long that took.
    shown: Option<f64>,
    show_ms: f64,
    /// Something was evaluated since. Without it, frames far apart would only show, never work.
    new: bool,
    /// An earlier state of the drawing is on screen.
    held: bool,
}

impl Run {
    /// Whether to show what there is. `picture`: how long a picture takes, ms.
    fn due(&self, t: f64, picture: f64) -> bool {
        let (done, total) = self.steps.progress();
        match self.shown {
            _ if done == total => true,
            _ if !self.new => false,
            // Half a building only puzzles.
            _ if self.steps.building_waits() => false,
            Some(at) => t - at >= SHOW_MS.max(self.show_ms * 6.0).max(picture * 3.0),
            None => !self.held || t - self.started >= HOLD_MS,
        }
    }
}

impl Making {
    /// Start on the scene of a drawing; `held` when an earlier state of it is on screen. What is
    /// known from earlier scenes needs no more time: then the view has it at once.
    pub fn start(&mut self, view: &mut View3d, doc: &Arc<Drawing>, held: bool) {
        let started = (self.clock)();
        let options = BuildOptions { by_hand: self.by_hand.clone(), ..BuildOptions::default() };
        let (steps, mut scene) = Steps::new(Arc::clone(doc), options, &mut self.cache, &|c, r| view.size_on_screen(c, r));
        let colors: Vec<(String, Rgba)> = doc
            .layers
            .iter()
            .map(|l| {
                let c = l.color.resolve(l.color, bidcad_engine::doc::color::Color::Index(7));
                (l.name.clone(), Rgba::rgb(c.0, c.1, c.2))
            })
            .collect();
        view.set_layer_colors(&colors);
        let ms = (self.clock)() - started;
        let whole = steps.progress().1 == 0;
        self.run = Some(Run { doc: Arc::clone(doc), steps, started, spent: ms, shown: None, show_ms: ms, new: false, held });
        if whole {
            self.lines = if self.plan { draw_plan(doc, &mut scene) } else { 0 };
            view.set_scene(Arc::new(scene));
            self.complete();
        }
    }

    /// All of a drawing at once, beside what is in the view, with things opened otherwise than in it.
    pub fn whole(&mut self, d: &Drawing, by_hand: BTreeMap<Handle, ByHand>) -> Scene {
        bidcad_scene::build_with(d, &BuildOptions { by_hand, ..BuildOptions::default() }, Some(&mut self.cache))
    }

    fn complete(&mut self) {
        if let Some(r) = self.run.take() {
            self.builds = self.builds.saturating_add(1);
            self.scene_ms = r.spent.max(0.0);
            self.images = true;
        }
    }

    pub fn building(&self) -> bool {
        self.run.is_some()
    }

    /// Images are missing, as far as is known.
    pub fn wants_images(&self) -> bool {
        self.images
    }

    /// Look for missing images again (a new device has none).
    pub fn look_for_images(&mut self) {
        self.images = true;
    }

    /// A picture took `ms` until the next frame.
    pub fn took(&mut self, ms: f64) {
        self.pictures = [self.pictures[1], ms];
    }

    /// How long a picture takes: slow ones are shown less often. One that took long alone does not
    /// count, like the first, for which the card gets its programs ready.
    pub fn picture_ms(&self) -> f64 {
        self.pictures[0].min(self.pictures[1])
    }

    /// Evaluate objects for about `ms`, or show those that are ready when it is time to.
    pub fn work(&mut self, view: &mut View3d, ms: f64) {
        let picture = self.picture_ms();
        let Some(r) = &mut self.run else { return };
        let t0 = (self.clock)();
        if !r.due(t0, picture) {
            while r.steps.step(&mut self.cache) && (self.clock)() - t0 < ms {}
            r.new = true;
            let t = (self.clock)();
            r.spent += t - t0;
            // Showing them takes time too: that is for the next frame when this one is full.
            if t - t0 >= ms / 2.0 || !r.due(t, picture) {
                return;
            }
        }
        self.show(view);
    }

    /// Everything now: somebody needs the whole scene.
    pub fn finish(&mut self, view: &mut View3d) {
        let Some(r) = &mut self.run else { return };
        let t0 = (self.clock)();
        while r.steps.step(&mut self.cache) {}
        r.spent += (self.clock)() - t0;
        self.show(view);
    }

    fn show(&mut self, view: &mut View3d) {
        let Some(r) = &mut self.run else { return };
        let t0 = (self.clock)();
        let mut scene = r.steps.scene(&mut self.cache, &|c, radius| view.size_on_screen(c, radius));
        let (done, total) = r.steps.progress();
        self.lines = if self.plan && done == total { draw_plan(&r.doc, &mut scene) } else { 0 };
        view.set_scene(Arc::new(scene));
        let t = (self.clock)();
        r.show_ms = t - t0;
        r.spent += r.show_ms;
        r.shown = Some(t);
        r.new = false;
        if done == total {
            self.complete();
        }
    }

    /// Make images for about `ms`.
    pub fn make_images(&mut self, view: &mut View3d, ms: f64) {
        let t0 = (self.clock)();
        while self.images && (self.clock)() - t0 <= ms {
            let Some((key, mut image)) = self.image.take().or_else(|| next_image(view)) else {
                self.images = false;
                return;
            };
            while !image.rows(ROWS) {
                if (self.clock)() - t0 > ms {
                    self.image = Some((key, image));
                    return;
                }
            }
            // The scene may have changed since the image was begun.
            let Some(i) = view.scene().materials.iter().position(|m| pattern_key(m) == key) else { continue };
            let b = image.finish();
            let t = Textures3d {
                width: b.width,
                height: b.height,
                color: b.base_color,
                roughness: b.roughness_metallic.as_chunks::<4>().0.iter().map(|c| c[1]).collect(),
                normal: b.normal,
                size: b.size.map(|v| v as f32),
            };
            if !view.set_textures(i, t) {
                // Its images are no good: stop asking.
                log::warn!("The pattern of material {i} could not be used");
                self.images = false;
            }
        }
    }

    /// Objects and images still to be made, as far as is known.
    pub fn left(&self, view: &View3d) -> u32 {
        let objects = self.run.as_ref().map_or(0, |r| {
            let (done, total) = r.steps.progress();
            total - done
        });
        let images =
            if self.images { view.pattern_uses().iter().filter(|u| missing(view, u, 1).or(missing(view, u, 2)).is_some()).count() } else { 0 };
        u32::try_from(objects + images).unwrap_or(u32::MAX)
    }

    /// Images that would be missed.
    pub fn missed(&self, view: &View3d) -> u32 {
        if !self.images {
            return 0;
        }
        u32::try_from(view.pattern_uses().iter().filter(|u| missing(view, u, 1).is_some()).count()).unwrap_or(u32::MAX)
    }

    /// What of the scene is being made.
    pub fn stage(&self) -> LoadingStage {
        if self.run.as_ref().is_some_and(|r| r.steps.only_plants_wait()) { LoadingStage::Plants } else { LoadingStage::Scene }
    }

    /// Objects to evaluate for the scene.
    pub fn objects(&self) -> usize {
        self.run.as_ref().map_or(0, |r| r.steps.progress().1)
    }

    /// Those that are ready, as long as somebody can see them.
    pub fn shown(&self) -> usize {
        self.run.as_ref().filter(|r| r.held || r.shown.is_some()).map_or(0, |r| r.steps.progress().0)
    }
}

/// The side of the images that a pattern needs in the view as it is: a pixel for each of the
/// picture.
fn wanted(view: &View3d, u: &PatternUse) -> u32 {
    let [_, fair, best] = SIDES;
    let size = view.scene().materials.get(u.material).map_or(0.0, |m| {
        let [a, b] = bidcad_scene::pattern::period(m);
        a.max(b)
    });
    if u.density * size > f64::from(fair) { best } else { fair }
}

/// The side of the images to make next for a pattern, if any.
fn missing(view: &View3d, u: &PatternUse, step: usize) -> Option<u32> {
    let [first, _, best] = SIDES;
    let side = match step {
        0 => first,
        1 => wanted(view, u),
        _ if u.pixels > 0.0 => best,
        _ => return None,
    };
    (u.side < side).then_some(side)
}

/// No pattern gets better images before all have the ones of the step before.
fn next_image(view: &View3d) -> Option<(u64, Baking)> {
    let uses = view.pattern_uses();
    let (u, side) = (0..SIDES.len()).find_map(|step| uses.iter().find_map(|u| Some((u, missing(view, u, step)?))))?;
    Some((u.key, Baking::new(view.scene().materials.get(u.material)?, side)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view3d_frames_far_apart_still_make_the_scene() {
        let mut r = Run {
            doc: Arc::default(),
            steps: Steps::new(Arc::new(Drawing::default()), BuildOptions::default(), &mut Cache::default(), &|_, r| r).0,
            started: 0.0,
            spent: 0.0,
            shown: Some(0.0),
            show_ms: 1.0,
            new: false,
            held: false,
        };
        assert!(r.due(1.0, 0.0), "nothing is left to do");
        let m = bidcad_engine::doc::Model3d { shape: bidcad_engine::doc::Shape3d::Sphere { radius: 1.0 }, ..Default::default() };
        let mut d = Drawing::default();
        d.add(&bidcad_engine::doc::Space::Model, Default::default(), bidcad_engine::doc::EntityKind::Model3d(Box::new(m))).unwrap();
        r.steps = Steps::new(Arc::new(d), BuildOptions::default(), &mut Cache::default(), &|_, r| r).0;
        assert_eq!(r.steps.progress(), (0, 1));
        assert!(!r.due(1e6, 0.0), "long ago, but there is nothing new to show");
        r.new = true;
        assert!(r.due(1e6, 0.0) && !r.due(1.0, 0.0));
        let mut m = Making::default();
        m.took(16.0);
        m.took(600.0);
        assert_eq!(m.picture_ms(), 16.0, "a stall is not a slow card");
        m.took(500.0);
        assert_eq!(m.picture_ms(), 500.0);
        assert!(!r.due(1000.0, 500.0) && r.due(1500.0, 500.0), "a card that takes long for a picture makes fewer");
    }
}
