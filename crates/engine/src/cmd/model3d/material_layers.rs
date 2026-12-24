//! The layers of materials: add, change, move and remove them, and make them from words.

use bidcad_doc::{Blend3d, Drawing, LAYER_KINDS, Layer3d, LayerKind3d, LayerSpace3d, MAX_LAYERS, MaskBy3d, Material3d};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide};
use super::materials::{self, over, srgb};
use super::{describe, pictures, text_param};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

const FIELDS: &[&str] = &[
    "kind",
    "on",
    "amount",
    "scale",
    "seed",
    "color",
    "roughness",
    "metallic",
    "height",
    "mask",
    "blend",
    "space",
    "speed",
    "picture",
    "size",
    "at",
    "turn",
    "repeat",
    "glow",
];

/// No number of a layer is larger, metres or not.
const MOST: f64 = 1e6;

/// A place in a list; numbers typed at the prompt come with decimals.
fn whole(v: &Value) -> Option<usize> {
    let n = v.as_f64().filter(|n| n.fract() == 0.0 && (0.0..=MOST).contains(n))?;
    Some(n as usize)
}

fn kind_names() -> String {
    LAYER_KINDS.iter().map(|k| k.name).collect::<Vec<_>>().join(", ")
}

/// `old` with the fields of `p` over it; a field that is null goes back to what the kind has by itself.
/// A text is a kind. `path` is where `p` is, for messages.
fn layer(cmd: &str, path: &str, old: Option<&Layer3d>, p: &Value) -> Result<Layer3d> {
    let named;
    let fields = match p {
        Value::Object(o) => o,
        Value::String(_) => {
            named = Map::from_iter([("kind".to_string(), p.clone())]);
            &named
        }
        _ => return Err(bad(cmd, format!("`{path}` must be an object such as {{\"kind\": \"moss\", \"amount\": 0.4}}"))),
    };
    let kind = match fields.get("kind").filter(|k| !k.is_null()) {
        Some(k) => k.as_str().and_then(LayerKind3d::named).ok_or_else(|| bad(cmd, format!("`{path}.kind` must be one of: {}", kind_names())))?,
        None => old.map(|l| l.kind).ok_or_else(|| bad(cmd, format!("`{path}.kind` is required, one of: {}", kind_names())))?,
    };
    // Another kind starts afresh.
    let mut v = serde_json::to_value(old.filter(|l| l.kind == kind).cloned().unwrap_or_else(|| Layer3d::new(kind))).unwrap_or_default();
    let Some(o) = v.as_object_mut() else { return Err(bad(cmd, format!("`{path}` cannot be read"))) };
    for (k, x) in fields.iter().filter(|(k, _)| *k != "kind") {
        if !FIELDS.contains(&k.as_str()) {
            return Err(bad(cmd, format!("There is no field `{k}` in a layer: use {}.", FIELDS.join(", "))));
        }
        if x.is_null() {
            o.remove(k);
            continue;
        }
        let one_of = |all: &[&str]| {
            let t = x.as_str().and_then(|t| all.iter().find(|n| n.eq_ignore_ascii_case(t.trim())));
            t.map(|t| json!(t)).ok_or_else(|| bad(cmd, format!("`{path}.{k}` must be one of: {}", all.join(", "))))
        };
        let picture = matches!(k.as_str(), "picture" | "size" | "at" | "turn" | "repeat" | "glow");
        if picture && kind != LayerKind3d::Picture {
            return Err(bad(cmd, format!("`{path}.{k}` is only for layers of the kind picture")));
        }
        // One number is how wide it is: as high as the picture asks for.
        if k == "size" && x.is_number() {
            o.remove("size");
            o.insert("scale".into(), x.clone());
            continue;
        }
        let x = match k.as_str() {
            "picture" => json!(
                x.as_str()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| bad(cmd, format!("`{path}.picture` must be the name of a picture (picture.list shows them)")))?
            ),
            "size" | "at" if !x.as_array().is_some_and(|a| a.len() == 2 && a.iter().all(|v| v.as_f64().is_some_and(|n| n.abs() <= MOST))) => {
                return Err(bad(
                    cmd,
                    format!("`{path}.{k}` must be {} in metres", if k == "at" { "[x, y]" } else { "a width, or [width, height]," }),
                ));
            }
            "color" => json!(srgb(cmd, &format!("{path}.color"), x)?),
            "blend" => one_of(&BLENDS.map(|b| b.0))?,
            "space" => one_of(&SPACES.map(|b| b.0))?,
            "mask" => mask(cmd, path, x)?,
            _ if x.as_f64().is_some_and(|n| n.abs() > MOST) => return Err(bad(cmd, format!("`{path}.{k}` is too large"))),
            _ => x.clone(),
        };
        o.insert(k.clone(), x);
        if serde_json::from_value::<Layer3d>(Value::Object(o.clone())).is_err() {
            let what = match k.as_str() {
                "on" | "repeat" => "true or false",
                "seed" => "a whole number from 0 to 65535",
                _ => "a number",
            };
            return Err(bad(cmd, format!("`{path}.{k}` must be {what}")));
        }
    }
    serde_json::from_value(v).map_err(|_| bad(cmd, format!("`{path}` has a value that cannot be read")))
}

const BLENDS: [(&str, Blend3d); 4] = [("mix", Blend3d::Mix), ("multiply", Blend3d::Multiply), ("screen", Blend3d::Screen), ("add", Blend3d::Add)];
const SPACES: [(&str, LayerSpace3d); 2] = [("object", LayerSpace3d::Object), ("world", LayerSpace3d::World)];

fn mask(cmd: &str, path: &str, v: &Value) -> Result<Value> {
    let (by, o) = match v {
        Value::String(_) => (Some(v), None),
        Value::Object(o) => (o.get("by"), Some(o)),
        _ => (None, None),
    };
    let names = MaskBy3d::ALL.map(|b| b.1);
    let by = by.and_then(Value::as_str).and_then(|t| names.iter().find(|n| n.eq_ignore_ascii_case(t.trim())));
    let by = by.ok_or_else(|| bad(cmd, format!("`{path}.mask` must be {{\"by\": one of {}, \"from\", \"to\"}}", names.join(", "))))?;
    let mut out = json!({ "by": by });
    for (k, x) in o.into_iter().flatten().filter(|(k, x)| *k != "by" && !x.is_null()) {
        if !matches!(k.as_str(), "from" | "to") || x.as_f64().is_none_or(|n| n.abs() > MOST) {
            return Err(bad(cmd, format!("`{path}.mask` has `by`, and the numbers `from` and `to`")));
        }
        if let Some(out) = out.as_object_mut() {
            out.insert(k.clone(), x.clone());
        }
    }
    Ok(out)
}

/// The value of `layers` in a material: the whole list anew.
pub fn list(cmd: &str, v: &Value) -> Result<Vec<Layer3d>> {
    let all = v.as_array().ok_or_else(|| bad(cmd, "`layers` must be a list such as [{\"kind\": \"moss\", \"amount\": 0.4}]"))?;
    if all.len() > MAX_LAYERS {
        return Err(bad(cmd, format!("A material can have at most {MAX_LAYERS} layers.")));
    }
    all.iter().enumerate().map(|(i, v)| layer(cmd, &format!("layers[{i}]"), None, v)).collect()
}

/// Change the material called by `p.name`; one of the library becomes the drawing's own.
fn change(s: &mut Session, cmd: &str, p: &Value, f: impl FnOnce(&Drawing, &mut Vec<Layer3d>) -> Result<usize>) -> Result<Value> {
    let name = text_param(cmd, p, "name")?;
    let mut m = materials::known(s, cmd, name)?;
    let at = f(s.doc()?, &mut m.layers)?;
    // Everything is checked as when the material is written whole.
    let m = over(cmd, &m, &json!({}))?;
    let r = json!({ "material": &m, "layer": at });
    materials::keep(s, m)?;
    Ok(r)
}

/// The layer that `p.layer` means: its place from 0, or its kind.
fn which(cmd: &str, p: &Value, all: &[Layer3d]) -> Result<usize> {
    let found = match p.get("layer") {
        Some(Value::String(t)) => all.iter().position(|l| l.kind.info().name.eq_ignore_ascii_case(t.trim())),
        Some(v) => whole(v).filter(|n| *n < all.len()),
        None => return Err(bad(cmd, "`layer` is required: the place of the layer, 0 for the lowest, or its kind")),
    };
    found.ok_or_else(|| {
        let have: Vec<_> = all.iter().enumerate().map(|(i, l)| format!("{i} {}", l.kind.info().name)).collect();
        refused(
            cmd,
            if have.is_empty() {
                "The material has no layers.".into()
            } else {
                format!("There is no such layer. The material has: {}.", have.join(", "))
            },
        )
    })
}

/// The fields of the layer itself. `at` is the corner of a picture when it is a point, and a place in
/// the list when it is a number.
fn own(p: &Value) -> Value {
    let mut o = p.as_object().cloned().unwrap_or_default();
    let changes = o.contains_key("layer");
    o.retain(|k, v| !matches!(k.as_str(), "name" | "layer" | "to") && (k != "at" || changes || v.is_array()));
    Value::Object(o)
}

fn place(cmd: &str, p: &Value, key: &str, most: usize) -> Result<Option<usize>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => whole(v).map(|n| Some(n.min(most))).ok_or_else(|| bad(cmd, format!("`{key}` must be a place in the list, 0 for the lowest"))),
    }
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.layer.add";
    let l = layer(cmd, "layer", None, &own(p))?;
    pictures::known(s.doc()?, cmd, std::slice::from_ref(&l))?;
    change(s, cmd, p, |_, all| {
        if all.len() >= MAX_LAYERS {
            return Err(refused(cmd, format!("A material can have at most {MAX_LAYERS} layers: remove or change one.")));
        }
        let at = if p.get("at").is_some_and(Value::is_array) { None } else { place(cmd, p, "at", all.len())? }.unwrap_or(all.len());
        all.insert(at, l);
        Ok(at)
    })
}

fn run_set(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.layer.set";
    change(s, cmd, p, |d, all| {
        let i = which(cmd, p, all)?;
        if let Some(slot) = all.get_mut(i) {
            *slot = layer(cmd, "layer", Some(slot), &own(p))?;
            pictures::known(d, cmd, std::slice::from_ref(slot))?;
        }
        Ok(i)
    })
}

fn run_move(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.layer.move";
    change(s, cmd, p, |_, all| {
        let i = which(cmd, p, all)?;
        let to = place(cmd, p, "to", all.len().saturating_sub(1))?.ok_or_else(|| bad(cmd, "`to` is required: the new place, 0 for the lowest"))?;
        let l = all.remove(i);
        all.insert(to.min(all.len()), l);
        Ok(to)
    })
}

fn run_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.layer.remove";
    change(s, cmd, p, |_, all| {
        let i = which(cmd, p, all)?;
        all.remove(i);
        Ok(i)
    })
}

fn run_describe(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "material.describe";
    let text = text_param(cmd, p, "text")?;
    let found = describe::describe(text);
    let name = p.get("name").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty());
    let m = Material3d { name: name.unwrap_or(text.trim()).chars().take(80).collect(), ..found.material };
    let m = over(cmd, &m, &json!({}))?;
    let made = name.is_some();
    let r = json!({ "material": &m, "understood": found.understood, "unknown": found.unknown, "inDrawing": made });
    if made {
        materials::keep(s, m)?;
    }
    Ok(r)
}

/// Every kind of layer with its usual values and the ranges that make sense, for the interface and
/// for whoever writes materials.
pub fn kinds() -> Value {
    let kinds = LAYER_KINDS.iter().map(|k| {
        let mut o = json!({
            "kind": k.name, "about": k.about, "amount": k.amount, "scale": k.scale, "scaleFrom": k.scales.0, "scaleTo": k.scales.1,
            "blend": BLENDS.iter().find(|b| b.1 == k.blend).map(|b| b.0), "space": SPACES.iter().find(|b| b.1 == k.space).map(|b| b.0),
        });
        if let Some(o) = o.as_object_mut() {
            let mut put = |key: &str, v: Option<Value>| {
                if let Some(v) = v {
                    o.insert(key.into(), v);
                }
            };
            put("color", k.color.map(|c| json!(c)));
            put("roughness", k.roughness.map(|c| json!(c)));
            put("metallic", k.metallic.map(|c| json!(c)));
            put("height", (k.height != 0.0).then(|| json!(k.height)));
            put("speed", (!k.moves.is_empty()).then(|| json!(k.speed)));
            put("speedIs", (!k.moves.is_empty()).then(|| json!(k.moves)));
        }
        o
    });
    let masks = MaskBy3d::ALL.iter().map(|(by, name)| {
        let (from, to) = by.usual();
        json!({ "by": name, "from": from, "to": to, "about": match by {
            MaskBy3d::None => "everywhere",
            MaskBy3d::Height => "metres over the foot of the object (over zero with space: world)",
            MaskBy3d::Slope => "1 looks up, 0 is a wall, -1 looks down",
            MaskBy3d::Edge => "metres from the outer edges",
            MaskBy3d::Noise => "patches, 0 to 1",
            MaskBy3d::Ground => "metres over the ground",
        }})
    });
    json!({
        "most": MAX_LAYERS,
        "kinds": kinds.collect::<Vec<_>>(),
        "masks": masks.collect::<Vec<_>>(),
        "blends": BLENDS.map(|b| b.0),
        "ranges": {
            "amount": [0, 1], "scale": [0.0001, 1000], "seed": [0, 65535], "roughness": [0, 1], "metallic": [0, 1], "height": [-1, 1], "speed": [-20, 20],
            "size": [0.001, 10000], "at": [-100000, 100000], "turn": [-360, 360], "glow": [0, 10000]
        },
    })
}

fn run_kinds(_: &mut Session, _: &Value) -> Result<Value> {
    Ok(kinds())
}

const NAME: Q = Q::Text { key: "name", msg: "Enter material name", optional: false };
const LAYER: Q = Q::Text { key: "layer", msg: "Enter the kind of the layer (moss, wet, dust)", optional: false };
const fn part(key: &'static str, msg: &'static str) -> Q {
    Q::Num { key, msg, def: Def::Skip }
}
const AMOUNT: Q = part("amount", "Specify how much of it from 0 to 1, or press Enter to leave it");
const SCALE: Q = part("scale", "Specify the size of its features in metres, or press Enter to leave it");
const ADD: Guide = guide(
    "material.layer.add",
    &[NAME, Q::Text { key: "kind", msg: "Enter the kind of the layer (moss, wet, dust)", optional: false }, AMOUNT, SCALE],
);
const SET: Guide = guide("material.layer.set", &[NAME, LAYER, AMOUNT, SCALE]);
const MOVE: Guide = guide("material.layer.move", &[NAME, LAYER, part("to", "Specify its new place, 0 for the lowest")]);
const REMOVE: Guide = guide("material.layer.remove", &[NAME, LAYER]);
const DESCRIBE: Guide = guide(
    "material.describe",
    &[
        Q::Text { key: "text", msg: "Describe the material (old wet brick with moss)", optional: false },
        Q::Text { key: "name", msg: "Enter a name for it, or press Enter to only see it", optional: true },
    ],
);

macro_rules! layer_fields {
    () => {
        "amount? (0 to 1), scale? (metres), seed?, color?, roughness?, metallic?, height? (metres), mask? ({by: none|height|slope|edge|noise|ground, from, to}), blend? (mix|multiply|screen|add), space? (object|world), speed?, on? (true|false); of a picture: picture (its name), size? ([width, height] or the width, metres; it fills the surface when left out), at? ([x, y] of its lower left corner), turn? (degrees), repeat? (true|false), glow? (it shines: 3 for a screen)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("material.layer.add", "Add Material Layer", run_add)
            .menu(&["3D", "Materials", "Add Layer"])
            .params(concat!(
                "{name, kind: noise|clouds|cells|scratches|fingerprints|dust|wear|stains|rainStreaks|wet|ripples|moss|snow|weave|brushed|flakes|gradient|glow|screen|drops|room|picture, ",
                layer_fields!(),
                ", at? (a number: its place from 0, the lowest; on top when left out)} \u{2192} {material, layer}"
            ))
            .interactive(|_| guide::run(&ADD)),
        CommandSpec::new("material.layer.set", "Change Material Layer", run_set)
            .menu(&["3D", "Materials", "Change Layer"])
            .params(concat!("{name, layer (place from 0, or its kind), kind?, ", layer_fields!(), "; null goes back to the usual value} \u{2192} {material, layer}"))
            .interactive(|_| guide::run(&SET)),
        CommandSpec::new("material.layer.move", "Move Material Layer", run_move)
            .menu(&["3D", "Materials", "Move Layer"])
            .params("{name, layer (place from 0, or its kind), to (place from 0)} \u{2192} {material, layer}")
            .interactive(|_| guide::run(&MOVE)),
        CommandSpec::new("material.layer.remove", "Remove Material Layer", run_remove)
            .menu(&["3D", "Materials", "Remove Layer"])
            .params("{name, layer (place from 0, or its kind)} \u{2192} {material, layer}")
            .interactive(|_| guide::run(&REMOVE)),
        CommandSpec::new("material.describe", "Material from Words", run_describe)
            .menu(&["3D", "Materials", "From Words"])
            .params("{text: \"old wet brick with moss\", name? (to keep it in the drawing)} \u{2192} {material, understood: [words], unknown: [words], inDrawing}")
            .interactive(|_| guide::run(&DESCRIBE)),
        CommandSpec::new("material.layer.kinds", "Kinds of Material Layers", run_kinds)
            .params("{} \u{2192} {most, kinds: [{kind, about, amount, scale, ...}], masks, blends, ranges}")
            .noundo(),
    ]
}
