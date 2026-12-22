//! Index-safe access, hashing, tolerances, welding and small helpers shared by the kernel.
//!
//! Nothing in this crate indexes a slice directly: [`At::at`] returns the default for an index
//! out of range, so a defect can only produce a mesh that the closedness checks refuse, never a
//! panic.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use bidcad_geom::{Vec2, Vec3};

use crate::{MeshError, Result};

/// "No index".
pub(crate) const NONE: u32 = u32::MAX;

pub(crate) trait Ix: Copy {
    fn ix(self) -> usize;
}
impl Ix for u32 {
    #[inline]
    fn ix(self) -> usize {
        self as usize
    }
}
impl Ix for usize {
    #[inline]
    fn ix(self) -> usize {
        self
    }
}

pub(crate) trait At<T> {
    /// The element, or the default when `i` is out of range.
    fn at(&self, i: impl Ix) -> T;
    /// Store `v`, or do nothing when `i` is out of range.
    fn put(&mut self, i: impl Ix, v: T);
}

impl<T: Copy + Default> At<T> for [T] {
    #[inline]
    fn at(&self, i: impl Ix) -> T {
        self.get(i.ix()).copied().unwrap_or_default()
    }
    #[inline]
    fn put(&mut self, i: impl Ix, v: T) {
        if let Some(slot) = self.get_mut(i.ix()) {
            *slot = v;
        }
    }
}

/// A small multiplicative hasher: keys here are indices and grid cells, never hostile text.
#[derive(Clone, Copy, Default)]
pub(crate) struct Mix(u64);

impl Mix {
    #[inline]
    fn add(&mut self, w: u64) {
        self.0 = (self.0.rotate_left(23) ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.add(u64::from(*b));
        }
    }
    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.add(u64::from(v));
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.add(v);
    }
    #[inline]
    fn write_i64(&mut self, v: i64) {
        self.add(v as u64);
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.add(v as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        (self.0 ^ (self.0 >> 31)).wrapping_mul(0xD6E8_FEB8_6659_FD93)
    }
}

pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

/// Order-free key of an edge.
#[inline]
pub(crate) fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

/// Geometric tolerance for something of the given size (box diagonal) and distance from the
/// origin: 1e-9 of the size, but never below what doubles can resolve that far out.
pub(crate) fn tolerance(diagonal: f64, reach: f64) -> f64 {
    (diagonal * 1e-9).max(reach * 4e-14).max(1e-300)
}

pub(crate) fn invalid(msg: impl Into<String>) -> MeshError {
    MeshError::Invalid(msg.into())
}

/// A size that must be a positive number inside the drawing range.
pub(crate) fn positive(v: f64, what: &str) -> Result<f64> {
    if v.is_finite() && v > 0.0 && v <= bidcad_geom::MAX_COORD { Ok(v) } else { Err(invalid(format!("{what} must be a positive number"))) }
}

/// The largest distance allowed between a curve and its straight pieces.
pub(crate) fn check_tol(tol: f64) -> Result<f64> {
    positive(tol, "the curve tolerance")
}

pub(crate) fn in_range3(p: Vec3) -> bool {
    bidcad_geom::in_range(p.x) && bidcad_geom::in_range(p.y) && bidcad_geom::in_range(p.z)
}

pub(crate) fn in_range2(p: Vec2) -> bool {
    bidcad_geom::in_range(p.x) && bidcad_geom::in_range(p.y)
}

pub(crate) fn lerp3(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a + (b - a) * t
}

pub(crate) fn dist3(a: Vec3, b: Vec3) -> f64 {
    (a - b).len()
}

/// Unit vector, or zero for a vector too short to have a direction. Unlike `Vec3::normalized`
/// it does not treat small but accurate vectors (areas of tiny triangles) as zero.
pub(crate) fn unit(v: Vec3) -> Vec3 {
    let l = v.len();
    if l > 1e-300 && l.is_finite() { v * (1.0 / l) } else { Vec3::ZERO }
}

/// Twice the area vector of a triangle.
pub(crate) fn area_vector(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    (b - a).cross(c - a)
}

/// Two unit vectors that make a right-handed frame with the unit vector `n`: `u` horizontal and
/// `v` pointing up as far as possible. For a horizontal plane seen from above they are X and Y.
pub(crate) fn plane_axes(n: Vec3) -> (Vec3, Vec3) {
    let h = n.x.hypot(n.y);
    if h < 1e-9 {
        let u = Vec3::new(1.0, 0.0, 0.0);
        return (u, unit(n.cross(u)));
    }
    let u = Vec3::new(-n.y / h, n.x / h, 0.0);
    (u, unit(n.cross(u)))
}

/// Axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Aabb {
    pub lo: Vec3,
    pub hi: Vec3,
}

impl Default for Aabb {
    fn default() -> Self {
        let i = f64::INFINITY;
        Aabb { lo: Vec3::new(i, i, i), hi: Vec3::new(-i, -i, -i) }
    }
}

impl Aabb {
    pub fn of(points: impl IntoIterator<Item = Vec3>) -> Aabb {
        let mut b = Aabb::default();
        for p in points {
            b.add(p);
        }
        b
    }
    #[inline]
    pub fn add(&mut self, p: Vec3) {
        self.lo = Vec3::new(self.lo.x.min(p.x), self.lo.y.min(p.y), self.lo.z.min(p.z));
        self.hi = Vec3::new(self.hi.x.max(p.x), self.hi.y.max(p.y), self.hi.z.max(p.z));
    }
    #[inline]
    pub fn join(&mut self, o: &Aabb) {
        // An empty box has its corners swapped and must not count as two points.
        if !o.is_empty() {
            self.add(o.lo);
            self.add(o.hi);
        }
    }
    pub fn grown(self, d: f64) -> Aabb {
        let v = Vec3::new(d, d, d);
        Aabb { lo: self.lo - v, hi: self.hi + v }
    }
    #[inline]
    pub fn touches(&self, o: &Aabb) -> bool {
        self.lo.x <= o.hi.x && o.lo.x <= self.hi.x && self.lo.y <= o.hi.y && o.lo.y <= self.hi.y && self.lo.z <= o.hi.z && o.lo.z <= self.hi.z
    }
    pub fn is_empty(&self) -> bool {
        self.lo.x > self.hi.x
    }
    pub fn diagonal(&self) -> f64 {
        if self.is_empty() { 0.0 } else { (self.hi - self.lo).len() }
    }
    /// Largest coordinate magnitude.
    pub fn reach(&self) -> f64 {
        if self.is_empty() {
            return 0.0;
        }
        [self.lo.x, self.lo.y, self.lo.z, self.hi.x, self.hi.y, self.hi.z].into_iter().fold(0.0, |m, v| f64::max(m, v.abs()))
    }
    pub fn tolerance(&self) -> f64 {
        tolerance(self.diagonal(), self.reach())
    }
}

/// Points without duplicates: adding a point within the tolerance of an earlier one returns the
/// earlier one. Hash grid, so every lookup is constant time.
pub(crate) struct Pool {
    pub pts: Vec<Vec3>,
    pub tol: f64,
    cell: f64,
    head: FastMap<(i64, i64, i64), u32>,
    next: Vec<u32>,
}

impl Pool {
    pub fn new(tol: f64) -> Pool {
        let tol = tol.max(1e-300);
        Pool { pts: Vec::new(), tol, cell: tol * 4.0, head: FastMap::default(), next: Vec::new() }
    }

    #[inline]
    fn cell_of(&self, v: f64) -> i64 {
        (v / self.cell).floor() as i64
    }

    /// The nearest point within the tolerance.
    pub fn find(&self, p: Vec3) -> Option<u32> {
        let t = self.tol;
        let (x0, x1) = (self.cell_of(p.x - t), self.cell_of(p.x + t));
        let (y0, y1) = (self.cell_of(p.y - t), self.cell_of(p.y + t));
        let (z0, z1) = (self.cell_of(p.z - t), self.cell_of(p.z + t));
        let mut best: Option<(f64, u32)> = None;
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let mut i = self.head.get(&(x, y, z)).copied().unwrap_or(NONE);
                    while i != NONE {
                        let d = dist3(self.pts.at(i), p);
                        if d <= t && best.is_none_or(|(b, _)| d < b) {
                            best = Some((d, i));
                        }
                        i = self.next.get(i.ix()).copied().unwrap_or(NONE);
                    }
                }
            }
        }
        best.map(|(_, i)| i)
    }

    /// Index of `p`, added if there is no point there yet.
    pub fn add(&mut self, p: Vec3) -> u32 {
        if let Some(i) = self.find(p) {
            return i;
        }
        let i = self.pts.len() as u32;
        let key = (self.cell_of(p.x), self.cell_of(p.y), self.cell_of(p.z));
        self.pts.push(p);
        self.next.push(self.head.insert(key, i).unwrap_or(NONE));
        i
    }

    #[inline]
    pub fn at(&self, i: u32) -> Vec3 {
        self.pts.at(i)
    }
}

/// Union-find.
pub(crate) struct Sets(Vec<u32>);

impl Sets {
    pub fn new(n: usize) -> Sets {
        Sets((0..n as u32).collect())
    }
    pub fn find(&mut self, mut i: u32) -> u32 {
        loop {
            let p = self.0.get(i.ix()).copied().unwrap_or(i);
            if p == i {
                return i;
            }
            let g = self.0.get(p.ix()).copied().unwrap_or(p);
            self.0.put(i, g);
            i = g;
        }
    }
    /// The smaller root wins, so results do not depend on the order of joins.
    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0.put(a.max(b), a.min(b));
        }
    }
}
