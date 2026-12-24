//! Walls without a word from the layers: found by the way walls are drawn and by what they join.
//!
//! A sheet that comes from paper has no layer "walls", and beds, counters, rugs, floor boards and
//! dimension lines are pairs of parallel lines too. What tells a wall from them is asked in turn:
//!
//! 1. Lines in a row at even steps are boards, tiles or treads, and a line with a bubble at its end
//!    or made of dashes is an axis: neither is the face of a wall.
//! 2. Filled shapes as wide as a wall come first, then pairs of parallel faces. A stretch of a face
//!    has one wall on each of its sides at most.
//! 3. Every candidate gets a score from what lies in it, from its ends (joined to another wall, at
//!    a door, or closed by a line), from how usual its thickness is on the sheet, and against the
//!    candidates that lie along it. As a wall is known by the walls it joins, this goes round a few
//!    times.
//! 4. The good ones that hang together are a plan when they have doors, or are the longest part.
//!    A rug, a pool or a table hangs together only with itself.
//!
//! What stays between yes and no is handed back as [`Maybe`] and not built.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_geom::{Bounds2, BoxTree, Segment, Vec2, point_in_polygon};

use super::{
    LayerRole, Work,
    bands::{self, Band, connected, free, near_parallel},
    carrier::Carrier,
    flatten::{ArcP, LineP, Sheet, Tag},
    openings::{self, Swing},
    poly,
};

/// Rows of lines are looked for with steps up to this, in metres.
const STEP: f64 = 0.7;
/// Fewest lines of a row, and how far it reaches at least unless it has [`MANY`].
const ROW: usize = 4;
const ROW_SPAN: f64 = 0.55;
const MANY: usize = 8;
/// Lines a row can go on by on each side.
const FIELD: usize = 200;
/// Widest gap between two walls in line that are one wall with an opening.
const OPENING: f64 = 3.3;
/// The same with glass drawn from one to the other.
const GLASS: f64 = 6.5;
/// Shorter pieces are not looked at, unless they are filled.
const SHORT: f64 = 0.15;
/// From this score on a candidate is a wall (the best one has 1).
const WALL: f64 = 0.35;
/// From this score on it is worth a question.
const MAYBE: f64 = 0.2;
/// The least length of walls that is a plan, in metres.
const LEAST: f64 = 6.0;
/// Turns of scoring; it has settled well before.
const TURNS: usize = 12;
/// Times it starts again without the parts that turned out to be something else.
const ROUNDS: usize = 3;
/// Caps on what is kept: faces, neighbours of faces, candidates, questions.
const MAX_FACES: usize = 60_000;
const MAX_NEAR: usize = 3_000_000;
const MAX_CANDS: usize = 12_000;
const MAX_MAYBE: usize = 60;

/// Two lines that can be the sides of a wall, where it is not certain that they are.
#[derive(Clone, Debug)]
pub(super) struct Maybe {
    pub a: Vec2,
    pub b: Vec2,
    pub t: f64,
    pub src: Vec<u32>,
    pub why: &'static str,
}

#[derive(Debug, Default)]
pub(super) struct Shapes {
    pub bands: Vec<Band>,
    pub maybe: Vec<Maybe>,
    /// The objects that are axes and section lines.
    pub axes: BTreeSet<u32>,
}

/// Another face along a face.
#[derive(Clone, Copy, Debug)]
struct Near {
    /// How far to the left.
    off: f64,
    j: usize,
    /// Its ends, along this face.
    s0: f64,
    s1: f64,
}

/// A straight face.
#[derive(Clone, Debug)]
struct Face {
    o: Vec2,
    d: Vec2,
    len: f64,
    src: Vec<u32>,
    /// (row, place in it)
    rows: Vec<(usize, i64)>,
    /// A line inside a row.
    inner: bool,
    /// Used by a wall on the left, and on the right.
    used: [Vec<(f64, f64)>; 2],
}

impl Face {
    fn at(&self, s: f64) -> Vec2 {
        self.o + self.d * s
    }
    fn end(&self) -> Vec2 {
        self.at(self.len)
    }
    fn in_row(&self) -> bool {
        !self.rows.is_empty()
    }
}

/// A piece that can be a wall.
#[derive(Clone, Debug, Default)]
struct Cand {
    o: Vec2,
    d: Vec2,
    s0: f64,
    s1: f64,
    t: f64,
    /// The faces it is made of; filled ones have their own numbers.
    key: (bool, usize, usize),
    src: Vec<u32>,
    solid: bool,
    /// Share of its length with a line of a row in it.
    board: f64,
    /// Whether an end is at a door: 1 in line with it, less beside it.
    door: [f64; 2],
    /// Whether a line closes an end.
    cap: [bool; 2],
    /// Candidates an end joins, and how well.
    joins: [Vec<(usize, f64)>; 2],
    /// Candidates that lie along it, and along how much of it.
    along: Vec<(usize, f64)>,
    prior: f64,
    score: f64,
}

impl Cand {
    fn len(&self) -> f64 {
        self.s1 - self.s0
    }
    fn at(&self, s: f64) -> Vec2 {
        self.o + self.d * s
    }
    fn param(&self, p: Vec2) -> f64 {
        (p - self.o).dot(self.d)
    }
    fn side(&self, p: Vec2) -> f64 {
        self.d.cross(p - self.o)
    }
    fn end(&self, e: usize) -> Vec2 {
        self.at(if e == 0 { self.s0 } else { self.s1 })
    }
    /// Ends of another one along this one.
    fn span(&self, o: &Cand) -> (f64, f64) {
        let (a, b) = (self.param(o.end(0)), self.param(o.end(1)));
        (a.min(b), a.max(b))
    }
    fn mid(&self) -> Vec2 {
        self.at((self.s0 + self.s1) / 2.0)
    }
    fn bounds(&self) -> Bounds2 {
        let n = self.d.perp() * (self.t / 2.0);
        let (a, b) = (self.end(0), self.end(1));
        Bounds2::from_points([a - n, a + n, b - n, b + n])
    }
    /// The same piece from `a` to `b`.
    fn part(&self, a: f64, b: f64) -> Cand {
        Cand { s0: a, s1: b, ..self.clone() }
    }
    fn parallel(&self, o: &Cand) -> bool {
        self.d.cross(o.d).abs() < 0.02
    }
    fn band(&self) -> Band {
        Band { c: Carrier::Line { o: self.o, d: self.d }, s0: self.s0, s1: self.s1, t: self.t, src: self.src.clone() }
    }
}

/// Boxes that can be asked for what lies near.
struct Boxes(BoxTree);

impl Boxes {
    fn new(it: impl Iterator<Item = Bounds2>) -> Boxes {
        let ok = |b: &Bounds2| b.is_finite() && !b.is_empty();
        Boxes(BoxTree::bulk_load(it.enumerate().filter(|(_, b)| ok(b)).map(|(i, b)| ([b.min.x, b.min.y], [b.max.x, b.max.y], i as u32)).collect()))
    }
    /// Indices of the boxes that touch `b`, in order.
    fn near(&self, b: &Bounds2) -> Vec<usize> {
        let mut out = Vec::new();
        if b.is_finite() && !b.is_empty() {
            self.0.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut out);
        }
        out.sort_unstable();
        out.into_iter().map(|i| i as usize).collect()
    }
}

fn faces(lines: &[LineP], work: &mut Work) -> Vec<Face> {
    let mut out: Vec<Face> = bands::faces(lines, work)
        .into_iter()
        .take(MAX_FACES)
        .map(|f| Face {
            o: f.a,
            d: (f.b - f.a).normalized(),
            len: f.a.dist(f.b),
            src: f.src,
            rows: Vec::new(),
            inner: false,
            used: [Vec::new(), Vec::new()],
        })
        .collect();
    out.retain(|f| f.len > 0.02);
    out
}

/// For every face the ones parallel to it within `reach` that lie along it.
fn neighbours(faces: &[Face], reach: f64, work: &mut Work) -> Vec<Vec<Near>> {
    let ends: Vec<(Vec2, Vec2)> = faces.iter().map(|f| (f.o, f.end())).collect();
    let mut out: Vec<Vec<Near>> = vec![Vec::new(); faces.len()];
    let mut n = 0usize;
    near_parallel(&ends, reach, work, &mut |i, j| {
        let (Some(f), Some(g)) = (faces.get(i), faces.get(j)) else { return };
        if n >= MAX_NEAR {
            return;
        }
        let see = |f: &Face, g: &Face, j: usize| -> Option<Near> {
            let (x, y) = (f.d.cross(g.o - f.o), f.d.cross(g.end() - f.o));
            let off = (x + y) / 2.0;
            let (a, b) = ((g.o - f.o).dot(f.d), (g.end() - f.o).dot(f.d));
            let (s0, s1) = (a.min(b), a.max(b));
            (off.abs() <= reach + 1e-4 && (x - y).abs() <= 0.03 && s1.min(f.len) - s0.max(0.0) > 0.04).then_some(Near { off, j, s0, s1 })
        };
        for (f, g, i, j) in [(f, g, i, j), (g, f, j, i)] {
            if let (Some(x), Some(l)) = (see(f, g, j), out.get_mut(i)) {
                l.push(x);
                n += 1;
            }
        }
    });
    for l in &mut out {
        l.sort_by(|a, b| a.off.abs().total_cmp(&b.off.abs()).then(a.j.cmp(&b.j)));
    }
    out
}

/// Mark the lines that lie in rows at even steps.
fn rows(faces: &mut [Face], near: &[Vec<Near>], work: &mut Work) {
    let len = |i: usize| faces.get(i).map_or(0.0, |f| f.len);
    // The nearest lines on each side of a line, when they are as far on both.
    let mut mid: Vec<bool> = vec![false; faces.len()];
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, l) in near.iter().enumerate() {
        if !work.take(1 + l.len() as u64) {
            return;
        }
        let own = len(i);
        // The nearest that goes along a good part of it: the end of a shelf in between is passed.
        let side = |left: bool| -> Option<(f64, Vec<usize>)> {
            let mut got: Option<(f64, Vec<usize>, f64)> = None;
            for x in l {
                let over = x.s1.min(own) - x.s0.max(0.0);
                if x.off.abs() <= 0.01 || (x.off > 0.0) != left || over <= (0.1 * own.min(len(x.j))).max(0.05) {
                    continue;
                }
                match &mut got {
                    None => got = Some((x.off.abs(), vec![x.j], over)),
                    Some(g) if x.off.abs() - g.0 < 0.004 => {
                        g.1.push(x.j);
                        g.2 += over;
                    }
                    Some(g) if g.2 > 0.1 * own => break,
                    Some(g) => *g = (x.off.abs(), vec![x.j], over),
                }
            }
            got.filter(|g| g.2 > 0.3 * own).map(|g| (g.0, g.1))
        };
        if let (Some(a), Some(b)) = (side(true), side(false))
            && (a.0 - b.0).abs() < 0.004 + 0.02 * a.0.max(b.0)
        {
            if let Some(m) = mid.get_mut(i) {
                *m = true;
            }
            pairs.extend(a.1.iter().chain(&b.1).map(|j| (i, *j)));
        }
    }
    let mut row = 0usize;
    let tree = Boxes::new(faces.iter().map(|f| Bounds2::new(f.o, f.end())));
    for g in connected(faces.len(), &pairs) {
        if g.len() < ROW {
            continue;
        }
        let Some((o, d)) = g.first().and_then(|i| faces.get(*i)).map(|f| (f.o, f.d)) else { continue };
        let place = |f: &Face| d.cross(f.at(f.len / 2.0) - o);
        let mut at: Vec<f64> = g.iter().filter_map(|i| faces.get(*i)).map(place).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|b, a| *b - *a <= 0.006);
        let (Some(mut lo), Some(mut hi)) = (at.first().copied(), at.last().copied()) else { continue };
        if at.len() < ROW || hi - lo <= ROW_SPAN && at.len() < MANY {
            continue;
        }
        let mut steps: Vec<f64> = at.windows(2).filter_map(|w| Some(w.get(1)? - w.first()?)).collect();
        steps.sort_by(f64::total_cmp);
        let Some(step) = steps.get(steps.len() / 2).copied().filter(|s| *s > 0.006) else { continue };
        // Lines in the same field in step with it belong to it, also behind a cupboard.
        let along = |f: &Face| ((f.o - o).dot(d), (f.end() - o).dot(d));
        let (mut from, mut to, mut field) = (f64::MAX, f64::MIN, Bounds2::EMPTY);
        for f in g.iter().filter_map(|i| faces.get(*i)) {
            let (a, b) = along(f);
            (from, to) = (from.min(a.min(b)), to.max(a.max(b)));
            field = field.union(&Bounds2::new(f.o, f.end()));
        }
        // It goes on as long as the next line in step is there: furniture that stands on the boards
        // hides which lines are neighbours.
        for _ in 0..FIELD {
            let near = tree.near(&field.expand(step + 0.01));
            if !work.take(1 + near.len() as u64) {
                return;
            }
            let (mut under, mut over) = (false, false);
            let (x0, x1) = (from, to);
            for f in near.into_iter().filter_map(|i| faces.get(i)).filter(|f| f.d.cross(d).abs() < 0.02) {
                let (r, (a, b)) = (d.cross(f.at(f.len / 2.0) - o), along(f));
                if a.max(b).min(x1) - a.min(b).max(x0) < 0.3 * f.len.max(x1 - x0) {
                    continue;
                }
                let (below, above) = ((r - lo + step).abs() < 0.006, (r - hi - step).abs() < 0.006);
                (under, over) = (under || below, over || above);
                if below || above {
                    (from, to) = (from.min(a.min(b)), to.max(a.max(b)));
                    field = field.union(&Bounds2::new(f.o, f.end()));
                }
            }
            if !under && !over {
                break;
            }
            (lo, hi) = (if under { lo - step } else { lo }, if over { hi + step } else { hi });
        }
        let all = tree.near(&field.expand(step + 0.01));
        if !work.take(all.len() as u64) {
            return;
        }
        for i in all {
            let Some(f) = faces.get_mut(i).filter(|f| f.d.cross(d).abs() < 0.02) else { continue };
            let (r, (a, b)) = (d.cross(f.at(f.len / 2.0) - o), along(f));
            let q = (r - lo) / step;
            let within = r > lo - step - 0.01 && r < hi + step + 0.01 && a.max(b) > from - step && a.min(b) < to + step;
            if within && (q - q.round()).abs() * step < 0.006 {
                f.rows.push((row, q.round() as i64));
            }
        }
        for i in &g {
            if let Some(f) = faces.get_mut(*i).filter(|_| mid.get(*i) == Some(&true)) {
                f.inner = true;
            }
        }
        row += 1;
    }
}

/// Whether two lines are different members of one row.
fn in_step(f: &Face, g: &Face) -> bool {
    f.rows.iter().any(|(n, q)| g.rows.iter().any(|(m, r)| n == m && q != r))
}

/// Circles that can be the bubble of an axis or of a section mark.
fn bubbles(s: &Sheet) -> Vec<(Vec2, f64)> {
    const SIZE: std::ops::Range<f64> = 0.1..1.5;
    let mut out: Vec<(Vec2, f64)> = s.circles.iter().filter(|c| SIZE.contains(&c.1)).map(|c| (c.0, c.1)).collect();
    out.extend(s.arcs.iter().filter(|a| a.sweep > 6.0 && SIZE.contains(&a.r)).map(|a| (a.c, a.r)));
    for l in s.loops.iter().filter(|l| l.verts.len() < 100) {
        let b = Bounds2::from_points(l.verts.iter().map(|v| v.p));
        if b.width().max(b.height()) > 3.2 {
            continue;
        }
        let p = l.points();
        if !(6..200).contains(&p.len()) {
            continue;
        }
        let c = p.iter().fold(Vec2::ZERO, |a, b| a + *b) / p.len() as f64;
        let (lo, hi) = p.iter().map(|q| q.dist(c)).fold((f64::MAX, 0.0f64), |(a, b), r| (a.min(r), b.max(r)));
        if SIZE.contains(&hi) && hi - lo < 0.05 * hi {
            out.push((c, hi));
        }
    }
    out.truncate(20_000);
    out
}

/// The faces that are axes: they run up to a bubble, or are made of dashes.
fn axes(faces: &[Face], s: &Sheet, work: &mut Work) -> Vec<bool> {
    /// Widest gap in a line of dashes.
    const DASH: f64 = 0.45;
    let ends: Vec<(Vec2, Vec2)> = faces.iter().map(|f| (f.o, f.end())).collect();
    let mut pairs = Vec::new();
    near_parallel(&ends, 0.006, work, &mut |i, j| {
        let (Some(f), Some(g)) = (faces.get(i), faces.get(j)) else { return };
        let (f, g) = if f.len >= g.len { (f, g) } else { (g, f) };
        if f.d.cross(g.o - f.o).abs() > 0.006 || f.d.cross(g.end() - f.o).abs() > 0.006 {
            return;
        }
        let (a, b) = ((g.o - f.o).dot(f.d), (g.end() - f.o).dot(f.d));
        if a.max(b) > -DASH && a.min(b) < f.len + DASH && pairs.len() < MAX_NEAR {
            pairs.push((i, j));
        }
    });
    let marks = bubbles(s);
    let tree = Boxes::new(marks.iter().map(|(c, r)| Bounds2::new(*c - Vec2::new(*r, *r), *c + Vec2::new(*r, *r))));
    let mut out = vec![false; faces.len()];
    for g in connected(faces.len(), &pairs) {
        let Some(f) = g.iter().filter_map(|i| faces.get(*i)).max_by(|a, b| poly::even(a.len).total_cmp(&poly::even(b.len))) else { continue };
        let mut spans: Vec<(f64, f64)> = g
            .iter()
            .filter_map(|i| faces.get(*i))
            .map(|x| {
                let (a, b) = ((x.o - f.o).dot(f.d), (x.end() - f.o).dot(f.d));
                (a.min(b), a.max(b))
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let lo = spans.first().map_or(0.0, |s| s.0);
        let hi = spans.iter().map(|s| s.1).fold(lo, f64::max);
        let bubble = hi - lo > 1.0
            && [(lo, -1.0), (hi, 1.0)].iter().any(|(s, out)| {
                let p = f.at(*s);
                tree.near(&Bounds2::new(p, p).expand(0.2))
                    .iter()
                    .filter_map(|i| marks.get(*i))
                    .any(|(c, r)| f.d.cross(*c - p).abs() < 0.12 * r && ((*c - p).dot(f.d) * out - r).abs() < 0.1 * r + 0.02)
            });
        let dashes = || {
            let mut gaps: Vec<f64> = spans.windows(2).filter_map(|w| Some(w.get(1)?.0 - w.first()?.1)).collect();
            let mut lens: Vec<f64> = spans.iter().map(|s| s.1 - s.0).collect();
            gaps.sort_by(f64::total_cmp);
            lens.sort_by(f64::total_cmp);
            let (Some(m), Some(l)) = (gaps.get(gaps.len() / 2).copied(), lens.get(lens.len() / 2)) else { return false };
            let even = gaps.iter().filter(|x| (**x - m).abs() < 0.15 * m + 0.004).count();
            gaps.len() >= 4 && even as f64 >= 0.7 * gaps.len() as f64 && *l < 1.5 && m > 0.0 && m < 0.4
        };
        if bubble || dashes() {
            for i in g {
                if let Some(x) = out.get_mut(i) {
                    *x = true;
                }
            }
        }
    }
    out
}

/// Filled outlines, to tell what is filled by itself.
struct Fills {
    polys: Vec<Vec<Vec2>>,
    tree: Boxes,
}

impl Fills {
    fn new(s: &Sheet, pick: &dyn Fn(Tag) -> bool) -> Fills {
        let polys: Vec<Vec<Vec2>> =
            s.loops.iter().filter(|l| l.fill && pick(l.tag)).take(20_000).map(|l| l.points()).filter(|p| p.len() > 2).collect();
        let tree = Boxes::new(polys.iter().map(|p| Bounds2::from_points(p.iter().copied())));
        Fills { polys, tree }
    }
    /// Whether one outline fills `p` and neither of the two points beside it.
    fn only(&self, p: Vec2, beside: [Vec2; 2], work: &mut Work) -> bool {
        self.tree
            .near(&Bounds2::new(p, p))
            .iter()
            .filter_map(|i| self.polys.get(*i))
            .any(|q| work.take(1 + q.len() as u64 / 4) && point_in_polygon(q, p) && !beside.iter().any(|b| point_in_polygon(q, *b)))
    }
}

/// Pairs of faces, best first, each side of a stretch of a face used once.
fn pairs(
    faces: &mut [Face],
    near: &[Vec<Near>],
    [tmin, tmax]: [f64; 2],
    fills: Option<&Fills>,
    bias: &dyn Fn((bool, usize, usize), f64) -> f64,
    work: &mut Work,
) -> Vec<Cand> {
    struct Pair {
        i: usize,
        x: Near,
        s0: f64,
        s1: f64,
        w: f64,
    }
    let filled = fills.is_some();
    let mut list: Vec<Pair> = Vec::new();
    for (i, l) in near.iter().enumerate() {
        let Some(f) = faces.get(i) else { continue };
        for x in l.iter().filter(|x| x.j > i && x.off.abs() >= tmin - 1e-4 && x.off.abs() <= tmax + 1e-4) {
            let Some(g) = faces.get(x.j) else { continue };
            let (s0, s1) = (x.s0.max(0.0), x.s1.min(f.len));
            if !filled && (f.inner || g.inner) || in_step(f, g) {
                continue;
            }
            if !work.take(1 + l.len() as u64) {
                return Vec::new();
            }
            let mut w = s1 - s0;
            if let Some(q) = fills {
                let n = if w > 1.0 { 5 } else { 3 };
                let nn = f.d.perp();
                let ok = (0..n)
                    .filter(|k| {
                        let p = f.at(s0 + w * (f64::from(*k) + 0.5) / f64::from(n));
                        let out = 0.03 * x.off.signum();
                        q.only(p + nn * (x.off / 2.0), [p - nn * out, p + nn * (x.off + out)], work)
                    })
                    .count();
                if ok as f64 <= 0.7 * f64::from(n) {
                    continue;
                }
            }
            // Lines between the two speak against them.
            let between: f64 = l
                .iter()
                .filter(|y| y.off * x.off > 0.0 && y.off.abs() > 0.012 && y.off.abs() < x.off.abs() - 0.012)
                .map(|y| (y.s1.min(s1) - y.s0.max(s0)).max(0.0))
                .sum();
            w /= 1.0 + between / (s1 - s0);
            if f.in_row() != g.in_row() {
                w *= 0.35;
            }
            list.push(Pair { i, x: *x, s0, s1, w });
        }
    }
    // A building has few thicknesses: those that occur along many metres count more.
    let bin = |t: f64| (t.abs() / 0.005) as i64;
    let mut hist: BTreeMap<i64, f64> = BTreeMap::new();
    for p in &list {
        *hist.entry(bin(p.x.off)).or_default() += p.w;
    }
    let usual = |t: f64| -> f64 { (-1..=1).filter_map(|k| hist.get(&(bin(t) + k))).sum() };
    let top = list.iter().map(|p| usual(p.x.off)).fold(1e-9, f64::max);
    for p in &mut list {
        p.w *= (0.04 + usual(p.x.off) / top) * bias((filled, p.i, p.x.j), p.x.off.abs());
    }
    list.sort_by(|a, b| poly::even(b.w).total_cmp(&poly::even(a.w)).then((a.i, a.x.j).cmp(&(b.i, b.x.j))));
    let mut out = Vec::new();
    for p in &list {
        if out.len() >= MAX_CANDS || !work.take(1) {
            break;
        }
        let (Some(f), Some(g)) = (faces.get(p.i), faces.get(p.x.j)) else { continue };
        let (fs, gs) = (usize::from(p.x.off < 0.0), usize::from(g.d.cross(f.at((p.s0 + p.s1) / 2.0) - g.o) < 0.0));
        let same = f.d.dot(g.d) > 0.0;
        let to = |s: f64| (g.at(s) - f.o).dot(f.d);
        let mut used = f.used.get(fs).cloned().unwrap_or_default();
        used.extend(g.used.get(gs).into_iter().flatten().map(|(a, b)| if same { (to(*a), to(*b)) } else { (to(*b), to(*a)) }));
        let parts: Vec<(f64, f64)> = free(p.s0, p.s1, &used).into_iter().filter(|(a, b)| b - a > 0.04).collect();
        if parts.is_empty() {
            continue;
        }
        let inner = |a: f64, b: f64| -> f64 {
            near.get(p.i)
                .into_iter()
                .flatten()
                .filter(|y| y.off * p.x.off > 0.0 && y.off.abs() > 0.012 && y.off.abs() < p.x.off.abs() - 0.012)
                .filter(|y| faces.get(y.j).is_some_and(|f| f.inner))
                .map(|y| (y.s1.min(b) - y.s0.max(a)).max(0.0))
                .sum::<f64>()
                / (b - a)
        };
        let mut src: Vec<u32> = f.src.iter().chain(&g.src).copied().collect();
        src.sort_unstable();
        src.dedup();
        for (a, b) in &parts {
            out.push(Cand {
                o: f.o + f.d.perp() * (p.x.off / 2.0),
                d: f.d,
                s0: *a,
                s1: *b,
                t: p.x.off.abs(),
                key: (filled, p.i, p.x.j),
                src: src.clone(),
                solid: filled,
                board: if filled { 0.0 } else { inner(*a, *b) },
                ..Cand::default()
            });
        }
        let back = {
            let (o, d, go, gd) = (f.o, f.d, g.o, g.d);
            move |s: f64| (o + d * s - go).dot(gd)
        };
        if let Some(u) = faces.get_mut(p.i).and_then(|f| f.used.get_mut(fs)) {
            u.extend(parts.iter().copied());
        }
        if let Some(u) = faces.get_mut(p.x.j).and_then(|f| f.used.get_mut(gs)) {
            u.extend(parts.iter().map(|(a, b)| (back(*a).min(back(*b)), back(*a).max(back(*b)))));
        }
    }
    out
}

/// The part of `p`-`q` inside the box, or nothing.
fn clip(p: Vec2, q: Vec2, x: [f64; 2], y: [f64; 2]) -> Option<(Vec2, Vec2)> {
    let d = q - p;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (a, v, [lo, hi]) in [(p.x, d.x, x), (p.y, d.y, y)] {
        if v.abs() < 1e-12 {
            if a < lo || a > hi {
                return None;
            }
        } else {
            let (u, w) = ((lo - a) / v, (hi - a) / v);
            t0 = t0.max(u.min(w));
            t1 = t1.min(u.max(w));
        }
    }
    (t0 < t1).then(|| (p + d * t0, p + d * t1))
}

/// What the sheet shows, ready to be asked for what lies in or at a candidate.
struct Drawn<'a> {
    lines: Vec<&'a LineP>,
    tree: Boxes,
    texts: Vec<(Vec2, f64)>,
    words: Boxes,
    swings: Vec<Swing>,
    /// Lines on layers of doors and windows: they close the end of a wall like any other.
    panes: Vec<&'a LineP>,
    pane_tree: Boxes,
    /// Both ends of every door and window that is a block.
    blocks: Vec<(Vec2, Vec2)>,
}

impl Drawn<'_> {
    /// Everything drawn in a box that can end a wall or be its glass.
    fn around(&self, b: &Bounds2) -> Vec<&LineP> {
        let own = self.tree.near(b).into_iter().filter_map(|i| self.lines.get(i).copied());
        own.chain(self.pane_tree.near(b).into_iter().filter_map(|i| self.panes.get(i).copied())).collect()
    }

    /// How likely a candidate is before its neighbours are known.
    fn prior(&self, c: &Cand) -> f64 {
        let h = c.t / 2.0;
        let bx = c.bounds();
        let (mut rungs, mut through, mut hatch, mut clutter) = (0usize, 0usize, 0usize, 0usize);
        for l in self.tree.near(&bx).iter().filter_map(|i| self.lines.get(*i)) {
            let at = |p: Vec2| Vec2::new(c.param(p), c.side(p));
            let (p, q) = (at(l.a), at(l.b));
            let d = q - p;
            let len = d.len();
            if len < 0.01 || d.y.abs() < 0.05 * len {
                continue;
            }
            let inside = clip(p, q, [c.s0 + 0.02, c.s1 - 0.02], [-h + 0.008, h - 0.008]);
            if inside.is_none_or(|(a, b)| a.dist(b) < 0.006) {
                continue;
            }
            let (lo, hi) = (p.y.min(q.y), p.y.max(q.y));
            let whole = lo < -h + 0.012 && hi > h - 0.012;
            if whole && lo < -h - 0.05 && hi > h + 0.05 {
                through += 1;
            } else if whole && d.x.abs() < 0.18 * len {
                rungs += 1;
            } else if whole {
                hatch += 1;
            } else if !(lo < -h + 0.012 && hi < -h + 0.4 * c.t || hi > h - 0.012 && lo > h - 0.4 * c.t) {
                // (What only reaches a little over a face stands against the wall.)
                clutter += 1;
            }
        }
        let text = self.words.near(&bx.expand(0.1)).iter().filter_map(|i| self.texts.get(*i)).any(|(p, th)| {
            let (x, y) = (c.param(*p), c.side(*p));
            x > c.s0 - 0.05 && x < c.s1 && y > -h - 0.02 && y < h && *th < c.t
        });
        if c.solid {
            return if c.t >= 0.07 { 1.0 } else { 0.5 };
        }
        let per = |n: usize| n as f64 / c.len();
        let mut p = if hatch >= 4 && per(hatch) > 3.0 { 0.9 } else { 0.6 };
        // Thinner than any partition; a shelf or a ladder; crossed by lines; full of something
        // else; a line with a text in it; floor boards; a stub that ends nowhere.
        let loose = (0..2).any(|e| c.joins.get(e).is_none_or(Vec::is_empty) && c.door.get(e).is_none_or(|d| *d == 0.0));
        for (against, by) in [
            (c.t < 0.07, 0.4),
            (rungs >= 5 && per(rungs) > 3.0, 0.3),
            (through >= 2 && per(through) > 1.0, 0.5),
            (clutter >= 4 && per(clutter) > 3.0, 0.5),
            (text, 0.3),
            (c.board > 0.3, 0.25),
            (loose && c.len() < (4.0 * c.t).max(0.6), 0.4),
        ] {
            if against {
                p *= by;
            }
        }
        p
    }

    /// Whether a line closes an end from face to face, and does not run on.
    fn closed(&self, c: &Cand, e: usize) -> bool {
        let (p, h) = (c.end(e), c.t / 2.0);
        let s = c.param(p);
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for l in self.around(&Bounds2::new(p, p).expand(h + 0.03)) {
            let (x, y) = (c.param(l.a) - s, c.param(l.b) - s);
            if x.abs() < 0.03 && y.abs() < 0.03 && (x - y).abs() < 0.01 {
                let (a, b) = (c.side(l.a), c.side(l.b));
                let (lo, hi) = (a.min(b), a.max(b));
                if lo > -h - 0.03 && hi < h + 0.03 && hi > -h && lo < h {
                    spans.push((lo, hi));
                }
            }
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut at, mut sum) = (-h, 0.0);
        for (a, b) in spans {
            if b > at {
                sum += b - a.max(at);
                at = b;
            }
        }
        sum > 0.8 * c.t
    }

    /// Whether lines inside the wall's thickness run from this end over the gap.
    fn glass(&self, c: &Cand, e: usize, gap: f64) -> bool {
        let (from, to) = if e == 0 { (c.s0 - gap, c.s0) } else { (c.s1, c.s1 + gap) };
        let over = Bounds2::new(c.at(from), c.at(to)).expand(c.t / 2.0);
        let mut spans: Vec<(f64, f64)> = self
            .around(&over)
            .into_iter()
            .filter(|l| c.side(l.a).abs().max(c.side(l.b).abs()) < c.t / 2.0 - 0.006)
            .map(|l| (c.param(l.a).min(c.param(l.b)), c.param(l.a).max(c.param(l.b))))
            .filter(|(a, b)| *a > from - 0.08 && *b < to + 0.08)
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut at, mut sum) = (from, 0.0);
        for (a, b) in spans {
            if b > at {
                sum += b - a.max(at);
                at = b;
            }
        }
        sum > 0.75 * gap
    }

    /// How an end lies to the doors: 1 in line with one, less where the door's wall turns off.
    fn door(&self, c: &Cand, e: usize) -> f64 {
        let end = c.param(c.end(e));
        let out = if e == 0 { -1.0 } else { 1.0 };
        let mut best = 0.0f64;
        for (a, b) in self.swings.iter().map(|w| (w.hinge, w.jamb)).chain(self.blocks.iter().copied()) {
            for (p, q) in [(a, b), (b, a)] {
                if c.side(p).abs() < c.t / 2.0 + 0.1 && (c.param(p) - end).abs() < 0.1 {
                    let along = (q - p).normalized().dot(c.d) * out;
                    if along > 0.95 {
                        best = 1.0;
                    } else if along.abs() < 0.2 {
                        best = best.max(0.8);
                    }
                }
            }
        }
        best
    }

    /// Everything about the candidates but their scores.
    fn look(&self, list: &mut [Cand], work: &mut Work) {
        let tree = Boxes::new(list.iter().map(Cand::bounds));
        for c in list.iter_mut() {
            if !work.take(20 + (self.swings.len() + self.blocks.len()) as u64) {
                return;
            }
            c.cap = [self.closed(c, 0), self.closed(c, 1)];
            c.door = [self.door(c, 0), self.door(c, 1)];
        }
        let mut joins: Vec<[Vec<(usize, f64)>; 2]> = Vec::with_capacity(list.len());
        let mut along: Vec<Vec<(usize, f64)>> = Vec::with_capacity(list.len());
        for (i, a) in list.iter().enumerate() {
            let mut own = [Vec::new(), Vec::new()];
            for (e, l) in own.iter_mut().enumerate() {
                let p = a.end(e);
                let out = if e == 0 { -a.d } else { a.d };
                let reach = if a.cap.get(e) == Some(&true) { GLASS } else { OPENING };
                let around = Bounds2::new(p, p + out * reach).expand(a.t / 2.0 + 0.07);
                let near = tree.near(&around);
                if !work.take(1 + near.len() as u64) {
                    return;
                }
                for (j, b) in near.into_iter().filter(|j| *j != i).filter_map(|j| Some((j, list.get(j)?))) {
                    let side = b.side(p).abs();
                    if a.d.cross(b.d).abs() > 0.3 {
                        let x = b.param(p);
                        let reach = a.t / 2.0 + 0.06;
                        if side <= b.t / 2.0 + 0.06 && x >= b.s0 - reach && x <= b.s1 + reach {
                            l.push((j, 1.0));
                        }
                    } else if a.parallel(b) && side < 0.03 && (a.t - b.t).abs() < 0.03 {
                        let (lo, hi) = a.span(b);
                        let gap = if e == 0 { a.s0 - hi } else { lo - a.s1 };
                        // Across a gap both ends must be the ends of a wall.
                        let theirs = usize::from((a.d.dot(b.d) > 0.0) == (e == 0));
                        let glass = || gap < GLASS && a.cap.get(e) == Some(&true) && b.cap.get(theirs) == Some(&true) && self.glass(a, e, gap);
                        if gap > -0.05 && (gap < OPENING || glass()) {
                            let both = |f: &dyn Fn(&Cand, usize) -> bool| f(a, e) && f(b, theirs);
                            let far = if gap < 0.3 {
                                1.0
                            } else if gap < 1.3 {
                                0.9
                            } else {
                                0.6
                            };
                            let shut = if gap <= 0.03 || both(&|c, e| c.cap.get(e) == Some(&true)) {
                                1.0
                            } else if both(&|c, e| c.door.get(e).is_some_and(|d| *d > 0.0)) {
                                0.7
                            } else {
                                0.35
                            };
                            l.push((j, far * shut));
                        }
                    }
                }
            }
            joins.push(own);
            let mut beside = Vec::new();
            let near = tree.near(&a.bounds().expand(0.16));
            if !work.take(1 + near.len() as u64) {
                return;
            }
            for (j, b) in near.into_iter().filter(|j| *j != i).filter_map(|j| Some((j, list.get(j)?))) {
                if !a.parallel(b) {
                    continue;
                }
                let clear = a.side(b.mid()).abs() - (a.t + b.t) / 2.0;
                let (lo, hi) = a.span(b);
                let over = a.s1.min(hi) - a.s0.max(lo);
                // (The two leaves of a cavity wall do not speak against each other.)
                let leaves = clear > 0.02 && (a.t - b.t).abs() < 0.2 * b.t && over > 0.9 * b.len() && (a.len() - b.len()).abs() < 0.1 * b.len();
                if clear < 0.15 && (clear > -0.02 || !a.solid && !b.solid) && over > 0.5 * a.len() && !leaves {
                    beside.push((j, over / a.len()));
                }
            }
            along.push(beside);
        }
        for ((c, j), a) in list.iter_mut().zip(joins).zip(along) {
            c.joins = j;
            c.along = a;
        }
        for c in list.iter_mut() {
            c.prior = self.prior(c);
        }
    }

    /// The candidates without what lies across a door: a leaf that stands shut, a threshold.
    fn without_doors(&self, list: Vec<Cand>) -> Vec<Cand> {
        let mut out = Vec::with_capacity(list.len());
        for c in list {
            let mut used = Vec::new();
            for w in &self.swings {
                let (a, b) = (c.param(w.hinge), c.param(w.jamb));
                // (Where the leaf may be the opening, a wall beside the leaf keeps its length.)
                let reach = if w.either { 0.02 } else { 0.06 };
                let near = c.side(w.hinge).abs().max(c.side(w.jamb).abs()) < c.t / 2.0 + reach;
                if near && (a - b).abs() > 0.95 * w.hinge.dist(w.jamb) {
                    used.push((a.min(b) + 0.02, a.max(b) - 0.02));
                }
            }
            if used.is_empty() {
                out.push(c);
            } else {
                out.extend(free(c.s0, c.s1, &used).into_iter().map(|(a, b)| c.part(a, b)));
            }
        }
        out
    }
}

/// How many metres there are of each thickness, by the centimetre.
#[derive(Default)]
struct Thicknesses(BTreeMap<i64, f64>);

impl Thicknesses {
    fn key(t: f64) -> i64 {
        (t / 0.01).round() as i64
    }
    fn of<'a>(list: impl Iterator<Item = (&'a Cand, f64)>) -> Thicknesses {
        let mut h: BTreeMap<i64, f64> = BTreeMap::new();
        for (c, w) in list {
            *h.entry(Self::key(c.t)).or_default() += w * c.len();
        }
        Thicknesses(h)
    }
    /// Metres of about this thickness.
    fn at(&self, t: f64) -> f64 {
        let k = Self::key(t);
        self.0.range(k - 1..=k + 1).map(|x| x.1).sum()
    }
    /// The same as a share of the most usual one.
    fn share(&self, t: f64) -> f64 {
        let top = self.0.keys().map(|k| self.0.range(k - 1..=k + 1).map(|x| x.1).sum::<f64>()).fold(1e-9, f64::max);
        self.at(t) / top
    }
}

/// Let the candidates speak for and against each other until it settles. `bad` holds the faces
/// that were already found to be something else.
fn settle(list: &mut [Cand], bad: &BTreeSet<(bool, usize, usize)>) {
    /// The score of a neighbour from which on an end is joined for certain.
    const SURE: f64 = 0.45;
    /// What a line across a free end is worth.
    const CLOSED: f64 = 0.28;
    for c in list.iter_mut() {
        if bad.contains(&c.key) {
            c.prior *= 0.1;
        }
        c.score = c.prior * 0.5;
    }
    for _ in 0..TURNS {
        let usual = Thicknesses::of(list.iter().map(|c| (c, c.score)));
        let top = list.iter().map(|c| usual.at(c.t)).fold(1e-9, f64::max);
        let score = |j: usize| list.get(j).map_or(0.0, |c| c.score);
        let mut next: Vec<f64> = Vec::with_capacity(list.len());
        for c in list.iter() {
            let ends: f64 = (0..2)
                .map(|e| {
                    let joined = c.joins.get(e).into_iter().flatten().map(|(j, w)| score(*j) * w).fold(0.0, f64::max);
                    let door = c.door.get(e).copied().unwrap_or(0.0);
                    let shut = if c.cap.get(e) == Some(&true) { CLOSED } else { 0.0 };
                    0.2 + 0.8 * (joined.max(door).max(shut) / SURE).min(1.0)
                })
                .product();
            let rival = c
                .along
                .iter()
                .filter(|(j, _)| score(*j) > c.score || list.get(*j).is_some_and(|o| o.len() > 1.5 * c.len()))
                .map(|(j, over)| score(*j) * over)
                .fold(0.0, f64::max);
            next.push(c.prior * ends * (0.4 + 0.6 * (usual.at(c.t) / top / 0.2).min(1.0)) * (1.0 - rival).max(0.0));
        }
        let most = next.iter().copied().fold(1e-9, f64::max);
        for (c, n) in list.iter_mut().zip(next) {
            c.score = n / most;
        }
    }
}

/// Candidates that hang together.
struct Part {
    members: Vec<usize>,
    len: f64,
    doors: usize,
    /// Filled length.
    solid: f64,
    worth: f64,
}

fn parts(list: &[Cand]) -> Vec<Part> {
    let good = |i: usize| list.get(i).is_some_and(|c| c.score > WALL);
    let mut links = Vec::new();
    for (i, c) in list.iter().enumerate().filter(|(i, _)| good(*i)) {
        links.extend(c.joins.iter().flatten().filter(|(j, _)| good(*j)).map(|(j, _)| (i, *j)));
    }
    let mut out: Vec<Part> = connected(list.len(), &links)
        .into_iter()
        .filter(|g| g.first().is_some_and(|i| good(*i)))
        .map(|members| {
            let of = |f: &dyn Fn(&Cand) -> f64| members.iter().filter_map(|i| list.get(*i)).map(f).sum::<f64>();
            let doors = members.iter().filter_map(|i| list.get(*i)).flat_map(|c| c.door).filter(|d| *d > 0.9).count();
            Part {
                len: of(&Cand::len),
                solid: of(&|c| if c.solid { c.len() } else { 0.0 }),
                worth: of(&|c| c.len() * c.score) * (1 + doors) as f64,
                doors,
                members,
            }
        })
        .collect();
    out.sort_by(|a, b| poly::even(b.worth).total_cmp(&poly::even(a.worth)).then(a.members.cmp(&b.members)));
    out
}

/// Whether the lines of a layer are mostly evenly spaced rows: boards, tiles, a hatch.
pub(super) fn patterned(s: &Sheet, layer: u32, work: &mut Work) -> bool {
    let own: Vec<LineP> = s.lines.iter().filter(|l| l.tag.layer == layer).copied().collect();
    let mut f = faces(&own, work);
    let near = neighbours(&f, STEP, work);
    rows(&mut f, &near, work);
    let of = |row: bool| f.iter().filter(|f| f.in_row() || !row).map(|f| f.len).sum::<f64>();
    of(true) > 0.4 * of(false)
}

/// Look for walls among everything that is not known to be something else. `None`: nothing hangs
/// together like the walls of a plan.
pub(super) fn walls(s: &Sheet, range: [f64; 2], work: &mut Work) -> Option<Shapes> {
    let role = |t: Tag| s.role(t);
    let open = |t: Tag| role(t) == LayerRole::Unknown;
    let fill = |t: Tag| matches!(role(t), LayerRole::Unknown | LayerRole::Pattern);
    let of_fill = |l: &LineP| l.of_loop.and_then(|i| s.loops.get(i as usize)).is_some_and(|l| l.fill);
    let seen: Vec<&LineP> = s.lines.iter().filter(|l| fill(l.tag) && l.a.dist(l.b) > 0.005).collect();
    let texts: Vec<(Vec2, f64)> = s.texts.iter().map(|t| (t.p, t.h)).collect();
    let about = |t: Tag| !matches!(role(t), LayerRole::Annotation | LayerRole::Ignore | LayerRole::Furniture | LayerRole::Fixture);
    let panes: Vec<&LineP> = s.lines.iter().filter(|l| matches!(role(l.tag), LayerRole::Door | LayerRole::Window)).collect();
    let drawn = Drawn {
        pane_tree: Boxes::new(panes.iter().map(|l| Bounds2::new(l.a, l.b))),
        panes,
        blocks: openings::drawn_blocks(s, work),
        tree: Boxes::new(seen.iter().map(|l| Bounds2::new(l.a, l.b))),
        lines: seen,
        words: Boxes::new(texts.iter().map(|t| Bounds2::new(t.0, t.0))),
        texts,
        swings: openings::drawn_swings(s, &about, work),
    };

    // Filled shapes.
    let filled: Vec<LineP> = s.lines.iter().filter(|l| fill(l.tag) && of_fill(l)).copied().collect();
    let mut solid: Vec<Cand> = Vec::new();
    if !filled.is_empty() {
        let mut f = faces(&filled, work);
        let near = neighbours(&f, range[1], work);
        solid = pairs(&mut f, &near, range, Some(&Fills::new(s, &fill)), &|_, _| 1.0, work);
        solid.retain(|c| c.len() > 0.1 && c.len() > 0.45 * c.t);
    }
    // A line as wide as a wall is one too.
    for (n, w) in s.wides.iter().enumerate().filter(|(_, w)| fill(w.tag) && w.width >= range[0] && w.width <= range[1]) {
        if let Segment::Line(l) = &w.seg
            && l.len() > 0.1
            && solid.len() < MAX_CANDS
        {
            solid.push(Cand {
                o: l.a,
                d: l.dir().normalized(),
                s0: 0.0,
                s1: l.len(),
                t: w.width,
                key: (true, MAX_FACES + n, 0),
                src: vec![w.tag.src],
                solid: true,
                ..Cand::default()
            });
        }
    }
    // Everything else, without the leaves of the doors and the axes.
    let leaf = |l: &LineP| {
        drawn.swings.iter().any(|w| {
            let r = w.hinge.dist(w.open);
            let d = (w.open - w.hinge).normalized();
            [l.a, l.b].iter().all(|p| {
                let along = (*p - w.hinge).dot(d);
                along > -0.08 && along < r + 0.05 && d.cross(*p - w.hinge).abs() < 0.075
            })
        })
    };
    if !work.take(s.lines.len() as u64 * (1 + drawn.swings.len() as u64 / 4)) {
        return None;
    }
    let plain: Vec<LineP> = s.lines.iter().filter(|l| (open(l.tag) || of_fill(l) && fill(l.tag)) && !leaf(l)).copied().collect();
    let all = faces(&plain, work);
    let axis = axes(&all, s, work);
    let marks: BTreeSet<u32> = all.iter().zip(&axis).filter(|(_, a)| **a).flat_map(|(f, _)| f.src.iter().copied()).collect();
    let mut sides: Vec<Face> = all.into_iter().zip(axis).filter(|(_, a)| !a).map(|(f, _)| f).collect();
    let near = neighbours(&sides, STEP.max(range[1]), work);
    rows(&mut sides, &near, work);

    let solids = Boxes::new(solid.iter().map(Cand::bounds));
    let mut bad: BTreeSet<(bool, usize, usize)> = BTreeSet::new();
    let mut kept: BTreeSet<usize> = BTreeSet::new();
    let mut list: Vec<Cand> = Vec::new();
    // How usual a thickness is among the walls found in the round before.
    let mut usual: Option<Thicknesses> = None;
    for round in 0..ROUNDS {
        let bias = |key: (bool, usize, usize), t: f64| {
            let known = if bad.contains(&key) { 0.05 } else { 1.0 };
            known * usual.as_ref().map_or(1.0, |u| 0.1 + (u.share(t) / 0.25).min(1.0))
        };
        for f in &mut sides {
            f.used = [Vec::new(), Vec::new()];
        }
        let hollow = pairs(&mut sides, &near, range, None, &bias, work);
        list = solid.clone();
        for c in drawn.without_doors(hollow) {
            // Where a filled piece lies, the question is answered.
            let used: Vec<(f64, f64)> = solids
                .near(&c.bounds())
                .iter()
                .filter_map(|i| solid.get(*i))
                .filter(|b| c.parallel(b) && c.side(b.mid()).abs() < (c.t + b.t) / 2.0 - 0.02)
                .map(|b| c.span(b))
                .collect();
            list.extend(free(c.s0, c.s1, &used).into_iter().filter(|(a, b)| b - a >= SHORT).map(|(a, b)| c.part(a, b)));
        }
        list.truncate(MAX_CANDS);
        drawn.look(&mut list, work);
        settle(&mut list, &bad);
        let found = parts(&list);
        let first = found.first()?;
        let plan = |p: &Part| p.doors > 0 && p.len > 0.25 * first.len || first.doors == 0 && p.len > 0.4 * first.len;
        kept = BTreeSet::new();
        let mut refused: BTreeSet<(bool, usize, usize)> = list.iter().enumerate().filter(|(_, c)| c.score > WALL).map(|(_, c)| c.key).collect();
        for (_, p) in found.iter().enumerate().filter(|(n, p)| *n == 0 || plan(p)) {
            let members = p.members.iter().filter_map(|i| Some((*i, list.get(*i)?)));
            if p.solid < 0.5 * p.len {
                kept.extend(p.members.iter().copied());
            } else {
                // The walls are filled: what is not is something else, and what is filled like
                // them stands for itself.
                let bx = members.clone().filter(|(_, c)| c.solid).fold(Bounds2::EMPTY, |b, (_, c)| b.union(&c.bounds())).expand(0.1);
                let mine = Thicknesses::of(members.filter(|(_, c)| c.solid).map(|(_, c)| (c, 1.0)));
                let same = |c: &Cand| c.solid && mine.share(c.t) > 0.05 && bx.contains_box(&c.bounds());
                kept.extend(list.iter().enumerate().filter(|(_, c)| same(c)).map(|(i, _)| i));
            }
        }
        for k in kept.iter().filter_map(|i| list.get(*i)) {
            refused.remove(&k.key);
        }
        refused.retain(|k| !k.0 && !bad.contains(k));
        usual = Some(Thicknesses::of(kept.iter().filter_map(|i| list.get(*i)).map(|c| (c, 1.0))));
        if refused.is_empty() && round > 0 {
            break;
        }
        bad.extend(refused);
    }
    let total: f64 = kept.iter().filter_map(|i| list.get(*i)).map(Cand::len).sum();
    if total < LEAST {
        return None;
    }
    let mut found: Vec<Band> = kept.iter().filter_map(|i| list.get(*i)).map(Cand::band).collect();
    // Bent walls: two arcs around one centre between walls that are there, as thick as they are.
    let arcs: Vec<ArcP> = s.arcs.iter().filter(|a| fill(a.tag)).copied().collect();
    if !arcs.is_empty() {
        let of = usual.unwrap_or_default();
        let ends = Boxes::new(kept.iter().filter_map(|i| list.get(*i)).map(Cand::bounds));
        let mut bent = bands::arc_bands(&arcs, range, work);
        bent.retain(|b| {
            let meets = |s: f64| !ends.near(&Bounds2::new(b.c.at(s), b.c.at(s)).expand(0.1)).is_empty();
            b.len() > 0.3 && of.share(b.t) > 0.05 && meets(b.s0) && meets(b.s1)
        });
        found.append(&mut bent);
    }
    Some(Shapes { bands: found, maybe: doubts(&list, &kept), axes: marks })
}

/// Pieces that touch the walls and are not certain enough to be one.
fn doubts(list: &[Cand], kept: &BTreeSet<usize>) -> Vec<Maybe> {
    let walls: Vec<&Cand> = kept.iter().filter_map(|i| list.get(*i)).collect();
    let tree = Boxes::new(walls.iter().map(|c| c.bounds()));
    let plan = walls.iter().fold(Bounds2::EMPTY, |b, c| b.union(&c.bounds())).expand(0.3);
    let filled = walls.iter().filter(|c| c.solid).map(|c| c.len()).sum::<f64>() > 0.5 * walls.iter().map(|c| c.len()).sum::<f64>();
    let mut out: Vec<(f64, Maybe)> = Vec::new();
    for (i, c) in list.iter().enumerate() {
        if kept.contains(&i) || c.score < MAYBE || c.len() < 0.6 || !plan.contains_box(&c.bounds()) {
            continue;
        }
        let beside = tree.near(&c.bounds().expand(0.05));
        // In line with a wall it is what the wall opens with, and over one it is the wall itself.
        let taken = beside.iter().filter_map(|j| walls.get(*j)).any(|w| w.parallel(c) && c.side(w.mid()).abs() < (w.t + c.t) / 2.0 - 0.02);
        let joined = c.joins.iter().filter(|l| l.iter().any(|(j, _)| kept.contains(j))).count();
        if taken || joined == 0 {
            continue;
        }
        let why = if filled && !c.solid {
            "It is drawn like a wall but not filled like the other walls."
        } else if joined < 2 {
            "It has two sides like a wall, but one of its ends is free."
        } else {
            "It has two sides like a wall, but it may be furniture or a floor finish."
        };
        out.push((c.score, Maybe { a: c.end(0), b: c.end(1), t: c.t, src: c.src.clone(), why }));
    }
    out.sort_by(|a, b| poly::even(b.0).total_cmp(&poly::even(a.0)));
    out.into_iter().take(MAX_MAYBE).map(|x| x.1).collect()
}
