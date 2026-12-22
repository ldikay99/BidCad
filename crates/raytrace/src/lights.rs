//! Lamps and glowing surfaces: choosing one, a point on it, and the density of that choice.

use std::collections::BTreeMap;

use bidcad_doc::LightKind;
use bidcad_geom::Vec3;
use bidcad_scene::Scene;
use bidcad_scene::pattern::det;

use crate::accel::{Accel, MATERIAL};
use crate::cells::{Choice, Worth};
use crate::material::Mat;
use crate::math::{Frame, V3, placement, v3};
use crate::sky::Sun;

/// Lamps used at most; the strongest are kept.
const MAX_LIGHTS: usize = 2048;
/// Triangles of glowing meshes sampled directly; paths still find the light of the rest.
const MAX_GLOW_TRIANGLES: usize = 300_000;
const MAX_SUNS: usize = 8;
/// Radius of a point light without a size, metres.
const POINT_RADIUS: f64 = 0.03;

enum Shape {
    Sphere,
    /// Half sides and the side it shines to.
    Rect {
        u: V3,
        v: V3,
        n: V3,
    },
    Mesh {
        tris: Vec<[V3; 3]>,
        sum: Vec<f32>,
    },
}

struct Cone {
    axis: V3,
    outer: f32,
    inner: f32,
}

pub struct Light {
    shape: Shape,
    center: V3,
    radius: f32,
    area: f32,
    radiance: V3,
    power: f32,
    cone: Option<Cone>,
}

/// A way to a light.
pub struct Way {
    pub dir: V3,
    pub dist: f32,
    pub radiance: V3,
    /// Per steradian, of this light being chosen and this point on it.
    pub pdf: f32,
}

#[derive(Default)]
pub struct Lights {
    list: Vec<Light>,
    pub suns: Vec<Sun>,
    /// Glowing parts: (object, material) to light.
    glow: BTreeMap<(u32, u32), u32>,
    /// Lamps that have no surface in the scene: a ball around each.
    bare: Vec<Ball>,
}

struct Ball {
    center: V3,
    radius: f32,
    light: u32,
}

impl Lights {
    /// `dim` is how much of their watts the lamps give (suns always give all).
    pub fn new(scene: &Scene, accel: &Accel, mats: &[Mat], origin: Vec3, sun: Option<Sun>, dim: f32) -> Lights {
        let mut out = Lights { suns: sun.into_iter().collect(), ..Lights::default() };
        let mut found: Vec<(Option<(u32, u32)>, Light)> = Vec::new();
        for l in &scene.lights {
            let Some((to_world, _)) = placement(&l.transform, origin) else { continue };
            let color = V3::from(l.color).map(|c| if c.is_finite() { c.max(0.0) } else { 0.0 });
            if !(l.power.is_finite() && l.power > 0.0) || color.is_black() {
                continue;
            }
            let power = color * l.power.min(1e9) as f32 * if l.kind == LightKind::Sun { 1.0 } else { dim };
            let z = to_world.dir(v3(0.0, 0.0, 1.0));
            let axis = (-z).unit_or(v3(0.0, 0.0, -1.0));
            let size = l.size.map(|s| if s.is_finite() { s.abs().min(1e4) } else { 0.0 });
            let light = match l.kind {
                LightKind::Sun => {
                    if out.suns.len() < MAX_SUNS {
                        let angle = if l.angle.is_finite() && l.angle > 0.0 { l.angle * 0.5 } else { 0.004_65 };
                        out.suns.push(Sun::new(-axis, power, angle as f32));
                    }
                    continue;
                }
                LightKind::Point | LightKind::Spot => {
                    let r = if size[0] > 1e-4 { size[0] } else { POINT_RADIUS } as f32;
                    let area = 4.0 * std::f32::consts::PI * r * r;
                    let (cone, share) = if l.kind == LightKind::Spot {
                        let half = if l.angle.is_finite() && l.angle > 0.0 { (l.angle * 0.5).min(std::f64::consts::PI) } else { 0.4 } as f32;
                        let blend = if l.blend.is_finite() { l.blend.clamp(0.0, 1.0) } else { 0.0 } as f32;
                        let cos = |a: f32| det::sincos_turn(a / std::f32::consts::TAU).1;
                        let (outer, inner) = (cos(half), cos(half * (1.0 - blend)));
                        // Smoothstep edge: half of the band counts.
                        (Some(Cone { axis, outer, inner }), (1.0 - 0.5 * (outer + inner)) * 0.5)
                    } else {
                        (None, 1.0)
                    };
                    Light {
                        shape: Shape::Sphere,
                        center: to_world.t,
                        radius: r,
                        area,
                        radiance: power * (std::f32::consts::FRAC_1_PI / (area * share.max(1e-5))),
                        power: power.lum() / share.max(1e-5),
                        cone,
                    }
                }
                LightKind::Area => {
                    let sx = if size[0] > 1e-4 { size[0] } else { 1.0 };
                    let sy = if size[1] > 1e-4 { size[1] } else { sx };
                    let u = to_world.dir(v3(sx as f32 * 0.5, 0.0, 0.0));
                    let v = to_world.dir(v3(0.0, sy as f32 * 0.5, 0.0));
                    let n = u.cross(v);
                    let area = 4.0 * n.len();
                    if !(area > 1e-12 && area.is_finite()) {
                        continue;
                    }
                    let n = n.unit_or(axis);
                    let n = if n.dot(axis) < 0.0 { -n } else { n };
                    Light {
                        shape: Shape::Rect { u, v, n },
                        center: to_world.t,
                        radius: (u.len2() + v.len2()).sqrt(),
                        area,
                        radiance: power * (std::f32::consts::FRAC_1_PI / area),
                        // Compared with a point light, which shines all around.
                        power: power.lum() * 4.0,
                        cone: None,
                    }
                }
            };
            found.push((None, light));
        }
        let mut budget = MAX_GLOW_TRIANGLES;
        for (i, inst) in accel.instances.iter().enumerate() {
            let mut parts: BTreeMap<u32, Vec<[V3; 3]>> = BTreeMap::new();
            for (t, p) in accel.special(inst) {
                if mats.get((t.mat & MATERIAL) as usize).is_some_and(|m| !m.emission.is_black()) {
                    parts.entry(t.mat & MATERIAL).or_default().push(p);
                }
            }
            for (m, tris) in parts {
                let Some(mat) = mats.get(m as usize).filter(|_| tris.len() <= budget) else { continue };
                let (mut lo, mut hi) = (tris[0][0], tris[0][0]);
                let mut area = 0.0;
                let sum: Vec<f32> = tris
                    .iter()
                    .map(|t| {
                        for p in t {
                            (lo, hi) = (lo.min(*p), hi.max(*p));
                        }
                        area += 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).len();
                        area
                    })
                    .collect();
                if !(area > 1e-12 && area.is_finite()) {
                    continue;
                }
                budget -= tris.len();
                let light = Light {
                    shape: Shape::Mesh { tris, sum },
                    center: (lo + hi) * 0.5,
                    radius: (hi - lo).len() * 0.5,
                    area,
                    radiance: mat.emission,
                    power: mat.emission.lum() * area * std::f32::consts::PI,
                    cone: None,
                };
                found.push((Some((i as u32, m)), light));
            }
        }
        if found.len() > MAX_LIGHTS {
            found.sort_by(|a, b| b.1.power.total_cmp(&a.1.power));
            found.truncate(MAX_LIGHTS);
        }
        for (key, l) in found {
            if let Some(k) = key {
                out.glow.insert(k, out.list.len() as u32);
            }
            if !matches!(l.shape, Shape::Mesh { .. }) {
                out.bare.push(Ball { center: l.center, radius: l.radius, light: out.list.len() as u32 });
            }
            out.list.push(l);
        }
        out
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Roughly the light the lamp sends to `p`, watts per square metre, to choose lamps by; `n` is
    /// the surface's normal.
    fn weight(l: &Light, p: V3, n: V3) -> f32 {
        let to = l.center - p;
        let d2 = to.len2();
        let d = d2.sqrt().max(1e-6);
        let far = d > l.radius;
        let spread = (l.radius / d).min(1.0);
        let mut w = l.power * (0.25 * std::f32::consts::FRAC_1_PI) / d2.max(l.radius * l.radius).max(1e-6);
        if far {
            let facing = to.dot(n) / d + spread;
            if facing <= 0.0 {
                return 0.0;
            }
            w *= facing.clamp(0.03, 1.0);
        }
        match (&l.shape, &l.cone) {
            (Shape::Rect { n, .. }, _) => {
                let c = -to.dot(*n) / d;
                if far {
                    w * (c + spread).clamp(0.0, 1.0)
                } else if c > 0.0 {
                    w
                } else {
                    w * 0.3
                }
            }
            (_, Some(c)) => {
                let cos = -to.dot(c.axis) / d;
                if cos + spread * 1.5 < c.outer { 0.0 } else { w }
            }
            _ => w,
        }
    }

    /// Work out what each lamp is worth for the surface at `p`; `n` is its normal, zero for one
    /// that is lit from both sides.
    pub fn weigh(&self, p: V3, n: V3, c: Option<&Choice>, worth: &mut Worth) {
        worth.weigh(c, self.list.len(), |i| self.list.get(i).map_or(0.0, |l| Self::weight(l, p, n)));
    }

    /// Choose a lamp for the surface at `p` and a point on it. `worth` was worked out there.
    pub fn sample(&self, p: V3, c: Option<&Choice>, worth: &Worth, pick: f32, uv: (f32, f32)) -> Option<Way> {
        let (i, chance, again) = worth.pick(c, pick)?;
        let mut way = self.list.get(i)?.sample(p, again, uv)?;
        way.pdf *= chance;
        (way.pdf > 0.0 && way.pdf.is_finite() && !way.radiance.is_black()).then_some(way)
    }

    /// Which lamps matter around `center` (`half` is how far the cell reaches), given how much of
    /// each is seen: `looks` gets the number of the lamp.
    pub fn choice(&self, center: V3, half: f32, looks: impl FnMut(usize) -> f32) -> Choice {
        let power: Vec<f32> = self
            .list
            .iter()
            .map(|l| {
                let d = ((l.center - center).len() - half).max(0.5 * half).max(l.radius);
                l.power / (d * d)
            })
            .collect();
        Choice::new(&power, looks)
    }

    /// A way from `p` to lamp `i`.
    pub fn look(&self, i: usize, p: V3, pick: f32, uv: (f32, f32)) -> Option<Way> {
        self.list.get(i)?.sample(p, pick, uv).filter(|w| !w.radiance.is_black())
    }

    /// Lamps without a surface in the scene that a ray crosses before `tmax`: light and density.
    /// `from` is where the density counts from, `None` for no density.
    pub fn crossed(&self, o: V3, d: V3, tmax: f32, from: Option<(V3, Option<&Choice>, &Worth)>, mut found: impl FnMut(V3, f32)) {
        for b in &self.bare {
            let to = b.center - o;
            let along = to.dot(d);
            // A little larger: this only sorts out what is far from the ray.
            if along < -b.radius || to.len2() - along * along > 1.01 * b.radius * b.radius + 1e-4 {
                continue;
            }
            let Some(l) = self.list.get(b.light as usize) else { continue };
            let Some((radiance, at)) = l.hit(o, d, tmax) else { continue };
            let pdf = from.map_or(0.0, |(p, c, worth)| l.pdf(p, d, at) * worth.chance(c, b.light as usize));
            found(radiance, pdf);
        }
    }

    /// Density of choosing the point `at` of a glowing surface; 0 when it is never chosen.
    pub fn glow_pdf(&self, inst: u32, mat: u32, (p, c, worth): (V3, Option<&Choice>, &Worth), at: V3, cos: f32) -> f32 {
        let Some(i) = self.glow.get(&(inst, mat & MATERIAL)) else { return 0.0 };
        let Some(l) = self.list.get(*i as usize) else { return 0.0 };
        (at - p).len2() / (l.area * cos.abs().max(1e-6)) * worth.chance(c, *i as usize)
    }
}

impl Light {
    /// Light leaving the lamp in direction `d`.
    fn colour(&self, d: V3) -> V3 {
        let Some(c) = &self.cone else { return self.radiance };
        let cos = d.dot(c.axis);
        if cos <= c.outer {
            return V3::ZERO;
        }
        let t = ((cos - c.outer) / (c.inner - c.outer).max(1e-6)).min(1.0);
        self.radiance * (t * t * (3.0 - 2.0 * t))
    }

    fn sample(&self, p: V3, pick: f32, (u, v): (f32, f32)) -> Option<Way> {
        match &self.shape {
            Shape::Sphere => {
                let to = self.center - p;
                let d2 = to.len2();
                let r2 = self.radius * self.radius;
                if d2 <= r2 * 1.000_1 {
                    return None;
                }
                let sin2 = r2 / d2;
                let cone = sin2 / (1.0 + (1.0 - sin2).sqrt());
                let down = v * cone;
                let r = (down * (2.0 - down)).max(0.0).sqrt();
                let (s, c) = det::sincos_turn(u);
                let axis = to * (1.0 / d2.sqrt());
                let dir = Frame::new(axis).world(v3(r * c, r * s, 1.0 - down)).unit_or(axis);
                let along = dir.dot(to);
                let dist = along - (r2 - (d2 - along * along)).max(0.0).sqrt();
                Some(Way { dir, dist, radiance: self.colour(-dir), pdf: 1.0 / (std::f32::consts::TAU * cone) })
            }
            Shape::Rect { u: a, v: b, .. } => {
                let q = self.center + *a * (2.0 * u - 1.0) + *b * (2.0 * v - 1.0);
                self.towards(p, q)
            }
            Shape::Mesh { tris, sum } => {
                let i = sum.partition_point(|s| *s <= pick * self.area).min(tris.len().checked_sub(1)?);
                let t = tris.get(i)?;
                let r = u.sqrt();
                let q = t[0] * (1.0 - r) + t[1] * (r * (1.0 - v)) + t[2] * (r * v);
                let n = (t[1] - t[0]).cross(t[2] - t[0]).unit_or(V3::ZERO);
                let to = q - p;
                let d2 = to.len2();
                let dist = d2.sqrt();
                let dir = to * (1.0 / dist.max(1e-9));
                let cos = n.dot(dir).abs();
                (dist > 1e-5 && cos > 1e-6).then(|| Way { dir, dist, radiance: self.radiance, pdf: d2 / (self.area * cos) })
            }
        }
    }

    fn towards(&self, p: V3, q: V3) -> Option<Way> {
        let Shape::Rect { n, .. } = &self.shape else { return None };
        let to = q - p;
        let d2 = to.len2();
        let dist = d2.sqrt();
        let dir = to * (1.0 / dist.max(1e-9));
        let cos = -n.dot(dir);
        (dist > 1e-5 && cos > 1e-6).then(|| Way { dir, dist, radiance: self.radiance, pdf: d2 / (self.area * cos) })
    }

    /// Where a ray meets the lamp from its bright side.
    fn hit(&self, o: V3, d: V3, tmax: f32) -> Option<(V3, V3)> {
        match &self.shape {
            Shape::Mesh { .. } => None,
            Shape::Sphere => {
                let to = self.center - o;
                let along = to.dot(d);
                let gap = to - d * along;
                let h2 = self.radius * self.radius - gap.len2();
                if h2 <= 0.0 {
                    return None;
                }
                let t = along - h2.sqrt();
                (t > 1e-4 && t < tmax).then(|| (self.colour(-d), o + d * t)).filter(|c| !c.0.is_black())
            }
            Shape::Rect { u, v, n } => {
                let cos = d.dot(*n);
                if cos > -1e-6 {
                    return None;
                }
                // `n` is where it shines: seen when looking against it.
                let t = (self.center - o).dot(*n) / cos;
                if !(t > 1e-4 && t < tmax) {
                    return None;
                }
                let q = o + d * t;
                let r = q - self.center;
                (r.dot(*u).abs() <= u.len2() && r.dot(*v).abs() <= v.len2()).then_some((self.radiance, q))
            }
        }
    }

    fn pdf(&self, p: V3, d: V3, at: V3) -> f32 {
        match &self.shape {
            Shape::Sphere => {
                let sin2 = self.radius * self.radius / (self.center - p).len2().max(1e-12);
                if sin2 >= 1.0 { 0.0 } else { (1.0 + (1.0 - sin2).sqrt()) / (std::f32::consts::TAU * sin2) }
            }
            Shape::Rect { n, .. } => (at - p).len2() / (self.area * d.dot(*n).abs().max(1e-6)),
            Shape::Mesh { .. } => 0.0,
        }
    }
}

/// A rectangle of glass: centre, half sides and normal.
#[derive(Clone)]
struct Pane {
    center: V3,
    u: V3,
    /// The side that leads upwards, if one does.
    v: V3,
    n: V3,
}

impl Pane {
    fn area(&self) -> f32 {
        4.0 * self.u.len() * self.v.len()
    }

    /// The part in which the sky is seen from `p` rather than the ground: what is above it.
    fn above(&self, p: V3) -> Option<(V3, V3)> {
        let up = self.v.z;
        if up < 0.2 * self.v.len() {
            return Some((self.center, self.v));
        }
        let top = self.center.z + up;
        let low = (self.center.z - up).max(p.z);
        let k = (top - low) / (2.0 * up);
        (k > 0.01).then(|| (self.center + self.v * (1.0 - k), self.v * k))
    }

    fn weight(&self, whole: bool, p: V3, n: V3) -> f32 {
        let Some((center, v)) = (if whole { Some((self.center, self.v)) } else { self.above(p) }) else { return 0.0 };
        let to = center - p;
        // Not from the pane itself.
        if to.dot(self.n).abs() < 0.03 {
            return 0.0;
        }
        let area = 4.0 * self.u.len() * v.len();
        let d = to.len().max(1e-4);
        let spread = ((self.u.len2() + v.len2()).sqrt() / d).min(1.0);
        let facing = to.dot(n) / d + spread;
        if facing <= 0.0 {
            return 0.0;
        }
        let seen = (to.dot(self.n).abs() / d).max(0.1 * spread) * area;
        (seen / (d * d).max(area)) * facing.min(1.0)
    }
}

/// Triangles of glass of one object, and panes, that are looked at.
const MAX_GLASS: usize = 60_000;
const MAX_PORTALS: usize = 256;

/// A box around glass that hangs together: its middle, unit axes (across, sideways, upwards) with
/// half its size along each, and the surface of the glass in it.
#[derive(Clone, Copy)]
struct Sheet {
    c: V3,
    axes: [V3; 3],
    half: [f32; 3],
    glass: f32,
}

impl Sheet {
    fn around(tris: &[[V3; 3]]) -> Option<Sheet> {
        let area = |t: &[V3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
        let big = tris.iter().max_by(|a, b| area(a).len2().total_cmp(&area(b).len2()))?;
        let n = area(big).unit_or(v3(0.0, 0.0, 1.0));
        let u = if n.z.abs() < 0.99 {
            v3(-n.y, n.x, 0.0)
        } else {
            // Lying flat: along the longer side of a rectangle cut in two.
            let mut sides = [big[1] - big[0], big[2] - big[1], big[0] - big[2]];
            sides.sort_by(|a, b| a.len2().total_cmp(&b.len2()));
            sides[1]
        };
        let u = u.unit_or(v3(1.0, 0.0, 0.0));
        let v = n.cross(u);
        let glass = tris.iter().map(|t| 0.5 * area(t).len()).sum();
        let all = tris.iter().flatten().copied();
        Some(Sheet { c: V3::ZERO, axes: [n, u, if v.z < 0.0 { -v } else { v }], half: [0.0; 3], glass }.holding(all))
    }

    /// The same directions, as large as it takes to hold some points.
    fn holding(mut self, points: impl Iterator<Item = V3>) -> Sheet {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in points {
            for ((lo, hi), a) in lo.iter_mut().zip(&mut hi).zip(&self.axes) {
                (*lo, *hi) = (lo.min(p.dot(*a)), hi.max(p.dot(*a)));
            }
        }
        self.c = V3::ZERO;
        for (i, a) in self.axes.iter().enumerate() {
            self.half[i] = 0.5 * (hi[i] - lo[i]);
            self.c += *a * (0.5 * (hi[i] + lo[i]));
        }
        self
    }

    fn corners(&self) -> impl Iterator<Item = V3> + use<> {
        let s = *self;
        (0..8u8).map(move |k| {
            let side = |i: usize| s.axes[i] * if k >> i & 1 == 1 { s.half[i] } else { -s.half[i] };
            s.c + side(0) + side(1) + side(2)
        })
    }

    /// Both together when they are panes of one window: side by side or one above the other.
    fn with(&self, o: &Sheet) -> Option<Sheet> {
        const FRAME: f32 = 0.15;
        let to = o.c - self.c;
        let apart = |i: usize| to.dot(self.axes[i]).abs();
        if self.axes[0].dot(o.axes[0]).abs() < 0.999 || self.axes[1].dot(o.axes[1]).abs() < 0.999 || apart(0) > FRAME {
            return None;
        }
        let near = |i: usize| apart(i) < self.half[i] + o.half[i] + FRAME;
        let same = |i: usize| apart(i) < 0.1 * self.half[i] && (self.half[i] - o.half[i]).abs() < 0.1 * self.half[i];
        (near(1) && same(2) || near(2) && same(1)).then(|| Sheet { glass: self.glass + o.glass, ..*self }.holding(self.corners().chain(o.corners())))
    }

    /// Flat and mostly glass, or it is not a window.
    fn pane(self) -> Option<Pane> {
        let [t, w, h] = self.half;
        let flat = 4.0 * w * h;
        let good = t <= 0.2 * w.min(h) && self.glass >= 0.3 * flat && flat >= 0.02 && flat.is_finite();
        good.then(|| Pane { center: self.c, u: self.axes[1] * w, v: self.axes[2] * h, n: self.axes[0] })
    }
}

/// The windows among the glass of one object, as corners with their material: triangles that
/// share corners make a pane, and panes with a frame between them make a window.
fn panes(tris: &[(u32, [V3; 3])]) -> Vec<Sheet> {
    let mut group: Vec<usize> = (0..tris.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while let Some(&up) = group.get(i).filter(|up| **up != i) {
            let next = group.get(up).copied().unwrap_or(up);
            if let Some(g) = group.get_mut(i) {
                *g = next;
            }
            i = next;
        }
        i
    }
    let mut first: BTreeMap<(u32, [i32; 3]), usize> = BTreeMap::new();
    for (i, (mat, corners)) in tris.iter().enumerate() {
        for p in corners {
            // (Half a millimetre.)
            let j = *first.entry((*mat, [p.x, p.y, p.z].map(|v| (v * 2000.0).round() as i32))).or_insert(i);
            let (a, b) = (root(&mut group, i), root(&mut group, j));
            if let Some(g) = group.get_mut(a.max(b)) {
                *g = a.min(b);
            }
        }
    }
    let mut parts: BTreeMap<usize, Vec<[V3; 3]>> = BTreeMap::new();
    for (i, (_, corners)) in tris.iter().enumerate() {
        parts.entry(root(&mut group, i)).or_default().push(*corners);
    }
    let mut list: Vec<Sheet> = parts.values().take(4 * MAX_PORTALS).filter_map(|t| Sheet::around(t)).collect();
    // Rows of panes, then rows of rows.
    for _ in 0..4 {
        let before = list.len();
        let mut out: Vec<Sheet> = Vec::with_capacity(before);
        for s in list {
            match out.iter_mut().find_map(|o| o.with(&s).map(|both| (o, both))) {
                Some((o, both)) => *o = both,
                None => out.push(s),
            }
        }
        list = out;
        if list.len() == before {
            break;
        }
    }
    list
}

/// Panes of glass towards which rooms look for the sky.
#[derive(Default)]
pub struct Portals {
    list: Vec<Pane>,
    /// Light also comes from below the horizon.
    whole: bool,
}

/// A pane with the open air behind it.
#[derive(Clone)]
pub struct Outlook(Pane);

impl Outlook {
    pub(crate) fn numbers(&self) -> [f32; 12] {
        let mut out = [0.0; 12];
        let all = [self.0.center, self.0.u, self.0.v, self.0.n].into_iter().flat_map(<[f32; 3]>::from);
        out.iter_mut().zip(all).for_each(|(a, b)| *a = b);
        out
    }

    pub(crate) fn from_numbers(n: [f32; 12]) -> Outlook {
        let at = |k: usize| v3(n[k], n[k + 1], n[k + 2]);
        Outlook(Pane { center: at(0), u: at(3), v: at(6), n: at(9) })
    }

    /// Whether a ray leaves the building through it before it has gone `far`.
    pub fn crossed(&self, o: V3, d: V3, far: f32) -> bool {
        let p = &self.0;
        let toward = d.dot(p.n);
        if toward < 1e-4 {
            return false;
        }
        let t = (p.center - o).dot(p.n) / toward;
        let q = o + d * t - p.center;
        t > 0.0 && t < far + 0.02 && q.dot(p.u).abs() <= 1.01 * p.u.len2() && q.dot(p.v).abs() <= 1.01 * p.v.len2()
    }
}

impl Portals {
    /// The windows in outer walls: panes that see far on one side and hardly on the other.
    /// `free`: whether a ray meets nothing for so many metres.
    pub fn outlooks(&self, free: impl Fn(V3, V3, f32) -> bool) -> Vec<Outlook> {
        // Up to sixty degrees to the sides; to the ground, low, half and high, each as far as
        // nothing in a room is.
        const SIDES: [(f32, f32); 5] = [(1.0, 0.0), (0.87, -0.5), (0.94, 0.34), (0.5, 0.87), (0.5, -0.87)];
        const UP: [(f32, f32, f32); 4] = [(0.98, -0.2, 12.0), (0.99, 0.14, 12.0), (0.9, 0.44, 5.0), (0.64, 0.77, 3.5)];
        let count = |p: &Pane, n: V3| {
            let flat = v3(n.x, n.y, 0.0).unit_or(v3(1.0, 0.0, 0.0));
            let side = v3(-flat.y, flat.x, 0.0);
            let rays = SIDES.iter().flat_map(|a| UP.iter().map(move |b| ((flat * a.0 + side * a.1) * b.0 + v3(0.0, 0.0, b.1), b.2)));
            let rays: Vec<(V3, f32)> = rays.collect();
            // (The frame between two panes may stand in the middle.)
            let from = [(0.0, 0.0), (0.45, 0.1), (-0.45, 0.1), (0.1, 0.45)].map(|(x, y)| p.center + p.u * x + p.v * y + n * 0.03);
            from.into_iter().map(|o| rays.iter().filter(|(d, far)| free(o, *d, *far)).count()).max().unwrap_or(0)
        };
        let outer = |p: &Pane| {
            let (a, b) = (count(p, p.n), count(p, -p.n));
            // Of twenty. (Through a room one may see out of another window.)
            (a.max(b) >= 5 && a.min(b) * 2 <= a.max(b)).then(|| Outlook(Pane { n: if a > b { p.n } else { -p.n }, ..*p }))
        };
        self.list.iter().filter(|p| p.n.z.abs() < 0.9).filter_map(outer).collect()
    }

    /// `whole`: there is no ground, so light comes from below as well.
    pub fn new(accel: &Accel, whole: bool) -> Portals {
        let glass = |t: &crate::accel::Tri| t.mat & (crate::accel::PANE | crate::accel::SHEET) != 0;
        let mut list = Vec::new();
        for inst in &accel.instances {
            let tris: Vec<(u32, [V3; 3])> =
                accel.special(inst).filter(|(t, _)| glass(t)).map(|(t, c)| (t.mat & MATERIAL, c)).take(MAX_GLASS).collect();
            list.extend(panes(&tris).into_iter().filter_map(Sheet::pane));
        }
        list.truncate(MAX_PORTALS);
        Portals { list, whole }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Work out how much light each pane may send to the surface at `p`, for a sky of radiance 1.
    pub fn weigh(&self, p: V3, n: V3, c: Option<&Choice>, worth: &mut Worth) {
        worth.weigh(c, self.list.len(), |i| self.list.get(i).map_or(0.0, |l| l.weight(self.whole, p, n)));
    }

    fn part(&self, l: &Pane, p: V3) -> Option<(V3, V3)> {
        if self.whole { Some((l.center, l.v)) } else { l.above(p) }
    }

    /// A direction through one of the panes.
    pub fn sample(&self, p: V3, c: Option<&Choice>, worth: &Worth, pick: f32, uv: (f32, f32)) -> Option<V3> {
        self.look(worth.pick(c, pick)?.0, p, uv)
    }

    /// Density of choosing direction `d`, over all panes it crosses.
    pub fn pdf(&self, p: V3, c: Option<&Choice>, worth: &Worth, d: V3) -> f32 {
        let mut sum = 0.0;
        for (i, l) in self.list.iter().enumerate() {
            let cos = d.dot(l.n);
            if cos.abs() < 1e-6 {
                continue;
            }
            let t = (l.center - p).dot(l.n) / cos;
            if t <= 0.0 || (p + d * t - l.center).dot(l.u).abs() > l.u.len2() {
                continue;
            }
            let Some((center, v)) = self.part(l, p) else { continue };
            if (p + d * t - center).dot(v).abs() <= v.len2() {
                sum += worth.chance(c, i) * t * t / (4.0 * l.u.len() * v.len() * cos.abs());
            }
        }
        sum
    }

    /// Which windows matter around `center`.
    pub fn choice(&self, center: V3, half: f32, looks: impl FnMut(usize) -> f32) -> Choice {
        let power: Vec<f32> = self
            .list
            .iter()
            .map(|l| {
                let d = ((l.center - center).len() - half).max(0.5 * half);
                l.area() / (d * d).max(l.area())
            })
            .collect();
        Choice::new(&power, looks)
    }

    /// Direction from `p` to a point of pane `i`, of its part before the sky.
    pub fn look(&self, i: usize, p: V3, (u, v): (f32, f32)) -> Option<V3> {
        let l = self.list.get(i)?;
        let (center, b) = self.part(l, p)?;
        let to = center + l.u * (2.0 * u - 1.0) + b * (2.0 * v - 1.0) - p;
        let d = to.len();
        (d > 1e-4).then(|| to * (1.0 / d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The twelve triangles of a box of glass.
    fn glass(lo: V3, hi: V3, turn: f32) -> Vec<(u32, [V3; 3])> {
        let (s, c) = turn.sin_cos();
        let at = |i: usize| {
            let p = v3(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
            v3(p.x * c - p.y * s, p.x * s + p.y * c, p.z)
        };
        let sides = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
        sides.iter().flat_map(|q| [[at(q[0]), at(q[1]), at(q[2])], [at(q[0]), at(q[2]), at(q[3])]]).map(|t| (3, t)).collect()
    }

    fn windows(tris: &[(u32, [V3; 3])]) -> Vec<Pane> {
        panes(tris).into_iter().filter_map(Sheet::pane).collect()
    }

    #[test]
    fn every_window_of_a_wall_is_looked_at_by_itself() {
        for turn in [0.0, 0.4, 2.0] {
            // A window of two sliding halves in different planes, and a small one far away.
            let mut tris = glass(v3(1.0, 0.0, 0.9), v3(1.8, 0.006, 2.1), turn);
            tris.extend(glass(v3(1.85, 0.05, 0.9), v3(2.65, 0.056, 2.1), turn));
            tris.extend(glass(v3(9.0, 0.0, 1.5), v3(9.6, 0.006, 2.1), turn));
            let w = windows(&tris);
            assert_eq!(w.len(), 2, "{turn}");
            assert!((w[0].area() - 1.65 * 1.2).abs() < 0.01 && (w[1].area() - 0.36).abs() < 0.01);
            assert!(w.iter().all(|w| w.v.z > 0.25 && w.n.z.abs() < 1e-3 && w.u.z.abs() < 1e-3));
        }
        // Four panes with bars between them.
        let four = [(0.0, 0.0), (0.55, 0.0), (0.0, 0.75), (0.55, 0.75)];
        let tris: Vec<_> = four.iter().flat_map(|(x, z)| glass(v3(*x, 0.0, *z), v3(x + 0.5, 0.006, z + 0.7), 0.7)).collect();
        assert!(matches!(&windows(&tris)[..], [w] if (w.area() - 1.05 * 1.45).abs() < 0.01));
        // A vase is no window, nor is what cannot be measured.
        assert!(windows(&glass(v3(0.0, 0.0, 0.0), v3(0.2, 0.2, 0.4), 0.0)).is_empty());
        assert!(windows(&[(0, [V3::splat(f32::NAN); 3]), (0, [V3::splat(1e30), V3::ZERO, V3::ONE]), (0, [V3::ONE; 3])]).is_empty());
        assert!(windows(&[]).is_empty());
    }
}
