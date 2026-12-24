//! Materials of the drawing: create, change, delete, and give to objects or to their parts.

use bidcad_doc::{EntityKind, Material3d};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide, objects};
use super::{catalogue, check, describe, material_layers, models, pictures, text_param};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

/// A colour as sRGB from 0 to 1: `"#rrggbb"`, a colour name, a colour number or `[r, g, b]`.
pub fn srgb(cmd: &str, key: &str, v: &Value) -> Result<[f32; 3]> {
    if let Some(a) = v.as_array() {
        let n: Option<Vec<f32>> = a.iter().map(|v| v.as_f64().filter(|v| (0.0..=1.0).contains(v)).map(|v| v as f32)).collect();
        if let Some([r, g, b]) = n.as_deref() {
            return Ok([*r, *g, *b]);
        }
        return Err(bad(cmd, format!("`{key}` must be [red, green, blue], each from 0 to 1")));
    }
    let c =
        super::color_value(cmd, v).map_err(|_| bad(cmd, format!("`{key}` must be a colour name, \"#rrggbb\" or [red, green, blue] from 0 to 1")))?;
    let bidcad_color::Rgb(r, g, b) = c.resolve(bidcad_color::Color::Index(7), bidcad_color::Color::Index(7));
    Ok([r, g, b].map(|v| f32::from(v) / 255.0))
}

const FIELDS: &[&str] = &[
    "name",
    "color",
    "color2",
    "roughness",
    "metallic",
    "opacity",
    "transmission",
    "ior",
    "clearcoat",
    "emission",
    "emissionStrength",
    "pattern",
    "patternSize",
    "bump",
    "sheen",
    "anisotropy",
    "thin",
    "coatRoughness",
    "iridescence",
    "layers",
];
const PATTERNS: &[&str] =
    &["none", "woodPlanks", "woodGrain", "tiles", "bricks", "marble", "concrete", "plaster", "fabric", "grass", "gravel", "water", "brushed"];

/// `m` with the fields of `p` over it, checked.
pub fn over(cmd: &str, m: &Material3d, p: &Value) -> Result<Material3d> {
    let mut v = serde_json::to_value(m).unwrap_or_default();
    let (Some(o), Some(fields)) = (v.as_object_mut(), p.as_object()) else { return Err(bad(cmd, "Give the fields of the material as an object.")) };
    for (k, x) in fields.iter().filter(|(_, x)| !x.is_null()) {
        let x = match k.as_str() {
            "color" | "color2" | "emission" => json!(srgb(cmd, k, x)?),
            "pattern" => {
                let t = x.as_str().and_then(|t| PATTERNS.iter().find(|n| n.eq_ignore_ascii_case(t.trim())));
                json!(t.ok_or_else(|| bad(cmd, format!("`pattern` must be one of: {}", PATTERNS.join(", "))))?)
            }
            "patternSize" if x.is_number() => json!([x, x]),
            "layers" => json!(material_layers::list(cmd, x)?),
            "name" => json!(x.as_str().map(str::trim).ok_or_else(|| bad(cmd, "`name` must be text"))?),
            k if FIELDS.contains(&k) => x.clone(),
            _ => return Err(bad(cmd, format!("There is no field `{k}` in a material: use {}.", FIELDS.join(", ")))),
        };
        o.insert(k.clone(), x);
        if serde_json::from_value::<Material3d>(Value::Object(o.clone())).is_err() {
            return Err(bad(
                cmd,
                if k == "patternSize" {
                    "`patternSize` must be a number or [across, along], in metres".into()
                } else {
                    format!("`{k}` must be a number")
                },
            ));
        }
    }
    let m: Material3d = serde_json::from_value(v).map_err(|_| bad(cmd, "The material has a value that cannot be read."))?;
    check::material(&m).map_err(|e| bad(cmd, format!("`{}`: {}", e.path, e.message)))?;
    Ok(m)
}

/// The parameters without the ones that are about the command itself.
fn fields(p: &Value, drop: &[&str]) -> Value {
    let mut o = p.as_object().cloned().unwrap_or_else(Map::new);
    o.retain(|k, _| !drop.contains(&k.as_str()));
    Value::Object(o)
}

fn find(s: &Session, name: &str) -> Result<Option<usize>> {
    Ok(s.doc()?.materials3d.iter().position(|m| m.name.eq_ignore_ascii_case(name.trim())))
}

/// The material called `name`, of the drawing or of the library.
pub fn known(s: &Session, cmd: &str, name: &str) -> Result<Material3d> {
    catalogue::material(s.doc()?, name).ok_or_else(|| refused(cmd, format!("There is no material \"{name}\": model3d.materials lists them.")))
}

/// Put `m` in the place of the drawing's material of that name, or add it.
pub fn keep(s: &mut Session, m: Material3d) -> Result<()> {
    let at = find(s, &m.name)?;
    if at.is_none() && s.doc()?.materials3d.len() >= MAX_MATERIALS {
        return Err(refused("material", format!("A drawing can have at most {MAX_MATERIALS} materials.")));
    }
    let list = &mut s.doc_mut()?.materials3d;
    match at.and_then(|i| list.get_mut(i)) {
        Some(slot) => *slot = m,
        None => list.push(m),
    }
    Ok(())
}

/// The start of a material given by words.
fn from_words(p: &Value) -> Option<Material3d> {
    let t = str_param(p, "describe").map(str::trim).filter(|t| !t.is_empty())?;
    Some(describe::describe(t).material)
}

const MAX_MATERIALS: usize = 10_000;

fn run_new(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.new";
    let name = text_param(cmd, p, "name")?;
    if find(s, name)?.is_some() {
        return Err(refused(cmd, format!("There is already a material called \"{name}\": choose another name, or change that one.")));
    }
    if s.doc()?.materials3d.len() >= MAX_MATERIALS {
        return Err(refused(cmd, format!("A drawing can have at most {MAX_MATERIALS} materials.")));
    }
    // `like` starts from another material, of the drawing or of the library.
    let start = match str_param(p, "like").map(str::trim).filter(|t| !t.is_empty()) {
        Some(l) => catalogue::material(s.doc()?, l)
            .ok_or_else(|| refused(cmd, format!("There is no material \"{l}\" to start from: model3d.materials lists them.")))?,
        None => from_words(p).unwrap_or_default(),
    };
    let m = over(cmd, &start, &fields(p, &["like", "describe"]))?;
    pictures::known(s.doc()?, cmd, &m.layers)?;
    let r = json!({ "material": &m });
    s.doc_mut()?.materials3d.push(m);
    Ok(r)
}

/// Every use of a material name in the drawing.
fn rename_uses(s: &mut Session, from: &str, to: &str) -> Result<usize> {
    let same = |t: &str| t.eq_ignore_ascii_case(from);
    let d = s.doc_mut()?;
    let mut spaces = vec![bidcad_doc::Space::Model];
    spaces.extend(d.layouts.iter().map(|l| bidcad_doc::Space::Paper(l.name.clone())));
    let mut n = 0;
    for sp in spaces {
        let Some(store) = d.space_mut(&sp) else { continue };
        let uses = |k: &EntityKind| matches!(k, EntityKind::Model3d(m) if same(&m.material) || m.parts.values().any(|v| same(v)));
        let hs: Vec<_> = store.iter().filter(|e| uses(&e.kind)).map(|e| e.handle).collect();
        n += hs.len();
        for h in hs {
            store.modify(h, |e| {
                if let EntityKind::Model3d(m) = &mut e.kind {
                    if same(&m.material) {
                        m.material = to.to_string();
                    }
                    m.parts.values_mut().filter(|v| same(v)).for_each(|v| *v = to.to_string());
                }
            });
        }
    }
    if same(&d.scene3d.ground_material) {
        d.scene3d.ground_material = to.to_string();
    }
    Ok(n)
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.edit";
    let name = text_param(cmd, p, "name")?.to_string();
    let mut patch = fields(p, &["name", "rename", "describe"]);
    if let (Some(n), Some(o)) = (p.get("rename").filter(|v| !v.is_null()), patch.as_object_mut()) {
        o.insert("name".into(), n.clone());
    }
    let (at, old) = match find(s, &name)? {
        Some(i) => (Some(i), s.doc()?.materials3d.get(i).cloned().unwrap_or_default()),
        // One of the library becomes the drawing's own when it is changed.
        None => (
            None,
            catalogue::material(s.doc()?, &name)
                .ok_or_else(|| refused(cmd, format!("There is no material \"{name}\": model3d.materials lists them.")))?,
        ),
    };
    let start = from_words(p).map(|m| Material3d { name: old.name.clone(), ..m });
    let m = over(cmd, start.as_ref().unwrap_or(&old), &patch)?;
    if patch.get("layers").is_some_and(|v| !v.is_null()) {
        pictures::known(s.doc()?, cmd, &m.layers)?;
    }
    if !m.name.eq_ignore_ascii_case(&old.name) {
        if find(s, &m.name)?.is_some() {
            return Err(refused(cmd, format!("There is already a material called \"{}\".", m.name)));
        }
        rename_uses(s, &old.name, &m.name)?;
    }
    let r = json!({ "material": &m });
    let list = &mut s.doc_mut()?.materials3d;
    match at.and_then(|i| list.get_mut(i)) {
        Some(slot) => *slot = m,
        None => list.push(m),
    }
    Ok(r)
}

fn run_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.delete";
    let name = text_param(cmd, p, "name")?.to_string();
    let i = find(s, &name)?.ok_or_else(|| refused(cmd, format!("There is no material \"{name}\" in the drawing: model3d.materials lists them.")))?;
    let instead = str_param(p, "replaceWith").map(str::trim).unwrap_or_default().to_string();
    if !instead.is_empty() && (instead.eq_ignore_ascii_case(&name) || catalogue::material(s.doc()?, &instead).is_none()) {
        return Err(refused(cmd, format!("There is no other material \"{instead}\" to use instead.")));
    }
    s.doc_mut()?.materials3d.remove(i);
    // A library material of the same name takes over by itself.
    let uses = if instead.is_empty() && catalogue::material(s.doc()?, &name).is_some() { 0 } else { rename_uses(s, &name, &instead)? };
    let message = match uses {
        0 => format!("Material \"{name}\" was deleted."),
        n if instead.is_empty() => format!("Material \"{name}\" was deleted: {n} objects now show the colour of their layer."),
        n => format!("Material \"{name}\" was deleted: {n} objects now use \"{instead}\"."),
    };
    Ok(json!({ "changed": uses, "message": message }))
}

fn run_assign(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.assign";
    let list = models(cmd, s, p)?;
    let name = match p.get("material") {
        None | Some(Value::Null) => String::new(),
        Some(v) => v.as_str().map(|t| t.trim().to_string()).ok_or_else(|| bad(cmd, "`material` must be the name of a material"))?,
    };
    if !name.is_empty() && !catalogue::material_known(s.doc()?, &name) {
        return Err(refused(cmd, format!("There is no material \"{name}\": model3d.materials lists them, and material.new makes one.")));
    }
    // As the library or the drawing spells it.
    let name = catalogue::material(s.doc()?, &name).map_or(name, |m| m.name);
    let part = str_param(p, "part").map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    super::change(s, cmd, list, |m| {
        match (&part, name.is_empty()) {
            (Some(part), true) => {
                m.parts.remove(part);
            }
            (Some(part), false) => {
                m.parts.insert(part.clone(), name.clone());
            }
            (None, _) => m.material.clone_from(&name),
        }
        Ok(())
    })
}

/// The materials there are: the drawing's own, then the library's that it does not replace.
pub fn list(s: &Session, words: &str) -> Vec<Value> {
    let Ok(d) = s.doc() else { return Vec::new() };
    let own = d.materials3d.iter().map(|m| (m.clone(), true));
    let lib = catalogue::library_materials()
        .iter()
        .filter(|m| !d.materials3d.iter().any(|o| o.name.eq_ignore_ascii_case(&m.name)))
        .map(|m| (m.clone(), false));
    let words = words.to_ascii_lowercase();
    own.chain(lib)
        .filter(|(m, _)| words.split_whitespace().all(|w| m.name.to_ascii_lowercase().contains(w)))
        .map(|(m, own)| {
            let mut v = serde_json::to_value(&m).unwrap_or_default();
            if let Some(o) = v.as_object_mut() {
                o.insert("inDrawing".into(), json!(own));
            }
            v
        })
        .collect()
}

const PATTERN_KEYS: &[(&str, &str)] = &[
    ("None", "none"),
    ("wood Planks", "woodPlanks"),
    ("wood Grain", "woodGrain"),
    ("Tiles", "tiles"),
    ("Bricks", "bricks"),
    ("Marble", "marble"),
    ("Concrete", "concrete"),
    ("pLaster", "plaster"),
    ("Fabric", "fabric"),
    ("grAss", "grass"),
    ("graVel", "gravel"),
    ("Water", "water"),
    ("brUshed", "brushed"),
];
const NAME: Q = Q::Text { key: "name", msg: "Enter material name", optional: false };
const COLOR: Q = Q::Text { key: "color", msg: "Enter colour (a name or #rrggbb), or press Enter to leave it", optional: true };
const fn part(key: &'static str, msg: &'static str) -> Q {
    Q::Num { key, msg, def: Def::Skip }
}
const NEW: Guide = guide(
    "material.new",
    &[
        NAME,
        COLOR,
        part("roughness", "Specify roughness from 0 (mirror) to 1 (matt), or press Enter for 0.6"),
        Q::Choice { key: "pattern", msg: "Which pattern?", options: PATTERN_KEYS },
    ],
);
const EDIT: Guide = guide(
    "material.edit",
    &[
        NAME,
        COLOR,
        part("roughness", "Specify roughness from 0 to 1, or press Enter to leave it"),
        part("metallic", "Specify how metallic it is from 0 to 1, or press Enter to leave it"),
        part("transmission", "Specify how transparent it is from 0 to 1 (glass), or press Enter to leave it"),
        Q::Text { key: "rename", msg: "Enter a new name, or press Enter to keep it", optional: true },
    ],
);
const DELETE: Guide = guide(
    "material.delete",
    &[NAME, Q::Text { key: "replaceWith", msg: "Enter the material to use instead, or press Enter for none", optional: true }],
);
const ASSIGN: Guide = guide(
    "material.assign",
    &[
        objects("Select 3D objects"),
        Q::Text { key: "material", msg: "Enter material name, or press Enter for the colour of the layer", optional: true },
        Q::Text { key: "part", msg: "Enter the part to give it to (frame, glass, seat), or press Enter for the whole object", optional: true },
    ],
);

macro_rules! material_fields {
    () => {
        "color? (#rrggbb, a name or [r, g, b]), color2?, roughness?, metallic?, opacity?, transmission?, ior?, clearcoat?, emission?, emissionStrength?, pattern? (none|woodPlanks|woodGrain|tiles|bricks|marble|concrete|plaster|fabric|grass|gravel|water|brushed), patternSize? ([across, along] in metres), bump?, sheen? (cloth), anisotropy? (-1 to 1, brushed metal), thin? (light through leaves and curtains), coatRoughness?, iridescence?, layers? ([{kind, amount, ...}], see material.layer.add), describe? (words: \"old wet brick with moss\")"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("material.assign", "Assign Material", run_assign)
            .menu(&["3D", "Materials", "Assign Material"])
            .alias(&["mat"])
            .params("{handles?, material (empty: the colour of the layer), part? (of the object: frame, glass, seat)}")
            .interactive(|_| guide::run(&ASSIGN)),
        CommandSpec::new("material.new", "New Material", run_new)
            .menu(&["3D", "Materials", "New Material"])
            .params(concat!("{name, like? (another material to start from), ", material_fields!(), "} → {material}"))
            .interactive(|_| guide::run(&NEW)),
        CommandSpec::new("material.edit", "Change Material", run_edit)
            .menu(&["3D", "Materials", "Change Material"])
            .params(concat!("{name, rename?, ", material_fields!(), "} → {material}"))
            .interactive(|_| guide::run(&EDIT)),
        CommandSpec::new("material.delete", "Delete Material", run_delete)
            .menu(&["3D", "Materials", "Delete Material"])
            .params("{name, replaceWith?} → {changed}")
            .interactive(|_| guide::run(&DELETE)),
    ]
}
