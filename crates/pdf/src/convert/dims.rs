//! Dimensions of a plan: a length that is written along a line of some length. They tell the true scale.

use bidcad_geom::{Bounds2, BoxTree, Vec2};

use super::{Item, Kind, straight};
use crate::scale::{self, Unit};
use crate::text::Line;

/// A dimension that was read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dim {
    pub at: Vec2,
    pub text: String,
    /// What it says: inches, or a bare number.
    pub says: f64,
    pub unit: Unit,
    /// Points on the paper.
    pub paper: f64,
}

impl Dim {
    /// Real length for one of paper, for a number in `unit` when it has none of its own.
    pub fn ratio(&self, unit: Unit) -> f64 {
        let k = if self.unit == Unit::None { unit.inches() } else { 1.0 };
        self.says * k * 72.0 / self.paper
    }
    /// How far the ratio can be off because the length was rounded when it was written, and by the drawing.
    pub fn slack(&self) -> f64 {
        let rounded = match self.unit {
            Unit::Feet | Unit::Inches => 0.26 / self.says.max(0.1),
            _ => 0.006,
        };
        (rounded + 0.5 / self.paper).clamp(0.006, 0.05)
    }
}

/// Straight lines, to be asked for by place.
struct Straight {
    lines: Vec<(Vec2, Vec2)>,
    tree: BoxTree,
}

impl Straight {
    fn new(items: &[Item]) -> Straight {
        let lines: Vec<(Vec2, Vec2)> = items
            .iter()
            .filter(|i| i.kind == Kind::Line && i.part.is_none())
            .flat_map(|i| straight(&i.shape))
            .filter(|(a, b)| a.dist(*b) > 1.0)
            .collect();
        let item = |(i, (a, b)): (usize, &(Vec2, Vec2))| {
            let k = Bounds2::from_points([*a, *b]);
            ([k.min.x, k.min.y], [k.max.x, k.max.y], u32::try_from(i).unwrap_or(u32::MAX))
        };
        let tree = BoxTree::bulk_load(lines.iter().enumerate().map(item).collect());
        Straight { lines, tree }
    }
    /// Those that come nearer than `r` to a way.
    fn along(&self, a: Vec2, b: Vec2, r: f64) -> Vec<(Vec2, Vec2)> {
        let k = Bounds2::from_points([a, b]).expand(r);
        let mut found = Vec::new();
        self.tree.for_each_in([k.min.x, k.min.y], [k.max.x, k.max.y], &mut |i| found.push(i as usize));
        found.into_iter().filter_map(|i| self.lines.get(i)).copied().collect()
    }
    fn around(&self, p: Vec2, r: f64) -> Vec<(Vec2, Vec2)> {
        let mut found = Vec::new();
        self.tree.for_each_in([p.x - r, p.y - r], [p.x + r, p.y + r], &mut |i| found.push(i as usize));
        found.into_iter().filter_map(|i| self.lines.get(i)).copied().collect()
    }
}

pub(crate) fn find(items: &[Item], texts: &[&Line]) -> Vec<Dim> {
    let lines = Straight::new(items);
    texts
        .iter()
        .filter(|t| t.text.len() <= 24)
        .filter_map(|t| {
            let l = scale::length(&t.text).filter(|l| l.value > 0.0)?;
            // A bare `2` is the number of a note.
            if l.unit == Unit::None && !(l.value >= 10.0 || t.text.contains(['.', ','])) {
                return None;
            }
            let paper = measured(&lines, t)?;
            Some(Dim { at: t.middle(), text: t.text.clone(), says: l.value, unit: l.unit, paper })
        })
        .collect()
}

/// The length of the line that the text belongs to, between the lines that end it.
fn measured(lines: &Straight, t: &Line) -> Option<f64> {
    let (m, d, up) = (t.middle(), t.dir, t.up);
    let reach = t.width / 2.0 + 3.0 * t.capital;
    // Along the text, and how high over (or through) it.
    let along = |p: Vec2| (p - m).dot(d);
    let mut best: Option<(f64, f64, f64)> = None;
    let near = lines.around(m, reach);
    let parallel: Vec<(f64, f64, f64)> = near
        .iter()
        .filter(|(a, b)| (*b - *a).normalized().cross(d).abs() < 0.01)
        .map(|(a, b)| (along(*a).min(along(*b)), along(*a).max(along(*b)), (*a - m).dot(up)))
        .filter(|l| l.2.abs() < 2.6 * t.capital)
        .collect();
    let half = t.width / 2.0;
    let mut offer = |from: f64, to: f64, high: f64| {
        // The text stands about the middle of it.
        if to - from < 3.0 || from > 0.2 * half || to < -0.2 * half || (from + to).abs() > 0.5 * (to - from) + half {
            return;
        }
        let cost = high.abs() / t.capital + (from + to).abs() / (to - from);
        if best.is_none_or(|b| cost < b.0) {
            best = Some((cost, from, to));
        }
    };
    for (from, to, high) in &parallel {
        offer(*from, *to, *high);
        // The text stands in a gap of it.
        if high.abs() < 0.7 * t.capital && *to < 0.0 && *to > -half - 2.5 * t.capital {
            for (f, u, h) in &parallel {
                if (h - high).abs() < 0.2 && *f > 0.0 && *f < half + 2.5 * t.capital {
                    offer(*from, *u, 0.0);
                }
            }
        }
    }
    let (_, from, to) = best?;
    let ends = |l: &&(f64, f64, f64)| (l.0 - from).abs() < 0.01 || (l.1 - to).abs() < 0.01;
    let high = parallel.iter().filter(ends).map(|l| l.2).min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    // The lines across it: at its ends, a little inside when it goes past them, and between when it is a chain
    // of dimensions that was drawn as one line.
    let (a, z) = (m + d * from + up * high, m + d * to + up * high);
    let crosses = |(p, q): &&(Vec2, Vec2)| {
        let (u, w) = ((*p - a).dot(up), (*q - a).dot(up));
        (*q - *p).normalized().dot(d).abs() < 0.05 && p.dist(*q) > 3.0 && u.min(w) < 1.5 && u.max(w) > -1.5
    };
    let around = lines.along(a, z, 3.0);
    let mut across: Vec<f64> = around.iter().filter(crosses).map(|(p, _)| along(*p)).filter(|x| *x > from - 1.5 && *x < to + 1.5).collect();
    across.sort_by(f64::total_cmp);
    across.dedup_by(|a, b| *a - *b < 0.5);
    let (left, right) = across.split_at_checked(across.partition_point(|x| *x < 0.0))?;
    // The text is in the middle of what it measures: the nearest pair that it is in the middle of wins.
    let pairs = left.iter().rev().take(6).flat_map(|l| right.iter().take(6).map(move |r| (*l, *r))).filter(|(l, r)| r - l > 3.0);
    let off = |(l, r): &(f64, f64)| (l + r).abs() / (r - l);
    let middle = pairs.clone().filter(|p| off(p) < 0.06).min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
    let (l, r) = middle.or_else(|| pairs.min_by(|a, b| off(a).total_cmp(&off(b))))?;
    Some(r - l)
}

/// The ratio that most of `dims` agree on, with how many do: tried for numbers without a unit in each of `units`.
pub(crate) fn vote(dims: &[&Dim], units: &[Unit]) -> Option<(f64, usize)> {
    let mut best: Option<(f64, usize)> = None;
    for u in units {
        let mut r: Vec<(f64, f64, f64)> = dims.iter().map(|d| (d.ratio(*u), d.slack(), d.paper)).filter(|r| r.0.is_finite() && r.0 > 0.0).collect();
        r.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (i, (x, s, _)) in r.iter().enumerate() {
            let near: Vec<&(f64, f64, f64)> = r.iter().skip(i).take_while(|(y, k, _)| y / x - 1.0 < s + k).collect();
            // Numbers of rooms in boxes of one size agree with each other as well: lengths that tell a scale differ.
            let (least, most) = near.iter().fold((f64::MAX, 0.0_f64), |(a, b), r| (a.min(r.2), b.max(r.2)));
            if near.len() > 1 && most < 1.1 * least {
                continue;
            }
            let same: Vec<f64> = near.iter().map(|r| r.0).collect();
            let middle = same.get(same.len() / 2).copied().unwrap_or(*x);
            // A usual scale wins over one that no plan has, when as many agree.
            let better = best.is_none_or(|(b, n)| same.len() > n || (same.len() == n && near_usual(middle).is_some() && near_usual(b).is_none()));
            if better {
                best = Some((middle, same.len()));
            }
        }
    }
    best
}

/// The usual scale next to a ratio that was measured.
pub(crate) fn near_usual(ratio: f64) -> Option<f64> {
    (-20..=20)
        .map(|k| ratio * (1.0 + f64::from(k) * 0.001))
        .filter(|r| scale::is_usual(*r))
        .min_by(|a, b| (a - ratio).abs().total_cmp(&(b - ratio).abs()))
        .and_then(scale::usual)
}
