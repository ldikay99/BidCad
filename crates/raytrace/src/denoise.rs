//! Noise removal: a smoothing filter that widens in steps and does not cross the edges seen in
//! the first surfaces' colour, direction and distance, nor differences in light larger than the
//! remaining noise explains. Colour patterns are divided out first and put back untouched.

use crate::film::{Film, GUIDES, SUMS};
use crate::math::{V3, v3};

/// Number of passes; pass `i` looks `2 << i` pixels away.
const PASSES: u32 = 5;
/// How many times the noise a difference in light may be and still be smoothed.
const LIGHT: f32 = 3.5;
/// Noise kept from pass to pass beyond what independent pixels would keep.
const SHARED: f32 = 2.0;

#[derive(Clone, Copy, Default)]
struct Guide {
    albedo: V3,
    normal: V3,
    depth: f32,
    /// Change of depth per pixel along the surface.
    slope: f32,
}

/// Run `f` for every row of `out`, on all allowed cores where there are threads.
pub(crate) fn rows<T: Send>(out: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync + Send) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        out.par_chunks_mut(width.max(1)).enumerate().for_each(|(y, r)| f(y, r));
    }
    #[cfg(target_arch = "wasm32")]
    out.chunks_mut(width.max(1)).enumerate().for_each(|(y, r)| f(y, r));
}

struct Grid {
    w: i32,
    h: i32,
}

impl Grid {
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| y as usize * self.w as usize + x as usize)
    }
}

/// The average colour of every pixel.
pub(crate) fn colors(film: &Film) -> Vec<V3> {
    let one = |(s, c): (&[f64; SUMS], &[u32; 2])| {
        let k = 1.0 / f64::from(c[0].max(1));
        v3((s[0] * k) as f32, (s[1] * k) as f32, (s[2] * k) as f32)
    };
    film.sums.as_chunks::<SUMS>().0.iter().zip(&film.counts).map(one).collect()
}

/// Pull single pixels far brighter than everything around them down to their neighbourhood.
fn calm_fireflies(color: &mut [V3], var: &mut [f32], g: &Grid) {
    let before = color.to_vec();
    for y in 0..g.h {
        for x in 0..g.w {
            let Some(i) = g.at(x, y) else { continue };
            let (mut first, mut second, mut third) = (0f32, 0f32, 0f32);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if (dx, dy) == (0, 0) {
                        continue;
                    }
                    let Some(c) = g.at(x + dx, y + dy).and_then(|j| before.get(j)) else { continue };
                    let l = c.lum();
                    if l > first {
                        (third, second, first) = (second, first, l);
                    } else if l > second {
                        (third, second) = (second, l);
                    } else if l > third {
                        third = l;
                    }
                }
            }
            let (Some(c), Some(v)) = (color.get_mut(i), var.get_mut(i)) else { continue };
            let l = c.lum();
            // An edge or a small lamp has company; a firefly has none, and is uncertain.
            let top = third * 1.6 + 1e-3;
            if l > top && v.sqrt() > 0.12 * l {
                *c = *c * (top / l);
                *v *= (top / l) * (top / l);
            }
        }
    }
}

/// The denoised average colour of every pixel.
pub(crate) fn denoise(film: &Film) -> Vec<V3> {
    let g = Grid { w: film.width as i32, h: film.height as i32 };
    let width = film.width as usize;
    let mut color = colors(film);
    let mut var: Vec<f32> = film
        .sums
        .as_chunks::<SUMS>()
        .0
        .iter()
        .zip(&film.counts)
        .zip(&color)
        .map(|((s, c), m)| {
            let n = f64::from(c[0].max(1));
            let l = f64::from(m.lum());
            let mean2 = s.get(3).copied().unwrap_or(0.0) / n;
            // Too few samples to know: assume the light itself is the noise.
            if c[0] < 2 { (l * l) as f32 } else { ((mean2 - l * l).max(0.0) / (n - 1.0)) as f32 }
        })
        .collect();
    calm_fireflies(&mut color, &mut var, &g);

    let mut guide: Vec<Guide> = film
        .guides
        .as_chunks::<GUIDES>()
        .0
        .iter()
        .zip(film.sums.as_chunks::<SUMS>().0.iter())
        .zip(&film.counts)
        .map(|((a, s), c)| {
            let k = 1.0 / c[1].max(1) as f32;
            let [r, gr, b, x, y, z] = [0, 1, 2, 3, 4, 5].map(|i| a.get(i).copied().unwrap_or(0.0) * k);
            let depth = (s.get(4).copied().unwrap_or(0.0) / f64::from(c[0].max(1))) as f32;
            Guide { albedo: v3(r, gr, b), normal: v3(x, y, z), depth, slope: 0.0 }
        })
        .collect();
    let depth: Vec<f32> = guide.iter().map(|g| g.depth).collect();
    rows(&mut guide, width, |y, row| {
        for (x, p) in row.iter_mut().enumerate() {
            let d = |dx: i32, dy: i32| g.at(x as i32 + dx, y as i32 + dy).and_then(|i| depth.get(i)).copied().unwrap_or(f32::MAX);
            // The smaller of the two sides: a silhouette on one side is not a slope.
            let sx = (d(1, 0) - p.depth).abs().min((d(-1, 0) - p.depth).abs());
            let sy = (d(0, 1) - p.depth).abs().min((d(0, -1) - p.depth).abs());
            p.slope = sx.max(sy).min(p.depth);
        }
    });

    // Light without the surface's own colour.
    let body = |g: &Guide| g.albedo.max(V3::splat(0.02));
    let mut light: Vec<(V3, f32)> = color
        .iter()
        .zip(&var)
        .zip(&guide)
        .map(|((c, v), g)| {
            let b = body(g);
            let l = b.lum();
            (v3(c.x / b.x, c.y / b.y, c.z / b.z), v / (l * l))
        })
        .collect();

    let kernel = [0.375f32, 0.25, 0.0625];
    for pass in 0..PASSES {
        let step = 1i32 << pass;
        let from = light.clone();
        rows(&mut light, width, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let (x, y) = (x as i32, y as i32);
                let Some((i, c)) = g.at(x, y).and_then(|i| from.get(i).map(|c| (i, *c))) else { continue };
                let Some(p) = guide.get(i) else { continue };
                // The noise level itself is noisy: average it over the nearest pixels.
                let (mut noise, mut nw) = (0.0, 0.0);
                for dy in -1..=1i32 {
                    for dx in -1..=1i32 {
                        if let Some(q) = g.at(x + dx, y + dy).and_then(|j| from.get(j)) {
                            let w = [0.25f32, 0.125, 0.0625][(dx.abs() + dy.abs()) as usize];
                            noise += w * q.1;
                            nw += w;
                        }
                    }
                }
                let lum = c.0.lum();
                let tolerance = LIGHT * (noise / nw).max(0.0).sqrt() + 1e-4 + 0.003 * lum;
                let w0 = kernel[0] * kernel[0];
                let (mut sum, mut var, mut total) = (c.0 * w0, c.1 * w0 * w0, w0);
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        if (dx, dy) == (0, 0) {
                            continue;
                        }
                        let Some(j) = g.at(x + dx * step, y + dy * step) else { continue };
                        let (Some(q), Some(qg)) = (from.get(j), guide.get(j)) else { continue };
                        let n = p.normal.dot(qg.normal).max(0.0);
                        // Sky has no normal: it only mixes with sky.
                        let same = if p.normal.len2() < 0.01 && qg.normal.len2() < 0.01 {
                            1.0
                        } else {
                            let n = (n / (p.normal.len() * qg.normal.len()).max(1e-3)).min(1.0);
                            let n2 = n * n;
                            let n4 = n2 * n2;
                            let n16 = n4 * n4 * n4 * n4;
                            n16 * n16 * n16
                        };
                        if same < 1e-3 {
                            continue;
                        }
                        let far = ((dx * dx + dy * dy) as f32).sqrt() * step as f32;
                        let dz = (p.depth - qg.depth).abs() / (p.slope * far * 1.5 + 0.004 * p.depth + 1e-4);
                        let dc = (p.albedo - qg.albedo).map(f32::abs).max_part() * 2.5;
                        let dl = (lum - q.0.lum()).abs() / tolerance;
                        let k = kernel[dx.unsigned_abs() as usize] * kernel[dy.unsigned_abs() as usize];
                        let w = k * same * bidcad_scene::pattern::det::exp(-dz - dc - dl);
                        sum += q.0 * w;
                        var += q.1 * w * w;
                        total += w;
                    }
                }
                // Neighbours already share samples, so they are less certain than independent ones.
                *out = (sum * (1.0 / total), SHARED * var / (total * total));
            }
        });
    }
    light.iter().zip(&guide).map(|(l, g)| l.0 * body(g)).collect()
}
