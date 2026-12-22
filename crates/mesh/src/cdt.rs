//! Constrained Delaunay triangulation of points in a plane.
//!
//! Points are inserted along a Hilbert curve (so locating each one is a short walk), constraint
//! edges are then forced in by edge flips. Every topological decision uses the exact
//! [`orient`], which keeps the triangulation valid for any input; the Delaunay property avoids
//! slivers wherever the input allows it.

use std::collections::VecDeque;

use bidcad_geom::Vec2;

use crate::predicates::{in_circle, orient};
use crate::util::{At, FastMap, NONE, edge_key};

/// Why a set of edges could not be triangulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CdtError {
    /// Two constraint edges cross away from their ends.
    Crossing((u32, u32), (u32, u32)),
    /// The edges do not separate inside from outside.
    Inconsistent,
    /// Not finite, or an internal bound was reached.
    Broken,
}

pub(crate) struct Cdt {
    pts: Vec<Vec2>,
    /// Counter-clockwise corners.
    pub tri: Vec<[u32; 3]>,
    /// Neighbour across the edge opposite to each corner.
    adj: Vec<[u32; 3]>,
    /// Whether the edge opposite to each corner is a constraint.
    fixed: Vec<[bool; 3]>,
    /// A triangle at each point.
    at_point: Vec<u32>,
    /// First input point with the same coordinates.
    twin: Vec<u32>,
    inputs: u32,
}

fn next3(i: u32) -> u32 {
    if i >= 2 { 0 } else { i + 1 }
}
fn prev3(i: u32) -> u32 {
    if i == 0 { 2 } else { i - 1 }
}

/// Position along a Hilbert curve over a 65536 x 65536 grid.
fn hilbert(mut x: u32, mut y: u32) -> u32 {
    let mut d = 0u32;
    let mut s = 1u32 << 15;
    while s > 0 {
        let rx = u32::from(x & s > 0);
        let ry = u32::from(y & s > 0);
        d = d.wrapping_add(s.wrapping_mul(s).wrapping_mul((3 * rx) ^ ry));
        if ry == 0 {
            if rx == 1 {
                x = 0xFFFF - (x & 0xFFFF);
                y = 0xFFFF - (y & 0xFFFF);
            }
            std::mem::swap(&mut x, &mut y);
        }
        s >>= 1;
    }
    d
}

enum Place {
    Point(u32),
    Edge(u32, u32),
    Inside(u32),
}

impl Cdt {
    pub fn new(points: &[Vec2]) -> Result<Cdt, CdtError> {
        let n = points.len();
        if n < 3 || n > u32::MAX as usize / 8 || points.iter().any(|p| !p.is_finite()) {
            return Err(CdtError::Broken);
        }
        let (mut lo, mut hi) = (points.at(0u32), points.at(0u32));
        for p in points {
            lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let size = (hi.x - lo.x).max(hi.y - lo.y);
        if size.is_nan() || size <= 0.0 {
            return Err(CdtError::Broken);
        }
        let mid = Vec2::new(lo.x + (hi.x - lo.x) * 0.5, lo.y + (hi.y - lo.y) * 0.5);
        let mut pts = points.to_vec();
        let m = size * 32.0;
        pts.extend([Vec2::new(mid.x - 2.0 * m, mid.y - m), Vec2::new(mid.x + 2.0 * m, mid.y - m), Vec2::new(mid.x, mid.y + 2.0 * m)]);
        let s = n as u32;
        let mut cdt = Cdt {
            pts,
            tri: Vec::with_capacity(2 * n + 1),
            adj: Vec::with_capacity(2 * n + 1),
            fixed: Vec::new(),
            at_point: vec![NONE; n + 3],
            twin: (0..s + 3).collect(),
            inputs: s,
        };
        cdt.tri.push([s, s + 1, s + 2]);
        cdt.adj.push([NONE; 3]);
        for i in 0..3 {
            cdt.at_point.put(s + i, 0);
        }
        let scale = 65535.0 / size;
        let mut order: Vec<(u32, u32)> =
            points.iter().enumerate().map(|(i, p)| (hilbert(((p.x - lo.x) * scale) as u32, ((p.y - lo.y) * scale) as u32), i as u32)).collect();
        order.sort_unstable();
        let mut from = 0;
        for (_, i) in order {
            from = cdt.insert(i, from)?;
        }
        // The first input point of every group of equal points represents it.
        let mut first: FastMap<u32, u32> = FastMap::default();
        for i in 0..s {
            let t = cdt.twin.at(i);
            let r = *first.entry(t).or_insert(i);
            cdt.twin.put(i, r);
        }
        if first.iter().any(|(t, r)| t != r) {
            for t in &mut cdt.tri {
                for v in t.iter_mut() {
                    if let Some(r) = first.get(v) {
                        *v = *r;
                    }
                }
            }
            for (t, r) in &first {
                let at = cdt.at_point.at(*t);
                cdt.at_point.put(*r, at);
            }
        }
        cdt.fixed = vec![[false; 3]; cdt.tri.len()];
        Ok(cdt)
    }

    #[inline]
    fn p(&self, v: u32) -> Vec2 {
        self.pts.at(v)
    }

    /// The point used for input point `i`: the first one with the same coordinates.
    pub fn point(&self, i: u32) -> u32 {
        self.twin.at(i)
    }

    /// Whether the triangle has a corner of the enclosing triangle.
    pub fn is_outer(&self, t: u32) -> bool {
        self.tri.at(t).iter().any(|v| *v >= self.inputs)
    }

    fn corner_of(&self, t: u32, v: u32) -> Option<u32> {
        self.tri.at(t).iter().position(|x| *x == v).map(|i| i as u32)
    }

    /// Which corner of `t` faces the neighbour `s`, whose shared edge is `a`-`b`.
    fn facing(&self, t: u32, a: u32, b: u32) -> Option<u32> {
        self.tri.at(t).iter().position(|x| *x != a && *x != b).map(|i| i as u32)
    }

    fn relink(&mut self, t: u32, old: u32, new: u32) {
        if t == NONE {
            return;
        }
        if let Some(a) = self.adj.get_mut(t as usize) {
            for x in a.iter_mut() {
                if *x == old {
                    *x = new;
                }
            }
        }
    }

    fn set(&mut self, t: u32, v: [u32; 3], n: [u32; 3]) {
        self.tri.put(t, v);
        self.adj.put(t, n);
        for c in v {
            self.at_point.put(c, t);
        }
    }

    fn locate(&self, p: Vec2, from: u32) -> Option<Place> {
        let mut t = from;
        for step in 0..self.tri.len() as u32 * 2 + 8 {
            let v = self.tri.at(t);
            if let Some(c) = v.into_iter().find(|c| self.p(*c) == p) {
                return Some(Place::Point(c));
            }
            let mut on = None;
            let mut moved = false;
            for k in 0..3 {
                let i = (k + step) % 3;
                let o = orient(self.p(v.at(next3(i))), self.p(v.at(prev3(i))), p);
                if o < 0.0 {
                    let n = self.adj.at(t).at(i);
                    if n == NONE {
                        return None;
                    }
                    t = n;
                    moved = true;
                    break;
                }
                if o == 0.0 {
                    on = Some(i);
                }
            }
            if !moved {
                return Some(match on {
                    Some(i) => Place::Edge(t, i),
                    None => Place::Inside(t),
                });
            }
        }
        None
    }

    fn insert(&mut self, p: u32, from: u32) -> Result<u32, CdtError> {
        let mut stack: Vec<u32>;
        let last;
        match self.locate(self.p(p), from).ok_or(CdtError::Broken)? {
            Place::Point(v) => {
                self.twin.put(p, v);
                return Ok(self.at_point.at(v));
            }
            Place::Inside(t) => {
                let [a, b, c] = self.tri.at(t);
                let [na, nb, nc] = self.adj.at(t);
                let t1 = self.tri.len() as u32;
                let t2 = t1 + 1;
                self.tri.extend([[0; 3]; 2]);
                self.adj.extend([[NONE; 3]; 2]);
                self.set(t, [p, b, c], [na, t1, t2]);
                self.set(t1, [p, c, a], [nb, t2, t]);
                self.set(t2, [p, a, b], [nc, t, t1]);
                self.relink(nb, t, t1);
                self.relink(nc, t, t2);
                stack = vec![t, t1, t2];
                last = t;
            }
            Place::Edge(t, i) => {
                let v = self.tri.at(t);
                let n = self.adj.at(t);
                let (a, b, c) = (v.at(i), v.at(next3(i)), v.at(prev3(i)));
                let (nb, nc) = (n.at(next3(i)), n.at(prev3(i)));
                let s = n.at(i);
                if s == NONE {
                    return Err(CdtError::Broken);
                }
                let j = self.facing(s, b, c).ok_or(CdtError::Broken)?;
                let (w, m) = (self.tri.at(s), self.adj.at(s));
                let d = w.at(j);
                // s = (d, c, b)
                let (mc, mb) = (m.at(next3(j)), m.at(prev3(j)));
                let t2 = self.tri.len() as u32;
                let t4 = t2 + 1;
                self.tri.extend([[0; 3]; 2]);
                self.adj.extend([[NONE; 3]; 2]);
                self.set(t, [p, c, a], [nb, t2, t4]);
                self.set(t2, [p, a, b], [nc, s, t]);
                self.set(s, [p, b, d], [mc, t4, t2]);
                self.set(t4, [p, d, c], [mb, t, s]);
                self.relink(nc, t, t2);
                self.relink(mb, s, t4);
                stack = vec![t, t2, s, t4];
                last = t;
            }
        }
        // Restore the Delaunay property around the new point (corner 0 of every triangle here).
        while let Some(t) = stack.pop() {
            let v = self.tri.at(t);
            let s = self.adj.at(t).at(0u32);
            if s == NONE {
                continue;
            }
            let Some(j) = self.facing(s, v.at(1u32), v.at(2u32)) else { return Err(CdtError::Broken) };
            let d = self.tri.at(s).at(j);
            if in_circle(self.p(v.at(0u32)), self.p(v.at(1u32)), self.p(v.at(2u32)), self.p(d)) {
                self.flip(t, 0)?;
                stack.push(t);
                stack.push(s);
            }
        }
        Ok(last)
    }

    /// Replaces the edge opposite to corner `i` of `t` by the other diagonal. Afterwards `t` is
    /// (a, b, d) and its neighbour (a, d, c).
    fn flip(&mut self, t: u32, i: u32) -> Result<(), CdtError> {
        let v = self.tri.at(t);
        let n = self.adj.at(t);
        let s = n.at(i);
        let (a, b, c) = (v.at(i), v.at(next3(i)), v.at(prev3(i)));
        if s == NONE {
            return Err(CdtError::Broken);
        }
        let j = self.facing(s, b, c).ok_or(CdtError::Broken)?;
        let (w, m) = (self.tri.at(s), self.adj.at(s));
        let d = w.at(j);
        let (nb, nc) = (n.at(next3(i)), n.at(prev3(i)));
        let (mc, mb) = (m.at(next3(j)), m.at(prev3(j)));
        if !self.fixed.is_empty() {
            let (f, g) = (self.fixed.at(t), self.fixed.at(s));
            self.fixed.put(t, [g.at(next3(j)), false, f.at(prev3(i))]);
            self.fixed.put(s, [g.at(prev3(j)), f.at(next3(i)), false]);
        }
        self.set(t, [a, b, d], [mc, s, nc]);
        self.set(s, [a, d, c], [mb, nb, t]);
        self.relink(mc, s, t);
        self.relink(nb, t, s);
        Ok(())
    }

    /// Triangles around `v`, counter-clockwise, as (triangle, corner of `v`).
    fn around(&self, v: u32) -> Vec<(u32, u32)> {
        let first = self.at_point.at(v);
        let mut out = Vec::with_capacity(8);
        let mut t = first;
        for _ in 0..self.tri.len() {
            let Some(k) = self.corner_of(t, v) else { break };
            out.push((t, k));
            t = self.adj.at(t).at(next3(k));
            if t == first || t == NONE {
                break;
            }
        }
        out
    }

    /// The triangle and corner opposite to the edge `a`-`b`.
    fn find_edge(&self, a: u32, b: u32) -> Option<(u32, u32)> {
        // Corners of the enclosing triangle are not surrounded: turn around the other end.
        let (a, b) = if a >= self.inputs { (b, a) } else { (a, b) };
        let first = self.at_point.at(a);
        let mut t = first;
        for _ in 0..self.tri.len() {
            let k = self.corner_of(t, a)?;
            let v = self.tri.at(t);
            if v.at(next3(k)) == b {
                return Some((t, prev3(k)));
            }
            if v.at(prev3(k)) == b {
                return Some((t, next3(k)));
            }
            t = self.adj.at(t).at(next3(k));
            if t == first || t == NONE {
                return None;
            }
        }
        None
    }

    fn fix(&mut self, t: u32, i: u32) {
        let v = self.tri.at(t);
        let s = self.adj.at(t).at(i);
        if let Some(f) = self.fixed.get_mut(t as usize) {
            f.put(i, true);
        }
        if s != NONE
            && let Some(j) = self.facing(s, v.at(next3(i)), v.at(prev3(i)))
            && let Some(f) = self.fixed.get_mut(s as usize)
        {
            f.put(j, true);
        }
    }

    /// Makes the segment between two input points part of the triangulation. The pieces it was
    /// split into by points exactly on it are appended to `pieces`, in order from `a` to `b`.
    pub fn constrain(&mut self, a: u32, b: u32, pieces: &mut Vec<(u32, u32)>) -> Result<(), CdtError> {
        let (mut a, b) = (self.point(a), self.point(b));
        for _ in 0..self.pts.len() {
            if a == b {
                return Ok(());
            }
            let c = self.constrain_step(a, b)?;
            pieces.push((a, c));
            a = c;
        }
        Err(CdtError::Broken)
    }

    fn constrain_step(&mut self, a: u32, b: u32) -> Result<u32, CdtError> {
        if let Some((t, i)) = self.find_edge(a, b) {
            self.fix(t, i);
            return Ok(b);
        }
        let (pa, pb) = (self.p(a), self.p(b));
        let mut entry = None;
        for (t, k) in self.around(a) {
            let v = self.tri.at(t);
            let (r, l) = (v.at(next3(k)), v.at(prev3(k)));
            let o = orient(pa, pb, self.p(r));
            if o == 0.0 && (self.p(r) - pa).dot(pb - pa) > 0.0 {
                self.fix(t, prev3(k));
                return Ok(r);
            }
            if o < 0.0 && orient(pa, pb, self.p(l)) > 0.0 {
                entry = Some((t, k, r, l));
                break;
            }
        }
        let (mut t, mut i, mut r, mut l) = entry.ok_or(CdtError::Broken)?;
        let mut queue = VecDeque::new();
        let mut target = NONE;
        for _ in 0..self.tri.len() {
            if self.fixed.at(t).at(i) {
                return Err(CdtError::Crossing((a, b), (r, l)));
            }
            queue.push_back((r, l));
            let s = self.adj.at(t).at(i);
            if s == NONE {
                return Err(CdtError::Broken);
            }
            let j = self.facing(s, r, l).ok_or(CdtError::Broken)?;
            let d = self.tri.at(s).at(j);
            let o = if d == b { 0.0 } else { orient(pa, pb, self.p(d)) };
            if o == 0.0 {
                target = d;
                break;
            }
            // Leave through the edge between `d` and the point on the other side.
            t = s;
            let left_behind = if o > 0.0 { std::mem::replace(&mut l, d) } else { std::mem::replace(&mut r, d) };
            i = self.corner_of(s, left_behind).ok_or(CdtError::Broken)?;
        }
        if target == NONE {
            return Err(CdtError::Broken);
        }
        let pt = self.p(target);
        let mut fresh = Vec::new();
        let mut budget = 64 + queue.len().saturating_mul(queue.len()).saturating_mul(4);
        while let Some((r, l)) = queue.pop_front() {
            budget = budget.checked_sub(1).ok_or(CdtError::Broken)?;
            let (t, i) = self.find_edge(r, l).ok_or(CdtError::Broken)?;
            let v = self.tri.at(t);
            let p = v.at(i);
            let s = self.adj.at(t).at(i);
            if s == NONE {
                return Err(CdtError::Broken);
            }
            let j = self.facing(s, r, l).ok_or(CdtError::Broken)?;
            let d = self.tri.at(s).at(j);
            let (pp, pd) = (self.p(p), self.p(d));
            let (x, y) = (orient(pp, pd, self.p(r)), orient(pp, pd, self.p(l)));
            if !(x < 0.0 && y > 0.0 || x > 0.0 && y < 0.0) {
                queue.push_back((r, l));
                continue;
            }
            self.flip(t, i)?;
            let ends = p == a || p == target || d == a || d == target;
            let (x, y) = (orient(pa, pt, pp), orient(pa, pt, pd));
            if !ends && (x < 0.0 && y > 0.0 || x > 0.0 && y < 0.0) {
                queue.push_back((p, d));
            } else {
                fresh.push((p, d));
            }
        }
        let (t, i) = self.find_edge(a, target).ok_or(CdtError::Broken)?;
        self.fix(t, i);
        self.improve(fresh)?;
        Ok(target)
    }

    /// Flips free edges until they are locally Delaunay again.
    fn improve(&mut self, mut edges: Vec<(u32, u32)>) -> Result<(), CdtError> {
        let mut budget = 64 + edges.len().saturating_mul(64);
        while let Some((a, b)) = edges.pop() {
            if budget == 0 {
                return Ok(());
            }
            budget -= 1;
            let Some((t, i)) = self.find_edge(a, b) else { continue };
            if self.fixed.at(t).at(i) {
                continue;
            }
            let v = self.tri.at(t);
            let s = self.adj.at(t).at(i);
            if s == NONE {
                continue;
            }
            let Some(j) = self.facing(s, a, b) else { continue };
            let d = self.tri.at(s).at(j);
            let (p, q, r) = (v.at(i), v.at(next3(i)), v.at(prev3(i)));
            if in_circle(self.p(p), self.p(q), self.p(r), self.p(d))
                && orient(self.p(p), self.p(q), self.p(d)) > 0.0
                && orient(self.p(p), self.p(d), self.p(r)) > 0.0
            {
                self.flip(t, i)?;
                edges.extend([(p, q), (q, d), (d, r), (r, p)]);
            }
        }
        Ok(())
    }

    /// Number of the region of every triangle, regions being separated by constraint edges.
    /// Region 0 is the one outside of everything.
    pub fn regions(&self) -> (Vec<u32>, u32) {
        let mut region = vec![NONE; self.tri.len()];
        let mut stack = Vec::new();
        let mut count = 0;
        let outer = (0..self.tri.len() as u32).filter(|t| self.is_outer(*t));
        for t in outer.chain(0..self.tri.len() as u32) {
            if region.at(t) != NONE {
                continue;
            }
            // Everything around the enclosing triangle is one region.
            let id = if self.is_outer(t) { 0 } else { count.max(1) };
            count = count.max(id + 1);
            region.put(t, id);
            stack.push(t);
            while let Some(t) = stack.pop() {
                let (n, f) = (self.adj.at(t), self.fixed.at(t));
                for i in 0..3u32 {
                    let s = n.at(i);
                    if s != NONE && !f.at(i) && region.at(s) == NONE {
                        region.put(s, id);
                        stack.push(s);
                    }
                }
            }
        }
        (region, count)
    }

    /// Calls `f(triangle, a, b, neighbour)` for every constraint edge of every triangle, `a` to
    /// `b` being its counter-clockwise direction in the triangle.
    pub fn each_fixed(&self, mut f: impl FnMut(u32, u32, u32, u32)) {
        for t in 0..self.tri.len() as u32 {
            let (v, n, x) = (self.tri.at(t), self.adj.at(t), self.fixed.at(t));
            for i in 0..3u32 {
                if x.at(i) {
                    f(t, v.at(next3(i)), v.at(prev3(i)), n.at(i));
                }
            }
        }
    }
}

/// Triangulates the region to the left of the given directed edges (point indices). An edge given
/// in both directions has the region on both sides. Triangles are counter-clockwise and use the
/// first of several equal points.
pub(crate) fn fill(points: &[Vec2], edges: &[(u32, u32)]) -> Result<Vec<[u32; 3]>, CdtError> {
    let mut cdt = Cdt::new(points)?;
    // Bit 1: the region is left of the edge from its smaller to its larger point; bit 2: right.
    let mut sides: FastMap<(u32, u32), u8> = FastMap::default();
    let mut pieces = Vec::new();
    for (a, b) in edges {
        pieces.clear();
        cdt.constrain(*a, *b, &mut pieces)?;
        for (a, b) in &pieces {
            *sides.entry(edge_key(*a, *b)).or_insert(0) |= if a < b { 1 } else { 2 };
        }
    }
    let (region, count) = cdt.regions();
    let mut inside: Vec<u8> = vec![0; count as usize];
    cdt.each_fixed(|t, a, b, _| {
        let s = sides.get(&edge_key(a, b)).copied().unwrap_or(0);
        let here = s & if a < b { 1 } else { 2 } != 0;
        let r = region.at(t);
        let old = inside.at(r);
        inside.put(r, old | if here { 1 } else { 2 });
    });
    if inside.at(0u32) & 1 != 0 || inside.contains(&3) {
        return Err(CdtError::Inconsistent);
    }
    Ok((0..cdt.tri.len() as u32).filter(|t| inside.at(region.at(*t)) == 1).map(|t| cdt.tri.at(t)).collect())
}

/// Joins directed edges into closed loops. Where several loops meet in a point, each keeps to the
/// region on its left, so a loop never crosses another. Chains that do not close are dropped.
pub(crate) fn trace_loops(points: &[Vec2], edges: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let mut from: Vec<u32> = (0..edges.len() as u32).collect();
    let end = |e: u32| edges.at(e);
    from.sort_by_key(|e| (end(*e).0, *e));
    let mut start: FastMap<u32, u32> = FastMap::default();
    for (i, e) in from.iter().enumerate() {
        start.entry(end(*e).0).or_insert(i as u32);
    }
    let mut used = vec![false; edges.len()];
    let mut loops = Vec::new();
    for first in 0..edges.len() as u32 {
        if used.at(first) {
            continue;
        }
        let mut path = Vec::new();
        let mut e = first;
        let closed = loop {
            used.put(e, true);
            let (a, b) = end(e);
            path.push(a);
            if b == end(first).0 && path.len() > 1 && !continues_inside(points, edges, &from, &start, &used, e, first) {
                break true;
            }
            match next_edge(points, edges, &from, &start, &used, e) {
                Some(n) => e = n,
                None => break b == end(first).0,
            }
        };
        if closed && path.len() > 2 {
            loops.push(path);
        }
    }
    loops
}

/// Clockwise angle from the way back along `e` to the edge `o`, in (0, 2π].
fn turn(points: &[Vec2], edges: &[(u32, u32)], e: u32, o: u32) -> f64 {
    let (a, b) = edges.at(e);
    let (_, c) = edges.at(o);
    let (back, out) = (points.at(a) - points.at(b), points.at(c) - points.at(b));
    let t = -back.cross(out).atan2(back.dot(out));
    if t <= 0.0 { t + std::f64::consts::TAU } else { t }
}

/// The unused edge leaving the end of `e` that bounds the same region.
fn next_edge(points: &[Vec2], edges: &[(u32, u32)], from: &[u32], start: &FastMap<u32, u32>, used: &[bool], e: u32) -> Option<u32> {
    let b = edges.at(e).1;
    let mut best: Option<(f64, u32)> = None;
    for o in from.iter().skip(*start.get(&b)? as usize).take_while(|o| edges.at(**o).0 == b) {
        if !used.at(*o) {
            let t = turn(points, edges, e, *o);
            if best.is_none_or(|(x, _)| t < x) {
                best = Some((t, *o));
            }
        }
    }
    best.map(|(_, o)| o)
}

/// Whether, back at the start of a loop, another unused edge bounds the region before `first`.
fn continues_inside(points: &[Vec2], edges: &[(u32, u32)], from: &[u32], start: &FastMap<u32, u32>, used: &[bool], e: u32, first: u32) -> bool {
    next_edge(points, edges, from, start, used, e).is_some_and(|o| turn(points, edges, e, o) < turn(points, edges, e, first))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(points: &[Vec2], tris: &[[u32; 3]]) -> f64 {
        tris.iter().map(|t| (points[t[1] as usize] - points[t[0] as usize]).cross(points[t[2] as usize] - points[t[0] as usize]) / 2.0).sum()
    }

    fn ring(n: u32, from: u32) -> Vec<(u32, u32)> {
        (0..n).map(|i| (from + i, from + (i + 1) % n)).collect()
    }

    #[test]
    fn square_with_a_hole() {
        let v = Vec2::new;
        let p = [v(0., 0.), v(4., 0.), v(4., 4.), v(0., 4.), v(1., 1.), v(1., 3.), v(3., 3.), v(3., 1.)];
        let mut e = ring(4, 0);
        e.extend(ring(4, 4));
        let t = fill(&p, &e).unwrap();
        assert_eq!(t.len(), 8);
        assert_eq!(area(&p, &t), 12.0);
    }

    #[test]
    fn spiral_and_comb_shapes_fill_exactly() {
        // A comb with deep teeth forces long constraints through many Delaunay edges.
        let mut p = vec![];
        for i in 0..200 {
            let x = f64::from(i);
            p.push(Vec2::new(x, if i % 2 == 0 { 0.0 } else { 100.0 }));
        }
        p.push(Vec2::new(199.0, 101.0));
        p.push(Vec2::new(0.0, 101.0));
        let t = fill(&p, &ring(p.len() as u32, 0)).unwrap();
        assert_eq!(t.len(), p.len() - 2);
        assert!((area(&p, &t) - bidcad_geom::shoelace(&p).abs()).abs() < 1e-6 || bidcad_geom::shoelace(&p) < 0.0);
    }

    #[test]
    fn a_constraint_next_to_the_enclosing_triangle() {
        // A nearly pinched roof face: its long side crosses an edge to the enclosing triangle.
        let v = Vec2::new;
        let p = [
            v(0.0, 0.0),
            v(4.004266432620007, 0.0),
            v(-2.9686240507109702, 2.5764620936838583),
            v(-3.9098704686540544, 3.3931031658686064),
            v(-3.4701623721460266, 3.5321380587972184),
            v(-3.3316508014266333, 3.56102880216243),
            v(-3.7795383851018545, 3.622545865293088),
            v(-3.6664791259042744, 3.6473218089854167),
        ];
        let e = [(0, 1), (1, 2), (3, 0), (5, 4), (2, 5), (6, 3), (7, 6), (4, 7)];
        assert_eq!(fill(&p, &e).unwrap().len(), 6);
    }

    #[test]
    fn crossing_edges_are_reported() {
        let v = Vec2::new;
        let p = [v(0., 0.), v(4., 4.), v(4., 0.), v(0., 4.)];
        assert!(matches!(fill(&p, &ring(4, 0)), Err(CdtError::Crossing(..))));
    }

    #[test]
    fn loops_that_touch_stay_apart() {
        let v = Vec2::new;
        // Two squares meeting at (1, 1).
        let p = [v(0., 0.), v(1., 0.), v(1., 1.), v(0., 1.), v(2., 1.), v(2., 2.), v(1., 2.)];
        let e = [(0, 1), (1, 2), (2, 3), (3, 0), (2, 4), (4, 5), (5, 6), (6, 2)];
        for shift in 0..8 {
            let mut e = e;
            e.rotate_left(shift);
            let l = trace_loops(&p, &e);
            assert_eq!(l.len(), 2, "{l:?}");
            assert!(l.iter().all(|l| l.len() == 4));
        }
    }
}
