//! The renderer: progressive tiles for workers, and whole images on native targets.

use std::ops::Range;
use std::sync::Arc;

use bidcad_doc::Grade3d;
use bidcad_scene::picture_looks::whole;
use bidcad_scene::{Scene, SceneCamera};

use crate::accel::Accel;
use crate::bytes::{scene_from_bytes, scene_to_bytes};
use crate::camera::{Lens, exterior_camera, look_at};
use crate::conduct::{Conductor, tiles};
use crate::denoise::Noisy;
use crate::film::{Film, GUIDE_SAMPLES, MAX_SAMPLES, SUMS, Sample, Tile, TileSamples};
use crate::finish::{self, Darkroom, Light};
use crate::flat::{Reader, Source, Writer, words};
use crate::lights::Outlook;
use crate::math::V3;
use crate::memory::{Memory, Patch, Spot};
use crate::sampler::Sampler;
use crate::tonemap;
use crate::tracer::{BRANCHES, Limits, Path, Work, World};
use crate::{Environment, Error, Exposure, Image, Lamps, Options, balance, denoise};

/// Pixels along one side of the tiles of [`Renderer::jobs`].
pub const TILE: u32 = 32;
/// A tile is never clean with fewer samples, and is when its tones are this certain. The denoiser
/// evens out several times as much.
pub(crate) const SURE_SAMPLES: u32 = 16;
const CLEAN: f32 = 0.012;
const CLEAN_ENOUGH_ALONE: f32 = 0.004;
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

impl Job {
    pub(crate) fn paths(&self) -> u64 {
        self.tile.pixels() as u64 * u64::from(self.samples.end.saturating_sub(self.samples.start))
    }
}

/// A scene ready to render. It never changes: any number of workers may call
/// [`Renderer::render_tile`] on copies made from the same scene and options, and get the same
/// pixels.
///
/// Making one takes a second or two for a furnished house, and much memory: [`Renderer::write`]
/// gives what came out of it, a fraction of that, and [`Renderer::open`] takes it into use in
/// other workers without that work.
pub struct Renderer {
    world: World,
    /// The scene without its triangles.
    base: Scene,
    limits: Limits,
    developer: Developer,
}

/// What turns samples into the picture: all that is needed where the parts are gathered.
#[derive(Clone)]
pub struct Developer {
    lens: Lens,
    camera: SceneCamera,
    options: Options,
    /// Correction in stops of the scene and factor of the camera, together.
    exposure: f32,
    level: f32,
    /// The camera stands under a roof.
    indoors: bool,
    /// The windows of the building, for a camera inside.
    windows: Vec<Outlook>,
    /// What is done with the light of the finished picture.
    grade: Grade3d,
}

/// What [`Renderer::write`] begins with.
const MAGIC: u32 = u32::from_le_bytes(*b"BCRP");
const VERSION: u32 = 2;
/// Most windows a file may name.
const MAX_WINDOWS: usize = 4096;

/// The camera the settings name, else the first one, else a view of the whole model.
pub fn active_camera(scene: &Scene, aspect: f64) -> SceneCamera {
    let named = scene.cameras.iter().find(|c| !scene.settings.camera.is_empty() && c.handle.hex().eq_ignore_ascii_case(scene.settings.camera.trim()));
    named.or(scene.cameras.first()).cloned().unwrap_or_else(|| exterior_camera(scene, aspect))
}

impl Developer {
    fn new(scene: &Scene, options: &Options, camera: SceneCamera) -> Result<Developer, Error> {
        let (w, h) = (options.width, options.height);
        let stops = scene.settings.exposure;
        let stops = if stops.is_finite() { stops.clamp(-20.0, 20.0) as f32 } else { 0.0 };
        let factor = if camera.exposure.is_finite() && camera.exposure > 0.0 { camera.exposure.clamp(1e-6, 1e6) as f32 } else { 1.0 };
        let exposure = bidcad_scene::pattern::det::exp(stops * std::f32::consts::LN_2) * factor;
        // A camera squashed flat or beyond reach shows nothing: use an automatic one.
        let origin = World::origin(scene);
        let far = origin + bidcad_geom::Vec3::new(8.0, -12.0, 6.0);
        let (lens, camera) = [camera, exterior_camera(scene, f64::from(w) / f64::from(h)), look_at("Automatic", far, origin, 1.0)]
            .into_iter()
            .find_map(|c| Lens::new(&c, w, h, origin).map(|l| (l, c)))
            .ok_or(Error::Camera)?;
        Ok(Developer {
            lens,
            camera,
            options: options.clone(),
            exposure,
            level: 1.0,
            indoors: false,
            windows: Vec::new(),
            grade: scene.settings.grade.clone(),
        })
    }

    /// The first part of what [`Renderer::write`] wrote.
    pub fn open(source: &mut dyn Source, options: Options) -> Result<Developer, Error> {
        check(&options)?;
        Ok(Developer::read(&mut Reader::new(source), options)?.0)
    }

    fn read(r: &mut Reader, options: Options) -> Result<(Developer, Scene, f32), Error> {
        if (r.u32()?, r.u32()?) != (MAGIC, VERSION) {
            return Err(Error::Bytes("not a prepared scene"));
        }
        let base = scene_from_bytes(&r.bytes()?)?;
        let camera = base.cameras.first().cloned().ok_or(Error::Camera)?;
        let mut d = Developer::new(&base, &options, camera)?;
        d.level = r.f32()?;
        let limit = r.f32()?;
        if !(d.level > 0.0 && d.level.is_finite() && limit >= 0.0 && limit.is_finite()) {
            return Err(Error::Bytes("not a prepared scene"));
        }
        d.indoors = r.u32()? == 1;
        let n = r.count()?.min(MAX_WINDOWS);
        d.windows = r.list::<48, _>(n, |b| Outlook::from_numbers(words::<12, 48>(b).map(f32::from_bits)))?;
        Ok((d, base, limit))
    }

    pub fn options(&self) -> &Options {
        &self.options
    }
}

fn check(o: &Options) -> Result<(), Error> {
    let (w, h) = (o.width, o.height);
    if w.max(h) > crate::film::MAX_SIDE || u64::from(w) * u64::from(h) > crate::film::MAX_PIXELS || w == 0 || h == 0 {
        return Err(Error::Size { width: w, height: h });
    }
    if o.samples == 0 || o.samples > MAX_SAMPLES { Err(Error::Samples(o.samples)) } else { Ok(()) }
}

impl Renderer {
    pub fn new(scene: Arc<Scene>, options: Options) -> Result<Renderer, Error> {
        Renderer::prepare(&scene, options, &mut |_| ())
    }

    /// Like [`Renderer::new`]; `done` hears the finished share now and then, 0 to 1.
    pub fn prepare(scene: &Scene, options: Options, done: &mut dyn FnMut(f32)) -> Result<Renderer, Error> {
        check(&options)?;
        let aspect = f64::from(options.width) / f64::from(options.height);
        let camera = options.camera.clone().unwrap_or_else(|| active_camera(scene, aspect));
        let mut developer = Developer::new(scene, &options, camera)?;
        let mut world = World::new(scene, &options, None, &mut |k| done(0.9 * k));
        world.eye = developer.eye();
        if world.accel.triangle_count > MAX_TRIANGLES {
            return Err(Error::TooLarge);
        }
        developer.indoors = world.covered(developer.camera.transform.apply(bidcad_geom::Vec3::ZERO));
        if developer.indoors {
            developer.windows = world.outlooks();
        }
        world.branches = developer.branches();
        let mut base = Scene { meshes: Vec::new(), nodes: Vec::new(), cameras: vec![developer.camera.clone()], ..scene.clone() };
        base.settings.camera.clear();
        let mut r = Renderer { world, base, developer, limits: Limits::NONE };
        done(0.92);
        r.find_level();
        done(1.0);
        Ok(r)
    }

    /// What [`Renderer::open`] needs, piece by piece.
    pub fn write(&self, out: &mut dyn FnMut(&[u8])) {
        let mut w = Writer::new(out);
        w.u32s(&[MAGIC, VERSION]);
        let base = scene_to_bytes(&self.base);
        w.count(base.len());
        w.bytes(&base);
        let d = &self.developer;
        w.f32s(&[d.level, self.limits.level]);
        w.u32(u32::from(d.indoors));
        let windows = d.windows.get(..MAX_WINDOWS).unwrap_or(&d.windows);
        w.count(windows.len());
        windows.iter().for_each(|o| w.f32s(&o.numbers()));
        self.world.accel.write(&mut w);
        w.end();
    }

    /// A renderer from what another one with the same options wrote.
    pub fn open(source: &mut dyn Source, options: Options) -> Result<Renderer, Error> {
        check(&options)?;
        let mut r = Reader::new(source);
        let (developer, base, level) = Developer::read(&mut r, options)?;
        let accel = Accel::read(&mut r)?;
        let mut world = World::new(&base, &developer.options, Some(accel), &mut |_| ());
        world.eye = developer.eye();
        world.branches = developer.branches();
        let limits = if level > 0.0 { Limits::of(level) } else { Limits::NONE };
        Ok(Renderer { world, base, limits, developer })
    }

    /// Render a tiny picture to learn how bright the scene is: single paths may then not exceed
    /// it by orders of magnitude, and sums are kept in its units.
    fn find_level(&mut self) {
        let (w, h, n) = TRIAL;
        let (mut mean, mut log, mut count) = (0f64, 0f64, 0f64);
        let mut work = Work::new();
        let lens = &self.developer.lens;
        for i in 0..w * h {
            let mut l = 0.0;
            for k in 0..n {
                let mut s = Sampler::new(i % w, i / w, k, self.developer.options.seed ^ 0x9e37);
                let (a, b) = s.pair();
                let (o, d) = lens.ray(((i % w) as f32 + a) / w as f32, ((i / w) as f32 + b) / h as f32);
                l += self.world.path(&mut work, o, d, lens.pixel * 8.0, Limits::NONE, &mut s).color.lum().min(1e4) / n as f32;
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
        self.developer.level = f32::from_bits(bits).max(1e-6);
        if self.developer.options.clamp {
            self.limits = Limits::of(level);
        }
    }

    pub fn options(&self) -> &Options {
        &self.developer.options
    }

    /// The camera in use.
    pub fn camera(&self) -> &SceneCamera {
        &self.developer.camera
    }

    /// What makes the picture of the parts.
    pub fn developer(&self) -> &Developer {
        &self.developer
    }

    /// Radiance that one unit of the film stands for.
    pub fn level(&self) -> f32 {
        self.developer.level
    }
}

impl Developer {
    fn branches(&self) -> u32 {
        if self.indoors { BRANCHES.0 } else { BRANCHES.1 }
    }

    /// Where the camera stands, as the tracer counts.
    pub(crate) fn eye(&self) -> V3 {
        self.lens.eye()
    }

    /// The whole image as work for any number of workers, coarse first: after each round of tiles
    /// every pixel has the same number of samples, so the picture can be shown.
    pub fn jobs(&self) -> Vec<Job> {
        let o = &self.options;
        let mut out = Vec::new();
        let (mut from, mut take) = (0, 1u32);
        while from < o.samples {
            let to = from.saturating_add(take).min(o.samples);
            out.extend(tiles(o.width, o.height).map(|tile| Job { tile, samples: from..to }));
            from = to;
            take = (from).clamp(1, 16);
        }
        out
    }

    /// Whether a job is still worth doing, with [`Options::adaptive`]: tiles that are clean need no
    /// more samples. To get the same picture everywhere, ask when the film has all jobs with
    /// earlier samples and none of this round.
    pub fn needed(&self, film: &Film, job: &Job) -> bool {
        let clean = if self.options.denoise { CLEAN } else { CLEAN_ENOUGH_ALONE };
        !self.options.adaptive || job.samples.start < SURE_SAMPLES || film.noise(&job.tile) > clean
    }

    /// Denoise (when the options say so), expose and tone-map what the film has so far.
    pub fn finish(&self, film: &Film) -> Result<Image, Error> {
        self.develop(film, self.options.denoise)
    }

    /// How much of every pixel looks out of the building through a window, or at the sky, for a
    /// camera inside; nothing for one outside.
    fn outside(&self, film: &Film) -> Vec<f32> {
        if !self.indoors {
            return Vec::new();
        }
        let (w, h) = (film.width as usize, film.height as usize);
        let mut out = vec![0f32; w * h];
        denoise::rows(&mut out, w, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let i = y * w + x;
                let n = f64::from(film.counts.get(i).map_or(1, |c| c[0].max(1)));
                let far = (film.sums.get(i * SUMS + SUMS - 1).copied().unwrap_or(0.0) / n) as f32;
                for (a, b) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let (o, d) = self.lens.ray((x as f32 + a) / w as f32, (y as f32 + b) / h as f32);
                    if far > 5e3 || self.windows.iter().any(|p| p.crossed(o, d, far)) {
                        *out += 0.25;
                    }
                }
            }
        });
        out
    }

    /// Like [`Developer::finish`], choosing whether to denoise: previews may skip it.
    pub fn develop(&self, film: &Film, clean: bool) -> Result<Image, Error> {
        Ok(self.picture(film, self.clean(film, clean)?))
    }

    fn clean(&self, film: &Film, clean: bool) -> Result<Vec<V3>, Error> {
        if (film.width, film.height) != (self.options.width, self.options.height) {
            return Err(Error::Tile);
        }
        Ok(if clean { Noisy::of(film, 0..film.height).cleaned(0..film.height as usize) } else { denoise::colors(film) })
    }

    /// The picture of the light of a film of any size.
    pub(crate) fn picture(&self, film: &Film, mut light: Vec<V3>) -> Image {
        let k = self.expose(film, &mut light);
        let (width, height) = (film.width, film.height);
        if !whole(&self.grade).is_plain() {
            let kept = self.keep(film, &light, k);
            return Image { width, height, rgba: Darkroom::new(kept).picture(&self.grade, 0) };
        }
        let mut rgba = vec![0; light.len() * 4];
        for (out, c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&light) {
            out.copy_from_slice(&tonemap::curve(*c, k));
        }
        Image { width, height, rgba }
    }

    /// Balance the light; the factor that exposes it.
    fn expose(&self, film: &Film, light: &mut [V3]) -> f32 {
        let settings = balance::Settings {
            white: self.options.white_balance,
            even: self.options.even_light && self.options.exposure == Exposure::Automatic,
            indoors: self.indoors,
        };
        let (surfaces, outside) = (denoise::surfaces(film), self.outside(film));
        balance::balance(light, &surfaces, &outside, film.width as usize, &settings);
        let k = match self.options.exposure {
            Exposure::Fixed => tonemap::FIXED * self.level,
            Exposure::Automatic => {
                let scene: Vec<V3> = light.iter().map(|c| *c * self.level).collect();
                let room = self.indoors.then(|| tonemap::for_a_room(&scene, &surfaces, &outside)).flatten();
                room.unwrap_or_else(|| tonemap::automatic(&scene)) * self.level
            }
        };
        k * self.exposure
    }

    fn keep(&self, film: &Film, light: &[V3], k: f32) -> Light {
        Light::new(film.width, film.height, |i| {
            let n = f64::from(film.counts.get(i).map_or(1, |c| c[0].max(1)));
            let far = (film.sums.get(i * SUMS + SUMS - 1).copied().unwrap_or(1e4 * n) / n) as f32;
            (light.get(i).copied().unwrap_or_default() * k, finish::covered(far))
        })
    }

    /// The light of the picture of [`Developer::develop`], to be made into pictures later.
    pub fn light(&self, film: &Film, clean: bool) -> Result<Light, Error> {
        Ok(self.kept(film, self.clean(film, clean)?))
    }

    pub(crate) fn kept(&self, film: &Film, mut light: Vec<V3>) -> Light {
        let k = self.expose(film, &mut light);
        self.keep(film, &light, k)
    }

    /// What is done with the light of the pictures.
    pub fn grade(&self) -> &Grade3d {
        &self.grade
    }

    pub fn set_grade(&mut self, g: Grade3d) {
        self.grade = g;
    }
}

impl Renderer {
    /// Take the given samples of the given pixels. Depends on nothing but its arguments.
    pub fn render_tile(&self, tile: Tile, samples: Range<u32>) -> Result<TileSamples, Error> {
        let Developer { lens, options, level, .. } = &self.developer;
        let inside = tile.x.checked_add(tile.width).is_some_and(|r| r <= options.width)
            && tile.y.checked_add(tile.height).is_some_and(|b| b <= options.height);
        if !inside || samples.end > MAX_SAMPLES {
            return Err(Error::Tile);
        }
        let mut out = TileSamples::new(tile);
        out.samples = samples.end.saturating_sub(samples.start);
        out.guided = samples.end.min(GUIDE_SAMPLES).saturating_sub(samples.start);
        let (w, h) = (options.width as f32, options.height as f32);
        let mut work = Work::new();
        work.remember = !self.world.memory.is_empty();
        for i in 0..tile.pixels() {
            let (px, py) = (tile.x + i as u32 % tile.width, tile.y + i as u32 / tile.width);
            for k in samples.clone() {
                let mut s = Sampler::new(px, py, k, options.seed);
                let (a, b) = s.pair();
                let (o, d) = lens.blurred((px as f32 + 0.5 + tent(a)) / w, (py as f32 + 0.5 + tent(b)) / h, &mut s);
                let p = self.world.path(&mut work, o, d, lens.pixel, self.limits, &mut s);
                out.add(i, &sample(&p, 1.0 / level), k < GUIDE_SAMPLES);
            }
        }
        Ok(out)
    }

    /// A part of a small picture with one sample per pixel, and where its paths could have ended.
    pub(crate) fn sketch(&self, tile: Tile, width: u32, height: u32) -> Result<(TileSamples, Vec<Spot>), Error> {
        let Developer { lens, options, level, .. } = &self.developer;
        let inside = tile.x.checked_add(tile.width).is_some_and(|r| r <= width.min(options.width))
            && tile.y.checked_add(tile.height).is_some_and(|b| b <= height.min(options.height));
        if !inside {
            return Err(Error::Tile);
        }
        let mut out = TileSamples::new(tile);
        (out.samples, out.guided) = (1, 1);
        let mut work = Work::new();
        work.spots = Some(Vec::new());
        let pixel = lens.pixel * options.width as f32 / width as f32;
        for i in 0..tile.pixels() {
            let (px, py) = (tile.x + i as u32 % tile.width, tile.y + i as u32 / tile.width);
            let mut s = Sampler::new(px, py, 0, options.seed ^ 0x51ab_7f03);
            let (a, b) = s.pair();
            let (o, d) = lens.ray((px as f32 + a) / width as f32, (py as f32 + b) / height as f32);
            let p = self.world.path(&mut work, o, d, pixel, self.limits, &mut s);
            out.add(i, &sample(&p, 1.0 / level), true);
        }
        Ok((out, work.spots.unwrap_or_default()))
    }

    /// The light of patches, from so many paths each.
    pub(crate) fn light(&self, patches: &[Patch], paths: u32) -> Vec<V3> {
        let paths = paths.min(1 << 12);
        let mut work = Work::new();
        let Developer { lens, options, .. } = &self.developer;
        let mean = |p: &Patch| {
            let mut sum = V3::ZERO;
            let (a, b) = p.seed();
            for k in 0..if p.places.is_empty() { 0 } else { paths } {
                let mut s = Sampler::new(a, b, k, options.seed);
                if let Some(at) = p.places.get(k as usize % p.places.len()) {
                    let l = self.world.light_at(&mut work, at, lens.pixel, self.limits, &mut s);
                    sum += if l.is_finite() { l } else { V3::ZERO };
                }
            }
            sum * (1.0 / paths.max(1) as f32)
        };
        patches.iter().map(mean).collect()
    }

    pub(crate) fn set_memory(&mut self, m: Memory) {
        self.world.memory = m;
    }

    /// See [`Developer::jobs`].
    pub fn jobs(&self) -> Vec<Job> {
        self.developer.jobs()
    }

    /// See [`Developer::needed`].
    pub fn needed(&self, film: &Film, job: &Job) -> bool {
        self.developer.needed(film, job)
    }

    /// See [`Developer::finish`].
    pub fn finish(&self, film: &Film) -> Result<Image, Error> {
        self.developer.finish(film)
    }
}

fn sample(p: &Path, unit: f32) -> Sample {
    let color = (p.color * unit).map(|x| if x.is_finite() { x.clamp(0.0, 65_536.0) } else { 0.0 });
    Sample { color: color.into(), depth: p.depth.clamp(0.0, 1e4), albedo: p.albedo.into(), normal: p.normal.into() }
}

/// Spread a uniform number over the neighbouring pixels, less and less likely further out.
fn tent(u: f32) -> f32 {
    let w = 0.75;
    if u < 0.5 { w * ((2.0 * u).sqrt() - 1.0) } else { w * (1.0 - (2.0 - 2.0 * u).max(0.0).sqrt()) }
}

/// Render the whole image, on `options.threads` cores where there are threads. `progress` gets
/// the finished share, 0 to 1, now and then, and stops the render by returning false.
pub fn render(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync)) -> Result<Image, Error> {
    let denoise = options.denoise;
    here(options, move |o| Ok(trace(scene, o, progress)?.image(denoise)))
}

/// The light of the picture [`render`] makes: any number of pictures can be made of it
/// ([`Darkroom`]) without tracing again.
pub fn render_light(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync)) -> Result<Light, Error> {
    let denoise = options.denoise;
    here(options, move |o| Ok(trace(scene, o, progress)?.light(denoise)))
}

/// With as many threads as the options say.
fn here<T: Send>(options: Options, work: impl FnOnce(Options) -> Result<T, Error> + Send) -> Result<T, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = options.threads.clamp(1, 256);
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|_| Error::Threads)?;
        pool.install(|| work(options))
    }
    #[cfg(target_arch = "wasm32")]
    work(options)
}

fn trace(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync)) -> Result<Conductor, Error> {
    if !progress(0.0) {
        return Err(Error::Cancelled);
    }
    let mut r = Renderer::new(scene, options)?;
    let mut c = Conductor::new(r.developer().clone())?;
    loop {
        let round = c.next_round()?;
        if let Some(l) = &round.light {
            r.remember(l)?;
        }
        if round.tasks.is_empty() {
            return Ok(c);
        }
        for batch in round.tasks.chunks(64) {
            #[cfg(not(target_arch = "wasm32"))]
            let parts: Vec<_> = {
                use rayon::prelude::*;
                batch.par_iter().map(|t| r.work(c.filled(t))).collect()
            };
            #[cfg(target_arch = "wasm32")]
            let parts: Vec<_> = batch.iter().map(|t| r.work(c.filled(t))).collect();
            for p in parts {
                c.merge(p?)?;
            }
            if !progress(c.progress()) {
                return Err(Error::Cancelled);
            }
        }
    }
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
            lamps: Lamps::Balanced,
            white_balance: 0.8,
            even_light: true,
            denoise: true,
            adaptive: true,
            remember: true,
            clamp: true,
            threads: 4,
        }
    }
}
