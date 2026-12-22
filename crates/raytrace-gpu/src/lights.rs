//! Lamps, glowing surfaces and windows, in the rows the kernels read (`shaders/lights.wgsl`).

use std::collections::BTreeMap;

use bidcad_doc::LightKind;
use bidcad_geom::Vec3;
use bidcad_scene::Scene;
use bidcad_scene::pattern::det;

use crate::accel::Accel;
use crate::material::Mat;
use crate::math::{V3, placement, v3};
use crate::sky::Sun;

/// Lamps used at most; the strongest are kept. Their numbers fit 11 bits.
pub const MAX_LAMPS: usize = 2048;
/// Triangles of glowing meshes sampled directly; paths still find the light of the rest.
const MAX_GLOW_TRIANGLES: usize = 300_000;
pub const MAX_SUNS: usize = 8;
/// Radius of a point light without a size, metres.
const POINT_RADIUS: f64 = 0.03;
const PI: f32 = std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ball,
    Rect,
    Glow,
}

pub struct Lamp {
    pub kind: Kind,
    pub center: V3,
    pub radius: f32,
    pub light: V3,
    pub area: f32,
    pub power: f32,
    /// Cosines of a spot's cone; -2 without one.
    pub outer: f32,
    pub inner: f32,
    /// The side it shines to.
    pub axis: V3,
    pub u: V3,
    pub v: V3,
    pub tris: Vec<[V3; 3]>,
}

#[derive(Default)]
pub struct Lights {
    /// Those without a surface in the scene come first.
    pub lamps: Vec<Lamp>,
    pub bare: usize,
    pub suns: Vec<Sun>,
    /// (Object, material) of the glowing parts, to their lamp.
    pub glow: BTreeMap<(u32, u32), u32>,
}

/// `dim` is how much of their watts the lamps give (suns always give all).
pub fn lights(scene: &Scene, accel: &Accel, mats: &[Mat], origin: Vec3, sun: Option<Sun>, dim: f32) -> Lights {
    let mut out = Lights { suns: sun.into_iter().collect(), ..Lights::default() };
    let mut found: Vec<(Option<(u32, u32)>, Lamp)> = Vec::new();
    for l in &scene.lights {
        let Some((to_world, _)) = placement(&l.transform, origin) else { continue };
        let color = V3::from(l.color).map(|c| if c.is_finite() { c.max(0.0) } else { 0.0 });
        if !(l.power.is_finite() && l.power > 0.0) || color.is_black() {
            continue;
        }
        let power = color * l.power.min(1e9) as f32 * if l.kind == LightKind::Sun { 1.0 } else { dim };
        let axis = (-to_world.dir(v3(0.0, 0.0, 1.0))).unit_or(v3(0.0, 0.0, -1.0));
        let size = l.size.map(|s| if s.is_finite() { s.abs().min(1e4) } else { 0.0 });
        let plain = Lamp {
            kind: Kind::Ball,
            center: to_world.t,
            radius: 0.0,
            light: V3::ZERO,
            area: 0.0,
            power: 0.0,
            outer: -2.0,
            inner: -2.0,
            axis,
            u: V3::ZERO,
            v: V3::ZERO,
            tris: Vec::new(),
        };
        let lamp = match l.kind {
            LightKind::Sun => {
                if out.suns.len() < MAX_SUNS {
                    let angle = if l.angle.is_finite() && l.angle > 0.0 { l.angle * 0.5 } else { 0.004_65 };
                    out.suns.push(Sun::new(-axis, power, angle as f32));
                }
                continue;
            }
            LightKind::Point | LightKind::Spot => {
                let radius = if size[0] > 1e-4 { size[0] } else { POINT_RADIUS } as f32;
                let area = 4.0 * PI * radius * radius;
                let (outer, inner, share) = if l.kind == LightKind::Spot {
                    let half = if l.angle.is_finite() && l.angle > 0.0 { (l.angle * 0.5).min(std::f64::consts::PI) } else { 0.4 } as f32;
                    let blend = if l.blend.is_finite() { l.blend.clamp(0.0, 1.0) } else { 0.0 } as f32;
                    let cos = |a: f32| det::sincos_turn(a / std::f32::consts::TAU).1;
                    let (outer, inner) = (cos(half), cos(half * (1.0 - blend)));
                    // Smoothstep edge: half of the band counts.
                    (outer, inner, ((1.0 - 0.5 * (outer + inner)) * 0.5).max(1e-5))
                } else {
                    (-2.0, -2.0, 1.0)
                };
                Lamp { radius, area, light: power * (1.0 / (PI * area * share)), power: power.lum() / share, outer, inner, ..plain }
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
                Lamp {
                    kind: Kind::Rect,
                    radius: (u.len2() + v.len2()).sqrt(),
                    area,
                    light: power * (1.0 / (PI * area)),
                    // Compared with a point light, which shines all around.
                    power: power.lum() * 4.0,
                    axis: n,
                    u,
                    v,
                    ..plain
                }
            }
        };
        found.push((None, lamp));
    }
    let mut budget = MAX_GLOW_TRIANGLES;
    for (i, o) in accel.objects.iter().enumerate() {
        let mut parts: BTreeMap<u32, Vec<[V3; 3]>> = BTreeMap::new();
        for (m, t) in &o.glowing {
            parts.entry(*m).or_default().push(*t);
        }
        for (m, tris) in parts {
            let Some(mat) = mats.get(m as usize).filter(|_| tris.len() <= budget) else { continue };
            let far = V3::splat(f32::MAX);
            let (lo, hi) = tris.iter().flatten().fold((far, -far), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            let area: f32 = tris.iter().map(surface).sum();
            if !(area > 1e-12 && area.is_finite()) {
                continue;
            }
            budget -= tris.len();
            let lamp = Lamp {
                kind: Kind::Glow,
                center: (lo + hi) * 0.5,
                radius: (hi - lo).len() * 0.5,
                light: mat.emission,
                area,
                power: mat.emission.lum() * area * PI,
                outer: -2.0,
                inner: -2.0,
                axis: V3::ZERO,
                u: V3::ZERO,
                v: V3::ZERO,
                tris,
            };
            found.push((Some((i as u32, m)), lamp));
        }
    }
    if found.len() > MAX_LAMPS {
        found.sort_by(|a, b| b.1.power.total_cmp(&a.1.power));
        found.truncate(MAX_LAMPS);
    }
    found.sort_by_key(|f| f.0.is_some());
    for (key, l) in found {
        match key {
            Some(k) => drop(out.glow.insert(k, out.lamps.len() as u32)),
            None => out.bare += 1,
        }
        out.lamps.push(l);
    }
    out
}

/// Surface of a triangle.
pub fn surface(t: &[V3; 3]) -> f32 {
    0.5 * (t[1] - t[0]).cross(t[2] - t[0]).len()
}
