//! The one place the 3D commands ask the scene crate for its libraries: ready-made components,
//! built-in materials and baked pattern images.

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Drawing, Material3d};
use bidcad_geom::Vec3;
use bidcad_io::model3d::{BakedTextures, Image};
use bidcad_scene::components::{Component, catalogue};
use serde_json::{Value, json};

/// The parameters that set the size of a component: along its back, from back to front, and up.
pub const SIDES: [&str; 3] = ["w", "d", "h"];

/// The library component called `id`, in any case.
pub fn component(id: &str) -> Option<&'static Component> {
    catalogue().iter().find(|c| c.id.eq_ignore_ascii_case(id.trim()))
}

/// Ids close to what was typed, for messages.
pub fn similar(id: &str) -> Vec<&'static str> {
    let word = id.trim().to_ascii_lowercase();
    let first = word.split(['.', ' ', '-', '_']).next().unwrap_or_default();
    let near = |c: &&Component| !first.is_empty() && (c.id.contains(first) || c.name.to_ascii_lowercase().contains(first));
    catalogue().iter().filter(near).map(|c| c.id).take(6).collect()
}

/// Every parameter of a component in drawing units (`per_metre` of them in a metre): the ones
/// given, and the listed default for the rest.
pub fn complete_params(id: &str, given: &BTreeMap<String, f64>, per_metre: f64) -> BTreeMap<String, f64> {
    let mut all: BTreeMap<String, f64> = component(id)
        .map(|c| c.params.iter().map(|(k, v)| ((*k).to_string(), if Component::is_length(k) { v * per_metre } else { *v })).collect())
        .unwrap_or_default();
    all.extend(given.iter().map(|(k, v)| (k.clone(), *v)));
    all
}

/// A catalogue entry for listings, with lengths in drawing units.
pub fn component_json(c: &Component, per_metre: f64) -> Value {
    let params: BTreeMap<String, f64> = complete_params(c.id, &BTreeMap::new(), per_metre);
    let size: Vec<f64> = SIDES.iter().filter_map(|k| params.get(*k).copied()).collect();
    json!({ "id": c.id, "name": c.name, "category": c.category, "group": c.group, "size": size, "params": params })
}

/// Components that hang down from their insertion point instead of standing on it.
pub fn hangs(id: &str) -> bool {
    matches!(
        id,
        "lamp.pendant"
            | "lamp.chandelier"
            | "lamp.ceiling"
            | "lamp.downlight"
            | "lamp.linear"
            | "diffuser.supply"
            | "grille.return"
            | "fan.exhaust"
            | "smoke.alarm"
    )
}

/// Width, depth and height a component takes with these parameters. The commands store every
/// size, so the fallback (the listed size, in metres) only shows for objects made elsewhere.
pub fn component_size(id: &str, params: &BTreeMap<String, f64>) -> Vec3 {
    let made = component(id);
    let side = |key: &str| {
        let given = params.get(key).copied().filter(|v| v.is_finite() && *v > 0.0);
        given.or_else(|| made.and_then(|c| c.default(key))).unwrap_or(0.5)
    };
    Vec3::new(side("w"), side("d"), side("h"))
}

/// The built-in materials.
pub fn library_materials() -> &'static [Material3d] {
    static ALL: std::sync::LazyLock<Vec<Material3d>> = std::sync::LazyLock::new(bidcad_scene::library::materials);
    &ALL
}

/// Pixels along a side of the pattern images of exported files, unless asked otherwise.
pub const TEXTURE_PIXELS: u32 = 512;

/// The images of a material's pattern for exported files; `None` for a plain one.
pub fn bake(m: &Material3d, pixels: u32) -> Option<BakedTextures> {
    if m.pattern == bidcad_doc::Pattern3d::None {
        return None;
    }
    let b = bidcad_scene::pattern::bake(m, pixels);
    let image = |rgba: Vec<u8>| Some(Image { width: b.width, height: b.height, rgba }).filter(Image::is_valid);
    let size = [b.size[0] as f32, b.size[1] as f32];
    Some(BakedTextures { color: image(b.base_color), normal: image(b.normal), surface: image(b.roughness_metallic), size })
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
