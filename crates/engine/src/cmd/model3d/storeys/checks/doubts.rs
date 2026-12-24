//! What the plan leaves open: lines that may be a wall, outlines of something that could not be
//! named, rooms that are not as large as the plan says. Nothing of it is decided silently: it is
//! told with its place, and `model3d.plan.say` takes the answer.

use bidcad_doc::Category3d;
use bidcad_geom::{Bounds2, Vec2};
use bidcad_scene::components::{self, Component};
use bidcad_scene::plan::{Unsure, area_differs};
use serde_json::json;

use super::super::metres;
use super::{Finding, House, Severity, tidy};

/// Most things an outline can be by its size that are named first.
const LIKELY: usize = 8;
/// Most walls and most outlines that are asked about one by one, the largest first: when they are
/// answered the next ones come. The others are told together.
const WALLS: usize = 2;
const THINGS: usize = 4;
/// Outlines of the same size are one question, metres.
const ALIKE: f64 = 0.03;

/// Lines that stay lines, with their middle and their size in metres.
struct Open<'a> {
    x: &'a Unsure,
    middle: Vec2,
    l: f64,
    w: f64,
    /// Others of the same size that look like the same.
    more: Vec<&'a Unsure>,
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    let (mut walls, mut things): (Vec<Open>, Vec<Open>) = (Vec::new(), Vec::new());
    for x in &h.r.found.report.unsure {
        let (middle, l, w) = (x.line[0].mid(x.line[1]), x.line[0].dist(x.line[1]) / h.u, x.thickness / h.u);
        if !(middle.is_finite() && l.is_finite() && w.is_finite()) {
            continue;
        }
        let one = Open { x, middle, l, w, more: Vec::new() };
        if x.what == "wall" {
            walls.push(one);
            continue;
        }
        match things.iter_mut().find(|o| (o.l - l).abs() < ALIKE && (o.w - w).abs() < ALIKE && o.x.likely == x.likely) {
            Some(o) => o.more.push(x),
            None => things.push(one),
        }
    }
    walls.sort_by(|a, b| b.l.total_cmp(&a.l));
    things.sort_by(|a, b| (b.l * b.w).total_cmp(&(a.l * a.w)));
    asked(h, walls, WALLS, wall, out);
    asked(h, things, THINGS, thing, out);
    rooms(h, out);
}

/// Ask about the first ones, and tell how many more there are. What was dismissed takes no place.
fn asked(h: &House, list: Vec<Open>, most: usize, ask: fn(&House, &Open) -> Finding, out: &mut Vec<Finding>) {
    let mut open = 0;
    let mut rest: Vec<&Open> = Vec::new();
    for x in &list {
        let f = ask(h, x);
        let done = h.r.storeys.dismissed.iter().any(|d| d.finding == f.id());
        if done || open < most {
            open += usize::from(!done);
            out.push(f);
        } else {
            rest.push(x);
        }
    }
    let Some(first) = rest.first() else { return };
    let (level, at) = place(h, first.middle);
    let n = rest.iter().map(|x| 1 + x.more.len()).sum::<usize>();
    let walls = first.x.what == "wall";
    let what = match (walls, n) {
        (true, 1) => "One more pair of lines may be a wall and stays as it is drawn.".to_string(),
        (true, n) => format!("{n} more pairs of lines may be walls and stay as they are drawn."),
        (false, 1) => "One more outline of the size of furniture stays as it is drawn.".to_string(),
        (false, n) => format!("{n} more outlines of the size of furniture stay as they are drawn."),
    };
    let kind = if walls { "maybe-wall" } else { "unknown-shape" };
    let mut f =
        Finding::new(kind, Severity::Warning, at, what, "Answer the others first: these come next. Or dismiss this if nothing of it matters.")
            .says(if walls { "maybe-walls" } else { "unknown-shapes" }, json!({ "count": n }))
            .on(h, level)
            .because("more", n.to_string());
    f.sources = rest.iter().flat_map(|x| x.x.handles.iter().chain(x.more.iter().flat_map(|m| &m.handles))).take(200).copied().collect();
    out.push(f);
}

/// The level whose plan has a point, and the point in the building.
fn place(h: &House, p: Vec2) -> (Option<usize>, bidcad_geom::Vec3) {
    let found = &h.r.found;
    let plan = found.report.plans.iter().find(|x| x.storey.is_some() && Bounds2 { min: x.min, max: x.max }.contains(p));
    let storey = plan.and_then(|x| x.storey);
    let level = storey.and_then(|id| h.levels.iter().position(|l| l.storey == Some(id)));
    let z = level.and_then(|l| h.levels.get(l)).map_or(0.0, |l| l.floor);
    (level, storey.map_or(p, |id| super::plan::in_building(h, id, p)).to3(z))
}

/// Which one it is, by where it lies: the drawing gives its lines new handles when it is imported
/// again.
fn spot(h: &House, p: Vec2) -> String {
    format!("{} {}", metres(p.x / h.u), metres(p.y / h.u))
}

fn wall(h: &House, o: &Open) -> Finding {
    let (level, at) = place(h, o.middle);
    let line = o.x.line.map(|p| [p.x, p.y]);
    let thickness = tidy(o.w);
    let mut f = Finding::new(
        "maybe-wall",
        Severity::Warning,
        at,
        format!("Two lines {} m long and {} m apart may be a wall: {}.", metres(o.l), metres(o.w), o.x.reason),
        "Say that it is a wall, or that it is nothing. Until then it stays lines.",
    )
    .says("maybe-wall", json!({ "length": h.m(o.l * h.u), "thickness": h.m(o.w * h.u) }))
    .on(h, level)
    .answers(json!({ "line": line, "thickness": thickness }), vec!["wall", "nothing"])
    .because(spot(h, o.middle), format!("{} {}", metres(o.l), metres(o.w)));
    f.sources = o.x.handles.iter().take(50).copied().collect();
    f
}

fn thing(h: &House, o: &Open) -> Finding {
    let (level, at) = place(h, o.middle);
    let handles: Vec<String> = o.x.handles.iter().map(|h| h.hex()).collect();
    let n = 1 + o.more.len();
    let mut is = likely(o.l, o.w);
    if let Some(id) = o.x.likely.as_deref().and_then(components::find).map(|c| c.id) {
        is.retain(|x| *x != id);
        is.insert(0, id);
    }
    let mut f = Finding::new(
        "unknown-shape",
        Severity::Warning,
        at,
        format!(
            "{} of {} x {} m: {}.",
            if n == 1 { "An outline".to_string() } else { format!("{n} outlines") },
            metres(o.l),
            metres(o.w),
            o.x.reason
        ),
        "Say what it is, or that it is nothing. Until then it stays lines.",
    )
    .says("unknown-shape", json!({ "count": n, "length": h.m(o.l * h.u), "width": h.m(o.w * h.u) }))
    .on(h, level)
    .answers(json!({ "handles": handles, "alike": true }), is)
    .because(spot(h, o.middle), format!("{} {}", metres(o.l), metres(o.w)));
    f.sources = o.x.handles.iter().chain(o.more.iter().flat_map(|m| &m.handles)).take(200).copied().collect();
    f
}

/// What has about this size, the nearest first.
fn likely(l: f64, w: f64) -> Vec<&'static str> {
    let size = |c: &Component, k: &str| c.params.iter().find(|p| p.0 == k).map(|p| p.1);
    let mut v: Vec<(f64, &'static str)> = components::catalogue()
        .iter()
        .filter(|c| matches!(c.category, Category3d::Furniture | Category3d::Fixture | Category3d::Appliance))
        .filter_map(|c| {
            let (a, b) = (size(c, "w")?, size(c, "d")?);
            let off = (a.max(b) / l.max(1e-6)).ln().abs() + (a.min(b) / w.max(1e-6)).ln().abs();
            (off < 0.5).then_some((off, c.id))
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
    v.truncate(LIKELY);
    v.into_iter().map(|x| x.1).collect()
}

/// Rooms that are larger or smaller than the plan says.
fn rooms(h: &House, out: &mut Vec<Finding>) {
    for r in &h.r.found.report.rooms {
        let Some(w) = r.written_area.filter(|w| area_differs(r.area, *w)) else { continue };
        let (level, at) = place(h, r.at);
        let name = if r.name.is_empty() { "A room" } else { r.name.as_str() };
        out.push(
            Finding::new(
                "room-area",
                Severity::Warning,
                at,
                format!("{name}: the plan says {w:.1} m2, and its walls enclose {:.1} m2.", r.area),
                "Look at its walls: one may be missing or too many. Dismiss this if the plan counts the area in another way.",
            )
            .says("room-area", json!({ "name": r.name, "area": tidy(r.area), "written": tidy(w) }))
            .on(h, level)
            .because(spot(h, r.at), format!("{:.1} {w:.1}", r.area)),
        );
    }
}
