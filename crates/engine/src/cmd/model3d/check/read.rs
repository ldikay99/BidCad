//! Reading a 3D object from JSON: the short forms people and programs write, and every problem of
//! what they wrote with the path of its field.

use bidcad_doc::{MAX_SHAPE_DEPTH, Model3d, Shape3d};
use bidcad_geom::Mat4;
use serde_json::{Map, Value, json};

use super::{Problem, model};

/// Every kind of shape, by the name it has in JSON.
pub const TYPES: [&str; 23] = [
    "box",
    "wedge",
    "cylinder",
    "pyramid",
    "sphere",
    "torus",
    "extrude",
    "revolve",
    "sweep",
    "loft",
    "mesh",
    "boolean",
    "wall",
    "slab",
    "roof",
    "stair",
    "railing",
    "run",
    "component",
    "light",
    "camera",
    "text",
    "building",
];

/// A complete example of a kind of shape: its fields, for reports.
pub fn example(kind: &str) -> Option<Value> {
    let square = json!([{"p":{"x":0.0,"y":0.0}}, {"p":{"x":1.0,"y":0.0}}, {"p":{"x":1.0,"y":1.0}}]);
    let path = json!([{"x":0.0,"y":0.0,"z":0.0}, {"x":1.0,"y":0.0,"z":0.0}]);
    let profile = json!({ "outer": square, "holes": [] });
    let part = json!({ "shape": {"type":"sphere","radius":1.0}, "placement": Mat4::IDENTITY });
    let mut v = match kind {
        "box" | "wedge" => json!({"size":{"x":1.0,"y":1.0,"z":1.0}}),
        "cylinder" => json!({"radius":1.0,"topRadius":1.0,"height":1.0}),
        "pyramid" => json!({"sides":4,"radius":1.0,"topRadius":0.0,"height":1.0}),
        "sphere" => json!({"radius":1.0}),
        "torus" => json!({"radius":2.0,"tube":1.0}),
        "extrude" => json!({"profile":profile,"height":1.0,"taper":0.0}),
        "revolve" => json!({"profile":profile,"angle":1.0}),
        "sweep" => json!({"profile":profile,"path":path,"closed":false,"corner":0.0}),
        "loft" => json!({"sections":[{"outline":square,"placement":Mat4::IDENTITY}],"ruled":false}),
        "mesh" => json!({"mesh":{"points":[],"triangles":[],"normals":[],"uvs":[]}}),
        "boolean" => json!({"op":"union","base":part,"tools":[part]}),
        "wall" => json!({"path":square,"closed":false,"thickness":1.0,"height":1.0,"side":"center","openings":[]}),
        "slab" => json!({"profile":profile,"thickness":1.0}),
        "roof" => json!({"outline":square,"kind":"gable","angle":0.5,"overhang":0.0,"thickness":1.0,"ridge":0.0}),
        "stair" => json!({"kind":"straight","width":1.0,"height":1.0,"run":1.0,"steps":10,"railing":false}),
        "railing" => json!({"path":path,"height":1.0,"glass":false}),
        "run" => json!({"path":path,"size":{"x":1.0,"y":0.0},"corner":0.0}),
        "component" => json!({"id":"chair.dining","params":{}}),
        "light" => json!({"kind":"point","power":60.0,"color":[1.0,1.0,1.0],"size":{"x":0.0,"y":0.0},"angle":0.0,"blend":0.0}),
        "camera" => json!({"fov":1.0,"ortho":0.0,"exposure":1.0}),
        "building" => serde_json::to_value(Shape3d::Building { rule: Box::default() }).unwrap_or_default(),
        "text" => {
            json!({"text":"A","font":"","bold":false,"italic":false,"height":1.0,"depth":1.0,"spacing":1.0,"align":"center","radius":0.0})
        }
        _ => return None,
    };
    v.as_object_mut()?.insert("type".into(), json!(kind));
    Some(v)
}

/// `[x, y]` or `[x, y, z]` as `{x, y, z}` with as many letters as `axes`.
fn point(v: &mut Value, axes: &[&str]) {
    let Value::Array(a) = v else { return };
    if !(2..=axes.len()).contains(&a.len()) {
        return;
    }
    let mut o = Map::new();
    for (i, k) in axes.iter().enumerate() {
        o.insert((*k).into(), a.get(i).cloned().unwrap_or(json!(0.0)));
    }
    *v = Value::Object(o);
}

/// `[x, y]`, `[x, y, bulge]` or `{x, y, bulge?}` as a vertex.
fn vertex(v: &mut Value) {
    let (p, bulge) = match &*v {
        Value::Array(a) if (2..=3).contains(&a.len()) => (json!({"x": a.first(), "y": a.get(1)}), a.get(2).cloned()),
        Value::Object(o) if o.contains_key("x") => (json!({"x": o.get("x"), "y": o.get("y")}), o.get("bulge").cloned()),
        _ => return,
    };
    *v = json!({ "p": p, "bulge": bulge.unwrap_or(json!(0.0)) });
}

fn each(v: Option<&mut Value>, f: fn(&mut Value)) {
    if let Some(Value::Array(a)) = v {
        a.iter_mut().for_each(f);
    }
}

fn outline_json(v: &mut Value) {
    each(Some(v), vertex);
}

fn point3(v: &mut Value) {
    point(v, &["x", "y", "z"]);
}

fn matrix(v: Option<&mut Value>) {
    if let Some(v) = v
        && v.is_array()
    {
        *v = json!({ "m": v.take() });
    }
}

fn section(v: &mut Value) {
    if v.is_array() {
        *v = json!({ "outline": v.take() });
    }
    if let Some(o) = v.get_mut("outline") {
        outline_json(o);
    }
    matrix(v.get_mut("placement"));
}

/// The short forms people and programs write (`[x, y]` points, a bare outline as a profile, no
/// `topRadius`) as the full definition.
pub fn normalize_shape(v: &mut Value, depth: usize) {
    if depth > MAX_SHAPE_DEPTH {
        return;
    }
    let kind = v.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
    let Some(o) = v.as_object_mut() else { return };
    if let Some(p) = o.get_mut("profile") {
        if p.is_array() {
            *p = json!({ "outer": p.take() });
        }
        if let Some(l) = p.get_mut("outer") {
            outline_json(l);
        }
        each(p.get_mut("holes"), outline_json);
    }
    if let Some(l) = o.get_mut("outline") {
        outline_json(l);
    }
    each(o.get_mut("path"), if kind == "wall" { vertex } else { point3 });
    each(o.get_mut("stops"), |s| {
        let Some(s) = s.as_object_mut() else { return };
        for (short, name) in [("from", "position"), ("to", "target")] {
            if let Some(p) = s.remove(short) {
                s.insert(name.into(), p);
            }
            if let Some(p) = s.get_mut(name) {
                point3(p);
            }
        }
    });
    if let Some(s) = o.get_mut("size") {
        match kind.as_str() {
            "box" | "wedge" => point3(s),
            _ => {
                if s.is_number() {
                    *s = json!({ "x": s.take(), "y": 0.0 });
                }
                point(s, &["x", "y"]);
            }
        }
    }
    let mut set = |k: &str, d: Value| {
        o.entry(k).or_insert(d);
    };
    match kind.as_str() {
        "cylinder" => {
            let r = o.get("radius").cloned().unwrap_or(Value::Null);
            o.entry("topRadius").or_insert(r);
        }
        "pyramid" => {
            set("sides", json!(4));
            set("topRadius", json!(0.0));
        }
        "revolve" => set("angle", json!(bidcad_geom::TAU)),
        "roof" => {
            let flat = o.get("kind").is_some_and(|k| k == "flat");
            for (k, d) in [("kind", json!("gable")), ("angle", json!(if flat { 0.0 } else { 0.5 })), ("overhang", json!(0.0)), ("ridge", json!(0.0))]
            {
                o.entry(k).or_insert(d);
            }
        }
        "stair" => set("kind", json!("straight")),
        "light" => {
            set("kind", json!("point"));
            set("color", json!([1.0, 1.0, 1.0]));
        }
        "camera" => set("fov", json!(1.0)),
        "boolean" => {
            set("op", json!("union"));
            let part = |p: &mut Value| {
                // A bare shape as an operand.
                if p.get("type").is_some() {
                    *p = json!({ "shape": p.take() });
                }
                matrix(p.get_mut("placement"));
            };
            if let Some(b) = o.get_mut("base") {
                part(b);
                if let Some(s) = b.get_mut("shape") {
                    normalize_shape(s, depth + 1);
                }
            }
            if let Some(Value::Array(ts)) = o.get_mut("tools") {
                for t in ts {
                    part(t);
                    if let Some(s) = t.get_mut("shape") {
                        normalize_shape(s, depth + 1);
                    }
                }
            }
        }
        "loft" => each(o.get_mut("sections"), section),
        _ => {}
    }
}

/// The short forms of a whole object.
pub fn normalize(v: &mut Value) {
    if let Some(s) = v.get_mut("shape") {
        normalize_shape(s, 0);
    }
    matrix(v.get_mut("placement"));
}

/// What the reader said, for people.
fn plain(e: &serde_json::Error) -> String {
    let t = e.to_string();
    let known = [
        ("expected f64", "This must be a number."),
        ("expected f32", "This must be a number."),
        ("expected u32", "This must be a whole number, zero or more."),
        ("expected a boolean", "This must be true or false."),
        ("expected a string", "This must be text."),
        ("expected a sequence", "This must be a list."),
        ("expected an array", "This list has the wrong number of values."),
        ("invalid length", "This list has the wrong number of values."),
        ("expected struct Vec", "This must be a point: [x, y] or [x, y, z]."),
        ("expected struct", "This must be an object with named fields."),
        ("expected a map", "This must be an object with named fields."),
    ];
    if let Some((_, m)) = known.iter().find(|(k, _)| t.contains(k)) {
        return (*m).into();
    }
    if let Some(rest) = t.strip_prefix("unknown variant ") {
        return crate::as_sentence(&format!("there is no {}", rest.split(" at line").next().unwrap_or(rest)));
    }
    crate::as_sentence(t.split(" at line").next().unwrap_or("this value cannot be read"))
}

/// Which element of a list a reader refuses.
fn element(v: &Value, reads: &dyn Fn(Value) -> Result<(), serde_json::Error>) -> Option<usize> {
    v.as_array()?.iter().position(|x| reads(Value::Array(vec![x.clone()])).is_err())
}

/// Most problems reported at once.
const MAX_PROBLEMS: usize = 50;

fn shape_problems(v: &Value, path: &str, depth: usize, out: &mut Vec<Problem>) {
    if depth > MAX_SHAPE_DEPTH {
        out.push(Problem::new(path, format!("Combined solids can be nested at most {MAX_SHAPE_DEPTH} deep.")));
        return;
    }
    let Some(o) = v.as_object() else {
        out.push(Problem::new(path, "This must be an object with a `type`."));
        return;
    };
    let Some(sample) = o.get("type").and_then(Value::as_str).and_then(example) else {
        out.push(Problem::new(format!("{path}.type"), format!("`type` must be one of: {}.", TYPES.join(", "))));
        return;
    };
    let Some(fields) = sample.as_object() else { return };
    let reads = |k: &str, x: Option<Value>| -> Result<(), serde_json::Error> {
        let mut f = fields.clone();
        match x {
            Some(x) => f.insert(k.into(), x),
            None => f.remove(k),
        };
        serde_json::from_value::<Shape3d>(Value::Object(f)).map(|_| ())
    };
    for (k, x) in o {
        let at = format!("{path}.{k}");
        if !fields.contains_key(k) {
            let names: Vec<&str> = fields.keys().map(String::as_str).filter(|k| *k != "type").collect();
            out.push(Problem::new(at, format!("There is no field `{k}` here: use {}.", names.join(", "))));
            continue;
        }
        if k == "base" || k == "tools" {
            let part = |p: &Value, at: String, out: &mut Vec<Problem>| match p.get("shape") {
                Some(s) => shape_problems(s, &format!("{at}.shape"), depth + 1, out),
                None => out.push(Problem::new(at, "Give the `shape` to combine.")),
            };
            match x {
                Value::Array(a) => a.iter().enumerate().take(MAX_PROBLEMS).for_each(|(i, p)| part(p, format!("{at}[{i}]"), out)),
                p => part(p, at.clone(), out),
            }
        }
        if let Err(e) = reads(k, Some(x.clone())) {
            if out.iter().any(|p| p.path.starts_with(&at)) {
                continue;
            }
            match element(x, &|v| reads(k, Some(v))) {
                Some(i) => {
                    let why = x.get(i).map(|v| reads(k, Some(json!([v]))));
                    let message = match why {
                        Some(Err(e)) => plain(&e),
                        _ => plain(&e),
                    };
                    out.push(Problem::new(format!("{at}[{i}]"), message));
                }
                None => out.push(Problem::new(at, plain(&e))),
            }
        }
    }
    for k in fields.keys().filter(|k| !o.contains_key(*k)) {
        if reads(k, None).is_err() {
            out.push(Problem::new(format!("{path}.{k}"), format!("`{k}` is required.")));
        }
    }
}

/// Everything wrong with the form of an object (after [`normalize`]); `extra` names the fields the
/// caller reads itself.
pub fn form_problems(v: &Value, extra: &[&str]) -> Vec<Problem> {
    let mut out = Vec::new();
    let Some(o) = v.as_object() else { return vec![Problem::new("", "This must be an object with a `shape`.")] };
    let known = ["name", "category", "shape", "placement", "material", "parts", "info"];
    for (k, x) in o {
        if extra.contains(&k.as_str()) {
            continue;
        }
        if !known.contains(&k.as_str()) {
            out.push(Problem::new(k.clone(), format!("There is no field `{k}` here: use {}, {}.", known.join(", "), extra.join(", "))));
        } else if k == "shape" {
            shape_problems(x, "shape", 0, &mut out);
        } else if let Err(e) = serde_json::from_value::<Model3d>(json!({ k.as_str(): x })) {
            out.push(Problem::new(k.clone(), plain(&e)));
        }
    }
    if !o.contains_key("shape") {
        out.push(Problem::new("shape", format!("`shape` is required, with a `type`: {}.", TYPES.join(", "))));
    }
    out.truncate(MAX_PROBLEMS);
    out
}

/// Read and check an object; every problem with the path of its field.
pub fn read(v: &Value, extra: &[&str]) -> Result<Model3d, Vec<Problem>> {
    let mut v = v.clone();
    normalize(&mut v);
    let found = form_problems(&v, extra);
    if !found.is_empty() {
        return Err(found);
    }
    if let Some(o) = v.as_object_mut() {
        o.retain(|k, _| !extra.contains(&k.as_str()));
    }
    let m: Model3d = serde_json::from_value(v).map_err(|e| vec![Problem::new("", plain(&e))])?;
    model(&m).map_err(|p| vec![p])?;
    Ok(m)
}
