//! Light remembered in space.
//!
//! Most of the light in a room has been scattered several times, and a path that wants all of it
//! goes from wall to wall. But after its first matte surface it only asks how light the next one
//! is, on the whole: a question that thousands of paths ask of the same few thousand patches. So
//! the patches are lit first, each by a number of paths of its own, and all others end there.
//! They are shorter and, as what they find is an average already, much less noisy.
//!
//! What is seen directly, in mirrors and through glass never ends in a patch, nor do paths that
//! come from so near that its size would show.
//!
//! Which patches there are comes from a sketch: a small picture with a path or so per pixel. Each
//! is lit from the places where the sketch touched it, so its light depends only on the scene and
//! the options, whoever works it out.

use std::collections::BTreeMap;

use crate::Error;
use crate::flat::{Reader, Source, Writer, words};
use crate::math::{V3, v3};
use crate::sampler::combine;

/// Side of the patches near the camera, metres, and how much of the distance to it a side may be.
const SIDE: f32 = 0.2;
const REACH: f32 = 0.02;
const LEVELS: u32 = 8;
/// A path must have come this many sides to end in a patch.
const NEAR: f32 = 1.5;
/// Where no patch is known, the average of those around: so many times twice as large.
const LIFTS: u32 = 3;
/// Most patches, and places one is lit from.
const MOST: usize = 200_000;
const PLACES: usize = 16;

/// A place where a path could end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub p: V3,
    /// Directions of the triangle and of the surface it stands for.
    pub ng: V3,
    pub n: V3,
}

/// A patch to light, and where from.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    key: u64,
    pub places: Vec<Spot>,
}

impl Patch {
    pub fn new((low, high): (u32, u32), places: Vec<Spot>) -> Patch {
        Patch { key: u64::from(low) | u64::from(high) << 32, places }
    }

    /// What its random numbers begin with.
    pub fn seed(&self) -> (u32, u32) {
        (self.key as u32, (self.key >> 32) as u32)
    }
}

/// The light of every patch that a white surface there would give back.
#[derive(Default)]
pub struct Memory {
    eye: V3,
    /// Number of the patch, or 0, and its light.
    table: Vec<(u64, V3)>,
}

/// Side of the patches around `p`, and its power of two.
fn side(p: V3, eye: V3) -> (f32, u32) {
    let far = (p - eye).len() * REACH;
    let (mut side, mut level) = (SIDE, 0);
    while side < far && level < LEVELS - 1 {
        (side, level) = (side * 2.0, level + 1);
    }
    (side, level)
}

/// The patch at `p` of a surface that looks to `n`: never 0.
fn key(p: V3, n: V3, side: f32, level: u32) -> u64 {
    let at = p * (1.0 / side);
    let place = [at.x, at.y, at.z].map(|x| u64::from(x.floor() as i32 as u32 & 0x3_ffff));
    let turn = [n.x, n.y, n.z].map(|x| (x * 1.3).round().clamp(-1.0, 1.0) as i32 + 1);
    let turn = (turn[0] * 9 + turn[1] * 3 + turn[2]) as u64 & 31;
    1 << 63 | u64::from(level) << 59 | turn << 54 | place[0] << 36 | place[1] << 18 | place[2]
}

fn start(key: u64) -> usize {
    combine(key as u32, (key >> 32) as u32) as usize
}

impl Memory {
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// Whether a path that comes from `dist` away may end at `p`.
    pub fn may_end(p: V3, eye: V3, dist: f32) -> bool {
        dist > NEAR * side(p, eye).0
    }

    /// The light at a spot. `uv` moves it about, so that the borders of patches become noise.
    pub fn at(&self, s: &Spot, uv: (f32, f32)) -> Option<V3> {
        if self.table.is_empty() {
            return None;
        }
        let (side, level) = side(s.p, self.eye);
        let f = crate::math::Frame::new(s.ng);
        let near = s.p + (f.t * (uv.0 - 0.5) + f.b * (uv.1 - 0.5)) * side;
        let around = |k: u32| self.find(key(s.p, s.ng, side * (1u32 << k) as f32, level + k));
        self.find(key(near, s.ng, side, level)).or_else(|| (0..=LIFTS).find_map(around))
    }

    fn find(&self, key: u64) -> Option<V3> {
        let n = self.table.len();
        let mut i = start(key) % n.max(1);
        for _ in 0..n {
            match self.table.get(i)? {
                (k, light) if *k == key => return Some(*light),
                (0, _) => return None,
                _ => i = (i + 1) % n,
            }
        }
        None
    }

    /// From the patches and their light, in the same order.
    pub fn new(eye: V3, patches: &[Patch], light: &[V3]) -> Memory {
        // Each patch, and the averages of ever larger ones.
        let mut all: BTreeMap<u64, (V3, f32)> = BTreeMap::new();
        for (p, l) in patches.iter().zip(light).take(MOST) {
            all.insert(p.key, (*l, 1.0));
        }
        for k in 1..=LIFTS {
            for (p, l) in patches.iter().zip(light).take(MOST) {
                let Some(at) = p.places.first() else { continue };
                let (side, level) = side(at.p, eye);
                let sum = all.entry(key(at.p, at.ng, side * (1u32 << k) as f32, level + k)).or_default();
                *sum = (sum.0 + *l, sum.1 + 1.0);
            }
        }
        let mut table = vec![(0, V3::ZERO); if all.is_empty() { 0 } else { (all.len() * 2).next_power_of_two() }];
        for (key, (sum, n)) in &all {
            let mut i = start(*key) % table.len();
            while table.get(i).is_some_and(|t| t.0 != 0) {
                i = (i + 1) % table.len();
            }
            if let Some(t) = table.get_mut(i) {
                *t = (*key, *sum * (1.0 / n));
            }
        }
        Memory { eye, table }
    }

    pub fn write(&self, out: &mut dyn FnMut(&[u8])) {
        let mut w = Writer::new(out);
        w.f32s(&<[f32; 3]>::from(self.eye));
        w.count(self.table.len());
        for (k, l) in &self.table {
            w.u32s(&[*k as u32, (*k >> 32) as u32]);
            w.f32s(&<[f32; 3]>::from(*l));
        }
        w.end();
    }

    pub fn read(source: &mut dyn Source) -> Result<Memory, Error> {
        let mut r = Reader::new(source);
        let eye = v3(r.f32()?, r.f32()?, r.f32()?);
        let n = r.count()?;
        let table = r.list::<20, _>(n, |b| {
            let w: [u32; 5] = words(b);
            (u64::from(w[0]) | u64::from(w[1]) << 32, V3::from([w[2], w[3], w[4]].map(f32::from_bits)))
        })?;
        if table.iter().any(|(_, l)| !(l.is_finite() && l.min_part() >= 0.0)) {
            return Err(Error::Bytes("not remembered light"));
        }
        Ok(Memory { eye, table })
    }
}

/// The patches that spots found lie on, in an order that depends on nothing else.
pub fn patches(eye: V3, spots: &[Spot]) -> Vec<Patch> {
    let mut found: BTreeMap<u64, Vec<Spot>> = BTreeMap::new();
    for s in spots.iter().filter(|s| s.p.is_finite() && s.n.is_finite() && s.ng.is_finite()) {
        let (side, level) = side(s.p, eye);
        found.entry(key(s.p, s.ng, side, level)).or_default().push(*s);
    }
    let few = |all: Vec<Spot>| {
        let n = all.len().min(PLACES);
        (0..n).filter_map(|i| all.get(i * all.len() / n).copied()).collect()
    };
    found.into_iter().take(MOST).map(|(key, all)| Patch { key, places: few(all) }).collect()
}

/// Spots as numbers, to send them.
pub fn to_numbers(s: &Spot) -> [f32; 9] {
    let ([a, b, c], [d, e, f], [g, h, i]) = (s.p.into(), s.ng.into(), s.n.into());
    [a, b, c, d, e, f, g, h, i]
}

pub fn from_numbers([a, b, c, d, e, f, g, h, i]: [f32; 9]) -> Spot {
    Spot { p: v3(a, b, c), ng: v3(d, e, f), n: v3(g, h, i) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_are_found_again() {
        let up = v3(0.0, 0.0, 1.0);
        let spot = |x: f32, y: f32| Spot { p: v3(x, y, 0.0), ng: up, n: up };
        let spots: Vec<Spot> = (0..400).map(|i| spot((i % 20) as f32 * 0.1, (i / 20) as f32 * 0.1)).collect();
        let eye = v3(0.0, 0.0, 2.0);
        let list = patches(eye, &spots);
        assert!((90..=121).contains(&list.len()), "{}", list.len());
        let light: Vec<V3> = list.iter().map(|p| p.places[0].p).collect();
        let m = Memory::new(eye, &list, &light);
        let mut bytes = Vec::new();
        m.write(&mut |b| bytes.extend(b));
        for m in [m, Memory::read(&mut &bytes[..]).unwrap()] {
            for s in &spots {
                let l = m.at(s, (0.5, 0.5)).unwrap();
                assert!((l - s.p).max_part() < 0.2 && (l - s.p).min_part() > -0.2);
            }
            // Nobody has been there, or it looks the other way.
            assert!(m.at(&spot(50.0, 0.0), (0.5, 0.5)).is_none());
            assert!(m.at(&Spot { ng: -up, ..spot(0.5, 0.5) }, (0.5, 0.5)).is_none());
        }
        assert!(Memory::read(&mut &bytes[..bytes.len() - 1]).is_err());
        assert!(Memory::default().at(&spots[0], (0.5, 0.5)).is_none() && Memory::new(eye, &[], &[]).is_empty());
    }
}
