//! Where a person can walk: the floors of the model, its stairs and the ground, as a grid.
//!
//! Every triangle is sorted into the columns of a grid as a piece of its height. On top of a
//! piece one can stand when there is headroom above it; standing places of neighbouring columns
//! are joined when the step between them is one a person takes. That finds floors, stairs of any
//! kind and terraces alike, and keeps out of walls and furniture without knowing what they are.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use bidcad_geom::{Vec2, Vec3};

use super::solid::{Solids, triangles};
use crate::Scene;

/// Side of a column, metres.
const CELL: f64 = 0.1;
/// Headroom a person needs, metres.
const HEADROOM: f32 = 1.78;
/// Highest step a person takes, metres.
const CLIMB: f32 = 0.27;
/// Most columns of a grid; larger models get wider ones.
const MAX_COLUMNS: usize = 1_500_000;
/// Most pieces of all columns together.
const MAX_PIECES: usize = 6_000_000;
/// Free ground around the model, metres.
const AROUND: f64 = 4.0;
/// Farther from walls than this nothing is gained, metres.
const EASY: f32 = 0.7;
const NONE: u32 = u32::MAX;

/// A place to stand.
#[derive(Clone, Copy, Debug)]
struct Place {
    column: u32,
    z: f32,
    /// Free height above it.
    top: f32,
    /// To the nearest wall, piece of furniture or edge, metres.
    clear: f32,
}

/// The places of a model where a person can stand and how they are joined.
#[derive(Clone, Debug)]
pub(super) struct Nav {
    lo: Vec2,
    cell: f64,
    wide: usize,
    deep: usize,
    /// First place of each column, and one more at the end.
    first: Vec<u32>,
    places: Vec<Place>,
}

#[derive(PartialEq)]
struct Next {
    cost: f32,
    at: u32,
}
impl Eq for Next {}
impl Ord for Next {
    fn cmp(&self, o: &Next) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.at.cmp(&self.at))
    }
}
impl PartialOrd for Next {
    fn partial_cmp(&self, o: &Next) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// A polygon cut to `keep(value) >= 0`, where `value` is linear.
fn clip(p: &[Vec3], value: impl Fn(Vec3) -> f64, out: &mut Vec<Vec3>) {
    out.clear();
    for (i, b) in p.iter().enumerate() {
        let Some(a) = p.get(if i == 0 { p.len() - 1 } else { i - 1 }) else { continue };
        let (va, vb) = (value(*a), value(*b));
        if (va < 0.0) != (vb < 0.0) {
            out.push(*a + (*b - *a) * (va / (va - vb)));
        }
        if vb >= 0.0 {
            out.push(*b);
        }
    }
}

const SIDES: [(i32, i32, f32); 8] = [
    (1, 0, 1.0),
    (0, 1, 1.0),
    (-1, 0, 1.0),
    (0, -1, 1.0),
    (1, 1, std::f32::consts::SQRT_2),
    (-1, 1, std::f32::consts::SQRT_2),
    (-1, -1, std::f32::consts::SQRT_2),
    (1, -1, std::f32::consts::SQRT_2),
];

/// What a way costs per metre so close to a wall.
fn weight(clear: f32) -> f32 {
    let tight = (1.0 - clear / EASY).max(0.0);
    1.0 + 6.0 * tight * tight
}

impl Nav {
    /// `None` when there is nothing to stand on.
    pub fn new(scene: &Scene, solids: &Solids) -> Option<Nav> {
        let (lo, hi) = solids.bounds.filter(|(a, b)| a.is_finite() && b.is_finite())?;
        let (lo2, size) = (lo.xy() - Vec2::new(AROUND, AROUND), (hi - lo).xy() + Vec2::new(AROUND, AROUND) * 2.0);
        let cell = CELL.max((size.x * size.y / MAX_COLUMNS as f64).sqrt()).max(size.x.max(size.y) / 30_000.0);
        let (wide, deep) = ((size.x / cell).ceil() as usize + 1, (size.y / cell).ceil() as usize + 1);
        let mut pieces: Vec<(u32, f32, f32)> = Vec::new();
        for n in &scene.nodes {
            let Some(mesh) = scene.meshes.get(n.mesh as usize) else { continue };
            let points: Vec<Vec3> = mesh
                .positions
                .iter()
                .map(|[x, y, z]| {
                    let p = n.transform.apply(Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z)));
                    Vec3::new((p.x - lo2.x) / cell, (p.y - lo2.y) / cell, p.z)
                })
                .collect();
            for t in triangles(n, mesh, &solids.doors).0 {
                let [Some(a), Some(b), Some(c)] = t.map(|i| points.get(i as usize).copied()) else { continue };
                if a.is_finite() && b.is_finite() && c.is_finite() {
                    sort_in(&[a, b, c], wide, deep, &mut pieces);
                }
                if pieces.len() > MAX_PIECES {
                    return None;
                }
            }
        }
        if let Some(z) = solids.ground() {
            for i in 0..wide * deep {
                let p = lo2 + Vec2::new((i % wide) as f64 + 0.5, (i / wide) as f64 + 0.5) * cell;
                if !solids.ground_is_open(p) {
                    pieces.push((i as u32, z as f32 - 0.05, z as f32));
                }
            }
        }
        pieces.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut nav = Nav { lo: lo2, cell, wide, deep, first: vec![0; wide * deep + 1], places: Vec::new() };
        for run in pieces.chunk_by(|a, b| a.0 == b.0) {
            let Some(column) = run.first().map(|p| p.0) else { continue };
            let mut high = f32::NEG_INFINITY;
            for (_, a, b) in run {
                if high.is_finite() && a - high >= HEADROOM {
                    nav.places.push(Place { column, z: high, top: *a, clear: 0.0 });
                }
                high = high.max(*b);
            }
            nav.places.push(Place { column, z: high, top: f32::INFINITY, clear: 0.0 });
        }
        for p in &nav.places {
            if let Some(n) = nav.first.get_mut(p.column as usize + 1) {
                *n += 1;
            }
        }
        let mut sum = 0;
        for n in &mut nav.first {
            sum += *n;
            *n = sum;
        }
        nav.measure();
        (!nav.places.is_empty()).then_some(nav)
    }

    fn place(&self, i: u32) -> Option<&Place> {
        self.places.get(i as usize)
    }

    /// The place next to `p` in a direction, when one can step there.
    fn next(&self, p: &Place, dx: i32, dy: i32) -> u32 {
        let (x, y) = ((p.column as usize % self.wide) as i64 + i64::from(dx), (p.column as usize / self.wide) as i64 + i64::from(dy));
        if x < 0 || y < 0 || x >= self.wide as i64 || y >= self.deep as i64 {
            return NONE;
        }
        let c = y as usize * self.wide + x as usize;
        let (Some(a), Some(b)) = (self.first.get(c), self.first.get(c + 1)) else { return NONE };
        for i in *a..*b {
            if let Some(q) = self.place(i)
                && (q.z - p.z).abs() <= CLIMB
                && q.top.min(p.top) - q.z.max(p.z) >= HEADROOM
            {
                return i;
            }
        }
        NONE
    }

    /// How far each place is from the nearest edge.
    fn measure(&mut self) {
        let mut heap = BinaryHeap::new();
        let mut clear = vec![f32::INFINITY; self.places.len()];
        for (i, p) in self.places.iter().enumerate() {
            if SIDES.iter().any(|(x, y, _)| self.next(p, *x, *y) == NONE)
                && let Some(c) = clear.get_mut(i)
            {
                *c = 0.5;
                heap.push(Next { cost: 0.5, at: i as u32 });
            }
        }
        while let Some(Next { cost, at }) = heap.pop() {
            let Some(p) = self.place(at) else { continue };
            if clear.get(at as usize).is_none_or(|c| cost > *c) {
                continue;
            }
            for (x, y, long) in SIDES {
                let n = self.next(p, x, y);
                if let Some(c) = clear.get_mut(n as usize)
                    && cost + long < *c
                {
                    *c = cost + long;
                    heap.push(Next { cost: cost + long, at: n });
                }
            }
        }
        let cell = self.cell as f32;
        for (p, c) in self.places.iter_mut().zip(clear) {
            p.clear = c * cell;
        }
    }

    fn column(&self, p: Vec2) -> Option<usize> {
        let q = (p - self.lo) * (1.0 / self.cell);
        let (x, y) = (q.x.floor(), q.y.floor());
        (x >= 0.0 && y >= 0.0 && x < self.wide as f64 && y < self.deep as f64).then(|| y as usize * self.wide + x as usize)
    }

    fn middle(&self, p: &Place) -> Vec3 {
        let (x, y) = (p.column as usize % self.wide, p.column as usize / self.wide);
        (self.lo + Vec2::new(x as f64 + 0.5, y as f64 + 0.5) * self.cell).to3(f64::from(p.z))
    }

    /// The place at `p` whose floor is closest to `p.z`, within `up` metres.
    fn stand(&self, p: Vec3, up: f64) -> Option<u32> {
        let c = self.column(p.xy())?;
        let (a, b) = (*self.first.get(c)?, *self.first.get(c + 1)?);
        let off = |i: u32| self.place(i).map_or(f64::INFINITY, |q| (f64::from(q.z) - p.z).abs());
        (a..b).min_by(|i, j| off(*i).total_cmp(&off(*j))).filter(|i| off(*i) <= up)
    }

    /// How much room there is around somebody standing at `p`.
    pub fn clear(&self, p: Vec3) -> f64 {
        self.stand(p, 0.4).and_then(|i| self.place(i)).map_or(0.0, |q| f64::from(q.clear))
    }

    /// The height of the floor at `p`.
    pub fn floor(&self, p: Vec3) -> Option<f64> {
        self.stand(p, 0.4).and_then(|i| self.place(i)).map(|q| f64::from(q.z))
    }

    /// The nearest place to stand with some room, on a floor at most `below` under `eye`.
    pub fn nearest(&self, eye: Vec3, reach: f64, below: f64) -> Option<u32> {
        self.near(eye, reach, below).into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    /// The same, but only a place `free` says yes to.
    pub fn nearest_free(&self, eye: Vec3, reach: f64, below: f64, free: impl Fn(Vec3) -> bool) -> Option<u32> {
        let mut all = self.near(eye, reach, below);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|b| b.1).find(|i| self.point(*i).is_some_and(&free))
    }

    /// Places to stand around `eye`, each with how far off it is.
    fn near(&self, eye: Vec3, reach: f64, below: f64) -> Vec<(f64, u32)> {
        let n = (reach / self.cell).ceil() as i64;
        let mut out = Vec::new();
        let Some(c) = self.column(eye.xy()) else { return out };
        let (x0, y0) = ((c % self.wide) as i64, (c / self.wide) as i64);
        for (dx, dy) in (-n..=n).flat_map(|y| (-n..=n).map(move |x| (x, y))) {
            let (x, y) = (x0 + dx, y0 + dy);
            if x < 0 || y < 0 || x >= self.wide as i64 || y >= self.deep as i64 {
                continue;
            }
            let c = y as usize * self.wide + x as usize;
            let (Some(a), Some(b)) = (self.first.get(c), self.first.get(c + 1)) else { continue };
            for i in *a..*b {
                let Some(p) = self.place(i) else { continue };
                let under = eye.z - f64::from(p.z);
                if !(-0.05..=below).contains(&under) || p.clear < 0.2 {
                    continue;
                }
                let off = (dx as f64).hypot(dy as f64) * self.cell + (under - super::EYE_HEIGHT).abs() * 0.3;
                if off <= reach + 2.0 {
                    out.push((off, i));
                }
            }
        }
        out
    }

    /// Places all over an area at a height, with the room around them.
    pub fn over(&self, inside: impl Fn(Vec2) -> bool, z: f64, lo: Vec2, hi: Vec2, every: f64) -> Vec<(u32, Vec3, f64)> {
        let n = |a: f64, b: f64| (((b - a) / every).ceil() as usize).clamp(1, 400);
        let (nx, ny) = (n(lo.x, hi.x), n(lo.y, hi.y));
        let mut out = Vec::new();
        for i in 0..nx * ny {
            let p = lo + Vec2::new(((i % nx) as f64 + 0.5) * (hi.x - lo.x) / nx as f64, ((i / nx) as f64 + 0.5) * (hi.y - lo.y) / ny as f64);
            if inside(p)
                && let Some(k) = self.stand(p.to3(z), 0.2)
                && let Some(q) = self.place(k)
            {
                out.push((k, self.middle(q), f64::from(q.clear)));
            }
        }
        out
    }

    pub fn point(&self, i: u32) -> Option<Vec3> {
        self.place(i).map(|p| self.middle(p))
    }

    /// Costs from a place to every other one within reach, and where each was come from.
    pub fn reach(&self, from: u32, narrow: f64, to: Option<u32>) -> (Vec<f32>, Vec<u32>) {
        let mut cost = vec![f32::INFINITY; self.places.len()];
        let mut back = vec![NONE; self.places.len()];
        let mut heap = BinaryHeap::new();
        if let Some(c) = cost.get_mut(from as usize) {
            *c = 0.0;
            heap.push(Next { cost: 0.0, at: from });
        }
        let narrow = narrow as f32;
        while let Some(Next { cost: so_far, at }) = heap.pop() {
            if to == Some(at) {
                break;
            }
            let Some(p) = self.place(at) else { continue };
            if cost.get(at as usize).is_none_or(|c| so_far > *c) {
                continue;
            }
            for (x, y, long) in SIDES {
                let n = self.next(p, x, y);
                let Some(q) = self.place(n).filter(|q| q.clear >= narrow) else { continue };
                // Steps are taken when there is no other way.
                let climb = (q.z - p.z).abs() * 2.0;
                let c = so_far + long * self.cell as f32 * weight(q.clear.min(p.clear)) + climb;
                if let Some(old) = cost.get_mut(n as usize)
                    && c < *old
                {
                    *old = c;
                    if let Some(b) = back.get_mut(n as usize) {
                        *b = at;
                    }
                    heap.push(Next { cost: c, at: n });
                }
            }
        }
        (cost, back)
    }

    /// The best way between two places, on the floor; through narrow places only when needed.
    pub fn way(&self, from: u32, to: u32) -> Option<Vec<Vec3>> {
        [0.3, 0.2, 0.12].iter().find_map(|narrow| {
            let (cost, back) = self.reach(from, *narrow, Some(to));
            cost.get(to as usize).filter(|c| c.is_finite())?;
            let mut out = Vec::new();
            let mut at = to;
            while at != NONE && out.len() <= self.places.len() {
                out.push(self.point(at)?);
                at = back.get(at as usize).copied().unwrap_or(NONE);
            }
            out.reverse();
            Some(out)
        })
    }
}

/// Put a triangle into the columns it lies over. x and y are in columns, z in metres.
fn sort_in(t: &[Vec3; 3], wide: usize, deep: usize, out: &mut Vec<(u32, f32, f32)>) {
    let [a, b, c] = t;
    let span = |f: &dyn Fn(&Vec3) -> f64, n: usize| {
        let (lo, hi) = (f(a).min(f(b)).min(f(c)), f(a).max(f(b)).max(f(c)));
        (lo.floor().max(0.0) as usize, (hi.floor().max(-1.0) + 1.0).min(n as f64) as usize)
    };
    let ((x0, x1), (y0, y1)) = (span(&|p| p.x, wide), span(&|p| p.y, deep));
    let heights = |p: &[Vec3]| p.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.z), h.max(q.z)));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    if x1 - x0 == 1 && y1 - y0 == 1 {
        let (l, h) = heights(t);
        out.push(((y0 * wide + x0) as u32, l as f32, h as f32));
        return;
    }
    let (mut row, mut half, mut cut) = (Vec::new(), Vec::new(), Vec::new());
    for y in y0..y1 {
        clip(t, |p| p.y - y as f64, &mut half);
        clip(&half, |p| (y + 1) as f64 - p.y, &mut row);
        if row.is_empty() {
            continue;
        }
        let (l, r) = row.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, r), p| (l.min(p.x), r.max(p.x)));
        let (from, to) = ((l.floor().max(0.0) as usize).max(x0), ((r.floor() + 1.0).max(0.0) as usize).min(x1));
        for x in from..to {
            clip(&row, |p| p.x - x as f64, &mut half);
            clip(&half, |p| (x + 1) as f64 - p.x, &mut cut);
            if !cut.is_empty() {
                let (l, h) = heights(&cut);
                out.push(((y * wide + x) as u32, l as f32, h as f32));
            }
        }
    }
}
