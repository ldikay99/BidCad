//! Stairs: where they end, and the room over the head on the way.

use bidcad_doc::{Shape3d, StairKind};
use bidcad_geom::{PolyVertex, Vec2, Vec3};
use serde_json::{Value, json};

use super::super::metres;
use super::{Finding, House, Severity, Thing, What, tidy};
use crate::cmd::model3d::xf;

/// Room over the head, metres: what is comfortable, and less than anybody can walk under.
const HEAD: f64 = 2.0;
const LOW: f64 = 1.8;
/// A stair ends at a floor when it is this close to it, metres.
const LEVEL: f64 = 0.03;

/// The walking line: the middle of each tread, with its height.
pub(super) fn treads(t: &Thing) -> Vec<Vec3> {
    let Shape3d::Stair { kind, width, height, run, steps, .. } = &t.m.shape else { return Vec::new() };
    let n = f64::from(if *steps == 0 { 16 } else { (*steps).clamp(2, 500) });
    let (w, half) = (*width, run / 2.0);
    let long = match kind {
        StairKind::Straight | StairKind::Spiral => *run,
        StairKind::LShaped | StairKind::UShaped => run + w,
    };
    let at = |d: f64| -> Vec2 {
        match kind {
            StairKind::Straight => Vec2::new(w / 2.0, d),
            StairKind::Spiral => {
                let r = w * 2.0 / 3.0;
                let a = d / r.max(1e-9);
                Vec2::new(r * a.cos(), r * a.sin())
            }
            StairKind::LShaped if d <= half + w / 2.0 => Vec2::new(w / 2.0, d),
            StairKind::LShaped => Vec2::new(d - half, half + w / 2.0),
            StairKind::UShaped if d <= half + w / 2.0 => Vec2::new(w / 2.0, d),
            StairKind::UShaped => Vec2::new(w * 1.5, 2.0 * half + w - d),
        }
    };
    let count = n as usize - 1;
    (0..count)
        .map(|i| {
            let d = long * (i as f64 + 0.5) / count.max(1) as f64;
            t.m.placement.apply(at(d).to3(height * (i as f64 + 1.0) / n))
        })
        .collect()
}

/// Where one steps on it and where one steps off, a little beyond its ends.
fn ends(line: &[Vec3], far: f64) -> Option<(Vec2, Vec2)> {
    let beyond = |a: Vec3, b: Vec3| {
        let d = b.xy() - a.xy();
        b.xy() + if d.len() > 0.0 { d.normalized() * far } else { Vec2::ZERO }
    };
    match line {
        [a, .., b] => {
            let (second, before) = (line.get(1)?, line.get(line.len().checked_sub(2)?)?);
            Some((beyond(*second, *a), beyond(*before, *b)))
        }
        [a] => Some((a.xy(), a.xy())),
        [] => None,
    }
}

/// A floor, a landing or another stair begins at this height near `p`.
fn floor_at(h: &House, not: &Thing, p: Vec2, z: f64) -> bool {
    let u = h.u;
    let around = || {
        let ring = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (-0.7, -0.7), (0.7, -0.7)];
        std::iter::once(p).chain(ring.into_iter().map(move |(x, y)| p + Vec2::new(x, y) * (0.45 * u)))
    };
    let made = h.things.iter().filter(|t| t.h != not.h && t.b.expand(0.5 * u).contains(p)).any(|t| match t.what {
        What::Slab | What::Sheet | What::Landing => (t.hi - z).abs() <= 2.0 * LEVEL * u && around().any(|q| t.covers(q)),
        What::Stair => (t.lo - z).abs() <= LEVEL * u && treads(t).first().is_some_and(|f| f.xy().dist(p) < 1.5 * u),
        _ => false,
    });
    // (Floors can be left out of the model.)
    let drawn = !h.with_floors()
        && h.levels.iter().enumerate().any(|(i, l)| {
            std::iter::once(&l.floor).chain(&l.parts).any(|f| (f - z).abs() <= LEVEL * u) && (l.prints.is_empty() || around().any(|q| h.inside(i, q)))
        });
    made || drawn
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    let u = h.u;
    let stairs: Vec<(&Thing, Vec<Vec3>)> = h.of(What::Stair).map(|t| (t, treads(t))).collect();
    for (t, line) in &stairs {
        let Some((_, top)) = ends(line, 0.3 * u) else { continue };
        let level = h.level_of(t);
        let from = h.level_name(level);
        let rise = t.hi_step();
        let end = t.m.origin().z + rise;
        let head = top.to3(end);
        // The highest storey has a roof over it: what goes through that leads outside.
        let last = level.is_some_and(|l| h.built && !h.levels.iter().any(|x| x.floor > h.levels.get(l).map_or(0.0, |l| l.floor) + 0.5 * u));
        let inside = level.and_then(|l| h.levels.get(l)).is_some_and(|l| l.parts.iter().chain([&l.floor]).any(|f| (f - end).abs() <= LEVEL * u));
        if last && !inside {
            let f = Finding::new(
                "stair-nowhere",
                Severity::Error,
                head,
                format!("The stair of \"{from}\" leads to no storey: there is none over it, and it runs into the roof."),
                "Draw or use the storey over it, or erase the stair. If it leads to a terrace on the roof, cut its opening and dismiss this.",
            );
            let f = f.says("stair-nowhere", json!({ "level": from }));
            out.push(f.on(h, level).of(&[t]).because(t.key(), metres(end / u)));
            continue;
        }
        if !floor_at(h, t, top, end) {
            let floors = h.levels.iter().flat_map(|l| std::iter::once(&l.floor).chain(&l.parts)).copied();
            let next = floors.filter(|f| *f > t.m.origin().z + 0.5 * u).min_by(|a, b| (a - end).abs().total_cmp(&(b - end).abs()));
            let f = match next {
                None => Finding::new(
                    "stair-nowhere",
                    Severity::Error,
                    head,
                    format!("The stair of \"{from}\" leads to nothing: there is no floor over it."),
                    "Make the floor it leads to, or erase the stair.",
                )
                .says("stair-to-nothing", json!({ "level": from })),
                Some(z) if (z - end).abs() <= LEVEL * u => {
                    let on = h.level_name(h.level_at(z));
                    Finding::new(
                        "stair-nowhere",
                        Severity::Error,
                        head,
                        format!("The stair of \"{from}\" ends at the height of \"{on}\", where there is no floor to step on."),
                        "Look whether the storeys line up, or turn or move the stair.",
                    )
                    .says("stair-no-floor", json!({ "level": from, "to": on }))
                }
                Some(z) => {
                    let on = h.level_name(h.level_at(z));
                    let (by, way) = (h.len((z - end).abs()), if z > end { "below" } else { "above" });
                    let f = Finding::new(
                        "stair-short",
                        Severity::Error,
                        head,
                        format!("The stair of \"{from}\" climbs {} and ends {by} {way} the floor of \"{on}\".", h.len(rise)),
                        "Make it as high as the floor it leads to, with as many steps as it needs.",
                    )
                    .says(
                        if z > end { "stair-short" } else { "stair-long" },
                        json!({ "level": from, "to": on, "climbs": h.m(rise), "by": h.m((z - end).abs()) }),
                    );
                    // Steps as high as before, so the run stays what the plan shows.
                    let high = z - t.m.origin().z;
                    let r = h.steps(t, high);
                    f.fix("model3d.set", json!({ "handles": [t.h.hex()], "patch": { "shape": { "height": tidy(high), "steps": r } } }))
                }
            };
            out.push(f.on(h, level).of(&[t]).because(t.key(), format!("{} {}", metres(end / u), next.map_or("-".into(), |z| metres(z / u)))));
        }
        over(h, t, line, &stairs, level, out);
    }
}

/// Something in the way: the room under it, and where.
type Hit<'a> = (&'a Thing, f64, Vec3);

fn note<'a>(hit: &mut Vec<Hit<'a>>, x: &'a Thing, room: f64, p: Vec3) {
    match hit.iter_mut().find(|y| y.0.h == x.h) {
        Some(y) if y.1 <= room => {}
        Some(y) => (y.1, y.2) = (room, p),
        None => hit.push((x, room, p)),
    }
}

/// What is over the steps.
fn over(h: &House, t: &Thing, line: &[Vec3], stairs: &[(&Thing, Vec<Vec3>)], level: Option<usize>, out: &mut Vec<Finding>) {
    let u = h.u;
    let from = h.level_name(level);
    // Each thing in the way with the least room under it, and where.
    let mut hit: Vec<Hit> = Vec::new();
    for p in line {
        for x in h.things.iter().filter(|x| matches!(x.what, What::Slab | What::Sheet | What::Landing)) {
            if x.hi > p.z + 0.05 * u && x.lo < p.z + HEAD * u - 1e-6 * u && x.lo > t.lo + 0.3 * u && x.covers(p.xy()) {
                note(&mut hit, x, x.lo - p.z, *p);
            }
        }
        for (x, steps) in stairs.iter().filter(|(x, _)| x.h != t.h && x.lo > p.z && x.lo < p.z + HEAD * u) {
            let Shape3d::Stair { width, .. } = &x.m.shape else { continue };
            // A step and what carries it.
            let near = steps.iter().filter(|q| q.xy().dist(p.xy()) < width / 2.0).map(|q| q.z).min_by(f64::total_cmp);
            if let Some(z) = near.map(|z| z - 0.2 * u).filter(|z| *z < p.z + HEAD * u && *z > p.z) {
                note(&mut hit, x, z - p.z, *p);
            }
        }
    }
    let Some((x, room, p)) = hit.iter().min_by(|a, b| a.1.total_cmp(&b.1)).copied() else { return };
    let things: Vec<&Thing> = std::iter::once(t).chain(hit.iter().map(|y| y.0)).collect();
    // The floor it goes through, or a thing it only passes under.
    let through = room < 0.3 * u && matches!(x.what, What::Slab | What::Sheet);
    let name = x.name();
    let f = if through {
        Finding::new(
            "stair-opening",
            Severity::Error,
            p,
            format!("The stair of \"{from}\" runs into \"{name}\": the floor over it has no opening there."),
            "Make the model again with the stair on the plan, or cut the opening into the floor.",
        )
        .says("stair-opening", json!({ "level": from, "name": name }))
    } else {
        Finding::new(
            "stair-headroom",
            if room < LOW * u { Severity::Error } else { Severity::Warning },
            p,
            format!("On the stair of \"{from}\" there are only {} over a step, under \"{name}\"; {} are needed.", h.len(room), h.len(HEAD * u)),
            "Make the opening in the floor longer, or the stair steeper or turned.",
        )
        .says("stair-headroom", json!({ "level": from, "name": name, "room": h.m(room), "needed": HEAD }))
    };
    let mut keys: Vec<String> = hit.iter().map(|y| y.0.key()).collect();
    keys.sort();
    keys.truncate(8);
    let cause = format!("{} {}", metres((room / u).max(0.0)), keys.join(" "));
    let mut f = f.on(h, level).of(&things).because(t.key(), cause);
    if through && let Some((id, p)) = hit.iter().filter(|y| y.1 < 0.3 * u).find_map(|y| cut(y.0, t)) {
        f = f.fix(id, p);
    }
    out.push(h.again(f));
}

/// The command that cuts the opening of a stair into a floor or a ceiling. The outline of the
/// stair must be inside of it.
fn cut(slab: &Thing, stair: &Thing) -> Option<(&'static str, Value)> {
    let Shape3d::Slab { profile, .. } = &slab.m.shape else { return None };
    let back = xf::inverse(&slab.m.placement)?;
    let ring = stair.rings.first()?;
    let whole = ring.iter().all(|p| slab.covers(*p)) && !slab.rings.iter().any(|q| q.iter().any(|p| stair.covers(*p)));
    let hole: Vec<PolyVertex> = ring.iter().map(|p| PolyVertex::new(back.apply(p.to3(slab.hi)).xy())).collect();
    if !whole || hole.len() > 400 {
        return None;
    }
    let mut holes = profile.holes.clone();
    holes.push(hole);
    let patch = json!({ "shape": { "profile": { "holes": serde_json::to_value(holes).ok()? } } });
    Some(("model3d.set", json!({ "handles": [slab.h.hex()], "patch": patch })))
}

impl Thing {
    /// How much a stair climbs.
    fn hi_step(&self) -> f64 {
        if let Shape3d::Stair { height, .. } = &self.m.shape { *height } else { self.hi - self.lo }
    }
}

impl House<'_> {
    /// How many steps a stair needs to climb `high` with steps like those it has.
    fn steps(&self, t: &Thing, high: f64) -> u32 {
        let Shape3d::Stair { height, steps, .. } = &t.m.shape else { return 0 };
        if *steps == 0 || *height <= 0.0 {
            return 0;
        }
        let rise = (height / f64::from(*steps)).clamp(0.12 * self.u, 0.2 * self.u);
        (high / rise).round().clamp(2.0, 500.0) as u32
    }
}
