//! Paths of light, followed from the camera.
//!
//! At every matte or glossy surface the sun and a few lamps and windows are looked at directly,
//! as many of each as they are likely to matter there, and one direction is followed further; what
//! both ways find is weighted by how likely each was to find it. Window glass lets the direct looks through, so sunlight enters rooms
//! without noise. Thick glass bends the followed paths, but its shadows are straight and tinted.

use bidcad_geom::Vec3;
use bidcad_scene::Scene;
use bidcad_scene::layer::{self, FAR, Layers, NO_EDGE, Surf};
use bidcad_scene::pattern::Sample as Surface;

use crate::accel::{Accel, Hit, MATERIAL, PANE, Point, SEE_THROUGH, SHEET, Shadow, Stacks};
use crate::bsdf::{self, Body, Bsdf, Look, cosine_direction, visible_normal};
use crate::camera::reachable;
use crate::cells::{Cell, Cells, RAYS, Worth};
use crate::film::GLOW;
use crate::ground::Ground;
use crate::lights::{Lights, Portals};
use crate::material::{CLEAR_ROUGHNESS, Mat, fresnel};
use crate::math::{Frame, V3, Xf, v3};
use crate::memory::{Memory, Spot};
use crate::preview::Studio;
use crate::sampler::Sampler;
use crate::sky::{Sky, Sun};
use crate::{Environment, LAMPS_BY_DAY, Lamps, Options};

/// Surfaces a path may cross without scattering.
const MAX_PASSES: u32 = 64;
/// Microfacet roughness used at least after a matte surface: sharp caustics turn into soft ones.
const CALM_ALPHA: f32 = 0.10;
/// Lamps and windows looked at in all from the first surface of a path, where nothing else gives
/// light, and from each later one.
const FIRST_LOOKS: f32 = 4.0;
const LATER_LOOKS: f32 = 1.0;
/// Into how many a path divides at its first surface: in a room, whose light comes from all around, and
/// in the open, where edges and leaves are the noise and more paths serve better.
pub const BRANCHES: (u32, u32) = (3, 2);
/// Most looks at one kind from one surface.
const MOST_LOOKS: u32 = 4;
/// Direct light below this share of the picture's brightness is looked for only now and then.
const FAINT: f32 = 0.03;
/// Distance at which the ground fades into the haze of the horizon, metres.
const GROUND_HAZE: f32 = 900.0;

/// Radiance of the sky from which on it is day.
const DAY_SKY: f32 = 0.12;

pub struct World {
    pub origin: Vec3,
    /// From places in the scene to those that layers of materials are fixed to.
    shift: V3,
    /// Height of the ground, from `origin`.
    floor: f32,
    /// The moment shown, seconds.
    time: f32,
    pub accel: Accel,
    mats: Vec<Mat>,
    lights: Lights,
    portals: Portals,
    cells: Cells,
    sky: Sky,
    /// Usual radiance of the sky above the horizon.
    sky_level: f32,
    ground: Option<Ground>,
    max_bounces: u32,
    /// Where the camera is, and what is known of the light around.
    pub eye: V3,
    /// Into how many a path divides at its first surface.
    pub branches: u32,
    pub memory: Memory,
}

pub struct Path {
    pub color: V3,
    pub albedo: V3,
    pub normal: V3,
    pub depth: f32,
}

/// Limits of what one path may add, for direct and for bounced light.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub direct: f32,
    pub bounced: f32,
    /// Usual brightness of the picture, 0 if it is not known yet.
    pub level: f32,
}

impl Limits {
    pub const NONE: Limits = Limits { direct: f32::MAX, bounced: f32::MAX, level: 0.0 };

    /// Adds what a path brings, and no more than it may.
    fn add(&self, light: &mut V3, c: V3, bounced: bool) {
        let top = if bounced { self.bounced } else { self.direct };
        let l = c.max_part();
        if l.is_finite() && c.min_part() >= 0.0 {
            *light += if l > top { c * (top / l) } else { c };
        }
    }

    /// For a picture of this brightness.
    pub fn of(level: f32) -> Limits {
        Limits { direct: 80.0 * level, bounced: 14.0 * level, level }
    }
}

/// Lawns and gravel reach far: larger, turned copies of the pattern hide its repeats.
fn varied(m: &Mat, pt: &Point, slant: f32, c: V3) -> V3 {
    let (x, y) = (pt.uv[0] * 0.169 + pt.uv[1] * 0.127, pt.uv[1] * 0.169 - pt.uv[0] * 0.127);
    let far = |k: f32| V3::from(m.pattern.sample(f64::from(x * k), f64::from(y * k)).color).lum() / V3::from(m.average.color).lum().max(1e-4);
    c * (1.0 + (0.25 * far(1.0) + 0.20 * far(0.213) - 0.45) / (1.0 + slant)).clamp(0.5, 1.6)
}

/// Where the last scattering happened, for weighing lights that are found by chance.
#[derive(Clone, Copy)]
struct From<'a> {
    p: V3,
    pdf: f32,
    cell: Option<&'a Cell>,
    /// How many looks at lamps and at windows are taken there, on average.
    looks: (f32, f32),
}

/// Where a path is and what it has been through.
struct Walk<'a> {
    o: V3,
    d: V3,
    from: Option<From<'a>>,
    through: V3,
    /// Into how many the path was divided.
    parts: f32,
    /// Scatterings so far; a matte one among them.
    bounces: u32,
    matte: bool,
    camera: bool,
    guided: bool,
    travelled: f32,
}

/// Working memory of paths, kept from one to the next.
pub struct Work {
    stacks: Stacks,
    /// What lamps and windows are worth where the path last scattered.
    lamps: Worth,
    windows: Worth,
    /// `lamps` and `windows` were worked out since this was last reset.
    moved: bool,
    /// Paths may end where the light is remembered.
    pub remember: bool,
    /// While a sketch is made: where paths could have ended.
    pub spots: Option<Vec<Spot>>,
}

impl Work {
    pub fn new() -> Work {
        Work { stacks: Stacks::new(), lamps: Worth::default(), windows: Worth::default(), moved: false, remember: false, spots: None }
    }
}

/// The surface that light is gathered for.
struct Place<'a> {
    bsdf: &'a Bsdf,
    p: V3,
    ng: V3,
    n: V3,
    frosted: bool,
    bounced: bool,
    /// What the path carries, and the brightness below which its light hardly matters.
    through: V3,
    faint: f32,
    /// Directions that are tried from here.
    parts: f32,
}

/// A surface with its layers.
struct Dressed {
    surf: Surf,
    /// Tilted by the relief.
    n: V3,
    coat_n: V3,
}

impl Dressed {
    /// How it scatters light to `wo`, in this colour.
    fn bsdf(&self, m: &Mat, pt: &Point, wo: V3, color: V3, frosted: bool, min_alpha: f32) -> Bsdf {
        let s = &self.surf;
        let (metal, metallic) = pearly(m.iridescence, color, s.metallic, self.n.dot(wo));
        let stretch = if pt.tangents.is_some() { bsdf::stretch(s.anisotropy) } else { 1.0 };
        Bsdf::new(&Look {
            n: self.n,
            wo,
            body: if frosted { Body::Frosted(m.tint(pt.mat)) } else { Body::Matte(color) },
            metal,
            metallic,
            roughness: s.roughness,
            ior: m.ior,
            clearcoat: s.coat,
            coat_n: self.coat_n,
            coat_alpha: bsdf::coat_alpha(s.coat_roughness),
            sheen: m.sheen,
            thin: m.thin * (1.0 - s.cover),
            stretch,
            grain: pt.tangents.unwrap_or_default().0,
            min_alpha,
        })
    }
}

/// The colour of a thin film turns with the angle: part of the surface reflects as a metal of that
/// colour.
fn pearly(much: f32, color: V3, metallic: f32, cos: f32) -> (V3, f32) {
    if much <= 0.0 {
        return (color, metallic);
    }
    let turn = 1.35 * cos.clamp(0.0, 1.0);
    let hue = [0.0, 0.33, 0.67].map(|k| 0.55 + 0.45 * bidcad_scene::pattern::det::sincos_turn(turn + k).1);
    let share = metallic + (1.0 - metallic) * 0.45 * much;
    (color.lerp(V3::from(hue), if metallic > 0.0 { much * 0.75 } else { 1.0 }), share)
}

enum Found {
    Mesh(Hit),
    Ground(f32),
    Nothing,
}

fn weigh(a: f32, b: f32) -> f32 {
    // Scaled first so that squares stay finite.
    let m = a.max(b);
    if m <= 0.0 || m.is_nan() {
        return 0.0;
    }
    let (a, b) = (a / m, b / m);
    a * a / (a * a + b * b)
}

/// A start just off the surface, on the side `d` leaves to.
#[inline]
fn leave(p: V3, ng: V3, d: V3) -> V3 {
    let e = 3e-5 + 1.5e-6 * p.map(f32::abs).max_part();
    p + ng * if ng.dot(d) >= 0.0 { e } else { -e }
}

fn local(p: Vec3) -> V3 {
    v3(p.x as f32, p.y as f32, p.z as f32)
}

impl World {
    /// The middle of the scene, which positions count from.
    pub fn origin(scene: &Scene) -> Vec3 {
        match scene.bounds {
            Some((a, b)) if reachable(a) && reachable(b) => (a + b) * 0.5,
            _ => Vec3::ZERO,
        }
    }

    /// With the triangles in `made`, or those of the scene; `done` hears how far these are.
    pub fn new(scene: &Scene, o: &Options, made: Option<Accel>, done: &mut dyn FnMut(f32)) -> World {
        let origin = World::origin(scene);
        let s = &scene.settings;
        let (sky, sun) = match o.environment {
            Environment::Daylight => Sky::daylight(s),
            Environment::Uniform(c) => (Sky::uniform(V3::from(c.map(|x| if x.is_finite() { x.clamp(0.0, 1e6) } else { 0.0 }))), None),
        };
        let sky_level =
            [v3(0.8, 0.0, 0.6), v3(-0.8, 0.0, 0.6), v3(0.0, 0.8, 0.6), v3(0.0, -0.8, 0.6)].map(|d| sky.radiance(d).lum()).iter().sum::<f32>() / 4.0;
        let lamps = match (o.lamps, o.environment) {
            (Lamps::Balanced, Environment::Daylight) => 1.0 - (1.0 - LAMPS_BY_DAY) * (sky_level / DAY_SKY).clamp(0.0, 1.0),
            _ => 1.0,
        };
        let mut mats: Vec<Mat> = scene.materials.iter().map(|m| Mat::new(m, scene.time)).collect();
        if mats.is_empty() {
            mats.push(Mat::new(&bidcad_doc::Material3d::default(), 0.0));
        }
        for m in &mut mats {
            m.emission = m.emission * lamps;
        }
        let accel = made.unwrap_or_else(|| Accel::build(scene, &bidcad_scene::coplanar::settled(scene), &mats, origin, done));
        mats.push(Mat::new(&bidcad_scene::ground::material(scene), scene.time));
        let ground = Ground::new(scene, origin, mats.len() as u32 - 1);
        let lights = Lights::new(scene, &accel, &mats, origin, sun, lamps);
        // At night there is nothing to look for in the windows.
        let portals = if sky.radiance(v3(0.0, 0.0, 1.0)).lum() > 0.004 || lights.is_empty() {
            Portals::new(&accel, ground.is_none())
        } else {
            Portals::default()
        };
        // With a single light there is nothing to choose.
        let cells = match scene.bounds {
            Some((a, b)) if (lights.len() > 1 || portals.len() > 1) && reachable(a) && reachable(b) => {
                Cells::new(local(a - origin), local(b - origin))
            }
            _ => Cells::default(),
        };
        let level = if s.ground_level.is_finite() { s.ground_level } else { 0.0 };
        World {
            origin,
            shift: V3::from(layer::world(scene, [origin.x, origin.y, origin.z])),
            floor: (level - origin.z) as f32,
            time: if scene.time.is_finite() { scene.time as f32 } else { 0.0 },
            accel,
            mats,
            lights,
            portals,
            cells,
            sky,
            sky_level,
            ground,
            max_bounces: o.max_bounces.clamp(1, 64),
            eye: V3::ZERO,
            branches: BRANCHES.0,
            memory: Memory::default(),
        }
    }

    /// What the part of the scene around `p` sees of the lamps and windows.
    fn cell(&self, p: V3) -> Option<&Cell> {
        self.cells.at(p, |number, low| {
            let mut st = Stacks::new();
            let side = self.cells.side;
            let center = low + V3::splat(side * 0.5);
            let spots: Vec<(V3, (f32, f32), f32)> = (0..RAYS)
                .map(|k| {
                    let mut s = Sampler::new(number, 0x51ed, k, 0);
                    let (a, b) = s.pair();
                    (low + v3(a, b, s.one()) * side, s.pair(), s.one())
                })
                .collect();
            let half = side * 0.87;
            let lamps = self.lights.choice(center, half, |i| {
                let mut seen = 0.0;
                for (p, uv, pick) in &spots {
                    if let Some(w) = self.lights.look(i, *p, *pick, *uv) {
                        let rule = Shadow { skip_emissive: true, solid_blocks: false };
                        seen += self.visible(&mut st, *p, w.dir, w.dist * 0.999_9 - 1e-4, rule).lum().min(1.0);
                    }
                }
                seen / RAYS as f32
            });
            let mut sees = |p: V3, d: V3| {
                let rule = Shadow { skip_emissive: false, solid_blocks: true };
                self.visible(&mut st, p, d, f32::INFINITY, rule).lum().min(1.0) / RAYS as f32
            };
            let windows =
                self.portals.choice(center, half, |i| spots.iter().filter_map(|(p, uv, _)| Some(sees(*p, self.portals.look(i, *p, *uv)?))).sum());
            let open = spots.iter().map(|(p, uv, _)| sees(*p, cosine_direction(uv.0, uv.1))).sum();
            let sunny = self.lights.suns.first().map_or(0.0, |sun| spots.iter().map(|(p, ..)| sees(*p, sun.dir)).sum());
            Cell { lamps, windows, open, sunny }
        })
    }

    /// Whether there is something above a point: a room, or a deep porch.
    pub fn covered(&self, p: Vec3) -> bool {
        let up = v3(0.0, 0.0, 1.0);
        self.accel.closest(&mut Stacks::new(), local(p - self.origin), up, 12.0).is_some()
    }

    /// The windows of the building.
    pub fn outlooks(&self) -> Vec<crate::lights::Outlook> {
        self.portals.outlooks(|p, d, far| self.accel.closest(&mut Stacks::new(), p, d, far).is_none())
    }

    fn find(&self, st: &mut Stacks, o: V3, d: V3) -> Found {
        let hit = self.accel.closest(st, o, d, f32::INFINITY);
        if let Some(t) = self.ground.as_ref().and_then(|g| g.hit(o, d))
            && hit.is_none_or(|h| t < h.t)
        {
            return Found::Ground(t);
        }
        hit.map_or(Found::Nothing, Found::Mesh)
    }

    fn ground_point(&self, o: V3, d: V3, t: f32, mat: u32) -> Point {
        let p = o + d * t;
        let up = v3(0.0, 0.0, 1.0);
        // The pattern is fixed to the drawing, not to the scene's centre.
        let uv = [p.x + (self.origin.x % 4096.0) as f32, p.y + (self.origin.y % 4096.0) as f32];
        Point { p, ng: up, ns: up, uv, tangents: Some((v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))), grow: [1.0; 2], mat, inst: u32::MAX, edge: NO_EDGE }
    }

    /// The pattern at a point, and the normal tilted by its relief; `size` is the width the
    /// viewer cannot resolve.
    fn look(&self, m: &Mat, pt: &Point, n: V3, size: f32, slant: f32, relief: bool) -> (Surface, V3) {
        // Too far to make out: average instead of flicker.
        let blur = (slant / (slant + 0.06 * m.pattern_scale).max(1e-6)).min(1.0);
        let blur = ((blur - 0.5) * 3.0).clamp(0.0, 1.0);
        if blur >= 1.0 {
            return (m.average, n);
        }
        let at = |du: f32, dv: f32| m.pattern.sample(f64::from(pt.uv[0]) + f64::from(du), f64::from(pt.uv[1]) + f64::from(dv));
        let s = at(0.0, 0.0);
        let seen = Surface {
            color: V3::from(s.color).lerp(V3::from(m.average.color), blur).into(),
            roughness: s.roughness + (m.average.roughness - s.roughness) * blur,
            height: s.height,
        };
        let Some((tu, tv)) = pt.tangents.filter(|_| relief && m.pattern.has_relief()) else { return (seen, n) };
        let e = size.clamp(0.000_15, 0.5);
        let (hu, hv) = ((at(e, 0.0).height - s.height) / e, (at(0.0, e).height - s.height) / e);
        let (hu, hv) = (hu.clamp(-2.0, 2.0), hv.clamp(-2.0, 2.0));
        let tilt = tu * hu + tv * hv;
        let tilt = tilt - n * tilt.dot(n);
        (seen, (n - tilt).unit_or(n))
    }

    /// The layers of the material laid on the surface. `n` tells apart from `ns` by the relief of the
    /// pattern; `size` is what the viewer cannot tell apart.
    fn dress(&self, m: &Mat, pt: &Point, eye: V3, seen: &Surface, (ns, n): (V3, V3), size: f32) -> Dressed {
        let base = m.surf(seen);
        if m.layers.is_empty() {
            return Dressed { surf: base, n, coat_n: n };
        }
        let inst = self.accel.instances.get(pt.inst as usize);
        let spot = layer::Spot { size, eye: eye.into(), ..self.spot(pt, ns, inst.map(|i| &i.to_world)) };
        let surf = m.layers.dress(base, &spot);
        let flat = |t: V3| t - ns * t.dot(ns);
        let (tilt, film) = (flat(V3::from(surf.tilt)), flat(V3::from(surf.film_tilt)));
        let under = (n - tilt).unit_or(ns);
        let coat_n = if surf.film > 0.0 || !film.is_black() { under.lerp((ns - film).unit_or(ns), surf.film).unit_or(ns) } else { under };
        Dressed { surf, n: under, coat_n }
    }

    fn spot(&self, pt: &Point, n: V3, to_world: Option<&Xf>) -> layer::Spot {
        let world = pt.p + self.shift;
        let (mut object, mut axes) = (world, [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)]);
        if let Some(x) = to_world {
            // The object's own directions, as long as those of the world.
            axes = [0, 1, 2].map(|k| v3(x.r[0].axis(k), x.r[1].axis(k), x.r[2].axis(k)).unit_or(axes[k]));
            object = pt.p - x.t;
            object = v3(object.dot(axes[0]), object.dot(axes[1]), object.dot(axes[2]));
        }
        let (tu, tv) = pt.tangents.unwrap_or_default();
        layer::Spot {
            world: world.into(),
            object: object.into(),
            axes: axes.map(Into::into),
            n: n.into(),
            uv: pt.uv,
            tangents: [tu.into(), tv.into()],
            grow: pt.grow,
            eye: [0.0; 3],
            edge: pt.edge,
            ground: pt.p.z - self.floor,
            size: FAR,
            time: self.time,
        }
    }

    fn visible(&self, st: &mut Stacks, o: V3, d: V3, tmax: f32, rule: Shadow) -> V3 {
        if self.ground.as_ref().and_then(|g| g.hit(o, d)).is_some_and(|t| t < tmax) {
            return V3::ZERO;
        }
        self.accel.transmittance(st, &self.mats, o, d, tmax, rule)
    }

    /// Work out what lamps and windows are worth at a point.
    fn weigh(&self, work: &mut Work, p: V3, toward: V3, cell: Option<&Cell>) {
        if !self.lights.is_empty() {
            self.lights.weigh(p, toward, cell.map(|c| &c.lamps), &mut work.lamps);
        }
        if !self.portals.is_empty() {
            self.portals.weigh(p, toward, cell.map(|c| &c.windows), &mut work.windows);
        }
    }

    /// Light that reaches a surface straight from the sun, lamps and the sky behind windows.
    /// Returns where the path goes on from; the density of its direction is still to be set.
    fn direct(&self, work: &mut Work, at: &Place, s: &mut Sampler, mut add: impl FnMut(V3)) -> From<'_> {
        let &Place { bsdf, p, n, .. } = at;
        let cell = self.cell(p);
        // A frosted plate is lit from behind too: choose as if it faced the lamp.
        self.weigh(work, p, if at.frosted { V3::ZERO } else { n }, cell);
        work.moved = true;
        let Work { stacks, lamps, windows, .. } = work;
        // Looking at what adds little is left to chance, and counts for more when done.
        let mut look = |s: &mut Sampler, d: V3, dist: f32, rule: Shadow, light: V3| {
            let light = at.through * light;
            let most = light.max_part();
            let mut k = 1.0;
            if most <= 0.0 || !(at.frosted || d.dot(at.ng) > 0.0) {
                return;
            }
            if most < at.faint {
                if s.loose() * at.faint >= most {
                    return;
                }
                k = at.faint / most;
            }
            add(light * self.visible(stacks, leave(p, at.ng, d), d, dist, rule) * k);
        };
        for sun in &self.lights.suns {
            let d = sun.sample(s.pair());
            let (f, pdf) = bsdf.eval(d);
            look(s, d, f32::INFINITY, Shadow::default(), f * sun.radiance() * (weigh(sun.pdf(), pdf * at.parts) / sun.pdf()));
        }
        let (some_lamps, some_windows) = (!self.lights.is_empty(), !self.portals.is_empty());
        // How many of each: by the light they are likely to bring, compared with the open sky and
        // the sun, which are found without them.
        let l = if some_lamps { lamps.total() } else { 0.0 };
        let w = if some_windows { windows.total() * self.sky_level } else { 0.0 };
        let (open, sunny) = match cell {
            Some(c) => (c.open, c.sunny),
            None if self.cells.is_empty() => (0.0, 0.0),
            None => (1.0, 1.0),
        };
        let sun = self.lights.suns.first().map_or(0.0, |s| s.irradiance.lum() * s.dir.dot(n).max(0.0));
        let all = l + w + 0.5 * (open * self.sky_level * std::f32::consts::PI + sunny * sun);
        let in_all = if at.bounced { LATER_LOOKS } else { FIRST_LOOKS };
        let count = |some: bool, part: f32| {
            if !some {
                return 0.0;
            }
            let share = if all > 0.0 { part / all } else { 0.5 };
            (share * in_all).clamp(0.1, MOST_LOOKS as f32)
        };
        let looks = (count(some_lamps, l), count(some_windows, w));
        // A fraction is the chance of one more.
        let whole = |s: &mut Sampler, x: f32| ((x + s.one()) as u32).min(MOST_LOOKS);
        if some_lamps {
            let (many, first) = (whole(s, looks.0), s.one());
            for k in 0..many {
                // One look in each equal part of the choice.
                let pick = (k as f32 + first) / many as f32;
                let Some(w) = self.lights.sample(p, cell.map(|c| &c.lamps), lamps, pick, s.pair()) else { continue };
                let (f, pdf) = bsdf.eval(w.dir);
                let density = w.pdf * looks.0;
                let rule = Shadow { skip_emissive: true, solid_blocks: false };
                look(s, w.dir, w.dist * 0.999_9 - 1e-4, rule, f * w.radiance * (weigh(density, pdf * at.parts) / density));
            }
            if !at.bounced {
                s.skip(MOST_LOOKS - many);
            }
        }
        if some_windows {
            let (many, first) = (whole(s, looks.1), s.one());
            for k in 0..many {
                let pick = (k as f32 + first) / many as f32;
                let Some(d) = self.portals.sample(p, cell.map(|c| &c.windows), windows, pick, s.pair()) else { continue };
                let (f, pdf) = bsdf.eval(d);
                if f.is_black() {
                    continue;
                }
                let density = self.portals.pdf(p, cell.map(|c| &c.windows), windows, d) * looks.1;
                if density > 1e-6 {
                    let rule = Shadow { skip_emissive: false, solid_blocks: true };
                    look(s, d, f32::INFINITY, rule, f * self.sky.radiance(d) * (weigh(density, pdf * at.parts) / density));
                }
            }
            if !at.bounced {
                s.skip(MOST_LOOKS - many);
            }
        }
        From { p, pdf: 0.0, cell, looks }
    }

    /// Colour, direction and distance of what a ray of the camera sees behind panes of glass, for
    /// the denoiser.
    fn behind(&self, stacks: &mut Stacks, mut o: V3, d: V3, pixel: f32, mut travelled: f32, limits: Limits) -> (V3, V3, f32) {
        for _ in 0..MAX_PASSES {
            let pt = match self.find(stacks, o, d) {
                Found::Nothing => break,
                Found::Mesh(h) => {
                    travelled += h.t;
                    let Some(p) = self.accel.point(&h) else { break };
                    p
                }
                Found::Ground(t) => {
                    travelled += t;
                    self.ground_point(o, d, t, self.ground.as_ref().map_or(0, |g| g.mat))
                }
            };
            let Some(m) = self.mats.get((pt.mat & MATERIAL) as usize) else { break };
            let pane = pt.mat & (PANE | SHEET) != 0 && pt.mat & SEE_THROUGH != 0 && m.transmission > 0.5 && m.is_clear();
            if m.opacity < 0.5 || pane {
                o = leave(pt.p, pt.ng, d);
                continue;
            }
            let side = |n: V3| if pt.ng.dot(d) < 0.0 { n } else { -n };
            let size = travelled * pixel * 0.7;
            let slant = size / pt.ng.dot(d).abs().max(0.02);
            let (look, n) = self.look(m, &pt, side(pt.ns), size, slant, true);
            if m.emission.lum() > 2.0 * limits.level {
                return (V3::splat(GLOW), n, travelled);
            }
            let dressed = self.dress(m, &pt, d, &look, (side(pt.ns), n), slant);
            let color = V3::from(dressed.surf.color);
            let color = if m.natural { varied(m, &pt, slant, color) } else { color };
            let clear = pt.mat & SEE_THROUGH != 0 && m.transmission > 0.5;
            let albedo = if clear { V3::ONE } else { dressed.bsdf(m, &pt, -d, color, false, 0.0).albedo };
            let n = dressed.n;
            return (albedo.min(V3::ONE), n, travelled);
        }
        (V3::ONE, V3::ZERO, 1e4)
    }

    fn sun_disc(&self, s: &Sun, d: V3, from: Option<From>, matte: bool) -> V3 {
        if !s.sees(d) {
            return V3::ZERO;
        }
        match from {
            Some(f) => s.radiance() * weigh(f.pdf, s.pdf()),
            // Sunlight focused by mirrors and glass is left out: only fireflies ever find it.
            None if matte => V3::ZERO,
            None => s.radiance(),
        }
    }

    /// The light that a white surface gives back at a spot, from one path.
    pub fn light_at(&self, work: &mut Work, at: &Spot, pixel: f32, limits: Limits, s: &mut Sampler) -> V3 {
        let b = Bsdf::white(at.n);
        let mut light = V3::ZERO;
        let here =
            Place { bsdf: &b, p: at.p, ng: at.ng, n: at.n, frosted: false, bounced: true, through: V3::ONE, faint: limits.level * FAINT, parts: 1.0 };
        let left = self.direct(work, &here, s, |c| limits.add(&mut light, c, true));
        if let Some(w) = b.sample(s.one(), s.pair()).filter(|w| w.wi.dot(at.ng) > 0.0) {
            let walk = Walk {
                o: leave(at.p, at.ng, w.wi),
                d: w.wi.unit_or(at.n),
                from: Some(From { pdf: w.pdf, ..left }),
                through: V3::ONE,
                parts: 1.0,
                bounces: 2,
                matte: true,
                camera: false,
                guided: true,
                travelled: 0.0,
            };
            light += self.follow(work, walk, pixel, limits, s).color;
        }
        light
    }

    /// What is seen of the shape of a [`crate::preview`], `None` beside it.
    pub fn in_studio(&self, stacks: &mut Stacks, o: V3, d: V3, pixel: f32, studio: &Studio, k: u32) -> Option<V3> {
        let h = self.accel.closest(stacks, o, d, f32::INFINITY)?;
        let pt = self.accel.point(&h)?;
        let m = self.mats.get((pt.mat & MATERIAL) as usize)?;
        let side = |n: V3| if pt.ng.dot(d) < 0.0 { n } else { -n };
        let (ng, ns) = (side(pt.ng), side(pt.ns));
        let size = h.t * pixel;
        let slant = size / ng.dot(d).abs().max(0.02);
        let (look, n) = self.look(m, &pt, ns, size, slant, true);
        let mut dressed = self.dress(m, &pt, d, &look, (ns, n), (size * slant).sqrt());
        let toward = |n: V3| if -n.dot(d) < 0.02 { (n - d * (0.02 + n.dot(d))).unit_or(ng) } else { n };
        (dressed.n, dressed.coat_n) = (toward(dressed.n), toward(dressed.coat_n));
        let color = V3::from(dressed.surf.color);
        let mut light = studio.shine(&dressed.bsdf(m, &pt, -d, color, false, 0.0), k);
        let clear = m.transmission * (1.0 - dressed.surf.cover);
        if clear > 0.0 {
            let n = dressed.n.lerp(dressed.coat_n, dressed.surf.film).unit_or(ns);
            let r = fresnel(-n.dot(d), m.ior);
            // Through both sides of the shape, which turns what stands behind it upside down.
            let through = (d * 2.0 + n * (0.9 * n.dot(d).abs()) - v3(0.0, 0.0, d.z)).unit_or(d);
            let blurred = (m.roughness / CLEAR_ROUGHNESS).min(1.0);
            let seen = studio.behind(through).lerp(V3::splat(0.55), blurred * blurred);
            let mirrored = d - n * (2.0 * d.dot(n));
            let glass = seen * m.tint(0) * m.tint(0) * (1.0 - r) + studio.light(mirrored) * r;
            light = light.lerp(glass, clear);
        }
        // The same share of what glows as a picture by day shows.
        light += m.emission * V3::from(dressed.surf.glow) * 0.25;
        Some(light.lerp(studio.behind(d), 1.0 - m.opacity))
    }

    pub fn path(&self, work: &mut Work, o: V3, d: V3, pixel: f32, limits: Limits, s: &mut Sampler) -> Path {
        let walk = Walk { o, d, from: None, through: V3::ONE, parts: 1.0, bounces: 0, matte: false, camera: true, guided: false, travelled: 0.0 };
        self.follow(work, walk, pixel, limits, s)
    }

    fn follow(&self, work: &mut Work, walk: Walk, pixel: f32, limits: Limits, s: &mut Sampler) -> Path {
        let Walk { mut o, mut d, mut from, mut through, mut parts, mut bounces, mut matte, mut camera, mut guided, mut travelled } = walk;
        let mut out = Path { color: V3::ZERO, albedo: V3::ONE, normal: V3::ZERO, depth: 0.0 };
        let mut light = V3::ZERO;
        // A bend through thick glass since the last scattering.
        let mut bent = false;
        let mut water: Option<u32> = None;
        let mut passes = 0;
        // Of this path, the sketch knows where it could have ended.
        let mut told = false;
        let add = |light: &mut V3, c: V3, bounced: bool| limits.add(light, c, bounced);
        while o.is_finite() && d.is_finite() {
            let found = self.find(&mut work.stacks, o, d);
            let dist = match &found {
                Found::Mesh(h) => h.t,
                Found::Ground(t) => *t,
                Found::Nothing => f32::INFINITY,
            };
            if !camera && !self.lights.is_empty() && !(bent && matte) {
                let known = from.map(|f| (f.p, f.cell.map(|c| &c.lamps), &work.lamps));
                self.lights.crossed(o, d, dist, known, |c, pdf| {
                    let w = from.map_or(1.0, |f| weigh(f.pdf, pdf * f.looks.0));
                    add(&mut light, through * c * w, bounces > 1);
                });
            }
            if let Some(m) = water.and_then(|m| self.mats.get(m as usize))
                && dist < f32::INFINITY
            {
                through *= (m.absorption * -dist).map(bidcad_scene::pattern::det::exp);
            }
            let (pt, haze) = match found {
                Found::Nothing => {
                    let w = match from {
                        Some(f) if !self.portals.is_empty() => {
                            weigh(f.pdf, self.portals.pdf(f.p, f.cell.map(|c| &c.windows), &work.windows, d) * f.looks.1)
                        }
                        _ => 1.0,
                    };
                    let mut c = self.sky.radiance(d) * w;
                    add(&mut light, through * c, bounces > 1);
                    c = self.lights.suns.iter().fold(V3::ZERO, |a, s| a + self.sun_disc(s, d, from, matte));
                    add(&mut light, through * c, bounces > 1);
                    if !guided {
                        out.depth = 1e4;
                    }
                    break;
                }
                Found::Mesh(h) => match self.accel.point(&h) {
                    Some(p) => (p, 0.0),
                    None => break,
                },
                Found::Ground(t) => {
                    let m = self.ground.as_ref().map_or(0, |g| g.mat);
                    (self.ground_point(o, d, t, m), 1.0 - bidcad_scene::pattern::det::exp(-t / GROUND_HAZE))
                }
            };
            let Some(m) = self.mats.get((pt.mat & MATERIAL) as usize) else { break };
            travelled += dist;
            if haze > 0.0 {
                let far = v3(d.x, d.y, 0.0).unit_or(v3(1.0, 0.0, 0.0));
                add(&mut light, through * self.sky.radiance(far) * haze, bounces > 1);
                through = through * (1.0 - haze);
            }
            // Partly there: the ray goes on as if nothing were in the way.
            if m.opacity < 1.0 && s.one() >= m.opacity {
                passes += 1;
                if passes > MAX_PASSES {
                    break;
                }
                o = leave(pt.p, pt.ng, d);
                continue;
            }
            let front = pt.ng.dot(d) < 0.0;
            let side = |n: V3| if front { n } else { -n };
            let (ng, ns) = (side(pt.ng), side(pt.ns));
            // How much of the surface one pixel covers; bounced light sees no fine relief.
            let size = travelled * pixel * if bounces == 0 { 0.7 } else { 4.0 };
            let slant = size / ng.dot(d).abs().max(0.02);
            // Seen through matte light, only its average colour matters.
            let (look, tilted) = if matte { (m.average, ns) } else { self.look(m, &pt, ns, size, slant, bounces == 0) };
            let mut dressed = self.dress(m, &pt, d, &look, (ns, tilted), if matte { FAR } else { (size * slant).sqrt() });
            if !m.emission.is_black() {
                // The picture on a lamp is for the eye: what it lights gets its mean.
                let glow = if from.is_none() {
                    let glow = V3::from(dressed.surf.glow);
                    if m.sign { glow * Layers::eyed((m.emission * glow).into()) } else { glow }
                } else {
                    V3::ONE
                };
                let w = match from {
                    Some(f) => {
                        let known = (f.p, f.cell.map(|c| &c.lamps), &work.lamps);
                        weigh(f.pdf, self.lights.glow_pdf(pt.inst, pt.mat, known, pt.p, pt.ng.dot(d)) * f.looks.0)
                    }
                    None if bent && matte => 0.0,
                    None => 1.0,
                };
                add(&mut light, through * m.emission * glow * w, bounces > 1);
            }
            let glass = pt.mat & SEE_THROUGH != 0 && m.transmission > 0.0 && (m.transmission >= 1.0 || s.one() < m.transmission);
            // Dust and snow on glass are not glass.
            let glass = glass && (dressed.surf.cover <= 0.0 || s.one() >= dressed.surf.cover);
            let thin = pt.mat & (PANE | SHEET) != 0;
            // Never seen from behind.
            let toward = |n: V3| {
                let facing = -n.dot(d);
                if facing < 0.02 { (n - d * (0.02 - facing)).unit_or(ng) } else { n }
            };
            (dressed.n, dressed.coat_n) = (toward(dressed.n), toward(dressed.coat_n));
            let n = dressed.n;
            let clear = m.is_clear();
            let guide = |out: &mut Path, guided: &mut bool, albedo: V3| {
                if !*guided {
                    *guided = true;
                    // A lamp is told from what it lights by a colour that no surface has.
                    let lamp = m.emission.lum() > 2.0 * limits.level;
                    (out.albedo, out.normal, out.depth) = (if lamp { V3::splat(GLOW) } else { albedo.min(V3::ONE) }, n, travelled);
                }
            };
            if glass && thin && clear {
                let r = m.reflectance(ng.dot(d), pt.mat);
                // What is seen in a pane is what lies behind it, or if it mirrors more than it
                // lets through, the pane: the same for every sample, whichever way that one goes.
                if r > 0.5 {
                    guide(&mut out, &mut guided, V3::ONE);
                }
                if s.one() >= r {
                    passes += 1;
                    if passes > MAX_PASSES {
                        break;
                    }
                    through *= m.tint(pt.mat);
                    o = leave(pt.p, pt.ng, d);
                    if dressed.surf.film > 0.0 {
                        // A drop on the glass is a lens.
                        d = (d + (dressed.coat_n - ns) * 0.45).unit_or(d);
                    }
                    continue;
                }
                if !guided {
                    guided = true;
                    (out.albedo, out.normal, out.depth) = self.behind(&mut work.stacks, leave(pt.p, pt.ng, d), d, pixel, travelled, limits);
                }
                d = (d - n * (2.0 * d.dot(n))).unit_or(ng);
                if d.dot(ng) <= 0.0 {
                    break;
                }
                (from, camera) = (None, false);
            } else if glass && !thin {
                guide(&mut out, &mut guided, V3::ONE);
                let (u, uv) = (s.one(), s.pair());
                let h = if m.roughness < 0.04 {
                    n
                } else {
                    let f = Frame::new(n);
                    f.world(visible_normal(f.local(-d), (m.roughness * m.roughness).max(1e-3), uv.0, uv.1))
                };
                let eta = if front { m.ior } else { 1.0 / m.ior };
                let k = 1.0 / eta;
                // Light a rough facet would send to the wrong side leaves as from a smooth one.
                let turned = [h, n].into_iter().find_map(|h| {
                    let cos = -d.dot(h);
                    if u < fresnel(cos, eta) {
                        let r = d + h * (2.0 * cos);
                        (r.dot(ng) > 0.0).then_some((r, true))
                    } else {
                        let c2 = (1.0 - k * k * (1.0 - cos * cos)).max(0.0).sqrt();
                        let r = d * k + h * (k * cos - c2);
                        (r.dot(ng) < 0.0).then_some((r, false))
                    }
                });
                let Some((to, mirrored)) = turned else { break };
                d = to.unit_or(d);
                if !mirrored {
                    // Light is denser inside.
                    through = through * m.face_tint * (k * k);
                    if m.water {
                        water = front.then_some(pt.mat & MATERIAL);
                    }
                    bent = true;
                }
                (from, camera) = (None, false);
            } else {
                let frosted = glass && thin;
                let color = V3::from(dressed.surf.color);
                let color = if m.natural && !matte { varied(m, &pt, slant, color) } else { color };
                let b = dressed.bsdf(m, &pt, -d, color, frosted, if matte { CALM_ALPHA } else { 0.0 });
                // Light comes from the other side as well.
                let both = frosted || m.thin > 0.0;
                guide(&mut out, &mut guided, b.albedo);
                // How light it is here is known already, or will be.
                if matte
                    && !both
                    && (dressed.surf.metallic < 0.5 || dressed.surf.roughness > 0.2)
                    && (work.spots.is_some() || work.remember)
                    && Memory::may_end(pt.p, self.eye, dist)
                {
                    let spot = Spot { p: pt.p, ng, n };
                    match &mut work.spots {
                        Some(list) if !told => {
                            list.push(spot);
                            told = true;
                        }
                        Some(_) => {}
                        None => {
                            if let Some(l) = self.memory.at(&spot, (s.loose(), s.loose())) {
                                add(&mut light, through * b.albedo * l, true);
                                break;
                            }
                        }
                    }
                }
                let faint = limits.level * FAINT;
                let branches = if bounces == 0 && !both { self.branches } else { 1 };
                let here = Place { bsdf: &b, p: pt.p, ng, n, frosted: both, bounced: bounces > 0, through, faint, parts: branches as f32 };
                let left = self.direct(work, &here, s, |c| add(&mut light, c, bounces > 0));
                if bounces >= self.max_bounces {
                    break;
                }
                // Light from all around is what is found least easily: several branches look for it.
                if branches > 1 {
                    through = through * (1.0 / branches as f32);
                    parts *= branches as f32;
                    work.moved = false;
                    for i in 1..branches {
                        let mut s = s.branch(i, branches);
                        let Some(w) = b.sample(s.one(), s.pair()).filter(|w| w.wi.dot(ng) > 0.0) else { continue };
                        if std::mem::take(&mut work.moved) {
                            self.weigh(work, pt.p, n, left.cell);
                        }
                        let walk = Walk {
                            o: leave(pt.p, pt.ng, w.wi.unit_or(n)),
                            d: w.wi.unit_or(n),
                            from: Some(From { pdf: w.pdf * branches as f32, ..left }),
                            through: through * w.weight,
                            parts,
                            bounces: 1,
                            matte: matte || w.wide,
                            camera: false,
                            guided: true,
                            travelled,
                        };
                        light += self.follow(work, walk, pixel, limits, &mut s).color;
                    }
                    *s = s.branch(0, branches);
                    if std::mem::take(&mut work.moved) {
                        self.weigh(work, pt.p, n, left.cell);
                    }
                }
                let Some(w) = b.sample(s.one(), s.pair()) else { break };
                if !both && w.wi.dot(ng) <= 0.0 {
                    break;
                }
                through *= w.weight;
                d = w.wi.unit_or(n);
                from = Some(From { pdf: w.pdf * branches as f32, ..left });
                matte |= w.wide;
                (camera, bent) = (false, false);
            }
            bounces += 1;
            if bounces > self.max_bounces + 8 {
                break;
            }
            if bounces > 1 {
                // Paths that carry little end sooner; the others stand in for them.
                let keep = (through.max_part() * parts * 1.15).clamp(0.0, 0.95);
                if keep <= 0.0 || s.one() >= keep {
                    break;
                }
                through = through * (1.0 / keep);
            }
            o = leave(pt.p, pt.ng, d);
        }
        out.color = light;
        out
    }
}
