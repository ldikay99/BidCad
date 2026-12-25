//! What the finishing knows of the surroundings of a pixel. All of it is made from the kept light
//! alone, once: no slider changes it.
//!
//! **The light around** (edge-aware): in every neighbourhood the logarithm of the light is taken
//! for a straight function of itself (a guided filter), so that a wall next to a window keeps its
//! own surroundings and no halo shows. **The small picture**, a quarter of the size, is what a
//! soft lens gives. **The glow** is the light above white, spread over ever larger rings.

use super::Light;
use super::fast::log2;
use crate::denoise::rows;

/// Pixels along the side of a cell of the small picture; twice that for the light around.
pub(super) const CELL: usize = 4;
/// Reach of a neighbourhood, in cells of the light around, for each of so many of them along the
/// longer side of the picture.
pub(super) const NEAR: usize = 40;
/// Differences in stops (squared) that count as an edge.
pub(super) const EDGE: f32 = 0.35;
/// Darkest and brightest light around that is told apart, in stops.
pub(super) const RANGE: (f32, f32) = (-10.0, 8.0);
/// Light that starts to glow, and the most of it that counts: the sun does not flood a picture.
pub(super) const GLOWS: f32 = 0.9;
pub(super) const FLOODS: f32 = 24.0;
/// Sizes of the glow, each twice the last.
pub(super) const RINGS: usize = 6;
/// How much of the glow is in each of them.
pub(super) const SHARES: [f32; RINGS] = [0.24, 0.22, 0.19, 0.15, 0.12, 0.08];

/// A small picture, four numbers a cell.
#[derive(Clone, Debug, Default)]
pub(super) struct Small {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Small {
    fn of(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 4] + Sync + Send) -> Small {
        let mut px = vec![[0.0; 4]; w * h];
        rows(&mut px, w, |y, row| row.iter_mut().enumerate().for_each(|(x, o)| *o = f(x, y)));
        Small { w, h, px }
    }

    /// A cell; beyond an edge the one at it.
    #[inline(always)]
    fn cell(&self, x: isize, y: isize) -> [f32; 4] {
        let (x, y) = (x.clamp(0, self.w as isize - 1) as usize, y.clamp(0, self.h as isize - 1) as usize);
        self.px.get(y * self.w + x).copied().unwrap_or_default()
    }

    /// Between the cells, by the four around.
    #[inline(always)]
    pub(super) fn at(&self, x: f32, y: f32) -> [f32; 4] {
        let (fx, fy) = (x.floor(), y.floor());
        let (tx, ty) = (x - fx, y - fy);
        let (x, y) = (fx as isize, fy as isize);
        let (a, b, c, d) = (self.cell(x, y), self.cell(x + 1, y), self.cell(x, y + 1), self.cell(x + 1, y + 1));
        std::array::from_fn(|i| {
            let (t, u) = (a[i] + (b[i] - a[i]) * tx, c[i] + (d[i] - c[i]) * tx);
            t + (u - t) * ty
        })
    }

    /// The average of the cells up to `r` away, along the rows or down the columns.
    fn blur(&self, r: usize, down: bool) -> Small {
        let r = r as isize;
        let k = 1.0 / (2 * r + 1) as f32;
        Small::of(self.w, self.h, |x, y| {
            let mut s = [0.0; 4];
            for i in -r..=r {
                let c = if down { self.cell(x as isize, y as isize + i) } else { self.cell(x as isize + i, y as isize) };
                s.iter_mut().zip(c).for_each(|(s, c)| *s += c);
            }
            s.map(|s| s * k)
        })
    }

    /// Half the size, the four cells around counting most.
    fn half(&self) -> Small {
        const W: [f32; 4] = [0.125, 0.375, 0.375, 0.125];
        Small::of(self.w.div_ceil(2), self.h.div_ceil(2), |x, y| {
            let mut s = [0.0; 4];
            for (j, v) in W.iter().enumerate() {
                for (i, u) in W.iter().enumerate() {
                    let c = self.cell((2 * x + i) as isize - 1, (2 * y + j) as isize - 1);
                    s.iter_mut().zip(c).for_each(|(s, c)| *s += c * u * v);
                }
            }
            s
        })
    }

    fn map(&self, f: impl Fn([f32; 4]) -> [f32; 4] + Sync + Send) -> Small {
        Small::of(self.w, self.h, |x, y| f(self.cell(x as isize, y as isize)))
    }
}

/// Brightness of a linear colour.
#[inline(always)]
pub(super) fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Brightness in stops, as far as it is told apart.
#[inline(always)]
pub(super) fn stops(l: f32) -> f32 {
    log2(l.max(1e-6)).clamp(RANGE.0, RANGE.1)
}

/// A quarter of the picture's size: the mean light, and the mean of its brightness in stops.
pub(super) fn small(light: &Light) -> Small {
    small_rows(light, 0..(light.height as usize).div_ceil(CELL))
}

/// Some rows of cells of it.
pub(super) fn small_rows(light: &Light, part: std::ops::Range<usize>) -> Small {
    let (w, h) = (light.width as usize, light.height as usize);
    Small::of(w.div_ceil(CELL), part.end.saturating_sub(part.start), |x, y| {
        let y = part.start + y;
        let (mut s, mut n) = ([0.0; 4], 0.0);
        for j in y * CELL..((y + 1) * CELL).min(h) {
            for i in x * CELL..((x + 1) * CELL).min(w) {
                let [r, g, b] = light.at(i, j);
                s.iter_mut().zip([r, g, b, stops(lum([r, g, b]))]).for_each(|(s, v)| *s += v);
                n += 1.0;
            }
        }
        s.map(|s| s / n)
    })
}

/// How far a neighbourhood reaches in a picture this large.
pub(super) fn reach(w: usize, h: usize) -> usize {
    (w.max(h) / NEAR).max(1)
}

/// The light around: factor and addition for the brightness of a pixel in stops.
pub(super) fn around(small: &Small) -> Small {
    let half = Small::of(small.w.div_ceil(2), small.h.div_ceil(2), |x, y| {
        let mut s = [0.0; 4];
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let l = small.cell((2 * x + i) as isize, (2 * y + j) as isize)[3];
            s = [s[0] + 0.25 * l, s[1] + 0.25 * l * l, 0.0, 0.0];
        }
        s
    });
    let r = reach(half.w, half.h);
    let line = half.blur(r, false).blur(r, true).map(|[m, q, ..]| {
        let v = (q - m * m).max(0.0);
        let a = v / (v + EDGE);
        [a, m * (1.0 - a), 0.0, 0.0]
    });
    line.blur(r, false).blur(r, true)
}

/// The light above white, spread.
pub(super) fn glow(small: &Small) -> Small {
    let mut rings = vec![small.map(|[r, g, b, _]| {
        let top = r.max(g).max(b);
        let k = if top > GLOWS { (top.min(FLOODS) - GLOWS) / top } else { 0.0 };
        [r * k, g * k, b * k, 0.0]
    })];
    while rings.len() < RINGS {
        let Some(last) = rings.last() else { break };
        rings.push(last.half());
    }
    let mut sum = Small::default();
    for (ring, share) in rings.iter().zip(SHARES).rev() {
        sum = Small::of(ring.w, ring.h, |x, y| {
            let own = ring.cell(x as isize, y as isize);
            let more = if sum.px.is_empty() { [0.0; 4] } else { spread(&sum, x, y) };
            std::array::from_fn(|i| own[i] * share + more[i])
        });
    }
    sum
}

/// A cell of a picture twice as large, from the nine around: no corner of a cell is seen.
fn spread(s: &Small, x: usize, y: usize) -> [f32; 4] {
    let (cx, cy) = ((x / 2) as isize, (y / 2) as isize);
    // The cell lies a quarter to one side of the middle.
    let w = |odd: bool| if odd { [0.03125, 0.6875, 0.28125] } else { [0.28125, 0.6875, 0.03125] };
    let (wx, wy) = (w(x % 2 == 1), w(y % 2 == 1));
    let mut out = [0.0; 4];
    for (j, v) in wy.iter().enumerate() {
        for (i, u) in wx.iter().enumerate() {
            let c = s.cell(cx + i as isize - 1, cy + j as isize - 1);
            out.iter_mut().zip(c).for_each(|(o, c)| *o += c * u * v);
        }
    }
    out
}
