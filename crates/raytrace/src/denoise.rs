//! Noise removal: a smoothing filter that widens in steps and does not cross the edges seen in
//! the first surfaces' colour, direction and distance, nor differences in light larger than the
//! remaining noise explains. Colour patterns are divided out first and put back untouched.
//!
//! A pixel on the edge between two surfaces is like neither of them, so the filter finds it no
//! company and would leave it as noisy as it came: a dotted line along every corner of a room. It
//! is made from its two sides instead, in the shares its own colour, direction and distance tell.

use crate::film::{Film, GUIDES, SUMS};
use crate::math::{V3, v3};

/// Number of passes; pass `i` looks `2 << i` pixels away.
const PASSES: u32 = 5;
/// How many times the noise a difference in light may be and still be smoothed.
const LIGHT: f32 = 3.5;
/// Pixels with less company than this in the first pass are made from their neighbours. A straight
/// row of pixels along an edge, all the same mix of its two sides, gives each other 0.27.
const LONELY: f32 = 0.34;
/// How far from a mix of two neighbours a pixel may be to be one.
const MIXED: f32 = 0.16;
/// Noise kept from pass to pass beyond what independent pixels would keep.
const SHARED: f32 = 2.0;

/// The pixels around one, nearest first.
#[rustfmt::skip]
const RINGS: [&[(i32, i32)]; 2] = [
    &[(0, -1), (-1, 0), (1, 0), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)],
    &[(0, -2), (-2, 0), (2, 0), (0, 2), (-2, -2), (2, -2), (-2, 2), (2, 2), (-1, -2), (1, -2), (-2, -1), (2, -1), (-2, 1), (2, 1), (-1, 2), (1, 2)],
];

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

/// The colour of what every pixel shows; `None` for the sky.
pub(crate) fn surfaces(film: &Film) -> Vec<Option<V3>> {
    let one = |(g, c): (&[f32; GUIDES], &[u32; 2])| {
        let k = 1.0 / c[1].max(1) as f32;
        let [r, gr, b, x, y, z] = g.map(|v| v * k);
        (v3(x, y, z).len2() > 0.25).then(|| v3(r, gr, b))
    };
    film.guides.as_chunks::<GUIDES>().0.iter().zip(&film.counts).map(one).collect()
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
    let mut light: Vec<(V3, f32)> = color
        .iter()
        .zip(&var)
        .zip(&guide)
        .map(|((c, v), g)| {
            let b = body(g);
            let l = b.lum();
            (over(*c, b), v / (l * l))
        })
        .collect();

    let kernel = [0.375f32, 0.25, 0.0625];
    let mut company = vec![0f32; light.len()];
    for pass in 0..PASSES {
        let step = 1i32 << pass;
        let from = light.clone();
        // Brightness and noise of single pixels are noisy themselves: differences are judged by
        // averages over the nearest pixels of the same surface.
        let mut calm = vec![(0f32, 0f32); from.len()];
        rows(&mut calm, width, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let (x, y) = (x as i32, y as i32);
                let Some((c, p)) = g.at(x, y).and_then(|i| from.get(i).zip(guide.get(i))) else { continue };
                let (mut lum, mut noise, mut total) = (0.0, 0.0, 0.0);
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        let Some((q, qg)) = g.at(x + dx, y + dy).and_then(|j| from.get(j).zip(guide.get(j))) else { continue };
                        let near = [1.0f32, 0.6, 0.15][dx.unsigned_abs() as usize] * [1.0f32, 0.6, 0.15][dy.unsigned_abs() as usize];
                        let w = near * alike(p, qg, 0.0);
                        lum += w * q.0.lum();
                        noise += w * q.1;
                        total += w;
                    }
                }
                *out = if total > 1e-3 { (lum / total, noise / total) } else { (c.0.lum(), c.1) };
            }
        });
        let first = pass == 0;
        let mut next: Vec<(V3, f32, f32)> = vec![(V3::ZERO, 0.0, 0.0); from.len()];
        rows(&mut next, width, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let (x, y) = (x as i32, y as i32);
                let Some((i, c)) = g.at(x, y).and_then(|i| from.get(i).map(|c| (i, *c))) else { continue };
                let (Some(p), Some(&(lum, noise))) = (guide.get(i), calm.get(i)) else { continue };
                let tolerance = LIGHT * noise.max(0.0).sqrt() + 1e-4 + 0.003 * lum;
                let w0 = kernel[0] * kernel[0];
                let (mut sum, mut var, mut total, mut near) = (c.0 * w0, c.1 * w0 * w0, w0, 0.0);
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        if (dx, dy) == (0, 0) {
                            continue;
                        }
                        let Some(j) = g.at(x + dx * step, y + dy * step) else { continue };
                        let (Some(q), Some(qg), Some(ql)) = (from.get(j), guide.get(j), calm.get(j)) else { continue };
                        let far = ((dx * dx + dy * dy) as f32).sqrt() * step as f32;
                        let k = kernel[dx.unsigned_abs() as usize] * kernel[dy.unsigned_abs() as usize];
                        let w = k * alike(p, qg, far);
                        if w < 1e-6 {
                            continue;
                        }
                        near += w;
                        let w = w * bidcad_scene::pattern::det::exp(-(lum - ql.0).abs() / tolerance);
                        sum += q.0 * w;
                        var += q.1 * w * w;
                        total += w;
                    }
                }
                // Neighbours already share samples, so they are less certain than independent ones.
                *out = (sum * (1.0 / total), SHARED * var / (total * total), near / (1.0 - w0));
            }
        });
        for ((l, c), n) in light.iter_mut().zip(&mut company).zip(next) {
            *l = (n.0, n.1);
            if first {
                *c = n.2;
            }
        }
    }
    let clean: Vec<V3> = light.iter().zip(&guide).map(|(l, g)| l.0 * body(g)).collect();
    let mut out = clean.clone();
    rows(&mut out, width, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let (x, y) = (x as i32, y as i32);
            if g.at(x, y).and_then(|i| company.get(i)).is_some_and(|c| *c < LONELY)
                && let Some(c) = between(&g, (x, y), &guide, &clean, &company, (&color, &var))
            {
                *out = c;
            }
        }
    });
    without_dots(&g, &out, &company, (&color, &var))
}

/// Single pixels on edges that are darker than everything around them, or brighter without being
/// sure of it, were mixed wrongly: they become like the nearest of their neighbours. Lines stay,
/// since their pixels have company along them.
fn without_dots(g: &Grid, from: &[V3], company: &[f32], raw: (&[V3], &[f32])) -> Vec<V3> {
    let mut out = from.to_vec();
    rows(&mut out, g.w as usize, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let (x, y) = (x as i32, y as i32);
            let Some(i) = g.at(x, y).filter(|i| company.get(*i).is_some_and(|c| *c < 0.7)) else { continue };
            let (mut low, mut high) = (f32::INFINITY, 0f32);
            for (dx, dy) in RINGS[0] {
                if let Some(l) = g.at(x + dx, y + dy).and_then(|j| from.get(j)).map(|c| c.lum()) {
                    (low, high) = (low.min(l), high.max(l));
                }
            }
            let l = out.lum();
            let unsure = raw.0.get(i).zip(raw.1.get(i)).is_some_and(|(c, v)| v.sqrt() > 0.08 * c.lum());
            if l < low && low < f32::INFINITY {
                *out = if l > 1e-6 { *out * (low / l) } else { V3::splat(low) };
            } else if l > high && unsure {
                *out = *out * (high / l);
            }
        }
    });
    out
}

/// The colour that is divided out of a pixel to get the light on it.
fn body(g: &Guide) -> V3 {
    g.albedo.max(V3::splat(0.02))
}

fn over(a: V3, b: V3) -> V3 {
    v3(a.x / b.x, a.y / b.y, a.z / b.z)
}

/// How much two pixels look like one surface, 0..=1, `far` pixels apart.
#[inline]
fn alike(p: &Guide, q: &Guide, far: f32) -> f32 {
    // Sky has no normal: it only mixes with sky.
    let same = if p.normal.len2() < 0.01 && q.normal.len2() < 0.01 {
        1.0
    } else {
        let n = (p.normal.dot(q.normal).max(0.0) / (p.normal.len() * q.normal.len()).max(1e-3)).min(1.0);
        let n2 = n * n;
        let n4 = n2 * n2;
        let n16 = n4 * n4 * n4 * n4;
        n16 * n16 * n16
    };
    if same < 1e-3 {
        return 0.0;
    }
    let dz = (p.depth - q.depth).abs() / (p.slope * far.max(1.0) * 1.5 + 0.004 * p.depth + 1e-4);
    let dc = (p.albedo - q.albedo).map(f32::abs).max_part() * 2.5;
    same * bidcad_scene::pattern::det::exp(-dz - dc)
}

/// The colour of a pixel in which two surfaces meet, from clean pixels on both sides. `None` when
/// it is something else: a thin line, a corner of three, or leaves in which nothing is alike.
fn between(g: &Grid, (x, y): (i32, i32), guide: &[Guide], clean: &[V3], company: &[f32], raw: (&[V3], &[f32])) -> Option<V3> {
    let i = g.at(x, y)?;
    let (p, own, noise) = (guide.get(i)?, *raw.0.get(i)?, *raw.1.get(i)?);
    // The nearest pixel of each surface around.
    let mut sides: Vec<(&Guide, V3)> = Vec::with_capacity(6);
    for ring in RINGS {
        for (dx, dy) in ring {
            let Some(j) = g.at(x + dx, y + dy).filter(|j| company.get(*j).is_some_and(|c| *c >= LONELY)) else { continue };
            let (Some(q), Some(c)) = (guide.get(j), clean.get(j)) else { continue };
            if sides.len() < 6 && !sides.iter().any(|(s, _)| alike(s, q, 2.0) > 0.4) {
                sides.push((q, *c));
            }
        }
    }
    let mut best: Option<(f32, V3)> = None;
    for (k, (a, ca)) in sides.iter().enumerate() {
        for (b, cb) in sides.get(k..).unwrap_or(&[]) {
            // Normal, colour and distance of a mix lie on the line between those of its parts.
            let scale = 1.0 / p.depth.max(a.depth).max(b.depth).max(1e-3);
            let parts = [(a.normal - b.normal, p.normal - b.normal), ((a.albedo - b.albedo) * 1.5, (p.albedo - b.albedo) * 1.5)];
            let (u, v) = ((a.depth - b.depth) * scale, (p.depth - b.depth) * scale);
            let (long, along) = parts.iter().fold((u * u, u * v), |s, (u, v)| (s.0 + u.len2(), s.1 + u.dot(*v)));
            let (dl, l) = (ca.lum() - cb.lum(), own.lum() - cb.lum());
            let unsure = noise + (0.02 * own.lum()) * (0.02 * own.lum()) + 1e-8;
            // Shares counted from a few dozen samples are right to about a tenth.
            let steady = 1.0 / (0.01 * long + 1e-4);
            let t = ((along * steady + l * dl / unsure) / (long * steady + dl * dl / unsure).max(1e-12)).clamp(0.0, 1.0);
            let off = parts.iter().fold((v - u * t) * (v - u * t), |s, (u, v)| s + (*v - *u * t).len2());
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, cb.lerp(*ca, t)));
            }
        }
    }
    // What is no mix of two gets the light around it on its own colour, as far as its own light is
    // no surer than that: thin lines keep their contrast, noise goes.
    let (mut mean, mut spread, mut n) = (V3::ZERO, 0.0, 0.0);
    for (dx, dy) in RINGS.into_iter().flatten() {
        let near = g.at(x + dx, y + dy).filter(|j| company.get(*j).is_some_and(|c| *c >= LONELY));
        if let Some((c, q)) = near.and_then(|j| clean.get(j).zip(guide.get(j))) {
            let light = over(*c, body(q));
            mean += light;
            spread += light.lum() * light.lum();
            n += 1.0;
        }
    }
    let own = *clean.get(i)?;
    let alone = if n > 2.0 {
        let (mean, mine) = (mean * (1.0 / n), over(own, body(p)));
        let spread = (spread / n - mean.lum() * mean.lum()).max(0.0);
        let far = (mine.lum() - mean.lum()) * (mine.lum() - mean.lum());
        let noise = noise / (body(p).lum() * body(p).lum()).max(1e-6);
        // Its distance from the others is noise first, and something real only beyond that.
        let real = spread.max(far - 4.0 * noise);
        own.lerp(mean * body(p), (noise / (noise + real + 1e-9)).clamp(0.0, 1.0))
    } else {
        own
    };
    let Some((off, c)) = best else { return Some(alone) };
    let trust = bidcad_scene::pattern::det::exp(-off / (MIXED * MIXED));
    Some(alone.lerp(c, trust))
}
