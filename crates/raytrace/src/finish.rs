//! After the picture is taken: its light is kept and made into a picture again whenever somebody
//! changes the grade, without tracing anything. What the film would have lost (a view too bright,
//! a corner too dark) is still there.
//!
//! [`Recipe`] turns a grade into numbers; [`Darkroom`] applies them here, `finish.wgsl` on the
//! card ([`card`]). Without a grade pictures never come this way: they are
//! what they always were.

mod auto;
pub mod card;
mod fast;
mod maps;
mod recipe;
mod strips;

use bidcad_doc::Grade3d;

use crate::denoise::rows;
use crate::math::V3;
use crate::tonemap;
pub(crate) use fast::half;
use fast::{full, log2, smooth};
use maps::{CELL, Small};
pub use recipe::{HEAD, Needs, Recipe, SIDE};
use recipe::{LIFT, STOPS};
pub use strips::{Shrink, Strips};

/// The light of a finished picture: exposed, balanced and without noise, but before the film.
/// Half floats: red, green, blue, and how much of the pixel shows something (the sky is 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub width: u32,
    pub height: u32,
    /// The first row that is held: not 0 where a picture comes in strips ([`Strips`]).
    first: u32,
    px: Vec<[u16; 4]>,
}

/// How much of a pixel shows something, from how far away it is on average (see [`crate::Film`]:
/// the sky is ten kilometres away).
pub(crate) fn covered(depth: f32) -> f32 {
    if depth.is_finite() { ((1.0 - depth * 1e-4) * 1.1).clamp(0.0, 1.0) } else { 0.0 }
}

impl Light {
    pub(crate) fn new(width: u32, height: u32, of: impl Fn(usize) -> (V3, f32) + Sync + Send) -> Light {
        let mut px = vec![[0u16; 4]; width as usize * height as usize];
        rows(&mut px, width as usize, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let (c, a) = of(y * width as usize + x);
                *o = [half(c.x), half(c.y), half(c.z), half(a.min(1.0))];
            }
        });
        Light { width, height, first: 0, px }
    }

    /// From eight bytes a pixel, as [`Light::bytes`] gives them and the card leaves them. `None`
    /// when there are not that many.
    pub fn from_bytes(width: u32, height: u32, bytes: &[u8]) -> Option<Light> {
        let (px, rest) = bytes.as_chunks::<8>();
        let n = u64::from(width) * u64::from(height);
        if n == 0 || !rest.is_empty() || px.len() as u64 != n {
            return None;
        }
        Some(Light { width, height, first: 0, px: px.iter().map(pixel).collect() })
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.px.iter().flatten().flat_map(|h| h.to_le_bytes()).collect()
    }

    fn px_at(&self, x: usize, y: usize) -> [u16; 4] {
        let y = y.wrapping_sub(self.first as usize);
        self.px.get(y.saturating_mul(self.width as usize).saturating_add(x)).copied().unwrap_or_default()
    }

    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        let [r, g, b, _] = self.px_at(x, y);
        [r, g, b].map(full)
    }

    /// The row after the last one that is held.
    fn end(&self) -> u32 {
        self.first + (self.px.len() / self.width.max(1) as usize) as u32
    }

    /// The same smaller, at most `side` pixels along its longer side: for a first look.
    pub fn small(&self, side: u32) -> Light {
        let (w, h) = (self.width, self.height);
        let side = side.max(1);
        if w.max(h) <= side {
            return self.clone();
        }
        let mut out = Shrink::new(w, h, side);
        out.take(&self.px);
        out.finish()
    }

    /// For a transparent background: what lies at an edge without the sky that shone through it.
    pub fn cut_out(&self) -> Light {
        Light { px: self.cut_rows(0..self.height), ..*self }
    }

    /// The same for some rows; two more on both sides make a difference to them.
    fn cut_rows(&self, part: std::ops::Range<u32>) -> Vec<[u16; 4]> {
        let (w, h) = (self.width as i64, self.height as i64);
        let near = |x: i64, y: i64, part: &dyn Fn(f32) -> bool| {
            let (mut s, mut n) = (V3::ZERO, 0.0f32);
            for (i, j) in (-2..=2).flat_map(|j| (-2..=2).map(move |i| (x + i, y + j))) {
                if (0..w).contains(&i) && (0..h).contains(&j) {
                    let c = self.px_at(i as usize, j as usize);
                    if part(full(c[3])) {
                        s += V3::from([c[0], c[1], c[2]].map(full));
                        n += 1.0;
                    }
                }
            }
            (n > 0.0).then(|| s * (1.0 / n))
        };
        let of = |x: i64, y: i64| {
            let c = self.px_at(x as usize, y as usize);
            let (a, own) = (full(c[3]), V3::from([c[0], c[1], c[2]].map(full)));
            // A thin twig has nothing solid beside it: what the sky leaves of it is its own.
            let clean = |solid: f32| {
                near(x, y, &|a| a >= solid)
                    .or_else(|| near(x, y, &|a| a <= 0.0).map(|sky| ((own - sky * (1.0 - a)) * (1.0 / a.max(0.1))).max(V3::ZERO)))
            };
            let c = if a <= 0.0 || a >= 0.98 { own } else { clean(0.98).unwrap_or(own) };
            [half(c.x), half(c.y), half(c.z), half(a.min(1.0))]
        };
        let mut out = vec![[0; 4]; (part.end.saturating_sub(part.start) as usize) * self.width as usize];
        rows(&mut out, self.width as usize, |y, row| {
            row.iter_mut().enumerate().for_each(|(x, o)| *o = of(x as i64, i64::from(part.start) + y as i64));
        });
        out
    }
}

fn pixel(b: &[u8; 8]) -> [u16; 4] {
    std::array::from_fn(|i| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]))
}

/// What a grade asks for, as one row of words for a driver of the card: which parts of a [`card::Plan`]
/// it needs (1 around, 2 small, 4 glow), then [`Recipe::words`]. Empty when it changes nothing, unless
/// it is wanted `always`.
pub fn recipe_words(g: &Grade3d, seed: u32, always: bool) -> Vec<u32> {
    let made = if always { Some(Recipe::always(g, seed)) } else { Recipe::new(g, seed) };
    let Some(r) = made else { return Vec::new() };
    let n = r.needs();
    let mut out = vec![u32::from(n.around) | u32::from(n.small) << 1 | u32::from(n.glow) << 2];
    out.extend(r.words());
    out
}

/// Makes pictures of one kept light.
pub struct Darkroom {
    light: Light,
    small: Option<Small>,
    around: Option<Small>,
    glow: Option<Small>,
}

impl Darkroom {
    pub fn new(light: Light) -> Darkroom {
        Darkroom { light, small: None, around: None, glow: None }
    }

    pub fn light(&self) -> &Light {
        &self.light
    }

    /// Make what a recipe needs of the surroundings; nothing is made twice.
    fn prepare(&mut self, needs: Needs) {
        if (needs.around || needs.small || needs.glow) && self.small.is_none() {
            self.small = Some(maps::small(&self.light));
        }
        let Some(small) = &self.small else { return };
        if needs.around && self.around.is_none() {
            self.around = Some(maps::around(small));
        }
        if needs.glow && self.glow.is_none() {
            self.glow = Some(maps::glow(small));
        }
    }

    /// The picture: rows from the top, sRGB, four bytes a pixel, opaque. `seed` changes the grain.
    pub fn picture(&mut self, g: &Grade3d, seed: u32) -> Vec<u8> {
        let r = self.recipe(g, seed);
        self.bytes_of(r.as_ref(), 0..self.light.height).into_flattened()
    }

    /// What a grade does, with what it needs of the surroundings made.
    fn recipe(&mut self, g: &Grade3d, seed: u32) -> Option<Recipe> {
        let r = Recipe::new(g, seed);
        if let Some(r) = &r {
            self.prepare(r.needs());
        }
        r
    }

    /// Some rows of the picture; one more on both sides makes a difference to them.
    fn bytes_of(&self, r: Option<&Recipe>, part: std::ops::Range<u32>) -> Vec<[u8; 4]> {
        let w = self.light.width as usize;
        let mut out = vec![[0u8; 4]; part.end.saturating_sub(part.start) as usize * w];
        rows(&mut out, w, |y, row| {
            let y = part.start as usize + y;
            match r {
                None => row.iter_mut().enumerate().for_each(|(x, o)| *o = tonemap::curve(V3::from(self.light.at(x, y)), 1.0)),
                Some(r) => self.row(r, y, &mut |x, c| {
                    if let Some(o) = row.get_mut(x) {
                        let [r, g, b] = c.map(|v| (v * 255.0 + 0.5) as u8);
                        *o = [r, g, b, 255];
                    }
                }),
            }
        });
        out
    }

    /// The same finer, 65535 the brightest, with what shows something in the fourth number: for
    /// files that keep more than a screen shows.
    pub fn deep(&mut self, g: &Grade3d, seed: u32) -> Vec<[u16; 4]> {
        let r = self.recipe(g, seed);
        self.deep_of(r.as_ref(), 0..self.light.height)
    }

    fn deep_of(&self, r: Option<&Recipe>, part: std::ops::Range<u32>) -> Vec<[u16; 4]> {
        let w = self.light.width as usize;
        let mut out = vec![[0u16; 4]; part.end.saturating_sub(part.start) as usize * w];
        rows(&mut out, w, |y, row| {
            let y = part.start as usize + y;
            let mut put = |x: usize, c: [f32; 3]| {
                if let Some(o) = row.get_mut(x) {
                    let [r, g, b] = c.map(|v| (v * 65535.0 + 0.5) as u16);
                    *o = [r, g, b, (full(self.light.px_at(x, y)[3]).min(1.0) * 65535.0 + 0.5) as u16];
                }
            };
            match r {
                Some(r) => self.row(r, y, &mut put),
                None => (0..w).for_each(|x| put(x, tonemap::film(V3::from(self.light.at(x, y)), 1.0).map(fast::encode).into())),
            }
        });
        out
    }

    /// Exposure and white for this picture: what "Automatic" sets, as a grade with nothing else.
    pub fn automatic(&self) -> Grade3d {
        auto::automatic(&self.light)
    }

    /// A grade with what [`Darkroom::automatic`] finds added to it.
    pub fn corrected(&self, g: &Grade3d) -> Grade3d {
        let (mut out, found) = (g.clone(), self.automatic());
        for a in bidcad_doc::ADJUSTMENTS.iter().filter(|a| a.plain == 0.0) {
            out.set(a.key, out.get(a.key).unwrap_or(0.0) + found.get(a.key).unwrap_or(0.0));
        }
        out
    }

    /// Brightness of the pixel in stops, of the light as it is kept.
    #[inline(always)]
    fn stops(&self, x: isize, y: isize) -> f32 {
        let (w, h) = (self.light.width as isize, self.light.height as isize);
        maps::stops(maps::lum(self.light.at(x.clamp(0, w - 1) as usize, y.clamp(0, h - 1) as usize)))
    }

    /// One row of the picture, colours from 0 to 1.
    fn row(&self, r: &Recipe, y: usize, put: &mut dyn FnMut(usize, [f32; 3])) {
        let [m0, m1, m2, [sharp, soft, glow, corners], [grain, seed, ..], _] = r.head;
        let (w, h) = (self.light.width as usize, self.light.height as usize);
        let needs = r.needs();
        let around = self.around.as_ref().filter(|_| needs.around);
        let small = self.small.as_ref().filter(|_| soft > 0.0);
        let rings = self.glow.as_ref().filter(|_| glow > 0.0);
        let (highlights, shadows, stops) = (m1[3], m2[3], m0[3]);
        let cell = |v: usize, size: usize| (v as f32 + 0.5) / size as f32 - 0.5;
        // From the middle of the picture to a corner is 1.
        let out = |v: usize, n: usize| (2.0 * v as f32 + 1.0 - n as f32) / ((w * w + h * h) as f32).sqrt();
        let v2 = out(y, h) * out(y, h);
        let from = y.saturating_sub(self.light.first as usize) * w;
        let Some(line) = self.light.px.get(from..from + w) else { return };
        for (x, l) in line.iter().enumerate() {
            let mut c = [full(l[0]), full(l[1]), full(l[2])];
            let far = out(x, w) * out(x, w) + v2;
            let mut gain = 0.0;
            if let Some(a) = around {
                let own = maps::stops(maps::lum(c));
                let [k, add, ..] = a.at(cell(x, 2 * CELL), cell(y, 2 * CELL));
                let base = k * own + add;
                if highlights != 0.0 || shadows != 0.0 {
                    gain += local(base + stops, highlights, shadows);
                }
                if sharp > 0.0 {
                    let (i, j) = (x as isize, y as isize);
                    let near = 0.25 * own
                        + 0.125 * (self.stops(i - 1, j) + self.stops(i + 1, j) + self.stops(i, j - 1) + self.stops(i, j + 1))
                        + 0.0625 * (self.stops(i - 1, j - 1) + self.stops(i + 1, j - 1) + self.stops(i - 1, j + 1) + self.stops(i + 1, j + 1));
                    gain += (sharp * (1.6 * (own - near) + 0.12 * (own - base))).clamp(-0.6, 0.45);
                }
            }
            if let Some(s) = small {
                let b = s.at(cell(x, CELL), cell(y, CELL));
                let k = soft * (0.22 + 0.6 * far);
                c = std::array::from_fn(|i| c[i] + (b[i] - c[i]) * k);
            }
            if let Some(s) = rings {
                let b = s.at(cell(x, CELL), cell(y, CELL));
                c = std::array::from_fn(|i| c[i] + b[i] * glow * 0.5);
            }
            if corners != 0.0 {
                gain -= 1.5 * corners * smooth(0.1, 1.15, far);
            }
            let k = if gain == 0.0 { 1.0 } else { fast::exp2(gain) };
            let [a, b, d] = c;
            let c = [m0, m1, m2].map(|m| ((m[0] * a + m[1] * b + m[2] * d) * k).max(0.0));
            let mut c = look_up(&r.cube, c);
            if grain > 0.0 {
                let l = maps::lum(c);
                let n = grain * 0.11 * noise(x as u32, y as u32, seed as u32) * (0.35 + 2.6 * l * (1.0 - l));
                c = c.map(|v| (v + n).clamp(0.0, 1.0));
            }
            put(x, c);
        }
    }
}

/// Stops that bright and dark parts change by, from the light around in stops.
#[inline(always)]
fn local(base: f32, highlights: f32, shadows: f32) -> f32 {
    let bend = |x: f32| x * x / (x + 0.8);
    let bright = (base + 0.6).max(0.0);
    let dark = (-1.6 - base).max(0.0);
    let up = if highlights > 0.0 { 0.5 * bend(bright).min(2.0) } else { 0.95 * bend(bright) };
    highlights * up + shadows * 0.6 * bend(dark).min(3.6)
}

/// A colour of the cube between its places: along the edges between darkest and strongest
/// channel, so that greys stay grey.
#[inline(always)]
fn look_up(cube: &[[f32; 3]], c: [f32; 3]) -> [f32; 3] {
    const TOP: f32 = (SIDE - 1) as f32;
    let p = c.map(|x| (log2(1.0 + LIFT * x) * (TOP / STOPS)).min(TOP - 1e-3));
    let i = p.map(|p| p as usize);
    let f: [f32; 3] = std::array::from_fn(|k| p[k] - i[k] as f32);
    const STEP: [usize; 3] = [1, SIDE, SIDE * SIDE];
    let first = i[0] + i[1] * STEP[1] + i[2] * STEP[2];
    // The channels by how far they are between two places, the furthest first.
    let (a, b, c) = if f[0] >= f[1] {
        if f[1] >= f[2] {
            (0, 1, 2)
        } else if f[0] >= f[2] {
            (0, 2, 1)
        } else {
            (2, 0, 1)
        }
    } else if f[0] >= f[2] {
        (1, 0, 2)
    } else if f[1] >= f[2] {
        (1, 2, 0)
    } else {
        (2, 1, 0)
    };
    let at = |i: usize| cube.get(i).copied().unwrap_or_default();
    let (p0, p1, p2, p3) = (at(first), at(first + STEP[a]), at(first + STEP[a] + STEP[b]), at(first + STEP[0] + STEP[1] + STEP[2]));
    let (w0, w1, w2, w3) = (1.0 - f[a], f[a] - f[b], f[b] - f[c], f[c]);
    std::array::from_fn(|k| p0[k] * w0 + p1[k] * w1 + p2[k] * w2 + p3[k] * w3)
}

/// Grain of film: from -1 to 1, most near 0, a little larger than a pixel.
#[inline(always)]
fn noise(x: u32, y: u32, seed: u32) -> f32 {
    let one = |x: u32, y: u32| {
        let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ seed.wrapping_mul(0xc2b2_ae3d);
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
        h ^= h >> 15;
        ((h & 0xffff) as f32 + (h >> 16) as f32) * (1.0 / 65535.0) - 1.0
    };
    0.55 * one(x, y) + 0.25 * (one(x + 1, y) + one(x, y + 1)) + 0.12 * one(x + 1, y + 1)
}

#[cfg(test)]
mod tests {
    use bidcad_doc::ADJUSTMENTS;
    use bidcad_scene::picture_looks::LOOKS;

    use super::*;
    use crate::math::v3;

    /// A room: grey walls from dark to white, wood, a window with a bright view, a lamp.
    fn room() -> Light {
        let (w, h) = (160u32, 96u32);
        Light::new(w, h, |i| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let k = x as f32 / w as f32;
            let c = match (x, y) {
                (100..140, 20..60) => v3(5.0, 6.0, 8.0) * if (x / 5 + y / 5) % 2 == 0 { 1.0 } else { 0.5 },
                (20..26, 20..24) => v3(40.0, 30.0, 18.0),
                (_, 70..) => v3(0.4, 0.22, 0.1) * (0.2 + k),
                _ => V3::splat(0.02 + 0.85 * k),
            };
            (c, if x > 150 { 0.0 } else { 1.0 })
        })
    }

    fn at(p: &[u8], x: usize, y: usize) -> [i32; 3] {
        std::array::from_fn(|i| i32::from(p[(y * 160 + x) * 4 + i]))
    }

    fn with(key: &str, v: f64) -> Grade3d {
        let mut g = Grade3d::default();
        assert!(g.set(key, v));
        g
    }

    #[test]
    fn nothing_set_is_the_film_and_next_to_nothing_is_next_to_it() {
        let light = room();
        let mut d = Darkroom::new(light.clone());
        let plain = d.picture(&Grade3d::default(), 0);
        for (p, l) in plain.as_chunks::<4>().0.iter().zip(&light.px) {
            assert_eq!(*p, tonemap::curve(v3(full(l[0]), full(l[1]), full(l[2])), 1.0));
        }
        // What the cube does to the film's curve is less than a step of a screen.
        let near = d.picture(&with("exposure", 0.01), 0);
        let most = plain.iter().zip(&near).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most <= Some(2), "{most:?}");
        assert!(plain.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn every_number_does_what_it_says() {
        let mut d = Darkroom::new(room());
        let plain = d.picture(&Grade3d::default(), 0);
        let mut of = |key: &str, v: f64| d.picture(&with(key, v), 0);
        let (wall, dark, wood, view, lamp) = ((90, 10), (6, 10), (80, 85), (122, 42), (23, 22));
        let sum = |p: &[u8], (x, y): (usize, usize)| at(p, x, y).iter().sum::<i32>();
        assert!(sum(&of("exposure", 1.0), wall) > sum(&plain, wall) + 60);
        assert!(sum(&of("exposure", -1.0), wall) < sum(&plain, wall) - 60);
        // A window comes back, the room stays.
        let back = of("highlights", -80.0);
        assert!(
            sum(&back, view) < sum(&plain, view) - 35 && (sum(&back, wall) - sum(&plain, wall)).abs() < 12,
            "{:?} {:?} {:?} {:?}",
            at(&back, 122, 42),
            at(&plain, 122, 42),
            at(&back, 90, 10),
            at(&plain, 90, 10)
        );
        let open = of("shadows", 80.0);
        assert!(
            sum(&open, dark) > sum(&plain, dark) + 25 && (sum(&open, (140, 10)) - sum(&plain, (140, 10))).abs() < 6,
            "{:?} {:?}",
            at(&open, 6, 10),
            at(&plain, 6, 10)
        );
        let hard = of("contrast", 60.0);
        assert!(sum(&hard, dark) < sum(&plain, dark) && sum(&hard, (148, 10)) > sum(&plain, (148, 10)));
        assert!(sum(&of("blacks", 60.0), dark) > sum(&plain, dark) && sum(&of("blacks", -60.0), dark) < sum(&plain, dark));
        assert!(sum(&of("whites", 60.0), (148, 10)) > sum(&plain, (148, 10)));
        let warm = at(&of("temperature", 60.0), wall.0, wall.1);
        assert!(warm[0] > warm[1] && warm[1] > warm[2] + 10, "{warm:?}");
        let cool = at(&of("temperature", -60.0), wall.0, wall.1);
        assert!(cool[2] > cool[0] + 15, "{cool:?}");
        let pink = at(&of("tint", 60.0), wall.0, wall.1);
        assert!(pink[0] > pink[1] + 5 && pink[2] > pink[1] + 5, "{pink:?}");
        let grey = at(&of("saturation", -100.0), wood.0, wood.1);
        assert!(grey[0].abs_diff(grey[1]) <= 1 && grey[1].abs_diff(grey[2]) <= 1, "{grey:?}");
        let spread = |c: [i32; 3]| c[0] - c[2];
        assert!(spread(at(&of("saturation", 60.0), wood.0, wood.1)) > spread(at(&plain, wood.0, wood.1)) + 8);
        assert!(spread(at(&of("vibrance", -60.0), wood.0, wood.1)) < spread(at(&plain, wood.0, wood.1)));
        // Light spreads round the lamp; the corners get darker.
        assert!(sum(&of("glow", 100.0), (30, 24)) > sum(&plain, (30, 24)) + 9);
        let vignette = of("vignette", 100.0);
        assert!(sum(&vignette, (158, 1)) < sum(&plain, (158, 1)) - 40 && sum(&vignette, (80, 48)) == sum(&plain, (80, 48)));
        // The edge of the window is clearer or softer.
        let edge = |p: &[u8]| sum(p, (100, 40)) - sum(p, (99, 40));
        assert!(edge(&of("sharpness", 100.0)) > edge(&plain) && edge(&of("softness", 100.0)) < edge(&plain));
        assert!(of("grain", 50.0) != plain && sum(&plain, lamp) > 720, "{}", sum(&plain, lamp));
        let two = |d: &mut Darkroom, s| d.picture(&with("grain", 50.0), s);
        assert!(two(&mut d, 1) != two(&mut d, 2) && two(&mut d, 1) == two(&mut d, 1));
    }

    #[test]
    fn curves_and_colours_of_dark_and_bright() {
        let mut d = Darkroom::new(room());
        let g = Grade3d { curve: vec![[0.0, 0.2], [1.0, 0.8]], ..Grade3d::default() };
        let p = d.picture(&g, 0);
        assert!(p.chunks(4).all(|p| p[..3].iter().all(|v| (50..=205).contains(v))));
        let split = Grade3d {
            shadows_color: [0.1, 0.3, 0.9],
            shadows_amount: 80.0,
            lights_color: [1.0, 0.7, 0.3],
            lights_amount: 80.0,
            ..Grade3d::default()
        };
        let p = d.picture(&split, 0);
        let (dark, light) = (at(&p, 14, 10), at(&p, 120, 10));
        assert!(dark[2] > dark[0] + 10 && light[0] > light[2] + 10, "{dark:?} {light:?}");
        // Light that no screen shows stays white.
        assert!(at(&p, 23, 22).iter().all(|v| *v > 246), "{:?}", at(&p, 23, 22));
    }

    #[test]
    fn looks_do_not_clip_walls_and_keep_greys_in_order() {
        let mut d = Darkroom::new(room());
        for l in &LOOKS {
            let p = d.picture(&Grade3d { look: l.name.into(), ..Grade3d::default() }, 0);
            let row: Vec<i32> = (0..100).map(|x| at(&p, x, 10).iter().sum()).collect();
            assert!(row.windows(2).all(|w| w[1] >= w[0] - 3), "{}: {row:?}", l.name);
            let white = at(&p, 148, 10);
            assert!(white.iter().all(|v| *v < 254) && white.iter().sum::<i32>() > 3 * 185, "{}: {white:?}", l.name);
        }
    }

    #[test]
    fn looks_do_not_clip_skin() {
        // Linear, from dark to pale, each from two stops under to one stop over a good exposure.
        let skins = [v3(0.069, 0.025, 0.014), v3(0.205, 0.084, 0.041), v3(0.392, 0.178, 0.082), v3(0.631, 0.356, 0.212), v3(0.847, 0.584, 0.434)];
        let light = Light::new(80, 50, |i| (skins[(i / 80 / 10) % 5] * fast::exp2((i % 80 / 10) as f32 * 3.0 / 7.0 - 2.0), 1.0));
        let mut d = Darkroom::new(light);
        for l in &LOOKS {
            let p = d.picture(&Grade3d { look: l.name.into(), ..Grade3d::default() }, 0);
            for skin in 0..5 {
                let row: Vec<[i32; 3]> = (0..8).map(|x| std::array::from_fn(|i| i32::from(p[((skin * 10 + 5) * 80 + x * 10 + 5) * 4 + i]))).collect();
                assert!(row.iter().flatten().all(|v| *v < 254), "{} clips skin {skin}: {row:?}", l.name);
                assert!(row.windows(2).all(|w| w[1][1] > w[0][1] && w[1][0] >= w[0][0]), "{}: skin {skin} loses its tones: {row:?}", l.name);
                // (In the dark a look for the night may be blue; a face that is lit may not.)
                let mut lit = row.iter().skip(4);
                assert!(l.name.contains("white") || lit.all(|c| c[0] > c[2]), "{}: skin {skin} is blue: {row:?}", l.name);
            }
        }
    }

    #[test]
    fn looks_do_what_their_names_say() {
        // A white wall in the shade of a room, and the bright sky in its window.
        let mut d = Darkroom::new(Light::new(80, 60, |i| (if i % 80 < 40 { v3(0.30, 0.27, 0.22) } else { v3(1.6, 1.7, 1.9) }, 1.0)));
        let mut of = |look: &str| -> [[i32; 3]; 2] {
            let p = d.picture(&Grade3d { look: look.into(), ..Grade3d::default() }, 0);
            [20, 60].map(|x| std::array::from_fn(|i| i32::from(p[(30 * 80 + x) * 4 + i])))
        };
        let ([plain, _], [bright, window]) = (of(""), of("real estate bright"));
        assert!((0..3).all(|i| bright[i] > plain[i] + 30), "{plain:?} {bright:?}");
        assert!(window.iter().all(|v| *v < 254), "{window:?}");
        // The two looks of the night are told apart at a glance: one is blue, one is pink.
        let ([blue, _], [neon, _]) = (of("blue hour"), of("neon night"));
        assert!(blue[2] > blue[0] + 5 && neon[0] > neon[2] + 15 && neon[0] > blue[0] + 30, "{blue:?} {neon:?}");
    }

    #[test]
    fn automatic_leaves_white_walls_white_under_a_green_sky() {
        // More than half is a greenish evening sky, the rest a white wall with a trace of it.
        let light = Light::new(80, 60, |i| (if i < 2800 { v3(0.80, 0.86, 0.66) } else { v3(0.44, 0.48, 0.42) }, 1.0));
        let d = Darkroom::new(light.clone()).automatic();
        assert!(d.tint.abs() <= 12.0, "{d:?}");
        let p = Darkroom::new(light).picture(&d, 0);
        let wall: [i32; 3] = std::array::from_fn(|i| i32::from(p[(55 * 80 + 40) * 4 + i]));
        assert!(wall[0] - wall[1] < 6 && wall[2] - wall[1] < 6, "{wall:?}");
    }

    #[test]
    fn automatic_brightens_the_dark_and_whitens_the_yellow() {
        let light = |k: V3| Light::new(80, 60, |i| (k * (0.1 + 0.9 * (i % 80) as f32 / 80.0), 1.0));
        let dark = Darkroom::new(light(V3::splat(0.12))).automatic();
        assert!(dark.exposure > 0.5 && dark.temperature == 0.0, "{dark:?}");
        let bright = Darkroom::new(light(V3::splat(3.0))).automatic();
        assert!(bright.exposure < -0.4, "{bright:?}");
        let yellow = light(v3(0.8, 0.66, 0.42));
        let g = Darkroom::new(yellow.clone()).automatic();
        assert!(g.temperature < -10.0, "{g:?}");
        let of = |g: &Grade3d| at80(&Darkroom::new(yellow.clone()).picture(g, 0));
        let (before, after) = (of(&Grade3d::default()), of(&g));
        assert!(after[0] - after[2] < (before[0] - before[2]) * 2 / 3, "{before:?} {after:?}");
        assert!(Darkroom::new(light(V3::ZERO)).automatic().is_plain());
    }
    fn at80(p: &[u8]) -> [i32; 3] {
        std::array::from_fn(|i| i32::from(p[(30 * 80 + 60) * 4 + i]))
    }

    #[test]
    fn hostile_light_and_extremes_make_a_picture() {
        let bad = Light::new(9, 5, |i| (v3([f32::NAN, f32::INFINITY, -1.0, 1e30][i % 4], 1e-40, i as f32), f32::NAN));
        let mut d = Darkroom::new(bad);
        for a in &ADJUSTMENTS {
            for v in [a.min, a.max] {
                assert_eq!(d.picture(&with(a.key, v), u32::MAX).len(), 9 * 5 * 4);
            }
        }
        let mut all = Grade3d { curve: vec![[0.0, 1.0], [0.001, 0.0], [1.0, 0.0]], look: "neon night".into(), ..Grade3d::default() };
        for low in [true, false] {
            for a in &ADJUSTMENTS {
                all.set(a.key, if low { a.min } else { a.max });
            }
            assert_eq!(d.deep(&all, 7).len(), 45);
            let r = Recipe::new(&all, 7).unwrap();
            assert!(r.cube.iter().flatten().all(|v| (0.0..=1.0).contains(v)) && r.head.iter().flatten().all(|v| v.is_finite()));
            assert_eq!(r.words().len(), (HEAD * 2 + SIDE.pow(3)) * 2);
        }
        assert!(
            Light::from_bytes(3, 3, &[0; 71]).is_none()
                && Light::from_bytes(u32::MAX, u32::MAX, &[]).is_none()
                && Light::from_bytes(0, 0, &[]).is_none()
        );
        let any: Vec<u8> = (0..72u32).map(|i| (i * 199 % 256) as u8).collect();
        assert_eq!(Darkroom::new(Light::from_bytes(3, 3, &any).unwrap()).picture(&all, 0).len(), 36);
    }

    #[test]
    fn small_and_deep_are_of_the_same_picture() {
        let mut d = Darkroom::new(room());
        assert_eq!(Light::from_bytes(160, 96, &d.light().bytes()).as_ref(), Some(d.light()));
        let g = Grade3d { look: "cinema".into(), ..Grade3d::default() };
        let (p, deep) = (d.picture(&g, 0), d.deep(&g, 0));
        for (a, b) in p.as_chunks::<4>().0.iter().zip(&deep) {
            assert!((0..3).all(|i| (f32::from(a[i]) - f32::from(b[i]) / 257.0).abs() <= 0.51));
        }
        assert_eq!((deep[0][3], deep[159][3]), (65535, 0));
        let s = d.light().small(40);
        assert_eq!((s.width, s.height), (40, 24));
        let p = Darkroom::new(s).picture(&Grade3d::default(), 0);
        assert!((i32::from(p[(2 * 40 + 20) * 4]) - at(&d.picture(&Grade3d::default(), 0), 82, 10)[0]).abs() < 6);
        assert_eq!(d.light().small(5000).width, 160);
    }
}
