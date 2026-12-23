//! Questions about the 3D objects: lists, sizes, volumes, the libraries and the scene.

use bidcad_doc::{Category3d, Handle, MeshData3d, Model3d, Shape3d};
use bidcad_geom::{Polyline, Vec2, Vec3};
use serde_json::{Value, json};

use super::guide::{self, Guide, guide, objects};
use super::wallpath::WallPath;
use super::{building, catalogue, count_opt, flag, materials, models, per_metre, plan, point_json, scene, xf};
use crate::cmd::{CommandSpec, bad, str_param};
use crate::{Result, Session};

// ---------- measuring ----------

/// The triangles of an object, when it has any. Placed in the drawing: see [`placed`].
pub fn triangles(s: &Session, m: &Model3d) -> Option<MeshData3d> {
    let t = bidcad_scene::evaluate(s.doc().ok()?, m).ok()?;
    (!t.triangles.is_empty()).then_some(t)
}

/// What an object is made of, in drawing units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Props {
    pub volume: f64,
    pub area: Option<f64>,
    pub centroid: Option<Vec3>,
}

/// Length of a path in space.
pub fn path_length(path: &[Vec3]) -> f64 {
    path.windows(2).map(|w| if let [a, b] = w { (*b - *a).len() } else { 0.0 }).sum()
}

/// The volume simple shapes have by definition, in their own units.
fn by_formula(s: &Shape3d) -> Option<f64> {
    use std::f64::consts::PI;
    Some(match s {
        Shape3d::Box { size } => size.x * size.y * size.z,
        Shape3d::Wedge { size } => size.x * size.y * size.z / 2.0,
        Shape3d::Cylinder { radius: r, top_radius: t, height } => PI * height * (r * r + r * t + t * t) / 3.0,
        Shape3d::Pyramid { sides, radius: r, top_radius: t, height } => {
            let n = f64::from(*sides);
            n / 2.0 * (bidcad_geom::TAU / n).sin() * height * (r * r + r * t + t * t) / 3.0
        }
        Shape3d::Sphere { radius } => 4.0 / 3.0 * PI * radius.powi(3),
        Shape3d::Torus { radius, tube } => 2.0 * PI * PI * radius * tube * tube,
        Shape3d::Extrude { profile, height, taper } if *taper == 0.0 => building::area_of(profile) * height.abs(),
        Shape3d::Slab { profile, thickness } => building::area_of(profile) * thickness,
        Shape3d::Revolve { profile, angle } if profile.holes.is_empty() => {
            // The centre of the outline travels round the axis.
            let l = Polyline { vertices: profile.outer.clone(), closed: true };
            building::area_of(profile) * l.centroid()?.x.abs() * angle.abs()
        }
        Shape3d::Wall { path, closed, thickness, height, openings, .. } => {
            let gross = WallPath::new(path, *closed).length * height;
            let holes: f64 = openings.iter().map(|o| o.width * o.height).sum();
            (gross - holes).max(0.0) * thickness
        }
        Shape3d::Run { path, size, .. } => path_length(path) * if size.y > 0.0 { size.x * size.y } else { PI * size.x * size.x / 4.0 },
        _ => return None,
    })
}

/// Volume, surface area and centroid; `None` for objects without a body, or whose body could
/// not be worked out.
pub fn solid_props(s: &Session, m: &Model3d) -> Option<Props> {
    let scale = xf::det(&m.placement).abs();
    let known = by_formula(&m.shape).map(|v| v * scale);
    let Some(t) = triangles(s, m) else { return known.map(|volume| Props { volume, ..Props::default() }) };
    let at = |i: u32| {
        let p = t.points.get(usize::try_from(i).ok()?)?;
        Some(m.placement.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))))
    };
    // Measured from a point of the object, so far coordinates lose no precision.
    let base = at(t.triangles.first()?[0])?;
    let (mut volume, mut area, mut moment) = (0.0, 0.0, Vec3::ZERO);
    for [a, b, c] in &t.triangles {
        let (a, b, c) = (at(*a)? - base, at(*b)? - base, at(*c)? - base);
        let v = a.dot(b.cross(c)) / 6.0;
        volume += v;
        moment = moment + (a + b + c) * (v / 4.0);
        area += (b - a).cross(c - a).len() / 2.0;
    }
    let centroid = (volume.abs() > 1e-12 * area.powf(1.5)).then(|| base + moment * (1.0 / volume));
    let p = Props { volume: known.unwrap_or(volume.abs()), area: Some(area), centroid };
    (p.volume.is_finite() && area.is_finite()).then_some(p)
}

/// The box around an object: from its triangles when it has them.
pub fn exact_box(s: &Session, m: &Model3d) -> (Vec3, Vec3) {
    // The definition says it exactly for everything but these.
    let by_mesh =
        matches!(m.shape, Shape3d::Boolean { .. } | Shape3d::Roof { .. } | Shape3d::Sweep { .. } | Shape3d::Loft { .. } | Shape3d::Component { .. })
            || !plan::upright(&m.placement);
    if !by_mesh {
        return plan::box_of(m);
    }
    let Some(t) = triangles(s, m) else { return plan::box_of(m) };
    let pts = t.points.iter().map(|p| m.placement.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))));
    let b = pts.map(|p| (p, p)).reduce(|a, b| {
        (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
    });
    b.filter(|(a, b)| a.is_finite() && b.is_finite()).unwrap_or_else(|| plan::box_of(m))
}

/// The length people would order the object by.
pub fn length_of(m: &Model3d) -> Option<f64> {
    let k = xf::det(&m.placement).abs().cbrt();
    let l = match &m.shape {
        Shape3d::Wall { path, closed, .. } => WallPath::new(path, *closed).length,
        Shape3d::Run { path, .. } | Shape3d::Railing { path, .. } | Shape3d::Sweep { path, .. } => path_length(path),
        _ => return None,
    };
    Some(l * k)
}

/// The floor area of slabs, the face of walls less their openings.
pub fn face_area(m: &Model3d) -> Option<f64> {
    let k = xf::det(&m.placement).abs().cbrt().powi(2);
    let a = match &m.shape {
        Shape3d::Slab { profile, .. } => building::area_of(profile),
        Shape3d::Wall { path, closed, height, openings, .. } => {
            (WallPath::new(path, *closed).length * height - openings.iter().map(|o| o.width * o.height).sum::<f64>()).max(0.0)
        }
        Shape3d::Roof { outline, angle, .. } => {
            building::area_of(&bidcad_doc::Profile3d { outer: outline.clone(), holes: Vec::new() }) / angle.cos().max(1e-6)
        }
        _ => return None,
    };
    Some(a * k)
}

/// Area and perimeter of what an object covers in the plan; holes are left out.
pub fn footprint(m: &Model3d) -> Option<(f64, f64)> {
    let loops: Vec<Polyline> = plan::outlines(m).into_iter().filter(|(_, c)| *c).map(|(vertices, closed)| Polyline { vertices, closed }).collect();
    let areas: Vec<f64> = loops.iter().map(|l| l.area().abs()).collect();
    let largest = areas.iter().copied().fold(0.0, f64::max);
    let area = 2.0 * largest - areas.iter().sum::<f64>();
    (area > 0.0).then(|| (area, loops.iter().map(Polyline::len).sum()))
}

/// The plain numbers of an object, for property lists and quick selection.
pub fn plain_props(m: &Model3d, o: &mut serde_json::Map<String, Value>) {
    let (lo, hi) = plan::box_of(m);
    o.insert("elevation".into(), json!(lo.z));
    o.insert("top".into(), json!(hi.z));
    for (k, v) in [("length", length_of(m)), ("area", face_area(m))] {
        if let Some(v) = v {
            o.insert(k.into(), json!(v));
        }
    }
    let shape = serde_json::to_value(&m.shape).unwrap_or_default();
    for k in ["height", "thickness", "radius", "topRadius", "tube", "width", "power"] {
        if let Some(v) = shape.get(k).filter(|v| v.is_number()) {
            o.insert(k.into(), v.clone());
        }
    }
    if let Shape3d::Component { id, .. } = &m.shape {
        o.insert("component".into(), json!(id));
    }
}

/// The 3D object under a point of the plan: the smallest one that covers it.
pub fn under(s: &Session, at: Vec2) -> Option<(Handle, Model3d)> {
    let covers = |m: &Model3d| {
        let o = plan::outlines(m);
        o.iter().filter(|(_, c)| *c).filter(|(v, _)| Polyline { vertices: v.clone(), closed: true }.contains(at)).count() % 2 == 1
    };
    let area = |m: &Model3d| {
        let b = plan::bounds2(m);
        b.width() * b.height()
    };
    let list = super::visible(s).into_iter().filter(|(_, m)| plan::bounds2(m).contains(at) && covers(m));
    list.min_by(|a, b| area(&a.1).total_cmp(&area(&b.1)))
}

// ---------- describing ----------

/// One object in a few lines: what it is, where, how large.
pub fn summary(s: &Session, h: Handle, m: &Model3d) -> Value {
    let (lo, hi) = exact_box(s, m);
    let e = s.doc().ok().and_then(|d| d.entity(h));
    let size = hi - lo;
    let mut v = json!({
        "handle": h.hex(), "name": m.name, "category": m.category, "type": m.shape.type_name(),
        "layer": e.map(|e| e.common.layer.clone()), "at": point_json(m.origin()), "min": point_json(lo), "max": point_json(hi),
        "size": point_json(size), "material": m.material,
    });
    if let Some(o) = v.as_object_mut() {
        if let Shape3d::Component { id, .. } = &m.shape {
            o.insert("component".into(), json!(id));
        }
        if let Shape3d::Wall { openings, .. } = &m.shape {
            o.insert("openings".into(), json!(openings.len()));
        }
        if let Some(l) = length_of(m) {
            o.insert("length".into(), json!(l));
        }
    }
    v
}

fn run_list(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.list";
    let category = match str_param(p, "category").map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => Some(catalogue::category(t).ok_or_else(|| {
            bad(
                cmd,
                format!(
                    "`category` must be one of: {}",
                    catalogue::CATEGORIES.iter().map(|c| catalogue::category_name(*c)).collect::<Vec<_>>().join(", ")
                ),
            )
        })?),
        None => None,
    };
    let limit = count_opt(cmd, p, "limit", 100_000)?.unwrap_or(500) as usize;
    let text = |key: &str| str_param(p, key).map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    let (layer, name, kind) = (text("layer"), text("name"), text("type"));
    let d = s.doc()?;
    let hidden = flag(cmd, p, "hidden", false)?;
    let all: Vec<(Handle, Model3d)> = d
        .space(&s.space())
        .map(|sp| {
            sp.iter()
                .filter(|e| hidden || d.is_visible(e))
                .filter(|e| layer.as_ref().is_none_or(|l| e.common.layer.to_lowercase() == *l))
                .filter_map(|e| if let bidcad_doc::EntityKind::Model3d(m) = &e.kind { Some((e.handle, (**m).clone())) } else { None })
                .filter(|(_, m)| category.is_none_or(|c| m.category == c))
                .filter(|(_, m)| name.as_ref().is_none_or(|n| m.name.to_lowercase().contains(n.as_str())))
                .filter(|(_, m)| kind.as_ref().is_none_or(|k| m.shape.type_name().to_lowercase().replace(' ', "").contains(&k.replace(' ', ""))))
                .collect()
        })
        .unwrap_or_default();
    let list: Vec<Value> = all.iter().take(limit).map(|(h, m)| summary(s, *h, m)).collect();
    Ok(json!({ "objects": list, "count": all.len(), "limited": all.len() > limit }))
}

fn run_get(s: &mut Session, p: &Value) -> Result<Value> {
    let list = models("model3d.get", s, p)?;
    let of = |(h, m): &(Handle, Model3d)| {
        let mut v = serde_json::to_value(m).unwrap_or_default();
        if let (Some(o), Some(extra)) = (v.as_object_mut(), summary(s, *h, m).as_object()) {
            for k in ["handle", "layer", "at", "min", "max", "size", "type"] {
                if let Some(x) = extra.get(k) {
                    o.insert(k.into(), x.clone());
                }
            }
            o.insert("rotation".into(), json!(xf::heading(&m.placement).to_degrees()));
        }
        v
    };
    Ok(json!({ "objects": list.iter().map(of).collect::<Vec<_>>() }))
}

fn run_components(s: &mut Session, p: &Value) -> Result<Value> {
    let words = str_param(p, "search").unwrap_or_default().to_lowercase();
    let group = str_param(p, "group").map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    let u = per_metre(s);
    let list: Vec<Value> = bidcad_scene::components::catalogue()
        .iter()
        .filter(|c| group.as_ref().is_none_or(|g| c.group.eq_ignore_ascii_case(g) || catalogue::category_name(c.category).eq_ignore_ascii_case(g)))
        .filter(|c| words.split_whitespace().all(|w| c.id.contains(w) || c.name.to_lowercase().contains(w) || c.group.contains(w)))
        .map(|c| catalogue::component_json(c, u))
        .collect();
    let mut groups: Vec<&str> = bidcad_scene::components::catalogue().iter().map(|c| c.group).collect();
    groups.dedup();
    Ok(json!({ "components": list, "groups": groups }))
}

fn run_materials(s: &mut Session, p: &Value) -> Result<Value> {
    Ok(json!({ "materials": materials::list(s, str_param(p, "search").unwrap_or_default()) }))
}

fn run_scene(s: &mut Session, _: &Value) -> Result<Value> {
    let list = super::visible(s);
    let mut counts = std::collections::BTreeMap::new();
    for (_, m) in &list {
        *counts.entry(catalogue::category_name(m.category)).or_insert(0usize) += 1;
    }
    let bounds = list.iter().map(|(_, m)| plan::box_of(m)).reduce(|a, b| {
        (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
    });
    let d = s.doc()?;
    let mut problems = Vec::new();
    for (h, m) in &list {
        if let Err(e) = super::check::model(m) {
            problems.push(json!({ "handle": h.hex(), "path": e.path, "message": e.message }));
        } else if let Err(e) = bidcad_scene::evaluate(d, m) {
            problems.push(json!({ "handle": h.hex(), "path": "", "message": e }));
        }
        let named = std::iter::once(&m.material).chain(m.parts.values());
        for n in named.filter(|n| !catalogue::material_known(d, n)) {
            problems.push(json!({ "handle": h.hex(), "path": "material", "message": format!("There is no material \"{n}\".") }));
        }
    }
    problems.truncate(500);
    Ok(json!({
        "count": list.len(), "categories": counts, "min": bounds.map(|b| point_json(b.0)), "max": bounds.map(|b| point_json(b.1)),
        "lights": list.iter().filter(|(_, m)| matches!(m.shape, Shape3d::Light { .. }) || m.category == Category3d::Lighting).count(),
        "cameras": list.iter().filter(|(_, m)| matches!(m.shape, Shape3d::Camera { .. })).map(|(h, m)| json!({ "handle": h.hex(), "name": m.name })).collect::<Vec<_>>(),
        "tours": list.iter().filter(|(_, m)| matches!(m.shape, Shape3d::Tour { .. })).map(|(h, m)| json!({ "handle": h.hex(), "name": m.name })).collect::<Vec<_>>(),
        "materials": d.materials3d.len(), "metresPerUnit": bidcad_scene::metres_per_unit(d), "settings": scene::settings_json(&d.scene3d), "problems": problems,
    }))
}

/// Measurements of one object, for `model3d.measure` and MASSPROP.
pub fn measured(s: &Session, h: Handle, m: &Model3d) -> Value {
    let p = solid_props(s, m);
    let (lo, hi) = exact_box(s, m);
    json!({
        "handle": h.hex(), "name": m.name, "type": m.shape.type_name(), "volume": p.map(|p| p.volume), "surfaceArea": p.and_then(|p| p.area),
        "centroid": p.and_then(|p| p.centroid).map(point_json), "length": length_of(m), "faceArea": face_area(m),
        "min": point_json(lo), "max": point_json(hi), "size": point_json(hi - lo),
    })
}

/// The same as text.
pub fn measured_text(s: &Session, m: &Model3d) -> String {
    let p = solid_props(s, m);
    let (lo, hi) = exact_box(s, m);
    let n = guide::number_text;
    let mut lines = vec![format!("{}: {}", m.shape.type_name(), if m.name.is_empty() { "(no name)" } else { &m.name })];
    if let Some(p) = p {
        lines.push(format!("Volume: {}", n(p.volume)));
        lines.extend(p.area.map(|a| format!("Surface area: {}", n(a))));
        lines.extend(p.centroid.map(|c| format!("Centroid: {}, {}, {}", n(c.x), n(c.y), n(c.z))));
    }
    lines.extend(length_of(m).map(|l| format!("Length: {}", n(l))));
    lines.extend(face_area(m).map(|a| format!("Area: {}", n(a))));
    lines.push(format!("From {}, {}, {} to {}, {}, {}", n(lo.x), n(lo.y), n(lo.z), n(hi.x), n(hi.y), n(hi.z)));
    lines.join("\n")
}

fn run_measure(s: &mut Session, p: &Value) -> Result<Value> {
    let list = models("model3d.measure", s, p)?;
    let all: Vec<Value> = list.iter().map(|(h, m)| measured(s, *h, m)).collect();
    let volume: f64 = all.iter().filter_map(|v| v.get("volume").and_then(Value::as_f64)).sum();
    let text: Vec<String> = list.iter().take(50).map(|(_, m)| measured_text(s, m)).collect();
    Ok(json!({ "objects": all, "volume": volume, "message": text.join("\n\n") }))
}

const MEASURE: Guide = guide("model3d.measure", &[objects("Select 3D objects to measure")]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("model3d.get", "Get 3D Objects", run_get)
            .params("{handles?} → {objects: [{handle, name, category, type, shape, placement, material, parts, info, layer, at, rotation, min, max, size}]} (angles inside `shape` in radians)")
            .noundo(),
        CommandSpec::new("model3d.list", "List 3D Objects", run_list)
            .params("{category?, layer?, name? (part of it), type?, hidden? (also what does not show), limit? (500)} → {objects: [{handle, name, category, type, layer, at, min, max, size, material, length?}], count, limited}")
            .noundo(),
        CommandSpec::new("model3d.components", "Component Library", run_components)
            .params("{search?, group?} → {components: [{id, name, category, group, size: [w, d, h], params, opens?: [names of what opens or is switched]}], groups} in drawing units")
            .noundo(),
        CommandSpec::new("model3d.materials", "List Materials", run_materials).params("{search?} → {materials: [{name, color, ..., inDrawing}]}").noundo(),
        CommandSpec::new("model3d.scene", "3D Scene Report", run_scene)
            .params("{} → {count, categories, min, max, lights, cameras, materials, metresPerUnit, settings, problems: [{handle, path, message}]}")
            .noundo(),
        CommandSpec::new("model3d.measure", "Measure 3D Objects", run_measure)
            .menu(&["3D", "Edit", "Measure"])
            .params("{handles?} → {objects: [{handle, volume, surfaceArea, centroid, length, faceArea, min, max, size}], volume}")
            .noundo()
            .interactive(|_| guide::run(&MEASURE)),
    ]
}
