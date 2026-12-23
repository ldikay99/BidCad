//! The openings of a wall that changed in the plan: each door and window is told apart by what it
//! was drawn with, so one that was changed, erased or added by hand stays that way while the
//! others follow the plan.

use bidcad_doc::{Handle, Opening3d, OpeningKind};
use bidcad_geom::Vec2;
use serde_json::json;

use super::merge::{Merged, Outline, Prop, Remark, Sides, Take};
use super::shape::Placed;
use crate::cmd::model3d::check::opening_name;
use crate::cmd::model3d::wallpath::WallPath;
use crate::order::Arrange as _;

/// An opening lower than this is not worth keeping when the wall got lower, metres.
const LEAST: f64 = 0.05;
/// Farthest an opening is looked for, metres.
const FAR: f64 = 3.0;

pub struct Doors<'a> {
    pub base: &'a [Opening3d],
    pub mine: &'a [Opening3d],
    pub plan: &'a [Opening3d],
    /// The wall as it becomes.
    pub to: &'a Placed,
    pub height: f64,
    pub from: Outline,
}

fn mid(o: &Opening3d) -> f64 {
    o.offset + o.width / 2.0
}

fn class(k: OpeningKind) -> u8 {
    use OpeningKind as K;
    match k {
        K::Hole => 0,
        K::Door | K::DoubleDoor | K::SlidingDoor | K::GarageDoor => 1,
        K::GlassSlider | K::Window | K::SlidingWindow | K::AwningWindow | K::FixedWindow => 2,
    }
}

/// Greedy pairs, the cheapest first: for each of `n` the one of `m` it is.
fn cheapest(n: usize, m: usize, cost: impl Fn(usize, usize) -> Option<f64>) -> Vec<Option<usize>> {
    let mut all: Vec<(f64, usize, usize)> = (0..n).flat_map(|i| (0..m).map(move |j| (i, j))).filter_map(|(i, j)| Some((cost(i, j)?, i, j))).collect();
    all.arrange_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut of, mut taken) = (vec![None; n], vec![false; m]);
    for (_, i, j) in all {
        if let (Some(o @ None), Some(t @ false)) = (of.get_mut(i), taken.get_mut(j)) {
            *o = Some(j);
            *t = true;
        }
    }
    of
}

/// Which opening of the plan now is which one of before.
fn in_plan(s: &Sides, d: &Doors, before: &WallPath, now: &WallPath) -> Vec<Option<usize>> {
    let none: &[Handle] = &[];
    cheapest(d.plan.len(), d.base.len(), |i, j| {
        let (p, b) = (d.plan.get(i)?, d.base.get(j)?);
        let (x, y) = (s.plan_from.get(i).map_or(none, Vec::as_slice), s.base_from.get(j).map_or(none, Vec::as_slice));
        let there = before.at(mid(b)).zip(now.at(mid(p))).map_or(f64::INFINITY, |(a, b)| a.0.dist(b.0));
        // In a wall that moved, how far along it is says more than where.
        let away = there.min((mid(p) - mid(b)).abs()) / s.metre;
        if x.iter().any(|h| y.contains(h)) {
            return Some(away.min(1e6) - 1e7);
        }
        (class(p.kind) == class(b.kind) && away < 0.5).then_some(away)
    })
}

/// Which opening of the drawing is which one the plan gave.
fn by_hand(s: &Sides, d: &Doors) -> Vec<Option<usize>> {
    cheapest(d.mine.len(), d.base.len(), |i, j| {
        let (h, b) = (d.mine.get(i)?, d.base.get(j)?);
        if h == b {
            return Some(-1.0);
        }
        let away = (mid(h) - mid(b)).abs() + (h.width - b.width).abs() + 0.2 * ((h.height - b.height).abs() + (h.sill - b.sill).abs());
        let away = away / s.metre + if h.kind == b.kind { 0.0 } else { 0.5 } + if class(h.kind) == class(b.kind) { 0.0 } else { 1.0 };
        (away < FAR).then_some(away)
    })
}

fn overlap(a: &Opening3d, b: &Opening3d, tol: f64) -> bool {
    a.offset < b.offset + b.width - tol && b.offset < a.offset + a.width - tol && a.sill < b.sill + b.height - tol && b.sill < a.sill + a.height - tol
}

/// The openings of the wall as it becomes.
pub fn merge(m: &mut Merged, s: &Sides, d: &Doors) -> Vec<Opening3d> {
    if d.from == Outline::Mine && d.base == d.plan {
        return d.mine.to_vec();
    }
    let (wb, wh, wp) = (Placed::of(s.base).path(), Placed::of(s.mine).path(), Placed::of(s.plan).path());
    let to = d.to.path();
    let (plan_of, base_of) = (in_plan(s, d, &wb, &wp), by_hand(s, d));
    let now_of = |j: usize| plan_of.iter().position(|b| *b == Some(j)).and_then(|i| Some((i, d.plan.get(i)?)));
    let on = |w: &WallPath, p: Vec2| w.project(p).map(|q| q.offset);
    // An opening keeps its place in the drawing when the wall is another one now.
    let carried = |x: f64| match d.from {
        Outline::Mine | Outline::Moved => Some(x),
        Outline::Plan => on(&to, wh.at(x)?.0),
    };
    // Each with its place in the list of the plan; what was added by hand comes last.
    let mut out: Vec<(Opening3d, bool, usize)> = Vec::new();
    for (i, h) in d.mine.iter().enumerate() {
        let what = opening_name(h);
        let Some((j, b)) = base_of.get(i).copied().flatten().and_then(|j| Some((j, d.base.get(j)?))) else {
            // Added by hand.
            let same_wall = d.from != Outline::Plan || Placed::of(s.mine).moved_to(d.to, s.tol).is_some();
            let at = if same_wall { Some(mid(h)) } else { carried(mid(h)) };
            out.push((Opening3d { offset: at.unwrap_or_else(|| mid(h)) - h.width / 2.0, ..h.clone() }, true, usize::MAX));
            continue;
        };
        let Some((k, p)) = now_of(j) else {
            m.changed.push(Prop::opening("gone", what));
            if h != b {
                m.notes.push(Remark {
                    code: "opening-gone",
                    params: json!({ "opening": what }),
                    text: format!("a {what} that was changed by hand is gone from the plan and was taken out of it"),
                });
            }
            continue;
        };
        let mut o = h.clone();
        let mut num = |name: &str, x: f64, y: f64, z: f64| {
            let same = |a: f64, b: f64| (a - b).abs() <= s.tol;
            if m.take(Prop::opening(name, what), same(x, z), same(x, y), same(y, z)) == Take::Plan { z } else { y }
        };
        o.width = num("width", b.width, h.width, p.width);
        o.height = num("height", b.height, h.height, p.height);
        o.sill = num("sill", b.sill, h.sill, p.sill);
        o.open = num("leaf", b.open, h.open, p.open);
        // Which way it goes is one thing.
        let way = |o: &Opening3d| (o.hinge_end, o.swing_right);
        if m.take(Prop::opening("side", what), way(b) == way(p), way(b) == way(h), way(h) == way(p)) == Take::Plan {
            (o.hinge_end, o.swing_right) = way(p);
        }
        if m.take(Prop::opening("kind", what), b.kind == p.kind, b.kind == h.kind, h.kind == p.kind) == Take::Plan {
            o.kind = p.kind;
        }
        if m.take(Prop::opening("panels", what), b.panels == p.panels, b.panels == h.panels, h.panels == p.panels) == Take::Plan {
            o.panels = p.panels;
        }
        if m.take(Prop::opening("mark", what), b.mark == p.mark, b.mark == h.mark, h.mark == p.mark) == Take::Plan {
            o.mark.clone_from(&p.mark);
        }
        // Its place along the wall. The wall may start elsewhere now with the door where it was.
        let (cb, ch, cp) = (mid(b), mid(h), mid(p));
        let here = wb.at(cb).and_then(|x| on(&wp, x.0));
        let still = (cp - cb).abs() <= s.tol || here.is_some_and(|x| (x - cp).abs() <= 10.0 * s.tol);
        let moved = (ch - cb).abs() > s.tol;
        let at = match (still, moved, d.from) {
            (true, _, Outline::Plan) => ch + (cp - cb),
            (true, _, _) => ch,
            (false, false, Outline::Plan) => cp,
            (false, false, _) => {
                m.changed.push(Prop::opening("place", what));
                wp.at(cp).and_then(|x| on(&to, x.0)).unwrap_or(cp)
            }
            (false, true, _) => {
                m.clash.push(Prop::opening("place", what));
                carried(ch).unwrap_or(ch)
            }
        };
        if !still && !moved && d.from == Outline::Plan {
            m.changed.push(Prop::opening("place", what));
        }
        // To the last digit when nothing else was asked for.
        o.offset = match d.from {
            Outline::Plan if !moved && o.width == p.width => p.offset,
            Outline::Mine | Outline::Moved if at == ch && o.width == h.width => h.offset,
            _ => at - o.width / 2.0,
        };
        out.push((o, false, k));
    }
    for (i, p) in d.plan.iter().enumerate() {
        if plan_of.get(i).copied().flatten().is_some() {
            continue;
        }
        let what = opening_name(p);
        let at = if d.from == Outline::Plan { None } else { wp.at(mid(p)).and_then(|x| on(&to, x.0)) };
        let o = Opening3d { offset: at.map_or(p.offset, |x| x - p.width / 2.0), ..p.clone() };
        if out.iter().any(|(x, own, _)| *own && overlap(x, &o, s.tol)) {
            m.notes.push(Remark {
                code: "opening-added",
                params: json!({ "opening": what }),
                text: format!("the plan has a {what} now where an opening was added by hand: the one added by hand was kept"),
            });
            continue;
        }
        m.changed.push(Prop::opening("new", what));
        out.push((o, false, i));
    }
    out.arrange_by_key(|x| x.2);
    settle(m, s, d, &to, out.into_iter().map(|x| (x.0, x.1)).collect())
}

/// Openings where they fit: inside the wall, on one side of a corner, and beside each other.
fn settle(m: &mut Merged, s: &Sides, d: &Doors, to: &WallPath, list: Vec<(Opening3d, bool)>) -> Vec<Opening3d> {
    let mut out: Vec<(Opening3d, bool)> = Vec::new();
    for (mut o, own) in list {
        let what = opening_name(&o);
        if d.from != Outline::Mine || o.offset < 0.0 || to.segment_of(&o).is_none() {
            let fits = to.segment_of(&o).is_some();
            let place = if fits { Some(o.offset) } else { to.segment_at(mid(&o)).and_then(|i| to.fit(i, mid(&o), o.width)) };
            let Some(x) = place else {
                m.notes.push(Remark {
                    code: "opening-no-room",
                    params: json!({ "opening": what }),
                    text: format!("a {what} does not fit in it any more and was taken out"),
                });
                continue;
            };
            o.offset = x;
        }
        if o.sill + o.height > d.height + s.tol {
            if d.height - o.sill < LEAST * s.metre {
                m.notes.push(Remark {
                    code: "opening-too-high",
                    params: json!({ "opening": what }),
                    text: format!("a {what} is higher than the wall and was taken out"),
                });
                continue;
            }
            o.height = d.height - o.sill;
        }
        if let Some(k) = out.iter().position(|(x, _)| overlap(x, &o, s.tol)) {
            // What somebody added gives way only to what somebody else added.
            let other = out.get(k).is_some_and(|x| x.1);
            let hand = own && !other;
            m.notes.push(Remark {
                code: "openings-met",
                params: json!({ "opening": what, "kept": if hand { "hand" } else { "earlier" } }),
                text: format!("two openings met at the same place: the {what} {} was kept", if hand { "added by hand" } else { "that was there" }),
            });
            if own && !other {
                out.remove(k);
            } else {
                continue;
            }
        }
        out.push((o, own));
    }
    out.into_iter().map(|x| x.0).collect()
}
