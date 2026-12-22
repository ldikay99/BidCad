//! Lines and curves for symbols.

use std::collections::HashMap;
use std::f64::consts::TAU;

use bidcad_geom::{Mat3, Vec2};
use bidcad_mesh::Outline;

use super::{PlanLine, PlanPen, PlanSymbol, TOL};

/// Ends closer than this (metres) belong together.
const JOIN: f64 = 0.001;

impl PlanSymbol {
    pub(super) fn line(&mut self, pen: PlanPen, points: impl Into<Vec<Vec2>>) {
        self.lines.push(PlanLine { points: points.into(), pen });
    }

    pub(super) fn ring(&mut self, pen: PlanPen, points: &[Vec2]) {
        self.line(pen, points.iter().chain(points.first()).copied().collect::<Vec<_>>());
    }

    pub(super) fn rect(&mut self, pen: PlanPen, a: Vec2, b: Vec2) {
        self.ring(pen, &[a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)]);
    }

    pub(super) fn circle(&mut self, pen: PlanPen, c: Vec2, r: f64) {
        let mut p = arc(c, r, 0.0, TAU);
        p.pop();
        self.ring(pen, &p);
    }

    pub(super) fn fill(&mut self, o: &Outline) {
        if let Ok((points, tris)) = o.triangulate() {
            self.fills.extend(tris.iter().flatten().filter_map(|i| points.get(*i as usize)).copied());
        }
    }

    pub(super) fn transform(&mut self, m: &Mat3) {
        self.lines.iter_mut().flat_map(|l| &mut l.points).chain(&mut self.fills).for_each(|p| *p = m.apply(*p));
    }
}

/// Points of an arc from one angle to another.
pub(super) fn arc(c: Vec2, r: f64, from: f64, to: f64) -> Vec<Vec2> {
    let step = 2.0 * (1.0 - TOL / r.max(TOL * 2.0)).acos();
    let n = ((to - from).abs() / step).ceil().clamp(1.0, 720.0) as u32;
    (0..=n).map(|i| Vec2::polar(c, r, from + (to - from) * f64::from(i) / f64::from(n))).collect()
}

/// A path with its corners rounded, as far as they have room.
pub(super) fn rounded(p: &[Vec2], radius: f64) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(p.len());
    for (i, b) in p.iter().enumerate() {
        let (Some(a), Some(c)) = (i.checked_sub(1).and_then(|j| p.get(j)), p.get(i + 1)) else {
            out.push(*b);
            continue;
        };
        let (d, e) = ((*b - *a).normalized(), (*c - *b).normalized());
        let turn = d.cross(e).atan2(d.dot(e));
        let reach = (radius * (turn.abs() / 2.0).tan()).min(a.dist(*b) / 2.0).min(b.dist(*c) / 2.0);
        if turn.abs() < 0.02 || reach.is_nan() || reach < TOL {
            out.push(*b);
            continue;
        }
        let r = reach / (turn.abs() / 2.0).tan();
        let start = *b - d * reach;
        let centre = start + d.perp() * r * turn.signum();
        let from = (start - centre).angle();
        out.extend(arc(centre, r, from, from + turn));
    }
    out
}

/// A path at a distance to the left of another, with mitred corners.
pub(super) fn beside(p: &[Vec2], d: f64, closed: bool) -> Vec<Vec2> {
    let n = p.len();
    let side = |i: usize| -> Option<Vec2> { Some((*p.get((i + 1) % n)? - *p.get(i)?).normalized().perp()) };
    (0..n)
        .filter_map(|i| {
            let at = *p.get(i)?;
            let before = if i > 0 {
                side(i - 1)
            } else if closed {
                side(n - 1)
            } else {
                None
            };
            let after = if i + 1 < n || closed { side(i) } else { None };
            let (a, b) = (before.or(after)?, after.or(before)?);
            let m = a + b;
            // A corner that turns back gets a blunt point.
            Some(at + if m.len2() < 0.2 { a * d } else { m * (2.0 * d / m.len2()) })
        })
        .collect()
}

/// Joins pieces into lines as long as possible, without points in the middle of straight parts.
pub(super) fn chain(pieces: &[(Vec2, Vec2)]) -> Vec<Vec<Vec2>> {
    let cell = |v: f64| (v / (JOIN * 4.0)).floor() as i64;
    let mut ends: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
    for (i, (a, b)) in pieces.iter().enumerate() {
        for p in [a, b] {
            ends.entry((cell(p.x), cell(p.y))).or_default().push(i as u32);
        }
    }
    let mut used = vec![false; pieces.len()];
    let mut take = |tip: Vec2| -> Option<Vec2> {
        for x in cell(tip.x - JOIN)..=cell(tip.x + JOIN) {
            for y in cell(tip.y - JOIN)..=cell(tip.y + JOIN) {
                for i in ends.get(&(x, y)).into_iter().flatten().map(|i| *i as usize) {
                    let (Some((a, b)), Some(u)) = (pieces.get(i), used.get_mut(i)) else { continue };
                    if *u || (a.dist(tip) > JOIN && b.dist(tip) > JOIN) {
                        continue;
                    }
                    *u = true;
                    return Some(if a.dist(tip) < b.dist(tip) { *b } else { *a });
                }
            }
        }
        None
    };
    let mut out = Vec::new();
    for (a, _) in pieces {
        // Each piece is found again from its own start, unless it is part of a line already.
        while let Some(b) = take(*a) {
            let mut line = vec![*a, b];
            let mut tip = b;
            while let Some(next) = take(tip) {
                line.push(next);
                tip = next;
            }
            line.reverse();
            let mut tip = *a;
            while let Some(next) = take(tip) {
                line.push(next);
                tip = next;
            }
            out.push(straightened(line));
        }
    }
    out
}

fn straightened(line: Vec<Vec2>) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(line.len());
    for p in line {
        while let [.., a, b] = out.as_slice()
            && (p - *a).normalized().cross(*b - *a).abs() < TOL * 0.2
            && (*b - *a).dot(p - *b) >= 0.0
        {
            out.pop();
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_become_one_line() {
        let p = |x: f64, y: f64| Vec2::new(x, y);
        let l = chain(&[(p(1.0, 0.0), p(2.0, 0.0)), (p(0.0, 0.0), p(1.0, 0.0)), (p(2.0, 3.0), p(2.0, 0.0)), (p(9.0, 0.0), p(9.0, 1.0))]);
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!(l[0].len(), 3, "{l:?}");
        // A square closes.
        let l = chain(&[(p(0., 0.), p(1., 0.)), (p(1., 0.), p(1., 1.)), (p(1., 1.), p(0., 1.)), (p(0., 1.), p(0., 0.))]);
        assert_eq!((l.len(), l[0].len(), l[0][0]), (1, 5, l[0][4]));
    }

    #[test]
    fn corners_are_rounded_and_followed() {
        let p = [Vec2::ZERO, Vec2::new(2.0, 0.0), Vec2::new(2.0, 2.0)];
        let r = rounded(&p, 0.5);
        assert!(r.iter().skip(1).take(r.len() - 2).all(|q| (q.dist(Vec2::new(1.5, 0.5)) - 0.5).abs() < 1e-9));
        // It leaves the corner in the direction of the next piece, whatever that is.
        for a in [-2.5, -1.0, 0.3, 1.0, 2.5] {
            let r = rounded(&[Vec2::ZERO, Vec2::X * 9.0, Vec2::X * 9.0 + Vec2::from_angle(a) * 9.0], 1.0);
            let [.., p, q, _] = r.as_slice() else { panic!() };
            assert!((*q - *p).normalized().dist(Vec2::from_angle(a)) < 0.05, "{a} {r:?}");
        }
        let l = beside(&p, 0.1, false);
        assert!(l[1].dist(Vec2::new(1.9, 0.1)) < 1e-12 && l[2].dist(Vec2::new(1.9, 2.0)) < 1e-12, "{l:?}");
        assert!(arc(Vec2::ZERO, 0.0, 0.0, 1.0).iter().all(|p| p.is_finite()));
    }
}
