//! The order of the work of a picture, for any number of workers.
//!
//! The one who gathers the parts asks [`Conductor::next_round`] for a round of tasks, gives them to
//! workers in any order, merges what they answer and asks again, until there is nothing left.
//! First comes a sketch, a small picture that can be shown at once and finds the patches whose
//! light is worth remembering (see `memory`); then their light; then the samples of the picture,
//! fewer where it is clean already; last, its noise is removed, band by band. What comes out does
//! not depend on who did what.

use std::ops::Range;

use bidcad_doc::Grade3d;

use crate::Error;
use crate::denoise::{Noisy, REACH};
use crate::film::{Film, Tile, TileSamples};
use crate::finish::Light;
use crate::flat::{Reader, Writer, words};
use crate::math::V3;
use crate::memory::{Memory, Patch, Spot, from_numbers, patches, to_numbers};
use crate::render::{Developer, Job, SURE_SAMPLES, TILE};
use crate::{Image, Renderer};

/// Paths of the sketch, and how many times as many a picture must have to be worth one.
const SKETCH: u32 = 57_600;
const WORTH: u64 = 6;
/// Share of the paths of the picture that go to the patches, within bounds for each.
const FOR_LIGHT: f64 = 0.15;
const PATHS: Range<u64> = 16..256;
/// Paths of one task of light.
const AT_ONCE: usize = 6000;

/// Rows of the picture in one task of noise removal. More need more memory, fewer more work: every
/// task has to look at [`REACH`] rows on both sides.
const BAND: u32 = 64;

/// Work for anyone with the prepared scene.
#[derive(Clone, Debug, PartialEq)]
pub enum Task {
    /// A part of the sketch.
    Sketch { tile: Tile, width: u32, height: u32 },
    /// The light of some patches, the first of which has this number.
    Light { first: u32, paths: u32, patches: Vec<Patch> },
    /// Samples of a part of the picture.
    Samples(Job),
    /// Remove the noise from the rows `part` of a picture. `noisy` begins with row `first`; it is
    /// large, so a round comes without it, see [`Conductor::filled`].
    Clean { first: u32, part: Range<u32>, noisy: Noisy },
}

/// What comes back.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Sketch { tile: TileSamples, spots: Vec<Spot> },
    Light { first: u32, light: Vec<V3> },
    Samples(TileSamples),
    Clean { first: u32, light: Vec<V3> },
}

/// Tasks that can be done in any order.
#[derive(Default)]
pub struct Round {
    pub tasks: Vec<Task>,
    /// Workers take this with [`Renderer::remember`] before they begin.
    pub light: Option<Vec<u8>>,
    /// The picture has all its samples: this is only for its noise.
    pub last: bool,
}

enum Stage {
    Start,
    Sketch,
    Light,
    Samples,
    Clean,
}

/// Gathers a picture. It needs none of the scene's triangles.
pub struct Conductor {
    developer: Developer,
    film: Film,
    stage: Stage,
    sketch: Film,
    /// Where paths of the sketch ended, by the place of the tile.
    spots: Vec<((u32, u32), Vec<Spot>)>,
    patches: Vec<Patch>,
    light: Vec<V3>,
    /// Samples of the last round, and the share of the work that is done or was found needless.
    sampled: u32,
    done: f64,
    /// Rows without noise so far, and their light.
    clean: (u32, Vec<V3>),
}

impl Conductor {
    pub fn new(developer: Developer) -> Result<Conductor, Error> {
        let (w, h) = (developer.options().width, developer.options().height);
        Ok(Conductor {
            film: Film::new(w, h)?,
            developer,
            stage: Stage::Start,
            sketch: Film::default(),
            spots: Vec::new(),
            patches: Vec::new(),
            light: Vec::new(),
            sampled: 0,
            done: 0.0,
            clean: (0, Vec::new()),
        })
    }

    pub fn developer(&self) -> &Developer {
        &self.developer
    }

    /// Samples every pixel has, or was found to need no more of.
    pub fn sampled(&self) -> u32 {
        self.sampled
    }

    fn paths(&self) -> u64 {
        let o = self.developer.options();
        u64::from(o.width) * u64::from(o.height) * u64::from(o.samples)
    }

    /// The finished share, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.done.min(1.0) as f32
    }

    /// What part of the whole work a task is.
    pub fn share(&self, task: &Task) -> f32 {
        let paths = match task {
            Task::Sketch { tile, .. } => tile.pixels() as f64,
            Task::Light { patches, .. } => self.light_paths(patches.len()),
            Task::Samples(j) => j.paths() as f64,
            Task::Clean { .. } => 0.0,
        };
        (paths / self.all()) as f32
    }

    /// Light of so many patches in paths, as if there were always the planned number.
    fn light_paths(&self, patches: usize) -> f64 {
        FOR_LIGHT * self.paths() as f64 * patches as f64 / self.light.len().max(1) as f64
    }

    /// All paths there are to trace.
    fn all(&self) -> f64 {
        let before = if self.sketches() { FOR_LIGHT * self.paths() as f64 + f64::from(SKETCH) } else { 0.0 };
        (self.paths() as f64 + before).max(1.0)
    }

    fn sketches(&self) -> bool {
        self.developer.options().remember && self.paths() >= WORTH * u64::from(SKETCH)
    }

    /// What to do next, once everything of the last round is merged; nothing when the picture is
    /// complete.
    pub fn next_round(&mut self) -> Result<Round, Error> {
        match self.stage {
            Stage::Start if self.sketches() => {
                let o = self.developer.options();
                let k = (f64::from(SKETCH) / (f64::from(o.width) * f64::from(o.height))).sqrt().min(1.0);
                let size = |n: u32| ((f64::from(n) * k).round() as u32).clamp(1, n);
                let (width, height) = (size(o.width), size(o.height));
                self.sketch = Film::new(width, height)?;
                self.stage = Stage::Sketch;
                Ok(Round { tasks: tiles(width, height).map(|tile| Task::Sketch { tile, width, height }).collect(), ..Round::default() })
            }
            Stage::Sketch => {
                self.spots.sort_by_key(|(at, _)| *at);
                let spots: Vec<Spot> = std::mem::take(&mut self.spots).into_iter().flat_map(|(_, s)| s).collect();
                self.patches = patches(self.developer.eye(), &spots);
                self.light = vec![V3::ZERO; self.patches.len()];
                self.stage = Stage::Light;
                if self.patches.is_empty() {
                    return self.next_round();
                }
                let each = (FOR_LIGHT * self.paths() as f64 / self.patches.len() as f64) as u64;
                let paths = each.clamp(PATHS.start, PATHS.end) as u32;
                let many = (AT_ONCE / paths as usize).max(1);
                let task = |(i, p): (usize, &[Patch])| Task::Light { first: (i * many) as u32, paths, patches: p.to_vec() };
                Ok(Round { tasks: self.patches.chunks(many).enumerate().map(task).collect(), ..Round::default() })
            }
            Stage::Start | Stage::Light => {
                self.stage = Stage::Samples;
                if self.sketches() {
                    self.done = 1.0 - self.paths() as f64 / self.all();
                }
                let known = std::mem::take(&mut self.patches);
                let light = (!known.is_empty()).then(|| {
                    let mut out = Vec::new();
                    Memory::new(self.developer.eye(), &known, &self.light).write(&mut |b| out.extend(b));
                    out
                });
                self.light = Vec::new();
                Ok(Round { light, ..self.samples() })
            }
            Stage::Samples => {
                let round = self.samples();
                if round.tasks.is_empty() { self.last_round() } else { Ok(round) }
            }
            Stage::Clean => Ok(Round { last: true, ..Round::default() }),
        }
    }

    /// Finish with the samples there are, once all tasks given out are merged.
    pub fn last_round(&mut self) -> Result<Round, Error> {
        self.stage = Stage::Clean;
        let (w, h) = (self.film.width, self.film.height);
        if !self.developer.options().denoise {
            return Ok(Round { last: true, ..Round::default() });
        }
        self.clean = (0, vec![V3::ZERO; w as usize * h as usize]);
        let band = |from: u32| Task::Clean {
            first: from.saturating_sub(REACH),
            part: from..(from + BAND).min(h),
            noisy: Noisy { width: w as usize, pixels: Vec::new() },
        };
        Ok(Round { tasks: (0..h).step_by(BAND as usize).map(band).collect(), light: None, last: true })
    }

    /// A task of the round with all that a worker needs.
    pub fn filled(&self, task: &Task) -> Task {
        match task {
            Task::Clean { first, part, .. } => {
                let end = part.end.saturating_add(REACH).min(self.film.height);
                Task::Clean { first: *first, part: part.clone(), noisy: Noisy::of(&self.film, *first..end.max(*first)) }
            }
            t => t.clone(),
        }
    }

    /// The samples up to where the film first tells what is clean, then a pass at a time.
    fn samples(&mut self) -> Round {
        let jobs = self.developer.jobs();
        let mut tasks = Vec::new();
        let from = self.sampled;
        let passes = jobs.chunk_by(|a, b| a.samples == b.samples);
        for pass in passes.skip_while(|p| p.first().is_some_and(|j| j.samples.start < from)) {
            let Some(samples) = pass.first().map(|j| j.samples.clone()) else { break };
            if !tasks.is_empty() && self.developer.options().adaptive && samples.start >= SURE_SAMPLES {
                break;
            }
            self.sampled = samples.end;
            for j in pass {
                if self.developer.needed(&self.film, j) {
                    tasks.push(Task::Samples(j.clone()));
                } else {
                    self.done += j.paths() as f64 / self.all();
                }
            }
        }
        Round { tasks, ..Round::default() }
    }

    pub fn merge(&mut self, part: Part) -> Result<(), Error> {
        match part {
            Part::Sketch { tile, spots } => {
                self.sketch.merge(&tile)?;
                self.spots.push(((tile.tile.y, tile.tile.x), spots));
                self.done += tile.tile.pixels() as f64 / self.all();
            }
            Part::Light { first, light } => {
                let into = self.light.get_mut(first as usize..(first as usize).saturating_add(light.len())).ok_or(Error::Tile)?;
                into.copy_from_slice(&light);
                self.done += self.light_paths(light.len()) / self.all();
            }
            Part::Clean { first, light } => {
                let from = first as usize * self.film.width as usize;
                self.clean.1.get_mut(from..from.saturating_add(light.len())).ok_or(Error::Tile)?.copy_from_slice(&light);
                self.clean.0 += (light.len() / self.film.width.max(1) as usize) as u32;
            }
            Part::Samples(t) => {
                self.film.merge(&t)?;
                self.done += t.tile.pixels() as f64 * f64::from(t.samples) / self.all();
            }
        }
        Ok(())
    }

    /// The picture so far: the sketch until every pixel has a sample of its own.
    pub fn image(&self, denoise: bool) -> Image {
        let (film, light) = self.colors(denoise);
        self.developer.picture(film, light)
    }

    /// Its light, to be made into pictures with any grade.
    pub fn light(&self, denoise: bool) -> Light {
        let (film, light) = self.colors(denoise);
        self.developer.kept(film, light)
    }

    /// See [`Developer::set_grade`].
    pub fn set_grade(&mut self, g: Grade3d) {
        self.developer.set_grade(g);
    }

    fn colors(&self, denoise: bool) -> (&Film, Vec<V3>) {
        let film = if self.film.samples() == 0 && self.sketch.samples() > 0 { &self.sketch } else { &self.film };
        let light = if !denoise {
            crate::denoise::colors(film)
        } else if self.clean.0 >= film.height {
            self.clean.1.clone()
        } else {
            Noisy::of(film, 0..film.height).cleaned(0..film.height as usize)
        };
        (film, light)
    }
}

/// A picture of this size in tiles, from the top left.
pub(crate) fn tiles(width: u32, height: u32) -> impl Iterator<Item = Tile> {
    let along = |n: u32| (0..n).step_by(TILE as usize).map(move |x| (x, TILE.min(n - x)));
    along(height).flat_map(move |(y, height)| along(width).map(move |(x, width)| Tile { x, y, width, height }))
}

impl Renderer {
    pub fn work(&self, task: Task) -> Result<Part, Error> {
        Ok(match task {
            Task::Sketch { tile, width, height } => {
                let (tile, spots) = self.sketch(tile, width, height)?;
                Part::Sketch { tile, spots }
            }
            Task::Light { first, paths, patches } => Part::Light { first, light: self.light(&patches, paths) },
            Task::Samples(j) => Part::Samples(self.render_tile(j.tile, j.samples)?),
            Task::Clean { first, part, noisy } => clean(first, &part, noisy),
        })
    }

    /// Use the light of a [`Round`] from now on.
    pub fn remember(&mut self, light: &[u8]) -> Result<(), Error> {
        self.set_memory(Memory::read(&mut &light[..])?);
        Ok(())
    }
}

/// Remove the noise of a [`Task::Clean`]: it needs no scene.
fn clean(first: u32, part: &Range<u32>, noisy: Noisy) -> Part {
    let row = |y: u32| y.saturating_sub(first) as usize;
    Part::Clean { first: part.start, light: noisy.cleaned(row(part.start)..row(part.end)) }
}

fn written(expected: usize, f: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected);
    let mut push = |b: &[u8]| out.extend(b);
    let mut w = Writer::new(&mut push);
    f(&mut w);
    w.end();
    drop(w);
    out
}

fn spots_to(w: &mut Writer, spots: &[Spot]) {
    w.count(spots.len());
    spots.iter().for_each(|s| w.f32s(&to_numbers(s)));
}

fn spots_from(r: &mut Reader) -> Result<Vec<Spot>, Error> {
    let n = r.count()?;
    r.list::<36, _>(n, |b| from_numbers(words::<9, 36>(b).map(f32::from_bits)))
}

fn tile_from(r: &mut Reader) -> Result<Tile, Error> {
    Ok(Tile { x: r.u32()?, y: r.u32()?, width: r.u32()?, height: r.u32()? })
}

impl Task {
    /// Do it without the scene, or give it back when it needs that.
    pub fn without_scene(self) -> Result<Part, Task> {
        if let Task::Clean { first, part, noisy } = self { Ok(clean(first, &part, noisy)) } else { Err(self) }
    }

    /// To send it to a worker.
    pub fn to_bytes(&self) -> Vec<u8> {
        let large = if let Task::Clean { noisy, .. } = self { noisy.pixels.len() * 44 + 64 } else { 0 };
        written(large, |w| match self {
            Task::Sketch { tile: t, width, height } => w.u32s(&[0, t.x, t.y, t.width, t.height, *width, *height]),
            Task::Light { first, paths, patches } => {
                w.u32s(&[1, *first, *paths]);
                w.count(patches.len());
                for p in patches {
                    let (a, b) = p.seed();
                    w.u32s(&[a, b]);
                    spots_to(w, &p.places);
                }
            }
            Task::Clean { first, part, noisy } => {
                w.u32s(&[3, *first, part.start, part.end]);
                w.count(noisy.width);
                w.count(noisy.pixels.len());
                noisy.pixels.iter().for_each(|p| w.f32s(p));
            }
            Task::Samples(Job { tile: t, samples }) => w.u32s(&[2, t.x, t.y, t.width, t.height, samples.start, samples.end]),
        })
    }

    pub fn from_bytes(mut bytes: &[u8]) -> Result<Task, Error> {
        let mut r = Reader::new(&mut bytes);
        Ok(match r.u32()? {
            0 => Task::Sketch { tile: tile_from(&mut r)?, width: r.u32()?, height: r.u32()? },
            1 => {
                let (first, paths, n) = (r.u32()?, r.u32()?, r.count()?);
                let patches = (0..n).map(|_| Ok(Patch::new((r.u32()?, r.u32()?), spots_from(&mut r)?))).collect::<Result<_, Error>>()?;
                Task::Light { first, paths, patches }
            }
            2 => Task::Samples(Job { tile: tile_from(&mut r)?, samples: r.u32()?..r.u32()? }),
            3 => {
                let (first, part) = (r.u32()?, r.u32()?..r.u32()?);
                let (width, n) = (r.count()?, r.count()?);
                let pixels = r.list::<44, _>(n, |b| words::<11, 44>(b).map(f32::from_bits))?;
                let fits = width > 0 && pixels.len().is_multiple_of(width) && width <= crate::film::MAX_SIDE as usize;
                if !(fits && first <= part.start && part.start <= part.end) {
                    return Err(Error::Bytes("not a task"));
                }
                Task::Clean { first, part, noisy: Noisy { width, pixels } }
            }
            _ => return Err(Error::Bytes("not a task")),
        })
    }
}

impl Part {
    /// To send it back.
    pub fn to_bytes(&self) -> Vec<u8> {
        written(0, |w| match self {
            Part::Sketch { tile, spots } => {
                w.u32(0);
                spots_to(w, spots);
                w.bytes(&tile.to_bytes());
            }
            Part::Light { first, light } => {
                w.u32s(&[1, *first]);
                w.count(light.len());
                light.iter().for_each(|l| w.f32s(&<[f32; 3]>::from(*l)));
            }
            Part::Clean { first, light } => {
                w.u32s(&[3, *first]);
                w.count(light.len());
                light.iter().for_each(|l| w.f32s(&<[f32; 3]>::from(*l)));
            }
            Part::Samples(t) => {
                w.u32(2);
                w.bytes(&t.to_bytes());
            }
        })
    }

    pub fn from_bytes(mut bytes: &[u8]) -> Result<Part, Error> {
        let mut r = Reader::new(&mut bytes);
        Ok(match r.u32()? {
            0 => {
                let spots = spots_from(&mut r)?;
                Part::Sketch { tile: TileSamples::from_bytes(bytes)?, spots }
            }
            kind @ (1 | 3) => {
                let (first, n) = (r.u32()?, r.count()?);
                let light = r.list::<12, _>(n, |b| V3::from(words::<3, 12>(b).map(f32::from_bits)))?;
                if !light.iter().all(|l| l.is_finite() && l.min_part() >= 0.0) {
                    return Err(Error::Bytes("not light"));
                }
                if kind == 1 { Part::Light { first, light } } else { Part::Clean { first, light } }
            }
            2 => Part::Samples(TileSamples::from_bytes(bytes)?),
            _ => return Err(Error::Bytes("not a part of a picture")),
        })
    }
}
