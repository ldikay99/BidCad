//! Lamps and glowing surfaces: choosing one, a point on it, and the density of that choice.

use std::collections::BTreeMap;

use bidcad_doc::LightKind;
use bidcad_geom::Vec3;
use bidcad_scene::Scene;
use bidcad_scene::pattern::det;

use crate::accel::{Accel, MATERIAL};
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
}

impl Lights {
    pub fn new(scene: &Scene, accel: &Accel, mats: &[Mat], origin: Vec3, sun: Option<Sun>) -> Lights {
        let mut out = Lights { suns: sun.into_iter().collect(), ..Lights::default() };
        let mut found: Vec<(Option<(u32, u32)>, Light)> = Vec::new();
        for l in &scene.lights {
            let Some((to_world, _)) = placement(&l.transform, origin) else { continue };
            let color = V3::from(l.color).map(|c| if c.is_finite() { c.max(0.0) } else { 0.0 });
            if !(l.power.is_finite() && l.power > 0.0) || color.is_black() {
                continue;
            }
            let power = color * l.power.min(1e9) as f32;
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
            out.list.push(l);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Rough light the lamp sends to `p`, to choose lamps by; `n` is the surface's normal.
    fn weight(l: &Light, p: V3, n: V3) -> f32 {
        let to = l.center - p;
        let d2 = to.len2();
        let d = d2.sqrt().max(1e-6);
        let far = d > l.radius;
        let spread = (l.radius / d).min(1.0);
        let mut w = l.power / d2.max(l.radius * l.radius).max(1e-6);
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

    /// Choose a lamp for the surface at `p` and a point on it.
    pub fn sample(&self, p: V3, n: V3, pick: f32, uv: (f32, f32)) -> Option<Way> {
        let total: f32 = self.list.iter().map(|l| Self::weight(l, p, n)).sum();
        if !(total > 0.0 && total.is_finite()) {
            return None;
        }
        let mut at = pick * total;
        let mut chosen = None;
        for l in &self.list {
            let w = Self::weight(l, p, n);
            if w > 0.0 {
                chosen = Some((l, w));
                if at < w {
                    break;
                }
                at -= w;
            }
        }
        let (l, w) = chosen?;
        let again = (at / w).clamp(0.0, 0.999_999);
        let mut way = l.sample(p, again, uv)?;
        way.pdf *= w / total;
        (way.pdf > 0.0 && way.pdf.is_finite() && !way.radiance.is_black()).then_some(way)
    }

    fn share(&self, i: usize, p: V3, n: V3) -> f32 {
        let total: f32 = self.list.iter().map(|l| Self::weight(l, p, n)).sum();
        self.list.get(i).map_or(0.0, |l| Self::weight(l, p, n)) / total.max(1e-30)
    }

    /// Lamps without a surface in the scene that a ray crosses before `tmax`: light and density.
    /// `from` is where the density counts from, `None` for no density.
    pub fn crossed(&self, o: V3, d: V3, tmax: f32, from: Option<(V3, V3)>, mut found: impl FnMut(V3, f32)) {
        for (i, l) in self.list.iter().enumerate() {
            let Some((radiance, at)) = l.hit(o, d, tmax) else { continue };
            let pdf = from.map_or(0.0, |(p, n)| l.pdf(p, d, at) * self.share(i, p, n));
            found(radiance, pdf);
        }
    }

    /// Density of choosing the point `at` of a glowing surface; 0 when it is never chosen.
    pub fn glow_pdf(&self, inst: u32, mat: u32, from: (V3, V3), at: V3, cos: f32) -> f32 {
        let Some(i) = self.glow.get(&(inst, mat & MATERIAL)) else { return 0.0 };
        let Some(l) = self.list.get(*i as usize) else { return 0.0 };
        (at - from.0).len2() / (l.area * cos.abs().max(1e-6)) * self.share(*i as usize, from.0, from.1)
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

/// Panes of glass towards which rooms look for the sky.
#[derive(Default)]
pub struct Portals {
    list: Vec<Light>,
}

impl Portals {
    pub fn new(accel: &Accel) -> Portals {
        let mut list = Vec::new();
        for inst in &accel.instances {
            let mut parts: BTreeMap<u32, (V3, V3, f32)> = BTreeMap::new();
            let big = V3::splat(f32::INFINITY);
            for (t, _) in accel.special(inst) {
                if t.mat & (crate::accel::PANE | crate::accel::SHEET) == 0 {
                    continue;
                }
                let e = parts.entry(t.mat & MATERIAL).or_insert((big, -big, 0.0));
                for p in [t.v0, t.v0 + t.e1, t.v0 + t.e2] {
                    (e.0, e.1) = (e.0.min(p), e.1.max(p));
                }
                e.2 += 0.5 * t.e1.cross(t.e2).len();
            }
            for (_, (lo, hi, glass)) in parts {
                let (c, h) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
                let axes = [v3(h.x, 0.0, 0.0), v3(0.0, h.y, 0.0), v3(0.0, 0.0, h.z)];
                let mut by = [0, 1, 2];
                by.sort_by(|a, b| h.axis(*a).total_cmp(&h.axis(*b)));
                // Flat and mostly glass, or it is not a window.
                let flat = 4.0 * h.axis(by[1]) * h.axis(by[2]);
                if h.axis(by[0]) > 0.2 * h.axis(by[1]) || glass < 0.3 * flat || flat < 0.02 || list.len() >= 256 {
                    continue;
                }
                let (u, v) = (inst.to_world.dir(axes[by[1]]), inst.to_world.dir(axes[by[2]]));
                let n = u.cross(v);
                let area = 4.0 * n.len();
                if !(area > 1e-3 && area.is_finite()) || u.dot(v).abs() > 1e-3 * u.len() * v.len() {
                    continue;
                }
                list.push(Light {
                    shape: Shape::Rect { u, v, n: n.unit_or(v3(0.0, 0.0, 1.0)) },
                    center: inst.to_world.point(c),
                    radius: (u.len2() + v.len2()).sqrt(),
                    area,
                    radiance: V3::ONE,
                    power: area,
                    cone: None,
                });
            }
        }
        Portals { list }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    fn weight(l: &Light, p: V3, n: V3) -> f32 {
        let Shape::Rect { n: ln, .. } = &l.shape else { return 0.0 };
        let to = l.center - p;
        // Not from the pane itself.
        if to.dot(*ln).abs() < 0.03 {
            return 0.0;
        }
        let d = to.len().max(1e-4);
        let spread = (l.radius / d).min(1.0);
        let facing = to.dot(n) / d + spread;
        if facing <= 0.0 {
            return 0.0;
        }
        let seen = (to.dot(*ln).abs() / d).max(0.1 * spread) * l.area;
        (seen / (d * d).max(l.area)) * facing.min(1.0)
    }

    /// A direction through one of the panes.
    pub fn sample(&self, p: V3, n: V3, pick: f32, (u, v): (f32, f32)) -> Option<V3> {
        let total: f32 = self.list.iter().map(|l| Self::weight(l, p, n)).sum();
        let mut at = pick * total;
        let mut chosen = None;
        for l in &self.list {
            let w = Self::weight(l, p, n);
            if w > 0.0 {
                chosen = Some(l);
                if at < w {
                    break;
                }
                at -= w;
            }
        }
        let l = chosen?;
        let Shape::Rect { u: a, v: b, .. } = &l.shape else { return None };
        let to = l.center + *a * (2.0 * u - 1.0) + *b * (2.0 * v - 1.0) - p;
        (to.len2() > 1e-8).then(|| to.unit_or(n))
    }

    /// Density of choosing direction `d`, over all panes it crosses.
    pub fn pdf(&self, p: V3, n: V3, d: V3) -> f32 {
        let (mut total, mut sum) = (0.0, 0.0);
        for l in &self.list {
            let w = Self::weight(l, p, n);
            total += w;
            if w <= 0.0 {
                continue;
            }
            let Shape::Rect { u, v, n: ln } = &l.shape else { continue };
            let cos = d.dot(*ln);
            if cos.abs() < 1e-6 {
                continue;
            }
            let t = (l.center - p).dot(*ln) / cos;
            let r = p + d * t - l.center;
            if t > 0.0 && r.dot(*u).abs() <= u.len2() && r.dot(*v).abs() <= v.len2() {
                sum += w * t * t / (l.area * cos.abs());
            }
        }
        if total > 0.0 { sum / total } else { 0.0 }
    }
}
