//! What the photographer decides, from a sample of the pixels: white balance, even light and
//! exposure, as `bidcad_raytrace::balance` and `tonemap` do from all of them. The card applies the
//! numbers to every pixel (`shaders/grade.wgsl`).

use bidcad_scene::pattern::det::{exp, ln};

use crate::math::V3;
use crate::tonemap;

// As in `bidcad_raytrace::balance`; those that are only applied are in `shaders/grade.wgsl`.
const VIEW: f32 = 0.45;
const VIEW_TAKEN: f32 = 0.9;
const FREE: f32 = 0.9;
const TAKEN: f32 = 0.55;
const OTHER: (f32, f32) = (1.0, 2.0);
const OPEN: f32 = 0.35;
const MOST: f32 = 6.0;
const CELLS: usize = 28;
const STEPS: f32 = 1.4;
const RANGE: f32 = 9.0;
/// Rows of numbers before the grid.
const HEAD: usize = 8;
/// Rows of a grade at most, for which `card/developer.ts` has room on the card.
#[cfg(test)]
const MOST_ROWS: usize = HEAD + 30 * 30 * 27;

/// How pictures are developed.
#[derive(Clone, Copy, Debug)]
pub struct Grading {
    /// Share of the light's colour taken away, 0..=1.
    pub white: f32,
    /// Bring bright views closer to the room.
    pub even: bool,
    pub indoors: bool,
    /// The same exposure for every picture.
    pub fixed: bool,
    /// Correction by the scene and the camera.
    pub exposure: f32,
    /// Light of one unit of the film.
    pub level: f32,
}

struct Sample {
    light: V3,
    outside: f32,
    surface: Option<V3>,
}

/// The rows `grade.wgsl` develops with, from what its `measure` found: every `step`-th pixel of
/// a picture `width` pixels wide.
pub fn grade(measured: &[f32], width: u32, step: u32, g: &Grading) -> Vec<f32> {
    let step = step.max(1);
    let across = width.div_ceil(step).max(1) as usize;
    let clean = |x: f32| if x.is_finite() { x.max(0.0) } else { 0.0 };
    let pixels: Vec<Sample> = measured
        .as_chunks::<8>()
        .0
        .iter()
        .map(|&[r, gr, b, out, ar, ag, ab, is]| Sample {
            light: V3::from([r, gr, b].map(clean)),
            outside: clean(out).min(1.0),
            surface: (is > 0.5).then(|| V3::from([ar, ag, ab].map(clean))),
        })
        .collect();
    let white = if g.white.is_finite() { g.white.clamp(0.0, 1.0) } else { 0.0 } * if g.indoors { 1.0 } else { OPEN };
    let even = g.even && !g.fixed;
    let share = pixels.iter().map(|p| f64::from(p.outside)).sum::<f64>() / pixels.len().max(1) as f64;
    let known = share > 1e-4 && share < 0.9;
    let grid = if white > 0.0 || even { Grid::new(&pixels, across, |p| !known || p.outside < 0.5) } else { None };
    let bright = |b: f32| {
        let t = ((b - OTHER.0) / (OTHER.1 - OTHER.0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let base: Vec<f32> = match &grid {
        Some(grid) => pixels.iter().enumerate().map(|(i, p)| grid.at(i % across, i / across, p.light.lum())).collect(),
        None => vec![0.0; pixels.len()],
    };
    let part: Vec<f32> = pixels.iter().zip(&base).map(|(p, b)| if known { p.outside } else { bright(*b) }).collect();
    let (near, far) = if white > 0.0 && grid.is_some() {
        let (near, far) = colors(&pixels, &part);
        let near = near.or(far).unwrap_or(V3::ONE);
        (gain(near, white), gain(far.unwrap_or(near), white))
    } else {
        (V3::ONE, V3::ONE)
    };
    let view = if known && grid.is_some() {
        let (sum, n) = base.iter().zip(&part).fold((0.0, 0.0), |s, (b, w)| (s.0 + f64::from(b * w), s.1 + f64::from(*w)));
        VIEW_TAKEN * ((sum / n) as f32 - VIEW).max(0.0)
    } else {
        0.0
    };
    let even = even && grid.is_some();
    // The same pixels as they will be, to expose them.
    let k = if g.fixed {
        tonemap::FIXED * g.level
    } else {
        let scene: Vec<V3> = pixels
            .iter()
            .zip(base.iter().zip(&part))
            .map(|(p, (b, part))| {
                let over = (b - FREE).max(0.0);
                let over = TAKEN * over * over / (over + 0.4);
                let less = match (even, known) {
                    (false, _) => 0.0,
                    (_, true) => view * part + over * (1.0 - part),
                    _ => over,
                };
                p.light * near.lerp(far, *part) * (exp(-less) * g.level)
            })
            .collect();
        let surfaces: Vec<Option<V3>> = pixels.iter().map(|p| p.surface).collect();
        let outside: Vec<f32> = pixels.iter().map(|p| p.outside).collect();
        let room = g.indoors.then(|| tonemap::for_a_room(&scene, &surfaces, &outside)).flatten();
        room.unwrap_or_else(|| tonemap::automatic(&scene)) * g.level
    } * g.exposure;

    let flag = |b: bool| f32::from(u8::from(b));
    let empty = Grid { middle: 0.0, cell: 1.0, size: [2; 3], cells: vec![(0.0, 0.0); 8] };
    let grid = grid.unwrap_or(empty);
    let size = grid.size.map(|n| n as f32);
    let mut out = vec![0.0; HEAD * 4];
    for (o, v) in out.iter_mut().zip(
        [
            [near.x, near.y, near.z, if k.is_finite() { k } else { tonemap::FIXED }],
            [far.x, far.y, far.z, 0.0],
            [grid.middle, view, flag(even), flag(known)],
            [size[0], size[1], size[2], 0.0],
            [grid.cell * step as f32, RANGE, STEPS, 0.0],
        ]
        .concat(),
    ) {
        *o = v;
    }
    out.extend(grid.cells.iter().flat_map(|c| [c.0, c.1, 0.0, 0.0]));
    out
}

/// What takes away a share of a light's colour and keeps its brightness.
fn gain(light: V3, share: f32) -> V3 {
    let g = light.map(|x| exp(-share * ln(x.max(1e-4))).clamp(1.0 / MOST, MOST));
    g * (light.lum() / (light * g).lum().max(1e-6))
}

/// The colour (brightness 1) of the light in the two parts of the picture.
fn colors(pixels: &[Sample], part: &[f32]) -> (Option<V3>, Option<V3>) {
    let mut sums = [(V3::ZERO, 0.0f32); 2];
    for (p, k) in pixels.iter().zip(part) {
        // Dark surfaces show reflections rather than the light on them.
        let Some(own) = p.surface.filter(|s| s.max_part() >= 0.06 && s.min_part() >= 0.01) else { continue };
        let l = V3::from([p.light.x / own.x, p.light.y / own.y, p.light.z / own.z]);
        let brightness = l.lum();
        if !(brightness > 1e-9 && brightness.is_finite()) {
            continue;
        }
        let (chroma, certain) = (l * (1.0 / brightness), own.min_part() / own.max_part());
        for (s, w) in sums.iter_mut().zip([1.0 - k, *k]) {
            s.0 += chroma * (w * certain);
            s.1 += w * certain;
        }
    }
    let n = pixels.len() as f32;
    let [near, far] = sums.map(|(c, w)| (w > n * 0.004 && w > 0.0).then(|| c * (1.0 / w)));
    (near, far)
}

/// Average brightness by place and brightness (logarithms above the middle), with weights.
struct Grid {
    middle: f32,
    cell: f32,
    size: [usize; 3],
    cells: Vec<(f32, f32)>,
}

impl Grid {
    fn new(pixels: &[Sample], width: usize, count: impl Fn(&Sample) -> bool) -> Option<Grid> {
        let mut order: Vec<f32> = pixels.iter().filter(|p| p.light.lum() > 0.0 && count(p)).map(|p| ln(p.light.lum().max(1e-12))).collect();
        if order.is_empty() {
            return None;
        }
        order.sort_unstable_by(f32::total_cmp);
        let (a, b) = (order.len() / 10, order.len() - order.len() / 4);
        let part = order.get(a..b.max(a + 1)).unwrap_or(&order);
        let middle = part.iter().map(|x| f64::from(*x)).sum::<f64>() as f32 / part.len() as f32;
        let height = pixels.len().div_ceil(width);
        let cell = (width.max(height) as f32 / CELLS as f32).max(1.0);
        let size = [(width as f32 / cell) as usize + 2, (height as f32 / cell) as usize + 2, (2.0 * RANGE * STEPS) as usize + 2];
        let mut g = Grid { middle, cell, size, cells: vec![(0.0, 0.0); size.iter().product()] };
        for (i, p) in pixels.iter().enumerate() {
            let l = p.light.lum();
            if l > 0.0 {
                let l = ln(l.max(1e-12)) - middle;
                for (c, w) in g.corners(i % width, i / width, l) {
                    if let Some(c) = g.cells.get_mut(c) {
                        *c = (c.0 + w * l, c.1 + w);
                    }
                }
            }
        }
        g.blur();
        Some(g)
    }

    /// The eight cells around a value and its share of each.
    fn corners(&self, x: usize, y: usize, l: f32) -> [(usize, f32); 8] {
        let split = |v: f32, n: usize| {
            let v = v.clamp(0.0, n as f32 - 1.001);
            (v as usize, v - v.floor())
        };
        let [nx, ny, nz] = self.size;
        let at = [split(x as f32 / self.cell, nx), split(y as f32 / self.cell, ny), split((l + RANGE).clamp(0.0, 2.0 * RANGE) * STEPS, nz)];
        std::array::from_fn(|k| {
            let [x, y, z] = [0, 1, 2].map(|b| {
                let (v, t) = at[b];
                if k >> b & 1 == 1 { (v + 1, t) } else { (v, 1.0 - t) }
            });
            ((z.0 * ny + y.0) * nx + x.0, x.1 * y.1 * z.1)
        })
    }

    fn blur(&mut self) {
        let [nx, ny, _] = self.size;
        for (n, step) in self.size.into_iter().zip([1, nx, nx * ny]) {
            let from = self.cells.clone();
            for (i, out) in self.cells.iter_mut().enumerate() {
                let k = i / step % n;
                let mut sum = (0.0, 0.0);
                for (d, w) in [1.0f32, 4.0, 6.0, 4.0, 1.0].into_iter().enumerate() {
                    if k + d < 2 || k + d - 2 >= n {
                        continue;
                    }
                    if let Some(g) = (i + d * step).checked_sub(2 * step).and_then(|j| from.get(j)) {
                        sum = (sum.0 + w * g.0, sum.1 + w * g.1);
                    }
                }
                *out = (sum.0 / 16.0, sum.1 / 16.0);
            }
        }
    }

    /// The brightness around a pixel, above the middle.
    fn at(&self, x: usize, y: usize, lum: f32) -> f32 {
        let l = ln(lum.max(1e-12)) - self.middle;
        let sum = self.corners(x, y, l).into_iter().filter_map(|(c, w)| self.cells.get(c).map(|g| (w * g.0, w * g.1)));
        let sum = sum.fold((0.0, 0.0), |s, g| (s.0 + g.0, s.1 + g.1));
        if sum.1 > 1e-6 { sum.0 / sum.1 } else { l }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balance;

    #[test]
    fn the_card_has_room_for_pictures_of_every_shape() {
        let g = Grading { white: 0.5, even: true, indoors: false, fixed: false, exposure: 1.0, level: 1.0 };
        let mut most = 0;
        for (w, h, step) in [(240u32, 240usize, 1), (852, 173, 4), (1920, 135, 8), (57, 240, 1), (1, 1, 1), (239, 240, 1)] {
            let across = w.div_ceil(step) as usize;
            let measured: Vec<f32> = (0..across * h).flat_map(|i| [(i % 97) as f32 * 0.1, 0.5, 0.5, 0.0, 0.5, 0.5, 0.5, 1.0]).collect();
            let rows = grade(&measured, w, step, &g).len() / 4;
            assert!(rows <= MOST_ROWS, "{rows} rows for {w} x {h}");
            most = most.max(rows);
        }
        assert_eq!(most, MOST_ROWS);
    }

    /// A room in lamplight with a window: rows as the card measures them.
    fn room(window: bool) -> (usize, Vec<f32>) {
        let (w, h) = (96usize, 60usize);
        let mut out = Vec::new();
        for i in 0..w * h {
            let (x, y) = (i % w, i / w);
            let view = window && x.abs_diff(60) < 14 && y.abs_diff(24) < 10;
            let own = if view {
                [0.2, 0.35, 0.12]
            } else if y > 40 {
                [0.45, 0.3, 0.2]
            } else {
                [0.8; 3]
            };
            let light = if view { [6.0, 7.0, 8.0] } else { [0.1, 0.07, 0.045] };
            let fall = 1.0 + (x + y) as f32 * 0.01;
            out.extend((0..3).map(|k| own[k] * light[k] * fall));
            out.push(f32::from(u8::from(view)));
            out.extend(own);
            out.push(1.0);
        }
        (w, out)
    }

    #[test]
    fn decides_what_the_processor_decides() {
        for window in [false, true] {
            let (w, m) = room(window);
            let g = Grading { white: 0.8, even: true, indoors: true, fixed: false, exposure: 1.5, level: 0.25 };
            let how = grade(&m, w as u32 * 4, 4, &g);
            // The same on the processor.
            let mut light: Vec<V3> = m.chunks(8).map(|p| V3::from([p[0], p[1], p[2]])).collect();
            let before = light.clone();
            let surfaces: Vec<_> = m.chunks(8).map(|p| Some(V3::from([p[4], p[5], p[6]]))).collect();
            let outside: Vec<f32> = m.chunks(8).map(|p| p[3]).collect();
            balance::balance(&mut light, &surfaces, &outside, w, &balance::Settings { white: 0.8, even: true, indoors: true });
            let scene: Vec<V3> = light.iter().map(|c| *c * 0.25).collect();
            let k = tonemap::for_a_room(&scene, &surfaces, &outside).unwrap() * 0.25 * 1.5;
            assert!((how[3] / k - 1.0).abs() < 1e-3, "{} {k}", how[3]);
            // A wall far from the window, in the middle of its brightness.
            let i = 30 * w + 5;
            for ((a, b), gain) in <[f32; 3]>::from(before[i]).into_iter().zip(<[f32; 3]>::from(light[i])).zip(&how) {
                let a = a * gain;
                assert!((a / b - 1.0).abs() < 0.02, "{a} {b}");
            }
            assert_eq!(how[11] > 0.5, window);
        }
    }

    #[test]
    fn hostile_measurements_do_no_harm() {
        let g = Grading { white: f32::NAN, even: true, indoors: true, fixed: false, exposure: 1.0, level: 1.0 };
        for v in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e38] {
            for n in [0, 7, 8, 800] {
                for (w, s) in [(0, 0), (1, 1), (400, 4)] {
                    let how = grade(&vec![v; n], w, s, &g);
                    assert!(how.len() >= 64 && how[..32].iter().all(|x| x.is_finite()), "{v} {n} {how:?}");
                    let _ = grade(&vec![v; n], w, s, &Grading { fixed: true, white: 1.0, ..g });
                }
            }
        }
    }
}
