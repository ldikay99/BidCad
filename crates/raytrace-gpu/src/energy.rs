//! The energy of rough reflections, tabulated for `shaders/bsdf.wgsl`.

use std::sync::LazyLock;

use crate::math::{V3, v3};

const TABLE: usize = 32;
const MIN_ALPHA: f32 = 0.0016;

fn lambda(w: V3, a: f32) -> f32 {
    ((1.0 + a * a * (w.x * w.x + w.y * w.y) / (w.z * w.z).max(1e-12)).sqrt() - 1.0) * 0.5
}

/// A microfacet normal among those seen from `wo`.
fn visible_normal(wo: V3, a: f32, u: f32, v: f32) -> V3 {
    let up = v3(0.0, 0.0, 1.0);
    let w = v3(wo.x * a, wo.y * a, wo.z).unit_or(up);
    let z = (1.0 - v) * (1.0 + w.z) - w.z;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let (s, c) = (u * std::f32::consts::TAU).sin_cos();
    let h = v3(r * c, r * s, z) + w;
    v3(h.x * a, h.y * a, h.z.max(1e-6)).unit_or(up)
}

/// For a white mirror of reflectance `f0`: `f0 * a + b`. Rows of growing roughness (its square
/// root in the table) by the cosine; each holds its own value and that of the next cosine.
pub fn rows() -> &'static [[f32; 4]] {
    static ROWS: LazyLock<Vec<[f32; 4]>> = LazyLock::new(integrate);
    &ROWS
}

fn integrate() -> Vec<[f32; 4]> {
    const N: u32 = 24;
    let mut cells = Vec::with_capacity(TABLE * TABLE);
    for j in 0..TABLE {
        let rough = j as f32 / (TABLE - 1) as f32;
        let alpha = (rough * rough).max(MIN_ALPHA);
        for i in 0..TABLE {
            let cos = (i as f32 / (TABLE - 1) as f32).max(0.004);
            let wo = v3((1.0 - cos * cos).max(0.0).sqrt(), 0.0, cos);
            let (mut a, mut b) = (0.0, 0.0);
            for k in 0..N * N {
                let h = visible_normal(wo, alpha, ((k % N) as f32 + 0.5) / N as f32, ((k / N) as f32 + 0.5) / N as f32);
                let wi = h * (2.0 * wo.dot(h)) - wo;
                if wi.z > 0.0 {
                    let g = (1.0 + lambda(wo, alpha)) / (1.0 + lambda(wo, alpha) + lambda(wi, alpha));
                    let m = (1.0 - wo.dot(h)).clamp(0.0, 1.0);
                    let fc = m * m * m * m * m;
                    a += (1.0 - fc) * g;
                    b += fc * g;
                }
            }
            cells.push([a / (N * N) as f32, b / (N * N) as f32]);
        }
    }
    let at = |j: usize, i: usize| cells.get(j * TABLE + i.min(TABLE - 1)).copied().unwrap_or_default();
    (0..TABLE * TABLE)
        .map(|k| {
            let ([a, b], [c, d]) = (at(k / TABLE, k % TABLE), at(k / TABLE, k % TABLE + 1));
            [a, b, c, d]
        })
        .collect()
}
