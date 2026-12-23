//! Storeys whose rooms do not all have one floor level.
//!
//! Between two storeys of which one has parts of its own level nothing is level any more: the
//! floor is a slab for each group of rooms, and every wall stands on the lowest slab beside it
//! and ends under the lowest slab over it. Outer walls, and the wall at a step, reach down beside
//! the slab they enclose, so that there is neither a gap nor anything twice.
//!
//! ```text
//!   room at 0.00  |   | room at +0.90
//!                 |   |____________
//!   ______________|___|____________
//!   ______________.....
//! ```
//!
//! Joint `j` is the floor of level `j`; the one after the last level is the roof.

use std::collections::BTreeMap;

use bidcad_geom::{Bounds2, Vec2, point_in_polygon, region};

use super::{
    Work,
    emit::Upright,
    graph::Rooms,
    layout::Plan,
    poly,
    rims::{self, Rim},
    storeys::Building,
    walls::{OnPath, Path, Wall},
};

/// Distance between the places along a wall where it is looked at, and most of them.
const LOOK: f64 = 0.1;
const MAX_LOOKS: usize = 600;
/// Outlines closer than this touch.
const TOUCH: f64 = 0.05;
/// Same height.
const SAME: f64 = 1e-6;

/// The storeys with what is needed to find what is over and under a place.
pub(super) struct Stack<'a> {
    pub b: &'a Building,
    pub plans: &'a [Plan],
    pub rooms: &'a Rooms,
    pub walls: &'a [Wall],
    /// The plan of each room.
    pub of_room: &'a [Option<usize>],
    pub slab: f64,
    /// How far outer walls stand over a flat roof; `None`: the roof is not flat.
    pub parapet: Option<f64>,
}

/// A part of a floor or of a flat roof at one height, in the coordinates of its plan.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub outline: Vec<Vec2>,
    /// Over the floor of its storey.
    pub lift: f64,
    /// Lines of the outline's outer walls and steps down, for what covers the walls: where each
    /// one is and how thick its wall.
    pub open: Vec<(Vec2, Vec2, f64)>,
}

impl Stack<'_> {
    pub fn plan(&self, level: usize) -> Option<usize> {
        self.b.level(level)?.plan
    }
    fn moved(&self, level: usize) -> Vec2 {
        self.plan(level).and_then(|p| self.plans.get(p)).map(|p| p.moved).unwrap_or_default()
    }
    /// Height from floor to ceiling.
    pub fn clear(&self, level: usize) -> f64 {
        self.b.level(level).map_or(2.7, |l| (l.rise - self.slab).max(1.0))
    }
    fn lift(&self, room: usize) -> f64 {
        self.b.lift.get(room).copied().unwrap_or(0.0)
    }
    fn split(&self, level: usize) -> bool {
        self.plan(level).is_some_and(|p| self.rooms_of(p).any(|r| self.lift(r) != 0.0))
    }
    pub fn rooms_of(&self, plan: usize) -> impl Iterator<Item = usize> + '_ {
        self.of_room.iter().enumerate().filter(move |(_, p)| **p == Some(plan)).map(|(r, _)| r)
    }
    /// Whether joint `j` is not all on one height.
    pub fn stepped(&self, j: usize) -> bool {
        let last = self.b.levels.len();
        j < last && self.split(j) || j.checked_sub(1).is_some_and(|k| self.split(k))
    }
    /// The room of a level at a point of the building, up to the axes of its walls.
    fn room_at(&self, level: usize, p: Vec2) -> Option<usize> {
        let q = p - self.moved(level);
        self.rooms_of(self.plan(level)?).find(|r| self.rooms.faces.get(*r).is_some_and(|f| point_in_polygon(&f.axis, q)))
    }
    fn outlines(&self, level: usize) -> Vec<Vec<Vec2>> {
        let Some(p) = self.plan(level) else { return Vec::new() };
        let own = |q: &&Vec<Vec2>| super::layout::plan_near(self.plans, q) == Some(p);
        self.rooms.outlines.iter().filter(own).cloned().collect()
    }
    /// How far the floor of `level` at a point is over the storey's; `None`: it has none there.
    pub fn floor_at(&self, level: usize, p: Vec2) -> Option<f64> {
        if level >= self.b.levels.len() {
            return None;
        }
        if let Some(r) = self.room_at(level, p) {
            return Some(self.lift(r));
        }
        // It covers what the storey below has more.
        let on = |l: usize| {
            let q = p - self.moved(l);
            self.outlines(l).iter().any(|o| point_in_polygon(o, q))
        };
        (on(level) || level.checked_sub(1).is_some_and(on)).then_some(0.0)
    }

    /// Bottom and top of a wall of `level` at a place along it, over the storey's floor, and the
    /// top without what stands beside a slab.
    fn upright(&self, level: usize, wall: usize, w: &Wall, s: f64, rim: Option<&Rim>) -> (f64, f64, f64) {
        let (l, r) = self.rooms.beside(wall, s);
        let own: Vec<f64> = [l, r].iter().flatten().map(|r| self.lift(*r)).collect();
        let low = own.iter().copied().reduce(f64::min).unwrap_or(0.0);
        let high = own.iter().copied().reduce(f64::max).unwrap_or(0.0);
        let outer = own.len() < 2;
        let base = if !self.stepped(level) {
            0.0
        } else if level == 0 && outer {
            // Down beside the lowest slab, and to the ground where the floor is higher than that.
            low.min(0.0) - self.slab
        } else if outer {
            low - self.slab
        } else {
            low
        };
        let clear = self.clear(level);
        let next = level + 1;
        if !self.stepped(next) {
            let rise = if rim.is_some_and(|r| r.rises(wall, s)) {
                self.slab + if next == self.b.levels.len() { self.parapet.unwrap_or(0.0) } else { 0.0 }
            } else {
                0.0
            };
            return (base, clear + rise, clear);
        }
        if next >= self.b.levels.len() {
            let top = high + clear;
            return match self.parapet {
                // A flat roof in steps.
                Some(p) if outer || high - low > SAME => (base, top + self.slab + p, top),
                Some(_) => (base, top, top),
                // Under a roof of one piece all of them end at its height.
                None => {
                    let all = self.plan(level).into_iter().flat_map(|p| self.rooms_of(p)).map(|r| self.lift(r)).fold(0.0, f64::max);
                    (base, all + clear, all + clear)
                }
            };
        }
        let side = w.c.tangent(s).perp() * (w.t / 2.0 - 0.01).max(0.005);
        let p = w.c.at(s) + self.moved(level);
        let over = [p + side, p - side].iter().filter_map(|q| self.floor_at(next, *q)).reduce(f64::min).unwrap_or(0.0);
        let top = over + clear;
        (base, top, top)
    }

    /// The walls of a path of `level`, in pieces of one height each.
    pub fn walls(&self, level: usize, path: &Path, rim: Option<&Rim>, work: &mut Work) -> Vec<(Path, Upright)> {
        let same = |a: (f64, f64, f64), b: (f64, f64, f64)| (a.0 - b.0).abs() < SAME && (a.1 - b.1).abs() < SAME && (a.2 - b.2).abs() < SAME;
        let up = |v: (f64, f64, f64)| Upright { base: v.0, top: v.1, ceiling: v.2 };
        let own: Vec<(usize, &Wall)> = path.walls.iter().filter_map(|i| Some((*i, self.walls.get(*i)?))).collect();
        let ends = |w: &Wall| (w.solid[0].min(w.solid[1]), w.solid[0].max(w.solid[1]));
        let ([(i, w)], true) = (own.as_slice(), path.verts.len() == 2) else {
            // Mitred and round walls are of one height: down to the lowest, up to the lowest over it.
            let all = own.iter().map(|(i, w)| {
                let (lo, hi) = ends(w);
                self.upright(level, *i, w, (lo + hi) / 2.0, rim)
            });
            let v = all.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.min(b.2))).unwrap_or((0.0, self.clear(level), self.clear(level)));
            return vec![(path.clone(), up(v))];
        };
        let (lo, hi) = ends(w);
        let n = (((hi - lo) / LOOK).ceil() as usize).clamp(2, MAX_LOOKS);
        let _ = work.take(n as u64 * 200);
        // (Not at the very ends, where the wall across is.)
        let edge = (0.02f64).min((hi - lo) / 10.0);
        let place = |k: usize| lo + edge + (hi - lo - 2.0 * edge) * k as f64 / n as f64;
        let at = |s: f64| self.upright(level, *i, w, s, rim);
        let mut parts: Vec<(f64, f64, (f64, f64, f64))> = Vec::new();
        let mut from = lo;
        let mut now = at(place(0));
        for k in 1..=n {
            let v = at(place(k));
            if same(v, now) {
                continue;
            }
            // Where exactly it changes.
            let (mut a, mut b) = (place(k - 1), place(k));
            for _ in 0..40 {
                let m = (a + b) / 2.0;
                if same(at(m), now) { a = m } else { b = m }
            }
            let cut = ((a + b) / 2.0 * 1e6).round() / 1e6;
            parts.push((from, cut, now));
            (from, now) = (cut, v);
        }
        parts.push((from, hi, now));
        // Ends of walls across are not pieces of their own.
        let mut k = 0;
        while parts.len() > 1 && k < parts.len() {
            let short = parts.get(k).is_some_and(|p| p.1 - p.0 < w.t.max(0.08));
            if !short {
                k += 1;
                continue;
            }
            let gone = parts.remove(k);
            if let Some(p) = k.checked_sub(1).and_then(|k| parts.get_mut(k)) {
                p.1 = gone.1;
            } else if let Some(p) = parts.first_mut() {
                p.0 = gone.0;
            }
        }
        parts.dedup_by(|b, a| {
            let one = same(a.2, b.2);
            if one {
                a.1 = b.1;
            }
            one
        });
        // A doorway is never cut in two.
        for k in 1..parts.len() {
            let cut = parts.get(k).map_or(0.0, |p| p.0);
            if let Some(o) = w.opens.iter().find(|o| o.s0.min(o.s1) < cut && o.s0.max(o.s1) > cut) {
                let to = if cut - o.s0.min(o.s1) < o.s0.max(o.s1) - cut { o.s0.min(o.s1) } else { o.s0.max(o.s1) };
                if let Some(p) = parts.get_mut(k) {
                    p.0 = to;
                }
                if let Some(p) = k.checked_sub(1).and_then(|k| parts.get_mut(k)) {
                    p.1 = to;
                }
            }
        }
        let ranges: Vec<(f64, f64)> = parts.iter().map(|p| (p.0, p.1)).collect();
        let v: Vec<(f64, f64, f64)> = parts.iter().map(|p| p.2).collect();
        rims::divide(path, w, &ranges).into_iter().filter_map(|(k, q)| Some((q, up(*v.get(k)?)))).collect()
    }

    /// Heights an opening counts from: its sill, and its head.
    pub fn sills(&self, on: &OnPath, passage: bool) -> (f64, f64) {
        let Some((w, o)) = self.walls.get(on.wall).and_then(|w| Some((w, w.opens.get(on.open)?))) else { return (0.0, 0.0) };
        let _ = w;
        let (l, r) = self.rooms.beside(on.wall, (o.s0 + o.s1) / 2.0);
        let own: Vec<f64> = [l, r].iter().flatten().map(|r| self.lift(*r)).collect();
        let high = own.iter().copied().reduce(f64::max).unwrap_or(0.0);
        let low = own.iter().copied().reduce(f64::min).unwrap_or(0.0);
        // A door closes at the top of the steps; a passage is open from the lower floor.
        (if passage { low } else { high }, high)
    }

    /// Thickness of the wall an edge of a room's axis outline runs along.
    fn thick(&self, room: usize, a: Vec2, b: Vec2) -> f64 {
        let m = a.mid(b);
        let on = |w: &&Wall| {
            let s = w.c.param(m);
            w.c.side(m).abs() < 0.04 && s > w.lo.min(w.axis[0]) - 0.05 && s < w.hi.max(w.axis[1]) + 0.05
        };
        self.rooms.walls_of(room).into_iter().filter_map(|i| self.walls.get(i)).find(on).map_or(0.0, |w| w.t)
    }

    /// What is on the other side of an edge of an outline along axes, anticlockwise.
    fn across(&self, plan: usize, a: Vec2, b: Vec2) -> Option<usize> {
        let out = a.mid(b) - (b - a).normalized().perp() * 0.02;
        self.rooms_of(plan).find(|r| self.rooms.faces.get(*r).is_some_and(|f| point_in_polygon(&f.axis, out)))
    }

    /// How far each edge of a floor along the axes stands back so that it does not go under the
    /// door of an outer wall or of a step.
    pub fn finish(&self, room: usize) -> Option<Vec<Vec2>> {
        let f = self.rooms.faces.get(room)?;
        let plan = self.of_room.get(room).copied().flatten()?;
        let axis = turned(&f.axis);
        let by: Vec<f64> = poly::edges(&axis)
            .map(|(a, b)| match self.across(plan, a, b) {
                Some(r) if (self.lift(r) - self.lift(room)).abs() < SAME => 0.0,
                _ => self.thick(room, a, b) / 2.0,
            })
            .collect();
        rims::inset(&axis, &by)
    }

    /// The slabs of joint `j`: a floor for each group of rooms of one level, and what covers the
    /// rest of the storey below.
    pub fn pieces(&self, j: usize) -> Vec<Piece> {
        let roof = j == self.b.levels.len();
        let Some(level) = (if roof { j.checked_sub(1) } else { Some(j) }) else { return Vec::new() };
        let Some(plan) = self.plan(level) else { return Vec::new() };
        let mut left: Vec<usize> = self.rooms_of(plan).collect();
        let mut out = Vec::new();
        while let Some(first) = left.pop() {
            let lift = self.lift(first);
            let mut group = vec![first];
            let mut k = 0;
            while let Some(r) = group.get(k).copied() {
                k += 1;
                let Some(f) = self.rooms.faces.get(r) else { continue };
                for (a, b) in poly::edges(&turned(&f.axis)) {
                    if let Some(n) = self.across(plan, a, b).filter(|n| (self.lift(*n) - lift).abs() < SAME)
                        && let Some(at) = left.iter().position(|x| *x == n)
                    {
                        group.push(left.swap_remove(at));
                    }
                }
            }
            let rings: Vec<Vec<Vec2>> = group.iter().filter_map(|r| self.rooms.faces.get(*r)).map(|f| closed(&f.axis)).collect();
            let sets = match (group.len(), region::outline(&rings, 1e-4, 0.0)) {
                (2.., Some(o)) => vec![(o, group)],
                _ => group.into_iter().filter_map(|r| Some((turned(&self.rooms.faces.get(r)?.axis), vec![r]))).collect(),
            };
            for (outline, rooms) in sets {
                let mut open = Vec::new();
                let mut by = Vec::new();
                for (a, b) in poly::edges(&outline) {
                    let t = rooms.iter().map(|r| self.thick(*r, a, b)).fold(0.0, f64::max);
                    by.push(match self.across(plan, a, b).filter(|r| !rooms.contains(r)).map(|r| self.lift(r)) {
                        // The wall of a step stands on the lower floor.
                        Some(l) if l > lift + SAME && !roof => -t / 2.0,
                        Some(l) if l > lift + SAME => t / 2.0,
                        Some(l) if l > lift - SAME => 0.0,
                        _ => {
                            open.push((a, b, t));
                            t / 2.0
                        }
                    });
                }
                if let Some(outline) = rims::shift(&outline, &by) {
                    out.push(Piece { outline, lift, open });
                }
            }
        }
        if let (false, Some(below)) = (roof, level.checked_sub(1)) {
            let to = self.moved(below) - self.moved(level);
            let lower: Vec<Vec<Vec2>> = self.outlines(below).iter().map(|o| o.iter().map(|p| *p + to).collect()).collect();
            out.extend(rest(&lower, &self.outlines(level)).into_iter().map(|outline| Piece { outline, lift: 0.0, open: Vec::new() }));
        }
        out
    }

    /// Height of the ceiling of a room of `level` over the storey's floor.
    pub fn ceiling(&self, level: usize, room: usize) -> f64 {
        let clear = self.clear(level);
        let next = level + 1;
        let Some(f) = self.rooms.faces.get(room) else { return clear };
        if !self.stepped(next) {
            return clear;
        }
        if next >= self.b.levels.len() {
            return self.lift(room) + clear;
        }
        let by = self.moved(level);
        let mut low = f64::INFINITY;
        // The middle of what is over it, and its own corners.
        let c = f.clear.iter().map(|p| p.lerp(f.at, 0.02)).chain([f.at]);
        for p in c {
            low = low.min(self.floor_at(next, p + by).unwrap_or(0.0));
        }
        let back = by - self.moved(next);
        for r in self.plan(next).into_iter().flat_map(|p| self.rooms_of(p)) {
            if self.rooms.faces.get(r).is_some_and(|g| point_in_polygon(&f.clear, g.at - back)) {
                low = low.min(self.lift(r));
            }
        }
        if low.is_finite() { low + clear } else { clear }
    }

    /// How a stair of `level` climbs: where from over the storey's floor, how high, and whether it
    /// stays inside the storey. `foot` and `head` lie just before its first and behind its last
    /// step.
    pub fn climb(&self, level: usize, foot: Vec2, head: Vec2, risers: usize, sure: bool) -> (f64, f64, bool) {
        let rise = self.b.level(level).map_or(2.95, |l| l.rise);
        if !self.stepped(level) && !self.stepped(level + 1) {
            return (0.0, rise, false);
        }
        let by = self.moved(level);
        let here = |p: Vec2| self.room_at(level, p + by).map(|r| self.lift(r));
        let (a, b) = (here(foot).unwrap_or(0.0), here(head));
        let over = self.floor_at(level + 1, head + by).unwrap_or(0.0);
        let full = rise + over - a;
        let steps = risers.max(1) as f64;
        // How far a step is from an ordinary one.
        let odd = |h: f64| (h.abs().max(1e-3) / steps / 0.175).ln().abs();
        match b.map(|b| b - a) {
            // (One that is known to go up does not end lower.)
            Some(d) if (d > 0.05 || d < -0.05 && !sure) && odd(d) < odd(full) => (a, d, true),
            _ => (a, full, false),
        }
    }
}

/// Anticlockwise.
fn turned(p: &[Vec2]) -> Vec<Vec2> {
    let mut p = p.to_vec();
    if bidcad_geom::shoelace(&p) < 0.0 {
        p.reverse();
    }
    p
}

fn closed(p: &[Vec2]) -> Vec<Vec2> {
    p.iter().chain(p.first()).copied().collect()
}

/// Whether `q` lies in `p`, up to a hand's breadth.
fn holds(p: &[Vec2], q: &[Vec2]) -> bool {
    q.iter().all(|v| point_in_polygon(p, *v) || poly::closest(p, *v).is_some_and(|c| c.dist(*v) < TOUCH))
}

/// Outlines that overlap or touch as one, the largest first. An outline inside another one is
/// part of it.
pub(super) fn joined(mut list: Vec<Vec<Vec2>>) -> Vec<Vec<Vec2>> {
    list.retain(|p| p.len() > 2);
    list.sort_by(|a, b| poly::area(b).total_cmp(&poly::area(a)));
    list.truncate(200);
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    for p in list {
        let mut p = p;
        loop {
            if out.iter().any(|q| holds(q, &p)) {
                break;
            }
            let near = |q: &Vec<Vec2>| Bounds2::from_points(q.iter().copied()).expand(TOUCH).intersects(&Bounds2::from_points(p.iter().copied()));
            let one = out.iter().enumerate().filter(|(_, q)| near(q)).find_map(|(i, q)| {
                let o = region::outline(&[closed(q), closed(&p)], 1e-3, 0.0)?;
                // (Two that only meet in a point stay two.)
                (poly::area(&o) < poly::area(q) + poly::area(&p) + 1e-6).then_some((i, o))
            });
            match one {
                Some((i, o)) => {
                    out.remove(i);
                    p = o;
                }
                None => {
                    out.push(p);
                    break;
                }
            }
        }
    }
    out
}

/// A plate and its holes, without what is open over it: openings that lie inside are holes, and
/// what crosses its edge is taken off it.
pub(super) fn opened(outer: &[Vec2], open: &[Vec<Vec2>]) -> Vec<(Vec<Vec2>, Vec<Vec<Vec2>>)> {
    let inside = |h: &Vec<Vec2>, q: &[Vec2]| h.iter().all(|p| point_in_polygon(q, *p) && poly::closest(q, *p).is_none_or(|c| c.dist(*p) > 0.01));
    let (whole, cut): (Vec<&Vec<Vec2>>, Vec<&Vec<Vec2>>) = open.iter().partition(|h| inside(h, outer));
    // One that only touches the edge takes nothing.
    let cut: Vec<Vec<Vec2>> = cut
        .into_iter()
        .filter(|h| Bounds2::from_points(h.iter().copied()).intersects(&Bounds2::from_points(outer.iter().copied())))
        .filter(|h| {
            rims::inset(h, &vec![0.03; h.len()]).is_some_and(|h| {
                h.iter().any(|p| point_in_polygon(outer, *p)) || outer.iter().any(|p| point_in_polygon(&h, *p)) || crosses(&h, outer)
            })
        })
        .cloned()
        .collect();
    let parts = if cut.is_empty() { vec![outer.to_vec()] } else { rest(&[outer.to_vec()], &cut) };
    parts.into_iter().map(|p| (whole.iter().filter(|h| inside(h, &p)).map(|h| (*h).clone()).collect(), p)).map(|(h, p)| (p, h)).collect()
}

fn crosses(a: &[Vec2], b: &[Vec2]) -> bool {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).cross(r - p) > 0.0;
    poly::edges(a).any(|(p, q)| poly::edges(b).any(|(r, s)| side(p, q, r) != side(p, q, s) && side(r, s, p) != side(r, s, q)))
}

/// The parts of the outlines `of` that none of `without` covers, exactly.
fn rest(of: &[Vec<Vec2>], without: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    for o in of {
        let mut lines = vec![closed(o)];
        lines.extend(without.iter().map(|w| closed(w)));
        let b = Bounds2::from_points(o.iter().copied());
        let step = (b.width().max(b.height()) / 80.0).max(0.2);
        let (nx, ny) = ((b.width() / step).ceil() as usize, (b.height() / step).ceil() as usize);
        for i in 0..nx.min(100) {
            for j in 0..ny.min(100) {
                let p = b.min + Vec2::new((i as f64 + 0.5) * step, (j as f64 + 0.5) * step);
                let free = point_in_polygon(o, p) && !without.iter().any(|w| point_in_polygon(w, p)) && !out.iter().any(|q| point_in_polygon(q, p));
                if free
                    && out.len() < 60
                    && let Some(l) = region::enclosing_loop(&lines, p, 1e-3).filter(|l| poly::area(l) > 0.05)
                {
                    out.push(l);
                }
            }
        }
    }
    out
}

/// Positions of the rooms by plan.
pub(super) fn owners(plans: &[Plan], rooms: &Rooms) -> Vec<Option<usize>> {
    rooms.faces.iter().map(|f| super::layout::plan_near(plans, &f.clear)).collect()
}

/// What is left open over each storey, in the coordinates of the building; `None`: in the floor of
/// the lowest one.
pub(super) type Holes = BTreeMap<Option<usize>, Vec<Vec<Vec2>>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(x: f64, y: f64, w: f64, h: f64) -> Vec<Vec2> {
        vec![Vec2::new(x, y), Vec2::new(x + w, y), Vec2::new(x + w, y + h), Vec2::new(x, y + h)]
    }

    #[test]
    fn floors_that_overlap_are_one() {
        let one = joined(vec![boxed(0.0, 0.0, 10.0, 8.0), boxed(6.0, 2.0, 10.0, 4.0), boxed(1.0, 1.0, 2.0, 2.0), boxed(40.0, 0.0, 3.0, 3.0)]);
        assert_eq!(one.len(), 2);
        assert!((poly::area(&one[0]) - (80.0 + 24.0)).abs() < 1e-9, "{one:?}");
        assert!((poly::area(&one[1]) - 9.0).abs() < 1e-9);
        // The same outline twice, nearly.
        assert_eq!(joined(vec![boxed(0.0, 0.0, 10.0, 8.0), boxed(0.02, 0.0, 10.0, 8.0)]).len(), 1);
        assert!(joined(vec![vec![], vec![Vec2::ZERO], vec![Vec2::new(f64::NAN, 0.0); 3]]).len() < 2);
    }

    #[test]
    fn what_is_left_uncovered_is_exact() {
        let r = rest(&[boxed(0.0, 0.0, 10.0, 8.0)], &[boxed(0.0, 0.0, 6.0, 8.0)]);
        assert_eq!(r.len(), 1);
        assert!((poly::area(&r[0]) - 32.0).abs() < 1e-9);
        assert!(rest(&[boxed(0.0, 0.0, 6.0, 8.0)], &[boxed(-1.0, -1.0, 10.0, 10.0)]).is_empty());
    }
}
