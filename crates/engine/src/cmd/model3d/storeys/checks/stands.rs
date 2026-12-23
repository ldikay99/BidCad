//! What stands on what.

use std::collections::BTreeMap;

use bidcad_doc::Shape3d;
use bidcad_geom::{Bounds2, Vec2};
use serde_json::json;

use super::super::super::wallpath::{WallPath, faces};
use super::super::metres;
use super::{Finding, House, Severity, Thing, What};

/// How far a wall can stand out from what carries the floor it is on, metres.
const OUT: f64 = 1.2;
/// Between two places looked at along a wall, metres.
const STEP: f64 = 0.4;
/// Less than this in the air is the end of a wall over a joint, metres.
const LEAST: f64 = 0.5;
/// From the head of a wall to the foot of the one it carries: the floor between them, metres.
const FLOOR: f64 = 1.2;

/// How a place stands.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Under {
    Nothing,
    /// A floor that hangs out there.
    Out,
    Something,
}

/// Points along the middle of a wall.
fn along(t: &Thing, step: f64) -> Vec<Vec2> {
    let Shape3d::Wall { path, closed, side, thickness, .. } = &t.m.shape else { return Vec::new() };
    let w = WallPath::new(path, *closed);
    let (a, b) = faces(*side, *thickness);
    let len: f64 = w.segments.iter().map(|s| s.len()).sum();
    let n = ((len / step).ceil() as usize).clamp(1, 2_000);
    (0..n)
        .filter_map(|i| {
            let (p, d) = w.at(len * (i as f64 + 0.5) / n as f64)?;
            Some(t.m.placement.apply((p + d.perp() * ((a + b) / 2.0)).to3(0.0)).xy())
        })
        .collect()
}

/// Whether the wall or column `t` has a part within `far` of `p`.
fn near(t: &Thing, p: Vec2, far: f64) -> bool {
    if !t.b.expand(far).contains(p) {
        return false;
    }
    if t.what != What::Wall {
        return true;
    }
    let Shape3d::Wall { thickness, .. } = &t.m.shape else { return false };
    let half = thickness / 2.0;
    seen_path(t).windows(2).any(|w| w.first().zip(w.last()).is_some_and(|(a, b)| from(*a, *b, p) <= far + half))
}

fn from(a: Vec2, b: Vec2, p: Vec2) -> f64 {
    let d = b - a;
    let l = d.dot(d);
    let t = if l > 0.0 { ((p - a).dot(d) / l).clamp(0.0, 1.0) } else { 0.0 };
    (a + d * t).dist(p)
}

/// The path of a wall in the drawing, arcs as short lines.
fn seen_path(t: &Thing) -> Vec<Vec2> {
    let Shape3d::Wall { path, closed, .. } = &t.m.shape else { return Vec::new() };
    let l = bidcad_geom::Polyline { vertices: path.clone(), closed: *closed };
    let size = t.b.width().max(t.b.height()).max(1e-9);
    l.tessellate(size * 1e-3).into_iter().map(|p| t.m.placement.apply(p.to3(0.0)).xy()).collect()
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    let u = h.u;
    let carry: Vec<&Thing> = h.things.iter().filter(|t| matches!(t.what, What::Wall | What::Column)).collect();
    let slabs: Vec<&Thing> = h.of(What::Slab).collect();
    // Levels under the ground, which take the ground away from what stands over them.
    let low: Vec<usize> = h.levels.iter().enumerate().filter(|(_, l)| l.floor < h.ground - u).map(|(i, _)| i).collect();
    let on_ground = |t: &Thing, p: Vec2| t.lo <= h.ground + 0.35 * u && (t.lo <= h.ground - u || !low.iter().any(|l| h.inside(*l, p)));
    let on_slab = |t: &Thing, p: Vec2| slabs.iter().any(|s| t.lo >= s.lo - 0.02 * u && t.lo <= s.hi + 0.12 * u && s.covers(p));
    let held = |t: &Thing, p: Vec2, far: f64| {
        carry.iter().any(|c| c.h != t.h && c.lo < t.lo - 0.5 * u && c.hi >= t.lo - FLOOR * u && c.hi <= t.lo + 0.05 * u && near(c, p, far))
    };
    let mut loose: BTreeMap<(bool, Option<usize>, bool), Vec<(&Thing, f64)>> = BTreeMap::new();
    for t in &carry {
        let column = t.what == What::Column;
        let points = if column { vec![t.middle()] } else { along(t, STEP * u) };
        let len = STEP * u;
        let (mut air, mut far) = (0.0, 0.0);
        for p in points {
            let under = if on_ground(t, p) || held(t, p, 0.1 * u) {
                Under::Something
            } else if !on_slab(t, p) {
                Under::Nothing
            } else if column {
                // A column carries what is over it: a floor alone is not enough.
                let half = t.b.width().max(t.b.height()) / 2.0;
                if held(t, p, half + 0.25 * u) { Under::Something } else { Under::Out }
            } else {
                // Inside of the building below a floor carries its partitions.
                let below = h.level_of(t).and_then(|l| l.checked_sub(1));
                let inside = below.is_none_or(|l| h.levels.get(l).is_none_or(|x| x.prints.is_empty()) || h.inside(l, p));
                if inside || held(t, p, OUT * u) { Under::Something } else { Under::Out }
            };
            air += if under == Under::Nothing { len } else { 0.0 };
            far += if under == Under::Out { len } else { 0.0 };
        }
        let least = if column { 0.0 } else { LEAST * u };
        if air > least {
            loose.entry((column, h.level_of(t), true)).or_default().push((t, air));
        } else if far > least {
            loose.entry((column, h.level_of(t), false)).or_default().push((t, far));
        }
    }
    for ((column, level, air), list) in loose {
        let things: Vec<&Thing> = list.iter().map(|x| x.0).collect();
        let Some(first) = things.first() else { continue };
        let on = h.level_name(level);
        let thing = if column { "column" } else { "wall" };
        let who = match things.as_slice() {
            [t] => format!("The {thing} \"{}\" of \"{on}\"", t.name()),
            l => format!("{} {thing}s of \"{on}\"", l.len()),
        };
        let one = things.len() == 1;
        let (stand, have) = if one { ("stands", "has") } else { ("stand", "have") };
        let (severity, message, suggestion) = match (air, column) {
            (true, _) => (
                Severity::Error,
                format!("{who} {have} nothing under {}: no floor, no wall and no column.", if one { "it" } else { "them" }),
                "Look whether the storey is where it belongs, or give it a wall, a column or a floor below.",
            ),
            (false, true) => (
                Severity::Warning,
                format!("{who} {stand} on a floor without a column or a wall under {}.", if one { "it" } else { "them" }),
                "Carry the column down to the foundation, or have the beam or the slab under it calculated.",
            ),
            (false, false) => (
                Severity::Warning,
                format!("{who} {stand} more than {} out from every wall and column below.", h.len(OUT * u)),
                "Look whether the storey is where it belongs, or add what carries it.",
            ),
        };
        let mut keys: Vec<String> = things.iter().map(|t| t.key()).collect();
        keys.sort();
        let about = match (things.as_slice(), level) {
            ([t], _) => t.key(),
            (_, l) => format!("{thing}s-{}-{}", l.map_or(0, |l| l + 1), if air { "air" } else { "out" }),
        };
        let code = match (air, column) {
            (true, _) => "unsupported-air",
            (false, true) => "unsupported-column",
            (false, false) => "unsupported-out",
        };
        let mut f = Finding::new("unsupported", severity, first.middle().to3(first.lo), message, suggestion)
            .says(code, json!({ "thing": thing, "count": things.len(), "name": first.name(), "level": on, "out": OUT }))
            .on(h, level)
            .of(&things)
            .because(about, format!("{} {}", metres(first.lo / u), keys.join(" ")));
        f.cause.truncate(400);
        out.push(f);
    }
    misaligned(h, out);
}

/// Storeys whose place was decided and that would stand much better somewhere else.
fn misaligned(h: &House, out: &mut Vec<Finding>) {
    for f in &h.r.found.fits {
        let Some(x) = h.r.storeys.get(f.storey) else { continue };
        let now = x.align.value.map(|[here, there]| there - here).unwrap_or_default();
        let by = (f.there - f.here) - now;
        if f.best < 0.5 || f.best - f.part < 0.2 || by.len() < 0.03 * h.u {
            continue;
        }
        let level = h.r.found.storey_of.iter().position(|id| *id == f.storey);
        let way =
            |v: f64, plus: &str, minus: &str| (v.abs() >= 0.005 * h.u).then(|| format!("{} {}", h.len(v.abs()), if v > 0.0 { plus } else { minus }));
        let ways: Vec<String> = [way(by.x, "to the right", "to the left"), way(by.y, "up", "down")].into_iter().flatten().collect();
        let percent = |v: f64| (v * 100.0).round();
        let at = level
            .and_then(|l| h.levels.get(l))
            .map_or(bidcad_geom::Vec3::ZERO, |l| Bounds2::from_points(l.prints.iter().flatten().copied()).center().to3(l.floor));
        let severity = if f.part < 0.2 { Severity::Error } else { Severity::Warning };
        out.push(
            Finding::new(
                "misaligned",
                severity,
                at,
                format!(
                    "\"{}\" does not line up with the storey below: {} % of its walls stand over walls, and it would be {} % if it were {} on the sheet.",
                    x.name.value,
                    percent(f.part),
                    percent(f.best),
                    ways.join(" and ")
                ),
                "Move the storey there, or dismiss this if it is meant to be so.",
            )
            .says(
                "misaligned",
                json!({ "storey": x.name.value, "now": percent(f.part), "best": percent(f.best), "right": h.m(by.x), "up": h.m(by.y) }),
            )
            .on(h, level)
            .fix(
                "model3d.storeys.align",
                json!({ "storey": f.storey, "here": [f.here.x, f.here.y], "there": [f.there.x, f.there.y] }),
            )
            .because(f.storey.to_string(), format!("{} {}", metres(by.x / h.u), metres(by.y / h.u))),
        );
    }
}
