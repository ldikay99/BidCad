//! The renderer: progressive tiles for workers, and whole images on native targets.

use std::ops::Range;
use std::sync::Arc;

use bidcad_scene::{Scene, SceneCamera};

use crate::camera::{Lens, exterior_camera, look_at};
use crate::film::{Film, GUIDE_SAMPLES, MAX_SAMPLES, Sample, Tile, TileSamples};
use crate::math::V3;
use crate::sampler::Sampler;
use crate::tonemap;
use crate::tracer::{Limits, World};
use crate::{Environment, Error, Exposure, Image, Options, denoise};

/// Pixels along one side of the tiles of [`Renderer::jobs`].
pub const TILE: u32 = 32;
/// Triangles, objects counted as often as they are placed, a scene may have.
const MAX_TRIANGLES: usize = 100_000_000;
/// Size of the trial picture that finds the light level.
const TRIAL: (u32, u32, u32) = (40, 24, 4);

/// One piece of work: a part of the image and the samples to take there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub tile: Tile,
    pub samples: Range<u32>,
}

/// A scene ready to render. It never changes: any number of workers may call
/// [`Renderer::render_tile`] on copies made from the same scene and options, and get the same
/// pixels.
pub struct Renderer {
    world: World,
    lens: Lens,
    camera: SceneCamera,
    options: Options,
    /// Correction in stops of the scene and factor of the camera, together.
    exposure: f32,
    level: f32,
    limits: Limits,
}

/// The camera the settings name, else the first one, else a view of the whole model.
pub fn active_camera(scene: &Scene, aspect: f64) -> SceneCamera {
    let named = scene.cameras.iter().find(|c| !scene.settings.camera.is_empty() && c.handle.hex().eq_ignore_ascii_case(scene.settings.camera.trim()));
    named.or(scene.cameras.first()).cloned().unwrap_or_else(|| exterior_camera(scene, aspect))
}

impl Renderer {
    pub fn new(scene: Arc<Scene>, options: Options) -> Result<Renderer, Error> {
        let (w, h) = (options.width, options.height);
        // Checks the size.
        if w.max(h) > crate::film::MAX_SIDE || u64::from(w) * u64::from(h) > crate::film::MAX_PIXELS || w == 0 || h == 0 {
            return Err(Error::Size { width: w, height: h });
        }
        if options.samples == 0 || options.samples > MAX_SAMPLES {
            return Err(Error::Samples(options.samples));
        }
        let aspect = f64::from(w) / f64::from(h);
        let camera = options.camera.clone().unwrap_or_else(|| active_camera(&scene, aspect));
        let world = World::new(&scene, &options);
        if world.accel.triangle_count > MAX_TRIANGLES {
            return Err(Error::TooLarge);
        }
        // A camera squashed flat or beyond reach shows nothing: use an automatic one.
        let far = world.origin + bidcad_geom::Vec3::new(8.0, -12.0, 6.0);
        let (lens, camera) = [camera, exterior_camera(&scene, aspect), look_at("Automatic", far, world.origin, 1.0)]
            .into_iter()
            .find_map(|c| Lens::new(&c, w, h, world.origin).map(|l| (l, c)))
            .ok_or(Error::Camera)?;
        let stops = scene.settings.exposure;
        let stops = if stops.is_finite() { stops.clamp(-20.0, 20.0) as f32 } else { 0.0 };
        let factor = if camera.exposure.is_finite() && camera.exposure > 0.0 { camera.exposure.clamp(1e-6, 1e6) as f32 } else { 1.0 };
        let exposure = bidcad_scene::pattern::det::exp(stops * std::f32::consts::LN_2) * factor;
        let mut r = Renderer { world, lens, camera, options, exposure, level: 1.0, limits: Limits::NONE };
        r.find_level();
        Ok(r)
    }

    /// Render a tiny picture to learn how bright the scene is: single paths may then not exceed
    /// it by orders of magnitude, and sums are kept in its units.
    fn find_level(&mut self) {
        let (w, h, n) = TRIAL;
        let (mut mean, mut log, mut count) = (0f64, 0f64, 0f64);
        for i in 0..w * h {
            let mut l = 0.0;
            for k in 0..n {
                let mut s = Sampler::new(i % w, i / w, k, self.options.seed ^ 0x9e37);
                let (a, b) = s.pair();
                let (o, d) = self.lens.ray(((i % w) as f32 + a) / w as f32, ((i / w) as f32 + b) / h as f32);
                l += self.world.path(o, d, self.lens.pixel * 8.0, Limits::NONE, &mut s).color.lum().min(1e4) / n as f32;
            }
            if l > 0.0 {
                mean += f64::from(l.min(50.0));
                log += f64::from(bidcad_scene::pattern::det::ln(l));
                count += 1.0;
            }
        }
        if count == 0.0 {
            return;
        }
        let middle = bidcad_scene::pattern::det::exp((log / count) as f32);
        let level = (0.5 * middle + 0.5 * (mean / count) as f32).max(1e-6);
        // A power of two, so that dividing by it is exact.
        let bits = level.to_bits() & 0x7f80_0000;
        self.level = f32::from_bits(bits).max(1e-6);
        if self.options.clamp {
            self.limits = Limits { direct: 80.0 * level, bounced: 14.0 * level };
        }
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    /// The camera in use.
    pub fn camera(&self) -> &SceneCamera {
        &self.camera
    }

    /// Radiance that one unit of the film stands for.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// The whole image as work for any number of workers, coarse first: after each round of tiles
    /// every pixel has the same number of samples, so the picture can be shown.
    pub fn jobs(&self) -> Vec<Job> {
        let o = &self.options;
        let mut out = Vec::new();
        let (mut from, mut take) = (0, 1u32);
        while from < o.samples {
            let to = from.saturating_add(take).min(o.samples);
            for y in (0..o.height).step_by(TILE as usize) {
                for x in (0..o.width).step_by(TILE as usize) {
                    out.push(Job { tile: Tile { x, y, width: TILE.min(o.width - x), height: TILE.min(o.height - y) }, samples: from..to });
                }
            }
            from = to;
            take = (from).clamp(1, 16);
        }
        out
    }

    /// Take the given samples of the given pixels. Depends on nothing but its arguments.
    pub fn render_tile(&self, tile: Tile, samples: Range<u32>) -> Result<TileSamples, Error> {
        let inside = tile.x.checked_add(tile.width).is_some_and(|r| r <= self.options.width)
            && tile.y.checked_add(tile.height).is_some_and(|b| b <= self.options.height);
        if !inside || samples.end > MAX_SAMPLES {
            return Err(Error::Tile);
        }
        let mut out = TileSamples::new(tile);
        out.samples = samples.end.saturating_sub(samples.start);
        out.guided = samples.end.min(GUIDE_SAMPLES).saturating_sub(samples.start);
        let (w, h) = (self.options.width as f32, self.options.height as f32);
        let unit = 1.0 / self.level;
        for i in 0..tile.pixels() {
            let (px, py) = (tile.x + i as u32 % tile.width, tile.y + i as u32 / tile.width);
            for k in samples.clone() {
                let mut s = Sampler::new(px, py, k, self.options.seed);
                let (a, b) = s.pair();
                let (o, d) = self.lens.ray((px as f32 + 0.5 + tent(a)) / w, (py as f32 + 0.5 + tent(b)) / h);
                let p = self.world.path(o, d, self.lens.pixel, self.limits, &mut s);
                let color = (p.color * unit).map(|x| if x.is_finite() { x.clamp(0.0, 65_536.0) } else { 0.0 });
                let sample = Sample { color: color.into(), depth: p.depth.clamp(0.0, 1e4), albedo: p.albedo.into(), normal: p.normal.into() };
                out.add(i, &sample, k < GUIDE_SAMPLES);
            }
        }
        Ok(out)
    }

    /// Denoise (when the options say so), expose and tone-map what the film has so far.
    pub fn finish(&self, film: &Film) -> Result<Image, Error> {
        self.develop(film, self.options.denoise)
    }

    /// Like [`Renderer::finish`], choosing whether to denoise: previews may skip it.
    pub fn develop(&self, film: &Film, clean: bool) -> Result<Image, Error> {
        if (film.width, film.height) != (self.options.width, self.options.height) {
            return Err(Error::Tile);
        }
        let light = if clean { denoise::denoise(film) } else { denoise::colors(film) };
        let k = match self.options.exposure {
            Exposure::Fixed => tonemap::FIXED * self.level,
            Exposure::Automatic => {
                let scene: Vec<V3> = light.iter().map(|c| *c * self.level).collect();
                tonemap::automatic(&scene) * self.level
            }
        } * self.exposure;
        let mut rgba = vec![0; light.len() * 4];
        for (out, c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&light) {
            out.copy_from_slice(&tonemap::curve(*c, k));
        }
        Ok(Image { width: film.width, height: film.height, rgba })
    }
}

/// Spread a uniform number over the neighbouring pixels, less and less likely further out.
fn tent(u: f32) -> f32 {
    let w = 0.75;
    if u < 0.5 { w * ((2.0 * u).sqrt() - 1.0) } else { w * (1.0 - (2.0 - 2.0 * u).max(0.0).sqrt()) }
}

/// Render the whole image, on `options.threads` cores where there are threads. `progress` gets
/// the finished share, 0 to 1, now and then, and stops the render by returning false.
pub fn render(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync)) -> Result<Image, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = options.threads.clamp(1, 256);
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|_| Error::Threads)?;
        pool.install(|| render_here(scene, options, progress))
    }
    #[cfg(target_arch = "wasm32")]
    render_here(scene, options, progress)
}

fn render_here(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync)) -> Result<Image, Error> {
    if !progress(0.0) {
        return Err(Error::Cancelled);
    }
    let r = Renderer::new(scene, options)?;
    let mut film = Film::new(r.options.width, r.options.height)?;
    let jobs = r.jobs();
    let total = jobs.iter().map(work).sum::<u64>().max(1);
    let mut done = 0;
    for batch in jobs.chunks(64) {
        #[cfg(not(target_arch = "wasm32"))]
        let parts: Vec<_> = {
            use rayon::prelude::*;
            batch.par_iter().map(|j| r.render_tile(j.tile, j.samples.clone())).collect()
        };
        #[cfg(target_arch = "wasm32")]
        let parts: Vec<_> = batch.iter().map(|j| r.render_tile(j.tile, j.samples.clone())).collect();
        for p in parts {
            film.merge(&p?)?;
        }
        done += batch.iter().map(work).sum::<u64>();
        if !progress((done as f64 / total as f64) as f32) {
            return Err(Error::Cancelled);
        }
    }
    r.finish(&film)
}

fn work(j: &Job) -> u64 {
    j.tile.pixels() as u64 * u64::from(j.samples.end - j.samples.start)
}

impl Options {
    /// Size and samples of the drawing's render settings.
    pub fn from_scene(scene: &Scene) -> Options {
        let s = &scene.settings;
        Options { width: s.width, height: s.height, samples: s.samples, ..Options::default() }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            width: 1600,
            height: 900,
            samples: 128,
            seed: 1,
            max_bounces: 12,
            camera: None,
            exposure: Exposure::Automatic,
            environment: Environment::Daylight,
            denoise: true,
            clamp: true,
            threads: 4,
        }
    }
}
