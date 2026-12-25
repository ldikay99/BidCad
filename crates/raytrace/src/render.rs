//! The renderer: progressive tiles for workers, and whole images on native targets.

use std::ops::Range;
use std::sync::Arc;

use bidcad_doc::Grade3d;
use bidcad_scene::picture_looks::whole;
use bidcad_scene::{Scene, SceneCamera};

use crate::accel::Accel;
use crate::balance::{self, Balance};
use crate::bytes::{scene_from_bytes, scene_to_bytes};
use crate::camera::{Lens, exterior_camera, look_at};
use crate::conduct::{Conductor, tiles};
use crate::denoise::Noisy;
use crate::film::{Film, GUIDE_SAMPLES, MAX_SAMPLES, SUMS, Sample, Tile, TileSamples};
use crate::finish::{self, Darkroom, Light, Strips};
use crate::flat::{Reader, Source, Writer, words};
use crate::lights::Outlook;
use crate::math::V3;
use crate::memory::{Memory, Patch, Spot};
use crate::sampler::Sampler;
use crate::tonemap::{self, Seen};
use crate::tracer::{BRANCHES, Limits, Path, Work, World};
use crate::{Environment, Error, Exposure, Image, Lamps, Options, denoise};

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
/// Most pixels that the light of a picture is measured on. Of larger pictures it is every second one, or every
/// third, along both sides.
const MEASURED: usize = 1 << 22;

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
    if w.max(h) > crate::film::MAX_SIDE || w == 0 || h == 0 {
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
        self.jobs_of(0..self.options.height)
    }

    /// Those of some rows; the first must be one of a tile.
    pub(crate) fn jobs_of(&self, rows: Range<u32>) -> Vec<Job> {
        let o = &self.options;
        let mut out = Vec::new();
        let (mut from, mut take) = (0, 1u32);
        while from < o.samples {
            let to = from.saturating_add(take).min(o.samples);
            let tiles = tiles(o.width, rows.end.saturating_sub(rows.start)).map(|t| Tile { y: t.y + rows.start, ..t });
            out.extend(tiles.map(|tile| Job { tile, samples: from..to }));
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

    /// How much of a pixel of the film looks out of the building through a window, or at the sky, for a
    /// camera inside; nothing for one outside.
    fn outside(&self, film: &Film, x: usize, y: usize) -> f32 {
        if !self.indoors {
            return 0.0;
        }
        let far = depth(film, film.at(x, y), 0.0);
        let mut out = 0.0;
        for (a, b) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let (o, d) = self.lens.ray((x as f32 + a) / film.width as f32, (y as f32 + b) / film.whole as f32);
            if far > 5e3 || self.windows.iter().any(|p| p.crossed(o, d, far)) {
                out += 0.25;
            }
        }
        out
    }

    /// What the light is measured on, of some rows of the film without noise: [`step`] pixels apart.
    pub(crate) fn seen(&self, film: &Film, light: &[V3], part: Range<u32>) -> Vec<Seen> {
        let (w, step) = (film.width as usize, step(film.width, film.whole));
        let (from, across) = ((part.start as usize).next_multiple_of(step), w.div_ceil(step));
        let mut out = vec![Seen::default(); (part.end as usize).saturating_sub(from).div_ceil(step) * across];
        denoise::rows(&mut out, across, |row, out| {
            let y = from + row * step;
            for (i, o) in out.iter_mut().enumerate() {
                let x = i * step;
                *o = Seen {
                    light: light.get((y - part.start as usize) * w + x).copied().unwrap_or_default(),
                    surface: denoise::surface(film, film.at(x, y)),
                    outside: self.outside(film, x, y),
                };
            }
        });
        out
    }

    /// Like [`Developer::finish`], choosing whether to denoise: previews may skip it.
    pub fn develop(&self, film: &Film, clean: bool) -> Result<Image, Error> {
        Ok(self.picture(film, self.clean(film, clean)?))
    }

    fn clean(&self, film: &Film, clean: bool) -> Result<Vec<V3>, Error> {
        if (film.width, film.height, film.whole) != (self.options.width, self.options.height, self.options.height) {
            return Err(Error::Tile);
        }
        Ok(if clean { Noisy::of(film, 0..film.height).cleaned(0..film.height as usize) } else { denoise::colors(film) })
    }

    /// The picture of the light of a film of any size.
    pub(crate) fn picture(&self, film: &Film, light: Vec<V3>) -> Image {
        let (light, k) = self.exposed(film, light);
        let (width, height) = (film.width, film.height);
        if !self.is_plain() {
            let kept = keep(film, &light, k);
            return Image { width, height, rgba: Darkroom::new(kept).picture(&self.grade, 0) };
        }
        let mut rgba = vec![0; light.len() * 4];
        for (out, c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&light) {
            out.copy_from_slice(&tonemap::curve(*c, k));
        }
        Image { width, height, rgba }
    }

    /// The light becomes a picture by the film alone.
    pub(crate) fn is_plain(&self) -> bool {
        whole(&self.grade).is_plain()
    }

    /// The numbers that balance and expose a picture of this size, from what [`Developer::seen`] gave of all its
    /// rows, and that light balanced.
    pub(crate) fn look(&self, seen: &[Seen], width: u32, height: u32) -> (Look, Vec<V3>) {
        let settings = balance::Settings {
            white: self.options.white_balance,
            even: self.options.even_light && self.options.exposure == Exposure::Automatic,
            indoors: self.indoors,
        };
        let step = step(width, height);
        let (balance, light) = Balance::measure(seen, (width as usize).div_ceil(step), step, &settings);
        let k = match self.options.exposure {
            Exposure::Fixed => tonemap::FIXED * self.level,
            Exposure::Automatic => {
                let scene: Vec<V3> = light.iter().map(|c| *c * self.level).collect();
                let room = self.indoors.then(|| tonemap::for_a_room(&scene, seen)).flatten();
                room.unwrap_or_else(|| tonemap::automatic(&scene)) * self.level
            }
        };
        (Look { balance, k: k * self.exposure }, light)
    }

    /// Balance the light; the factor that exposes it.
    fn exposed(&self, film: &Film, mut light: Vec<V3>) -> (Vec<V3>, f32) {
        let seen = self.seen(film, &light, 0..film.height);
        let (look, same) = self.look(&seen, film.width, film.height);
        if same.len() == light.len() {
            return (same, look.k);
        }
        drop((seen, same));
        denoise::rows(&mut light, film.width as usize, |y, row| {
            for (x, c) in row.iter_mut().enumerate() {
                *c = look.balance.apply(x, y, *c, self.outside(film, x, y));
            }
        });
        (light, look.k)
    }

    /// The light of the picture of [`Developer::develop`], to be made into pictures later.
    pub fn light(&self, film: &Film, clean: bool) -> Result<Light, Error> {
        Ok(self.kept(film, self.clean(film, clean)?))
    }

    pub(crate) fn kept(&self, film: &Film, light: Vec<V3>) -> Light {
        let (light, k) = self.exposed(film, light);
        keep(film, &light, k)
    }

    /// Rows of the film without noise, before the picture is exposed: [`RAW`] bytes a pixel, for [`Look`].
    pub(crate) fn raw(&self, film: &Film, light: &[V3], part: Range<u32>) -> Vec<u8> {
        let w = film.width as usize;
        let mut out = vec![[0u8; RAW]; light.len()];
        denoise::rows(&mut out, w, |row, out| {
            let y = part.start as usize + row;
            for (x, (o, c)) in out.iter_mut().zip(light.get(row * w..).unwrap_or_default()).enumerate() {
                let covered = finish::half(finish::covered(depth(film, film.at(x, y), 1e4)));
                let words = [c.x.to_bits(), c.y.to_bits(), c.z.to_bits(), u32::from(covered) | ((self.outside(film, x, y) * 4.0) as u32) << 16];
                o.as_chunks_mut::<4>().0.iter_mut().zip(words).for_each(|(o, w)| *o = w.to_le_bytes());
            }
        });
        out.into_flattened()
    }

    /// What is done with the light of the pictures.
    pub fn grade(&self) -> &Grade3d {
        &self.grade
    }

    pub fn set_grade(&mut self, g: Grade3d) {
        self.grade = g;
    }
}

/// Bytes of a pixel that waits for the rest of its picture: its light, how much of it shows something (half a
/// float), and how many quarters of it are outside.
pub const RAW: usize = 16;

/// How the light of one picture is balanced and exposed.
pub(crate) struct Look {
    balance: Balance,
    k: f32,
}

impl Look {
    /// Rows from `first` on of what [`Developer::raw`] made: `f` for every pixel with its light, balanced but not
    /// exposed, the factor that exposes it, and how much of it shows something.
    pub(crate) fn rows<T: Send + Clone + Default>(&self, raw: &[u8], width: u32, first: u32, f: impl Fn(V3, f32, u16) -> T + Sync + Send) -> Vec<T> {
        let w = width.max(1) as usize;
        let raw = raw.as_chunks::<RAW>().0;
        let mut out = vec![T::default(); raw.len()];
        denoise::rows(&mut out, w, |row, out| {
            for (x, (o, b)) in out.iter_mut().zip(raw.get(row * w..).unwrap_or_default()).enumerate() {
                let [r, g, b, rest] = words::<4, RAW>(b);
                let light = V3::from([r, g, b].map(f32::from_bits));
                let outside = (rest >> 16) as f32 * 0.25;
                *o = f(self.balance.apply(x, first as usize + row, light, outside), self.k, rest as u16);
            }
        });
        out
    }
}

/// How far apart the pixels are that a picture of this size is measured on.
fn step(width: u32, height: u32) -> usize {
    let mut n = 1;
    while (width as usize).div_ceil(n) * (height as usize).div_ceil(n) > MEASURED {
        n += 1;
    }
    n
}

/// How far away what a pixel of the film shows is on average; `none` where it holds no such pixel.
fn depth(film: &Film, i: usize, none: f64) -> f32 {
    let n = f64::from(film.counts.get(i).map_or(1, |c| c[0].max(1)));
    (film.sums.get(i * SUMS + SUMS - 1).copied().unwrap_or(none * n) / n) as f32
}

fn keep(film: &Film, light: &[V3], k: f32) -> Light {
    Light::new(film.width, film.height, |i| (light.get(i).copied().unwrap_or_default() * k, finish::covered(depth(film, i, 1e4))))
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
    here(options, move |o| image(scene, o, progress, IN_ONE_PIECE))
}

fn image(scene: Arc<Scene>, o: Options, progress: &(dyn Fn(f32) -> bool + Sync), in_one_piece: u32) -> Result<Image, Error> {
    let (width, height, denoise) = (o.width, o.height, o.denoise);
    let (c, raw) = trace(scene, o, progress, in_one_piece)?;
    if raw.is_empty() {
        return Ok(c.image(denoise));
    }
    let grade = c.developer().grade().clone();
    let mut strips = Strips::new(width, height, false);
    let graded = c.graded();
    if graded && Strips::surveys(&grade) {
        in_strips(&raw, width).for_each(|(y, r)| strips.survey(&c.rows(y, r)));
    }
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for (y, r) in in_strips(&raw, width) {
        rgba.extend(if graded { strips.picture(&c.rows(y, r), &grade, 0) } else { c.plain(y, r) });
    }
    Ok(Image { width, height, rgba })
}

/// A few rows at a time of what [`Conductor::finished`] gave, each with the first of them.
fn in_strips(raw: &[u8], width: u32) -> impl Iterator<Item = (u32, &[u8])> {
    const ROWS: usize = 128;
    raw.chunks(ROWS * width as usize * RAW).enumerate().map(|(i, r)| ((i * ROWS) as u32, r))
}

/// The light of the picture [`render`] makes: any number of pictures can be made of it
/// ([`Darkroom`]) without tracing again.
pub fn render_light(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync)) -> Result<Light, Error> {
    here(options, move |o| light(scene, o, progress, IN_ONE_PIECE))
}

fn light(scene: Arc<Scene>, o: Options, progress: &(dyn Fn(f32) -> bool + Sync), in_one_piece: u32) -> Result<Light, Error> {
    let (width, height, denoise) = (o.width, o.height, o.denoise);
    let (c, raw) = trace(scene, o, progress, in_one_piece)?;
    if raw.is_empty() {
        return Ok(c.light(denoise));
    }
    let mut bytes = Vec::with_capacity(raw.len() / 2);
    in_strips(&raw, width).for_each(|(y, r)| bytes.extend(c.rows(y, r)));
    drop(raw);
    Light::from_bytes(width, height, &bytes).ok_or(Error::Size { width, height })
}

/// Pixels of a picture that is gathered in one piece. A larger one is made in parts of half as many: it is the
/// same picture and takes a tenth of the memory.
const IN_ONE_PIECE: u32 = 12_000_000;
/// Most pixels of a picture that is made here as a whole: A0 at 300 dpi. While it is made it takes [`RAW`] bytes
/// for each.
const AT_MOST: u64 = 150_000_000;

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

/// All the work of a picture. The bytes are what is finished of one made in parts ([`Conductor::finished`]).
fn trace(scene: Arc<Scene>, options: Options, progress: &(dyn Fn(f32) -> bool + Sync), in_one_piece: u32) -> Result<(Conductor, Vec<u8>), Error> {
    let (width, height) = (options.width, options.height);
    if u64::from(width) * u64::from(height) > AT_MOST {
        return Err(Error::Size { width, height });
    }
    if !progress(0.0) {
        return Err(Error::Cancelled);
    }
    let mut r = Renderer::new(scene, options)?;
    let (developer, o) = (r.developer().clone(), &r.developer().options);
    let large = u64::from(o.width) * u64::from(o.height) > u64::from(in_one_piece);
    let mut c = if large { Conductor::in_parts(developer, in_one_piece / 2 / o.width.max(1))? } else { Conductor::new(developer)? };
    let mut raw = Vec::with_capacity(if large { o.width as usize * o.height as usize * RAW } else { 0 });
    loop {
        let round = c.next_round()?;
        if large {
            raw.extend(c.finished());
        }
        if let Some(l) = &round.light {
            r.remember(l)?;
        }
        if round.tasks.is_empty() {
            if large {
                c.settle();
                raw.extend(c.finished());
            }
            return Ok((c, raw));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_the_same_as_in_one_piece() {
        let look = Grade3d { glow: 60.0, vignette: 40.0, grain: 30.0, sharpness: 50.0, ..Grade3d::default() };
        for grade in [Grade3d::default(), look] {
            let settings = bidcad_doc::Scene3d { grade, ..Default::default() };
            let scene = Arc::new(Scene { settings, ..Scene::default() });
            let o = Options { width: 70, height: 300, samples: 2, threads: 2, ..Options::default() };
            let one = |all: u32| {
                let (s, go) = (scene.clone(), |_| true);
                here(o.clone(), move |o| Ok((image(s.clone(), o.clone(), &go, all)?, light(s, o, &go, all)?.bytes()))).unwrap()
            };
            assert!(one(1000) == one(u32::MAX));
        }
    }
}
