//! Lighter copies of meshes for other programs to show: edges are collapsed while the surface
//! stays within a distance of the original (quadric error metric, Garland and Heckbert 1997),
//! small loose pieces (leaves, blades, books) are thinned out, coordinates are rounded to what
//! the size of the object deserves, and flat pairs of triangles are joined to quads.
//!
//! Collapses keep one of the two ends, so every point left is a point of the original.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use bidcad_geom::Vec3;

/// A mesh to simplify: points and the triangles between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Surface {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Which point and triangle of the original each one was, when asked for.
    pub traced: Option<Trace>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Trace {
    pub points: Vec<u32>,
    pub triangles: Vec<u32>,
}

/// How far a mesh may be reduced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Budget {
    /// Farthest a point of the result may be from the original surface, about.
    pub error: f64,
    /// More triangles than this are not kept while `loose` allows removing more.
    pub most: usize,
    /// Farthest when there are more than `most` triangles.
    pub loose: f64,
    /// Whether small separate pieces may be left out, the others growing in their place.
    pub thin_out: bool,
}

fn ix(i: u32) -> usize {
    i as usize
}

fn to_u32(i: usize) -> Option<u32> {
    u32::try_from(i).ok()
}

fn finite(p: Vec3) -> bool {
    p.is_finite()
}

/// Largest side of the box around points.
pub(crate) fn extent(points: &[Vec3]) -> f64 {
    let (mut lo, mut hi) = (Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN));
    for p in points {
        lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    let d = hi - lo;
    let s = d.x.max(d.y).max(d.z);
    if s.is_finite() && s > 0.0 { s } else { 0.0 }
}

impl Surface {
    pub fn new(points: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Surface {
        Surface { points, triangles, traced: None }
    }

    /// Remembers through every step where points and triangles come from.
    pub fn trace(mut self) -> Surface {
        let numbers = |n: usize| (0..n).filter_map(to_u32).collect();
        self.traced = Some(Trace { points: numbers(self.points.len()), triangles: numbers(self.triangles.len()) });
        self
    }

    /// The same surface with equal points shared, unused points and empty triangles left out.
    pub fn welded(&self) -> Surface {
        let mut out = Surface { triangles: Vec::with_capacity(self.triangles.len()), ..Surface::default() };
        let mut trace = Trace::default();
        let mut place: Vec<Option<u32>> = vec![None; self.points.len()];
        // Adding zero makes -0 the same point as 0.
        let bits = |p: Vec3| [(p.x + 0.0).to_bits(), (p.y + 0.0).to_bits(), (p.z + 0.0).to_bits()];
        let mut seen: HashMap<[u64; 3], u32, Fast> = HashMap::with_capacity_and_hasher(self.points.len(), Fast);
        for (n, t) in self.triangles.iter().enumerate() {
            let mut now = [0u32; 3];
            let mut whole = true;
            for (to, i) in now.iter_mut().zip(t) {
                let (Some(p), Some(slot)) = (self.points.get(ix(*i)), place.get_mut(ix(*i))) else {
                    whole = false;
                    break;
                };
                *to = match *slot {
                    Some(n) => n,
                    None => {
                        let next = to_u32(out.points.len()).unwrap_or(u32::MAX);
                        let n = *seen.entry(bits(*p)).or_insert(next);
                        if n == next {
                            out.points.push(*p);
                            trace.points.extend(self.traced.as_ref().and_then(|t| t.points.get(ix(*i))));
                        }
                        *slot = Some(n);
                        n
                    }
                };
            }
            let [a, b, c] = now;
            if whole && a != b && b != c && a != c {
                out.triangles.push(now);
                trace.triangles.extend(self.traced.as_ref().and_then(|t| t.triangles.get(n)));
            }
        }
        out.traced = self.traced.is_some().then_some(trace);
        out
    }

    /// Points rounded to `digits` decimals (negative: to tens, hundreds), then welded.
    pub fn rounded(&self, digits: i32) -> Surface {
        let k = 10f64.powi(digits.clamp(-15, 15).abs());
        let round = |v: f64| {
            let r = if digits >= 0 { (v * k).round() / k } else { (v / k).round() * k };
            // No "-0" in files.
            if r.is_finite() { r + 0.0 } else { v }
        };
        let points = self.points.iter().map(|p| Vec3::new(round(p.x), round(p.y), round(p.z))).collect();
        Surface { points, triangles: self.triangles.clone(), traced: self.traced.clone() }.welded()
    }
}

/// Decimals that keep a surface this large within one part in 10 to the `parts`.
pub(crate) fn digits(size: f64, parts: i32) -> i32 {
    if !(size.is_finite() && size > 0.0) {
        return 6;
    }
    parts - (size.log10().floor() as i32).clamp(-12, 15)
}

/// A quick hash of a few numbers (only for tables of this module, where order does not matter).
#[derive(Clone, Copy, Default)]
pub(crate) struct Fast;

pub(crate) struct FastHasher(u64);

impl std::hash::BuildHasher for Fast {
    type Hasher = FastHasher;
    fn build_hasher(&self) -> FastHasher {
        FastHasher(0x9E37_79B9_7F4A_7C15)
    }
}

impl std::hash::Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }
    fn write_u64(&mut self, v: u64) {
        let x = (self.0 ^ v).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        self.0 = x ^ (x >> 32);
    }
}

/// Sum of squared distances to planes, weighted by area.
#[derive(Clone, Copy, Default)]
struct Quadric {
    xx: f64,
    xy: f64,
    xz: f64,
    yy: f64,
    yz: f64,
    zz: f64,
    x: f64,
    y: f64,
    z: f64,
    c: f64,
    /// Area behind the sum.
    w: f64,
}

impl Quadric {
    fn plane(n: Vec3, d: f64, w: f64) -> Quadric {
        Quadric {
            xx: n.x * n.x * w,
            xy: n.x * n.y * w,
            xz: n.x * n.z * w,
            yy: n.y * n.y * w,
            yz: n.y * n.z * w,
            zz: n.z * n.z * w,
            x: n.x * d * w,
            y: n.y * d * w,
            z: n.z * d * w,
            c: d * d * w,
            w,
        }
    }
    fn add(&mut self, o: &Quadric) {
        self.xx += o.xx;
        self.xy += o.xy;
        self.xz += o.xz;
        self.yy += o.yy;
        self.yz += o.yz;
        self.zz += o.zz;
        self.x += o.x;
        self.y += o.y;
        self.z += o.z;
        self.c += o.c;
        self.w += o.w;
    }
    /// Mean squared distance of `p` to the planes.
    fn at(&self, p: Vec3) -> f64 {
        let v = self.xx * p.x * p.x
            + self.yy * p.y * p.y
            + self.zz * p.z * p.z
            + 2.0 * (self.xy * p.x * p.y + self.xz * p.x * p.z + self.yz * p.y * p.z)
            + 2.0 * (self.x * p.x + self.y * p.y + self.z * p.z)
            + self.c;
        if self.w > 0.0 { (v / self.w).max(0.0) } else { 0.0 }
    }
}

/// Squared distance of `p` to the surfaces two points stand for: each on its own, so that the
/// small one is not lost in a large flat one.
fn cost(a: &Quadric, b: &Quadric, p: Vec3) -> f64 {
    a.at(p) + b.at(p)
}

/// An edge that may be collapsed: `from` goes to where `to` is.
struct Edge {
    cost: f64,
    from: u32,
    to: u32,
    /// Versions of both ends when the cost was computed.
    stamp: (u32, u32),
}

impl PartialEq for Edge {
    fn eq(&self, o: &Edge) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Edge {}
impl PartialOrd for Edge {
    fn partial_cmp(&self, o: &Edge) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Edge {
    /// The cheapest edge is the greatest: a heap gives it first. Equal costs are taken in a fixed
    /// order, so files do not change from one save to the next.
    fn cmp(&self, o: &Edge) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.from.cmp(&self.from)).then(o.to.cmp(&self.to))
    }
}

/// Most rounds over the edges of one surface.
const ROUNDS: usize = 8;

struct Work {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    alive: Vec<bool>,
    /// Triangles around each point; may name dead ones.
    around: Vec<Vec<u32>>,
    quadrics: Vec<Quadric>,
    stamp: Vec<u32>,
    left: usize,
    traced: Option<Trace>,
}

fn normal(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    (b - a).cross(c - a)
}

impl Work {
    /// `parts` tells apart triangles whose border must stay, by their number in the original.
    fn new(s: Surface, parts: &[u32]) -> Work {
        let n = s.points.len();
        let mut w = Work {
            alive: vec![true; s.triangles.len()],
            around: vec![Vec::new(); n],
            quadrics: vec![Quadric::default(); n],
            stamp: vec![0; n],
            left: s.triangles.len(),
            points: s.points,
            triangles: s.triangles,
            traced: s.traced,
        };
        let part = |i: usize| w.traced.as_ref().and_then(|t| t.triangles.get(i)).and_then(|i| parts.get(ix(*i))).copied();
        let part: Vec<Option<u32>> = if parts.is_empty() { Vec::new() } else { (0..w.triangles.len()).map(part).collect() };
        let part = |i: u32| part.get(ix(i)).copied().flatten();
        let mut sides: HashMap<(u32, u32), (u32, u32), Fast> = HashMap::with_capacity_and_hasher(w.triangles.len() * 2, Fast);
        for (i, t) in w.triangles.iter().enumerate() {
            let Some(i) = to_u32(i) else { break };
            let [a, b, c] = *t;
            let Some(q) = w.plane(*t) else { continue };
            for v in [a, b, c] {
                if let Some(r) = w.around.get_mut(ix(v)) {
                    r.push(i);
                }
                if let Some(k) = w.quadrics.get_mut(ix(v)) {
                    k.add(&q);
                }
            }
            for (a, b) in [(a, b), (b, c), (c, a)] {
                let e = sides.entry((a.min(b), a.max(b))).or_insert((0, i));
                // A border between two parts is as fixed as the outline of an open surface.
                e.0 += if e.0 == 1 && part(e.1) != part(i) { 0 } else { 1 };
            }
        }
        // The outline of an open surface stays where it is: a wall across each of its edges.
        let mut open: Vec<_> = sides.into_iter().filter(|(_, (n, _))| *n == 1).map(|(e, (_, t))| (e, t)).collect();
        open.sort_unstable();
        for ((a, b), t) in open {
            let Some(t) = w.triangles.get(ix(t)).copied() else { continue };
            let [Some(pa), Some(pb)] = [w.point(a), w.point(b)] else { continue };
            let [Some(x), Some(y), Some(z)] = t.map(|i| w.point(i)) else { continue };
            let side = pb - pa;
            let across = side.cross(normal(x, y, z)).normalized();
            if across == Vec3::ZERO {
                continue;
            }
            let q = Quadric::plane(across, -across.dot(pa), side.dot(side) * 20.0);
            for v in [a, b] {
                if let Some(k) = w.quadrics.get_mut(ix(v)) {
                    k.add(&q);
                }
            }
        }
        w
    }

    fn point(&self, i: u32) -> Option<Vec3> {
        self.points.get(ix(i)).copied()
    }

    fn plane(&self, t: [u32; 3]) -> Option<Quadric> {
        let [a, b, c] = [self.point(t[0])?, self.point(t[1])?, self.point(t[2])?];
        let n = normal(a, b, c);
        let l = n.len();
        if l > 0.0 && l.is_finite() {
            let n = n * (1.0 / l);
            Some(Quadric::plane(n, -n.dot(a), l * 0.5))
        } else {
            Some(Quadric::default())
        }
    }

    fn live(&self, v: u32) -> impl Iterator<Item = (u32, [u32; 3])> + '_ {
        self.around
            .get(ix(v))
            .into_iter()
            .flatten()
            .filter(|t| self.alive.get(ix(**t)).copied().unwrap_or(false))
            .filter_map(|t| Some((*t, *self.triangles.get(ix(*t))?)))
    }

    /// The better way to collapse the edge between two points.
    fn edge(&self, a: u32, b: u32) -> Option<Edge> {
        let (qa, qb) = (self.quadrics.get(ix(a))?, self.quadrics.get(ix(b))?);
        let (pa, pb) = (self.point(a)?, self.point(b)?);
        let (to_b, to_a) = (cost(qa, qb, pb), cost(qa, qb, pa));
        // Among equals, the shortest edge first keeps triangles well shaped.
        let short = (pa - pb).dot(pa - pb) * 1e-9;
        let (from, to, least) = if to_b < to_a || (to_b == to_a && a > b) { (a, b, to_b) } else { (b, a, to_a) };
        let cost = least + short;
        cost.is_finite().then_some(())?;
        Some(Edge { cost, from, to, stamp: (*self.stamp.get(ix(from))?, *self.stamp.get(ix(to))?) })
    }

    /// Whether `from` can go to `to` without folding the surface or joining what is separate.
    fn may(&self, from: u32, to: u32, near_from: &mut Vec<u32>, near_to: &mut Vec<u32>) -> bool {
        let Some(target) = self.point(to) else { return false };
        near_from.clear();
        near_to.clear();
        let mut shared = 0usize;
        for (_, t) in self.live(from) {
            near_from.extend(t.iter().filter(|v| **v != from));
            if t.contains(&to) {
                shared += 1;
                continue;
            }
            let [Some(a), Some(b), Some(c)] = t.map(|i| self.point(i)) else { return false };
            let before = normal(a, b, c);
            let [Some(a), Some(b), Some(c)] = t.map(|i| if i == from { Some(target) } else { self.point(i) }) else { return false };
            let after = normal(a, b, c);
            let (lb, la) = (before.len(), after.len());
            if lb > 0.0 && (la <= 1e-6 * (b - a).dot(b - a).max((c - a).dot(c - a)) || before.dot(after) < 0.35 * lb * la) {
                return false;
            }
        }
        if shared == 0 {
            return false;
        }
        for (_, t) in self.live(to) {
            near_to.extend(t.iter().filter(|v| **v != to));
        }
        near_from.sort_unstable();
        near_from.dedup();
        near_to.sort_unstable();
        near_to.dedup();
        // Points next to both ends: only those across the edge itself (the link condition).
        let both = near_from.iter().filter(|v| near_to.binary_search(v).is_ok()).count();
        both <= shared && near_from.len() + near_to.len() > 5
    }

    fn collapse(&mut self, from: u32, to: u32) {
        let mine = self.around.get_mut(ix(from)).map(std::mem::take).unwrap_or_default();
        let mut kept = Vec::with_capacity(mine.len());
        for t in mine {
            let Some(alive) = self.alive.get_mut(ix(t)).filter(|a| **a) else { continue };
            let Some(tri) = self.triangles.get_mut(ix(t)) else { continue };
            if tri.contains(&to) {
                *alive = false;
                self.left = self.left.saturating_sub(1);
                continue;
            }
            tri.iter_mut().filter(|v| **v == from).for_each(|v| *v = to);
            kept.push(t);
        }
        if let Some(q) = self.quadrics.get(ix(from)).copied()
            && let Some(k) = self.quadrics.get_mut(ix(to))
        {
            k.add(&q);
        }
        let alive = &self.alive;
        if let Some(r) = self.around.get_mut(ix(to)) {
            r.retain(|t| alive.get(ix(*t)).copied().unwrap_or(false));
            r.extend(kept);
        }
        for v in [from, to] {
            if let Some(s) = self.stamp.get_mut(ix(v)) {
                *s = s.wrapping_add(1);
            }
        }
    }

    /// Collapses until nothing more can go. An edge that could not be collapsed is tried again
    /// when what is around it has changed, in the next round.
    fn run(&mut self, budget: &Budget) {
        for _ in 0..ROUNDS {
            let before = self.left;
            self.round(budget);
            // The last few hundredths are not worth another round.
            if self.left == before || (before - self.left) * 32 < before && before > 64 {
                break;
            }
        }
    }

    fn round(&mut self, budget: &Budget) {
        let mut edges: Vec<(u32, u32)> = self
            .triangles
            .iter()
            .zip(&self.alive)
            .filter(|(_, a)| **a)
            .flat_map(|([a, b, c], _)| [(a, b), (b, c), (c, a)])
            .map(|(a, b)| (*a.min(b), *a.max(b)))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        let limits = [budget.error * budget.error, budget.loose * budget.loose];
        let top = limits[0].max(limits[1]);
        let mut heap: BinaryHeap<Edge> = edges.into_iter().filter_map(|(a, b)| self.edge(a, b)).filter(|e| e.cost <= top).collect();
        let (mut near_from, mut near_to) = (Vec::new(), Vec::new());
        while let Some(e) = heap.pop() {
            if e.cost > limits[0] && (self.left <= budget.most || e.cost > limits[1]) {
                break;
            }
            if (self.stamp.get(ix(e.from)).copied(), self.stamp.get(ix(e.to)).copied()) != (Some(e.stamp.0), Some(e.stamp.1)) {
                continue;
            }
            let (from, to) = if self.may(e.from, e.to, &mut near_from, &mut near_to) {
                (e.from, e.to)
            } else {
                // The other way round costs more; it is tried when it is still within the limit.
                let Some(p) = self.point(e.from) else { continue };
                let (Some(a), Some(b)) = (self.quadrics.get(ix(e.from)), self.quadrics.get(ix(e.to))) else { continue };
                let limit = if self.left > budget.most { top } else { limits[0] };
                if cost(a, b, p) > limit || !self.may(e.to, e.from, &mut near_from, &mut near_to) {
                    continue;
                }
                (e.to, e.from)
            };
            self.collapse(from, to);
            near_to.clear();
            near_to.extend(self.live(to).flat_map(|(_, t)| t).filter(|v| *v != to));
            near_to.sort_unstable();
            near_to.dedup();
            heap.extend(near_to.iter().filter_map(|v| self.edge(*v, to)).filter(|e| e.cost <= top));
        }
    }

    fn done(self) -> Surface {
        fn only<T>(list: Vec<T>, alive: &[bool]) -> Vec<T> {
            list.into_iter().zip(alive).filter(|(_, a)| **a).map(|(t, _)| t).collect()
        }
        let traced = self.traced.map(|t| Trace { triangles: only(t.triangles, &self.alive), ..t });
        Surface { points: self.points, triangles: only(self.triangles, &self.alive), traced }.welded()
    }
}

/// The number of the separate piece each triangle belongs to, and how many there are.
fn pieces(s: &Surface) -> (Vec<u32>, usize) {
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while let Some(p) = up.get(ix(i)).copied()
            && p != i
        {
            // Halve the path on the way.
            let above = up.get(ix(p)).copied().unwrap_or(p);
            if let Some(u) = up.get_mut(ix(i)) {
                *u = above;
            }
            i = above;
        }
        i
    }
    let mut up: Vec<u32> = (0..s.points.len()).filter_map(to_u32).collect();
    for [a, b, c] in &s.triangles {
        for (x, y) in [(*a, *b), (*b, *c)] {
            let (x, y) = (root(&mut up, x), root(&mut up, y));
            if let Some(u) = up.get_mut(ix(x.max(y))) {
                *u = x.min(y);
            }
        }
    }
    let mut number: HashMap<u32, u32, Fast> = HashMap::with_hasher(Fast);
    let of = s
        .triangles
        .iter()
        .map(|t| {
            let r = root(&mut up, t[0]);
            let next = to_u32(number.len()).unwrap_or(u32::MAX);
            *number.entry(r).or_insert(next)
        })
        .collect();
    (of, number.len())
}

/// Fewest separate pieces before some are left out.
const MANY_PIECES: usize = 48;
/// A piece larger than this part of the whole object always stays.
const LARGE_PIECE: f64 = 0.2;
/// Most a piece left grows to cover for its neighbours.
const MOST_GROWTH: f64 = 2.2;

/// Leaves out most small loose pieces of a surface that is above its budget (one leaf in four
/// says as much from a distance), growing the rest so that the whole stays as dense.
fn thin_out(s: Surface, most: usize) -> Surface {
    let (of, n) = pieces(&s);
    if n < MANY_PIECES || s.triangles.len() <= most {
        return s;
    }
    let whole = extent(&s.points);
    let mut boxes = vec![(Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN), 0usize); n];
    for (t, piece) in s.triangles.iter().zip(&of) {
        let Some(b) = boxes.get_mut(ix(*piece)) else { continue };
        b.2 += 1;
        for p in t.iter().filter_map(|i| s.points.get(ix(*i))) {
            b.0 = Vec3::new(b.0.x.min(p.x), b.0.y.min(p.y), b.0.z.min(p.z));
            b.1 = Vec3::new(b.1.x.max(p.x), b.1.y.max(p.y), b.1.z.max(p.z));
        }
    }
    let small = |(lo, hi, _): &(Vec3, Vec3, usize)| (*hi - *lo).len() < whole * LARGE_PIECE;
    let loose: usize = boxes.iter().filter(|b| small(b)).map(|b| b.2).sum();
    let fixed = s.triangles.len() - loose;
    let share = (most.saturating_sub(fixed).max(most / 3) as f64 / loose.max(1) as f64).min(1.0);
    if share >= 0.9 {
        return s;
    }
    let grow = (1.0 / share).sqrt().min(MOST_GROWTH);
    // Every piece adds its share; the ones that fill a whole stay. The order in the mesh follows
    // branches and rows, so this takes evenly from everywhere.
    let mut sum = 0.0;
    let kept: Vec<Option<f64>> = boxes
        .iter()
        .map(|b| {
            if !small(b) {
                return Some(1.0);
            }
            sum += share;
            (sum >= 1.0).then(|| {
                sum -= 1.0;
                grow
            })
        })
        .collect();
    let mut out = Surface { points: s.points.clone(), ..Surface::default() };
    let mut trace = Trace { points: s.traced.as_ref().map(|t| t.points.clone()).unwrap_or_default(), triangles: Vec::new() };
    for (i, (t, piece)) in s.triangles.iter().zip(&of).enumerate() {
        let Some(k) = kept.get(ix(*piece)).copied().flatten() else { continue };
        out.triangles.push(*t);
        trace.triangles.extend(s.traced.as_ref().and_then(|t| t.triangles.get(i)));
        let Some((lo, hi, _)) = boxes.get(ix(*piece)) else { continue };
        let middle = (*lo + *hi) * 0.5;
        for i in t {
            // From the original each time: points are shared by triangles of one piece only.
            if let (Some(p), Some(to)) = (s.points.get(ix(*i)), out.points.get_mut(ix(*i))) {
                *to = middle + (*p - middle) * k;
            }
        }
    }
    out.traced = s.traced.is_some().then_some(trace);
    out.welded()
}

/// A lighter copy of a surface. One with damaged points comes back as it is. `parts` has a number
/// for every triangle of a traced surface: borders between different ones stay in place.
pub(crate) fn simplify(s: &Surface, budget: &Budget, parts: &[u32]) -> Surface {
    if !s.points.iter().all(|p| finite(*p)) {
        return s.clone();
    }
    let mut s = s.welded();
    if budget.thin_out {
        s = thin_out(s, budget.most);
    }
    if s.triangles.len() <= 12 {
        return s;
    }
    let mut w = Work::new(s, parts);
    w.run(budget);
    w.done()
}

/// The faces of a surface with flat, convex pairs of triangles joined to quads.
pub(crate) fn faces(s: &Surface) -> Vec<([u32; 4], usize)> {
    let point = |i: u32| s.points.get(ix(i)).copied().unwrap_or(Vec3::ZERO);
    let mut sides: HashMap<(u32, u32), u32, Fast> = HashMap::with_capacity_and_hasher(s.triangles.len() * 3, Fast);
    for (i, [a, b, c]) in s.triangles.iter().enumerate() {
        let Some(i) = to_u32(i) else { break };
        for e in [(*a, *b), (*b, *c), (*c, *a)] {
            // An edge used twice in one direction belongs to nobody.
            sides.entry(e).and_modify(|t| *t = u32::MAX).or_insert(i);
        }
    }
    let mut used = vec![false; s.triangles.len()];
    let mut out = Vec::with_capacity(s.triangles.len());
    for (i, t) in s.triangles.iter().enumerate() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        let [a, b, c] = *t;
        let n = normal(point(a), point(b), point(c));
        let nl = n.len();
        // The longest side first: the diagonal of the quad.
        let mut turns = [[a, b, c], [b, c, a], [c, a, b]];
        turns.sort_by(|x, y| (point(y[1]) - point(y[0])).len().total_cmp(&(point(x[1]) - point(x[0])).len()));
        let mut quad = None;
        for [p, q, r] in turns {
            let Some(j) = sides.get(&(q, p)).copied().filter(|j| ix(*j) > i) else { continue };
            if used.get(ix(j)).copied().unwrap_or(true) {
                continue;
            }
            let Some(o) = s.triangles.get(ix(j)).and_then(|o| o.iter().find(|v| **v != p && **v != q)).copied() else { continue };
            let m = normal(point(q), point(p), point(o));
            let ml = m.len();
            if nl == 0.0 || ml == 0.0 || n.dot(m) < (1.0 - 1e-7) * nl * ml || o == r {
                continue;
            }
            // Convex, with every corner clearly a corner: p o q r going round.
            let ring = [p, o, q, r].map(point);
            let bends = (0..4usize).all(|k| {
                let at = |d: usize| ring.get((k + d) % 4).copied().unwrap_or(Vec3::ZERO);
                let (u, v) = (at(1) - at(0), at(2) - at(1));
                u.cross(v).dot(n) > 1e-4 * u.len() * v.len() * nl
            });
            if bends {
                quad = Some((j, [p, o, q, r]));
                break;
            }
        }
        match quad {
            Some((j, q)) => {
                if let Some(u) = used.get_mut(ix(j)) {
                    *u = true;
                }
                out.push((q, 4));
            }
            None => out.push(([a, b, c, c], 3)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn ball(n: u32, r: f64) -> Surface {
        let mut s = Surface::default();
        for j in 0..=n {
            for i in 0..2 * n {
                let (a, b) = (f64::from(i) / f64::from(n) * std::f64::consts::PI, f64::from(j) / f64::from(n) * std::f64::consts::PI);
                // The poles are one point each.
                let r2 = if j == 0 || j == n { 0.0 } else { b.sin() * r };
                s.points.push(v(r2 * a.cos(), r2 * a.sin(), -b.cos() * r));
            }
        }
        for j in 0..n {
            for i in 0..2 * n {
                let (a, b) = (j * 2 * n + i, j * 2 * n + (i + 1) % (2 * n));
                s.triangles.extend([[a, b, b + 2 * n], [a, b + 2 * n, a + 2 * n]]);
            }
        }
        s.welded()
    }

    fn volume(s: &Surface) -> f64 {
        s.triangles.iter().map(|t| t.map(|i| s.points[i as usize])).map(|[a, b, c]| a.cross(b).dot(c) / 6.0).sum()
    }

    fn closed(s: &Surface) -> bool {
        let mut n: HashMap<(u32, u32), i32> = HashMap::new();
        for [a, b, c] in &s.triangles {
            for (p, q) in [(a, b), (b, c), (c, a)] {
                *n.entry((*p.min(q), *p.max(q))).or_default() += if p < q { 1 } else { -1 };
            }
        }
        n.values().all(|v| *v == 0)
    }

    const PLAIN: Budget = Budget { error: 0.01, most: usize::MAX, loose: 0.01, thin_out: false };

    #[test]
    fn a_ball_gets_lighter_and_stays_a_ball() {
        let s = ball(64, 1.0);
        let t = simplify(&s, &PLAIN, &[]);
        assert!(t.triangles.len() * 6 < s.triangles.len(), "{} of {}", t.triangles.len(), s.triangles.len());
        assert!((volume(&t) / volume(&s) - 1.0).abs() < 0.04, "{} {}", volume(&t), volume(&s));
        assert!(closed(&s) && closed(&t));
        assert_eq!(simplify(&s, &PLAIN, &[]), t, "the same every time");
    }

    #[test]
    fn a_box_keeps_its_corners_and_becomes_six_quads() {
        // A cube with every side a grid of 6 by 6.
        let mut s = Surface::default();
        let sides: [(Vec3, Vec3, Vec3); 6] = [
            (v(0.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(1.0, 0.0, 0.0)),
            (v(0.0, 0.0, 1.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)),
            (v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)),
            (v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0)),
            (v(1.0, 1.0, 0.0), v(-1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)),
            (v(0.0, 1.0, 0.0), v(0.0, -1.0, 0.0), v(0.0, 0.0, 1.0)),
        ];
        for (o, a, b) in sides {
            let first = s.points.len() as u32;
            s.points.extend((0..49).map(|i| o + a * (f64::from(i % 7) / 6.0) + b * (f64::from(i / 7) / 6.0)));
            for i in (0..42u32).filter(|i| i % 7 < 6).map(|i| i + first) {
                s.triangles.extend([[i, i + 1, i + 8], [i, i + 8, i + 7]]);
            }
        }
        let s = s.rounded(9);
        assert!(closed(&s));
        let t = simplify(&s, &PLAIN, &[]);
        assert_eq!((t.points.len(), t.triangles.len()), (8, 12));
        assert!((volume(&t) - 1.0).abs() < 1e-9 && closed(&t));
        let f = faces(&t);
        assert_eq!((f.len(), f.iter().filter(|f| f.1 == 4).count()), (6, 6));
    }

    #[test]
    fn an_open_sheet_keeps_its_outline() {
        let mut s = Surface::default();
        s.points.extend((0..441).map(|i| v(f64::from(i % 21), f64::from(i / 21), 0.0)));
        for i in (0..420u32).filter(|i| i % 21 < 20) {
            s.triangles.extend([[i, i + 1, i + 22], [i, i + 22, i + 21]]);
        }
        let t = simplify(&s, &Budget { error: 0.1, most: 2, loose: 0.5, thin_out: true }, &[]);
        let area: f64 = t.triangles.iter().map(|f| f.map(|i| t.points[i as usize])).map(|[a, b, c]| normal(a, b, c).z / 2.0).sum();
        assert!((area - 400.0).abs() < 5.0, "{area}");
        assert!(t.triangles.len() <= 8, "{}", t.triangles.len());
        assert_eq!(extent(&t.points), 20.0);
    }

    #[test]
    fn loose_leaves_are_thinned_out_and_grow() {
        let mut s = Surface::default();
        for i in 0..5000u32 {
            let o = v(f64::from(i % 71), f64::from(i % 67), f64::from(i % 31));
            let n = s.points.len() as u32;
            s.points.extend([o, o + v(0.3, 0.0, 0.0), o + v(0.3, 0.3, 0.1), o + v(0.0, 0.3, 0.1)]);
            s.triangles.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        }
        let t = simplify(&s, &Budget { error: 0.001, most: 1000, loose: 0.001, thin_out: true }, &[]);
        assert!((800..1200).contains(&t.triangles.len()), "{}", t.triangles.len());
        assert!(extent(&t.points) > 60.0);
    }

    #[test]
    fn hostile_surfaces_never_panic() {
        let cases = [
            Surface::new(vec![v(f64::NAN, 0.0, 0.0); 4], vec![[0, 1, 2]]),
            Surface::new(vec![v(0.0, 0.0, 0.0); 4], vec![[0, 1, 2]; 40]),
            Surface::new(vec![v(1e300, 0.0, 0.0), v(0.0, 1e300, 0.0), v(0.0, 0.0, 1.0)], vec![[0, 1, 2]; 40]),
            Surface::new(vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)], vec![[0, 1, 9], [0, 0, 1], [u32::MAX, 1, 2]]),
        ];
        for s in cases {
            for b in [PLAIN, Budget { error: f64::NAN, most: 0, loose: f64::INFINITY, thin_out: true }] {
                let t = simplify(&s, &b, &[]);
                let _ = (faces(&t), t.rounded(digits(extent(&t.points), 4)), t.rounded(-400));
            }
        }
    }
}
