//! The model against the plan: levels that say something else, two plans in one storey, openings
//! above their wall, shafts and pipes that end.

use bidcad_doc::{Category3d, Opening3d, OpeningKind, Shape3d};
use bidcad_geom::{Bounds2, Vec3};
use bidcad_scene::plan::{LevelMark, PlanOptions};
use serde_json::{Value, json};

use super::super::{metres, moved};
use super::{Finding, House, Severity, Thing, What, tidy};
use crate::cmd::model3d::follow;
use crate::cmd::model3d::wallpath::WallPath;

/// Levels are as they are written up to this, metres.
const SAME: f64 = 0.02;
/// A room can be a step lower than the others, metres: a terrace, a shower.
const STEP: f64 = 0.3;
/// Nobody walks upright through less, metres.
const DOOR: f64 = 1.9;

impl House<'_> {
    /// How the model was made.
    pub(super) fn options(&self) -> PlanOptions {
        follow::first_settings(self.d).unwrap_or_else(|| self.r.options.clone())
    }
    pub(super) fn with_floors(&self) -> bool {
        self.options().floors
    }
    /// What an old model has wrong is mostly right once it is brought up to date.
    pub(super) fn again(&self, f: Finding) -> Finding {
        if self.behind > 0 { f.fix("model3d.update", json!({})) } else { f }
    }
}

/// The plan or its storeys were changed and the model was not.
pub(super) fn outdated(h: &House, out: &mut Vec<Finding>) {
    if h.behind == 0 {
        return;
    }
    let n = if h.behind == 1 { "one object of it would be".to_string() } else { format!("{} objects of it would be", h.behind) };
    let levels: Vec<String> = h.r.found.levels.iter().map(|l| metres(l.elevation / h.u)).collect();
    out.push(
        Finding::new(
            "outdated",
            Severity::Error,
            Vec3::ZERO,
            format!("The model is older than the plan and its storeys: {n} different now. The other findings are those of the old model."),
            "Bring the model up to date first.",
        )
        .says("outdated", json!({ "count": h.behind }))
        .fix("model3d.update", json!({}))
        .because("", format!("{} {}", h.behind, levels.join(" "))),
    );
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    marks(h, out);
    crowded(h, out);
    empty(h, out);
    openings(h, out);
    shafts(h, out);
    risers(h, out);
}

/// A point of a plan in the building.
fn in_building(h: &House, storey: u32, at: bidcad_geom::Vec2) -> bidcad_geom::Vec2 {
    at + moved(&h.r.found, storey).unwrap_or_default()
}

/// The level of a storey, the lowest when its plan stands for several.
fn level(h: &House, storey: u32) -> Option<usize> {
    h.levels.iter().position(|l| l.storey == Some(storey))
}

/// Floors that are not where the plan says.
fn marks(h: &House, out: &mut Vec<Finding>) {
    let u = h.u;
    for x in h.r.storeys.list.iter().filter(|x| x.used.value) {
        let own: Vec<&LevelMark> = h.r.found.marks.iter().filter(|m| m.storey == x.id && !m.levels.is_empty()).collect();
        let n = x.repeat.value.max(1);
        let floors: Vec<f64> = (0..n).map(|k| x.floor.value + f64::from(k) * x.height.value).collect();
        let off = |v: f64| floors.iter().map(|f| v - f).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
        // What a mark says that fits best, a level of its own room counted off.
        let miss = |m: &LevelMark| {
            let lift = m.floor - x.floor.value;
            m.levels.iter().map(|v| off(v - lift)).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0)
        };
        let level = level(h, x.id);
        let name = &x.name.value;
        // Most of them say the same: that is the floor of the storey.
        let mut by: Vec<(f64, usize, &LevelMark)> = Vec::new();
        for m in own.iter().filter(|m| !m.outdoors) {
            let d = miss(m);
            match by.iter_mut().find(|b| (b.0 - d).abs() < SAME * u) {
                Some(b) => b.1 += 1,
                None => by.push((d, 1, m)),
            }
        }
        let usual = by.iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.abs().total_cmp(&a.0.abs()))).copied();
        if let Some((d, _, m)) = usual.filter(|b| b.0.abs() > SAME * u) {
            let says = x.floor.value + d;
            out.push(
                Finding::new(
                    "level-mark",
                    Severity::Error,
                    in_building(h, x.id, m.at).to3(x.floor.value),
                    format!(
                        "The floor of \"{name}\" is at {} m, and its plan says {} m in \"{}\".",
                        metres(x.floor.value / u),
                        metres(says / u),
                        m.room
                    ),
                    "Put the storey where the plan says, or dismiss this if the plan is wrong.",
                )
                .says("level-mark", json!({ "storey": name, "room": m.room, "floor": h.m(x.floor.value), "mark": h.m(says) }))
                .on(h, level)
                .fix("model3d.storeys.set", json!({ "storey": x.id, "floor": tidy(says / u) }))
                .because(x.id.to_string(), format!("{} {}", metres(x.floor.value / u), metres(says / u))),
            );
            continue;
        }
        // A plan for several storeys has the level of each.
        let all: Vec<f64> = own.iter().find(|m| m.levels.len() >= n as usize && n > 1).map(|m| m.levels.clone()).unwrap_or_default();
        if let Some((k, f)) = floors.iter().enumerate().find(|(_, f)| !all.is_empty() && all.iter().all(|v| (v - *f).abs() > SAME * u)) {
            let (low, high) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
            let each = (high - low) / f64::from(n - 1).max(1.0);
            let m = own.iter().find(|m| m.levels.len() >= n as usize).copied();
            let mut f = Finding::new(
                "level-mark",
                Severity::Error,
                m.map_or(Vec3::ZERO, |m| in_building(h, x.id, m.at).to3(*f)),
                format!("Storey {} of \"{name}\" is at {} m, and the plan has no such level: it says {}.", k + 1, metres(f / u), said(&all, u)),
                "Give the storeys the height the levels say, or dismiss this if the plan is wrong.",
            )
            .says(
                "level-mark-repeat",
                json!({ "storey": name, "nth": k + 1, "floor": h.m(*f), "marks": all.iter().take(12).map(|v| h.m(*v)).collect::<Vec<_>>() }),
            )
            .on(h, level)
            .because(x.id.to_string(), format!("{} {}", metres(f / u), said(&all, u)));
            if all.len() == n as usize {
                f = f.fix("model3d.storeys.set", json!({ "storey": x.id, "height": tidy(each / u) }));
            }
            out.push(f);
            continue;
        }
        // Rooms with a level of their own.
        for (d, _, m) in by.iter().filter(|b| b.0.abs() >= STEP * u - 1e-6 * u && Some(b.0) != usual.map(|b| b.0)) {
            let says = m.floor + d;
            let mut parts: Vec<Value> = x
                .parts
                .value
                .iter()
                .map(|p| json!({ "floor": tidy(p.floor / u), "rooms": p.rooms.iter().map(|q| json!([q.x, q.y])).collect::<Vec<_>>() }))
                .collect();
            let own: Vec<Value> = own.iter().filter(|m| !m.outdoors && (miss(m) - d).abs() < SAME * u).map(|m| json!([m.at.x, m.at.y])).collect();
            // (A room is in one part.)
            for p in &mut parts {
                if let Some(l) = p.get_mut("rooms").and_then(Value::as_array_mut) {
                    l.retain(|q| !own.contains(q));
                }
            }
            parts.retain(|p| p.get("rooms").and_then(Value::as_array).is_some_and(|l| !l.is_empty()));
            parts.push(json!({ "floor": tidy(says / u), "rooms": own }));
            out.push(
                Finding::new(
                    "level-mark",
                    Severity::Error,
                    in_building(h, x.id, m.at).to3(m.floor),
                    format!(
                        "The floor of \"{}\" in \"{name}\" is at {} m, and the plan says {} m there.",
                        m.room,
                        metres(m.floor / u),
                        metres(says / u)
                    ),
                    "Give the room its own floor level, or dismiss this if the plan is wrong.",
                )
                .says("level-mark-room", json!({ "storey": name, "room": m.room, "floor": h.m(m.floor), "mark": h.m(says) }))
                .on(h, level)
                .fix("model3d.storeys.set", json!({ "storey": x.id, "parts": parts }))
                .because(format!("{}/{}", x.id, m.room.to_lowercase()), format!("{} {}", metres(m.floor / u), metres(says / u))),
            );
        }
    }
}

fn said(l: &[f64], u: f64) -> String {
    l.iter().take(12).map(|v| format!("{} m", metres(v / u))).collect::<Vec<_>>().join(", ")
}

/// Two plans where one storey is.
fn crowded(h: &House, out: &mut Vec<Finding>) {
    for c in &h.r.found.crowded {
        let Some(x) = h.r.storeys.get(c.storey) else { continue };
        let Some(p) = h.r.found.report.plans.get(c.plan) else { continue };
        let name = &x.name.value;
        let level = level(h, c.storey);
        let z = level.and_then(|l| h.levels.get(l)).map_or(0.0, |l| l.floor);
        let middle = Bounds2 { min: p.min, max: p.max }.center();
        let at = in_building(h, c.storey, middle).to3(z);
        let f = if c.title.is_empty() {
            let f = Finding::new(
                "two-plans",
                Severity::Error,
                at,
                format!("There are two plans in the area of \"{name}\", and only one of them is in the model."),
                "Make the other one a storey of its own, or make the area of this one smaller, or erase the plan that is not wanted.",
            )
            .says("two-plans", json!({ "storey": name }));
            match p.storey.filter(|id| *id != c.storey) {
                Some(id) => f.fix("model3d.storeys.set", json!({ "storey": id, "used": true })),
                None => f,
            }
        } else {
            Finding::new(
                "two-plans",
                Severity::Error,
                at,
                format!("The plan of \"{name}\" has a second title, \"{}\": it looks like two plans that were read as one.", c.title),
                "Draw the plans further apart, or say with model3d.storeys.set and model3d.storeys.add which area belongs to each.",
            )
            .says("two-titles", json!({ "storey": name, "title": c.title }))
        };
        out.push(
            f.on(h, level).because(
                format!("{}/{}", c.storey, p.storey.unwrap_or(0)),
                format!("{} {} {}", c.title, metres(p.min.x / h.u), metres(p.min.y / h.u)),
            ),
        );
    }
}

/// A storey that is only air.
fn empty(h: &House, out: &mut Vec<Finding>) {
    for x in h.r.storeys.list.iter().filter(|x| x.used.value) {
        let level = level(h, x.id);
        if level.is_none() || moved(&h.r.found, x.id).is_some() {
            continue;
        }
        let name = &x.name.value;
        let f = Finding::new(
            "no-plan",
            Severity::Error,
            Vec3::new(0.0, 0.0, x.floor.value),
            format!("There is no plan for \"{name}\": the model has nothing at this height."),
            "Say where its plan is with model3d.storeys.set `area`, let another storey stand for it with model3d.storeys.repeat, or leave it out.",
        );
        let f = f.says("no-plan", json!({ "storey": name, "floor": h.m(x.floor.value) }));
        out.push(
            f.on(h, level)
                .fix("model3d.storeys.set", json!({ "storey": x.id, "used": false }))
                .because(x.id.to_string(), metres(x.floor.value / h.u)),
        );
    }
}

/// Doors and windows higher than their wall.
fn openings(h: &House, out: &mut Vec<Finding>) {
    let u = h.u;
    for t in h.of(What::Wall) {
        let Shape3d::Wall { path, closed, height, openings, .. } = &t.m.shape else { continue };
        let above = |o: &Opening3d| o.sill + o.height > height + 0.005 * u;
        let door = |o: &Opening3d| {
            !matches!(
                o.kind,
                OpeningKind::Hole | OpeningKind::Window | OpeningKind::SlidingWindow | OpeningKind::AwningWindow | OpeningKind::FixedWindow
            )
        };
        let low = |o: &Opening3d| door(o) && o.height < DOOR * u && o.height > 0.5 * u;
        let on = h.level_of(t);
        let place = |o: &Opening3d| {
            let l = WallPath::new(path, *closed);
            l.at(o.offset + o.width / 2.0).map_or(t.m.origin(), |(p, _)| t.m.placement.apply(p.to3(o.sill)))
        };
        let many = |n: usize| if n == 1 { "An opening".to_string() } else { format!("{n} openings") };
        let high: Vec<&Opening3d> = openings.iter().filter(|o| above(o)).collect();
        if let Some(first) = high.first() {
            let top = high.iter().map(|o| o.sill + o.height).fold(0.0, f64::max);
            let f = Finding::new(
                "opening-height",
                Severity::Error,
                place(first),
                format!(
                    "{} of \"{}\" up to {} over the floor {} in a wall that is only {} high.",
                    many(high.len()),
                    h.level_name(on),
                    h.len(top),
                    if high.len() == 1 { "is" } else { "are" },
                    h.len(*height)
                ),
                "Make the openings lower or the storey higher.",
            )
            .says("opening-above", json!({ "level": h.level_name(on), "count": high.len(), "top": h.m(top), "wall": h.m(*height) }))
            .on(h, on)
            .of(&[t])
            .because(format!("{}/above", t.key()), format!("{} {} {}", high.len(), metres(top / u), metres(height / u)));
            // All of them at once: a wall is refused as long as one is too high.
            let fits: Vec<Opening3d> = openings.iter().map(|o| Opening3d { height: tidy(o.height.min(height - o.sill)), ..o.clone() }).collect();
            out.push(match serde_json::to_value(&fits) {
                Ok(v) if fits.iter().all(|o| o.height > 0.2 * u) => {
                    f.fix("model3d.set", json!({ "handles": [t.h.hex()], "patch": { "shape": { "openings": v } } }))
                }
                _ => f,
            });
        }
        let short: Vec<&Opening3d> = openings.iter().filter(|o| low(o) && !above(o)).collect();
        if let Some(first) = short.first() {
            let least = short.iter().map(|o| o.height).fold(f64::INFINITY, f64::min);
            out.push(
                Finding::new(
                    "opening-height",
                    Severity::Warning,
                    place(first),
                    format!(
                        "{} of \"{}\" only {} high.",
                        if short.len() == 1 { "A door".to_string() } else { format!("{} doors", short.len()) },
                        h.level_name(on),
                        h.len(least)
                    )
                    .replacen(" only", if short.len() == 1 { " is only" } else { " are only" }, 1),
                    "Look at the height of the storey and of the door.",
                )
                .says("door-low", json!({ "level": h.level_name(on), "count": short.len(), "height": h.m(least) }))
                .on(h, on)
                .of(&[t])
                .because(format!("{}/low", t.key()), format!("{} {}", short.len(), metres(least / u))),
            );
        }
    }
}

/// Shafts that end at the floor of a storey they should run through.
fn shafts(h: &House, out: &mut Vec<Finding>) {
    let list = &h.r.found.shafts;
    for s in list {
        let b = Bounds2::from_points([s.min, s.max]);
        let p = b.center();
        let next = s.level + 1;
        let there = |l: usize| list.iter().any(|x| x.level == l && Bounds2::from_points([x.min, x.max]).contains(p));
        if next >= h.r.found.levels.len() || !h.inside(next, p) || there(next) {
            continue;
        }
        let (from, to) = (h.level_name(Some(s.level)), h.level_name(Some(next)));
        // It comes again higher up: there is a floor in the middle of it.
        let again = (next + 1..h.r.found.levels.len()).any(there);
        let z = h.levels.get(next).map_or(0.0, |l| l.floor);
        let mut f = Finding::new(
            "shaft",
            if again { Severity::Error } else { Severity::Warning },
            p.to3(z),
            format!(
                "The shaft \"{}\" of \"{from}\" does not go on in \"{to}\"{}.",
                s.name,
                if again { ", and it is there again higher up" } else { "" }
            ),
            "Draw it in the plan of the storey over it too, or dismiss this if it ends there.",
        )
        .says(if again { "shaft-gap" } else { "shaft-ends" }, json!({ "name": s.name, "level": from, "to": to }))
        .on(h, Some(s.level))
        .because(
            format!("{}/{}", h.levels.get(s.level).and_then(|l| l.storey).unwrap_or(0), s.name.to_lowercase()),
            format!("{} {}", metres(p.x / h.u), metres(p.y / h.u)),
        );
        f.sources.clone_from(&s.sources);
        out.push(f);
    }
}

/// Pipes that have nothing to go on into: waste water falls, and air goes up to the roof.
fn risers(h: &House, out: &mut Vec<Finding>) {
    let u = h.u;
    let list: Vec<(&Thing, usize)> = h.of(What::Riser).filter_map(|t| Some((t, h.level_of(t)?))).collect();
    for (t, l) in &list {
        let p = t.middle();
        let next = match t.m.category {
            Category3d::Drainage => l.checked_sub(1),
            Category3d::Vent => Some(l + 1).filter(|n| *n < h.levels.len()),
            _ => None,
        };
        let Some(n) = next.filter(|n| h.inside(*n, p)) else { continue };
        let other = |x: &Thing| x.m.category == t.m.category && x.h != t.h && x.middle().dist(p) < 0.35 * u;
        let z = h.levels.get(n).map_or(0.0, |l| l.floor);
        // The same pipe may run through both.
        let through = t.lo < z + 0.5 * u && t.hi > z + 0.5 * u;
        if through || list.iter().any(|(x, k)| k == &n && other(x)) {
            continue;
        }
        let (from, to) = (h.level_name(Some(*l)), h.level_name(Some(n)));
        let (message, suggestion) = if t.m.category == Category3d::Drainage {
            (
                format!("The drain pipe of \"{from}\" has no pipe under it in \"{to}\"."),
                "Draw where it goes down on the plan of the storey below, or dismiss this if it runs in the floor.",
            )
        } else {
            (
                format!("The vent pipe of \"{from}\" has no pipe over it in \"{to}\": it must reach the open air."),
                "Draw where it goes up on the plan of the storey above, or dismiss this if it leaves through the wall.",
            )
        };
        let code = if t.m.category == Category3d::Drainage { "riser-drain" } else { "riser-vent" };
        let f = Finding::new("riser", Severity::Warning, p.to3(if n < *l { t.lo } else { t.hi }), message, suggestion)
            .says(code, json!({ "level": from, "to": to }));
        out.push(f.on(h, Some(*l)).of(&[t]).because(t.key(), format!("{} {} {n}", metres(p.x / u), metres(p.y / u))));
    }
}
