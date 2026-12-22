//! Paths of light, followed from the camera.
//!
//! At every matte or glossy surface the sun, one lamp and, in rooms, one window are looked at
//! directly, and one direction is followed further; what both ways find is weighted by how likely
//! each was to find it. Window glass lets the direct looks through, so sunlight enters rooms
//! without noise. Thick glass bends the followed paths, but its shadows are straight and tinted.

use bidcad_geom::Vec3;
use bidcad_scene::Scene;
use bidcad_scene::pattern::Sample as Surface;

use crate::accel::{Accel, Hit, MATERIAL, PANE, Point, SEE_THROUGH, SHEET, Shadow, Stacks};
use crate::bsdf::{Body, Bsdf, Look, visible_normal};
use crate::camera::reachable;
use crate::lights::{Lights, Portals};
use crate::material::{Mat, default_ground, fresnel};
use crate::math::{Frame, V3, v3};
use crate::sampler::Sampler;
use crate::sky::{Sky, Sun};
use crate::{Environment, Options};

/// Surfaces a path may cross without scattering.
const MAX_PASSES: u32 = 64;
/// Microfacet roughness used at least after a matte surface: sharp caustics turn into soft ones.
const CALM_ALPHA: f32 = 0.10;
/// The ground lies this far below its level, so floors at the same height hide it.
const GROUND_DROP: f64 = 0.003;
/// Distance at which the ground fades into the haze of the horizon, metres.
const GROUND_HAZE: f32 = 900.0;

pub struct World {
    pub origin: Vec3,
    pub accel: Accel,
    mats: Vec<Mat>,
    lights: Lights,
    portals: Portals,
    sky: Sky,
    /// Height and material.
    ground: Option<(f32, u32)>,
    max_bounces: u32,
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
}

impl Limits {
    pub const NONE: Limits = Limits { direct: f32::MAX, bounced: f32::MAX };
}

/// Where the last scattering happened, for weighing lights that are found by chance.
#[derive(Clone, Copy)]
struct From {
    p: V3,
    n: V3,
    pdf: f32,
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

impl World {
    pub fn new(scene: &Scene, o: &Options) -> World {
        let origin = match scene.bounds {
            Some((a, b)) if reachable(a) && reachable(b) => (a + b) * 0.5,
            _ => Vec3::ZERO,
        };
        let s = &scene.settings;
        let mut mats: Vec<Mat> = scene.materials.iter().map(Mat::new).collect();
        if mats.is_empty() {
            mats.push(Mat::new(&bidcad_doc::Material3d::default()));
        }
        let accel = Accel::build(scene, &mats, origin);
        let (sky, sun) = match o.environment {
            Environment::Daylight => Sky::daylight(s),
            Environment::Uniform(c) => (Sky::uniform(V3::from(c.map(|x| if x.is_finite() { x.clamp(0.0, 1e6) } else { 0.0 }))), None),
        };
        let ground = (s.ground && s.ground_level.is_finite()).then(|| {
            let m = scene.materials.iter().position(|m| m.name == s.ground_material).unwrap_or_else(|| {
                mats.push(Mat::new(&default_ground()));
                mats.len() - 1
            });
            ((s.ground_level - GROUND_DROP - origin.z) as f32, m as u32)
        });
        let lights = Lights::new(scene, &accel, &mats, origin, sun);
        // At night there is nothing to look for in the windows.
        let portals = if sky.radiance(v3(0.0, 0.0, 1.0)).lum() > 0.004 || lights.is_empty() { Portals::new(&accel) } else { Portals::default() };
        World { origin, accel, mats, lights, portals, sky, ground, max_bounces: o.max_bounces.clamp(1, 64) }
    }

    fn find(&self, st: &mut Stacks, o: V3, d: V3) -> Found {
        let hit = self.accel.closest(st, o, d, f32::INFINITY);
        if let Some((z, _)) = self.ground
            && d.z < -1e-6
            && o.z > z
        {
            let t = (z - o.z) / d.z;
            if hit.is_none_or(|h| t < h.t) {
                return Found::Ground(t);
            }
        }
        hit.map_or(Found::Nothing, Found::Mesh)
    }

    fn ground_point(&self, o: V3, d: V3, t: f32, mat: u32) -> Point {
        let p = o + d * t;
        let up = v3(0.0, 0.0, 1.0);
        // The pattern is fixed to the drawing, not to the scene's centre.
        let uv = [p.x + (self.origin.x % 4096.0) as f32, p.y + (self.origin.y % 4096.0) as f32];
        Point { p, ng: up, ns: up, uv, tangents: Some((v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))), mat, inst: u32::MAX }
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

    fn visible(&self, st: &mut Stacks, o: V3, d: V3, tmax: f32, rule: Shadow) -> V3 {
        if let Some((z, _)) = self.ground
            && d.z < 0.0
            && o.z > z
            && (z - o.z) / d.z < tmax
        {
            return V3::ZERO;
        }
        self.accel.transmittance(st, &self.mats, o, d, tmax, rule)
    }

    /// Light that reaches a surface straight from the sun, a lamp and the sky behind a window.
    fn direct(&self, st: &mut Stacks, b: &Bsdf, pt: &Point, n: V3, frosted: bool, bounced: bool, s: &mut Sampler, mut add: impl FnMut(V3)) {
        let useful = |d: V3| frosted || d.dot(pt.ng) > 0.0;
        for sun in &self.lights.suns {
            let d = sun.sample(s.pair());
            let (f, pdf) = b.eval(d);
            if f.is_black() || !useful(d) {
                continue;
            }
            let k = weigh(sun.pdf(), pdf) / sun.pdf();
            let seen = self.visible(st, leave(pt.p, pt.ng, d), d, f32::INFINITY, Shadow::default());
            add(f * sun.radiance() * seen * k);
        }
        // Bounced light looks at a lamp or at a window, not at both.
        let both = !self.lights.is_empty() && !self.portals.is_empty() && bounced;
        let (lamp, window, k) = if both { if s.one() < 0.5 { (true, false, 2.0) } else { (false, true, 2.0) } } else { (true, true, 1.0) };
        if lamp && !self.lights.is_empty() {
            let (pick, uv) = (s.one(), s.pair());
            // A frosted plate is lit from behind too: choose as if it faced the lamp.
            let toward = if frosted { V3::ZERO } else { n };
            if let Some(w) = self.lights.sample(pt.p, toward, pick, uv) {
                let (f, pdf) = b.eval(w.dir);
                if !f.is_black() && useful(w.dir) {
                    let o = leave(pt.p, pt.ng, w.dir);
                    let seen = self.visible(st, o, w.dir, w.dist * 0.999_9 - 1e-4, Shadow { skip_emissive: true, solid_blocks: false });
                    add(f * w.radiance * seen * (k * weigh(w.pdf, pdf) / w.pdf));
                }
            }
        }
        if window && !self.portals.is_empty() {
            let (pick, uv) = (s.one(), s.pair());
            let toward = if frosted { V3::ZERO } else { n };
            if let Some(d) = self.portals.sample(pt.p, toward, pick, uv) {
                let (f, pdf) = b.eval(d);
                let p = self.portals.pdf(pt.p, toward, d);
                if !f.is_black() && useful(d) && p > 1e-6 {
                    let light = self.sky.radiance(d);
                    let seen = self.visible(st, leave(pt.p, pt.ng, d), d, f32::INFINITY, Shadow { skip_emissive: false, solid_blocks: true });
                    add(f * light * seen * (k * weigh(p, pdf) / p));
                }
            }
        }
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

    pub fn path(&self, mut o: V3, mut d: V3, pixel: f32, limits: Limits, s: &mut Sampler) -> Path {
        let mut out = Path { color: V3::ZERO, albedo: V3::ONE, normal: V3::ZERO, depth: 0.0 };
        let mut guided = false;
        let mut st = Stacks::new();
        let mut through = V3::ONE;
        let mut light = V3::ZERO;
        let mut from: Option<From> = None;
        // Scatterings so far; a matte one among them; a bend through thick glass since the last.
        let (mut bounces, mut matte, mut bent, mut camera) = (0u32, false, false, true);
        let mut water: Option<u32> = None;
        let mut travelled = 0.0;
        let mut passes = 0;
        let add = |light: &mut V3, c: V3, bounced: bool| {
            let top = if bounced { limits.bounced } else { limits.direct };
            let l = c.max_part();
            if l.is_finite() && c.min_part() >= 0.0 {
                *light += if l > top { c * (top / l) } else { c };
            }
        };
        while o.is_finite() && d.is_finite() {
            let found = self.find(&mut st, o, d);
            let dist = match &found {
                Found::Mesh(h) => h.t,
                Found::Ground(t) => *t,
                Found::Nothing => f32::INFINITY,
            };
            if !camera && !self.lights.is_empty() && !(bent && matte) {
                let known = from.map(|f| (f.p, f.n));
                self.lights.crossed(o, d, dist, known, |c, pdf| {
                    let w = from.map_or(1.0, |f| weigh(f.pdf, pdf));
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
                        Some(f) if !self.portals.is_empty() => weigh(f.pdf, self.portals.pdf(f.p, f.n, d)),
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
                    let m = self.ground.map_or(0, |g| g.1);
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
            if !m.emission.is_black() {
                let w = match from {
                    Some(f) => weigh(f.pdf, self.lights.glow_pdf(pt.inst, pt.mat, (f.p, f.n), pt.p, pt.ng.dot(d))),
                    None if bent && matte => 0.0,
                    None => 1.0,
                };
                add(&mut light, through * m.emission * w, bounces > 1);
            }
            let front = pt.ng.dot(d) < 0.0;
            let side = |n: V3| if front { n } else { -n };
            let (ng, ns) = (side(pt.ng), side(pt.ns));
            // How much of the surface one pixel covers; bounced light sees no fine relief.
            let size = travelled * pixel * if bounces == 0 { 0.7 } else { 4.0 };
            let slant = size / ng.dot(d).abs().max(0.02);
            let glass = pt.mat & SEE_THROUGH != 0 && m.transmission > 0.0 && (m.transmission >= 1.0 || s.one() < m.transmission);
            let thin = pt.mat & (PANE | SHEET) != 0;
            // Seen through matte light, only its average colour matters.
            let (look, mut n) = if matte { (m.average, ns) } else { self.look(m, &pt, ns, size, slant, bounces == 0) };
            // Never seen from behind.
            let facing = -n.dot(d);
            if facing < 0.02 {
                n = (n - d * (0.02 - facing)).unit_or(ng);
            }
            // Lawns and gravel reach far: larger, turned copies of the pattern hide its repeats.
            let vary = |c: V3| {
                let (x, y) = (pt.uv[0] * 0.169 + pt.uv[1] * 0.127, pt.uv[1] * 0.169 - pt.uv[0] * 0.127);
                let far =
                    |k: f32| V3::from(m.pattern.sample(f64::from(x * k), f64::from(y * k)).color).lum() / V3::from(m.average.color).lum().max(1e-4);
                c * (1.0 + (0.25 * far(1.0) + 0.20 * far(0.213) - 0.45) / (1.0 + slant)).clamp(0.5, 1.6)
            };
            let clear = m.is_clear();
            let guide = |out: &mut Path, guided: &mut bool, albedo: V3| {
                if !*guided {
                    *guided = true;
                    (out.albedo, out.normal, out.depth) = (albedo.min(V3::ONE), n, travelled);
                }
            };
            if glass && thin && clear {
                let r = m.reflectance(ng.dot(d), pt.mat);
                if s.one() >= r {
                    passes += 1;
                    if passes > MAX_PASSES {
                        break;
                    }
                    through *= m.tint(pt.mat);
                    o = leave(pt.p, pt.ng, d);
                    continue;
                }
                guide(&mut out, &mut guided, V3::ONE);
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
                let color = V3::from(look.color);
                let color = if m.natural && !matte { vary(color) } else { color };
                let b = Bsdf::new(&Look {
                    n,
                    wo: -d,
                    body: if frosted { Body::Frosted(m.tint(pt.mat)) } else { Body::Matte(color) },
                    metal: color,
                    metallic: m.metallic,
                    roughness: look.roughness,
                    ior: m.ior,
                    clearcoat: m.clearcoat,
                    min_alpha: if matte { CALM_ALPHA } else { 0.0 },
                });
                guide(&mut out, &mut guided, b.albedo);
                let here = Point { ng, ..pt };
                self.direct(&mut st, &b, &here, n, frosted, bounces > 0, s, |c| add(&mut light, through * c, bounces > 0));
                if bounces >= self.max_bounces {
                    break;
                }
                let Some(w) = b.sample(s.one(), s.pair()) else { break };
                if !frosted && w.wi.dot(ng) <= 0.0 {
                    break;
                }
                through *= w.weight;
                d = w.wi.unit_or(n);
                from = Some(From { p: pt.p, n: if frosted { V3::ZERO } else { n }, pdf: w.pdf });
                matte |= w.wide;
                (camera, bent) = (false, false);
            }
            bounces += 1;
            if bounces > self.max_bounces + 8 {
                break;
            }
            if bounces > 1 {
                // Paths that carry little end sooner; the others stand in for them.
                let keep = (through.max_part() * 1.15).clamp(0.0, 0.95);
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
