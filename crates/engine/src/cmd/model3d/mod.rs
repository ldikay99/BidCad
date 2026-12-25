//! 3D commands (ADR-0007): solids, building objects, services, lights, cameras, materials,
//! levels, the 3D view, queries, and import and export.
//!
//! A command that makes objects is a `build` function from JSON parameters to definitions
//! ([`Model3d`]). The same function serves the JSON form ([`make`]), the questions of the
//! step-by-step form ([`guide`]) and its preview. Every object is checked ([`check`]) before it
//! goes into the drawing, so nothing half valid is ever stored.

pub mod along;
pub(crate) mod building;
pub(crate) mod catalogue;
pub(crate) mod check;
pub(crate) mod combine;
mod describe;
pub(crate) mod document;
mod edit;
pub(crate) mod exchange3d;
pub(crate) mod follow;
mod from_plan;
mod fronts;
mod grade;
pub(crate) mod guide;
mod layers3d;
mod lights;
mod material_layers;
mod materials;
pub(super) mod measure;
mod openings;
mod opens;
mod pictures;
mod place;
pub(crate) mod plan;
pub(crate) mod profiles;
pub(crate) mod query;
pub(crate) mod render3d;
mod say;
mod scene;
mod schedule;
mod services;
pub mod size;
mod solar;
mod solids;
pub(crate) mod storeys;
pub(crate) mod tour;
mod view;
mod views;

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Entity, EntityKind, Handle, Level3d, Model3d, Shape3d, Space};
use bidcad_geom::{Mat4, Vec2, Vec3};
use serde_json::{Map, Value, json};

use bidcad_pick::{wallpath, xf};

use super::{CommandSpec, bad, point_value, refused, str_param};
use crate::{EngineError, Result, Session};
pub use guide::Memory;
/// A tour as it would be after some changes, for looking at it while something is dragged.
pub use tour::preview as tour_preview;
pub use view::{SplitView, View3dState, ViewMode};

pub fn specs() -> Vec<CommandSpec> {
    let mut v = Vec::new();
    v.extend(solids::specs());
    v.extend(profiles::specs());
    v.extend(combine::specs());
    v.extend(place::specs());
    v.extend(building::specs());
    v.extend(fronts::specs());
    v.extend(openings::specs());
    v.extend(opens::specs());
    v.extend(services::specs());
    v.extend(lights::specs());
    v.extend(materials::specs());
    v.extend(material_layers::specs());
    v.extend(pictures::specs());
    v.extend(scene::specs());
    v.extend(edit::specs());
    v.extend(from_plan::specs());
    v.extend(say::specs());
    v.extend(follow::specs());
    v.extend(storeys::specs());
    v.extend(storeys::checks::specs());
    v.extend(document::specs());
    v.extend(views::specs());
    v.extend(render3d::specs());
    v.extend(grade::specs());
    v.extend(query::specs());
    v.extend(schedule::specs());
    v.extend(exchange3d::specs());
    v.extend(view::specs());
    v.extend(tour::specs());
    v
}

/// Makes definitions from JSON parameters without touching the drawing.
pub type Build = fn(&Session, &Value) -> Result<Vec<Model3d>>;

/// Parameters every command that makes an object takes, for the docs of the commands.
macro_rules! with_common {
    ($own:literal) => {
        concat!(
            "{",
            $own,
            "; and elevation?, rotation? (degrees), name?, category?, layer?, color?, material?, parts?: {part: material}, info?: {key: text}} \u{2192} {handles, handle?, warnings?}"
        )
    };
}
pub(crate) use with_common;

// ---------- units and levels ----------

/// Drawing units in a metre.
pub fn per_metre(s: &Session) -> f64 {
    let m = s.doc().map(bidcad_scene::metres_per_unit).unwrap_or(0.001);
    if m > 0.0 && m.is_finite() { 1.0 / m } else { 1000.0 }
}

/// Whether default sizes are round in inches instead of millimetres.
pub fn imperial(s: &Session) -> bool {
    let Ok(d) = s.doc() else { return false };
    match d.header.i64("INSUNITS", 0) {
        1 | 2 | 3 | 10 => true,
        0 => d.header.i64("MEASUREMENT", 0) == 0,
        _ => false,
    }
}

/// A default length in drawing units: `mm` in metric drawings, `inch` in imperial ones.
pub fn length(s: &Session, mm: f64, inch: f64) -> f64 {
    let metres = if imperial(s) { inch * 0.0254 } else { mm * 0.001 };
    // Round away the noise of the conversion (4.499999999 -> 4.5).
    let v = metres * per_metre(s);
    let r = (v * 1e6).round() / 1e6;
    if r > 0.0 { r } else { v }
}

/// The current building level, when there is one.
pub fn current_level(s: &Session) -> Option<Level3d> {
    let sc = &s.doc().ok()?.scene3d;
    sc.levels.iter().find(|l| !sc.current_level.is_empty() && l.name.eq_ignore_ascii_case(&sc.current_level)).cloned()
}

/// The elevation new objects stand on: the current level, else the ELEVATION variable.
pub fn base_level(s: &Session) -> f64 {
    current_level(s).map(|l| l.elevation).or_else(|| s.doc().ok().map(|d| d.header.f64("ELEVATION", 0.0))).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// The height of walls and columns: the current level's, else a usual storey.
pub fn storey(s: &Session) -> f64 {
    current_level(s).map(|l| l.height).filter(|h| h.is_finite() && *h > 0.0).unwrap_or_else(|| length(s, 2700.0, 108.0))
}

/// `elevation`, else the current level.
pub fn elevation(cmd: &str, s: &Session, p: &Value) -> Result<f64> {
    Ok(num_opt(cmd, p, "elevation")?.unwrap_or_else(|| base_level(s)))
}

// ---------- parameters ----------

fn numbers(v: &Value) -> Option<Vec<f64>> {
    if let Some(a) = v.as_array() {
        return a.iter().map(Value::as_f64).collect();
    }
    if let Some(t) = v.as_str() {
        return t.split(',').map(|n| crate::units::parse_distance(n.trim())).collect();
    }
    let o = v.as_object()?;
    ["x", "y", "z"].iter().filter_map(|k| o.get(*k)).map(Value::as_f64).collect()
}

/// `[x, y, z]`, `{x, y, z}` or `"x,y,z"`; without z the point is at `z`.
pub fn pt3_value(v: &Value, z: f64) -> Option<Vec3> {
    let n = numbers(v)?;
    let p = match n.as_slice() {
        [x, y] => Vec3::new(*x, *y, z),
        [x, y, z] => Vec3::new(*x, *y, *z),
        _ => return None,
    };
    [p.x, p.y, p.z].iter().all(|v| bidcad_geom::in_range(*v)).then_some(p)
}

/// An optional 3D point; one that cannot be read is refused.
pub fn pt3_opt(cmd: &str, p: &Value, key: &str, z: f64) -> Result<Option<Vec3>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => pt3_value(v, z).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a point: [x, y] or [x, y, z]"))),
    }
}

pub fn pt3(cmd: &str, p: &Value, key: &str, z: f64) -> Result<Vec3> {
    pt3_opt(cmd, p, key, z)?.ok_or_else(|| bad(cmd, format!("`{key}` ([x, y] or [x, y, z]) is required")))
}

/// A list of 3D points.
pub fn pts3(cmd: &str, p: &Value, key: &str, z: f64) -> Result<Vec<Vec3>> {
    let a = p.get(key).and_then(Value::as_array).ok_or_else(|| bad(cmd, format!("`{key}` (a list of points) is required")))?;
    if a.len() > check::MAX_VERTICES {
        return Err(bad(cmd, format!("`{key}` has too many points: use at most {}", check::MAX_VERTICES)));
    }
    a.iter().enumerate().map(|(i, v)| pt3_value(v, z).ok_or_else(|| bad(cmd, format!("`{key}[{i}]` must be a point: [x, y] or [x, y, z]")))).collect()
}

/// An optional finite number; anything else there is refused.
pub fn num_opt(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| bidcad_geom::in_range(*x)).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

/// An optional size above zero.
pub fn size_opt(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match num_opt(cmd, p, key)? {
        Some(v) if v <= 0.0 => Err(bad(cmd, format!("`{key}` must be greater than zero"))),
        v => Ok(v),
    }
}

pub fn size_req(cmd: &str, p: &Value, key: &str) -> Result<f64> {
    size_opt(cmd, p, key)?.ok_or_else(|| bad(cmd, format!("`{key}` (a number greater than zero) is required")))
}

/// A radius given as `radius` or `diameter`.
pub fn radius(cmd: &str, p: &Value) -> Result<Option<f64>> {
    Ok(size_opt(cmd, p, "radius")?.or(size_opt(cmd, p, "diameter")?.map(|d| d / 2.0)))
}

/// An optional angle in degrees, as radians.
pub fn angle_opt(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    Ok(num_opt(cmd, p, key)?.map(f64::to_radians))
}

pub fn count_opt(cmd: &str, p: &Value, key: &str, max: u64) -> Result<Option<u64>> {
    match num_opt(cmd, p, key)? {
        None => Ok(None),
        Some(v) if v >= 1.0 && v.fract() == 0.0 && v <= max as f64 => Ok(Some(v as u64)),
        Some(_) => Err(bad(cmd, format!("`{key}` must be a whole number from 1 to {max}"))),
    }
}

pub fn flag(cmd: &str, p: &Value, key: &str, default: bool) -> Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

/// One of the values of an enum of the definitions, by its JSON name in any case.
pub fn one_of<T: serde::de::DeserializeOwned>(cmd: &str, p: &Value, key: &str, names: &[&str]) -> Result<Option<T>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let found = v.as_str().and_then(|t| names.iter().find(|n| n.eq_ignore_ascii_case(t.trim())));
    found
        .and_then(|n| serde_json::from_value(json!(n)).ok())
        .map(Some)
        .ok_or_else(|| bad(cmd, format!("`{key}` must be one of: {}", names.join(", "))))
}

/// The 3D objects a command works on: `handles`, `handle` or the selection.
pub fn models(cmd: &str, s: &Session, p: &Value) -> Result<Vec<(Handle, Model3d)>> {
    let hs = super::targets(s, p)?;
    let d = s.doc()?;
    if hs.is_empty() {
        return Err(refused(cmd, "Select one or more 3D objects first."));
    }
    let mut out = Vec::new();
    for h in &hs {
        let e = d.entity(*h).ok_or_else(|| refused(cmd, format!("There is no object {} in the drawing.", h.hex())))?;
        if let EntityKind::Model3d(m) = &e.kind {
            out.push((*h, (**m).clone()));
        }
    }
    if out.is_empty() {
        return Err(refused(cmd, "Select 3D objects: walls, solids, components. Drawings in the plan have their own commands."));
    }
    Ok(out)
}

/// The 3D object a parameter names.
pub fn model_param(cmd: &str, s: &Session, p: &Value, key: &str) -> Result<Option<(Handle, Model3d)>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let h = super::curves::handle_value(v).ok_or_else(|| bad(cmd, format!("`{key}` must be an object handle")))?;
    match s.doc()?.entity(h).map(|e| &e.kind) {
        Some(EntityKind::Model3d(m)) => Ok(Some((h, (**m).clone()))),
        Some(_) => Err(refused(cmd, "That object is not a 3D object: pick a wall, a solid or a component.")),
        None => Err(refused(cmd, format!("There is no object {} in the drawing.", h.hex()))),
    }
}

/// Every 3D object of the current space that can be seen.
pub fn visible(s: &Session) -> Vec<(Handle, Model3d)> {
    let Ok(d) = s.doc() else { return Vec::new() };
    let Some(store) = d.space(&s.space()) else { return Vec::new() };
    store
        .iter()
        .filter(|e| d.is_visible(e))
        .filter_map(|e| match &e.kind {
            EntityKind::Model3d(m) => Some((e.handle, (**m).clone())),
            _ => None,
        })
        .collect()
}

// ---------- making and changing objects ----------

/// What the common parameters say about a new object.
#[derive(Clone, Debug, Default)]
pub struct Extras {
    name: Option<String>,
    category: Option<Category3d>,
    layer: Option<String>,
    color: Option<bidcad_color::Color>,
    material: Option<String>,
    parts: BTreeMap<String, String>,
    info: BTreeMap<String, String>,
}

fn texts(cmd: &str, p: &Value, key: &str) -> Result<BTreeMap<String, String>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(BTreeMap::new()),
        Some(Value::Object(o)) => o
            .iter()
            .map(|(k, v)| {
                let t = match v {
                    Value::String(t) => t.clone(),
                    Value::Number(_) | Value::Bool(_) => v.to_string(),
                    _ => return Err(bad(cmd, format!("`{key}.{k}` must be text"))),
                };
                Ok((k.clone(), t))
            })
            .collect(),
        Some(_) => Err(bad(cmd, format!("`{key}` must be an object of names and texts"))),
    }
}

/// A colour as commands take it: a name, a number from 0 to 256 or `"#rrggbb"`.
pub fn color_value(cmd: &str, v: &Value) -> Result<bidcad_color::Color> {
    let c = match v {
        Value::String(t) => bidcad_color::Color::parse(t.trim()),
        Value::Number(n) => n.as_i64().filter(|n| (0..=256).contains(n)).and_then(|n| i16::try_from(n).ok()).map(bidcad_color::Color::from_aci),
        _ => None,
    };
    c.ok_or_else(|| bad(cmd, "`color` must be a colour name, a number from 0 to 256 or \"#rrggbb\""))
}

impl Extras {
    pub fn read(cmd: &str, p: &Value) -> Result<Extras> {
        let text = |key: &str| match p.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(t)) => Ok(Some(t.trim().to_string()).filter(|t| !t.is_empty())),
            Some(_) => Err(bad(cmd, format!("`{key}` must be text"))),
        };
        let category = match text("category")? {
            Some(t) => {
                let names = || catalogue::CATEGORIES.iter().map(|c| catalogue::category_name(*c)).collect::<Vec<_>>().join(", ");
                Some(catalogue::category(&t).ok_or_else(|| bad(cmd, format!("`category` must be one of: {}", names())))?)
            }
            None => None,
        };
        Ok(Extras {
            name: text("name")?,
            category,
            layer: text("layer")?,
            color: p.get("color").filter(|v| !v.is_null()).map(|v| color_value(cmd, v)).transpose()?,
            material: text("material")?,
            parts: texts(cmd, p, "parts")?,
            info: texts(cmd, p, "info")?,
        })
    }
}

impl Extras {
    /// The same, on `layer` when no layer was asked for.
    fn or_layer(&self, layer: &str) -> Extras {
        let own = self.layer.clone().or_else(|| Some(layer.to_string()).filter(|l| !l.is_empty()));
        Extras { layer: own, ..self.clone() }
    }
    /// Put an object on the layer and in the colour asked for.
    pub fn on_entity(&self, s: &mut Session, h: Handle) -> Result<()> {
        if self.layer.is_none() && self.color.is_none() {
            return Ok(());
        }
        let d = s.doc_mut()?;
        if let Some(l) = &self.layer {
            d.ensure_layer(l);
        }
        // The layer as the drawing spells it.
        let layer = self.layer.as_ref().and_then(|l| d.layer(l)).map(|l| l.name.clone());
        d.modify_entity(h, |e| {
            if let Some(l) = layer {
                e.common.layer = l;
            }
            if let Some(c) = self.color {
                e.common.color = c;
            }
        })?;
        Ok(())
    }
}

/// Refuse to put 3D objects on a sheet.
pub fn in_model_space(cmd: &str, s: &Session) -> Result<()> {
    if s.space() == Space::Model { Ok(()) } else { Err(refused(cmd, "3D objects belong in model space: open the Model tab first.")) }
}

/// What is wrong with a definition, as an error of `cmd`.
pub fn refuse_invalid(cmd: &str, m: &Model3d) -> Result<()> {
    check::model(m).map_err(|e| bad(cmd, e.message))
}

/// Make objects from parameters and put them in the drawing.
pub fn make(s: &mut Session, p: &Value, cmd: &str, build: Build) -> Result<Value> {
    in_model_space(cmd, s)?;
    let list = build(s, p)?;
    let extras = Extras::read(cmd, p)?;
    add_models(s, cmd, list, &extras)
}

/// Check objects and add them. The answer has `handles`, `handle` when there is one, and
/// `warnings` people should read.
pub fn add_models(s: &mut Session, cmd: &str, mut list: Vec<Model3d>, x: &Extras) -> Result<Value> {
    if list.is_empty() {
        return Err(refused(cmd, "Nothing to make: check the points and sizes."));
    }
    let mut warnings = Vec::new();
    for m in &mut list {
        if let Some(n) = &x.name {
            m.name.clone_from(n);
        }
        if let Some(c) = x.category {
            m.category = c;
        }
        if let Some(t) = &x.material {
            m.material.clone_from(t);
        }
        m.parts.extend(x.parts.clone());
        m.info.extend(x.info.clone());
        complete(s, m);
        warnings.extend(warn_material(s, m));
        refuse_invalid(cmd, m)?;
    }
    warnings.sort();
    warnings.dedup();
    let mut handles = Vec::with_capacity(list.len());
    for m in list {
        let h = s.add_entity(EntityKind::Model3d(Box::new(m)))?;
        x.on_entity(s, h)?;
        handles.push(h.hex());
    }
    let mut r = json!({ "handles": handles });
    if let ([only], Some(o)) = (handles.as_slice(), r.as_object_mut()) {
        o.insert("handle".into(), json!(only));
    }
    if let (false, Some(o)) = (warnings.is_empty(), r.as_object_mut()) {
        o.insert("message".into(), json!(warnings.join(" ")));
        o.insert("warnings".into(), json!(warnings));
    }
    Ok(r)
}

/// Fill in what a definition leaves to the library: every size of a component, in drawing units,
/// its name and its category.
pub fn complete(s: &Session, m: &mut Model3d) {
    if let Shape3d::Component { id, params } = &mut m.shape {
        if let Some(c) = catalogue::component(id) {
            *id = c.id.to_string();
            if m.name.is_empty() {
                m.name = c.name.to_string();
            }
            if m.category == Category3d::Generic {
                m.category = c.category;
            }
        }
        *params = catalogue::complete_params(id, params, per_metre(s));
    }
}

fn warn_material(s: &Session, m: &Model3d) -> Vec<String> {
    let Ok(d) = s.doc() else { return Vec::new() };
    let named = std::iter::once(&m.material).chain(m.parts.values());
    named
        .filter(|n| !catalogue::material_known(d, n))
        .map(|n| format!("There is no material \"{n}\" yet: the object shows in a plain colour until you create it."))
        .collect()
}

/// Replace the definition of an object of the drawing after checking it.
pub fn replace(s: &mut Session, cmd: &str, h: Handle, m: Model3d) -> Result<()> {
    unlocked(cmd, s, h)?;
    refuse_invalid(cmd, &m)?;
    let e = s.doc()?.entity(h).map(|e| Entity { kind: EntityKind::Model3d(Box::new(m)), ..(**e).clone() });
    let e = e.ok_or_else(|| refused(cmd, format!("There is no object {} in the drawing.", h.hex())))?;
    s.doc()?.check_range(&e)?;
    s.doc_mut()?.modify_entity(h, |old| *old = e)?;
    Ok(())
}

pub fn unlocked(cmd: &str, s: &Session, h: Handle) -> Result<()> {
    if super::curves::is_locked(s, h) {
        return Err(refused(cmd, "That object is on a locked layer: unlock the layer to change it."));
    }
    Ok(())
}

/// Change several objects at once with one function; the answer lists their handles.
pub fn change(s: &mut Session, cmd: &str, list: Vec<(Handle, Model3d)>, mut f: impl FnMut(&mut Model3d) -> Result<()>) -> Result<Value> {
    let mut out = Vec::with_capacity(list.len());
    for (h, mut m) in list {
        f(&mut m)?;
        replace(s, cmd, h, m)?;
        out.push(h.hex());
    }
    Ok(json!({ "handles": out }))
}

/// Whether the 2D objects solids are made from are deleted: `keep`, else the DELOBJ variable
/// (0 keeps everything, any other value deletes the profiles; the default keeps them).
pub fn deletes_sources(cmd: &str, s: &Session, p: &Value) -> Result<bool> {
    let by_variable = s.doc()?.header.i64("DELOBJ", 0) != 0;
    Ok(!flag(cmd, p, "keep", !by_variable)?)
}

/// Delete the objects a solid was made from.
pub fn delete_sources(s: &mut Session, cmd: &str, hs: &[Handle]) -> Result<()> {
    for h in hs {
        unlocked(cmd, s, *h)?;
        s.doc_mut()?.remove_entity(*h);
    }
    Ok(())
}

/// A definition standing at `at`, turned by the `rotation` parameter.
pub fn standing(cmd: &str, p: &Value, at: Vec3, mut m: Model3d) -> Result<Model3d> {
    m.placement = upright_at(at, angle_opt(cmd, p, "rotation")?.unwrap_or(0.0)).mul(&m.placement);
    Ok(m)
}

/// Turned by `angle` in the plan and moved to `at`.
pub fn upright_at(at: Vec3, angle: f64) -> Mat4 {
    xf::translate(at).mul(&xf::rotate_about(Vec3::ZERO, Vec3::Z, angle))
}

/// `at` in the plan, for commands that work from a picked place.
pub fn pick(cmd: &str, p: &Value, key: &str) -> Result<Option<Vec2>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => point_value(v)
            .or_else(|| pt3_value(v, 0.0).map(Vec3::xy))
            .filter(|p| bidcad_geom::in_range(p.x) && bidcad_geom::in_range(p.y))
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a point: [x, y]"))),
    }
}

/// `p` with one more entry, for commands built on others.
pub fn with(p: &Value, key: &str, v: Value) -> Value {
    let mut o = p.as_object().cloned().unwrap_or_else(Map::new);
    o.insert(key.into(), v);
    Value::Object(o)
}

pub fn text_param<'a>(cmd: &str, p: &'a Value, key: &str) -> Result<&'a str> {
    str_param(p, key).map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad(cmd, format!("`{key}` (text) is required")))
}

pub fn point_json(p: Vec3) -> Value {
    json!([p.x, p.y, p.z])
}

/// Why a grip of a 3D object cannot go where it was dragged.
pub fn cannot_stretch(cmd: &str) -> EngineError {
    refused(cmd, "It cannot go there: the outline would cross itself, or a door, window or opening would no longer fit in its wall.")
}
