//! `model3d.read`: the model of the drawing as a document, to look at, edit and send back.

use std::collections::BTreeSet;

use bidcad_doc::{Handle, Material3d, Model3d, Scene3d, Shape3d};
use serde_json::{Map, Value, json};

use super::super::measure::{Unit, round};
use super::super::{catalogue, imperial, layers3d, per_metre};
use super::build::Site;
use super::entry::{self, Entry, Storeys};
use super::fields::{self, Kind, Reader};
use super::{Index, all, raw};
use crate::cmd::{CommandSpec, bad};
use crate::{Result, Session};

const CMD: &str = "model3d.read";

fn has_mesh(s: &Shape3d, depth: usize) -> bool {
    match s {
        Shape3d::Mesh { .. } => true,
        Shape3d::Boolean { base, tools, .. } if depth < bidcad_doc::MAX_SHAPE_DEPTH => {
            has_mesh(&base.shape, depth + 1) || tools.iter().any(|t| has_mesh(&t.shape, depth + 1))
        }
        _ => false,
    }
}

fn color(c: [f32; 3]) -> Value {
    let bytes = c.map(|v| (v * 255.0).round().clamp(0.0, 255.0));
    if c.iter().zip(bytes).all(|(v, b)| (v - b / 255.0).abs() < 1e-6) {
        let [r, g, b] = bytes.map(|v| v as u8);
        return json!(format!("#{r:02x}{g:02x}{b:02x}"));
    }
    json!(c.map(|v| round(f64::from(v), 6)))
}

/// The layers as a person would write them.
fn layers(m: &Material3d) -> Value {
    let one = |l: &bidcad_doc::Layer3d| {
        let mut v = serde_json::to_value(l).unwrap_or_default();
        for (k, x) in v.as_object_mut().into_iter().flatten() {
            match (k.as_str(), l.color) {
                ("color", Some(c)) => *x = color(c),
                ("mask", _) => x.as_object_mut().into_iter().flatten().for_each(|(_, x)| round_number(x)),
                _ => round_number(x),
            }
        }
        v
    };
    Value::Array(m.layers.iter().map(one).collect())
}

fn round_number(x: &mut Value) {
    if x.is_f64() {
        *x = json!(round(x.as_f64().unwrap_or(0.0), 6));
    }
}

fn material(m: &Material3d) -> Value {
    let (v, plain) = (serde_json::to_value(m).unwrap_or_default(), serde_json::to_value(Material3d::default()).unwrap_or_default());
    let mut o = Map::new();
    o.insert("name".into(), json!(m.name));
    for (k, x) in v.as_object().into_iter().flatten().filter(|(k, x)| *k != "name" && plain.get(*k) != Some(*x)) {
        let x = match k.as_str() {
            "color" => color(m.color),
            "color2" => color(m.color2),
            "emission" => color(m.emission),
            "layers" => layers(m),
            _ => match x {
                Value::Number(n) => json!(round(n.as_f64().unwrap_or(0.0), 6)),
                Value::Array(a) => json!(a.iter().map(|n| round(n.as_f64().unwrap_or(0.0), 6)).collect::<Vec<_>>()),
                x => x.clone(),
            },
        };
        o.insert(k.clone(), x);
    }
    // Starting from another one of the library would keep what is not said here.
    if catalogue::library_materials().iter().any(|l| l.name.eq_ignore_ascii_case(&m.name)) {
        for (k, x) in v.as_object().into_iter().flatten() {
            o.entry(k.clone()).or_insert_with(|| match x {
                Value::Number(n) => json!(round(n.as_f64().unwrap_or(0.0), 6)),
                x => x.clone(),
            });
        }
        // These are only written where they differ from the usual.
        let more = [
            ("sheen", json!(m.sheen)),
            ("anisotropy", json!(m.anisotropy)),
            ("thin", json!(m.thin)),
            ("coatRoughness", json!(round(m.coat_roughness.into(), 6))),
            ("iridescence", json!(m.iridescence)),
            ("layers", json!([])),
        ];
        for (k, x) in more {
            o.entry(k).or_insert(x);
        }
    }
    Value::Object(o)
}

fn settings(sc: &Scene3d, u: &Unit, index: &Index, doc: &mut Map<String, Value>) {
    let plain = Scene3d::default();
    let deg = |v: f64| json!(round(v.to_degrees(), 6));
    let mut sun = json!({ "on": sc.sun, "azimuth": deg(sc.sun_azimuth), "altitude": deg(sc.sun_altitude) });
    if let (true, Some(o)) = (sc.sun_strength != plain.sun_strength, sun.as_object_mut()) {
        o.insert("strength".into(), json!(sc.sun_strength));
    }
    doc.insert("sun".into(), sun);
    let mut site = Map::new();
    if sc.north != plain.north {
        site.insert("north".into(), deg(sc.north));
    }
    if sc.ground != plain.ground {
        site.insert("ground".into(), json!(sc.ground));
    }
    if sc.ground_level != 0.0 {
        site.insert("groundLevel".into(), json!(u.out(sc.ground_level * u.per_metre)));
    }
    if sc.ground_material != plain.ground_material {
        site.insert("groundMaterial".into(), json!(sc.ground_material));
    }
    let mut render = Map::new();
    if let Some(h) = Handle::parse_hex(&sc.camera).filter(|h| index.name.contains_key(h)) {
        render.insert("camera".into(), json!(index.shown(h)));
    }
    for (k, v, d) in [("width", sc.width, plain.width), ("height", sc.height, plain.height), ("samples", sc.samples, plain.samples)] {
        if v != d {
            render.insert(k.into(), json!(v));
        }
    }
    for (k, v, d) in [("exposure", sc.exposure, plain.exposure), ("skyStrength", sc.sky_strength, plain.sky_strength)] {
        if v != d {
            render.insert(k.into(), json!(v));
        }
    }
    if !sc.grade.is_plain() {
        render.insert("grade".into(), json!(sc.grade));
    }
    for (k, o) in [("site", site), ("render", render)] {
        if !o.is_empty() {
            doc.insert(k.into(), Value::Object(o));
        }
    }
}

struct Writer<'a> {
    s: &'a Session,
    site: Site<'a>,
    unit: Unit,
    /// Names of materials objects use that do not exist: they are kept as they are.
    materials: BTreeSet<String>,
}

impl Writer<'_> {
    /// The entry as it is written, when making it gives the same objects again.
    fn checked(&self, k: &'static Kind, e: &Entry, want: &[&Model3d]) -> Option<Value> {
        let mut w = fields::written(k, e, &self.unit);
        let usual = self.site.st.usual().map(|l| l.name.as_str());
        if w.get("level").and_then(Value::as_str) == usual {
            w.remove("level");
        }
        // Nothing there is what a slab without holes has.
        let bare = w.get("holes").and_then(Value::as_array).is_some_and(Vec::is_empty);
        if bare {
            w.remove("holes");
        }
        if self.gives(k, &w, want) {
            return Some(Value::Object(w));
        }
        if bare {
            // Stairs climb through it, and yet it has no hole.
            w.insert("holes".into(), json!([]));
            if self.gives(k, &w, want) {
                return Some(Value::Object(w));
            }
        }
        None
    }

    fn gives(&self, k: &'static Kind, w: &Map<String, Value>, want: &[&Model3d]) -> bool {
        let known = |_: &str| true;
        let mut r = Reader { unit: self.unit, materials: &known, problems: Vec::new() };
        let Some(e) = r.entry(k, &Value::Object(w.clone()), "") else { return false };
        let e = super::overlay::clean(&e);
        let Ok(made) = self.site.build(k, &e) else { return false };
        let tol = self.unit.noise() * 4.0 + 2e-6 * self.unit.per_metre;
        made.len() == want.len()
            && made.into_iter().zip(want).all(|((_, mut m), o)| {
                super::super::complete(self.s, &mut m);
                entry::same(&m, o, tol)
            })
    }
}

fn read(s: &mut Session, p: &Value) -> Result<Value> {
    let known = ["units", "handles", "lists", "level"];
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !known.contains(&k.as_str()))) {
        return Err(bad(CMD, format!("There is no option `{k}`: use {}.", known.join(", "))));
    }
    let s: &Session = s;
    let u = per_metre(s);
    let unit = match p.get("units").filter(|v| !v.is_null()) {
        None => Unit::named(if imperial(s) { "ft" } else { "m" }, u),
        Some(v) => v.as_str().and_then(|t| Unit::named(t, u)),
    };
    let unit = unit.ok_or_else(|| bad(CMD, "`units` must be one of: m, cm, mm, ft, in, drawing"))?;
    let only: Option<BTreeSet<Handle>> = match p.get("handles").filter(|v| !v.is_null()) {
        Some(_) => Some(crate::cmd::targets(s, p)?.into_iter().collect()),
        None => None,
    };
    let parts = super::parse::parts();
    let lists: Option<Vec<&str>> = match p.get("lists").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => {
            let l: Option<Vec<&str>> = v.as_array().and_then(|a| a.iter().map(|v| parts.iter().find(|p| Some(**p) == v.as_str()).copied()).collect());
            Some(l.ok_or_else(|| bad(CMD, format!("`lists` must be a list with any of: {}", parts.join(", "))))?)
        }
    };
    let d = s.doc()?;
    let sc = &d.scene3d;
    let level = match p.get("level").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => {
            let l = v.as_str().and_then(|n| sc.levels.iter().find(|l| l.name.eq_ignore_ascii_case(n.trim())));
            Some(l.map(|l| l.name.clone()).ok_or_else(|| bad(CMD, "`level` must be the name of a level of the drawing"))?)
        }
    };
    let wants = |list: &str| lists.as_ref().is_none_or(|l| l.contains(&list) || (list == "roofs" && l.contains(&"roof")));
    let index = Index::of(s);
    let find = |id: &str| -> Option<(Handle, Model3d)> {
        let h = index.find(id).first().map(|(_, h)| *h)?;
        match &d.entity(h)?.kind {
            bidcad_doc::EntityKind::Model3d(m) => Some((h, (**m).clone())),
            _ => None,
        }
    };
    let st = || Storeys { levels: &sc.levels, per_metre: u };
    let w = Writer {
        s,
        site: Site { s, st: st(), find: &find },
        unit,
        materials: catalogue::library_materials().iter().chain(&d.materials3d).map(|m| m.name.to_lowercase()).collect(),
    };
    let model = |h: Handle| match d.entity(h).map(|e| &e.kind) {
        Some(bidcad_doc::EntityKind::Model3d(m)) => Some(&**m),
        _ => None,
    };

    let mut doc = Map::new();
    doc.insert("units".into(), json!(unit.name));
    if wants("levels") && !sc.levels.is_empty() {
        let l = sc.levels.iter().map(|l| json!({ "name": l.name, "elevation": unit.out(l.elevation), "height": unit.out(l.height) }));
        doc.insert("levels".into(), l.collect());
    }
    if wants("pictures") && !d.pictures3d.is_empty() {
        doc.insert("pictures".into(), d.pictures3d.iter().map(|p| json!({ "name": p.name })).collect());
    }
    if wants("materials") && !d.materials3d.is_empty() {
        doc.insert("materials".into(), d.materials3d.iter().map(material).collect());
    }
    let mut out: Vec<(&str, Vec<Value>)> = fields::KINDS.iter().map(|k| (k.list, Vec::new())).collect();
    let mut objects = Vec::new();
    let mut skipped = Vec::new();
    let mut written: BTreeSet<Handle> = BTreeSet::new();
    let mut missing: BTreeSet<&str> = BTreeSet::new();
    let mut count = 0;
    let add = |out: &mut Vec<(&str, Vec<Value>)>, k: &Kind, v: Value| {
        if let Some((_, l)) = out.iter_mut().find(|(n, _)| *n == k.list) {
            l.push(v);
        }
    };
    let on = |e: &Entry| level.as_ref().is_none_or(|l| e.get("level").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(l)));
    for (h, m) in all(s) {
        if only.as_ref().is_some_and(|o| !o.contains(&h)) || written.contains(&h) {
            continue;
        }
        let id = index.shown(h);
        let used = std::iter::once(&m.material).chain(m.parts.values());
        missing.extend(used.map(String::as_str).filter(|n| !n.trim().is_empty() && !w.materials.contains(&n.trim().to_lowercase())));
        let of = m.info.get(entry::OF).filter(|_| !id.starts_with('#'));
        let family: Vec<Handle> = of.map(|o| index.find(o).into_iter().map(|(_, h)| h).collect()).unwrap_or_default();
        let whole = family.contains(&h) && only.as_ref().is_none_or(|o| family.iter().all(|h| o.contains(h)));
        let members: Vec<(Handle, &Model3d)> = if whole { family.iter().filter_map(|h| Some((*h, model(*h)?))).collect() } else { vec![(h, m)] };
        let kind = entry::kind_of(m);
        // The floor and the ceiling of a room, and chairs around a table, are one entry.
        let grouped = match kind.map(|k| k.list) {
            Some("rooms") => {
                let of_kind = |c| members.iter().find(|(_, m)| m.category == c && matches!(m.shape, Shape3d::Slab { .. }));
                let (floor, ceiling) = (of_kind(bidcad_doc::Category3d::Floor), of_kind(bidcad_doc::Category3d::Ceiling));
                let id = if whole { of.map(String::as_str).unwrap_or(&id) } else { &id };
                let e = entry::room_entry(id, floor.map(|f| f.1), ceiling.map(|c| c.1), &w.site.st);
                e.map(|e| (&fields::ROOMS, e, [floor, ceiling].into_iter().flatten().copied().collect::<Vec<_>>()))
            }
            Some("furniture") if whole && m.info.contains_key(entry::AROUND) => {
                let e = entry::around_entry(d, h, of.map(String::as_str).unwrap_or(&id), m, members.len(), &w.site.st);
                e.map(|e| (&fields::FURNITURE, e, members.clone()))
            }
            _ => None,
        };
        // On another level, or in a list nobody asked for.
        let unwanted = |k: &Kind, e: &Entry| !wants(k.list) || !on(e);
        if let Some((k, e, list)) = grouped {
            if unwanted(k, &e) {
                continue;
            }
            let models: Vec<&Model3d> = list.iter().map(|(_, m)| *m).collect();
            if let Some(v) = w.checked(k, &e, &models) {
                add(&mut out, k, v);
                count += list.len();
                written.extend(list.iter().map(|(h, _)| *h));
                continue;
            }
        }
        if let Some((k, e)) = entry::entry_of(d, h, &id, m, &w.site.st).filter(|(k, _)| k.list != "rooms") {
            if unwanted(k, &e) {
                continue;
            }
            if let Some(v) = w.checked(k, &e, &[m]) {
                add(&mut out, k, v);
                count += 1;
                continue;
            }
        }
        if !wants("objects") || level.is_some() {
            continue;
        }
        if has_mesh(&m.shape, 0) {
            skipped.push(json!({ "id": id, "name": m.name, "reason": "It is a mesh: triangles are not written in a document. It stays in the drawing as it is." }));
            continue;
        }
        let c = d.entity(h).map(|e| &e.common);
        let layer = c.map(|c| c.layer.as_str()).filter(|l| !l.eq_ignore_ascii_case(layers3d::of(m)));
        let color = c.map(|c| c.color).filter(|c| *c != bidcad_color::Color::ByLayer).map(entry::color_json);
        objects.push(raw::written(&id, m, layer, color, &unit));
        count += 1;
    }
    for (list, v) in out {
        if !v.is_empty() {
            doc.insert(list.into(), Value::Array(v));
        }
    }
    if !objects.is_empty() {
        doc.insert("objects".into(), Value::Array(objects));
    }
    if only.is_none() && level.is_none() {
        settings(sc, &unit, &index, &mut doc);
        doc.retain(|k, _| !matches!(k.as_str(), "sun" | "site" | "render") || wants(k));
    }
    let mut r = json!({
        "document": doc, "objects": count, "skipped": skipped,
        "message": format!("{count} {}. Change what you need and send it back with model3d.apply: only the entries that change are needed.", if count == 1 { "object" } else { "objects" }),
    });
    if let (false, Some(o)) = (missing.is_empty(), r.as_object_mut()) {
        o.insert("missingMaterials".into(), json!(missing));
    }
    Ok(r)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Building as a Document", read)
            .params(
                "{units?: m|cm|mm|ft|in (default m, or ft in an imperial drawing), handles?: [..] (only these), lists?: [\"walls\", \"rooms\"] (only these), level? (only this one)} \u{2192} {document, objects (how many), skipped: [{id, name, reason}], missingMaterials?, message}. The document is the one model3d.apply takes; objects without an id show as \"#\" and their handle, which model3d.apply understands too",
            )
            .noundo(),
    ]
}
