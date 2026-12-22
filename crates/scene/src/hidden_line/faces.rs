//! The faces that cover edges, arranged so that those over an edge are found quickly.

use bidcad_geom::{Vec2, Vec3};

/// Faces reach this much (metres) over their edges, so that nothing shows between neighbours.
const REACH: f64 = 1e-5;
/// A face covers what is at least this far (metres) behind it.
const BEHIND: f64 = 2e-4;
/// Gaps shorter than this (metres) between covered stretches are closed.
const CRUMB: f64 = 1e-4;
/// A face over more cells than this goes into the coarse grid.
const BIG: usize = 64;
/// Cells of the coarse grid are this much longer than those of the fine one.
const COARSE: f64 = 12.0;
/// Most cells of a grid, all together and in one direction.
const MAX_CELLS: usize = 1 << 19;
const MAX_ACROSS: f64 = 8192.0;

/// A triangle in the view: counter-clockwise, with its depth as a plane.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub v: [Vec3; 3],
    pub node: u32,
    /// Depth is `slope . (p - v[0]) + v[0].z`.
    slope: Vec2,
    margin: f64,
    lo: Vec2,
    hi: Vec2,
}

impl Face {
    /// Edge-on triangles come back with an endless slope; [`Faces::add`] leaves them out.
    pub fn new([a, b, c]: [Vec3; 3], node: u32) -> Face {
        let n = (b - a).cross(c - a);
        let v = if n.z < 0.0 { [a, c, b] } else { [a, b, c] };
        let slope = Vec2::new(-n.x / n.z, -n.y / n.z);
        let (p, q, r) = (a.xy(), b.xy(), c.xy());
        Face { v, node, slope, margin: BEHIND + 3.0 * REACH * slope.len(), lo: p.min(q).min(r), hi: p.max(q).max(r) }
    }

    fn top(&self) -> f64 {
        self.v.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max)
    }

    /// The stretch of a line that this face covers, as fractions of its length.
    fn cover(&self, a: Vec3, b: Vec3) -> Option<(f64, f64)> {
        let (mut s, mut t) = (0.0f64, 1.0f64);
        // Keeps where a quantity that changes evenly from `p` to `q` is positive.
        let mut keep = |p: f64, q: f64| {
            if p <= 0.0 && q <= 0.0 {
                return false;
            }
            if p < 0.0 {
                s = s.max(p / (p - q));
            } else if q < 0.0 {
                t = t.min(p / (p - q));
            }
            s < t
        };
        let depth = |p: Vec3| self.slope.dot(p.xy() - self.v[0].xy()) + self.v[0].z - p.z - self.margin;
        if !keep(depth(a), depth(b)) {
            return None;
        }
        let [x, y, z] = self.v.map(|p| p.xy());
        for (p, q) in [(x, y), (y, z), (z, x)] {
            let d = (q - p).normalized();
            let side = |o: Vec3| d.cross(o.xy() - p) + REACH;
            if !keep(side(a), side(b)) {
                return None;
            }
        }
        Some((s, t))
    }
}

/// Cells over the drawing, each with the faces that reach into it, those in front first.
#[derive(Default)]
struct Grid {
    /// Faces of every cell, one list after the other.
    list: Vec<u32>,
    /// Where the list of each cell starts.
    start: Vec<u32>,
    size: (usize, usize),
    lo: Vec2,
    cell: f64,
}

type Span = std::ops::RangeInclusive<usize>;

impl Grid {
    /// A grid with about `want` cells.
    fn new(lo: Vec2, hi: Vec2, want: f64) -> Grid {
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        let cell = ((w * h / want).sqrt()).max(w.max(h) / want.min(MAX_ACROSS)).max(1e-6);
        let n = |v: f64| ((v / cell).ceil() as usize).clamp(1, MAX_ACROSS as usize + 1);
        Grid { size: (n(w), n(h)), lo, cell, ..Grid::default() }
    }

    fn cells(&self, lo: Vec2, hi: Vec2) -> (Span, Span) {
        let at = |v: f64, o: f64, n: usize| (((v - o) / self.cell).floor().max(0.0) as usize).min(n.saturating_sub(1));
        let r = Vec2::new(REACH, REACH);
        let (lo, hi) = (lo - r, hi + r);
        (at(lo.x, self.lo.x, self.size.0)..=at(hi.x, self.lo.x, self.size.0), at(lo.y, self.lo.y, self.size.1)..=at(hi.y, self.lo.y, self.size.1))
    }

    /// Whether a face reaches into a cell.
    fn touches(&self, f: &Face, x: usize, y: usize) -> bool {
        let half = self.cell * 0.5;
        let mid = self.lo + Vec2::new(x as f64 + 0.5, y as f64 + 0.5) * self.cell;
        let [a, b, c] = f.v.map(|p| p.xy());
        [(a, b), (b, c), (c, a)].into_iter().all(|(p, q)| {
            let d = q - p;
            d.cross(mid - p) >= -(d.x.abs() + d.y.abs()) * half - d.len() * REACH * 2.0
        })
    }

    /// Puts faces into the cells; `rank` tells which are in front.
    fn fill(&mut self, faces: &[Face], which: &[u32], rank: &[u32]) {
        let mut count = vec![0u32; self.size.0 * self.size.1 + 1];
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        for i in which {
            let Some(f) = faces.get(*i as usize) else { continue };
            let (xs, ys) = self.cells(f.lo, f.hi);
            let few = xs.clone().count() * ys.clone().count() < 4;
            for y in ys {
                for x in xs.clone() {
                    if few || self.touches(f, x, y) {
                        let c = y * self.size.0 + x;
                        pairs.push((c as u32, *i));
                        if let Some(k) = count.get_mut(c) {
                            *k += 1;
                        }
                    }
                }
            }
        }
        let mut sum = 0;
        for c in &mut count {
            sum += std::mem::replace(c, sum);
        }
        self.list = vec![0; pairs.len()];
        let mut next = count.clone();
        for (c, i) in pairs {
            if let Some(n) = next.get_mut(c as usize) {
                if let Some(slot) = self.list.get_mut(*n as usize) {
                    *slot = i;
                }
                *n += 1;
            }
        }
        for w in count.windows(2) {
            if let [a, b] = w
                && let Some(l) = self.list.get_mut(*a as usize..*b as usize)
            {
                l.sort_unstable_by_key(|i| rank.get(*i as usize).copied().unwrap_or(0));
            }
        }
        self.start = count;
    }

    /// Calls `each` for the cells that a line goes through, with the faces in the cell and the
    /// stretch of the line in it. Ends when `each` returns false.
    fn along(&self, a: Vec2, b: Vec2, mut each: impl FnMut(&[u32], (f64, f64)) -> bool) {
        if self.start.is_empty() {
            return;
        }
        let d = b - a;
        let (xs, ys) = self.cells(a.min(b), a.max(b));
        // Where the line is between two values of one coordinate.
        let part = |a: f64, d: f64, lo: f64, hi: f64| {
            if d.abs() < 1e-12 {
                return (0.0, 1.0);
            }
            let (s, t) = ((lo - a) / d, (hi - a) / d);
            (s.min(t).clamp(0.0, 1.0), s.max(t).clamp(0.0, 1.0))
        };
        let edge = REACH * 2.0;
        for x in xs {
            let left = self.lo.x + x as f64 * self.cell;
            let (s, t) = part(a.x, d.x, left - edge, left + self.cell + edge);
            // The rows that the line crosses in this column.
            let (p, q) = (a.y + d.y * s, a.y + d.y * t);
            let rows = if d.x.abs() < 1e-12 { ys.clone() } else { self.cells(Vec2::new(a.x, p.min(q)), Vec2::new(a.x, p.max(q))).1 };
            for y in rows {
                let low = self.lo.y + y as f64 * self.cell;
                let (u, v) = part(a.y, d.y, low - edge, low + self.cell + edge);
                let c = y * self.size.0 + x;
                let (Some(from), Some(to)) = (self.start.get(c), self.start.get(c + 1)) else { continue };
                let faces = self.list.get(*from as usize..*to as usize).unwrap_or_default();
                if !faces.is_empty() && !each(faces, (s.max(u), t.min(v))) {
                    return;
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Faces {
    all: Vec<Face>,
    /// Faces over many cells, and all others.
    coarse: Grid,
    fine: Grid,
    /// The last edge each face was compared with.
    stamp: Vec<u32>,
    turn: u32,
}

impl Faces {
    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn get(&self, i: usize) -> Option<&Face> {
        self.all.get(i)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Face> {
        self.all.iter()
    }

    pub fn add(&mut self, f: Face) {
        if f.slope.is_finite() && f.slope.len() < 1e4 && f.v.iter().all(|p| p.is_finite()) {
            self.all.push(f);
        }
    }

    /// Call once after the last face was added.
    pub fn arrange(&mut self) {
        let Some((lo, hi)) = self.all.iter().map(|f| (f.lo, f.hi)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else { return };
        // Those in front first: most edges are covered by the first few.
        let top: Vec<f64> = self.all.iter().map(Face::top).collect();
        let mut order: Vec<u32> = (0..self.all.len() as u32).collect();
        let z = |i: &u32| top.get(*i as usize).copied().unwrap_or(0.0);
        order.sort_unstable_by(|a, b| z(b).total_cmp(&z(a)).then(a.cmp(b)));
        let mut rank = vec![0; order.len()];
        for (r, i) in order.iter().enumerate() {
            if let Some(k) = rank.get_mut(*i as usize) {
                *k = r as u32;
            }
        }
        let want = (self.all.len() as f64 * 0.5).clamp(64.0, MAX_CELLS as f64);
        self.fine = Grid::new(lo, hi, want);
        self.coarse = Grid::new(lo, hi, (want / (COARSE * COARSE)).max(16.0));
        let (many, few): (Vec<u32>, Vec<u32>) = order.iter().partition(|i| {
            self.all.get(**i as usize).is_some_and(|f| {
                let (xs, ys) = self.fine.cells(f.lo, f.hi);
                xs.count() * ys.count() > BIG
            })
        });
        self.coarse.fill(&self.all, &many, &rank);
        self.fine.fill(&self.all, &few, &rank);
        self.stamp = vec![0; self.all.len()];
    }

    /// The covered stretches of a line, in order and apart from each other.
    pub fn cover(&mut self, a: Vec3, b: Vec3, out: &mut Vec<(f64, f64)>) {
        out.clear();
        self.turn += 1;
        let low = a.z.min(b.z);
        let join = CRUMB / a.xy().dist(b.xy());
        for grid in [&self.coarse, &self.fine] {
            grid.along(a.xy(), b.xy(), |faces, here| {
                if within(out, here) {
                    return true;
                }
                for i in faces {
                    let (Some(f), Some(stamp)) = (self.all.get(*i as usize), self.stamp.get_mut(*i as usize)) else { continue };
                    if f.top() <= low {
                        break;
                    }
                    if std::mem::replace(stamp, self.turn) == self.turn {
                        continue;
                    }
                    if let Some(c) = f.cover(a, b) {
                        insert(out, c, join);
                        if within(out, here) {
                            break;
                        }
                    }
                }
                !full(out, join)
            });
            if full(out, join) {
                return;
            }
        }
    }
}

/// Whether a stretch is covered already.
fn within(list: &[(f64, f64)], (s, t): (f64, f64)) -> bool {
    list.iter().any(|c| c.0 <= s && c.1 >= t)
}

fn full(list: &[(f64, f64)], join: f64) -> bool {
    matches!(list, [(s, t)] if *s <= join && *t >= 1.0 - join)
}

/// Adds a stretch to an ordered list; what is closer than `join` becomes one.
fn insert(list: &mut Vec<(f64, f64)>, (mut s, mut t): (f64, f64), join: f64) {
    let from = list.partition_point(|x| x.1 + join < s);
    let to = list.partition_point(|x| x.0 <= t + join);
    if let Some(old) = list.get(from..to.max(from)) {
        for o in old {
            s = s.min(o.0);
            t = t.max(o.1);
        }
        list.splice(from..to.max(from), [(s, t)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_are_joined() {
        let mut l = Vec::new();
        for s in [(0.5, 0.6), (0.1, 0.2), (0.8, 0.9), (0.2001, 0.3), (0.55, 0.85)] {
            insert(&mut l, s, 0.001);
        }
        assert_eq!(l, [(0.1, 0.3), (0.5, 0.9)]);
    }

    #[test]
    fn a_tilted_face_covers_up_to_where_the_line_comes_through() {
        // Depth falls from 1 at x = 0 to -1 at x = 2.
        let f = Face::new([Vec3::new(0.0, -5.0, 1.0), Vec3::new(2.0, -5.0, -1.0), Vec3::new(1.0, 5.0, 0.0)], 0);
        let (s, t) = f.cover(Vec3::new(0.0, -4.0, 0.0), Vec3::new(2.0, -4.0, 0.0)).unwrap();
        assert!((s - 0.05).abs() < 1e-4 && (t - 0.5).abs() < 1e-3, "{s} {t}");
    }
}
