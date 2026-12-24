//! Ways of a path to the simplest shape that they are: circles, arcs, polylines, and splines for the rest.

use std::f64::consts::{PI, TAU};

use bidcad_geom::{Vec2, arc_to_bulge};

use crate::ink::{Seg, Way};
use crate::plan::{Corner, Ring, Shape};

/// Points: how far a shape may be from what it stands for.
const CLOSE: f64 = 0.03;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Line(Vec2, Vec2),
    /// From, to, center, radius, signed angle (counterclockwise is positive).
    Arc(Vec2, Vec2, Vec2, f64, f64),
    Curve(Vec2, Vec2, Vec2, Vec2),
}

impl Piece {
    fn from(&self) -> Vec2 {
        match self {
            Piece::Line(a, _) | Piece::Arc(a, ..) | Piece::Curve(a, ..) => *a,
        }
    }
    fn to(&self) -> Vec2 {
        match self {
            Piece::Line(_, b) | Piece::Arc(_, b, ..) | Piece::Curve(_, _, _, b) => *b,
        }
    }
}

pub(crate) fn on_curve(a: Vec2, c: Vec2, d: Vec2, b: Vec2, t: f64) -> Vec2 {
    let u = 1.0 - t;
    a * (u * u * u) + c * (3.0 * u * u * t) + d * (3.0 * u * t * t) + b * (t * t * t)
}

/// What a curve is when it is no free one.
fn simple(a: Vec2, c: Vec2, d: Vec2, b: Vec2) -> Piece {
    let curve = Piece::Curve(a, c, d, b);
    let chord = b - a;
    let long = chord.len();
    let off = |p: Vec2| if long > 1e-9 { ((p - a).cross(chord) / long).abs() } else { p.dist(a) };
    if off(c) < CLOSE / 4.0 && off(d) < CLOSE / 4.0 {
        return Piece::Line(a, b);
    }
    // Both ends look across their direction to the center.
    let (u, w) = ((c - a).perp(), (b - d).perp());
    let cross = u.cross(w);
    let center = if cross.abs() > 1e-9 * u.len().max(1e-9) * w.len().max(1e-9) {
        a + u * (chord.cross(w) / cross)
    } else {
        // Half a turn, or something else.
        a.mid(b)
    };
    let r = center.dist(a);
    let near = |t: f64| (on_curve(a, c, d, b, t).dist(center) - r).abs() < CLOSE.min(0.004 * r).max(1e-3);
    if !(r.is_finite() && (1e-3..1e6).contains(&r)) || !(near(0.2) && near(0.5) && near(0.8) && near(1.0)) {
        return curve;
    }
    let turn = |p: Vec2, q: Vec2| (p - center).cross(q - center).atan2((p - center).dot(q - center));
    let mid = on_curve(a, c, d, b, 0.5);
    Piece::Arc(a, b, center, r, turn(a, mid) + turn(mid, b))
}

fn pieces(way: &Way) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(way.segs.len());
    for s in &way.segs {
        let p = match s {
            Seg::Line(a, b) => Piece::Line(*a, *b),
            Seg::Curve(a, c, d, b) => simple(*a, *c, *d, *b),
        };
        let still = p.from().dist(p.to()) < 1e-4;
        if still && !matches!(p, Piece::Arc(..)) && !matches!(p, Piece::Curve(a, c, d, _) if c.dist(a).max(d.dist(a)) > CLOSE) {
            continue;
        }
        match (out.last_mut(), p) {
            // The same arc goes on.
            (Some(Piece::Arc(_, end, c, r, sweep)), Piece::Arc(_, b, c2, r2, s2))
                if c.dist(c2) < CLOSE.max(0.004 * r2)
                    && (*r - r2).abs() < CLOSE.max(0.004 * r2)
                    && *sweep * s2 > 0.0
                    && (*sweep + s2).abs() < TAU + 0.01 =>
            {
                // The longer one knows the center better.
                if s2.abs() > sweep.abs() {
                    (*c, *r) = (c2, r2);
                }
                *sweep += s2;
                *end = b;
            }
            _ => out.push(p),
        }
    }
    rounded(&out)
}

/// Many short lines that go around a center are an arc.
fn rounded(p: &[Piece]) -> Vec<Piece> {
    const LEAST: usize = 8;
    if p.len() < LEAST {
        return p.to_vec();
    }
    let line = |i: usize| match p.get(i) {
        Some(Piece::Line(a, b)) => Some((*a, *b)),
        _ => None,
    };
    let bend = |i: usize| {
        let ((a, b), (c, d)) = (line(i)?, line(i + 1)?);
        let (u, w) = (b - a, d - c);
        Some(u.cross(w).atan2(u.dot(w)))
    };
    let mut out = Vec::with_capacity(p.len());
    let mut i = 0;
    while let Some(at) = p.get(i) {
        let mut n = 1;
        if let Some(first) = bend(i + 1).filter(|b| (0.004..0.44).contains(&b.abs())) {
            // The second and the third set the pace; the first can be shorter.
            while bend(i + n - 1).is_some_and(|b| b * first > 0.0 && b.abs() < 1.6 * first.abs() && b.abs() > 0.3 * first.abs()) {
                n += 1;
            }
        }
        let made = (n >= LEAST).then(|| around(p.get(i..i + n).unwrap_or_default())).flatten();
        match made {
            Some(arc) => {
                out.push(arc);
                i += n;
            }
            None => {
                out.push(*at);
                i += 1;
            }
        }
    }
    out
}

fn around(run: &[Piece]) -> Option<Piece> {
    let (a, b) = (run.first()?.from(), run.last()?.to());
    let third = run.get(run.len() / 3)?.from();
    let two = run.get(2 * run.len() / 3)?.from();
    let c = bidcad_geom::Circle::from_3_points(if a.dist(b) < 1e-6 { run.get(1)?.from() } else { a }, third, two)?;
    let (center, r) = (c.center, c.radius);
    if !(0.05..1e5).contains(&r) || run.iter().any(|p| (p.to().dist(center) - r).abs() > CLOSE) {
        return None;
    }
    // The chords must be short enough to have meant a round thing.
    let sagitta = |p: &Piece| r - center.dist(p.from().mid(p.to()));
    if run.iter().any(|p| sagitta(p) > (0.04 * r).max(CLOSE)) {
        return None;
    }
    let sweep: f64 = run.iter().map(|p| (p.from() - center).cross(p.to() - center).atan2((p.from() - center).dot(p.to() - center))).sum();
    (sweep.abs() <= TAU + 0.01).then_some(Piece::Arc(a, b, center, r, sweep))
}

/// The corners of `run`, which has no free curves.
fn corners(run: &[Piece], closed: bool) -> Vec<Corner> {
    let mut out: Vec<Corner> = Vec::with_capacity(run.len() + 1);
    for p in run {
        match p {
            // A whole turn has no chord: two halves.
            Piece::Arc(a, _, c, _, sweep) if sweep.abs() > PI * 1.5 => {
                out.push(Corner(*a, arc_to_bulge(sweep / 2.0)));
                out.push(Corner(*c + (*a - *c).rotate(sweep / 2.0), arc_to_bulge(sweep / 2.0)));
            }
            Piece::Arc(a, _, _, _, sweep) => out.push(Corner(*a, arc_to_bulge(*sweep))),
            p => out.push(Corner(p.from(), 0.0)),
        }
    }
    if let (false, Some(last)) = (closed, run.last()) {
        out.push(Corner(last.to(), 0.0));
    }
    straighten(out, closed)
}

/// Drops corners that are none: the way goes straight on.
pub(crate) fn straighten(c: Vec<Corner>, closed: bool) -> Vec<Corner> {
    if c.len() < 3 {
        return c;
    }
    let mut out: Vec<Corner> = Vec::with_capacity(c.len());
    let idle = |a: &Corner, b: &Corner, d: &Corner| {
        let (u, w) = (b.0 - a.0, d.0 - b.0);
        a.1 == 0.0 && b.1 == 0.0 && u.dot(w) > 0.0 && u.cross(w).abs() < 1e-3 * u.len().max(w.len()).min(1.0) * u.len().min(w.len())
    };
    for (i, k) in c.iter().enumerate() {
        if let (Some(a), Some(d)) = (out.last(), c.get(i + 1).or(c.first().filter(|_| closed)))
            && idle(a, k, d)
        {
            continue;
        }
        out.push(*k);
    }
    if closed
        && let [first, second, .., last] = out.as_slice()
        && idle(last, first, second)
    {
        out.remove(0);
    }
    out
}

fn single(run: &[Piece], closed: bool) -> Option<Shape> {
    Some(match run {
        [] => return None,
        [Piece::Line(a, b)] => Shape::Line(*a, *b),
        [Piece::Arc(.., c, r, sweep)] if sweep.abs() > TAU - 0.02 => Shape::Circle(*c, *r),
        [Piece::Arc(a, b, c, r, sweep)] if !closed || a.dist(*b) < CLOSE => {
            let (from, to) = ((*a - *c).angle(), (*b - *c).angle());
            if *sweep > 0.0 { Shape::Arc(*c, *r, from, to) } else { Shape::Arc(*c, *r, to, from) }
        }
        run => Shape::Poly { corners: corners(run, closed), closed },
    })
}

/// The shapes that a stroked way is.
pub(crate) fn stroked(way: &Way) -> Vec<Shape> {
    let p = pieces(way);
    let (Some(first), Some(last)) = (p.first(), p.last()) else { return Vec::new() };
    let closed = p.len() > 1 && first.from().dist(last.to()) < 1e-3;
    if !p.iter().any(|p| matches!(p, Piece::Curve(..))) {
        // Forth and back on itself is a line.
        if let [Piece::Line(a, b), Piece::Line(..)] = p.as_slice()
            && closed
        {
            return vec![Shape::Line(*a, *b)];
        }
        return single(&p, closed).into_iter().collect();
    }
    let mut out = Vec::new();
    let mut run: Vec<Piece> = Vec::new();
    let mut chain: Vec<Vec2> = Vec::new();
    for q in &p {
        if let Piece::Curve(a, c, d, b) = q {
            out.extend(single(&std::mem::take(&mut run), false));
            if chain.is_empty() {
                chain.push(*a);
            }
            chain.extend([*c, *d, *b]);
        } else {
            if !chain.is_empty() {
                out.push(Shape::Curve(std::mem::take(&mut chain)));
            }
            run.push(*q);
        }
    }
    out.extend(single(&run, false));
    if !chain.is_empty() {
        out.push(Shape::Curve(chain));
    }
    out
}

/// The edge of a filled way; `None` when there is nothing inside.
pub(crate) fn ring(way: &Way) -> Option<Ring> {
    let mut flat: Vec<Piece> = Vec::new();
    for p in pieces(way) {
        let Piece::Curve(a, c, d, b) = p else {
            flat.push(p);
            continue;
        };
        let bend = (c - a).len() + (d - c).len() + (b - d).len();
        let n = ((bend / 2.0).sqrt() * 4.0).ceil().clamp(4.0, 32.0) as usize;
        let mut from = a;
        for i in 1..=n {
            let to = on_curve(a, c, d, b, i as f64 / n as f64);
            flat.push(Piece::Line(from, to));
            from = to;
        }
    }
    if let (Some(first), Some(last)) = (flat.first().map(Piece::from), flat.last().map(Piece::to))
        && first.dist(last) > 1e-6
    {
        flat.push(Piece::Line(last, first));
    }
    let c = corners(&flat, true);
    (c.len() >= 3 || (c.len() == 2 && c.iter().any(|c| c.1 != 0.0))).then_some(c)
}

/// A long thin rectangle: its middle line and its thickness.
pub(crate) fn thin(r: &Ring) -> Option<(Vec2, Vec2, f64)> {
    let [a, b, c, d] = r.as_slice() else { return None };
    if [a, b, c, d].iter().any(|c| c.1 != 0.0) {
        return None;
    }
    let (a, b, c, d) = (a.0, b.0, c.0, d.0);
    let (e, f) = (b - a, d - a);
    let square = e.dot(f).abs() < 0.03 * e.len() * f.len() && (c - b).dist(f) < 0.02 * (e.len() + f.len());
    if !square {
        return None;
    }
    let (from, to, wide) = if e.len() > f.len() { (a.mid(d), b.mid(c), f.len()) } else { (a.mid(b), d.mid(c), e.len()) };
    Some((from, to, wide))
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: f64 = 0.552_284_749_830_793_6;

    fn round(c: Vec2, r: f64) -> Way {
        let at = |i: i32| Vec2::from_angle(f64::from(i) * PI / 2.0) * r;
        let seg = |i: i32| Seg::Curve(c + at(i), c + at(i) + at(i + 1) * K, c + at(i + 1) + at(i) * K, c + at(i + 1));
        Way { segs: (0..4).map(seg).collect(), closed: true }
    }
    fn lines(p: &[(f64, f64)], closed: bool) -> Way {
        let v: Vec<Vec2> = p.iter().map(|p| Vec2::new(p.0, p.1)).collect();
        let next = v.iter().skip(1).chain(v.first().filter(|_| closed));
        Way { segs: v.iter().zip(next).map(|(a, b)| Seg::Line(*a, *b)).collect(), closed }
    }

    #[test]
    fn four_curves_are_a_circle_and_one_an_arc() {
        let c = Vec2::new(100.0, 50.0);
        let w = round(c, 20.0);
        let [Shape::Circle(center, r)] = stroked(&w)[..] else { panic!("{:?}", stroked(&w)) };
        assert!(center.near(c, 0.01) && (r - 20.0).abs() < 0.01);
        let quarter = Way { segs: w.segs.iter().take(1).copied().collect(), closed: false };
        let [Shape::Arc(center, r, a, b)] = stroked(&quarter)[..] else { panic!("{:?}", stroked(&quarter)) };
        assert!(center.near(c, 0.01) && (r - 20.0).abs() < 0.01 && a.abs() < 1e-3 && (b - PI / 2.0).abs() < 1e-3);
        // Drawn the other way around it is the same arc.
        let back = Way {
            segs: quarter.segs.iter().map(|s| if let Seg::Curve(a, c, d, b) = s { Seg::Curve(*b, *d, *c, *a) } else { *s }).collect(),
            closed: false,
        };
        let [Shape::Arc(_, _, a, b)] = stroked(&back)[..] else { panic!("{:?}", stroked(&back)) };
        assert!(a.abs() < 1e-3 && (b - PI / 2.0).abs() < 1e-3);
    }

    #[test]
    fn rectangles_stay_closed_and_corners_that_are_none_go() {
        let [Shape::Poly { corners, closed: true }] = &stroked(&lines(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0), (10.0, 4.0), (0.0, 4.0)], true))[..]
        else {
            panic!()
        };
        assert_eq!(corners.len(), 4);
        let [Shape::Line(a, b)] = stroked(&lines(&[(0.0, 0.0), (5.0, 1.0)], false))[..] else { panic!() };
        assert_eq!((a, b), (Vec2::ZERO, Vec2::new(5.0, 1.0)));
        assert!(stroked(&lines(&[(1.0, 1.0), (1.0, 1.0)], false)).is_empty());
    }

    #[test]
    fn a_circle_of_many_short_lines_is_a_circle_and_an_octagon_is_not() {
        let many =
            |n: usize| lines(&(0..n).map(|i| (i as f64 * TAU / n as f64).sin_cos()).map(|(s, c)| (30.0 * c, 30.0 * s)).collect::<Vec<_>>(), true);
        assert!(matches!(stroked(&many(48))[..], [Shape::Circle(..)]), "{:?}", stroked(&many(48)));
        assert!(matches!(&stroked(&many(8))[..], [Shape::Poly { corners, closed: true }] if corners.len() == 8));
    }

    #[test]
    fn lines_with_a_round_corner_bulge_and_free_curves_are_splines() {
        let mut w = lines(&[(0.0, 0.0), (10.0, 0.0)], false);
        w.segs.push(Seg::Curve(Vec2::new(10.0, 0.0), Vec2::new(10.0 + 5.0 * K, 0.0), Vec2::new(15.0, 5.0 - 5.0 * K), Vec2::new(15.0, 5.0)));
        let [Shape::Poly { corners, closed: false }] = &stroked(&w)[..] else { panic!("{:?}", stroked(&w)) };
        assert!(corners.len() == 3 && (corners[1].1 - (PI / 8.0).tan()).abs() < 1e-3);
        w.segs.push(Seg::Curve(Vec2::new(15.0, 5.0), Vec2::new(30.0, 5.0), Vec2::new(0.0, 40.0), Vec2::new(40.0, 40.0)));
        assert!(matches!(&stroked(&w)[..], [Shape::Poly { .. }, Shape::Curve(p)] if p.len() == 4));
    }

    #[test]
    fn a_thin_filled_rectangle_has_a_middle_line() {
        let r = ring(&lines(&[(0.0, 0.0), (100.0, 0.0), (100.0, 1.0), (0.0, 1.0)], true)).unwrap();
        let (a, b, w) = thin(&r).unwrap();
        assert!(a.near(Vec2::new(0.0, 0.5), 1e-9) && b.near(Vec2::new(100.0, 0.5), 1e-9) && (w - 1.0).abs() < 1e-9);
    }
}
