//! Lines that programs cut in pieces become whole again: lines in continuation, lines drawn twice, and dashed lines
//! that came as many short ones.

use bidcad_geom::{BoxTree, Vec2};

/// Points: ends that touch, and how far a piece may be beside the line it belongs to.
const TOUCH: f64 = 0.08;
const BESIDE: f64 = 0.08;
/// Longest dash and longest gap, points.
const DASH: f64 = 40.0;
const GAP: f64 = 16.0;
/// Most comparisons of neighbours for the lines of one look and direction. No plan needs a hundredth of it; what is
/// left then stays in pieces.
const WORK: u64 = 60_000_000;
/// Fewer pieces than this are no dashed line.
const LEAST: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Joined {
    pub a: Vec2,
    pub b: Vec2,
    /// Lengths on and off when it was dashed by hand.
    pub dash: Option<Vec<f64>>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tally {
    pub joined: u32,
    pub repeated: u32,
}

/// A line along x in a frame turned to its direction.
#[derive(Clone, Copy, Debug)]
struct Span {
    from: Vec2,
    to: Vec2,
}

impl Span {
    fn len(&self) -> f64 {
        self.from.dist(self.to)
    }
    /// How far beside this line `p` is.
    fn off(&self, p: Vec2) -> f64 {
        let d = self.to - self.from;
        ((p - self.from).cross(d) / d.len().max(1e-9)).abs()
    }
}

/// Lines of the same look, joined.
pub(crate) fn join(lines: &[(Vec2, Vec2)], tally: &mut Tally) -> Vec<Joined> {
    const TURNS: usize = 180;
    // By direction, each around a whole degree: few lines lie on a border.
    let mut by: Vec<Vec<Span>> = vec![Vec::new(); TURNS];
    let step = std::f64::consts::PI / TURNS as f64;
    let first = -10.5 * step;
    for (a, b) in lines {
        let turn = ((*b - *a).angle() - first).rem_euclid(std::f64::consts::PI);
        let i = ((turn / step) as usize).min(TURNS - 1);
        let mid = first + (i as f64 + 0.5) * step;
        let (p, q) = (a.rotate(-mid), b.rotate(-mid));
        if let Some(l) = by.get_mut(i) {
            l.push(if p.x <= q.x { Span { from: p, to: q } } else { Span { from: q, to: p } });
        }
    }
    let mut out = Vec::with_capacity(lines.len());
    for (i, spans) in by.into_iter().enumerate() {
        if spans.is_empty() {
            continue;
        }
        let mid = first + (i as f64 + 0.5) * step;
        let whole = continuation(spans, tally);
        let (dashed, plain) = dashes(whole, tally);
        let back = |s: &Span| (s.from.rotate(mid), s.to.rotate(mid));
        out.extend(plain.iter().map(back).map(|(a, b)| Joined { a, b, dash: None }));
        out.extend(dashed.into_iter().map(|(s, dash)| {
            let (a, b) = back(&s);
            Joined { a, b, dash: Some(dash) }
        }));
    }
    out
}

fn tree(s: &[Span]) -> BoxTree {
    let item = |(i, s): (usize, &Span)| {
        let y = (s.from.y.min(s.to.y), s.from.y.max(s.to.y));
        ([s.from.x, y.0], [s.to.x, y.1], u32::try_from(i).unwrap_or(u32::MAX))
    };
    BoxTree::bulk_load(s.iter().enumerate().map(item).collect())
}

fn root(of: &mut [u32], mut i: u32) -> u32 {
    while let Some(up) = of.get(i as usize).copied().filter(|u| *u != i) {
        let above = of.get(up as usize).copied().unwrap_or(up);
        if let Some(o) = of.get_mut(i as usize) {
            *o = above;
        }
        i = above;
    }
    i
}

/// Joins what touches or lies on each other.
fn continuation(mut s: Vec<Span>, tally: &mut Tally) -> Vec<Span> {
    // The same line again and again, first: it would be compared with all of its copies. The longest leads.
    let round = |v: f64| (v * 1000.0).round() as i64;
    let place = |s: &Span| [s.from.x, s.from.y, s.to.x, s.to.y].map(round);
    let before = s.len();
    s.sort_by_cached_key(|s| (std::cmp::Reverse(round(s.len())), place(s)));
    s.dedup_by(|a, b| place(a) == place(b));
    tally.repeated += u32::try_from(before - s.len()).unwrap_or(u32::MAX);
    if s.len() < 2 {
        return s;
    }
    let t = tree(&s);
    let mut of: Vec<u32> = (0..u32::try_from(s.len()).unwrap_or(u32::MAX)).collect();
    let mut inside = vec![false; s.len()];
    let mut work = 0;
    for (i, a) in s.iter().enumerate() {
        // What lies in a longer one has no neighbours that this one did not find.
        if inside.get(i).copied().unwrap_or(true) || work > WORK {
            continue;
        }
        let i = i as u32;
        let (lo, hi) = (a.from.y.min(a.to.y) - BESIDE, a.from.y.max(a.to.y) + BESIDE);
        t.for_each_in([a.from.x - TOUCH, lo], [a.to.x + TOUCH, hi], &mut |j| {
            work += 1;
            let Some(b) = s.get(j as usize).filter(|_| j != i) else { return };
            // The longer one says where the line is.
            if b.len() > a.len() || (b.len() == a.len() && j < i) || a.off(b.from) > BESIDE || a.off(b.to) > BESIDE {
                return;
            }
            if b.from.x >= a.from.x
                && b.to.x <= a.to.x
                && let Some(l) = inside.get_mut(j as usize)
            {
                *l = true;
            }
            let (p, q) = (root(&mut of, i), root(&mut of, j));
            if p != q
                && let Some(o) = of.get_mut(p.max(q) as usize)
            {
                *o = p.min(q);
            }
        });
    }
    let mut groups: Vec<(u32, u32)> = (0..of.len() as u32).map(|i| (root(&mut of, i), i)).collect();
    groups.sort_unstable();
    let mut out = Vec::with_capacity(s.len());
    for g in groups.chunk_by(|a, b| a.0 == b.0) {
        let mut all: Vec<Span> = g.iter().filter_map(|(_, i)| s.get(*i as usize)).copied().collect();
        let Some(long) = all.iter().copied().max_by(|a, b| a.len().total_cmp(&b.len())) else { continue };
        if let [one] = all.as_slice() {
            out.push(*one);
            continue;
        }
        // The same line again, or another piece?
        all.sort_by(|a, b| a.from.x.total_cmp(&b.from.x));
        let mut end = f64::NEG_INFINITY;
        for a in &all {
            if a.to.x <= end + TOUCH {
                tally.repeated += 1;
            } else if end.is_finite() {
                tally.joined += 1;
            }
            end = end.max(a.to.x);
        }
        let from = all.iter().map(|s| s.from).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(long.from);
        let to = all.iter().map(|s| s.to).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(long.to);
        out.push(Span { from, to });
    }
    out
}

/// Finds the rows of short lines that are one dashed line. Returns those and the rest.
fn dashes(s: Vec<Span>, tally: &mut Tally) -> (Vec<(Span, Vec<f64>)>, Vec<Span>) {
    let short: Vec<Span> = s.iter().copied().filter(|s| s.len() <= DASH).collect();
    if short.len() < LEAST {
        return (Vec::new(), s);
    }
    let mut plain: Vec<Span> = s.into_iter().filter(|s| s.len() > DASH).collect();
    let t = tree(&short);
    let mut next: Vec<Option<u32>> = vec![None; short.len()];
    let mut held = vec![false; short.len()];
    let mut order: Vec<usize> = (0..short.len()).collect();
    let at = |i: usize| short.get(i).copied().unwrap_or(Span { from: Vec2::ZERO, to: Vec2::ZERO });
    order.sort_by(|a, b| at(*a).from.x.total_cmp(&at(*b).from.x));
    let mut work = 0;
    for i in &order {
        if work > WORK {
            break;
        }
        let a = at(*i);
        let mut best: Option<(f64, u32)> = None;
        t.for_each_in([a.to.x, a.to.y - 0.35], [a.to.x + GAP, a.to.y + 0.35], &mut |j| {
            work += 1;
            let b = at(j as usize);
            let gap = b.from.x - a.to.x;
            // A dot has no direction: the longer of the two has.
            let beside = if a.len() >= b.len() { a.off(b.from).max(a.off(b.to)) } else { b.off(a.from).max(b.off(a.to)) };
            if j as usize != *i && gap > 0.0 && gap <= GAP && beside <= BESIDE * 1.5 && best.is_none_or(|(g, _)| gap < g) {
                best = Some((gap, j));
            }
        });
        if let Some((_, j)) = best
            && let (Some(n), Some(h)) = (next.get_mut(*i), held.get_mut(j as usize))
            && !*h
        {
            *n = Some(j);
            *h = true;
        }
    }
    let mut out = Vec::new();
    for i in &order {
        if held.get(*i).copied().unwrap_or(true) {
            continue;
        }
        let mut row = vec![at(*i)];
        let mut j = *i;
        while let Some(n) = next.get(j).copied().flatten() {
            j = n as usize;
            row.push(at(j));
        }
        for part in even(&row) {
            match pattern(part) {
                Some(p) => {
                    tally.joined += part.len() as u32 - 1;
                    let ends = part.first().zip(part.last());
                    out.extend(ends.map(|(a, b)| (Span { from: a.from, to: b.to }, p)));
                }
                None => plain.extend_from_slice(part),
            }
        }
    }
    (out, plain)
}

/// Splits a row where a gap is much longer than usual.
fn even(row: &[Span]) -> Vec<&[Span]> {
    let gap = |a: &Span, b: &Span| b.from.x - a.to.x;
    let mut gaps: Vec<f64> = row.iter().zip(row.iter().skip(1)).map(|(a, b)| gap(a, b)).collect();
    gaps.sort_by(f64::total_cmp);
    let usual = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    row.chunk_by(|a, b| gap(a, b) <= 1.7 * usual + 0.1).collect()
}

/// The lengths on and off that `row` repeats.
fn pattern(row: &[Span]) -> Option<Vec<f64>> {
    if row.len() < LEAST {
        return None;
    }
    let on: Vec<f64> = row.iter().map(|s| s.to.x - s.from.x).collect();
    let off: Vec<f64> = row.iter().zip(row.iter().skip(1)).map(|(a, b)| b.from.x - a.to.x).collect();
    // The first and the last one can be cut.
    let whole = on.get(1..on.len() - 1)?;
    let same = |a: f64, b: f64| (a - b).abs() <= 0.12 * a.max(b) + 0.06;
    let fits = |v: &[f64], n: usize| {
        let pairs = v.len().saturating_sub(n);
        let good = v.iter().zip(v.iter().skip(n)).filter(|(a, b)| same(**a, **b)).count();
        good as f64 >= 0.9 * pairs as f64
    };
    let n = (1..=4).find(|n| whole.len() >= 2 * n && fits(whole, *n) && fits(&off, *n))?;
    let mean = |v: &[f64], i: usize| {
        let of: Vec<f64> = v.iter().skip(i).step_by(n).copied().collect();
        of.iter().sum::<f64>() / of.len().max(1) as f64
    };
    // From the first whole one on.
    let p: Vec<f64> = (0..n).flat_map(|i| [mean(whole, i), mean(off.get(1..).unwrap_or_default(), i)]).collect();
    let (longest, gap) = (p.iter().step_by(2).copied().fold(0.0, f64::max), p.iter().skip(1).step_by(2).copied().fold(0.0, f64::max));
    // Marks far from each other are a row of things, not a line.
    let near = gap <= (2.0 * longest).max(3.5);
    // The ends are not longer than what repeats.
    let ends = [on.first(), on.last()].into_iter().flatten().all(|e| *e <= longest * 1.15 + 0.1);
    (near && ends && p.iter().all(|v| v.is_finite() && *v >= 0.0) && gap > 0.0).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    #[test]
    fn pieces_in_a_row_are_one_line() {
        let mut t = Tally::default();
        let got =
            join(&[(v(0.0, 0.0), v(50.0, 0.0)), (v(100.0, 0.0), v(50.0, 0.0)), (v(20.0, 0.0), v(80.0, 0.0)), (v(0.0, 5.0), v(100.0, 5.0))], &mut t);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|l| (l.a.dist(l.b) - 100.0).abs() < 1e-6 && l.dash.is_none()));
        assert_eq!(t.joined + t.repeated, 2);
        // A corner, a near parallel and a gap stay.
        let apart = [(v(0.0, 0.0), v(50.0, 0.0)), (v(50.0, 0.0), v(50.0, 50.0)), (v(0.0, 0.3), v(50.0, 0.3)), (v(51.0, 0.0), v(90.0, 0.0))];
        assert_eq!(join(&apart, &mut t).len(), 4);
    }

    #[test]
    fn a_line_of_short_ones_is_dashed_whatever_its_direction() {
        for turn in [0.0, 0.3, std::f64::consts::FRAC_PI_2, 2.5] {
            let d = Vec2::from_angle(turn);
            let round = |p: Vec2| v((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3);
            let line: Vec<_> = (0..12)
                .map(|i| (round(v(300.0, 200.0) + d * (9.0 * f64::from(i))), round(v(300.0, 200.0) + d * (9.0 * f64::from(i) + 6.0))))
                .collect();
            let got = join(&line, &mut Tally::default());
            let [Joined { a, b, dash: Some(p) }] = &got[..] else { panic!("{turn}: {got:?}") };
            assert!((a.dist(*b) - 105.0).abs() < 0.01 && p.len() == 2 && (p[0] - 6.0).abs() < 0.01 && (p[1] - 3.0).abs() < 0.01, "{p:?}");
        }
    }

    #[test]
    fn a_center_line_has_two_lengths() {
        let mut x = 0.0;
        let mut l = Vec::new();
        for i in 0..14 {
            let on = if i % 2 == 0 { 18.0 } else { 3.0 };
            l.push((v(x, 7.0), v(x + on, 7.0)));
            x += on + 3.0;
        }
        let got = join(&l, &mut Tally::default());
        let [Joined { dash: Some(p), .. }] = &got[..] else { panic!("{got:?}") };
        assert_eq!(p.len(), 4);
        assert!((p[0] - 3.0).abs() < 1e-6 && (p[2] - 18.0).abs() < 1e-6);
    }

    #[test]
    fn a_row_of_things_is_no_line() {
        // Posts 3 points wide every 15.
        let posts: Vec<_> = (0..10).map(|i| (v(15.0 * f64::from(i), 0.0), v(15.0 * f64::from(i) + 3.0, 0.0))).collect();
        assert_eq!(join(&posts, &mut Tally::default()).len(), 10);
        let odd: Vec<_> = [0.0, 7.0, 21.0, 26.0, 33.0].iter().zip([5.0, 9.0, 1.0, 6.0, 2.0]).map(|(x, w)| (v(*x, 0.0), v(x + w, 0.0))).collect();
        assert_eq!(join(&odd, &mut Tally::default()).len(), 5);
    }
}
