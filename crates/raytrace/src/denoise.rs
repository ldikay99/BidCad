//! Noise removal: a smoothing filter that widens in steps and does not cross the edges seen in
//! the first surfaces' colour, direction and distance, nor differences in light larger than the
//! remaining noise explains. Colour patterns are divided out first and put back untouched.
//!
//! A pixel on the edge between surfaces is like none of them, so the filter finds it no company
//! and would leave it as noisy as it came: a dotted line along every corner of a room. But the
//! first surface's colour, direction and distance mix in it in the same shares as the light does.
//! Around such a pixel the picture is therefore taken for a linear function of these, found by
//! least squares from the clean pixels, and its value read off for the pixel's own mix.

use crate::film::{Film, GUIDES, SUMS};
use crate::math::{V3, v3};

/// Number of passes; pass `i` looks `2 << i` pixels away.
const PASSES: u32 = 5;
/// How many times the noise a difference in light may be and still be smoothed.
const LIGHT: f32 = 3.5;
/// Pixels with less company than the first number in the first pass are made from what is around
/// them, those with more than the second are not.
const LONELY: (f32, f32) = (0.40, 0.62);
/// How far around, in pixels.
const AROUND: i32 = 3;
/// A row of pixels is a line when it is further off than what is around it by more than the root of
/// this many times its noise, and surely one at twice that.
const SURE: f32 = 9.0;
/// Rows of pixels through one, in eight directions: half of each, with the weight of the pixels.
#[rustfmt::skip]
const LINES: [&[((i32, i32), f32)]; 8] = [
    &[((1, 0), 1.0), ((2, 0), 1.0)], &[((0, 1), 1.0), ((0, 2), 1.0)],
    &[((1, 1), 1.0), ((2, 2), 1.0)], &[((1, -1), 1.0), ((2, -2), 1.0)],
    &[((1, 0), 0.5), ((1, 1), 0.5), ((2, 1), 1.0)], &[((1, 0), 0.5), ((1, -1), 0.5), ((2, -1), 1.0)],
    &[((0, 1), 0.5), ((1, 1), 0.5), ((1, 2), 1.0)], &[((0, 1), 0.5), ((-1, 1), 0.5), ((-1, 2), 1.0)],
];
/// A pixel with a colour above this shows a lamp, see [`crate::film::GLOW`].
const LAMP: f32 = 1.02;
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

/// The colour of what every pixel shows; `None` for the sky and for lamps.
pub(crate) fn surfaces(film: &Film) -> Vec<Option<V3>> {
    let one = |(g, c): (&[f32; GUIDES], &[u32; 2])| {
        let k = 1.0 / c[1].max(1) as f32;
        let [r, gr, b, x, y, z] = g.map(|v| v * k);
        // (Nor of lamps.)
        (v3(x, y, z).len2() > 0.25 && r.max(gr).max(b) < LAMP).then(|| v3(r, gr, b))
    };
    film.guides.as_chunks::<GUIDES>().0.iter().zip(&film.counts).map(one).collect()
}

/// Pull single pixels far brighter than everything around them down to their neighbourhood.
fn calm_fireflies(color: &mut [V3], var: &mut [f32], g: &Grid, lamp: impl Fn(usize) -> bool) {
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
            // An edge has company; a firefly has none, and is uncertain.
            let top = third * 1.6 + 1e-3;
            if l > top && v.sqrt() > 0.12 * l && !lamp(i) {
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
    let shown = |i: usize| film.guides.get(i * GUIDES..i * GUIDES + 3).map_or(0.0, |a| a.iter().copied().fold(0.0, f32::max));
    calm_fireflies(&mut color, &mut var, &g, |i| shown(i) > LAMP * film.counts.get(i).map_or(1, |c| c[1].max(1)) as f32);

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
            let Some(c) = g.at(x, y).and_then(|i| company.get(i)) else { continue };
            let share = ((LONELY.1 - c) / (LONELY.1 - LONELY.0)).clamp(0.0, 1.0);
            if share > 0.0
                && let Some(c) = mended(&g, (x, y), &guide, &clean, &company, (&color, &var))
            {
                *out = out.lerp(c, share);
            }
        }
    });
    out
}

/// A pixel read off the linear function of colour, direction and distance that fits the pixels
/// around it best. Where its own light differs by more than its noise and others beside it do
/// too, it is kept: gaps and wires thinner than a pixel stay, and lamps always.
fn mended(g: &Grid, (x, y): (i32, i32), guide: &[Guide], clean: &[V3], company: &[f32], raw: (&[V3], &[f32])) -> Option<V3> {
    const N: usize = 8;
    let i = g.at(x, y)?;
    let (p, own) = (guide.get(i)?, *raw.0.get(i)?);
    let near = || {
        (-AROUND..=AROUND).flat_map(|dy| (-AROUND..=AROUND).map(move |dx| (dx, dy))).filter_map(|(dx, dy)| {
            let j = g.at(x + dx, y + dy)?;
            Some((dx * dx + dy * dy, guide.get(j)?, *clean.get(j)?, *raw.0.get(j)?, *raw.1.get(j)?, *company.get(j)?))
        })
    };
    let far = near().map(|q| q.1.depth).fold(1e-3, f32::max);
    // What a pixel shows, seen from this one.
    let row = |q: &Guide| {
        let (a, n) = (q.albedo - p.albedo, q.normal - p.normal);
        [1.0, a.x, a.y, a.z, n.x, n.y, n.z, (q.depth - p.depth) / far].map(f64::from)
    };
    // Clean pixels count fully, those on edges by how sure their own light is.
    let level = near().map(|q| q.2.lum()).sum::<f32>() / near().count().max(1) as f32;
    let use_of = |far2: i32, clean: V3, own: V3, noise: f32, company: f32| {
        let place = f64::from(1.0 / (1.0 + 0.25 * far2 as f32));
        let good = ((company - LONELY.0) / (LONELY.1 - LONELY.0)).clamp(0.0, 1.0);
        let sure = 0.0004 * level * level / (0.0004 * level * level + noise + 1e-12);
        (place * f64::from(good + (1.0 - good) * sure.max(0.02)), own.lerp(clean, good))
    };
    let (mut m, mut light) = ([[0f64; N]; N], [0f64; N]);
    let mut all = 0.0;
    for (far2, q, c, own, noise, company) in near() {
        let (w, c) = use_of(far2, c, own, noise, company);
        let f = row(q);
        light.iter_mut().zip(&f).for_each(|(l, a)| *l += w * a * f64::from(c.lum()));
        for (r, a) in m.iter_mut().zip(&f) {
            for (r, b) in r.iter_mut().zip(&f) {
                *r += w * a * b;
            }
        }
        all += w;
    }
    // Where the surroundings do not tell, no slope.
    for (k, r) in m.iter_mut().enumerate().skip(1) {
        if let Some(d) = r.get_mut(k) {
            *d += 0.002 * all;
        }
    }
    let mut first = [0.0; N];
    first[0] = 1.0;
    let (shares, slopes) = (solved(m, first)?, solved(m, light)?);
    let (mut fit, mut kept, mut low, mut high) = (V3::ZERO, 0.0, V3::splat(f32::INFINITY), V3::ZERO);
    for (far2, q, c, own, noise, company) in near() {
        let (w, c) = use_of(far2, c, own, noise, company);
        let h = (w * row(q).iter().zip(&shares).map(|(a, b)| a * b).sum::<f64>()) as f32;
        fit += c * h;
        kept += h * h * noise * (1.0 - company).max(0.0);
        (low, high) = (low.min(c), high.max(c));
    }
    let fit = fit.max(low).min(high);
    if !fit.is_finite() {
        return None;
    }
    let (mut sum, mut n) = (0.0, 0.0f32);
    for q in near().filter(|q| q.0 <= 2) {
        (sum, n) = (sum + q.4, n + 1.0);
    }
    let usual = sum / n.max(1.0);
    if p.albedo.max_part() > LAMP {
        // A lamp itself.
        let (off, noise) = ((own - fit).lum(), raw.1.get(i)?.max(usual) + kept);
        let real = (off * off - 3.0 * noise).max(0.0);
        return Some(fit.lerp(own, real / (real + noise + 1e-12)));
    }
    // Gaps and wires thinner than a pixel: the row of pixels that is furthest off to one side
    // together, and by how much.
    let off = |(dx, dy): (i32, i32)| {
        let j = g.at(x + dx, y + dy)?;
        let there = row(guide.get(j)?).iter().zip(&slopes).map(|(a, b)| a * b).sum::<f64>() as f32;
        Some((raw.0.get(j)?.lum() - there, *raw.1.get(j)?))
    };
    let mut best = (0.0, 0.0);
    for line in LINES {
        // Each half of the row with the pixel itself: a line is there in both, chance is not.
        let half = |side: i32| {
            let (mut sum, mut noise, mut n, mut n2) = (0.0, 0.0, 0.0f32, 0.0f32);
            for (at, w) in line.iter().map(|((dx, dy), w)| ((dx * side, dy * side), *w)).chain([((0, 0), 1.0)]) {
                if let Some((o, v)) = off(at) {
                    (sum, noise, n, n2) = (sum + w * o, noise + w * v, n + w, n2 + w * w);
                }
            }
            (sum / n, (noise / n).max(usual) * n2 / (n * n))
        };
        let ((a, va), (b, vb)) = (half(1), half(-1));
        let least = if a * b > 0.0 { a.abs().min(b.abs()) } else { 0.0 };
        let sure = least * least / (0.5 * (va + vb) + 1e-12);
        if sure > best.0 {
            best = (sure, 0.5 * (a + b));
        }
    }
    let here = slopes[0] as f32 + best.1;
    let (l, share) = (fit.lum(), (best.0 / SURE - 1.0).clamp(0.0, 1.0));
    Some(fit * ((l + (here - l) * share) / l.max(1e-6)).max(0.05))
}

/// Solve `m` times x = `x` for a symmetric, positive matrix, by elimination.
fn solved<const N: usize>(mut m: [[f64; N]; N], mut x: [f64; N]) -> Option<[f64; N]> {
    for k in 0..N {
        let pivot = *m.get(k)?;
        let (d, v) = (*pivot.get(k)?, *x.get(k)?);
        if !(d > 1e-12 && d.is_finite()) {
            return None;
        }
        for (r, x) in m.iter_mut().zip(&mut x).skip(k + 1) {
            let f = *r.get(k)? / d;
            r.iter_mut().zip(&pivot).for_each(|(a, b)| *a -= f * b);
            *x -= f * v;
        }
    }
    for k in (0..N).rev() {
        let r = m.get(k)?;
        let known: f64 = r.iter().zip(&x).skip(k + 1).map(|(a, b)| a * b).sum();
        let v = (*x.get(k)? - known) / *r.get(k)?;
        *x.get_mut(k)? = v;
    }
    Some(x)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::{GLOW, Sample, Tile, TileSamples};

    const SIZE: (u32, u32) = (48, 32);
    const SAMPLES: u32 = 32;

    /// A picture of what `look` finds at points of it, as colour, direction, distance and mean
    /// light; the light of single samples is anything from none to twice that.
    fn picture(look: impl Fn(f32, f32) -> (f32, V3, f32, f32)) -> (Film, Vec<f32>) {
        let mut state = 7u32;
        let mut dice = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / 16_777_216.0
        };
        let mut t = TileSamples::new(Tile { x: 0, y: 0, width: SIZE.0, height: SIZE.1 });
        let mut truth = Vec::new();
        for i in 0..SIZE.0 * SIZE.1 {
            let mut all = 0.0;
            for _ in 0..SAMPLES {
                let (x, y) = ((i % SIZE.0) as f32 + dice(), (i / SIZE.0) as f32 + dice());
                let (albedo, n, depth, light) = look(x, y);
                all += light;
                let noise = if albedo > 1.0 { 1.0 } else { 2.0 * dice() };
                let s = Sample { color: [light * noise; 3], depth, albedo: [albedo; 3], normal: [n.x, n.y, n.z] };
                t.add(i as usize, &s, true);
            }
            truth.push(all / SAMPLES as f32);
        }
        (t.samples, t.guided) = (SAMPLES, SAMPLES);
        let mut film = Film::new(SIZE.0, SIZE.1).unwrap();
        film.merge(&t).unwrap();
        (film, truth)
    }

    fn worst(film: &Film, truth: &[f32], count: impl Fn(u32, u32) -> bool) -> f32 {
        let clean = denoise(film);
        let at = |i: usize| (i as u32 % SIZE.0, i as u32 / SIZE.0);
        clean.iter().zip(truth).enumerate().filter(|(i, _)| count(at(*i).0, at(*i).1)).map(|(_, (c, t))| (c.lum() - t).abs() / t).fold(0.0, f32::max)
    }

    const DOWN: V3 = V3 { x: 0.0, y: 0.0, z: -1.0 };
    const SIDE: V3 = V3 { x: 0.0, y: -1.0, z: 0.0 };

    /// A pixel on the joint of a light ceiling and a darker wall is a mix of both.
    #[test]
    fn joints_are_as_clean_as_what_they_join() {
        let (film, truth) = picture(|x, y| if y < 9.0 + 0.23 * x { (0.8, DOWN, 3.0 + 0.02 * y, 1.0) } else { (0.75, SIDE, 4.0, 0.6) });
        let off = worst(&film, &truth, |_, _| true);
        assert!(off < 0.14, "{off}");
    }

    /// A lamp of one to four pixels is no firefly.
    #[test]
    fn small_lamps_stay() {
        let lamp = |x: f32, y: f32| (x - 20.3).abs() < 0.8 && (y - 14.6).abs() < 0.6;
        let (film, truth) = picture(|x, y| if lamp(x, y) { (GLOW, DOWN, 3.0, 40.0) } else { (0.8, DOWN, 3.0, 0.5) });
        let clean = denoise(&film);
        let sum = |v: &mut dyn Iterator<Item = f32>| v.sum::<f32>();
        let (got, real) = (sum(&mut clean.iter().map(|c| c.lum())), sum(&mut truth.iter().copied()));
        assert!((got / real - 1.0).abs() < 0.1, "{got} of {real}");
        assert!(surfaces(&film).iter().filter(|s| s.is_none()).count() >= 2);
        // Its surroundings stay clean.
        let off = worst(&film, &truth, |x, y| x.abs_diff(20) > 2 || y.abs_diff(14) > 2);
        assert!(off < 0.12, "{off}");
    }

    /// A dark gap thinner than a pixel, of the same material as its two sides.
    #[test]
    fn thin_gaps_are_not_dotted() {
        let gap = |x: f32, y: f32| (y - 9.0 - 0.31 * x).abs() < 0.35;
        let (film, truth) = picture(|x, y| if gap(x, y) { (0.8, v3(0.0, -0.4, 0.9), 3.3, 0.02) } else { (0.8, V3 { z: 1.0, ..DOWN }, 3.0, 1.0) });
        let clean = denoise(&film);
        // Every column is darker where the gap is, and most of the gap is left, though the noise
        // is as large as the light.
        let (mut all, mut truly, mut least) = (0.0, 0.0, 1.0f32);
        for x in 4..SIZE.0 as usize - 4 {
            let column = |v: &dyn Fn(usize) -> f32| (0..SIZE.1 as usize).map(|y| 1.0 - v(y * SIZE.0 as usize + x)).sum::<f32>();
            let (lost, real) = (column(&|i| clean[i].lum()), column(&|i| truth[i]));
            least = least.min(lost / real);
            (all, truly) = (all + lost, truly + real);
        }
        assert!((0.68..1.1).contains(&(all / truly)) && least > 0.3, "{all} of {truly}, {least} at least");
    }

    #[test]
    fn systems_are_solved() {
        let x = solved([[4.0, 1.0, 0.0], [1.0, 3.0, -1.0], [0.0, -1.0, 2.0]], [6.0, 4.0, 4.0]).unwrap();
        assert!(x.iter().zip([1.0, 2.0, 3.0]).all(|(a, b): (&f64, f64)| (a - b).abs() < 1e-12), "{x:?}");
        assert!(solved([[1.0, 1.0], [1.0, 1.0]], [1.0, 1.0]).is_none());
        assert!(solved([[f64::NAN]], [1.0]).is_none());
    }
}
