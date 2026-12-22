//! How opaque and frosted surfaces scatter light: a matte body under a microfacet reflection,
//! metals, and a clear coat over everything.
//!
//! Each layer passes on exactly what the one above does not reflect, using a table of the
//! reflection's total energy that also gives back the light rough microfacets lose between them.
//! A white surface therefore returns all the light it gets, whatever its roughness.

use std::sync::OnceLock;

use bidcad_scene::pattern::det;

use crate::math::{Frame, V3, v3};

/// Smoothest microfacet surface; smoother ones look the same.
const MIN_ALPHA: f32 = 0.0016;
const COAT_ALPHA: f32 = 0.0064;
const COAT_F0: f32 = 0.04;

const TABLE: usize = 32;

/// Energy of the reflection for a white mirror, split so that the energy for reflectance `f0` is
/// `f0 * a + b`.
fn table() -> &'static [[(f32, f32); TABLE]; TABLE] {
    static T: OnceLock<Box<[[(f32, f32); TABLE]; TABLE]>> = OnceLock::new();
    T.get_or_init(|| {
        const N: u32 = 24;
        let mut out = Box::new([[(0.0, 0.0); TABLE]; TABLE]);
        for (j, row) in out.iter_mut().enumerate() {
            let rough = j as f32 / (TABLE - 1) as f32;
            let alpha = (rough * rough).max(MIN_ALPHA);
            for (i, cell) in row.iter_mut().enumerate() {
                let cos = (i as f32 / (TABLE - 1) as f32).max(0.004);
                let wo = v3((1.0 - cos * cos).max(0.0).sqrt(), 0.0, cos);
                let (mut a, mut b) = (0.0, 0.0);
                for k in 0..N * N {
                    let u = ((k % N) as f32 + 0.5) / N as f32;
                    let v = ((k / N) as f32 + 0.5) / N as f32;
                    let h = visible_normal(wo, alpha, u, v);
                    let wi = h * (2.0 * wo.dot(h)) - wo;
                    if wi.z > 0.0 {
                        let g = masking2(wo, wi, alpha) / masking(wo, alpha);
                        let fc = schlick(wo.dot(h));
                        a += (1.0 - fc) * g;
                        b += fc * g;
                    }
                }
                let n = (N * N) as f32;
                *cell = (a / n, b / n);
            }
        }
        out
    })
}

fn energy(cos: f32, alpha: f32) -> (f32, f32) {
    let t = table();
    let top = (TABLE - 1) as f32;
    let (x, y) = (cos.clamp(0.0, 1.0) * top, alpha.max(0.0).sqrt().min(1.0) * top);
    let (i, j) = ((x as usize).min(TABLE - 2), (y as usize).min(TABLE - 2));
    let (fx, fy) = (x - i as f32, y - j as f32);
    let l = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    l(l(t[j][i], t[j][i + 1], fx), l(t[j + 1][i], t[j + 1][i + 1], fx), fy)
}

#[inline]
fn schlick(cos: f32) -> f32 {
    let m = (1.0 - cos).clamp(0.0, 1.0);
    let m2 = m * m;
    m2 * m2 * m
}

/// Half of the microfacet shadowing function.
#[inline]
fn lambda(w: V3, a: f32) -> f32 {
    let c2 = (w.z * w.z).max(1e-12);
    ((1.0 + a * a * (w.x * w.x + w.y * w.y) / c2).sqrt() - 1.0) * 0.5
}
#[inline]
fn masking(w: V3, a: f32) -> f32 {
    1.0 / (1.0 + lambda(w, a))
}
#[inline]
fn masking2(wo: V3, wi: V3, a: f32) -> f32 {
    1.0 / (1.0 + lambda(wo, a) + lambda(wi, a))
}
#[inline]
fn distribution(h: V3, a: f32) -> f32 {
    let a2 = a * a;
    let t = h.x * h.x + h.y * h.y + a2 * h.z * h.z;
    a2 * std::f32::consts::FRAC_1_PI / (t * t).max(1e-30)
}

/// A microfacet normal among those seen from `wo`.
pub fn visible_normal(wo: V3, a: f32, u: f32, v: f32) -> V3 {
    let w = v3(wo.x * a, wo.y * a, wo.z).unit_or(v3(0.0, 0.0, 1.0));
    let z = (1.0 - v) * (1.0 + w.z) - w.z;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let (s, c) = det::sincos_turn(u);
    let h = v3(r * c, r * s, z) + w;
    v3(h.x * a, h.y * a, h.z.max(1e-6)).unit_or(v3(0.0, 0.0, 1.0))
}

pub fn cosine_direction(u: f32, v: f32) -> V3 {
    let (s, c) = det::sincos_turn(u);
    let r = v.sqrt();
    v3(r * c, r * s, (1.0 - v).max(1e-7).sqrt())
}

/// What lies under the reflection.
#[derive(Clone, Copy, Debug)]
pub enum Body {
    /// Matte, with this colour.
    Matte(V3),
    /// A frosted plate that lets light of this colour through.
    Frosted(V3),
}

pub struct Look {
    /// Shading normal, on the side of `wo`.
    pub n: V3,
    /// Towards where the light goes (the viewer).
    pub wo: V3,
    pub body: Body,
    /// Colour of the metal.
    pub metal: V3,
    pub metallic: f32,
    pub roughness: f32,
    pub ior: f32,
    pub clearcoat: f32,
    /// Smallest microfacet roughness, to calm paths that already met a matte surface.
    pub min_alpha: f32,
}

pub struct Bsdf {
    frame: Frame,
    wo: V3,
    matte: V3,
    through: V3,
    /// Reflection: its colour head on, and the correction for light lost between microfacets.
    f0: V3,
    gain: V3,
    alpha: f32,
    coat: f32,
    coat_alpha: f32,
    /// Chances of sampling the coat, the reflection and the body.
    p: [f32; 3],
    /// Total reflected colour, for the denoiser.
    pub albedo: V3,
}

/// A direction the light may come from.
pub struct Scatter {
    pub wi: V3,
    /// Reflected share times cosine over density.
    pub weight: V3,
    pub pdf: f32,
    /// Leaves in a wide lobe.
    pub wide: bool,
}

impl Bsdf {
    pub fn new(l: &Look) -> Bsdf {
        let frame = Frame::new(l.n);
        let mut wo = frame.local(l.wo);
        wo.z = wo.z.max(1e-3);
        let wo = wo.unit_or(v3(0.0, 0.0, 1.0));
        let alpha = (l.roughness * l.roughness).max(MIN_ALPHA).max(l.min_alpha);
        let r = (l.ior - 1.0) / (l.ior + 1.0);
        let f0d = r * r;
        let f0 = V3::splat(f0d).lerp(l.metal, l.metallic);
        let (a, b) = energy(wo.z, alpha);
        let lost = (1.0 / (a + b).max(0.05) - 1.0).max(0.0);
        let total = |f: f32| ((f * a + b) * (1.0 + f * lost)).min(1.0);
        // Metal and dielectric side by side, each with its own loss given back.
        let whole = V3::splat(total(f0d)).lerp(l.metal.map(total), l.metallic);
        let ratio = |w: f32, f: f32| w / (f * a + b).max(1e-4);
        let gain = v3(ratio(whole.x, f0.x), ratio(whole.y, f0.y), ratio(whole.z, f0.z));
        let coat = l.clearcoat;
        let coat_alpha = COAT_ALPHA.max(l.min_alpha);
        let (ca, cb) = energy(wo.z, coat_alpha);
        let coat_total = coat * (COAT_F0 * ca + cb);
        let under = 1.0 - coat_total;
        let rest = under * (1.0 - l.metallic) * (1.0 - total(f0d));
        let (matte, through) = match l.body {
            Body::Matte(c) => (c * rest, V3::ZERO),
            Body::Frosted(c) => (V3::ZERO, c * (rest / (a + b).max(0.05))),
        };
        let spec = whole * under;
        let body = match l.body {
            Body::Matte(c) | Body::Frosted(c) => c * rest,
        };
        let w = [coat_total, spec.lum(), body.lum()];
        let sum = w[0] + w[1] + w[2];
        let p = if sum > 0.0 { w.map(|x| x / sum) } else { [0.0, 0.0, 1.0] };
        Bsdf { frame, wo, matte, through, f0, gain: gain * under, alpha, coat, coat_alpha, p, albedo: spec + body + V3::splat(coat_total) }
    }

    /// A perfectly white, matte surface, whatever side it is seen from.
    pub fn white(n: V3) -> Bsdf {
        let (none, up) = (V3::ZERO, v3(0.0, 0.0, 1.0));
        Bsdf {
            frame: Frame::new(n),
            wo: up,
            matte: V3::ONE,
            through: none,
            f0: none,
            gain: none,
            alpha: 1.0,
            coat: 0.0,
            coat_alpha: 1.0,
            p: [0.0, 0.0, 1.0],
            albedo: V3::ONE,
        }
    }

    /// Share of light from `wi` (times cosine) sent to the viewer, and the density of sampling it.
    pub fn eval(&self, wi: V3) -> (V3, f32) {
        let wi = self.frame.local(wi);
        let wo = self.wo;
        let (mut f, mut pdf) = (V3::ZERO, 0.0);
        let through = wi.z < 0.0;
        let m = if through { v3(wi.x, wi.y, -wi.z) } else { wi };
        if m.z < 1e-6 {
            return (f, pdf);
        }
        let h = (wo + m).unit_or(v3(0.0, 0.0, 1.0));
        let d = distribution(h, self.alpha) / (4.0 * wo.z);
        if through {
            if !self.through.is_black() {
                f = self.through * (d * masking2(wo, m, self.alpha));
                pdf = self.p[2] * d * masking(wo, self.alpha);
            }
            return (f, pdf);
        }
        let fc = schlick(wo.dot(h));
        f += (self.f0 + (V3::ONE - self.f0) * fc) * self.gain * (d * masking2(wo, m, self.alpha));
        pdf += self.p[1] * d * masking(wo, self.alpha);
        if self.coat > 0.0 {
            let a = self.coat_alpha;
            let d = distribution(h, a) / (4.0 * wo.z);
            f += V3::splat(self.coat * (COAT_F0 + (1.0 - COAT_F0) * fc) * d * masking2(wo, m, a));
            pdf += self.p[0] * d * masking(wo, a);
        }
        if !self.matte.is_black() {
            let c = m.z * std::f32::consts::FRAC_1_PI;
            f += self.matte * c;
            pdf += self.p[2] * c;
        }
        (f, pdf)
    }

    pub fn sample(&self, lobe: f32, (u, v): (f32, f32)) -> Option<Scatter> {
        let mirror = |a: f32| {
            let h = visible_normal(self.wo, a, u, v);
            h * (2.0 * self.wo.dot(h)) - self.wo
        };
        let (local, wide) = if lobe < self.p[0] {
            (mirror(self.coat_alpha), false)
        } else if lobe < self.p[0] + self.p[1] {
            (mirror(self.alpha), self.alpha > 0.12)
        } else if !self.through.is_black() {
            let w = mirror(self.alpha);
            (v3(w.x, w.y, -w.z), true)
        } else {
            (cosine_direction(u, v), true)
        };
        // A microfacet that sends light to the wrong side loses it; the energy table knows.
        let below = !self.through.is_black() && lobe >= self.p[0] + self.p[1];
        if (local.z < 0.0) != below {
            return None;
        }
        let wi = self.frame.world(local);
        let (f, pdf) = self.eval(wi);
        (pdf > 1e-9 && !f.is_black()).then(|| Scatter { wi, weight: f * (1.0 / pdf), pdf, wide })
    }
}
