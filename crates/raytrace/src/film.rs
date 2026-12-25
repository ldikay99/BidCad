//! Accumulated samples. Every sample is rounded to a fixed grid before it is added, so the sums
//! are exact and the image does not depend on who rendered which part, nor in which order.

use crate::Error;

/// Largest image side, and the most pixels that are held at once: larger pictures are made in parts.
pub const MAX_SIDE: u32 = 16_384;
pub const MAX_PIXELS: u64 = 1 << 26;
/// Most samples per pixel the sums stay exact for.
pub const MAX_SAMPLES: u32 = 1 << 16;
/// Samples that contribute to the denoiser's guides.
pub const GUIDE_SAMPLES: u32 = 1024;

const STEP: f64 = 1_048_576.0;
const GUIDE_STEP: f32 = 8192.0;
/// The colour in the guides of a lamp that is seen itself: more than any surface has, and with
/// it the sums of `GUIDE_SAMPLES` still are exact.
pub(crate) const GLOW: f32 = 2.0;
/// f64 sums per pixel: colour, squared brightness, depth.
pub(crate) const SUMS: usize = 5;
/// f32 sums per pixel: albedo, normal.
pub(crate) const GUIDES: usize = 6;

/// A rectangle of the image, in pixels from the top left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Tile {
    pub(crate) fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }
}

/// What [`crate::Renderer::render_tile`] returns: sums over some samples of some pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileSamples {
    pub tile: Tile,
    /// Samples taken of each pixel.
    pub samples: u32,
    /// Of them, how many count for the guides.
    pub(crate) guided: u32,
    pub(crate) sums: Vec<f64>,
    pub(crate) guides: Vec<f32>,
}

pub(crate) struct Sample {
    pub color: [f32; 3],
    pub depth: f32,
    pub albedo: [f32; 3],
    pub normal: [f32; 3],
}

impl TileSamples {
    pub(crate) fn new(tile: Tile) -> TileSamples {
        let n = tile.pixels();
        TileSamples { tile, samples: 0, guided: 0, sums: vec![0.0; n * SUMS], guides: vec![0.0; n * GUIDES] }
    }

    pub(crate) fn add(&mut self, pixel: usize, s: &Sample, guide: bool) {
        let Some(sums) = self.sums.get_mut(pixel * SUMS..(pixel + 1) * SUMS) else { return };
        let grid = |x: f32| (f64::from(x) * STEP).round() / STEP;
        let l = (0.2126 * s.color[0] + 0.7152 * s.color[1] + 0.0722 * s.color[2]).min(1000.0);
        for (a, b) in sums.iter_mut().zip([s.color[0], s.color[1], s.color[2], l * l, s.depth]) {
            *a += grid(b);
        }
        if guide && let Some(g) = self.guides.get_mut(pixel * GUIDES..(pixel + 1) * GUIDES) {
            for (a, b) in g.iter_mut().zip(s.albedo.iter().chain(&s.normal)) {
                *a += (b.clamp(-1.0, GLOW) * GUIDE_STEP).round() / GUIDE_STEP;
            }
        }
    }

    /// Compact form to send between workers.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(24 + self.sums.len() * 8 + self.guides.len() * 4);
        for v in [self.tile.x, self.tile.y, self.tile.width, self.tile.height, self.samples, self.guided] {
            out.extend(v.to_le_bytes());
        }
        self.sums.iter().for_each(|v| out.extend(v.to_le_bytes()));
        self.guides.iter().for_each(|v| out.extend(v.to_le_bytes()));
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<TileSamples, Error> {
        let bad = || Error::Bytes("not a rendered tile");
        let (head, rest) = bytes.split_at_checked(24).ok_or_else(bad)?;
        let mut h = head.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c));
        let mut next = || h.next().unwrap_or(0);
        let tile = Tile { x: next(), y: next(), width: next(), height: next() };
        let (samples, guided) = (next(), next());
        let n = u64::from(tile.width) * u64::from(tile.height);
        if n > MAX_PIXELS || samples > MAX_SAMPLES || guided > samples || rest.len() as u64 != n * (SUMS * 8 + GUIDES * 4) as u64 {
            return Err(bad());
        }
        let (sums, guides) = rest.split_at_checked(n as usize * SUMS * 8).ok_or_else(bad)?;
        let sums: Vec<f64> = sums.as_chunks::<8>().0.iter().map(|c| f64::from_le_bytes(*c)).collect();
        let guides: Vec<f32> = guides.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        if !sums.iter().all(|x| x.is_finite()) || !guides.iter().all(|x| x.is_finite()) {
            return Err(bad());
        }
        Ok(TileSamples { tile, samples, guided, sums, guides })
    }
}

/// The image being gathered: all of it, or some rows at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Film {
    pub width: u32,
    /// Rows that are held, the first of them in the image, and all that the image has.
    pub height: u32,
    pub(crate) first: u32,
    pub(crate) whole: u32,
    pub(crate) sums: Vec<f64>,
    pub(crate) guides: Vec<f32>,
    /// Samples and guide samples of each pixel.
    pub(crate) counts: Vec<[u32; 2]>,
}

impl Film {
    pub fn new(width: u32, height: u32) -> Result<Film, Error> {
        Film::part(width, height, height)
    }

    /// The first `rows` rows of an image `whole` rows tall.
    pub(crate) fn part(width: u32, whole: u32, rows: u32) -> Result<Film, Error> {
        let height = rows.min(whole);
        if width == 0 || height == 0 || width > MAX_SIDE || whole > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err(Error::Size { width, height: whole });
        }
        let n = width as usize * height as usize;
        Ok(Film { width, height, first: 0, whole, sums: vec![0.0; n * SUMS], guides: vec![0.0; n * GUIDES], counts: vec![[0; 2]; n] })
    }

    /// Go on to the rows from `first` on, as many as there is room for: those held already stay, the others are empty.
    pub(crate) fn advance(&mut self, first: u32) {
        fn shift<T: Copy + Default>(v: &mut Vec<T>, by: usize, len: usize) {
            let by = by.min(v.len());
            v.copy_within(by.., 0);
            let kept = v.len() - by;
            v.truncate(len);
            if let Some(empty) = v.get_mut(kept..) {
                empty.fill(T::default());
            }
        }
        let first = first.clamp(self.first, self.whole);
        let w = self.width as usize;
        let by = (first - self.first) as usize * w;
        self.height = self.height.min(self.whole - first);
        self.first = first;
        let n = self.height as usize * w;
        shift(&mut self.sums, by * SUMS, n * SUMS);
        shift(&mut self.guides, by * GUIDES, n * GUIDES);
        shift(&mut self.counts, by, n);
    }

    /// Nothing is held any more.
    pub(crate) fn release(&mut self) {
        (self.sums, self.guides, self.counts) = (Vec::new(), Vec::new(), Vec::new());
    }

    /// Add a tile of an image of another size, each pixel where it lies in this smaller one of the same shape.
    pub(crate) fn add_small(&mut self, t: &TileSamples, width: u32, height: u32) {
        let place = |v: u32, from: u32, to: u32| (u64::from(v) * u64::from(to) / u64::from(from.max(1))) as usize;
        for i in 0..t.tile.pixels() {
            let (x, y) = (t.tile.x + i as u32 % t.tile.width, t.tile.y + i as u32 / t.tile.width);
            let to = self.at(place(x, width, self.width), place(y, height, self.whole));
            let add = (self.sums.as_chunks_mut::<SUMS>().0.get_mut(to), t.sums.as_chunks::<SUMS>().0.get(i));
            if let (Some(a), Some(b)) = add {
                a.iter_mut().zip(b).for_each(|(a, b)| *a += *b);
            }
            let add = (self.guides.as_chunks_mut::<GUIDES>().0.get_mut(to), t.guides.as_chunks::<GUIDES>().0.get(i));
            if let (Some(a), Some(b)) = add {
                a.iter_mut().zip(b).for_each(|(a, b)| *a += *b);
            }
            if let Some(c) = self.counts.get_mut(to) {
                *c = [c[0].saturating_add(t.samples), c[1].saturating_add(t.guided)];
            }
        }
    }

    /// This, with the pixels that have no samples yet from another one of the same shape.
    pub(crate) fn over(&self, below: &Film) -> Film {
        let mut out = self.clone();
        if below.counts.is_empty() {
            return out;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let empty = self.counts.iter().enumerate().filter(|(_, c)| c[0] == 0);
        for (i, _) in empty {
            let from = i / w * below.height as usize / h * below.width as usize + i % w * below.width as usize / w;
            fn copy<T: Copy>(to: &mut [T], from: &[T], i: usize, j: usize, n: usize) {
                if let (Some(a), Some(b)) = (to.get_mut(i * n..(i + 1) * n), from.get(j * n..(j + 1) * n)) {
                    a.copy_from_slice(b);
                }
            }
            copy(&mut out.sums, &below.sums, i, from, SUMS);
            copy(&mut out.guides, &below.guides, i, from, GUIDES);
            copy(&mut out.counts, &below.counts, i, from, 1);
        }
        out
    }

    /// Where a pixel of the image is held.
    pub(crate) fn at(&self, x: usize, y: usize) -> usize {
        y.saturating_sub(self.first as usize) * self.width as usize + x
    }

    /// Add a rendered tile. Each (pixel, sample) must be added once.
    pub fn merge(&mut self, t: &TileSamples) -> Result<(), Error> {
        let (r, b) = (t.tile.x.checked_add(t.tile.width), t.tile.y.checked_add(t.tile.height));
        let inside = r.is_some_and(|r| r <= self.width) && t.tile.y >= self.first && b.is_some_and(|b| b <= self.first + self.height);
        if !inside || t.sums.len() != t.tile.pixels() * SUMS || t.guides.len() != t.tile.pixels() * GUIDES {
            return Err(Error::Tile);
        }
        let w = t.tile.width as usize;
        for row in 0..t.tile.height as usize {
            let from = row * w;
            let to = self.at(t.tile.x as usize, t.tile.y as usize + row);
            fn add<T: Copy + std::ops::AddAssign>(into: &mut [T], from: &[T], at: (usize, usize), len: usize) {
                if let (Some(a), Some(b)) = (into.get_mut(at.0..at.0 + len), from.get(at.1..at.1 + len)) {
                    a.iter_mut().zip(b).for_each(|(a, b)| *a += *b);
                }
            }
            add(&mut self.sums, &t.sums, (to * SUMS, from * SUMS), w * SUMS);
            add(&mut self.guides, &t.guides, (to * GUIDES, from * GUIDES), w * GUIDES);
            if let Some(c) = self.counts.get_mut(to..to + w) {
                for c in c {
                    *c = [c[0].saturating_add(t.samples), c[1].saturating_add(t.guided)];
                }
            }
        }
        Ok(())
    }

    /// How uncertain the tones of a part of the image still are: 1 is the whole way from black to
    /// white. The worst of small blocks counts, so that a noisy corner is not lost in a calm wall.
    pub(crate) fn noise(&self, t: &Tile) -> f32 {
        const BLOCK: usize = 8;
        let (x0, y0) = (t.x as usize, t.y as usize);
        let mut worst = 0f64;
        for y in (0..t.height as usize).step_by(BLOCK) {
            for x in (0..t.width as usize).step_by(BLOCK) {
                let (mut sum, mut count) = (0.0, 0.0);
                for py in y0 + y..(y0 + y + BLOCK).min(y0 + t.height as usize) {
                    for px in x0 + x..(x0 + x + BLOCK).min(x0 + t.width as usize) {
                        let i = self.at(px, py);
                        let (Some(s), Some(c)) = (self.sums.get(i * SUMS..(i + 1) * SUMS), self.counts.get(i)) else { return f32::MAX };
                        if c[0] < 2 {
                            return f32::MAX;
                        }
                        let n = f64::from(c[0]);
                        let mean = (0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2]) / n;
                        // Of the mean; and as much as the tone x / (1 + x) changes with it.
                        let variance = (s[3] / n - mean * mean).max(0.0) / (n - 1.0);
                        sum += variance / (1.0 + mean).powi(4);
                        count += 1.0;
                    }
                }
                worst = worst.max(sum / f64::max(count, 1.0));
            }
        }
        worst.sqrt() as f32
    }

    /// Fewest samples any pixel held has.
    pub fn samples(&self) -> u32 {
        self.counts.iter().map(|c| c[0]).min().unwrap_or(0)
    }

    /// Average linear colour of a pixel, before exposure (in units of [`crate::Renderer::level`]).
    pub fn mean(&self, x: u32, y: u32) -> [f64; 3] {
        let i = self.at(x as usize, y as usize);
        let n = self.counts.get(i).map_or(0, |c| c[0]).max(1);
        [0, 1, 2].map(|k| self.sums.get(i * SUMS + k).copied().unwrap_or(0.0) / f64::from(n))
    }
}
