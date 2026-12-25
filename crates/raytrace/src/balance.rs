//! What a photographer does with the light of a finished picture before it is exposed.
//!
//! **White balance.** The eye takes the light of a room for white, a camera has to be told. The
//! colour of the light is measured on everything in the picture with the colour of the things
//! divided out, and part of it is taken away: white walls look white, lamplight stays a little
//! warm. A room by day has two lights, that of its lamps and that behind its windows, so the
//! bright parts of the picture are measured and corrected by themselves. In the open only a
//! small part is corrected: an evening sun is meant to be golden.
//!
//! **Even light.** A garden seen through a window is many times brighter than the room. Its
//! overall brightness is brought closer to the room's while its own contrast is kept, as when two
//! exposures are laid over each other. What counts as overall is a blur that stops at large steps
//! of brightness (a *bilateral grid*: averages over place and brightness together), so nothing
//! gets a halo.

use bidcad_scene::pattern::det::{exp, ln};

use crate::math::V3;
use crate::tonemap::Seen;

/// How much brighter than the room (as a logarithm) the view out of its windows is on average,
/// and the share of more than that which is taken away.
const VIEW: f32 = 0.45;
const VIEW_TAKEN: f32 = 0.9;
/// How much brighter than the picture's middle (as a logarithm) a part may be untouched.
const FREE: f32 = 0.9;
/// Share of the brightness beyond that which is taken away.
const TAKEN: f32 = 0.55;
/// From where to where, as a logarithm above the middle, a part belongs to the bright light.
const OTHER: (f32, f32) = (1.0, 2.0);
/// Share of the correction made in the open.
const OPEN: f32 = 0.35;
/// Strongest correction of a channel, against one coloured lamp in the dark.
const MOST: f32 = 6.0;
/// Cells of the grid along the longer side of the picture, and per unit of the logarithm.
const CELLS: usize = 28;
const STEPS: f32 = 1.4;
/// Range of brightness told apart, as a logarithm around the middle.
const RANGE: f32 = 9.0;

pub(crate) struct Settings {
    /// Share of the light's colour taken away, 0..=1.
    pub white: f32,
    /// Bring bright views closer to the room.
    pub even: bool,
    pub indoors: bool,
}

/// The correction of a picture: the same numbers for every pixel, whichever part of the picture is there.
pub(crate) struct Balance(Option<Found>);

struct Found {
    around: Around,
    gains: (V3, V3),
    /// What the view as a whole loses, so that it keeps its own contrast.
    view: f32,
    /// It is known what is outside, and there is a room left.
    known: bool,
    even: bool,
}

fn share(outside: f32) -> f32 {
    if outside.is_finite() { outside.clamp(0.0, 1.0) } else { 0.0 }
}

fn bright(above: f32) -> f32 {
    let t = ((above - OTHER.0) / (OTHER.1 - OTHER.0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Balance {
    /// Measure every `step`-th pixel of every `step`-th row, `width` of them in a row; and their light corrected.
    pub(crate) fn measure(seen: &[Seen], width: usize, step: usize, s: &Settings) -> (Balance, Vec<V3>) {
        let white = if s.white.is_finite() { s.white.clamp(0.0, 1.0) } else { 0.0 } * if s.indoors { 1.0 } else { OPEN };
        let as_it_is = || (Balance(None), seen.iter().map(|p| p.light).collect());
        if white <= 0.0 && !s.even {
            return as_it_is();
        }
        let mean = seen.iter().map(|p| f64::from(share(p.outside))).sum::<f64>() / seen.len().max(1) as f64;
        let known = mean > 1e-4 && mean < 0.9;
        let Some(around) = Around::new(seen, width, step, |p| !known || share(p.outside) < 0.5) else { return as_it_is() };
        let middle = around.middle;
        let base: Vec<f32> = seen.iter().enumerate().map(|(i, p)| around.of(i % width * step, i / width * step, p.light)).collect();
        let part: Vec<f32> = seen.iter().zip(&base).map(|(p, b)| if known { share(p.outside) } else { bright(b - middle) }).collect();
        let gains = if white > 0.0 {
            let (near, far) = colors(seen, &part);
            // Without light of its own a part follows the rest.
            let near = near.or(far).unwrap_or(V3::ONE);
            (gain(near, white), gain(far.unwrap_or(near), white))
        } else {
            (V3::ONE, V3::ONE)
        };
        let view = if known {
            let (sum, n) = base.iter().zip(&part).fold((0.0, 0.0), |s, (b, w)| (s.0 + f64::from(b * w), s.1 + f64::from(*w)));
            VIEW_TAKEN * ((sum / n) as f32 - middle - VIEW).max(0.0)
        } else {
            0.0
        };
        let found = Found { around, gains, view, known, even: s.even };
        let after = seen.iter().zip(base.iter().zip(&part)).map(|(p, (b, part))| found.corrected(p.light, *b, *part)).collect();
        (Balance(Some(found)), after)
    }

    /// The light of a pixel of the whole picture, corrected.
    pub(crate) fn apply(&self, x: usize, y: usize, light: V3, outside: f32) -> V3 {
        let Some(f) = &self.0 else { return light };
        let base = f.around.of(x, y, light);
        f.corrected(light, base, if f.known { share(outside) } else { bright(base - f.around.middle) })
    }
}

impl Found {
    fn corrected(&self, light: V3, base: f32, part: f32) -> V3 {
        let out = light * self.gains.0.lerp(self.gains.1, part);
        if !self.even {
            return out;
        }
        // (Begins gently.)
        let over = (base - self.around.middle - FREE).max(0.0);
        let over = TAKEN * over * over / (over + 0.4);
        out * exp(-if self.known { self.view * part + over * (1.0 - part) } else { over })
    }
}

/// What takes away a share of a light's colour and keeps its brightness.
fn gain(light: V3, share: f32) -> V3 {
    let g = light.map(|x| exp(-share * ln(x.max(1e-4))).clamp(1.0 / MOST, MOST));
    g * (light.lum() / (light * g).lum().max(1e-6))
}

/// The colour (brightness 1) of the light in the two parts of the picture; `part`: how much of a
/// pixel belongs to the second.
fn colors(pixels: &[Seen], part: &[f32]) -> (Option<V3>, Option<V3>) {
    let mut sums = [(V3::ZERO, 0.0f32); 2];
    let mut n = 0.0f32;
    for (p, k) in pixels.iter().zip(part) {
        n += 1.0;
        let Some(own) = p.surface else { continue };
        // Dark surfaces show reflections rather than the light on them.
        if own.max_part() < 0.06 || own.min_part() < 0.01 {
            continue;
        }
        let l = V3::from([p.light.x / own.x, p.light.y / own.y, p.light.z / own.z]);
        let brightness = l.lum();
        if !(brightness > 1e-9 && brightness.is_finite()) {
            continue;
        }
        // Every pixel counts alike, however bright; saturated colours hide the light's own.
        let (chroma, certain) = (l * (1.0 / brightness), own.min_part() / own.max_part());
        for (s, w) in sums.iter_mut().zip([1.0 - k, *k]) {
            s.0 += chroma * (w * certain);
            s.1 += w * certain;
        }
    }
    let [near, far] = sums.map(|(c, w)| (w > n * 0.004 && w > 0.0).then(|| c * (1.0 / w)));
    (near, far)
}

/// The logarithm of the brightness around the pixels, not across large steps of brightness.
struct Around {
    /// That of the picture's middle.
    middle: f32,
    /// Pixels of the picture along a cell.
    cell: f32,
    size: [usize; 3],
    grid: Vec<(f32, f32)>,
}

fn log(l: f32) -> f32 {
    if l.is_finite() { ln(l.max(1e-12)) } else { 0.0 }
}

impl Around {
    /// The middle is that of the pixels that `count`.
    fn new(pixels: &[Seen], width: usize, step: usize, count: impl Fn(&Seen) -> bool) -> Option<Around> {
        let mut order: Vec<f32> = pixels.iter().filter(|p| p.light.lum() > 0.0 && count(p)).map(|p| log(p.light.lum())).collect();
        if order.is_empty() || width == 0 {
            return None;
        }
        order.sort_unstable_by(f32::total_cmp);
        let (a, b) = (order.len() / 10, order.len() - order.len() / 4);
        let part = order.get(a..b.max(a + 1)).unwrap_or(&order);
        let middle = part.iter().map(|x| f64::from(*x)).sum::<f64>() as f32 / part.len() as f32;
        drop(order);

        let height = pixels.len().div_ceil(width);
        let cell = (width.max(height) as f32 / CELLS as f32).max(1.0);
        let size = [(width as f32 / cell) as usize + 2, (height as f32 / cell) as usize + 2, (2.0 * RANGE * STEPS) as usize + 2];
        let mut out = Around { middle, cell: cell * step as f32, size, grid: vec![(0.0, 0.0); size.iter().product()] };
        for (i, p) in pixels.iter().enumerate() {
            let l = p.light.lum();
            if l > 0.0 {
                let l = log(l);
                for (c, w) in out.corners(i % width * step, i / width * step, l) {
                    if let Some(g) = out.grid.get_mut(c) {
                        *g = (g.0 + w * (l - middle), g.1 + w);
                    }
                }
            }
        }
        out.blur();
        Some(out)
    }

    /// The eight cells around a value and its share of each.
    fn corners(&self, x: usize, y: usize, l: f32) -> [(usize, f32); 8] {
        // The cell a value falls in and its share of the next one.
        let split = |v: f32, n: usize| {
            let v = v.clamp(0.0, n as f32 - 1.001);
            (v as usize, v - v.floor())
        };
        let [nx, ny, nz] = self.size;
        let (x, y) = (split(x as f32 / self.cell, nx), split(y as f32 / self.cell, ny));
        let z = split((l - self.middle + RANGE).clamp(0.0, 2.0 * RANGE) * STEPS, nz);
        std::array::from_fn(|k| {
            let part = |(v, t): (usize, f32), bit: usize| if k >> bit & 1 == 1 { (v + 1, t) } else { (v, 1.0 - t) };
            let (x, y, z) = (part(x, 0), part(y, 1), part(z, 2));
            ((z.0 * ny + y.0) * nx + x.0, x.1 * y.1 * z.1)
        })
    }

    fn blur(&mut self) {
        let stride = [1, self.size[0], self.size[0] * self.size[1]];
        for (n, step) in self.size.into_iter().zip(stride) {
            let from = self.grid.clone();
            for (i, out) in self.grid.iter_mut().enumerate() {
                let k = i / step % n;
                let mut sum = (0.0, 0.0);
                for (d, w) in [(-2i64, 1.0f32), (-1, 4.0), (0, 6.0), (1, 4.0), (2, 1.0)] {
                    let inside = usize::try_from(k as i64 + d).is_ok_and(|k| k < n);
                    let g = usize::try_from(i as i64 + d * step as i64).ok().filter(|_| inside).and_then(|j| from.get(j));
                    if let Some(g) = g {
                        sum = (sum.0 + w * g.0, sum.1 + w * g.1);
                    }
                }
                *out = (sum.0 / 16.0, sum.1 / 16.0);
            }
        }
    }

    /// Around the pixel (`x`, `y`) of the picture, which has this light.
    fn of(&self, x: usize, y: usize, light: V3) -> f32 {
        let l = log(light.lum());
        let mut sum = (0.0, 0.0);
        for (c, w) in self.corners(x, y, l) {
            if let Some(g) = self.grid.get(c) {
                sum = (sum.0 + w * g.0, sum.1 + w * g.1);
            }
        }
        if sum.1 > 1e-6 { self.middle + sum.0 / sum.1 } else { l }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 120;
    const H: usize = 80;

    /// A room in lamplight with white walls and a brown floor, and a window in the middle.
    fn picture(lamp: V3, outside: V3, window: usize) -> (Vec<V3>, Vec<Option<V3>>) {
        let mut out = (Vec::new(), Vec::new());
        for y in 0..H {
            for x in 0..W {
                let (wall, floor, hedge) = (V3::splat(0.8), V3::from([0.45, 0.3, 0.2]), V3::from([0.2, 0.35, 0.12]));
                let inside = x.abs_diff(W / 2) < window && y.abs_diff(H / 2) < window;
                let (own, light) = match (inside, y > H * 2 / 3) {
                    (true, _) => (if (x + y) % 8 < 4 { hedge } else { hedge * 0.5 }, outside),
                    (_, true) => (floor, lamp),
                    _ => (wall, lamp),
                };
                out.0.push(own * light);
                out.1.push(Some(own));
            }
        }
        out
    }

    /// As all of a picture is corrected.
    fn balance(light: &mut Vec<V3>, surfaces: &[Option<V3>], outside: &[f32], width: usize, s: &Settings) {
        let at = |i: usize| (surfaces.get(i).copied().flatten(), outside.get(i).copied().unwrap_or(0.0));
        let seen: Vec<Seen> = light.iter().enumerate().map(|(i, l)| Seen { light: *l, surface: at(i).0, outside: at(i).1 }).collect();
        let (b, after) = Balance::measure(&seen, width, 1, s);
        // Pixel by pixel it is the same.
        for (i, p) in seen.iter().enumerate().filter(|_| width > 0) {
            assert_eq!(
                <[f32; 3]>::from(b.apply(i % width, i / width, p.light, p.outside)).map(f32::to_bits),
                <[f32; 3]>::from(after[i]).map(f32::to_bits)
            );
        }
        *light = after;
    }

    fn warmth(c: V3) -> f32 {
        c.x / c.z
    }

    #[test]
    fn white_walls_look_white_and_the_garden_keeps_its_colours() {
        let (lamp, day) = (V3::from([1.0, 0.72, 0.45]) * 0.1, V3::splat(8.0));
        let (before, surfaces) = picture(lamp, day, 20);
        let mut after = before.clone();
        balance(&mut after, &surfaces, &[], W, &Settings { white: 0.8, even: true, indoors: true });
        let (wall, view) = (W * 5 + 5, W * (H / 2) + W / 2);
        assert!(warmth(before[wall]) > 2.2);
        assert!((1.02..1.25).contains(&warmth(after[wall])), "{:?}", after[wall]);
        assert!((after[wall].lum() / before[wall].lum() - 1.0).abs() < 0.03, "as bright as it was");
        // Outdoors was white already and stays so.
        assert!((warmth(after[view]) / warmth(before[view]) - 1.0).abs() < 0.05);
        // Twenty times brighter becomes about seven times brighter, with its own contrast.
        let ratio = |p: &[V3]| p[view].lum() / p[wall].lum();
        assert!(ratio(&before) > 18.0 && (3.0..9.0).contains(&ratio(&after)), "{} {}", ratio(&before), ratio(&after));
        let contrast = |p: &[V3]| p[view].lum() / p[view + 4].lum();
        assert!((contrast(&after) / contrast(&before) - 1.0).abs() < 0.12, "{} {}", contrast(&before), contrast(&after));
        // Right beside the window the wall is like the wall further away.
        let beside = W * (H / 2) + W / 2 + 21;
        assert!((after[beside].lum() / after[wall].lum() - 1.0).abs() < 0.05);
    }

    #[test]
    fn a_view_through_a_window_is_not_tinted_by_the_lamps() {
        // A view hardly brighter than the room, so brightness alone does not tell them apart.
        let (before, surfaces) = picture(V3::from([1.0, 0.72, 0.45]), V3::splat(4.0), 20);
        let outside: Vec<f32> = surfaces.iter().map(|s| if s.is_some_and(|s| s.y > s.x) { 1.0 } else { 0.0 }).collect();
        let mut after = before.clone();
        balance(&mut after, &surfaces, &outside, W, &Settings { white: 0.8, even: true, indoors: true });
        let (wall, view) = (W * 5 + 5, W * (H / 2) + W / 2);
        for i in [view, view + 4] {
            assert!((warmth(after[i]) / warmth(before[i]) - 1.0).abs() < 0.01, "{:?}", after[i]);
        }
        assert!((1.02..1.25).contains(&warmth(after[wall])), "{:?}", after[wall]);
        let contrast = |p: &[V3]| p[view].lum() / p[view + 4].lum();
        assert!((contrast(&after) / contrast(&before) - 1.0).abs() < 0.01);
    }

    #[test]
    fn an_evening_outdoors_stays_golden_and_off_is_off() {
        let (before, surfaces) = picture(V3::from([1.0, 0.7, 0.4]), V3::from([1.0, 0.7, 0.4]), 0);
        let mut after = before.clone();
        balance(&mut after, &surfaces, &[], W, &Settings { white: 0.8, even: false, indoors: false });
        assert!(warmth(after[500]) > 1.6 && warmth(after[500]) < warmth(before[500]));
        let mut same = before.clone();
        balance(&mut same, &surfaces, &[], W, &Settings { white: 0.0, even: false, indoors: true });
        assert_eq!(same, before);
    }

    #[test]
    fn hostile_pixels_do_no_harm() {
        for c in [f32::NAN, f32::INFINITY, 0.0, -1.0, 1e38] {
            for (n, w) in [(0, 0), (1, 1), (7, 3), (64, 64), (64, 1)] {
                let mut p = vec![V3::splat(c); n];
                if let Some(p) = p.get_mut(0) {
                    *p = V3::ONE;
                }
                balance(&mut p, &[], &[f32::NAN, 1.0], w, &Settings { white: f32::NAN, even: true, indoors: true });
                balance(&mut p, &vec![Some(V3::splat(0.5)); n], &vec![0.5; n], w, &Settings { white: 1.0, even: true, indoors: true });
            }
        }
    }
}
