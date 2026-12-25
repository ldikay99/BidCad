//! A picture whose light comes a few rows at a time, from the top, because all of it at once needs more memory
//! than there is. What comes out is the same, bit for bit, as from a [`Darkroom`] with the whole light.
//!
//! Only sharpness and the edges of a cut out picture look at neighbouring rows: those are held back until the
//! next strip. What looks further (local light, a soft lens, glow) works on the small picture, a sixteenth of the
//! pixels, which a first pass over the light makes ([`Strips::survey`]). Corners and grain only ask where a
//! pixel is in the whole.

use bidcad_doc::Grade3d;

use super::maps::{CELL, FLOODS, Small, small_rows};
use super::{Darkroom, Light, Recipe, full, pixel};
use crate::math::V3;

/// Rows above and below that edges are cleaned with, and that sharpness looks at.
const CUT: u32 = 2;
const SHARP: u32 = 1;

pub struct Strips {
    /// The light as it comes, where a background is taken away first.
    raw: Option<Light>,
    room: Darkroom,
    /// Rows without their background, and rows (of cells, in the first pass) given out.
    cut: u32,
    given: u32,
}

impl Light {
    fn none(width: u32, height: u32) -> Light {
        Light { width, height, first: 0, px: Vec::new() }
    }

    /// Rows below those there are; more than the picture has are left out.
    fn add(&mut self, px: impl Iterator<Item = [u16; 4]>) {
        let room = self.height.saturating_sub(self.end()) as usize * self.width as usize;
        self.px.extend(px.take(room));
    }

    fn drop_before(&mut self, row: u32) {
        let row = row.clamp(self.first, self.end());
        self.px.drain(..(row - self.first) as usize * self.width as usize);
        self.first = row;
    }

    /// Up to which row all is known that rows this far away change.
    fn ready(&self, reach: u32) -> u32 {
        if self.end() >= self.height { self.height } else { self.end().saturating_sub(reach) }
    }
}

impl Strips {
    /// For a picture of this size; `cut_out`: without its background ([`Light::cut_out`]).
    pub fn new(width: u32, height: u32, cut_out: bool) -> Strips {
        let none = || Light::none(width, height);
        Strips { raw: cut_out.then(none), room: Darkroom::new(none()), cut: 0, given: 0 }
    }

    /// Whether a grade needs a first pass over the light.
    pub fn surveys(g: &Grade3d) -> bool {
        Recipe::new(g, 0).is_some_and(|r| {
            let n = r.needs();
            n.around || n.small || n.glow
        })
    }

    /// The next rows of light, eight bytes a pixel.
    fn take(&mut self, light: &[u8]) {
        let px = light.as_chunks::<8>().0.iter().map(pixel);
        let Some(raw) = &mut self.raw else {
            self.room.light.add(px);
            return;
        };
        raw.add(px);
        let ready = raw.ready(CUT);
        let clean = raw.cut_rows(self.cut..ready);
        raw.drop_before(ready.saturating_sub(CUT));
        self.cut = self.cut.max(ready);
        self.room.light.add(clean.into_iter());
    }

    /// The first pass: all rows of the light, strip by strip. Then they come once more.
    pub fn survey(&mut self, light: &[u8]) {
        self.take(light);
        let l = &self.room.light;
        let done = l.end() >= l.height;
        let cells = if done { l.height.div_ceil(CELL as u32) } else { l.end() / CELL as u32 };
        let more = small_rows(l, self.given as usize..cells as usize);
        let small = self.room.small.get_or_insert_with(|| Small { w: more.w, ..Small::default() });
        small.h += more.h;
        small.px.extend(more.px);
        self.given = cells;
        self.room.light.drop_before(cells * CELL as u32);
        if done {
            let (w, h) = (self.room.light.width, self.room.light.height);
            self.room.light = Light::none(w, h);
            self.raw = self.raw.as_ref().map(|_| Light::none(w, h));
            (self.cut, self.given) = (0, 0);
        }
    }

    fn next(&mut self, light: &[u8]) -> std::ops::Range<u32> {
        self.take(light);
        let from = self.given;
        self.given = self.room.light.ready(SHARP).max(from);
        from..self.given
    }

    /// The next rows of the picture, as [`Darkroom::picture`] makes them: fewer than went in, and what was
    /// held back with the last.
    pub fn picture(&mut self, light: &[u8], g: &Grade3d, seed: u32) -> Vec<u8> {
        let part = self.next(light);
        let r = self.room.recipe(g, seed);
        let out = self.room.bytes_of(r.as_ref(), part);
        self.room.light.drop_before(self.given.saturating_sub(SHARP));
        out.into_flattened()
    }

    /// The same as [`Darkroom::deep`].
    pub fn deep(&mut self, light: &[u8], g: &Grade3d, seed: u32) -> Vec<[u16; 4]> {
        let part = self.next(light);
        let r = self.room.recipe(g, seed);
        let out = self.room.deep_of(r.as_ref(), part);
        self.room.light.drop_before(self.given.saturating_sub(SHARP));
        out
    }
}

/// Makes a light smaller while its rows come, from the top.
pub struct Shrink {
    from: (u32, u32),
    to: (u32, u32),
    /// Pixels that came.
    n: usize,
    /// Of each new pixel the sum of its light, of how much is covered, and how many went in.
    sums: Vec<(V3, f32, f32)>,
}

impl Shrink {
    /// To at most `side` pixels along the longer side.
    pub fn new(width: u32, height: u32, side: u32) -> Shrink {
        let side = side.max(1);
        let k = (f64::from(width.max(height)) / f64::from(side)).max(1.0);
        let to = |n: u32| ((f64::from(n) / k).round() as u32).clamp(1, side);
        let to = (to(width), to(height));
        Shrink { from: (width, height), to, n: 0, sums: vec![(V3::ZERO, 0.0, 0.0); to.0 as usize * to.1 as usize] }
    }

    pub(super) fn take(&mut self, px: &[[u16; 4]]) {
        self.add(px.iter().copied());
    }

    /// The next pixels, eight bytes each.
    pub fn bytes(&mut self, light: &[u8]) {
        self.add(light.as_chunks::<8>().0.iter().map(pixel));
    }

    fn add(&mut self, px: impl Iterator<Item = [u16; 4]>) {
        let (w, h) = (self.from.0.max(1) as usize, self.from.1.max(1) as usize);
        let (nw, nh) = (self.to.0 as usize, self.to.1 as usize);
        // Every pixel belongs to one of the new ones (the last that does not begin after it): no step of the
        // picture is missed.
        let place = |i: usize, all: usize, n: usize| ((i + 1) * n).div_ceil(all).saturating_sub(1);
        let columns: Vec<usize> = (0..w).map(|x| place(x, w, nw)).collect();
        for c in px {
            let Some(x) = columns.get(self.n % w) else { return };
            if let Some(o) = self.sums.get_mut(place(self.n / w, h, nh) * nw + x) {
                // One lamp of a pixel does not take over the whole cell.
                o.0 += V3::from([c[0], c[1], c[2]].map(|v| full(v).min(FLOODS)));
                o.1 += full(c[3]);
                o.2 += 1.0;
            }
            self.n += 1;
        }
    }

    pub fn finish(self) -> Light {
        Light::new(self.to.0, self.to.1, |i| {
            let (s, a, n) = self.sums.get(i).copied().unwrap_or_default();
            let k = 1.0 / n.max(1.0);
            (s * k, if n > 0.0 { a / n } else { 0.0 })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    /// Something everywhere: edges, lamps, half covered pixels.
    fn light(w: u32, h: u32) -> Light {
        Light::new(w, h, |i| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let n = ((x * 7919) ^ (y * 104_729)) % 97;
            let c = v3(n as f32 / 97.0, (x % 13) as f32 / 6.0, (y % 17) as f32 / 20.0) * if (x / 9 + y / 11) % 5 == 0 { 12.0 } else { 0.4 };
            (c, [0.0, 0.3, 0.97, 1.0, 1.0][((x / 7 + y / 5) % 5) as usize])
        })
    }

    #[test]
    fn a_picture_in_strips_is_the_same_as_in_one_piece() {
        let mut all = Grade3d { look: "cinema".into(), ..Grade3d::default() };
        for a in &bidcad_doc::ADJUSTMENTS {
            all.set(a.key, a.plain + 0.4 * (a.max - a.plain));
        }
        let grain = {
            let mut g = Grade3d::default();
            g.set("grain", 60.0);
            g
        };
        assert!(Strips::surveys(&all) && !Strips::surveys(&grain) && !Strips::surveys(&Grade3d::default()));
        for (w, h) in [(61, 83), (40, 5), (1, 1)] {
            let whole = light(w, h);
            let bytes = whole.bytes();
            for cut in [false, true] {
                let mut room = Darkroom::new(if cut { whole.cut_out() } else { whole.clone() });
                for g in [&all, &grain, &Grade3d::default()] {
                    let (picture, deep) = (room.picture(g, 3), room.deep(g, 3));
                    // Strips of so many rows, the first smaller.
                    for rows in [1usize, 3, 40, 200] {
                        let row = w as usize * 8;
                        let (head, rest) = bytes.split_at((rows / 2).min(h as usize) * row);
                        let strips = || std::iter::once(head).chain(rest.chunks(rows * row));
                        let mut s = [Strips::new(w, h, cut), Strips::new(w, h, cut)];
                        if Strips::surveys(g) {
                            strips().for_each(|b| s.iter_mut().for_each(|s| s.survey(b)));
                        }
                        let [a, b] = &mut s;
                        let made: Vec<u8> = strips().flat_map(|b| a.picture(b, g, 3)).collect();
                        assert!(made == picture, "{w} x {h}, {rows} rows, cut {cut}");
                        let made: Vec<[u16; 4]> = strips().flat_map(|l| b.deep(l, g, 3)).collect();
                        assert!(made == deep, "{w} x {h}, {rows} rows, cut {cut}");
                    }
                }
            }
        }
    }

    #[test]
    fn smaller_in_strips_too_and_too_much_does_no_harm() {
        let whole = light(61, 83);
        let mut s = Shrink::new(61, 83, 20);
        whole.bytes().chunks(8 * 61 * 5).for_each(|b| s.bytes(b));
        s.bytes(&[255; 8000]);
        let small = s.finish();
        assert_eq!((small.width, small.height), (15, 20));
        assert_eq!(small, whole.small(20));
        assert_eq!(Shrink::new(9, 9, 0).finish().bytes().len(), 8);
        let mut s = Strips::new(4, 4, true);
        assert_eq!(s.picture(&[255; 8 * 100], &Grade3d::default(), 0).len(), 64);
        assert!(s.picture(&[255; 8 * 100], &Grade3d::default(), 0).is_empty());
    }
}
