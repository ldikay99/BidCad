//! What a record or a whole drawing from outside may put into a drawing. It is hostile input like a
//! drawing file, so [`step`] asks for what the file reader guarantees, before anybody sees the
//! result. It refuses and never repairs: a repaired drawing would not have its digest.
//!
//! **Whatever opens can be kept.** So this asks for nothing a drawing file may lack, and a test holds
//! the two together. What a damaged file may have, and the engine therefore bears, is let through
//! here too: blocks that contain themselves (drawing them has a depth and a budget), objects of two
//! blocks with the same handle, names nothing is called.
//!
//! The rest is bounded elsewhere: the length of the text and its nesting by the reader of the body,
//! what is made out of a short text by [`bidcad_doc::change`], handles and the draw order there too.
//! Only what is new is looked at, so the work follows the size of the step.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bidcad_doc::{Drawing, Entity, EntityKind, EntityStore, MAX_PICTURES, MAX_PICTURES_BYTES};
use bidcad_geom::MAX_COORD;
use serde_json::Value;

use crate::finite::is_finite;

/// The reader takes coordinates up to [`MAX_COORD`] in the object's own plane; turned into the
/// drawing they can be a little more.
const FARTHEST: f64 = 4.0 * MAX_COORD;

type Checked = std::result::Result<(), String>;

/// Whether a drawing that was `before` may become `after`. For a whole drawing `before` is
/// [`bidcad_doc::change::nothing`]. An error says what is wrong.
pub fn step(before: &Drawing, after: &Drawing) -> Checked {
    let old: HashMap<String, &EntityStore> = stores(before).collect();
    for (name, st) in stores(after) {
        let was = old.get(&name).copied();
        if was.is_some_and(|w| w.same_as(st)) {
            continue;
        }
        let shared: HashSet<usize> = was.map(|w| w.chunk_slices().map(|(key, _)| key).collect()).unwrap_or_default();
        for e in st.chunk_slices().filter(|(key, _)| !shared.contains(key)).flat_map(|(_, items)| items) {
            if was.and_then(|w| w.get(e.handle)).is_none_or(|o| !Arc::ptr_eq(o, e)) {
                object(e)?;
            }
        }
    }
    if after.layer("0").is_none() || after.layouts.is_empty() {
        return Err("something every drawing has is missing".into());
    }
    if !is_finite(&after.materials3d) {
        return Err("a material has undefined numbers".into());
    }
    let bytes = after.pictures3d.iter().fold(0usize, |a, p| a.saturating_add(p.file.bytes().len()));
    if after.pictures3d.len() > MAX_PICTURES || bytes > MAX_PICTURES_BYTES {
        return Err("it has too many pictures".into());
    }
    Ok(())
}

/// The lists of objects of a drawing, each with a name that is the same in every version of it.
fn stores(d: &Drawing) -> impl Iterator<Item = (String, &EntityStore)> {
    let layouts = d.layouts.iter().map(|l| (format!("l{}", l.name), &l.entities));
    let blocks = d.blocks.iter().map(|(k, b)| (format!("b{k}"), &b.entities));
    std::iter::once(("m".to_string(), &d.model)).chain(layouts).chain(blocks)
}

fn object(e: &Entity) -> Checked {
    let bad = |what: &str| Err(format!("object {} {what}", e.handle.hex()));
    if !is_finite(e) {
        return bad("has undefined numbers");
    }
    match &e.kind {
        // Its numbers are bounded there; a mesh would be long to go through again.
        EntityKind::Model3d(m) if bidcad_io::is_sound_model(m) => Ok(()),
        EntityKind::Model3d(_) => bad("is no 3D object a file may have"),
        // Kept as it was read.
        EntityKind::Unknown(_) => Ok(()),
        k => match serde_json::to_value(k) {
            Ok(v) if near(&v) => Ok(()),
            Ok(_) => bad("lies outside the safe range"),
            Err(_) => bad("cannot be written"),
        },
    }
}

/// Whether all points in `v` lie within the safe range.
fn near(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().all(near),
        Value::Object(o) => {
            let point = o.contains_key("x") && o.contains_key("y");
            o.iter().all(|(k, v)| match v {
                Value::Number(n) => !point || !matches!(k.as_str(), "x" | "y" | "z") || n.as_f64().is_none_or(|n| n.abs() <= FARTHEST),
                v => near(v),
            })
        }
        _ => true,
    }
}
