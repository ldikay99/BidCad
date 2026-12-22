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

/// One pixel: its colour and what it is of; `None` for the sky.
pub(crate) struct Pixel {
    pub color: V3,
    pub surface: Option<V3>,
}

pub(crate) struct Settings {
    /// Share of the light's colour taken away, 0..=1.
    pub white: f32,
    /// Bring bright views closer to the room.
    pub even: bool,
    pub indoors: bool,
}

/// Correct `light`, rows of `width` pixels, in place. `outside` tells how much of a pixel looks out
/// of a window; where that is not known, the bright parts are taken for it.
pub(crate) fn balance(light: &mut [V3], surfaces: &[Option<V3>], outside: &[f32], width: usize, s: &Settings) {
    let white = if s.white.is_finite() { s.white.clamp(0.0, 1.0) } else { 0.0 } * if s.indoors { 1.0 } else { OPEN };
    if white <= 0.0 && !s.even {
        return;
    }
    let pixels: Vec<Pixel> = light.iter().enumerate().map(|(i, c)| Pixel { color: *c, surface: surfaces.get(i).copied().flatten() }).collect();
    // How much of a pixel is outside, when that is known and there is a room left.
    let out = |i: usize| outside.get(i).copied().filter(|x| x.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
    let share = (0..pixels.len()).map(|i| f64::from(out(i))).sum::<f64>() / pixels.len().max(1) as f64;
    let known = share > 1e-4 && share < 0.9;
    let Some((base, middle)) = overall(&pixels, width, |i| !known || out(i) < 0.5) else { return };
    let above = |b: f32| ((b - middle - OTHER.0) / (OTHER.1 - OTHER.0)).clamp(0.0, 1.0);
    let bright = |b: f32| {
        let t = above(b);
        t * t * (3.0 - 2.0 * t)
    };
    let part: Vec<f32> = base.iter().enumerate().map(|(i, b)| if known { out(i) } else { bright(*b) }).collect();
    let gains = if white > 0.0 {
        let (near, far) = colors(&pixels, &part);
        // Without light of its own a part follows the rest.
        let near = near.or(far).unwrap_or(V3::ONE);
        (gain(near, white), gain(far.unwrap_or(near), white))
    } else {
        (V3::ONE, V3::ONE)
    };
    // The view as a whole, so that it keeps its own contrast.
    let view = if known {
        let (sum, n) = base.iter().zip(&part).fold((0.0, 0.0), |s, (b, w)| (s.0 + f64::from(b * w), s.1 + f64::from(*w)));
        VIEW_TAKEN * ((sum / n) as f32 - middle - VIEW).max(0.0)
    } else {
        0.0
    };
    for ((c, b), part) in light.iter_mut().zip(&base).zip(&part) {
        let mut out = *c * gains.0.lerp(gains.1, *part);
        if s.even {
            // (Begins gently.)
            let over = (*b - middle - FREE).max(0.0);
            let over = TAKEN * over * over / (over + 0.4);
            out = out * exp(-if known { view * part + over * (1.0 - part) } else { over });
        }
        *c = out;
    }
}

/// What takes away a share of a light's colour and keeps its brightness.
fn gain(light: V3, share: f32) -> V3 {
    let g = light.map(|x| exp(-share * ln(x.max(1e-4))).clamp(1.0 / MOST, MOST));
    g * (light.lum() / (light * g).lum().max(1e-6))
}

/// The colour (brightness 1) of the light in the two parts of the picture; `part`: how much of a
/// pixel belongs to the second.
fn colors(pixels: &[Pixel], part: &[f32]) -> (Option<V3>, Option<V3>) {
    let mut sums = [(V3::ZERO, 0.0f32); 2];
    let mut n = 0.0f32;
    for (p, k) in pixels.iter().zip(part) {
        n += 1.0;
        let Some(own) = p.surface else { continue };
        // Dark surfaces show reflections rather than the light on them.
        if own.max_part() < 0.06 || own.min_part() < 0.01 {
            continue;
        }
        let l = V3::from([p.color.x / own.x, p.color.y / own.y, p.color.z / own.z]);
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

/// The logarithm of the brightness around every pixel, not across large steps of brightness, and
/// that of the picture's middle, of the pixels that `count`.
fn overall(pixels: &[Pixel], width: usize, count: impl Fn(usize) -> bool) -> Option<(Vec<f32>, f32)> {
    let logs: Vec<f32> = pixels.iter().map(|p| p.color.lum()).map(|l| if l.is_finite() { ln(l.max(1e-12)) } else { 0.0 }).collect();
    let mut order: Vec<f32> =
        pixels.iter().zip(&logs).enumerate().filter(|(i, (p, _))| p.color.lum() > 0.0 && count(*i)).map(|(_, (_, l))| *l).collect();
    if order.is_empty() || width == 0 {
        return None;
    }
    order.sort_unstable_by(f32::total_cmp);
    let (a, b) = (order.len() / 10, order.len() - order.len() / 4);
    let part = order.get(a..b.max(a + 1)).unwrap_or(&order);
    let middle = part.iter().map(|x| f64::from(*x)).sum::<f64>() as f32 / part.len() as f32;

    let height = pixels.len().div_ceil(width);
    let cell = (width.max(height) as f32 / CELLS as f32).max(1.0);
    let size = [(width as f32 / cell) as usize + 2, (height as f32 / cell) as usize + 2, (2.0 * RANGE * STEPS) as usize + 2];
    let at = |x: usize, y: usize, z: usize| (z * size[1] + y) * size[0] + x;
    // The cell a value falls in and its share of the next one.
    let split = |v: f32, n: usize| {
        let v = v.clamp(0.0, n as f32 - 1.001);
        (v as usize, v - v.floor())
    };
    let place = |i: usize, l: f32| {
        [
            split((i % width) as f32 / cell, size[0]),
            split((i / width) as f32 / cell, size[1]),
            split((l - middle + RANGE).clamp(0.0, 2.0 * RANGE) * STEPS, size[2]),
        ]
    };
    let corners = |[x, y, z]: [(usize, f32); 3], mut f: Box<dyn FnMut(usize, f32) + '_>| {
        for k in 0..8usize {
            let part = |(v, t): (usize, f32), bit: usize| if k >> bit & 1 == 1 { (v + 1, t) } else { (v, 1.0 - t) };
            let (x, y, z) = (part(x, 0), part(y, 1), part(z, 2));
            f(at(x.0, y.0, z.0), x.1 * y.1 * z.1);
        }
    };
    let mut grid = vec![(0f32, 0f32); size.iter().product()];
    for (i, (l, p)) in logs.iter().zip(pixels).enumerate() {
        if p.color.lum() > 0.0 {
            corners(
                place(i, *l),
                Box::new(|c, w| {
                    if let Some(g) = grid.get_mut(c) {
                        *g = (g.0 + w * (l - middle), g.1 + w);
                    }
                }),
            );
        }
    }
    let stride = [1, size[0], size[0] * size[1]];
    for (axis, step) in stride.into_iter().enumerate() {
        let from = grid.clone();
        for (i, out) in grid.iter_mut().enumerate() {
            let k = i / step % size.get(axis).copied().unwrap_or(1);
            let mut sum = (0.0, 0.0);
            for (d, w) in [(-2i64, 1.0f32), (-1, 4.0), (0, 6.0), (1, 4.0), (2, 1.0)] {
                let inside = usize::try_from(k as i64 + d).is_ok_and(|k| Some(&k) < size.get(axis));
                let g = usize::try_from(i as i64 + d * step as i64).ok().filter(|_| inside).and_then(|j| from.get(j));
                if let Some(g) = g {
                    sum = (sum.0 + w * g.0, sum.1 + w * g.1);
                }
            }
            *out = (sum.0 / 16.0, sum.1 / 16.0);
        }
    }
    let base = logs
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut sum = (0.0, 0.0);
            corners(
                place(i, *l),
                Box::new(|c, w| {
                    if let Some(g) = grid.get(c) {
                        sum = (sum.0 + w * g.0, sum.1 + w * g.1);
                    }
                }),
            );
            if sum.1 > 1e-6 { middle + sum.0 / sum.1 } else { *l }
        })
        .collect();
    Some((base, middle))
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
