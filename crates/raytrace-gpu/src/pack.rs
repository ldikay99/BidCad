//! A scene in the form the kernels read.

use std::sync::Arc;

use bidcad_doc::Pixels3d;
use bidcad_geom::Vec3;
use bidcad_raytrace::{Environment, LAMPS_BY_DAY, Lamps, Options};
use bidcad_scene::pattern::srgb_to_linear;
use bidcad_scene::{Scene, SceneCamera};

use crate::accel::{Accel, EMISSIVE, MATERIAL, NONE};
use crate::energy;
use crate::lights::{self, Kind, Lights, surface};
use crate::material::Mat;
use crate::math::{V3, Xf, v3};
use crate::sky::{Sky, sun_direction};
use crate::tree::Node;
use crate::view::Lens;
use crate::windows::{self, Pane};

/// Bytes of a buffer that every card lets a kernel see.
pub const COMMON_ROOM: u64 = 1 << 27;
/// Bytes of a triangle in each of its two buffers; those of the nodes are never more.
const TRIANGLE: u64 = size_of::<[u32; 12]>() as u64;
/// Most triangles on any card, those of repeated forms counted once: some 600 MB with their nodes. A card with 2 GB
/// keeps room for its pictures and for what else is on the screen; it does not tell when it is full.
pub const MAX_TRIANGLES: usize = 5_000_000;

/// The room a page tells of; what is no size counts as what every card has.
pub fn room_of(told: f64) -> u64 {
    if told.is_finite() && told >= 1.0 { told as u64 } else { COMMON_ROOM }
}

/// Most triangles, counted in the same way, when a kernel may see `room` bytes of a buffer.
pub fn most_triangles(room: u64) -> usize {
    usize::try_from(room / TRIANGLE).unwrap_or(usize::MAX).min(MAX_TRIANGLES)
}

/// Rows of the sky's table and directions in each.
const SKY: (usize, usize) = (48, 32);
/// Radiance of the sky from which on it is day.
const DAY_SKY: f32 = 0.12;
/// Smallest side of a cell, metres, and most cells.
const CELL_SIDE: f32 = 1.0;
const MAX_CELLS: f32 = 60_000.0;
/// Rows of a cell: what is open, lamps, windows; and how many of those it holds.
pub const CELL_ROWS: usize = 9;
const LAMP_SLOTS: usize = 24;
const PANE_SLOTS: usize = 8;
const MAX_OPENINGS: usize = 1024;
const MAX_CORNERS: usize = 65_536;
/// Words of the settings block.
pub const SETTINGS: usize = 23 * 4;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the scene has more than {0} triangles, too many for the graphics card")]
    TooLarge(usize),
    #[error("the camera has no usable position")]
    Camera,
}

type Row = [f32; 4];

/// The scene on its way to the card. Pictures from any camera and of any size use the same.
pub struct Pack {
    /// Rows of four numbers: materials, lamps, windows, sky, energy, ground, suns, cells.
    pub table: Vec<Row>,
    pub nodes: Vec<Node>,
    /// Three rows of four words a triangle each: see `shaders/bvh.wgsl` and `shaders/shade.wgsl`.
    /// Three rows each, then the copies.
    pub tris: Vec<[u32; 4]>,
    pub skins: Vec<[u32; 12]>,
    /// Cells the card has to look around in, and the row of the first in the table.
    pub cells: u32,
    pub cells_at: u32,
    pub(crate) origin: Vec3,
    pub(crate) accel: Accel,
    settings: [f32; SETTINGS],
    words: Vec<(usize, u32)>,
    /// Some material has layers or another property that [`crate::shader`] leaves out otherwise.
    pub living: bool,
}

/// Part of a picture to work on, and with which samples.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub from: u32,
    pub to: u32,
    /// Paths followed at once.
    pub paths: u32,
    /// Remember light in space.
    pub cache: bool,
    /// Squares of the picture whose tones are this certain take no more samples; 0: all take them.
    pub clean: f32,
}

/// What single paths may bring, and the unit of the film: see [`crate::Trial`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub unit: f32,
    pub direct: f32,
    pub bounced: f32,
    pub level: f32,
}

impl Limits {
    pub const NONE: Limits = Limits { unit: 1.0, direct: 1e30, bounced: 1e30, level: 0.0 };
}

/// Finite, and not so far away that f64 metres lose the millimetre.
fn reachable(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.abs() < 1e12)
}

fn row(v: V3, w: f32) -> Row {
    [v.x, v.y, v.z, w]
}

/// A direction in 32 bits, as `unpack_dir` reads it; zero is kept.
fn pack_dir(n: V3) -> u32 {
    let s = n.x.abs() + n.y.abs() + n.z.abs();
    if s.is_nan() || s <= 1e-9 {
        return 0x8000_8000;
    }
    let (mut x, mut y) = (n.x / s, n.y / s);
    if n.z < 0.0 {
        (x, y) = ((1.0 - y.abs()) * 1f32.copysign(x), (1.0 - x.abs()) * 1f32.copysign(y));
    }
    let snorm = |v: f32| u32::from(((v.clamp(-1.0, 1.0) * 32767.0).round() as i16) as u16);
    snorm(x) | snorm(y) << 16
}

fn material(m: &Mat, own: &bidcad_doc::Material3d, layers_at: u32) -> [Row; 10] {
    use bidcad_doc::Pattern3d as P;
    let kind = match own.pattern {
        P::None => 0,
        P::WoodPlanks => 1,
        P::WoodGrain => 2,
        P::Tiles => 3,
        P::Bricks => 4,
        P::Marble => 5,
        P::Concrete => 6,
        P::Plaster => 7,
        P::Fabric => 8,
        P::Grass => 9,
        P::Gravel => 10,
        P::Water => 11,
        P::Brushed => 12,
    } + if m.water { 16 } else { 0 }
        + if m.natural { 32 } else { 0 };
    let mut size = own.pattern_size.map(|s| if s.is_finite() && s > 0.0 { s.clamp(1e-3, 1e3) } else { 1.0 });
    if own.pattern == P::Fabric {
        size = size.map(|s| if s > 0.05 { 0.008 } else { s });
    }
    let period = m.pattern.period();
    // How often the pattern's own size fits its period: whole numbers.
    let repeats = [0, 1].map(|k| (period[k] / size[k]).round().clamp(1.0, 255.0));
    let bump = if m.pattern.has_relief() && own.bump.is_finite() { own.bump.clamp(0.0, 20.0) } else { 0.0 };
    let linear = |c: [f32; 3]| V3::from(c.map(srgb_to_linear));
    [
        row(V3::from(m.average.color), m.average.roughness),
        [m.metallic, m.opacity, m.transmission, m.ior],
        [m.clearcoat, m.roughness, kind as f32, f32::from(u8::from(is_living(m)))],
        row(m.emission, m.pattern_scale),
        row(m.face_tint, bump),
        row(m.absorption, repeats[0] * 256.0 + repeats[1]),
        row(linear(own.color), size[0]),
        row(linear(own.color2), size[1]),
        [m.coat_roughness, m.sheen, m.anisotropy, m.thin],
        [m.iridescence, layers_at as f32, m.layers.len() as f32, 0.0],
    ]
}

/// It has something that a plain surface has not.
fn is_living(m: &Mat) -> bool {
    !m.layers.is_empty() || m.coat_roughness != bidcad_doc::COAT_ROUGHNESS || [m.sheen, m.anisotropy, m.thin, m.iridescence].iter().any(|x| *x != 0.0)
}

/// Three rows: a direction of the object, and how far its foot is along it. Returns the first.
fn frame(t: &mut Table, x: Option<&Xf>) -> u32 {
    let at = t.at();
    let Some(x) = x else { return NONE };
    for (k, usual) in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].into_iter().enumerate() {
        let axis = v3(x.r[0].axis(k), x.r[1].axis(k), x.r[2].axis(k)).unit_or(usual);
        t.0.push(row(axis, -axis.dot(x.t)));
    }
    at
}

/// The pictures of the materials, kept after the triangles so that no other buffer is needed.
struct Pictures {
    list: Vec<Arc<Pixels3d>>,
    /// Sizes left out from the largest on, when they would not fit.
    from: usize,
    /// Where each begins, in rows of four words.
    at: Vec<u32>,
}

/// Words that travel together in a buffer of triangles.
const TOGETHER: usize = 12;

impl Pictures {
    fn new(mats: &[Mat], triangles: usize, most: usize) -> Pictures {
        let mut list: Vec<Arc<Pixels3d>> = Vec::new();
        for p in mats.iter().filter_map(|m| m.layers.picture()) {
            if !list.contains(p) {
                list.push(p.clone());
            }
        }
        let size = |p: &Pixels3d, from: usize| {
            p.levels.iter().skip(from.min(p.levels.len().saturating_sub(1))).map(|l| l.texels.len()).sum::<usize>().div_ceil(TOGETHER)
        };
        let room = most.saturating_sub(triangles);
        let last = list.iter().map(|p| p.levels.len()).max().unwrap_or(1) - 1;
        let from = (0..last).find(|from| list.iter().map(|p| size(p, *from)).sum::<usize>() <= room).unwrap_or(last);
        let mut next = triangles;
        let at = list
            .iter()
            .map(|p| {
                let at = next;
                next += size(p, from);
                (at * TOGETHER / 4) as u32
            })
            .collect();
        Pictures { list, from, at }
    }

    /// Where a picture is and its size there.
    fn find(&self, p: &Arc<Pixels3d>) -> (u32, u32, u32) {
        let at = self.list.iter().position(|q| q == p).and_then(|i| self.at.get(i)).copied().unwrap_or(0);
        let l = p.levels.get(self.from.min(p.levels.len().saturating_sub(1)));
        l.map_or((at, 1, 1), |l| (at, l.width, l.height))
    }

    fn rows(&self) -> impl Iterator<Item = [u32; TOGETHER]> + '_ {
        self.list.iter().flat_map(|p| {
            // A smaller picture than the others still has its last size.
            let words: Vec<u32> = bidcad_scene::picture::words(p, self.from.min(p.levels.len().saturating_sub(1))).collect();
            let row = |c: &[u32]| std::array::from_fn(|i| c.get(i).copied().unwrap_or(0));
            words.chunks(TOGETHER).map(row).collect::<Vec<_>>()
        })
    }
}

/// Rows of a table being written.
struct Table(Vec<Row>);

impl Table {
    fn at(&self) -> u32 {
        self.0.len() as u32
    }
}

impl Pack {
    /// Only [`Options::environment`], [`Options::lamps`] and the seed-independent parts of the
    /// options matter here. `most`: triangles the card has room for.
    pub fn new(scene: &Scene, o: &Options, most: usize) -> Result<Pack, Error> {
        let origin = match scene.bounds {
            Some((a, b)) if reachable(a) && reachable(b) => (a + b) * 0.5,
            _ => Vec3::ZERO,
        };
        let s = &scene.settings;
        let (sky, sun) = match o.environment {
            Environment::Daylight => Sky::daylight(s),
            Environment::Uniform(c) => (Sky::uniform(V3::from(c.map(|x| if x.is_finite() { x.clamp(0.0, 1e6) } else { 0.0 }))), None),
        };
        let uniform = matches!(o.environment, Environment::Uniform(_));
        let around = [v3(0.8, 0.0, 0.6), v3(-0.8, 0.0, 0.6), v3(0.0, 0.8, 0.6), v3(0.0, -0.8, 0.6)];
        let sky_level = around.map(|d| sky.radiance(d).lum()).iter().sum::<f32>() / 4.0;
        let dim = match (o.lamps, uniform) {
            (Lamps::Balanced, false) => 1.0 - (1.0 - LAMPS_BY_DAY) * (sky_level / DAY_SKY).clamp(0.0, 1.0),
            _ => 1.0,
        };
        let mut sources = scene.materials.clone();
        if sources.is_empty() {
            sources.push(bidcad_doc::Material3d::default());
        }
        sources.push(bidcad_scene::ground::material(scene));
        // At rest: the kernels work out what the moment changes.
        let mut mats: Vec<Mat> = sources.iter().map(|m| Mat::new(m, 0.0)).collect();
        let built = mats.len() - 1;
        mats.iter_mut().take(built).for_each(|m| m.emission = m.emission * dim);
        let accel = Accel::build(scene, &mats[..built], origin, most).ok_or(Error::TooLarge(most))?;
        let has_ground = s.ground && s.ground_level.is_finite();
        let lights = lights::lights(scene, &accel, &mats[..built], origin, sun, dim);
        // At night there is nothing to look for in the windows.
        let day = sky.radiance(v3(0.0, 0.0, 1.0)).lum() > 0.004 || lights.lamps.is_empty();
        let panes = if day { windows::panes(&accel) } else { Vec::new() };
        let outlooks = windows::outlooks(&panes, &accel);

        let mut t = Table(Vec::new());
        let mut w = Words([0.0; SETTINGS], Vec::new());
        let mut layers_at = Vec::with_capacity(mats.len());
        let pictures = Pictures::new(&mats, accel.tris.len(), most);
        for m in &mats {
            layers_at.push(t.at());
            let (at, width, height) = m.layers.picture().map_or((0, 1, 1), |p| pictures.find(p));
            t.0.extend(m.layers.iter().flat_map(|l| l.image_at(at, width, height)));
        }
        let at_materials = t.at();
        mats.iter().zip(&sources).zip(&layers_at).for_each(|((m, s), l)| t.0.extend(material(m, s, *l)));
        let living = mats.iter().any(is_living);
        // Where layers lie on an object: its directions, and its foot along them.
        let frames: Vec<u32> = accel.objects.iter().map(|o| if living { frame(&mut t, o.to_world.as_ref()) } else { NONE }).collect();
        let at_edges = t.at();
        t.0.extend(accel.edges.iter().flatten());
        // Lamps that pulse know the layers that make them.
        let mut beats = vec![None; lights.lamps.len()];
        for ((_, m), l) in &lights.glow {
            let layers = mats.get(*m as usize).zip(layers_at.get(*m as usize)).filter(|(m, _)| m.layers.pulses());
            if let (Some((m, at)), Some(b)) = (layers, beats.get_mut(*l as usize)) {
                *b = Some([*at as f32, m.layers.len() as f32]);
            }
        }
        let at_lamps = lamps(&mut t, &lights, &beats);
        let at_panes = t.at();
        let area: f32 = panes.iter().map(Pane::area).sum();
        for p in &panes {
            t.0.extend([row(p.center, p.area() / area.max(1e-12)), row(p.u, 0.0), row(p.v, 0.0), row(p.n, 0.0)]);
        }
        let side = sun_direction(s).filter(|_| s.sun && !uniform).map_or(V3::ZERO, |d| v3(d.x, d.y, 0.0)).unit_or(v3(1.0, 0.0, 0.0));
        let at_sky = t.at();
        for i in 0..SKY.0 {
            let z = (i as f32 / (SKY.0 - 1) as f32).powi(2);
            let flat = (1.0 - z * z).max(0.0).sqrt();
            for j in 0..SKY.1 {
                let (s, c) = (j as f32 / (SKY.1 - 1) as f32 * std::f32::consts::PI).sin_cos();
                let d = side * (flat * c) + v3(-side.y, side.x, 0.0) * (flat * s) + v3(0.0, 0.0, z);
                t.0.push(row(sky.radiance(d), 0.0));
            }
        }
        let at_outlooks = t.at();
        for p in &outlooks {
            t.0.extend([row(p.center, 0.0), row(p.u, 0.0), row(p.v, 0.0), row(p.n, 0.0)]);
        }
        let at_energy = t.at();
        t.0.extend(energy::rows());
        let at_openings = t.at();
        let openings = if has_ground { openings(&mut t, scene, origin) } else { 0 };
        let at_suns = t.at();
        for s in &lights.suns {
            t.0.extend([row(s.dir, s.cone), row(s.irradiance, 0.0)]);
        }

        let cells_at = t.at();
        let grid = match scene.bounds {
            // With a single light there is nothing to choose.
            Some((a, b)) if (lights.lamps.len() > 1 || panes.len() > 1) && reachable(a) && reachable(b) => grid(local(a - origin), local(b - origin)),
            _ => None,
        };
        let (low, side_of, n) = grid.unwrap_or((V3::ZERO, 1.0, [0; 3]));
        let cells = n[0] * n[1] * n[2];
        t.0.resize(t.0.len() + (cells as usize) * CELL_ROWS, [0.0; 4]);
        t.0.extend(outside(&lights, &panes, grid.is_some()));

        w.set(8, row(sky.radiance(v3(0.0, 0.0, -1.0)), f32::from(u8::from(uniform))));
        w.set(9, [side.x, side.y, sky_level, f32::from(u8::from(!has_ground))]);
        let z = (s.ground_level - bidcad_scene::ground::GAP - origin.z) as f32;
        w.set(10, if has_ground { [z, built as f32, openings as f32, 0.0] } else { [0.0, -1.0, 0.0, 0.0] });
        w.set(11, [(origin.x % 4096.0) as f32, (origin.y % 4096.0) as f32, outlooks.len() as f32, 0.0]);
        w.set(12, row(low, side_of));
        w.words(13, [n[0], n[1], n[2], cells_at]);
        w.words(14, [at_materials, at_lamps, at_panes, at_sky]);
        w.words(15, [at_energy, at_outlooks, at_openings, at_suns]);
        w.words(16, [lights.lamps.len() as u32, panes.len() as u32, lights.suns.len() as u32, lights.bare as u32]);

        let level = if s.ground_level.is_finite() { s.ground_level } else { 0.0 };
        w.set(17, row(V3::from(bidcad_scene::layer::world(scene, [origin.x, origin.y, origin.z])), (level - origin.z) as f32));

        let words = |v: V3, w: u32| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), w];
        let lamp = |object: u32, mat: u32| lights.glow.get(&(object, mat)).copied().unwrap_or(NONE);
        let frame_of = |object: u32| frames.get(object as usize).copied().unwrap_or(NONE);
        let mut tris: Vec<[u32; 4]> =
            accel.tris.iter().zip(&accel.skins).flat_map(|(t, s)| [words(t.v0, t.mat), words(t.e1, 0), words(t.e2, s.object)]).collect();
        // Behind the triangles, the copies (`shaders/copies.wgsl`).
        for c in &accel.copies {
            for x in [&c.to_local, &c.to_world] {
                let t: [f32; 3] = x.t.into();
                tris.extend(x.r.iter().zip(t).map(|(r, t)| words(*r, t.to_bits())));
            }
            tris.push([c.root, frame_of(c.object), c.larger.to_bits(), c.object]);
            tris.extend(c.parts.iter().map(|m| [*m, lamp(c.object, *m), 0, 0]));
        }
        let skins = accel
            .tris
            .iter()
            .zip(&accel.skins)
            .map(|(t, s)| {
                let lamp = if t.mat & EMISSIVE != 0 { lamp(s.object, t.mat & MATERIAL) } else { NONE };
                let [a, b, c] = s.uvs.map(|p| p.map(f32::to_bits));
                let n = s.normals.map(pack_dir);
                let edge = if s.edge == NONE { NONE } else { at_edges + s.edge * 3 };
                join([[n[0], n[1], n[2], lamp], [a[0], a[1], b[0], b[1]], [c[0], c[1], frame_of(s.object), edge]])
            })
            .chain(pictures.rows())
            .collect();
        Ok(Pack { table: t.0, nodes: accel.tree.nodes.clone(), tris, skins, cells, cells_at, origin, accel, settings: w.0, words: w.1, living })
    }

    pub fn lens(&self, c: &SceneCamera, width: u32, height: u32) -> Result<Lens, Error> {
        Lens::new(c, width, height, self.origin).ok_or(Error::Camera)
    }

    /// Whether there is something above a camera: a room, or a deep porch.
    pub fn indoors(&self, c: &SceneCamera) -> bool {
        self.accel.closest(local(c.transform.apply(Vec3::ZERO) - self.origin), v3(0.0, 0.0, 1.0), 12.0).is_some()
    }

    /// The settings block for one part of a picture.
    pub fn settings(&self, lens: &Lens, size: (u32, u32), seed: u32, bounces: u32, limits: &Limits, part: &Part) -> [u32; SETTINGS] {
        let mut out = [0u32; SETTINGS];
        let mut set = |at: usize, r: [u32; 4]| {
            if let Some(o) = out.get_mut(at * 4..at * 4 + 4) {
                o.copy_from_slice(&r);
            }
        };
        let f = |r: Row| r.map(f32::to_bits);
        for (i, r) in self.settings.as_chunks::<4>().0.iter().enumerate() {
            set(i, f(*r));
        }
        set(0, f(row(lens.o, f32::from(u8::from(lens.ortho)))));
        set(1, f(row(lens.x, lens.pixel)));
        set(2, f(row(lens.y, 1.0 / limits.unit)));
        set(3, f(row(lens.z, 0.0)));
        set(4, [size.0, size.1, seed, bounces.clamp(1, 48)]);
        set(5, [part.x, part.y, part.width, part.height]);
        set(6, [part.from, part.to, part.paths, u32::from(part.cache)]);
        set(7, f([limits.direct, limits.bounced, limits.level, part.clean]));
        set(18, f([lens.opening, lens.focus, 0.0, 0.0]));
        for (at, w) in &self.words {
            if let Some(o) = out.get_mut(*at) {
                *o = *w;
            }
        }
        out
    }
}

/// The settings that belong to the scene: numbers, and those that are whole.
struct Words([f32; SETTINGS], Vec<(usize, u32)>);

impl Words {
    fn set(&mut self, at: usize, r: Row) {
        if let Some(o) = self.0.get_mut(at * 4..at * 4 + 4) {
            o.copy_from_slice(&r);
        }
    }
    fn words(&mut self, at: usize, r: [u32; 4]) {
        self.1.extend(r.into_iter().enumerate().map(|(i, w)| (at * 4 + i, w)));
    }
}

fn join(r: [[u32; 4]; 3]) -> [u32; 12] {
    let [[a, b, c, d], [e, f, g, h], [i, j, k, l]] = r;
    [a, b, c, d, e, f, g, h, i, j, k, l]
}

fn local(p: Vec3) -> V3 {
    v3(p.x as f32, p.y as f32, p.z as f32)
}

/// The lamps' rows, with the layers (row, how many) of those that pulse; the triangles of glowing ones come first. Returns the row of the first lamp.
fn lamps(t: &mut Table, l: &Lights, beats: &[Option<[f32; 2]>]) -> u32 {
    let mut first = Vec::with_capacity(l.lamps.len());
    for l in &l.lamps {
        first.push(t.at());
        let mut sum = 0.0;
        for p in &l.tris {
            sum += surface(p);
            t.0.extend([row(p[0], sum), row(p[1], 0.0), row(p[2], 0.0)]);
        }
    }
    let at = t.at();
    let total: f32 = l.lamps.iter().map(|l| l.power).sum::<f32>().max(1e-30);
    let mut sum = 0.0;
    for ((l, first), beat) in l.lamps.iter().zip(first).zip(beats) {
        let chance = l.power / total;
        sum += chance;
        let kind = match l.kind {
            Kind::Ball => 0,
            Kind::Rect => 1,
            Kind::Glow => 2,
        };
        t.0.extend([
            row(l.center, l.radius),
            row(l.light, l.area),
            [(kind + 4 * l.tris.len()) as f32, l.power, beat.map_or(l.outer, |b| b[0]), beat.map_or(l.inner, |b| b[1])],
            row(l.axis, first as f32),
            row(l.u, sum),
            row(l.v, chance),
        ]);
    }
    at
}

/// The openings of the ground: two rows each, then their sides. Returns how many there are.
fn openings(t: &mut Table, scene: &Scene, origin: Vec3) -> usize {
    let mut left = MAX_CORNERS;
    let mut list: Vec<Vec<[f32; 2]>> = Vec::new();
    for o in scene.ground_openings.iter().take(MAX_OPENINGS) {
        if o.len() < 3 || o.len() > left || !o.iter().all(|p| p.is_finite()) {
            continue;
        }
        left -= o.len();
        list.push(o.iter().map(|p| [(p.x - origin.x) as f32, (p.y - origin.y) as f32]).collect());
    }
    let mut from = t.0.len() + 2 * list.len();
    for o in &list {
        let far = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        t.0.push(o.iter().fold(far, |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]));
        t.0.push([from as f32, (from + o.len()) as f32, 0.0, 0.0]);
        from += o.len();
    }
    for o in &list {
        let last = o.last().copied().into_iter();
        t.0.extend(last.chain(o.iter().copied()).zip(o).map(|(a, b)| [a[0], a[1], b[0], b[1]]));
    }
    list.len()
}

/// Lowest corner, side and numbers of the cells around the model.
fn grid(low: V3, high: V3) -> Option<(V3, f32, [u32; 3])> {
    let size = high - low;
    if !(size.is_finite() && size.min_part() >= 0.0) {
        return None;
    }
    let volume = f64::from(size.x + CELL_SIDE) * f64::from(size.y + CELL_SIDE) * f64::from(size.z + CELL_SIDE);
    let side = CELL_SIDE.max((volume / f64::from(MAX_CELLS)).cbrt() as f32);
    let n = [size.x, size.y, size.z].map(|s| (s / side).min(65_536.0) as u32 + 1);
    let count = n[0].checked_mul(n[1])?.checked_mul(n[2])?;
    (count <= 4 * MAX_CELLS as u32).then_some((low, side, n))
}

/// The cell that stands for everywhere outside: it sees the strongest lamps and largest windows.
fn outside(l: &Lights, panes: &[Pane], open: bool) -> [Row; CELL_ROWS] {
    let best = |worth: Vec<f32>, most: usize| {
        let mut order: Vec<usize> = (0..worth.len()).collect();
        order.sort_by(|a, b| worth.get(*b).unwrap_or(&0.0).total_cmp(worth.get(*a).unwrap_or(&0.0)));
        order.truncate(most);
        order
    };
    let lamps = best(l.lamps.iter().map(|l| l.power).collect(), LAMP_SLOTS);
    let windows = best(panes.iter().map(Pane::area).collect(), PANE_SLOTS);
    let mut out = [[0.0; 4]; CELL_ROWS];
    let open = if open { 1.0 } else { 0.0 };
    out[0] = [open, open, lamps.len() as f32, windows.len() as f32];
    for (from, list) in [(1, lamps), (1 + LAMP_SLOTS / 4, windows)] {
        for (k, i) in list.into_iter().enumerate() {
            if let Some(r) = out.get_mut(from + k / 4) {
                r[k % 4] = (i as u32 | 8191 << 11) as f32;
            }
        }
    }
    out
}
