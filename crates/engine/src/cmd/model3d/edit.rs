//! The general way to make and change 3D objects, for property panels and programs: whole
//! definitions in, whole definitions or patches out, every problem named by its field.

use bidcad_doc::Model3d;
use serde_json::{Map, Value, json};

use super::check::{self, Problem};
use super::{Extras, angle_opt, complete, in_model_space, models, num_opt, pt3_opt, replace, upright_at, xf};
use crate::cmd::{CommandSpec, bad, find_command, refused};
use crate::{Result, Session};

/// Fields of an object that are not part of its definition.
pub const EXTRA: &[&str] = &["at", "rotation", "elevation", "layer", "color"];

/// JSON merge patch: objects merge, null removes, anything else replaces.
pub fn merge(into: &mut Value, patch: &Value, depth: usize) {
    let (Some(o), Some(p)) = (into.as_object_mut(), patch.as_object()) else {
        *into = patch.clone();
        return;
    };
    for (k, v) in p {
        if v.is_null() {
            o.remove(k);
        } else if v.is_object() && depth < 128 {
            merge(o.entry(k.clone()).or_insert_with(|| Value::Object(Map::new())), v, depth + 1);
        } else {
            o.insert(k.clone(), v.clone());
        }
    }
}

/// [`merge`] into the fields of an object.
pub fn merge_map(into: &mut Map<String, Value>, patch: &Value) {
    let mut v = Value::Object(std::mem::take(into));
    merge(&mut v, patch, 0);
    if let Value::Object(o) = v {
        *into = o;
    }
}

/// Where an object goes and which way it faces, from the extra fields.
pub fn position(cmd: &str, s: &Session, p: &Value, m: &mut Model3d, new: bool) -> Result<()> {
    let base = num_opt(cmd, p, "elevation")?;
    let o = m.origin();
    let at = pt3_opt(cmd, p, "at", base.unwrap_or(if new { super::base_level(s) } else { o.z }))?;
    let turn = angle_opt(cmd, p, "rotation")?;
    if let Some(a) = turn {
        // To this direction, whatever it was before.
        let by = if new { a } else { a - xf::heading(&m.placement) };
        m.placement = xf::rotate_about(o, bidcad_geom::Vec3::Z, by).mul(&m.placement);
    }
    let to = at.or(base.filter(|_| !new).map(|z| bidcad_geom::Vec3::new(o.x, o.y, z)));
    if let Some(t) = to {
        m.placement = xf::translate(t - m.origin()).mul(&m.placement);
    } else if new && p.get("placement").is_none() {
        m.placement = upright_at(bidcad_geom::Vec3::new(0.0, 0.0, base.unwrap_or_else(|| super::base_level(s))), 0.0).mul(&m.placement);
    }
    Ok(())
}

/// A definition with a patch over it.
pub fn patched(cmd: &str, s: &Session, m: &Model3d, patch: &Value) -> std::result::Result<Model3d, Vec<Problem>> {
    let mut n = patched_in(cmd, s, m, patch)?;
    complete(s, &mut n);
    check::model(&n).map_err(|e| vec![e])?;
    Ok(n)
}

/// The same in whatever unit the definition is written: the library fills in nothing.
pub fn patched_in(cmd: &str, s: &Session, m: &Model3d, patch: &Value) -> std::result::Result<Model3d, Vec<Problem>> {
    let mut v = serde_json::to_value(m).unwrap_or_default();
    let mut patch = patch.clone();
    let other_kind = |a: &Value, b: &Value| matches!((a.pointer("/shape/type"), b.pointer("/shape/type")), (Some(a), Some(b)) if a != b);
    // Another kind of shape has other fields: nothing of the old one stays.
    if other_kind(&v, &patch) {
        v.as_object_mut().map(|o| o.remove("shape"));
    }
    let at: Map<String, Value> = EXTRA.iter().filter_map(|k| Some(((*k).to_string(), patch.as_object_mut()?.remove(*k)?))).collect();
    if patch.pointer("/shape").is_some_and(Value::is_null) {
        return Err(vec![Problem::new("shape", "An object cannot be without a shape.")]);
    }
    merge(&mut v, &patch, 0);
    let mut n = check::read(&v, &[])?;
    position(cmd, s, &Value::Object(at), &mut n, false).map_err(|e| vec![Problem::new("at", crate::as_sentence(&e.reprompt_message()))])?;
    Ok(n)
}

fn sentence(p: &[Problem]) -> String {
    let one = |p: &Problem| if p.path.is_empty() { p.message.clone() } else { format!("{}: {}", p.path, p.message) };
    p.iter().take(5).map(one).collect::<Vec<_>>().join(" ")
}

fn run_set(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.set";
    let list = models(cmd, s, p)?;
    let patch = p.get("patch").filter(|v| v.is_object()).ok_or_else(|| bad(cmd, "`patch` (an object with the fields to change) is required"))?;
    let extras = Extras::read(cmd, &json!({ "layer": patch.get("layer"), "color": patch.get("color") }))?;
    let mut out = Vec::with_capacity(list.len());
    for (h, m) in list {
        let n = patched(cmd, s, &m, patch).map_err(|e| {
            let text = sentence(&e);
            refused(cmd, text)
        })?;
        replace(s, cmd, h, n)?;
        extras.on_entity(s, h)?;
        out.push(h.hex());
    }
    Ok(json!({ "handles": out }))
}

/// Most objects added at once.
const MAX_OBJECTS: usize = 50_000;
/// Commands an entry of `objects` may name.
const MAKERS: &[&str] = &[
    "box",
    "wedge",
    "cylinder",
    "cone",
    "pyramid",
    "sphere",
    "torus",
    "extrude",
    "revolve",
    "sweep",
    "loft",
    "wall",
    "floor",
    "ceiling",
    "roof",
    "stair",
    "railing",
    "column",
    "beam",
    "footing",
    "component",
    "door",
    "window",
    "opening",
    "pipe",
    "duct",
    "cable",
    "light",
    "camera",
    "text3d",
    "building",
    "material.new",
    "level.new",
];

/// `"#3"` anywhere in the parameters: the handle the entry number 3 (from 0) made.
fn resolve(v: &mut Value, made: &[Value], depth: usize) -> std::result::Result<(), String> {
    match v {
        Value::String(t)
            if t.len() < 8 && t.strip_prefix('#').is_some_and(|n| !n.is_empty() && n.len() < 6 && n.bytes().all(|b| b.is_ascii_digit())) =>
        {
            let i: usize = t.trim_start_matches('#').parse().unwrap_or(usize::MAX);
            match made.get(i) {
                Some(h) if !h.is_null() => *v = h.clone(),
                _ => return Err(format!("{t} must be the number of an earlier object that was made.")),
            }
        }
        Value::Array(a) if depth < 64 => a.iter_mut().try_for_each(|x| resolve(x, made, depth + 1))?,
        // Colours are written with # too.
        Value::Object(o) if depth < 64 => {
            o.iter_mut().filter(|(k, _)| !k.to_ascii_lowercase().contains("color")).try_for_each(|(_, x)| resolve(x, made, depth + 1))?;
        }
        _ => {}
    }
    Ok(())
}

fn add_one(s: &mut Session, item: &Value, made: &[Value]) -> std::result::Result<Vec<String>, Vec<Problem>> {
    let cmd = "model3d.add";
    let one = |e: crate::EngineError, at: &str| vec![Problem::new(at, crate::as_sentence(&e.reprompt_message()))];
    if let Some(name) = item.get("command") {
        let id = name
            .as_str()
            .filter(|n| MAKERS.contains(n))
            .ok_or_else(|| vec![Problem::new("command", format!("`command` must be one of: {}.", MAKERS.join(", ")))])?;
        let mut params = item.get("params").cloned().unwrap_or_else(|| json!({}));
        resolve(&mut params, made, 0).map_err(|e| vec![Problem::new("params", e)])?;
        let spec = find_command(id).ok_or_else(|| vec![Problem::new("command", "This command does not exist.")])?;
        let r = (spec.run)(s, &params).map_err(|e| one(e, "params"))?;
        let list = r.get("handles").and_then(Value::as_array).cloned().unwrap_or_default();
        return Ok(list.iter().filter_map(|h| h.as_str().map(str::to_string)).collect());
    }
    let mut m = check::read(item, EXTRA)?;
    position(cmd, s, item, &mut m, true).map_err(|e| one(e, "at"))?;
    complete(s, &mut m);
    let extras = Extras::read(cmd, &json!({ "layer": item.get("layer"), "color": item.get("color") }))
        .map_err(|e| one(e, if item.get("color").is_some() { "color" } else { "layer" }))?;
    check::model(&m).map_err(|e| vec![e])?;
    let r = super::add_models(s, cmd, vec![m], &extras).map_err(|e| one(e, ""))?;
    Ok(r.get("handle").and_then(Value::as_str).map(|h| vec![h.to_string()]).unwrap_or_default())
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.add";
    in_model_space(cmd, s)?;
    let list = p.get("objects").and_then(Value::as_array).ok_or_else(|| {
        refused(cmd, "Give the `objects` to add, for example {\"objects\": [{\"shape\": {\"type\": \"box\", \"size\": [1, 1, 1]}, \"at\": [0, 0]}]}.")
    })?;
    if list.len() > MAX_OBJECTS {
        return Err(refused(cmd, format!("Add at most {MAX_OBJECTS} objects at once.")));
    }
    let all_or_none = super::flag(cmd, p, "allOrNone", false)?;
    let start = s.state().ok().map(|st| st.doc.clone());
    let (mut made, mut problems, mut count) = (Vec::with_capacity(list.len()), Vec::new(), 0);
    let mut every = Vec::new();
    for (i, item) in list.iter().enumerate() {
        // Only commands can fail half way: definitions are checked before anything changes.
        let before = if item.get("command").is_some() { s.state().ok().map(|st| st.doc.clone()) } else { None };
        match add_one(s, item, &made) {
            Ok(hs) => {
                count += 1;
                made.push(json!(hs.first()));
                every.extend(hs);
            }
            Err(e) => {
                // An entry that failed half way leaves nothing behind.
                if let (Some(d), Ok(st)) = (before, s.state_mut()) {
                    st.doc = d;
                }
                made.push(Value::Null);
                problems.extend(e.into_iter().map(|e| {
                    let mut v = e.json();
                    if let Some(o) = v.as_object_mut() {
                        o.insert("index".into(), json!(i));
                    }
                    v
                }));
            }
        }
    }
    if all_or_none && !problems.is_empty() {
        if let (Some(d), Ok(st)) = (start, s.state_mut()) {
            st.doc = d;
        }
        count = 0;
        every.clear();
        made.iter_mut().for_each(|h| *h = Value::Null);
    }
    let failed = list.len() - count;
    let message = match failed {
        0 => format!("{count} added."),
        _ if all_or_none => "Nothing was added: correct the problems and try again.".to_string(),
        n => format!("{count} added, {n} left out: see the problems."),
    };
    Ok(json!({ "handles": made, "all": every, "added": count, "problems": problems, "message": message }))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("model3d.add", "Add 3D Objects", run_add).params(
            "{objects: [{name?, category?, shape: {type, ...}, at?: [x, y, z?] | placement?, rotation? (degrees), elevation?, material?, parts?, info?, layer?, color?} | {command: \"wall\", params: {...}}], allOrNone?} → {handles (one or null for each), all, added, problems: [{index, path, message}]}. Points may be [x, y] or [x, y, z] and wall points [x, y, bulge]; \"#0\" in params stands for the handle of entry 0; angles inside `shape` are in radians",
        ),
        CommandSpec::new("model3d.set", "Change 3D Objects", run_set).params(
            "{handle | handles, patch: {name?, category?, shape?: {any of its fields}, at?, rotation? (degrees), elevation?, placement?, material?, parts?, info?, layer?, color?}} (a JSON merge patch: null removes, lists are replaced whole; angles inside `shape` in radians)",
        ),
    ]
}
