//! The one place the 3D commands ask the scene crate for its libraries: ready-made components,
//! built-in materials and baked pattern images.

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Drawing, Material3d};
use bidcad_io::model3d::{BakedTextures, Image, PicturePlace};
pub use bidcad_pick::component::{SIDES, complete_params, find as component, hangs, size as component_size};
use bidcad_scene::components::{Component, catalogue};
use serde_json::{Value, json};

/// Ids close to what was typed, for messages.
pub fn similar(id: &str) -> Vec<&'static str> {
    let word = id.trim().to_ascii_lowercase();
    let first = word.split(['.', ' ', '-', '_']).next().unwrap_or_default();
    let near = |c: &&Component| !first.is_empty() && (c.id.contains(first) || c.name.to_ascii_lowercase().contains(first));
    catalogue().iter().filter(near).map(|c| c.id).take(6).collect()
}

/// A catalogue entry for listings, with lengths in drawing units.
pub fn component_json(c: &Component, per_metre: f64) -> Value {
    let params: BTreeMap<String, f64> = complete_params(c.id, &BTreeMap::new(), per_metre);
    let size: Vec<f64> = SIDES.iter().filter_map(|k| params.get(*k).copied()).collect();
    let choices: BTreeMap<&str, &[&str]> = c.params.iter().map(|(k, _)| (*k, c.choices(k))).filter(|(_, w)| !w.is_empty()).collect();
    let mut o = json!({ "id": c.id, "name": c.name, "category": c.category, "group": c.group, "size": size, "params": params });
    let Some(all) = o.as_object_mut() else { return o };
    if !choices.is_empty() {
        all.insert("choices".into(), json!(choices));
    }
    let opens = opens(c, &BTreeMap::new());
    if !opens.is_empty() {
        all.insert("opens".into(), json!(opens));
    }
    o
}

/// What opens or is switched in a component with these parameters (metres), by name and in the
/// order of `model3d.parts`; each name once.
pub fn opens(c: &Component, params: &BTreeMap<String, f64>) -> Vec<&'static str> {
    let mut names = Vec::new();
    for m in if c.opens() { bidcad_scene::components::movers(c.id, params) } else { Vec::new() } {
        if !names.contains(&m.name) {
            names.push(m.name);
        }
    }
    names
}

/// The number of a component's parameter: a number, or a word when it is a choice. The error lists
/// what it takes.
pub fn param_value(c: &Component, key: &str, v: &Value) -> std::result::Result<f64, String> {
    let words = c.choices(key);
    match v {
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::String(t) => c.choice(key, t),
        v => v.as_f64(),
    }
    .ok_or_else(|| if words.is_empty() { "a number".into() } else { format!("one of: {}", words.join(", ")) })
}

/// The component and its numbers with lengths in metres. `per_metre`: drawing units in a metre.
fn in_metres(m: &bidcad_doc::Model3d, per_metre: f64) -> Option<(&str, BTreeMap<String, f64>)> {
    let bidcad_doc::Shape3d::Component { id, params } = &m.shape else { return None };
    Some((id, params.iter().map(|(k, v)| (k.clone(), if Component::is_length(k) { v / per_metre } else { *v })).collect()))
}

/// How high one sits on this object over where it stands, when it is a seat of the library.
/// `per_metre`: drawing units in a metre.
pub fn seat(m: &bidcad_doc::Model3d, per_metre: f64) -> Option<f64> {
    let (id, metres) = in_metres(m, per_metre)?;
    bidcad_scene::components::seat(id, &metres).map(|z| z * per_metre)
}

/// Why this component of the library can't be drawn: one of its numbers is out of its limits.
pub fn fault(m: &bidcad_doc::Model3d, per_metre: f64) -> Option<String> {
    let (id, metres) = in_metres(m, per_metre)?;
    bidcad_scene::components::fault(id, &metres)
}

/// The built-in materials.
pub fn library_materials() -> &'static [Material3d] {
    static ALL: std::sync::LazyLock<Vec<Material3d>> = std::sync::LazyLock::new(bidcad_scene::library::materials);
    &ALL
}

/// Pixels along a side of the pattern images of exported files, unless asked otherwise.
pub const TEXTURE_PIXELS: u32 = 512;

/// The images of a material's pattern or picture for exported files; `None` for a plain one. A
/// picture has twice as many pixels along a side.
pub fn bake(m: &Material3d, pixels: u32) -> Option<BakedTextures> {
    if let Some(p) = bidcad_scene::picture::print(m, pixels.saturating_mul(2)) {
        let image = |rgba: Vec<u8>| Image { width: p.width, height: p.height, rgba };
        let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        return Some(BakedTextures {
            color: Some(image(p.color)),
            normal: None,
            surface: Some(Image { width: 1, height: 1, rgba: vec![255, part(p.roughness), part(p.metallic), 255] }),
            size: [1.0, 1.0],
            glow: p.light.map(|l| (image(l), p.strength)),
            picture: Some(PicturePlace { map: p.place, repeat: p.repeat }),
        });
    }
    if m.pattern == bidcad_doc::Pattern3d::None {
        return None;
    }
    let b = bidcad_io::model3d::bake_pattern(m, pixels);
    let image = |rgba: Vec<u8>| Some(Image { width: b.width, height: b.height, rgba }).filter(Image::is_valid);
    let size = [b.size[0] as f32, b.size[1] as f32];
    Some(BakedTextures { color: image(b.base_color), normal: image(b.normal), surface: image(b.roughness_metallic), size, glow: None, picture: None })
}

/// The material called `name`: the drawing's own, else the library's.
pub fn material(d: &Drawing, name: &str) -> Option<Material3d> {
    let same = |m: &&Material3d| m.name.eq_ignore_ascii_case(name.trim());
    d.materials3d.iter().find(same).cloned().or_else(|| library_materials().iter().find(same).cloned())
}

/// Whether an object may name this material (nothing: the colour of its layer).
pub fn material_known(d: &Drawing, name: &str) -> bool {
    name.trim().is_empty() || material(d, name).is_some()
}

/// A category by its JSON name, in any case (`"coldWater"`, `"cold water"`).
pub fn category(name: &str) -> Option<Category3d> {
    let plain: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    CATEGORIES.iter().copied().find(|c| category_name(*c).to_ascii_lowercase() == plain)
}

pub fn category_name(c: Category3d) -> String {
    serde_json::to_value(c).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

pub const CATEGORIES: [Category3d; 29] = [
    Category3d::Generic,
    Category3d::Wall,
    Category3d::Floor,
    Category3d::Ceiling,
    Category3d::Roof,
    Category3d::Door,
    Category3d::Window,
    Category3d::Stair,
    Category3d::Railing,
    Category3d::Structure,
    Category3d::Foundation,
    Category3d::Furniture,
    Category3d::Fixture,
    Category3d::Appliance,
    Category3d::Lighting,
    Category3d::ColdWater,
    Category3d::HotWater,
    Category3d::Drainage,
    Category3d::Vent,
    Category3d::Gas,
    Category3d::SupplyAir,
    Category3d::ReturnAir,
    Category3d::ExhaustAir,
    Category3d::Electrical,
    Category3d::Data,
    Category3d::Site,
    Category3d::Vegetation,
    Category3d::Vehicle,
    Category3d::Decoration,
];
