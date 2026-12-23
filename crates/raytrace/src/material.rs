//! Materials prepared for shading.

use bidcad_doc::{Material3d, Pattern3d};
use bidcad_scene::layer::{Layers, Surf};
use bidcad_scene::pattern::{Sample, Sampler, srgb_to_linear};

use crate::accel::{PANE, SHEET};
use crate::math::V3;

/// Glass rougher than this scatters light; smoother glass is clear.
pub const CLEAR_ROUGHNESS: f32 = 0.22;
/// Water shows its colour over this depth, metres.
const WATER_DEPTH: f32 = 2.0;

pub struct Mat {
    pub pattern: Sampler,
    /// The pattern seen from far away.
    pub average: Sample,
    /// Metres of its shorter repeat.
    pub pattern_scale: f32,
    pub metallic: f32,
    pub opacity: f32,
    /// Share of the light that goes through instead of being scattered by the body.
    pub transmission: f32,
    pub ior: f32,
    pub clearcoat: f32,
    pub roughness: f32,
    /// Radiance, watts per square metre and steradian.
    pub emission: V3,
    pub water: bool,
    /// Grass or gravel: a surface that never repeats.
    pub natural: bool,
    /// Colour left after one face of a glass body.
    pub face_tint: V3,
    /// Per metre, for water.
    pub absorption: V3,
    /// What lies on it. Empty for most: they cost nothing then.
    pub layers: Layers,
    /// They make its light a sign or a screen, which the eye sees mildly ([`Layers::eyed`]).
    pub sign: bool,
    pub coat_roughness: f32,
    pub sheen: f32,
    pub anisotropy: f32,
    /// Share of the light that shines through.
    pub thin: f32,
    pub iridescence: f32,
}

fn unit(x: f32, or: f32) -> f32 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { or }
}

fn average(p: &Sampler) -> Sample {
    if p.is_plain() {
        return p.sample(0.0, 0.0);
    }
    const N: u32 = 1024;
    let [w, h] = p.period();
    let (mut color, mut roughness) = ([0f32; 3], 0.0);
    for i in 0..N {
        // Evenly spread over one repeat.
        let (u, v) = ((f64::from(i) + 0.5) / f64::from(N), (f64::from(i) * 0.618_033_988_75).fract());
        let s = p.sample(u * f64::from(w), v * f64::from(h));
        color.iter_mut().zip(s.color).for_each(|(a, b)| *a += b / N as f32);
        roughness += s.roughness / N as f32;
    }
    Sample { color, roughness, height: 0.0 }
}

impl Mat {
    /// `time`: the moment shown, seconds.
    pub fn new(m: &Material3d, time: f64) -> Mat {
        let (layers, own) = (Layers::new(m), Surf::of(m));
        let color = V3::from(m.color.map(srgb_to_linear));
        let metallic = unit(m.metallic, 0.0);
        let strength = if m.emission_strength.is_finite() { m.emission_strength.clamp(0.0, 1e6) } else { 0.0 };
        let water = m.pattern == Pattern3d::Water && m.transmission > 0.0;
        let pattern = Sampler::new(m);
        Mat {
            average: average(&pattern),
            pattern_scale: pattern.period()[0].min(pattern.period()[1]),
            pattern,
            metallic,
            opacity: unit(m.opacity, 1.0),
            transmission: unit(m.transmission, 0.0) * (1.0 - metallic),
            ior: if m.ior.is_finite() { m.ior.clamp(1.0001, 4.0) } else { 1.45 },
            clearcoat: unit(m.clearcoat, 0.0),
            roughness: unit(m.roughness, 0.6),
            emission: V3::from(m.emission.map(srgb_to_linear)) * strength * V3::from(layers.pulse(time)),
            water,
            natural: matches!(m.pattern, Pattern3d::Grass | Pattern3d::Gravel),
            face_tint: if water { V3::ONE } else { color.map(f32::sqrt) },
            absorption: color.map(|c| -bidcad_scene::pattern::det::ln(c.max(1e-3)) / WATER_DEPTH),
            sign: layers.glows(),
            layers,
            coat_roughness: own.coat_roughness,
            sheen: unit(m.sheen, 0.0),
            anisotropy: own.anisotropy,
            thin: unit(m.thin, 0.0),
            iridescence: unit(m.iridescence, 0.0),
        }
    }

    /// The surface before its layers, with this colour and roughness of its pattern.
    pub fn surf(&self, s: &Sample) -> Surf {
        Surf {
            color: s.color,
            roughness: s.roughness,
            metallic: self.metallic,
            coat: self.clearcoat,
            coat_roughness: self.coat_roughness,
            anisotropy: self.anisotropy,
            glow: [1.0; 3],
            ..Surf::default()
        }
    }

    pub fn see_through(&self) -> bool {
        self.opacity < 1.0 || self.transmission > 0.0
    }

    pub fn is_clear(&self) -> bool {
        self.roughness < CLEAR_ROUGHNESS
    }

    /// Tint of light crossing one modelled surface.
    pub fn tint(&self, flags: u32) -> V3 {
        if flags & SHEET != 0 { self.face_tint * self.face_tint } else { self.face_tint }
    }

    /// Share of light one modelled surface reflects at this angle.
    pub fn reflectance(&self, cos: f32, flags: u32) -> f32 {
        let f = fresnel(cos, self.ior);
        // A sheet stands for two faces, with the light bouncing between them.
        if flags & SHEET != 0 { 2.0 * f / (1.0 + f) } else { f }
    }

    /// What a shadow ray keeps after this surface.
    pub fn shadow(&self, cos: f32, flags: u32, solid_blocks: bool) -> V3 {
        let thin = flags & (PANE | SHEET) != 0;
        // Frosted plates scatter: the paths that reach them carry their light.
        let through =
            if (thin && !self.is_clear()) || (!thin && solid_blocks) { V3::ZERO } else { self.tint(flags) * (1.0 - self.reflectance(cos, flags)) };
        V3::splat(1.0 - self.opacity) + through * (self.opacity * self.transmission)
    }
}

/// Reflectance of a smooth surface between air and a dielectric; `eta` is inside over outside.
pub fn fresnel(cos: f32, eta: f32) -> f32 {
    let c = cos.abs().min(1.0);
    let g2 = eta * eta - 1.0 + c * c;
    if g2 <= 0.0 {
        return 1.0;
    }
    let g = g2.sqrt();
    let a = (g - c) / (g + c);
    let b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0);
    (0.5 * a * a * (1.0 + b * b)).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_reflects_four_percent_head_on_and_everything_at_grazing() {
        assert!((fresnel(1.0, 1.5) - 0.04).abs() < 1e-3);
        assert!(fresnel(0.0, 1.5) > 0.999);
        assert_eq!(fresnel(0.1, 1.0 / 1.5), 1.0, "total internal reflection");
    }
}
