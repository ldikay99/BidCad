//! Whole definitions in a document (`objects`), for what no other list can say.

use bidcad_doc::{Model3d, Placed3d, Profile3d, Shape3d};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_scene::components::Component;
use serde_json::{Map, Value, json};

use super::super::check::{self, Problem};
use super::super::measure::{Unit, round};
use super::super::{Extras, complete, edit, plan, xf};
use super::entry;
use crate::Session;

fn points(vs: &mut [PolyVertex], k: f64) {
    vs.iter_mut().for_each(|v| v.p = v.p * k);
}
fn profile(p: &mut Profile3d, k: f64) {
    points(&mut p.outer, k);
    p.holes.iter_mut().for_each(|h| points(h, k));
}
fn placement(m: &mut Mat4, k: f64) {
    for row in m.m.iter_mut().take(3) {
        if let Some(v) = row.get_mut(3) {
            *v *= k;
        }
    }
}
fn placed(p: &mut Placed3d, k: f64, depth: usize) {
    placement(&mut p.placement, k);
    shape(&mut p.shape, k, depth + 1);
}

/// A shape with every length `k` times as long.
fn shape(s: &mut Shape3d, k: f64, depth: usize) {
    if depth > bidcad_doc::MAX_SHAPE_DEPTH {
        return;
    }
    match s {
        Shape3d::Box { size } | Shape3d::Wedge { size } => *size = *size * k,
        Shape3d::Cylinder { radius, top_radius, height } | Shape3d::Pyramid { radius, top_radius, height, .. } => {
            [radius, top_radius, height].into_iter().for_each(|v| *v *= k);
        }
        Shape3d::Sphere { radius } => *radius *= k,
        Shape3d::Torus { radius, tube } => {
            *radius *= k;
            *tube *= k;
        }
        Shape3d::Extrude { profile: p, height, .. } => {
            profile(p, k);
            *height *= k;
        }
        Shape3d::Revolve { profile: p, .. } => profile(p, k),
        Shape3d::Sweep { profile: p, path, corner, .. } => {
            profile(p, k);
            path.iter_mut().for_each(|v| *v = *v * k);
            *corner *= k;
        }
        Shape3d::Loft { sections, .. } => sections.iter_mut().for_each(|x| {
            points(&mut x.outline, k);
            placement(&mut x.placement, k);
        }),
        Shape3d::Mesh { mesh } => {
            let mut m = (**mesh).clone();
            m.points.iter_mut().flatten().for_each(|v| *v = (f64::from(*v) * k) as f32);
            *mesh = std::sync::Arc::new(m);
        }
        Shape3d::Boolean { base, tools, .. } => {
            placed(base, k, depth);
            tools.iter_mut().for_each(|t| placed(t, k, depth));
        }
        Shape3d::Wall { path, thickness, height, openings, .. } => {
            points(path, k);
            *thickness *= k;
            *height *= k;
            for o in openings {
                [&mut o.offset, &mut o.width, &mut o.height, &mut o.sill].into_iter().for_each(|v| *v *= k);
            }
        }
        Shape3d::Slab { profile: p, thickness } => {
            profile(p, k);
            *thickness *= k;
        }
        Shape3d::Roof { outline, overhang, thickness, .. } => {
            points(outline, k);
            *overhang *= k;
            *thickness *= k;
        }
        Shape3d::Stair { width, height, run, .. } => [width, height, run].into_iter().for_each(|v| *v *= k),
        Shape3d::Railing { path, height, .. } => {
            path.iter_mut().for_each(|v| *v = *v * k);
            *height *= k;
        }
        Shape3d::Run { path, size, corner } => {
            path.iter_mut().for_each(|v| *v = *v * k);
            *size = Vec2::new(size.x * k, size.y * k);
            *corner *= k;
        }
        Shape3d::Component { params, .. } => params.iter_mut().filter(|(n, _)| Component::is_length(n)).for_each(|(_, v)| *v *= k),
        Shape3d::Light { size, .. } => *size = Vec2::new(size.x * k, size.y * k),
        Shape3d::Camera { ortho, .. } => *ortho *= k,
        Shape3d::Building { rule: b } => {
            profile(&mut b.profile, k);
            for v in [&mut b.floor_height, &mut b.ground_height, &mut b.bay, &mut b.window_width, &mut b.window_height, &mut b.sill, &mut b.parapet] {
                *v *= k;
            }
            for t in &mut b.tiers {
                t.inset *= k;
                if let Some(o) = &mut t.outline {
                    points(o, k);
                }
            }
            b.blind.iter_mut().for_each(|p| *p = *p * k);
        }
        Shape3d::Text { height, depth, radius, .. } => [height, depth, radius].into_iter().for_each(|v| *v *= k),
        Shape3d::Tour { stops, plan, .. } => {
            stops.iter_mut().for_each(|s| (s.position, s.target, s.focus) = (s.position * k, s.target * k, s.focus * k));
            bidcad_doc::move_plan(plan, &|p| p * k, k);
        }
    }
}

fn scaled(m: &Model3d, k: f64) -> Model3d {
    let mut m = m.clone();
    if k != 1.0 {
        placement(&mut m.placement, k);
        shape(&mut m.shape, k, 0);
    }
    m
}

/// Without the noise of the conversion.
fn tidy(v: &mut Value, depth: usize) {
    match v {
        Value::Number(n) => {
            if let Some(x) = n.as_f64().filter(|_| n.is_f64()) {
                *v = json!(round(x, 9));
            }
        }
        Value::Array(a) if depth < 100 => a.iter_mut().for_each(|x| tidy(x, depth + 1)),
        Value::Object(o) if depth < 100 => o.values_mut().for_each(|x| tidy(x, depth + 1)),
        _ => {}
    }
}

/// An object as a whole definition in the unit of the document.
pub fn written(id: &str, m: &Model3d, layer: Option<&str>, color: Option<Value>, u: &Unit) -> Value {
    let mut n = scaled(m, 1.0 / u.scale);
    n.info.retain(|k, _| !entry::reserved(k));
    let mut v = serde_json::to_value(&n).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        for key in ["name", "material"] {
            if o.get(key).and_then(Value::as_str) == Some("") {
                o.remove(key);
            }
        }
        // Standing upright: a point and an angle say it better than sixteen numbers.
        let turn = xf::heading(&n.placement);
        let simple = xf::translate(n.origin()).mul(&xf::rotate_about(Vec3::ZERO, Vec3::Z, turn));
        if plan::upright(&n.placement) && simple.m.iter().flatten().zip(n.placement.m.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-9) {
            o.remove("placement");
            let p = n.origin();
            o.insert("at".into(), json!([p.x, p.y, p.z]));
            if turn.abs() > 1e-12 {
                o.insert("rotation".into(), json!(turn.to_degrees()));
            }
        }
        o.insert("id".into(), json!(id));
        o.extend(layer.map(|l| ("layer".to_string(), json!(l))));
        o.extend(color.map(|c| ("color".to_string(), c)));
    }
    tidy(&mut v, 0);
    v
}

/// The object an entry of `objects` describes, over the one it changes.
pub fn read(s: &Session, item: &Map<String, Value>, old: Option<&Model3d>, u: &Unit) -> Result<(Model3d, Extras), Vec<Problem>> {
    let mut item = item.clone();
    item.remove("id");
    let look = json!({ "layer": item.get("layer"), "color": item.get("color") });
    let extras = Extras::read("", &look).map_err(|e| {
        let at = if item.get("layer").is_some_and(|v| !v.is_string() && !v.is_null()) { "layer" } else { "color" };
        vec![Problem::new(at, crate::as_sentence(&e.reprompt_message()))]
    })?;
    let item = Value::Object(item);
    let m = match old {
        Some(m) => {
            let mut own = scaled(m, 1.0 / u.scale);
            let kept: Vec<_> = own.info.iter().filter(|(k, _)| entry::reserved(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
            own.info.retain(|k, _| !entry::reserved(k));
            let mut n = edit::patched_in("", s, &own, &item)?;
            n.info.extend(kept);
            n
        }
        None => {
            if item.get("command").is_some() {
                return Err(vec![Problem::new(
                    "command",
                    "Entries of `objects` are whole definitions with a `shape`. Use the other lists of the document, or model3d.add.",
                )]);
            }
            let mut m = check::read(&item, edit::EXTRA)?;
            // On the ground unless the point says otherwise.
            let mut p = item.clone();
            if let Some(o) = p.as_object_mut().filter(|o| !o.contains_key("elevation")) {
                o.insert("elevation".into(), json!(0));
            }
            edit::position("", s, &p, &mut m, true).map_err(|e| vec![Problem::new("at", crate::as_sentence(&e.reprompt_message()))])?;
            m.info.retain(|k, _| !entry::reserved(k));
            m
        }
    };
    let mut m = scaled(&m, u.scale);
    complete(s, &mut m);
    check::model(&m).map_err(|e| vec![e])?;
    Ok((m, extras))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_comes_back_from_another_unit() {
        let u = Unit::named("m", 1000.0).unwrap();
        for (t, shape) in super::super::help::shapes().as_object().unwrap() {
            let m = check::read(&json!({ "shape": shape }), &[]).unwrap_or_else(|e| panic!("{t}: {e:?}"));
            let back = scaled(&scaled(&m, u.scale), 1.0 / u.scale);
            let (a, b) = (serde_json::to_value(&m).unwrap(), serde_json::to_value(&back).unwrap());
            let round = |mut v: Value| {
                tidy(&mut v, 0);
                v
            };
            assert_eq!(round(a), round(b), "{t}");
        }
    }
}
