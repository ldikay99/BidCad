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
use crate::simd::F4;

/// Number of passes; pass `i` looks `2 << i` pixels away.
const PASSES: u32 = 4;
/// Rows above and below a part of the picture that make a difference to it: what the passes and the
/// steps before (single bright pixels, slopes) and after them (edges) reach.
pub(crate) const REACH: u32 = after(0) as u32 + 2;

/// Rows above and below that the passes from `pass` on and the edges need.
const fn after(pass: u32) -> usize {
    let (mut rows, mut i) = (AROUND as usize, pass);
    while i < PASSES {
        // The filter looks two steps away, the average it judges by one pixel more.
        rows += (2 << i) + 1;
        i += 1;
    }
    rows
}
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

/// The colour of what a pixel shows, by its place in the film; `None` for the sky and for lamps.
pub(crate) fn surface(film: &Film, i: usize) -> Option<V3> {
    let (g, c) = (film.guides.as_chunks::<GUIDES>().0.get(i)?, film.counts.get(i)?);
    let k = 1.0 / c[1].max(1) as f32;
    let [r, gr, b, x, y, z] = g.map(|v| v * k);
    // (Nor of lamps.)
    (v3(x, y, z).len2() > 0.25 && r.max(gr).max(b) < LAMP).then(|| v3(r, gr, b))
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
#[cfg(test)]
fn denoise(film: &Film) -> Vec<V3> {
    Noisy::of(film, 0..film.height).cleaned(0..film.height as usize)
}

/// Some rows of a picture, with all that the filter needs to know.
#[derive(Clone, Debug, PartialEq)]
pub struct Noisy {
    pub(crate) width: usize,
    /// Of each pixel: colour, how uncertain its brightness is, and the colour, direction and
    /// distance of what it shows.
    pub(crate) pixels: Vec<[f32; 11]>,
}

impl Noisy {
    /// `rows` of the image, which the film holds.
    pub(crate) fn of(film: &Film, rows: std::ops::Range<u32>) -> Noisy {
        let width = film.width as usize;
        let rows = film.at(0, rows.start as usize)..film.at(0, rows.end as usize);
        let all = film.sums.as_chunks::<SUMS>().0.iter().zip(film.guides.as_chunks::<GUIDES>().0).zip(&film.counts);
        let one = |((s, a), c): ((&[f64; SUMS], &[f32; GUIDES]), &[u32; 2])| {
            let k = 1.0 / f64::from(c[0].max(1));
            let m = v3((s[0] * k) as f32, (s[1] * k) as f32, (s[2] * k) as f32);
            let (n, l) = (f64::from(c[0].max(1)), f64::from(m.lum()));
            // Too few samples to know: assume the light itself is the noise.
            let var = if c[0] < 2 { (l * l) as f32 } else { ((s[3] / n - l * l).max(0.0) / (n - 1.0)) as f32 };
            let g = 1.0 / c[1].max(1) as f32;
            [m.x, m.y, m.z, var, a[0] * g, a[1] * g, a[2] * g, a[3] * g, a[4] * g, a[5] * g, (s[4] / n) as f32]
        };
        Noisy { width, pixels: all.skip(rows.start).take(rows.len()).map(one).collect() }
    }

    /// The denoised colours of some of the rows. They are the same whatever else there is, if that
    /// is `REACH` rows on both sides or the end of the picture.
    pub(crate) fn cleaned(self, rows: std::ops::Range<usize>) -> Vec<V3> {
        cleaned(self, rows)
    }
}

fn cleaned(p: Noisy, part: std::ops::Range<usize>) -> Vec<V3> {
    let width = p.width;
    let g = Grid { w: width as i32, h: (p.pixels.len() / width.max(1)) as i32 };
    let mut color: Vec<V3> = p.pixels.iter().map(|p| v3(p[0], p[1], p[2])).collect();
    let mut var: Vec<f32> = p.pixels.iter().map(|p| p[3]).collect();
    calm_fireflies(&mut color, &mut var, &g, |i| p.pixels.get(i).is_some_and(|p| p[4].max(p[5]).max(p[6]) > LAMP));
    let guide = |p: &[f32; 11]| Guide { albedo: v3(p[4], p[5], p[6]), normal: v3(p[7], p[8], p[9]), depth: p[10], slope: 0.0 };
    let mut guide: Vec<Guide> = p.pixels.iter().map(guide).collect();
    drop(p);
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
    let light = color.iter().zip(&var).zip(&guide).map(|((c, v), g)| {
        let b = body(g);
        let l = b.lum();
        (over(*c, b), v / (l * l))
    });
    let (light, company) = widened(light, &guide, width, &part);
    let clean: Vec<V3> = light.into_iter().zip(&guide).map(|(l, g)| l * body(g)).collect();
    let part = (part.start * width).min(clean.len())..(part.end * width).min(clean.len());
    let first = part.start / width.max(1);
    let mut out = clean.get(part).unwrap_or_default().to_vec();
    rows(&mut out, width, |y, row| {
        let y = y + first;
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

/// A pixel around one that is mended.
struct Near<'a> {
    far2: i32,
    guide: &'a Guide,
    /// Its light without noise, or its own where that is better, and its own.
    clean: V3,
    own: V3,
    noise: f32,
    company: f32,
    /// What it shows, seen from the pixel, and how much it counts.
    row: [f64; 8],
    weight: f64,
}

/// A pixel read off the linear function of colour, direction and distance that fits the pixels
/// around it best. Where its own light differs by more than its noise and others beside it do
/// too, it is kept: gaps and wires thinner than a pixel stay, and lamps always.
fn mended(g: &Grid, (x, y): (i32, i32), guide: &[Guide], clean: &[V3], company: &[f32], raw: (&[V3], &[f32])) -> Option<V3> {
    const N: usize = 8;
    let i = g.at(x, y)?;
    let (p, own) = (guide.get(i)?, *raw.0.get(i)?);
    const SIDE: usize = 2 * AROUND as usize + 1;
    let mut found: [Option<Near>; SIDE * SIDE] = [const { None }; SIDE * SIDE];
    let places = (-AROUND..=AROUND).flat_map(|dy| (-AROUND..=AROUND).map(move |dx| (dx, dy)));
    for (into, (dx, dy)) in found.iter_mut().zip(places) {
        *into = g.at(x + dx, y + dy).and_then(|j| {
            let (own, noise) = (*raw.0.get(j)?, *raw.1.get(j)?);
            Some(Near {
                far2: dx * dx + dy * dy,
                guide: guide.get(j)?,
                clean: *clean.get(j)?,
                own,
                noise,
                company: *company.get(j)?,
                row: [0.0; N],
                weight: 0.0,
            })
        });
    }
    let far = found.iter().flatten().map(|q| q.guide.depth).fold(1e-3, f32::max);
    // What a pixel shows, seen from this one.
    let row = |q: &Guide| {
        let (a, n) = (q.albedo - p.albedo, q.normal - p.normal);
        [1.0, a.x, a.y, a.z, n.x, n.y, n.z, (q.depth - p.depth) / far].map(f64::from)
    };
    let level = found.iter().flatten().map(|q| q.clean.lum()).sum::<f32>() / found.iter().flatten().count().max(1) as f32;
    let (mut m, mut light) = ([[0f64; N]; N], [0f64; N]);
    let mut all = 0.0;
    for q in found.iter_mut().flatten() {
        // Clean pixels count fully, those on edges by how sure their own light is.
        let place = f64::from(1.0 / (1.0 + 0.25 * q.far2 as f32));
        let good = ((q.company - LONELY.0) / (LONELY.1 - LONELY.0)).clamp(0.0, 1.0);
        let sure = 0.0004 * level * level / (0.0004 * level * level + q.noise + 1e-12);
        q.weight = place * f64::from(good + (1.0 - good) * sure.max(0.02));
        q.clean = q.own.lerp(q.clean, good);
        q.row = row(q.guide);
        let l = f64::from(q.clean.lum());
        // (The other half of the matrix is the same.)
        for (k, (r, a)) in m.iter_mut().zip(&q.row).enumerate() {
            let a = q.weight * a;
            r.iter_mut().zip(&q.row).skip(k).for_each(|(r, b)| *r += a * b);
        }
        light.iter_mut().zip(&q.row).for_each(|(s, a)| *s += q.weight * a * l);
        all += q.weight;
    }
    for k in 1..N {
        let (above, r) = m.split_at_mut(k);
        let Some(r) = r.first_mut() else { continue };
        r.iter_mut().zip(above).for_each(|(a, b)| *a = b.get(k).copied().unwrap_or(0.0));
        // Where the surroundings do not tell, no slope.
        if let Some(d) = r.get_mut(k) {
            *d += 0.002 * all;
        }
    }
    let mut first = [0.0; N];
    first[0] = 1.0;
    let (shares, slopes) = (solved(m, first)?, solved(m, light)?);
    let near = || found.iter().flatten();
    let (mut fit, mut kept, mut low, mut high) = (V3::ZERO, 0.0, V3::splat(f32::INFINITY), V3::ZERO);
    for q in near() {
        let h = (q.weight * q.row.iter().zip(&shares).map(|(a, b)| a * b).sum::<f64>()) as f32;
        fit += q.clean * h;
        kept += h * h * q.noise * (1.0 - q.company).max(0.0);
        (low, high) = (low.min(q.clean), high.max(q.clean));
    }
    let fit = fit.max(low).min(high);
    if !fit.is_finite() {
        return None;
    }
    let (mut sum, mut n) = (0.0, 0.0f32);
    for q in near().filter(|q| q.far2 <= 2) {
        (sum, n) = (sum + q.noise, n + 1.0);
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

/// Pixels of nothing on both sides of the rows, so that no neighbour has to be looked for.
const MARGIN: usize = 2 << (PASSES - 1);

/// One number per pixel, in rows with margins, whole fours of pixels.
struct Plane {
    list: Vec<f32>,
    row: usize,
    fours: usize,
}

impl Plane {
    fn new(width: usize, outside: f32, values: impl ExactSizeIterator<Item = f32>) -> Plane {
        let fours = width.div_ceil(4);
        let row = fours * 4 + 2 * MARGIN;
        let mut list = vec![outside; values.len() / width.max(1) * row];
        let mut values = values;
        for r in list.chunks_mut(row) {
            r.iter_mut().skip(MARGIN).take(width).zip(&mut values).for_each(|(a, b)| *a = b);
        }
        Plane { list, row, fours }
    }

    /// The pixels of row `y`, or those `dx` beside them.
    #[inline]
    fn fours(&self, y: usize, dx: i32) -> &[[f32; 4]] {
        let from = (y * self.row + MARGIN).saturating_add_signed(dx as isize);
        self.list.get(from..from + self.fours * 4).unwrap_or_default().as_chunks().0
    }

    fn rows_mut(&mut self) -> impl Iterator<Item = &mut [[f32; 4]]> {
        let n = self.fours * 4;
        self.list.chunks_mut(self.row).map(move |r| r.get_mut(MARGIN..MARGIN + n).unwrap_or_default().as_chunks_mut().0)
    }
}

/// What tells surfaces apart, by pixel: direction and whether it is the sky, which has none and
/// only mixes with itself; colour; distance.
struct Looks([Plane; 8]);

impl Looks {
    fn new(guide: &[Guide], width: usize) -> Looks {
        let one = |outside: f32, f: fn(&Guide) -> f32| Plane::new(width, outside, guide.iter().map(f));
        fn unit(g: &Guide) -> V3 {
            if g.normal.len2() < 0.01 { V3::ZERO } else { g.normal.unit_or(V3::ZERO) }
        }
        Looks([
            one(0.0, |g| unit(g).x),
            one(0.0, |g| unit(g).y),
            one(0.0, |g| unit(g).z),
            one(0.0, |g| if g.normal.len2() < 0.01 { 1.0 } else { 0.0 }),
            one(0.0, |g| g.albedo.x),
            one(0.0, |g| g.albedo.y),
            one(0.0, |g| g.albedo.z),
            one(f32::INFINITY, |g| g.depth),
        ])
    }

    /// The pixels `dx` beside those of a row.
    #[inline]
    fn row(&self, y: usize, dx: i32) -> [&[[f32; 4]]; 8] {
        self.0.each_ref().map(|p| p.fours(y, dx))
    }
}

/// How much two times four pixels look like one surface, 0..=1. `depth` is what a difference in
/// distance is divided by.
#[inline(always)]
fn alike(p: &[F4; 8], q: &[F4; 8], depth: F4) -> F4 {
    let n = (p[0] * q[0] + p[1] * q[1] + p[2] * q[2] + p[3] * q[3]).max(F4::splat(0.0)).min(F4::splat(1.0));
    let n2 = n * n;
    let n4 = n2 * n2;
    let n16 = n4 * n4 * n4 * n4;
    let same = n16 * n16 * n16;
    let dc = (p[4] - q[4]).abs().max((p[5] - q[5]).abs()).max((p[6] - q[6]).abs());
    same * (F4::splat(0.0) - (p[7] - q[7]).abs() * depth - dc * F4::splat(2.5)).exp()
}

/// The passes of the filter over light and its noise. Gives the light and how much company each
/// pixel had in the first pass, for the rows `part` and those that [`mended`] needs around them.
fn widened(
    light: impl ExactSizeIterator<Item = (V3, f32)> + Clone,
    guide: &[Guide],
    width: usize,
    part: &std::ops::Range<usize>,
) -> (Vec<V3>, Vec<f32>) {
    let height = guide.len() / width.max(1);
    let looks = Looks::new(guide, width);
    let slope = Plane::new(width, 0.0, guide.iter().map(|g| g.slope));
    let mut planes = [0, 1, 2, 3].map(|k| Plane::new(width, 0.0, light.clone().map(move |(c, v)| [c.x, c.y, c.z, v][k])));
    let mut calm = [0, 1].map(|_| Plane::new(width, 0.0, guide.iter().map(|_| 0.0)));
    let fours = slope.fours;
    let mut company = vec![[0f32; 4]; fours * height];
    let kernel = [0.375f32, 0.25, 0.0625];
    let mut next = vec![[F4::default(); 5]; fours * height];
    let looked = |r: &[&[[f32; 4]]; 8], x: usize| r.map(|p| F4::new(p[x]));
    for pass in 0..PASSES {
        let step = 1i32 << pass;
        // What nobody needs any more is left as it is.
        let needed = |more: usize| {
            let around = after(pass + 1) + more;
            part.start.saturating_sub(around)..part.end.saturating_add(around)
        };
        // Brightness and noise of single pixels are noisy themselves: differences are judged by
        // averages over the nearest pixels of the same surface.
        let (judged, made) = (needed(2 * step as usize), needed(0));
        rows(&mut next, fours, |y, out| {
            if !judged.contains(&y) {
                return;
            }
            out.fill([F4::default(); 5]);
            let own = looks.row(y, 0);
            for (dx, dy) in taps(y, height, 1).filter(|(dx, dy)| dx.abs() < 2 && dy.abs() < 2) {
                let near = F4::splat([1.0f32, 0.6][dx.unsigned_abs() as usize] * [1.0f32, 0.6][dy.unsigned_abs() as usize]);
                let other = y.saturating_add_signed(dy as isize);
                let (there, slope) = (looks.row(other, dx), slope.fours(y, 0));
                let [r, g, b, v] = planes.each_ref().map(|p| p.fours(other, dx));
                for (x, out) in out.iter_mut().enumerate() {
                    let p = looked(&own, x);
                    let depth = F4::splat(1.0) / (F4::new(slope[x]) * F4::splat(1.5) + F4::splat(0.004) * p[7] + F4::splat(1e-4));
                    let w = near * alike(&p, &looked(&there, x), depth);
                    let w = F4::splat(0.0).le(w).pick(w, F4::splat(0.0));
                    out[0] = out[0] + w * lum(F4::new(r[x]), F4::new(g[x]), F4::new(b[x]));
                    out[1] = out[1] + w * F4::new(v[x]);
                    out[2] = out[2] + w;
                }
            }
            let [r, g, b, v] = planes.each_ref().map(|p| p.fours(y, 0));
            for (x, out) in out.iter_mut().enumerate() {
                let some = F4::splat(1e-3).lt(out[2]);
                out[0] = some.pick(out[0] / out[2], lum(F4::new(r[x]), F4::new(g[x]), F4::new(b[x])));
                out[1] = some.pick(out[1] / out[2], F4::new(v[x]));
            }
        });
        for (k, p) in calm.iter_mut().enumerate() {
            for (to, from) in p.rows_mut().zip(next.chunks(fours)) {
                to.iter_mut().zip(from).for_each(|(a, b)| *a = b[k].array());
            }
        }
        rows(&mut next, fours, |y, out| {
            if !made.contains(&y) {
                return;
            }
            let own = looks.row(y, 0);
            let (lum, noise) = (calm[0].fours(y, 0), calm[1].fours(y, 0));
            let w0 = F4::splat(kernel[0] * kernel[0]);
            let [r, g, b, v] = planes.each_ref().map(|p| p.fours(y, 0));
            let mut totals = vec![(w0, F4::default()); fours];
            for (x, out) in out.iter_mut().enumerate() {
                *out = [F4::new(r[x]) * w0, F4::new(g[x]) * w0, F4::new(b[x]) * w0, F4::new(v[x]) * w0 * w0, F4::default()];
                let sure = F4::splat(LIGHT) * F4::new(noise[x]).max(F4::splat(0.0)).sqrt() + F4::splat(1e-4) + F4::splat(0.003) * F4::new(lum[x]);
                totals[x].1 = F4::splat(1.0) / sure;
            }
            for (dx, dy) in taps(y, height, step).filter(|t| *t != (0, 0)) {
                let k = F4::splat(kernel[dx.unsigned_abs() as usize] * kernel[dy.unsigned_abs() as usize]);
                let far = F4::splat(((dx * dx + dy * dy) as f32).sqrt() * step as f32 * 1.5);
                let (dx, other) = (dx * step, y.saturating_add_signed((dy * step) as isize));
                let (there, slope) = (looks.row(other, dx), slope.fours(y, 0));
                let [r, g, b, v] = planes.each_ref().map(|p| p.fours(other, dx));
                let light = calm[0].fours(other, dx);
                for (x, (out, (total, sure))) in out.iter_mut().zip(&mut totals).enumerate() {
                    let p = looked(&own, x);
                    let depth = F4::splat(1.0) / (F4::new(slope[x]) * far + F4::splat(0.004) * p[7] + F4::splat(1e-4));
                    let w = k * alike(&p, &looked(&there, x), depth);
                    let w = F4::splat(1e-6).le(w).pick(w, F4::splat(0.0));
                    out[4] = out[4] + w;
                    let w = w * (F4::splat(0.0) - (F4::new(lum[x]) - F4::new(light[x])).abs() * *sure).exp();
                    out[0] = out[0] + F4::new(r[x]) * w;
                    out[1] = out[1] + F4::new(g[x]) * w;
                    out[2] = out[2] + F4::new(b[x]) * w;
                    out[3] = out[3] + F4::new(v[x]) * w * w;
                    *total = *total + w;
                }
            }
            for (out, (total, _)) in out.iter_mut().zip(&totals) {
                let k = F4::splat(1.0) / *total;
                // Neighbours already share samples, so they are less certain than independent ones.
                *out = [out[0] * k, out[1] * k, out[2] * k, out[3] * F4::splat(SHARED) * k * k, out[4]];
            }
        });
        for (k, p) in planes.iter_mut().enumerate() {
            for (to, from) in p.rows_mut().zip(next.chunks(fours)) {
                to.iter_mut().zip(from).for_each(|(a, b)| *a = b[k].array());
            }
        }
        if pass == 0 {
            let k = F4::splat(1.0 / (1.0 - kernel[0] * kernel[0]));
            company.iter_mut().zip(&next).for_each(|(c, n)| *c = (n[4] * k).array());
        }
    }
    let unpadded = |r: usize| (0..width).map(move |x| (r * fours + x / 4, x % 4));
    let light = (0..height).flat_map(unpadded).map(|(i, k)| next.get(i).map_or(V3::ZERO, |n| V3::from([0, 1, 2].map(|c| n[c].array()[k])))).collect();
    let company = (0..height).flat_map(unpadded).map(|(i, k)| company.get(i).map_or(0.0, |c| c[k])).collect();
    (light, company)
}

#[inline(always)]
fn lum(r: F4, g: F4, b: F4) -> F4 {
    F4::splat(0.2126) * r + F4::splat(0.7152) * g + F4::splat(0.0722) * b
}

/// The places around a pixel of row `y` that the filter looks at, `step` pixels apart.
fn taps(y: usize, height: usize, step: i32) -> impl Iterator<Item = (i32, i32)> {
    (-2..=2i32)
        .filter(move |dy| y.checked_add_signed((dy * step) as isize).is_some_and(|y| y < height))
        .flat_map(|dy| (-2..=2i32).map(move |dx| (dx, dy)))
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
        assert!((0..film.counts.len()).filter(|&i| surface(&film, i).is_none()).count() >= 2);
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

    /// The noise may be removed band by band, by different workers.
    #[test]
    fn bands_make_the_same_picture() {
        let noise = |i: u32, k: u32| (i.wrapping_mul(2_654_435_761).wrapping_add(k.wrapping_mul(40_503)) >> 12) as f32 / (1u32 << 20) as f32;
        let (w, h) = (24u32, 3 * REACH);
        let pixel = |i: u32| {
            let side = f32::from(u8::from((i % w + i / w) % 37 < 19));
            let [r, g, b] = [0, 1, 2].map(|k| side * 0.5 + noise(i, k));
            [r, g, b, 0.1 * noise(i, 3), 0.3 + 0.5 * side, 0.5, 0.6, side, 0.0, 1.0 - side, 3.0 + side]
        };
        let all = Noisy { width: w as usize, pixels: (0..w * h).map(pixel).collect() };
        let whole = all.clone().cleaned(0..h as usize);
        let mut bands = Vec::new();
        for (from, to) in [(0, 5), (5, REACH + 9), (REACH + 9, h)] {
            let (first, end) = (from.max(REACH) - REACH, (to + REACH).min(h));
            let part = Noisy { width: w as usize, pixels: all.pixels[(first * w) as usize..(end * w) as usize].to_vec() };
            bands.extend(part.cleaned((from - first) as usize..(to - first) as usize));
        }
        assert!(whole == bands);
        assert!(whole.iter().zip(&all.pixels).any(|(a, b)| a.x != b[0]));
    }

    #[test]
    fn systems_are_solved() {
        let x = solved([[4.0, 1.0, 0.0], [1.0, 3.0, -1.0], [0.0, -1.0, 2.0]], [6.0, 4.0, 4.0]).unwrap();
        assert!(x.iter().zip([1.0, 2.0, 3.0]).all(|(a, b): (&f64, f64)| (a - b).abs() < 1e-12), "{x:?}");
        assert!(solved([[1.0, 1.0], [1.0, 1.0]], [1.0, 1.0]).is_none());
        assert!(solved([[f64::NAN]], [1.0]).is_none());
    }
}
