//! How walls meet: corners, T and X junctions, and walls that miss each other slightly.
//!
//! Every end of a wall piece gets a *cap*: the line that closes it in the plan. Ends that meet in
//! a corner share a mitred cap; an end that lands on the side of another wall stops at its near
//! face; where two walls cross, the less important one is interrupted. The solids of the walls
//! therefore touch without gaps and without sharing any space.

use std::cmp::{Ordering, Reverse};

use bidcad_geom::{BoxTree, Mat3, Vec2};

use super::cells::{Cell, Side};
use super::path::Curve;

/// A wall in the plan of its container, in metres.
#[derive(Clone, Debug)]
pub(crate) struct WallLine {
    pub curves: Vec<Curve>,
    pub closed: bool,
    /// Distance of the left and right face from the path, positive to the left; left > right.
    pub left: f64,
    pub right: f64,
    pub z: (f64, f64),
}

/// Closing line of a piece, from its right face to its left face.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cap {
    pub right: Vec2,
    pub mid: Vec<Vec2>,
    pub left: Vec2,
}

/// Where another wall passes through a piece: first and second point on either face.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cut {
    pub piece: usize,
    pub right: (Vec2, Vec2),
    pub left: (Vec2, Vec2),
    /// Heights above the base of the wall that are taken.
    pub void: (f64, f64),
}

/// A piece of wall above or below a neighbour that it only partly meets.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Extra {
    pub ring: Vec<(Vec2, Side)>,
    pub void: (f64, f64),
}

/// Everything about a wall that depends on its neighbours, in the wall's own coordinates (metres).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ends {
    /// Start and end of every piece.
    pub caps: Vec<[Cap; 2]>,
    pub cuts: Vec<Cut>,
    pub extra: Vec<Extra>,
}

impl Extra {
    pub fn cell(&self) -> Cell {
        Cell { ring: self.ring.clone(), void: vec![self.void] }
    }
}

/// Ends farther apart than this never belong together.
const GAP: f64 = 0.05;
/// Walls whose directions differ by less than this (sine) are taken to be parallel.
const PARALLEL: f64 = 0.02;
/// An end that meets a wall at a flatter angle than this (sine) is left as drawn.
const FLAT: f64 = 0.17;
/// Faces in line within this distance are one face.
const FLUSH: f64 = 0.005;
/// Walls that share less height than this do not meet.
const SHARED: f64 = 0.01;

#[derive(Clone, Copy)]
struct End {
    wall: usize,
    piece: usize,
    start: bool,
    /// Path point.
    p: Vec2,
    /// Into the wall.
    dir: Vec2,
    /// One free end of a wall, not a corner of its path.
    free: bool,
}

/// A corner between the left side of one end and the right side of the next: the point for each
/// of them and, when they are not the same, a point between them that both use.
#[derive(Clone, Copy)]
struct Corner {
    a: Vec2,
    b: Vec2,
    mid: Option<Vec2>,
}

struct Plan<'a> {
    walls: &'a [WallLine],
    /// Two per piece: start, end.
    ends: Vec<End>,
    first: Vec<usize>,
    group: Vec<usize>,
    /// The piece an end stops at.
    host: Vec<Option<(usize, usize)>>,
    out: Vec<Ends>,
    done: Vec<bool>,
}

impl WallLine {
    fn curve(&self, i: usize) -> Curve {
        self.curves.get(i).copied().unwrap_or(Curve::Line { a: Vec2::ZERO, b: Vec2::X })
    }
    fn thickness(&self) -> f64 {
        self.left - self.right
    }
    fn face(&self, piece: usize, left: bool) -> Option<Curve> {
        self.curve(piece).offset(if left { self.left } else { self.right })
    }
    fn shares_height(&self, o: &WallLine) -> bool {
        self.z.1.min(o.z.1) - self.z.0.max(o.z.0) > SHARED
    }
    /// Part of the height of `self` that `o` fills, above the base of `self`.
    fn taken(&self, o: &WallLine) -> (f64, f64) {
        let at = |z: f64| {
            let z = z - self.z.0;
            // A millimetre more or less is the same height.
            let h = self.z.1 - self.z.0;
            if z < 0.001 {
                -1.0
            } else if z > h - 0.001 {
                h + 1.0
            } else {
                z
            }
        };
        (at(o.z.0), at(o.z.1))
    }
    fn is_covered_by(&self, o: &WallLine) -> bool {
        let (a, b) = self.taken(o);
        a < 0.0 && b > self.z.1 - self.z.0
    }
}

/// The more important wall goes through: the taller, the thicker, the older one.
fn rank(walls: &[WallLine], a: usize, b: usize) -> Ordering {
    let key = |i: usize| walls.get(i).map(|w| (((w.z.1 - w.z.0) * 100.0).round() as i64, (w.thickness() * 1000.0).round() as i64, Reverse(i)));
    key(a).cmp(&key(b))
}

/// Works out how the walls of one container meet. The result has one entry per wall. Walls that
/// lie completely inside another one get no pieces in `caps`.
pub(crate) fn resolve(walls: &[WallLine]) -> Vec<Ends> {
    let mut plan = Plan::new(walls);
    let near = plan.neighbours();
    plan.find_groups(&near);
    plan.find_hosts(&near);
    plan.close_corners();
    plan.stop_at_hosts();
    plan.rest();
    plan.cross(&near);
    plan.out
}

impl Ends {
    /// Moves everything by a plan transform that keeps lengths.
    pub fn transform(&mut self, m: &Mat3) {
        let flip = m.is_mirroring();
        let at = |p: &mut Vec2| *p = m.apply(*p);
        for c in self.caps.iter_mut().flatten() {
            at(&mut c.left);
            at(&mut c.right);
            c.mid.iter_mut().for_each(at);
            if flip {
                std::mem::swap(&mut c.left, &mut c.right);
                c.mid.reverse();
            }
        }
        for c in &mut self.cuts {
            for p in [&mut c.left.0, &mut c.left.1, &mut c.right.0, &mut c.right.1] {
                at(p);
            }
            if flip {
                std::mem::swap(&mut c.left, &mut c.right);
            }
        }
        for e in &mut self.extra {
            e.ring.iter_mut().for_each(|(p, _)| at(p));
            if flip {
                // Reversed, the side after a point is the one that came before it.
                let n = e.ring.len();
                let sides: Vec<Side> = e.ring.iter().map(|r| r.1).collect();
                e.ring.reverse();
                for (i, r) in e.ring.iter_mut().enumerate() {
                    r.1 = match sides.get((2 * n - 2 - i) % n).copied().unwrap_or(Side::Core) {
                        Side::Left => Side::Right,
                        Side::Right => Side::Left,
                        Side::Core => Side::Core,
                    };
                }
            }
        }
    }
}

/// Pairs of pieces of walls that are close to each other.
type Near = Vec<((usize, usize), (usize, usize))>;

impl<'a> Plan<'a> {
    fn new(walls: &'a [WallLine]) -> Plan<'a> {
        let mut ends = Vec::new();
        let mut first = Vec::with_capacity(walls.len());
        for (wall, w) in walls.iter().enumerate() {
            first.push(ends.len());
            let n = w.curves.len();
            for (piece, c) in w.curves.iter().enumerate() {
                let l = c.len();
                ends.push(End { wall, piece, start: true, p: c.at(0.0), dir: c.dir(0.0), free: !w.closed && piece == 0 });
                ends.push(End { wall, piece, start: false, p: c.at(l), dir: -c.dir(l), free: !w.closed && piece + 1 == n });
            }
        }
        let n = ends.len();
        let out = walls.iter().map(|w| Ends { caps: vec![Default::default(); w.curves.len()], ..Ends::default() }).collect();
        Plan { walls, ends, first, group: (0..n).collect(), host: vec![None; n], out, done: vec![false; n] }
    }

    fn wall(&self, i: usize) -> &'a WallLine {
        static NONE: WallLine = WallLine { curves: Vec::new(), closed: false, left: 0.0, right: 0.0, z: (0.0, 0.0) };
        self.walls.get(i).unwrap_or(&NONE)
    }

    fn end(&self, wall: usize, piece: usize, start: bool) -> usize {
        self.first.get(wall).copied().unwrap_or(0) + piece * 2 + usize::from(!start)
    }

    fn root(&self, mut i: usize) -> usize {
        while let Some(p) = self.group.get(i).copied()
            && p != i
        {
            i = p;
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if let Some(g) = self.group.get_mut(a.max(b)) {
            *g = a.min(b);
        }
    }

    /// The left or right side of an end, seen from the junction.
    fn side(&self, e: &End, left: bool) -> Option<Curve> {
        self.wall(e.wall).face(e.piece, left == e.start)
    }

    fn neighbours(&self) -> Near {
        let mut boxes = Vec::new();
        let mut names = Vec::new();
        for (i, w) in self.walls.iter().enumerate() {
            let reach = w.left.abs().max(w.right.abs()) + GAP;
            for (j, c) in w.curves.iter().enumerate() {
                let (mut lo, mut hi) = (c.at(0.0), c.at(0.0));
                let steps = if matches!(c, Curve::Line { .. }) { 1 } else { 16 };
                for s in 1..=steps {
                    let p = c.at(c.len() * f64::from(s) / f64::from(steps));
                    (lo, hi) = (lo.min(p), hi.max(p));
                }
                // Between 16 points an arc bulges by less than 2 percent of its radius.
                let r = Vec2::new(1.0, 1.0) * (reach + if let Curve::Arc { r, .. } = c { r * 0.02 } else { 0.0 });
                let (lo, hi) = (lo - r, hi + r);
                if lo.is_finite() && hi.is_finite() {
                    boxes.push(([lo.x, lo.y], [hi.x, hi.y], names.len() as u32));
                    names.push((i, j));
                }
            }
        }
        let tree = BoxTree::bulk_load(boxes.clone());
        let mut out = Vec::new();
        let mut found = Vec::new();
        for (lo, hi, k) in boxes {
            found.clear();
            tree.query_into(lo, hi, 0, &mut found);
            found.sort_unstable();
            for o in found.iter().filter(|o| **o > k) {
                if let (Some(a), Some(b)) = (names.get(k as usize), names.get(*o as usize)) {
                    let (wa, wb) = (self.wall(a.0), self.wall(b.0));
                    if a.0 == b.0 || wa.shares_height(wb) {
                        out.push((*a, *b));
                    }
                }
            }
        }
        out
    }

    /// `p` is between the faces of the wall, or up to `slack` outside.
    fn within(&self, (wall, piece): (usize, usize), p: Vec2, slack: f64) -> bool {
        let w = self.wall(wall);
        let l = w.curve(piece).lateral(p);
        l <= w.left + slack && l >= w.right - slack
    }

    /// Ends that meet in one corner.
    fn find_groups(&mut self, near: &Near) {
        for (i, w) in self.walls.iter().enumerate() {
            let n = w.curves.len();
            for p in 0..if w.closed { n } else { n.saturating_sub(1) } {
                self.join(self.end(i, p, false), self.end(i, (p + 1) % n, true));
            }
        }
        let mut pairs = Vec::new();
        for (a, b) in near.iter().filter(|(a, b)| a.0 != b.0) {
            for (i, j) in [(true, true), (true, false), (false, true), (false, false)] {
                let (i, j) = (self.end(a.0, a.1, i), self.end(b.0, b.1, j));
                if let (Some(e), Some(f)) = (self.ends.get(i), self.ends.get(j))
                    && self.meets(e, f)
                {
                    pairs.push((i, j));
                }
            }
        }
        for (i, j) in pairs {
            self.join(i, j);
        }
    }

    fn gap(&self, a: usize, b: usize) -> f64 {
        GAP.min(self.wall(a).thickness().min(self.wall(b).thickness()) / 2.0).max(0.002)
    }

    fn meets(&self, e: &End, f: &End) -> bool {
        let gap = self.gap(e.wall, f.wall);
        let d = e.p.dist(f.p);
        if d <= gap {
            return true;
        }
        let reach = (self.wall(e.wall).thickness() + self.wall(f.wall).thickness()) * 0.75 + gap;
        if d > reach * 2.0 {
            return false;
        }
        let (a, b) = ((e.wall, e.piece), (f.wall, f.piece));
        if e.dir.cross(f.dir).abs() < FLAT {
            // In line with a piece that starts at the far side of a corner.
            let line = e.dir.dot(f.dir) < 0.0 && self.wall(e.wall).curve(e.piece).lateral(f.p).abs() < FLUSH;
            return line && e.free != f.free && d <= reach;
        }
        if !(e.free && f.free && self.within(b, e.p, gap) && self.within(a, f.p, gap)) {
            return false;
        }
        // An end that goes on beyond the other wall was meant to.
        self.beyond(e, f) <= 0.001 && self.beyond(f, e) <= 0.001
    }

    /// How far an end goes on past the other wall.
    fn beyond(&self, e: &End, f: &End) -> f64 {
        let w = self.wall(f.wall);
        let c = w.curve(f.piece);
        let l = c.lateral(e.p);
        let from_left = c.lateral(e.p + e.dir * (w.thickness() + 1.0)) > l;
        if from_left { w.right - l } else { l - w.left }
    }

    /// Ends that stop at the side of another wall.
    fn find_hosts(&mut self, near: &Near) {
        let mut found: Vec<Option<(usize, usize)>> = vec![None; self.ends.len()];
        for (a, b) in near {
            for (a, b) in [(a, b), (b, a)] {
                for start in [true, false] {
                    let i = self.end(a.0, a.1, start);
                    let Some(e) = self.ends.get(i) else { continue };
                    let w = self.wall(b.0);
                    let c = w.curve(b.1);
                    let s = c.station(e.p);
                    let on = |j: bool| self.root(self.end(b.0, b.1, j)) == self.root(i);
                    if !(s > -1e-6 && s < c.len() + 1e-6) || !self.within(*b, e.p, self.gap(a.0, b.0)) || on(true) || on(false) {
                        continue;
                    }
                    if let Some(f) = found.get_mut(i)
                        && f.is_none_or(|f| rank(self.walls, b.0, f.0).is_gt())
                    {
                        *f = Some(*b);
                    }
                }
            }
        }
        // Two ends that stop at each other would leave the corner open.
        for i in 0..self.ends.len() {
            let (Some(e), Some(Some(h))) = (self.ends.get(i).copied(), found.get(i).copied()) else { continue };
            for start in [true, false] {
                let j = self.end(h.0, h.1, start);
                let Some(f) = self.ends.get(j).copied() else { continue };
                let reach = self.wall(e.wall).thickness() + self.wall(f.wall).thickness() + GAP * 2.0;
                if found.get(j).copied().flatten() != Some((e.wall, e.piece)) || e.p.dist(f.p) > reach {
                    continue;
                }
                let (a, b) = (self.beyond(&e, &f), self.beyond(&f, &e));
                let first = if (a - b).abs() > 0.001 { a > b } else { rank(self.walls, e.wall, f.wall).is_gt() };
                if let Some(x) = found.get_mut(if first { i } else { j }) {
                    *x = None;
                }
            }
        }
        self.host = found;
    }

    /// Corner between the left side of `e` and the right side of `f`, the next end counter-clockwise.
    fn corner(&self, e: &End, f: &End, at: Vec2) -> Corner {
        let (Some(a), Some(b)) = (self.side(e, true), self.side(f, false)) else { return Corner { a: at, b: at, mid: None } };
        let thick = self.wall(e.wall).thickness().max(self.wall(f.wall).thickness());
        // Lines that are nearly parallel meet far away or nowhere.
        if e.dir.cross(f.dir).abs() < PARALLEL {
            let (p, q) = (a.at(a.station(at)), b.at(b.station(at)));
            return if p.dist(q) <= FLUSH { Corner { a: p.mid(q), b: p.mid(q), mid: None } } else { Corner { a: p, b: q, mid: None } };
        }
        match a.meet(&b, at) {
            Some(p) if p.dist(at) <= thick * 3.0 || (p - at).dot(e.dir + f.dir) > 0.0 => Corner { a: p, b: p, mid: None },
            _ => {
                // A corner this sharp is blunted.
                let end = |c: Curve, d: Vec2| c.at(c.station(at)) - d * (thick / 2.0);
                let (p, q) = (end(a, e.dir), end(b, f.dir));
                Corner { a: p, b: q, mid: Some(p.mid(q)) }
            }
        }
    }

    fn set(&mut self, i: usize, right: Corner, centre: Option<Vec2>, left: Corner) {
        let Some(e) = self.ends.get(i).copied() else { return };
        // `right` is the corner with the previous end, `left` the one with the next.
        let mut cap = Cap { right: right.b, mid: right.mid.into_iter().chain(centre).chain(left.mid).collect(), left: left.a };
        if !e.start {
            std::mem::swap(&mut cap.left, &mut cap.right);
            cap.mid.reverse();
        }
        if let Some(c) = self.out.get_mut(e.wall).and_then(|o| o.caps.get_mut(e.piece)).and_then(|c| c.get_mut(usize::from(!e.start))) {
            *c = cap;
        }
        if let Some(d) = self.done.get_mut(i) {
            *d = true;
        }
    }

    fn close_corners(&mut self) {
        let mut list: Vec<(usize, usize)> = (0..self.ends.len()).map(|i| (self.root(i), i)).collect();
        list.sort_unstable();
        for g in list.chunk_by(|a, b| a.0 == b.0) {
            // Corners of a path that lie inside another wall stop there like ends do, unless they
            // run along it.
            let mut ids: Vec<usize> = g.iter().map(|g| g.1).filter(|i| !self.stops(*i)).collect();
            if ids.len() < 2 {
                continue;
            }
            self.drop_doubles(&mut ids);
            let get = |i: &usize| self.ends.get(*i).copied();
            let mut at: Vec<(usize, End)> = ids.iter().filter_map(|i| Some((*i, get(i)?))).collect();
            at.sort_by(|a, b| a.1.dir.angle().total_cmp(&b.1.dir.angle()));
            let n = at.len();
            let centre = self.centre(&at);
            if n >= 3
                && let Some((i, j)) = self.through(&at, centre)
            {
                let (Some(a), Some(b)) = (at.get(i).copied(), at.get(j).copied()) else { continue };
                self.pair(a, b, centre);
                for (k, e) in at.iter().enumerate().filter(|(k, _)| *k != i && *k != j) {
                    self.stop_between(*e, if k > i && k < j { (a.1, b.1) } else { (b.1, a.1) });
                }
                continue;
            }
            match at.as_slice() {
                [] | [_] => {}
                [a, b] => self.pair(*a, *b, centre),
                _ => {
                    let corners: Vec<Corner> = at.iter().zip(at.iter().cycle().skip(1)).map(|(a, b)| self.corner(&a.1, &b.1, centre)).collect();
                    for (k, (i, _)) in at.iter().enumerate() {
                        if let (Some(r), Some(l)) = (corners.get((k + n - 1) % n), corners.get(k)) {
                            self.set(*i, *r, Some(centre), *l);
                        }
                    }
                }
            }
        }
    }

    fn stops(&self, i: usize) -> bool {
        let (Some(e), Some(Some(h))) = (self.ends.get(i), self.host.get(i)) else { return false };
        let c = self.wall(h.0).curve(h.1);
        c.dir(c.station(e.p)).cross(e.dir).abs() >= FLAT
    }

    /// Of several ends that leave a junction in the same direction only the most important counts.
    fn drop_doubles(&self, ids: &mut Vec<usize>) {
        let get = |i: usize| self.ends.get(i).copied();
        let all = ids.clone();
        ids.retain(|i| {
            !all.iter().any(|j| {
                let (Some(e), Some(f)) = (get(*i), get(*j)) else { return false };
                i != j && e.dir.dot(f.dir) > 0.9995 && (rank(self.walls, e.wall, f.wall).is_lt() || (e.wall == f.wall && j < i))
            })
        });
    }

    fn centre(&self, at: &[(usize, End)]) -> Vec2 {
        let line = |e: &End| {
            let w = self.wall(e.wall);
            w.curve(e.piece).offset(w.left.midpoint(w.right))
        };
        let mean = at.iter().fold(Vec2::ZERO, |s, e| s + e.1.p) / at.len().max(1) as f64;
        for (i, (_, e)) in at.iter().enumerate() {
            for (_, f) in at.iter().skip(i + 1) {
                if e.dir.cross(f.dir).abs() > FLAT
                    && let (Some(a), Some(b)) = (line(e), line(f))
                    && let Some(p) = a.meet(&b, mean)
                    && p.dist(mean) < self.wall(e.wall).thickness() + self.wall(f.wall).thickness()
                {
                    return p;
                }
            }
        }
        mean
    }

    /// Two ends that go straight on through the junction.
    fn through(&self, at: &[(usize, End)], centre: Vec2) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize)> = None;
        let wall = |i: usize| at.get(i).map_or(0, |e| e.1.wall);
        let weaker = |p: (usize, usize)| if rank(self.walls, wall(p.0), wall(p.1)).is_lt() { wall(p.0) } else { wall(p.1) };
        for (i, (_, e)) in at.iter().enumerate() {
            for (j, (_, f)) in at.iter().enumerate().skip(i + 1) {
                let flush = |a: Option<Curve>, b: Option<Curve>| match (a, b) {
                    (Some(a), Some(b)) => a.at(a.station(centre)).dist(b.at(b.station(centre))) <= FLUSH,
                    _ => false,
                };
                if e.dir.dot(f.dir) < -0.998
                    && flush(self.side(e, true), self.side(f, false))
                    && flush(self.side(e, false), self.side(f, true))
                    && best.is_none_or(|b| rank(self.walls, weaker((i, j)), weaker(b)).is_gt())
                {
                    best = Some((i, j));
                }
            }
        }
        best
    }

    /// A corner of two ends.
    fn pair(&mut self, (i, e): (usize, End), (j, f): (usize, End), centre: Vec2) {
        let (a, b) = (self.corner(&e, &f, centre), self.corner(&f, &e, centre));
        self.set(i, b, None, a);
        self.set(j, a, None, b);
        self.above(&e, &f, a.a, b.b, centre);
        self.above(&f, &e, b.a, a.b, centre);
    }

    /// Where `e` is higher than `f` it goes on to the far side of the corner. `left` and `right`
    /// are its corners.
    fn above(&mut self, e: &End, f: &End, left: Vec2, right: Vec2, centre: Vec2) {
        let (w, o) = (self.wall(e.wall), self.wall(f.wall));
        if e.wall == f.wall || w.is_covered_by(o) || e.dir.cross(f.dir).abs() < FLAT {
            return;
        }
        let left_far = (left - centre).dot(e.dir) < (right - centre).dot(e.dir);
        let (Some(far), Some(near)) = (self.side(f, !left_far), self.side(e, !left_far)) else { return };
        let Some(p) = near.meet(&far, centre) else { return };
        let mine = |left: bool| if left == e.start { Side::Left } else { Side::Right };
        let ring = if left_far {
            vec![(right, Side::Core), (left, Side::Core), (p, mine(false))]
        } else {
            vec![(right, Side::Core), (left, mine(true)), (p, Side::Core)]
        };
        let void = w.taken(o);
        if let Some(out) = self.out.get_mut(e.wall) {
            out.extra.push(Extra { ring, void });
        }
    }

    /// `e` stops at a wall made of the two ends `a` and `b`, between them counter-clockwise.
    fn stop_between(&mut self, (i, e): (usize, End), (a, b): (End, End)) {
        let hosts = (self.side(&a, true), self.side(&b, false));
        let far = (self.side(&a, false), self.side(&b, true));
        self.stop(i, &e, hosts, far, a.wall);
    }

    fn stop(&mut self, i: usize, e: &End, (right, left): (Option<Curve>, Option<Curve>), far: (Option<Curve>, Option<Curve>), host: usize) {
        let meet = |mine: Option<Curve>, other: Option<Curve>| mine.and_then(|m| other.and_then(|o| m.meet(&o, e.p)));
        let (l, r) = (self.side(e, true), self.side(e, false));
        let (Some(mut p), Some(mut q)) = (meet(r, right), meet(l, left)) else { return };
        // The face of a curved wall is made of straight pieces: go in a little to leave no gap.
        if matches!(right, Some(Curve::Arc { .. })) || matches!(left, Some(Curve::Arc { .. })) {
            let bulge = match right.or(left) {
                Some(Curve::Arc { r, .. }) => p.dist(q).powi(2) / (8.0 * r) + 0.004,
                _ => 0.004,
            };
            let deep = bulge.min(self.wall(host).thickness() / 2.0);
            (p, q) = (p - e.dir * deep, q - e.dir * deep);
        }
        let point = |p: Vec2| Corner { a: p, b: p, mid: None };
        self.set(i, point(p), None, point(q));
        let (w, o) = (self.wall(e.wall), self.wall(host));
        if !w.is_covered_by(o)
            && e.wall != host
            && let (Some(p2), Some(q2)) = (meet(r, far.0), meet(l, far.1))
        {
            let mine = |left: bool| if left == e.start { Side::Left } else { Side::Right };
            let ring = vec![(p, Side::Core), (q, mine(true)), (q2, Side::Core), (p2, mine(false))];
            let void = w.taken(o);
            if let Some(out) = self.out.get_mut(e.wall) {
                out.extra.push(Extra { ring, void });
            }
        }
    }

    fn stop_at_hosts(&mut self) {
        for i in 0..self.ends.len() {
            let (Some(e), Some(Some(h))) = (self.ends.get(i).copied(), self.host.get(i).copied()) else { continue };
            if !self.stops(i) || self.done.get(i).copied().unwrap_or(true) {
                continue;
            }
            let w = self.wall(h.0);
            let c = w.curve(h.1);
            // The side of the host this wall comes from.
            let from_left = c.dir(c.station(e.p)).cross(e.dir) > 0.0;
            let (near, far) = (w.face(h.1, from_left), w.face(h.1, !from_left));
            self.stop(i, &e, (near, near), (far, far), h.0);
        }
    }

    /// Free ends are cut square.
    fn rest(&mut self) {
        for i in 0..self.ends.len() {
            if self.done.get(i).copied().unwrap_or(true) {
                continue;
            }
            let Some(e) = self.ends.get(i).copied() else { continue };
            let w = self.wall(e.wall);
            let c = w.curve(e.piece);
            let s = if e.start { 0.0 } else { c.len() };
            let point = |d: f64| {
                let p = c.beside(s, d);
                Corner { a: p, b: p, mid: None }
            };
            let (l, r) = if e.start { (w.left, w.right) } else { (w.right, w.left) };
            self.set(i, point(r), None, point(l));
        }
    }

    /// Walls that pass through each other, and walls drawn twice.
    fn cross(&mut self, near: &Near) {
        for (a, b) in near.iter().filter(|(a, b)| a.0 != b.0) {
            let (a, b) = if rank(self.walls, a.0, b.0).is_lt() { (*a, *b) } else { (*b, *a) };
            // From here on `b` goes through.
            let (w, o) = (self.wall(a.0), self.wall(b.0));
            let (c, d) = (w.curve(a.1), o.curve(b.1));
            if self.along(a, b) {
                continue;
            }
            let mid = |w: &WallLine, c: &Curve| c.offset(w.left.midpoint(w.right));
            let (Some(cm), Some(dm)) = (mid(w, &c), mid(o, &d)) else { continue };
            for p in cm.crossings(&dm) {
                let (s, t) = (c.station(p), d.station(p));
                let edge = 1e-6;
                if !(s > edge && s < c.len() - edge && t > edge && t < d.len() - edge) || c.dir(s).cross(d.dir(t)).abs() < FLAT {
                    continue;
                }
                // Ends that stop at each other or meet in a corner do not cross there.
                let reach = (w.thickness() + o.thickness()) * 2.0;
                let ends_here = |x: (usize, usize), y: (usize, usize)| {
                    [true, false].into_iter().any(|j| {
                        let i = self.end(x.0, x.1, j);
                        let same = [true, false].into_iter().any(|k| self.root(self.end(y.0, y.1, k)) == self.root(i));
                        self.ends.get(i).is_some_and(|e| e.p.dist(p) < reach) && (same || self.host.get(i) == Some(&Some(y)))
                    })
                };
                if ends_here(a, b) || ends_here(b, a) {
                    continue;
                }
                let face = |x: Option<Curve>, y: Option<Curve>| x.and_then(|x| y.and_then(|y| x.meet(&y, p)));
                let (l, r) = (w.face(a.1, true), w.face(a.1, false));
                let (ol, or) = (o.face(b.1, true), o.face(b.1, false));
                let (Some(l1), Some(l2), Some(r1), Some(r2)) = (face(l, ol), face(l, or), face(r, ol), face(r, or)) else { continue };
                let order = |p: Vec2, q: Vec2| if c.station(p) <= c.station(q) { (p, q) } else { (q, p) };
                let (mut left, mut right) = (order(l1, l2), order(r1, r2));
                if matches!(d, Curve::Arc { .. }) {
                    let deep = c.dir(s) * 0.004;
                    left = (left.0 + deep, left.1 - deep);
                    right = (right.0 + deep, right.1 - deep);
                }
                let void = w.taken(o);
                if let Some(out) = self.out.get_mut(a.0) {
                    out.cuts.push(Cut { piece: a.1, right, left, void });
                }
            }
        }
        for o in &mut self.out {
            // Overlapping cuts of a piece stay in the order of the path.
            o.cuts.sort_by_key(|a| a.piece);
        }
    }

    /// Takes out of piece `a` what piece `b` covers when they lie on top of each other.
    fn along(&mut self, a: (usize, usize), b: (usize, usize)) -> bool {
        let (w, o) = (self.wall(a.0), self.wall(b.0));
        let (c, d) = (w.curve(a.1), o.curve(b.1));
        let (Curve::Line { .. }, Curve::Line { a: p, b: q }) = (c, d) else { return false };
        if c.dir(0.0).cross(d.dir(0.0)).abs() >= PARALLEL {
            return false;
        }
        let same = c.dir(0.0).dot(d.dir(0.0)) > 0.0;
        let shift = c.lateral(p);
        let (l, r) = if same { (shift + o.left, shift + o.right) } else { (shift - o.right, shift - o.left) };
        if w.left > l + 0.01 || w.right < r - 0.01 {
            return true;
        }
        let (s, t) = (c.station(p), c.station(q));
        let (from, to) = (s.min(t).max(0.0), s.max(t).min(c.len()));
        if to - from > 1e-3 {
            let at = |d: f64| (c.beside(from, d), c.beside(to, d));
            let cut = Cut { piece: a.1, right: at(w.right), left: at(w.left), void: w.taken(o) };
            if let Some(out) = self.out.get_mut(a.0) {
                out.cuts.push(cut);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::path::pieces;
    use bidcad_geom::PolyVertex;

    fn wall(p: &[(f64, f64)], t: f64, h: f64) -> WallLine {
        let v: Vec<PolyVertex> = p.iter().map(|(x, y)| PolyVertex::new(Vec2::new(*x, *y))).collect();
        WallLine { curves: pieces(&v, false, 1.0).unwrap(), closed: false, left: t / 2.0, right: -t / 2.0, z: (0.0, h) }
    }

    fn near(a: Vec2, x: f64, y: f64) {
        assert!(a.dist(Vec2::new(x, y)) < 1e-9, "{a:?} is not at {x}, {y}");
    }

    #[test]
    fn a_corner_is_mitred() {
        let e = resolve(&[wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(4., 0.), (4., 3.)], 0.3, 3.0)]);
        let c = &e[0].caps[0][1];
        near(c.left, 3.85, 0.1);
        near(c.right, 4.15, -0.1);
        let c = &e[1].caps[0][0];
        near(c.left, 3.85, 0.1);
        near(c.right, 4.15, -0.1);
        assert!(e.iter().all(|e| e.extra.is_empty() && e.cuts.is_empty()));
    }

    #[test]
    fn ends_drawn_to_the_faces_make_the_same_corner() {
        // The second wall starts at the inner face of the first.
        let e = resolve(&[wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(4., 0.1), (4., 3.)], 0.2, 3.0)]);
        near(e[0].caps[0][1].right, 4.1, -0.1);
        // It starts at the outer face: the first one stops at its side.
        let e = resolve(&[wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(4., -0.13), (4., 3.)], 0.2, 3.0)]);
        near(e[0].caps[0][1].right, 3.9, -0.1);
        near(e[1].caps[0][0].right, 4.1, -0.13);
    }

    #[test]
    fn a_wall_stops_at_the_one_it_lands_on() {
        for x in [1.97, 2.0, 2.05, 2.1, 2.14] {
            let e = resolve(&[wall(&[(2., -3.), (2., 3.)], 0.2, 3.0), wall(&[(5., 0.), (x, 0.)], 0.1, 2.5)]);
            near(e[1].caps[0][1].left, 2.1, -0.05);
            near(e[1].caps[0][1].right, 2.1, 0.05);
            assert!(e[0].cuts.is_empty());
        }
        let e = resolve(&[wall(&[(2., -3.), (2., 3.)], 0.2, 3.0), wall(&[(5., 0.), (2.3, 0.)], 0.1, 2.5)]);
        near(e[1].caps[0][1].left, 2.3, -0.05);
    }

    #[test]
    fn three_ends_in_line_and_across_are_a_t() {
        let e = resolve(&[wall(&[(0., 0.), (2., 0.)], 0.2, 3.0), wall(&[(2., 0.), (4., 0.)], 0.2, 3.0), wall(&[(2., 0.), (2., 3.)], 0.1, 4.0)]);
        near(e[2].caps[0][0].left, 1.95, 0.1);
        near(e[0].caps[0][1].left, 2.0, 0.1);
        assert_eq!(e[2].extra.len(), 1, "the taller wall goes on above the others");
        assert_eq!(e[2].extra[0].void, (-1.0, 3.0));
    }

    #[test]
    fn crossing_walls_interrupt_the_lesser_one() {
        let e = resolve(&[wall(&[(0., 0.), (4., 0.)], 0.1, 3.0), wall(&[(2., -2.), (2., 2.)], 0.2, 3.0)]);
        assert!(e[1].cuts.is_empty());
        near(e[0].cuts[0].left.0, 1.9, 0.05);
        near(e[0].cuts[0].left.1, 2.1, 0.05);
    }

    #[test]
    fn a_wall_drawn_twice_is_taken_out_once() {
        let e = resolve(&[wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(3., 0.), (1., 0.)], 0.2, 3.0)]);
        assert!(e[0].cuts.is_empty());
        near(e[1].cuts[0].left.0, 3.0, -0.1);
        near(e[1].cuts[0].left.1, 1.0, -0.1);
    }

    #[test]
    fn a_star_of_three_shares_its_centre() {
        let p = |a: f64| (3.0 * a.to_radians().cos(), 3.0 * a.to_radians().sin());
        let e = resolve(&[wall(&[(0., 0.), p(90.)], 0.2, 3.0), wall(&[(0., 0.), p(210.)], 0.2, 3.0), wall(&[p(330.), (0., 0.)], 0.2, 3.0)]);
        assert!(e.iter().all(|e| e.caps[0].iter().any(|c| c.mid.len() == 1)));
        assert_eq!(e[0].caps[0][0].left, e[1].caps[0][0].right);
    }

    #[test]
    fn mirrored_ends_keep_their_order() {
        let mut e = resolve(&[wall(&[(0., 0.), (4., 0.)], 0.2, 3.0), wall(&[(4., 0.), (4., 3.)], 0.2, 2.0)]);
        e[0].transform(&Mat3::mirror(Vec2::ZERO, Vec2::X));
        near(e[0].caps[0][1].right, 3.9, -0.1);
        let x = &e[0].extra[0].ring;
        let area: f64 = x.iter().zip(x.iter().cycle().skip(1)).map(|(a, b)| a.0.cross(b.0)).sum();
        assert!(area > 0.0);
        let side = x.iter().find(|r| r.1 != Side::Core).unwrap();
        assert_eq!(side.1, Side::Right);
        near(side.0, 3.9, -0.1);
    }
}
