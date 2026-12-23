//! Faces of two objects in one plane that look different: here the smaller one is always shown over
//! the other, but another program may show now this one and now that one.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{BoolOp, Category3d, Drawing, EntityKind, Handle, Model3d, Placed3d, Shape3d};
use bidcad_scene::coplanar::{self, Pair};
use bidcad_scene::{Node, Scene};
use serde_json::{Value, json};

use super::super::super::{tour, xf};
use super::{Finding, House, Severity, metres, tidy};

/// Faces nearer than this are found, metres.
const CLOSE: f64 = 1e-3;
/// How far out one is moved, metres.
const STEP: f64 = 3e-3;
/// Less than this nobody notices, square metres.
const LEAST: f64 = 0.025;
/// Where walls join they share no more than this, square metres.
const JOINED: f64 = 2.0;
/// Longest text of a shape that is cut by a command.
const TEXT: usize = 20_000;

/// Both sides of one object, or the way its face looks.
type Way = Option<[i32; 3]>;

fn way(p: &Pair) -> [i32; 3] {
    [p.normal.x, p.normal.y, p.normal.z].map(|v| (v * 50.0).round() as i32)
}

/// Pairs that somebody sees and that look different.
fn visible(scene: &Scene) -> Vec<Pair> {
    let handle = |n: u32| scene.nodes.get(n as usize).map(|n| n.handle);
    let mut l = coplanar::pairs(scene, CLOSE, true);
    // Walls of one material that join: what is different is only where its pattern begins.
    let wall = |n: u32| scene.nodes.get(n as usize).is_some_and(|n| n.category == Category3d::Wall);
    let joined = |p: &Pair| p.materials[0] == p.materials[1] && p.area < JOINED && wall(p.under) && wall(p.over);
    l.retain(|p| p.area >= LEAST && !p.alike && !joined(p) && handle(p.under) != handle(p.over));
    let mut seen = coplanar::seen(scene, &l).into_iter();
    l.retain(|_| seen.next().unwrap_or(false));
    l
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    let scene = tour::built(h.d);
    let l = visible(&scene);
    let ranks = coplanar::ranks(scene.nodes.len(), &l);
    let rank = |n: u32| ranks.get(n as usize).copied().unwrap_or(0);
    // Each object is told once for every way its faces look, with the highest one it is over.
    let mut best: BTreeMap<(u32, [i32; 3]), &Pair> = BTreeMap::new();
    for p in &l {
        let had = best.entry((p.over, way(p))).or_insert(p);
        if rank(p.under) > rank(had.under) {
            *had = p;
        }
    }
    let mut groups: BTreeMap<(u32, Way), Vec<&Pair>> = BTreeMap::new();
    for ((over, side), p) in &best {
        let both = best.contains_key(&(*over, side.map(|v| -v)));
        groups.entry((p.under, (!both).then_some(*side))).or_default().push(p);
    }
    // What lies on what, one way.
    let mut upon: BTreeMap<(u32, [i32; 3]), Vec<u32>> = BTreeMap::new();
    l.iter().for_each(|p| upon.entry((p.under, way(p))).or_default().push(p.over));
    let known: BTreeMap<Handle, &super::Thing> = h.things.iter().map(|t| (t.h, t)).collect();
    let key = |n: Handle| known.get(&n).map_or_else(|| n.hex(), |t| t.key());
    for ((under, side), pairs) in groups {
        let (Some(first), Some(node)) = (pairs.first(), scene.nodes.get(under as usize)) else { continue };
        let over: BTreeSet<u32> = pairs.iter().map(|p| p.over).collect();
        let Some(other) = scene.nodes.get(first.over as usize) else { continue };
        let area: f64 = pairs.iter().map(|p| p.area).sum();
        let handles: BTreeSet<Handle> = over.iter().filter_map(|n| scene.nodes.get(*n as usize)).map(|n| n.handle).collect();
        let named = |n: &Node| match n.name.trim() {
            "" => shape(h.d, n.handle).map_or("Object", |m| m.shape.type_name()).to_string(),
            t => t.to_string(),
        };
        let (a, b) = (named(node), named(other));
        let on = metres(area);
        let mut p = json!({ "first": a, "second": b, "area": (area * 100.0).round() / 100.0 });
        let (code, message) = if handles.len() == 1 {
            ("same-place", format!("\"{b}\" has a face in the same place as \"{a}\", on about {on} m2, and they look different."))
        } else {
            p["count"] = json!(handles.len());
            let n = handles.len();
            (
                "same-place-many",
                format!("{n} objects such as \"{b}\" have a face in the same place as \"{a}\", on about {on} m2, and they look different."),
            )
        };
        let at = first.at.first().copied().unwrap_or_default();
        let place = at * h.u;
        let level = h.level_at(place.z);
        let mut all = vec![node.handle];
        all.extend(handles.iter().take(199));
        let f = Finding::new(
            "same-place",
            Severity::Warning,
            place,
            message,
            "Move one of them out by a few millimetres, or cut one where the other is.",
        )
        .says(code, p)
        .on(h, level);
        let sources: BTreeSet<Handle> = all.iter().filter_map(|n| known.get(n)).flat_map(|t| t.sources.iter().copied()).collect();
        let mut f = Finding { handles: all, sources: sources.into_iter().take(50).collect(), ..f };
        let out_by = |p: &Pair| {
            let mut all = over.clone();
            let mut next: Vec<u32> = over.iter().copied().collect();
            while let Some(n) = next.pop() {
                next.extend(upon.get(&(n, way(p))).into_iter().flatten().filter(|o| **o != under && all.insert(**o)));
            }
            let handles = all.iter().filter_map(|n| scene.nodes.get(*n as usize)).map(|n| n.handle).collect();
            moved(h.d, &handles, p, h.u)
        };
        let command = match side {
            Some(_) => out_by(first),
            // What cannot be cut goes a little to one side: then each shows on one of the two.
            None => cut(h.d, node.handle, &handles, over.len() * 2 <= pairs.len()).or_else(|| out_by(first)),
        };
        if let Some((id, params)) = command {
            f = f.fix(id, params);
        }
        let mut keys: Vec<String> = handles.iter().map(|n| key(*n)).collect();
        keys.sort_unstable();
        let about = format!(
            "{}-{}{}",
            key(node.handle),
            keys.first().map_or("", String::as_str),
            side.map_or(String::new(), |[x, y, z]| format!("/{x},{y},{z}"))
        );
        keys.truncate(20);
        out.push(f.because(about, format!("{} {:.1} {}", handles.len(), area, keys.join(" "))));
        if out.len() > 2_000 {
            return;
        }
    }
}

/// Out by a step, together with what lies on them: it would be buried otherwise.
fn moved(d: &Drawing, handles: &BTreeSet<Handle>, p: &Pair, u: f64) -> Option<(&'static str, Value)> {
    handles.iter().all(|h| shape(d, *h).is_some()).then_some(())?;
    let by = p.normal * (STEP * u);
    let list: Vec<String> = handles.iter().map(|h| h.hex()).collect();
    Some(("3dmove", json!({ "handles": list, "by": [tidy(by.x), tidy(by.y), tidy(by.z)] })))
}

fn shape(d: &Drawing, h: Handle) -> Option<&Model3d> {
    match &d.entity(h)?.kind {
        EntityKind::Model3d(m) => Some(m),
        _ => None,
    }
}

/// What shows on both sides of another one takes its place there.
fn cut(d: &Drawing, under: Handle, over: &BTreeSet<Handle>, whole: bool) -> Option<(&'static str, Value)> {
    let m = shape(d, under).filter(|_| whole && over.len() <= 50)?;
    if matches!(m.shape, Shape3d::Mesh { .. } | Shape3d::Component { .. } | Shape3d::Building { .. }) {
        return None;
    }
    let back = xf::inverse(&m.placement)?;
    let mut add = Vec::new();
    for h in over {
        let t = shape(d, *h)?;
        add.push(Placed3d { shape: t.shape.clone(), placement: back.mul(&t.placement) });
    }
    let new = match m.shape.clone() {
        Shape3d::Boolean { op: BoolOp::Subtract, base, mut tools } => {
            tools.extend(add);
            Shape3d::Boolean { op: BoolOp::Subtract, base, tools }
        }
        base => {
            Shape3d::Boolean { op: BoolOp::Subtract, base: Box::new(Placed3d { shape: base, placement: bidcad_geom::Mat4::IDENTITY }), tools: add }
        }
    };
    let patch = serde_json::to_value(&new).ok()?;
    (patch.to_string().len() <= TEXT).then(|| ("model3d.set", json!({ "handles": [under.hex()], "patch": { "shape": patch } })))
}
