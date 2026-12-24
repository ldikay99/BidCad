//! Steps of somebody who walks by hand: along walls instead of through them, and the way to a
//! place that was pointed at.

use std::collections::BinaryHeap;

use bidcad_geom::{Vec2, Vec3};

use super::{CLIMB, NONE, Nav, Next, Place, SIDES, weight};

/// Room somebody keeps from what is in the way, metres from the middle of the body.
const BODY: f64 = 0.25;
/// Room there must be: a narrow door is taken with the shoulders in.
const TIGHT: f64 = 0.14;
/// Distance between two looks at the floor, metres.
const TREAD: f64 = 0.05;
/// Most of them in one go.
const MAX_TREADS: usize = 400;
/// Room wanted at the end of a way, metres.
const COMFORT: f64 = 0.35;
/// Somebody who walks against a wall closer to square than the first (the sine of it) stands still, and
/// from the second on slides along it at the full pace of that part of the step.
const SQUARE: (f64, f64) = (0.15, 0.21);
/// The least share of a slide that is made at all: it must come to an end somewhere.
const LEAST: f64 = 0.05;
/// So far to the side a way that goes on is looked for, and so far ahead it must be free, metres.
const BESIDE: [f64; 3] = [0.1, 0.2, 0.3];
const AHEAD: [f64; 4] = [0.0, 0.15, 0.3, 0.45];

/// How much of being moved by `by` is made when the step was `d` and something turned it aside, 0 to 1.
fn share(by: Vec2, d: Vec2) -> f64 {
    let part = (by.dot(d).max(0.0) / d.dot(d)).sqrt();
    let share = ((part - SQUARE.0) / (SQUARE.1 - SQUARE.0)).min(1.0);
    if share >= LEAST { share } else { 0.0 }
}

/// What is left of a step `d` that would lead `by` away, after what is in the way turned it aside.
/// Nobody creeps along a wall they walk against, and nothing ever goes to and fro: a step gets on in
/// its own direction, or there is none.
pub fn worth(by: Vec2, d: Vec2) -> Vec2 {
    by * share(by, d)
}

impl Nav {
    pub fn part(&self, i: u32) -> u32 {
        self.parts.get(i as usize).copied().unwrap_or(0)
    }

    /// The place at `p`, at most `down` metres under it or `up` over it.
    pub fn under(&self, p: Vec3, up: f64, down: f64) -> Option<u32> {
        let c = self.column(p.xy())?;
        let (a, b) = (*self.first.get(c)?, *self.first.get(c + 1)?);
        let off = |i: u32| self.place(i).map_or(f64::INFINITY, |q| p.z - f64::from(q.z));
        (a..b).filter(|i| (-up..=down).contains(&off(*i))).min_by(|i, j| off(*i).abs().total_cmp(&off(*j).abs()))
    }

    fn level(&self, x: i64, y: i64, z: f64) -> Option<&Place> {
        if x < 0 || y < 0 || x >= self.wide as i64 || y >= self.deep as i64 {
            return None;
        }
        let c = y as usize * self.wide + x as usize;
        let (a, b) = (*self.first.get(c)?, *self.first.get(c + 1)?);
        (a..b).filter_map(|i| self.place(i)).find(|q| (f64::from(q.z) - z).abs() <= f64::from(CLIMB) + 0.03)
    }

    /// The room around a point of the floor at height `z`, and the way it grows. Smooth between
    /// the columns; below zero where nobody can stand.
    pub fn room(&self, p: Vec2, z: f64) -> (f64, Vec2) {
        let q = (p - self.lo) * (1.0 / self.cell) - Vec2::new(0.5, 0.5);
        if !q.is_finite() || q.x.abs().max(q.y.abs()) > 1e9 {
            return (-1.0, Vec2::ZERO);
        }
        let (x, y) = (q.x.floor(), q.y.floor());
        let (u, v) = (q.x - x, q.y - y);
        let at = |i: i64, j: i64| self.level(x as i64 + i, y as i64 + j, z).map_or(-0.5 * self.cell, |q| f64::from(q.clear));
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        let along = Vec2::new((b - a) * (1.0 - v) + (d - c) * v, (c - a) * (1.0 - u) + (d - b) * u) * (1.0 / self.cell);
        ((a * (1.0 - u) + b * u) * (1.0 - v) + (c * (1.0 - u) + d * u) * v, along)
    }

    /// Somebody standing at `from` takes a step: what is in the way turns it aside or stops it.
    pub fn slide(&self, from: Vec3, step: Vec2) -> Vec3 {
        let l = step.len();
        if !(from.is_finite() && l.is_finite() && l > 0.0) {
            return from;
        }
        let n = ((l / TREAD).ceil() as usize).clamp(1, MAX_TREADS);
        let (d, part) = (step * (TREAD / l), (l / n as f64 / TREAD).min(1.0));
        if !d.is_finite() {
            return from;
        }
        let mut p = from;
        for _ in 0..n {
            let q = self.tread(p, d, part);
            if q == p {
                break;
            }
            p = q;
        }
        p
    }

    /// `part` of the step `d`, which is `TREAD` long. What becomes of it is always found out for all of it:
    /// if that hung on how long a frame takes, somebody in a corner would never come to rest.
    fn tread(&self, p: Vec3, d: Vec2, part: f64) -> Vec3 {
        let (room, slope) = self.room(p.xy(), p.z);
        // Never closer than allowed, unless it was closer already and gets no closer.
        let least = TIGHT.min(room);
        let stand = |q: Vec2| {
            let c = self.under(q.to3(p.z), f64::from(CLIMB), f64::from(CLIMB))?;
            (self.room(q, p.z).0 >= least - 1e-6).then(|| self.place(c).map(|k| q.to3(f64::from(k.z)))).flatten()
        };
        let mut q = p.xy() + d;
        let mut pushed = 0.0;
        for _ in 0..3 {
            let (c, g) = self.room(q, p.z);
            let steep = g.len();
            if c >= BODY || steep < 0.3 || g.dot(d) >= 0.0 || pushed >= TREAD {
                break;
            }
            // Away from the wall by no more than the step came towards it.
            let back = ((BODY - c) / steep).min(TREAD - pushed);
            q += g * (back / steep);
            pushed += back;
        }
        // Whether the way goes on a little to the side: past the post of a door, or a corner.
        let opens = |by: Vec2| {
            let across = d.perp() * (by.dot(d.perp()).signum() / TREAD);
            let free = |s: f64, on: f64| stand(p.xy() + across * s + d * (on / TREAD)).is_some();
            by.len() > 1e-6 && by.dot(d) > 0.0 && BESIDE.iter().any(|s| AHEAD.iter().all(|on| free(*s, *on)))
        };
        // Turned aside or cut short, and still a place to stand.
        let ends = |by: Vec2| {
            let on = match share(by, d) {
                s if s < 1.0 && opens(by) => by.normalized() * by.len().max(SQUARE.1 * TREAD),
                s => by * s,
            };
            if on == Vec2::ZERO { None } else { stand(p.xy() + on * part) }
        };
        if stand(q).is_some() {
            return ends(q - p.xy()).unwrap_or(p);
        }
        // Along what is in the way.
        let s = slope.len();
        let along = if s > 1e-6 { d - slope * (d.dot(slope) / (s * s)) } else { Vec2::ZERO };
        let tries = [along, Vec2::new(d.x, 0.0), Vec2::new(0.0, d.y)];
        tries.into_iter().find_map(ends).unwrap_or(p)
    }

    /// Exactly `at` when one can stand there comfortably: the column it is in, and the point on its floor,
    /// not more than `high` up or down and in the part `part` when one is given.
    pub fn exact(&self, at: Vec3, high: f64, part: Option<u32>) -> Option<(u32, Vec3)> {
        let i = self.stand(at, high).filter(|i| part.is_none_or(|k| k == self.part(*i)))?;
        let p = at.xy().to3(f64::from(self.place(i)?.z));
        (self.room(p.xy(), p.z).0 >= COMFORT).then_some((i, p))
    }

    /// The nearest place to stand comfortably, not farther from `at` than `reach` in the plan and
    /// `high` up or down, and in the part `part` when one is given.
    pub fn close_to(&self, at: Vec3, reach: f64, high: f64, part: Option<u32>) -> Option<u32> {
        let mut best: Option<(f64, u32)> = None;
        let n = (reach / self.cell).ceil().clamp(0.0, 200.0) as i64;
        let c = self.column(at.xy())?;
        let (x0, y0) = ((c % self.wide) as i64, (c / self.wide) as i64);
        for (dx, dy) in (-n..=n).flat_map(|y| (-n..=n).map(move |x| (x, y))) {
            let far = (dx as f64).hypot(dy as f64) * self.cell;
            let (x, y) = (x0 + dx, y0 + dy);
            if far > reach || x < 0 || y < 0 || x >= self.wide as i64 || y >= self.deep as i64 {
                continue;
            }
            let c = y as usize * self.wide + x as usize;
            let (Some(a), Some(b)) = (self.first.get(c), self.first.get(c + 1)) else { continue };
            for i in *a..*b {
                let Some(p) = self.place(i) else { continue };
                let (room, off) = (f64::from(p.clear), (f64::from(p.z) - at.z).abs());
                if room < TIGHT || off > high || part.is_some_and(|k| k != self.part(i)) {
                    continue;
                }
                let price = far + off * 2.0 + (COMFORT - room).max(0.0) * 3.0;
                if best.is_none_or(|b| price < b.0) {
                    best = Some((price, i));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The best way from a place to the first one `done` says yes to; `guess` never tells more than
    /// the metres that are left.
    pub fn find(&self, from: u32, done: impl Fn(&Place, Vec3) -> bool, guess: impl Fn(Vec3) -> f64) -> Option<Vec<Vec3>> {
        self.place(from)?;
        let mut cost = vec![f32::INFINITY; self.places.len()];
        let mut back = vec![NONE; self.places.len()];
        let mut heap = BinaryHeap::new();
        if let Some(c) = cost.get_mut(from as usize) {
            *c = 0.0;
        }
        heap.push(Next { cost: 0.0, at: from });
        let mut seen = vec![false; self.places.len()];
        while let Some(Next { at, .. }) = heap.pop() {
            let Some(p) = self.place(at) else { continue };
            match seen.get_mut(at as usize) {
                Some(s) if !*s => *s = true,
                _ => continue,
            }
            if done(p, self.middle(p)) {
                let mut out = Vec::new();
                let mut at = at;
                while at != NONE && out.len() <= self.places.len() {
                    out.push(self.point(at)?);
                    at = back.get(at as usize).copied().unwrap_or(NONE);
                }
                out.reverse();
                return Some(out);
            }
            let so_far = cost.get(at as usize).copied().unwrap_or(f32::INFINITY);
            for (x, y, long) in SIDES {
                let n = self.next(p, x, y);
                let Some(q) = self.place(n).filter(|q| f64::from(q.clear) >= TIGHT) else { continue };
                let c = so_far + long * self.cell as f32 * weight(q.clear.min(p.clear)) + (q.z - p.z).abs();
                if let Some(old) = cost.get_mut(n as usize)
                    && c < *old
                {
                    *old = c;
                    if let Some(b) = back.get_mut(n as usize) {
                        *b = at;
                    }
                    heap.push(Next { cost: c + guess(self.middle(q)) as f32, at: n });
                }
            }
        }
        None
    }

    /// Whether one can walk in a straight line, with as much room as `keep` where there is that much.
    fn straight(&self, a: Vec3, b: Vec3, keep: f64) -> bool {
        let n = (((b - a).xy().len() / TREAD).ceil() as usize).clamp(1, 4000);
        let mut z = a.z;
        for i in 0..=n {
            let p = a.xy() + (b - a).xy() * (i as f64 / n as f64);
            let Some(q) = self.under(p.to3(z), f64::from(CLIMB), f64::from(CLIMB)).and_then(|i| self.place(i)) else { return false };
            z = f64::from(q.z);
            if self.room(p, z).0 < keep {
                return false;
            }
        }
        (z - b.z).abs() < 0.05
    }

    /// A way as a person takes it: straight where it can be, round at corners, a point every tenth
    /// of a metre.
    pub fn eased(&self, way: &[Vec3]) -> Vec<Vec3> {
        let Some(first) = way.first() else { return Vec::new() };
        // Straight stretches as long as they go. Looking twice as far each time keeps this quick.
        let mut line = vec![*first];
        let mut i = 0;
        while i + 1 < way.len() {
            let Some(a) = way.get(i).copied() else { break };
            let (mut good, mut jump) = (i + 1, 2);
            while jump > 1 {
                let j = (good + jump).min(way.len() - 1);
                if j > good && way.get(j).is_some_and(|b| self.straight(a, *b, 0.3)) {
                    good = j;
                    jump *= 2;
                } else {
                    jump /= 2;
                }
            }
            let Some(b) = way.get(good).copied() else { break };
            let n = (((b - a).xy().len() / 0.1).round() as usize).max(1);
            let mut z = a.z;
            for k in 1..=n {
                let p = a.xy() + (b - a).xy() * (k as f64 / n as f64);
                z = self.under(p.to3(z), 0.3, 0.3).and_then(|i| self.place(i)).map_or(z, |q| f64::from(q.z));
                line.push(p.to3(z));
            }
            i = good;
        }
        for _ in 0..40 {
            let old = line.clone();
            for (i, q) in line.iter_mut().enumerate().skip(1) {
                let (Some(a), Some(b)) = (old.get(i - 1), old.get(i + 1)) else { continue };
                let p = q.xy() * 0.5 + (a.xy() + b.xy()) * 0.25;
                if self.room(p, q.z).0 >= BODY.min(self.room(q.xy(), q.z).0) - 1e-6
                    && let Some(k) = self.under(p.to3(q.z), 0.3, 0.3).and_then(|i| self.place(i))
                {
                    *q = p.to3(f64::from(k.z));
                }
            }
        }
        line
    }
}
