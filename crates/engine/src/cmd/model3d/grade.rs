//! What is done with the light of finished pictures: `render.grade` and `render.look`. The light of
//! a picture is kept, so none of this renders anything again.

use bidcad_doc::{ADJUSTMENTS, Grade3d, Handle, MAX_CURVE_POINTS, Model3d, Shape3d, grade_color};
use bidcad_scene::picture_looks::{self as looks, LOOKS};
use serde_json::{Map, Value, json};

use super::guide::{self, Guide, Q, guide};
use super::num_opt;
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

mod words;

/// Whose pictures.
#[derive(Clone)]
enum Target {
    /// All that have none of their own.
    Drawing,
    One(Handle, Box<Model3d>),
}

impl Target {
    fn json(&self) -> Value {
        match self {
            Target::Drawing => json!("drawing"),
            Target::One(h, m) => {
                let kind = if matches!(m.shape, Shape3d::Tour { .. }) { "animation" } else { "camera" };
                json!({ "kind": kind, "name": m.name, "handle": h.hex() })
            }
        }
    }
}

fn takes_pictures(m: &Model3d) -> bool {
    matches!(m.shape, Shape3d::Camera { .. } | Shape3d::Tour { .. })
}

/// The cameras and animations of the drawing.
fn takers(s: &Session) -> Vec<(Handle, Model3d)> {
    super::visible(s).into_iter().filter(|(_, m)| takes_pictures(m)).collect()
}

/// A camera or an animation by name, id or handle.
fn taker(cmd: &str, s: &Session, name: &str) -> Result<Target> {
    let list = takers(s);
    let name = name.trim();
    let called = |m: &Model3d| m.name.eq_ignore_ascii_case(name) || m.info.get("id").is_some_and(|i| i.eq_ignore_ascii_case(name));
    let found =
        list.iter().find(|(_, m)| called(m)).or_else(|| list.iter().find(|(h, _)| h.hex().eq_ignore_ascii_case(name.trim_start_matches('#'))));
    match found {
        Some((h, m)) => Ok(Target::One(*h, Box::new(m.clone()))),
        None => {
            let names: Vec<&str> = list.iter().take(20).map(|(_, m)| m.name.as_str()).collect();
            let known = if names.is_empty() { "the drawing has none".to_string() } else { format!("there are {}", names.join(", ")) };
            Err(refused(cmd, format!("There is no camera or animation \"{name}\": {known}. Leave `target` out for all pictures.")))
        }
    }
}

fn target(cmd: &str, s: &Session, p: &Value) -> Result<Target> {
    match p.get("target") {
        None | Some(Value::Null) => Ok(Target::Drawing),
        Some(Value::String(t)) if t.trim().is_empty() || t.trim().eq_ignore_ascii_case("drawing") => Ok(Target::Drawing),
        Some(Value::String(t)) => taker(cmd, s, t),
        Some(_) => Err(bad(cmd, "`target` must be \"drawing\" or the name or handle of a camera or an animation")),
    }
}

fn read(s: &Session, t: &Target) -> Result<Grade3d> {
    Ok(looks::grade_for(s.doc()?, if let Target::One(h, _) = t { Some(*h) } else { None }))
}

/// Keep a grade; `None` on a camera: it takes that of the drawing again.
fn write(s: &mut Session, cmd: &str, t: Target, g: Option<Grade3d>) -> Result<()> {
    match t {
        Target::Drawing => {
            let g = g.unwrap_or_default();
            if s.doc()?.scene3d.grade != g {
                s.doc_mut()?.scene3d.grade = g;
            }
            Ok(())
        }
        Target::One(h, mut m) => {
            if m.grade() == g {
                return Ok(());
            }
            m.set_grade(g.as_ref());
            super::replace(s, cmd, h, *m)
        }
    }
}

/// The look of this name; an empty one is none.
fn look_name(cmd: &str, name: &str) -> Result<String> {
    if name.trim().is_empty() || name.trim().eq_ignore_ascii_case("none") {
        return Ok(String::new());
    }
    looks::find(name).map(|l| l.name.to_string()).ok_or_else(|| {
        let names: Vec<&str> = LOOKS.iter().map(|l| l.name).collect();
        bad(cmd, format!("There is no look \"{}\": use {}, or none.", name.trim(), names.join(", ")))
    })
}

/// Check the fields of a grade and put them over `g`; what is not there stays.
fn merge(cmd: &str, g: &mut Grade3d, o: &Map<String, Value>) -> Result<()> {
    let mut all = g.to_json();
    for (k, v) in o {
        if v.is_null() {
            all.remove(k);
            continue;
        }
        if let Some(a) = ADJUSTMENTS.iter().find(|a| a.key == k) {
            let n = v.as_f64().filter(|n| (a.min..=a.max).contains(n));
            n.ok_or_else(|| bad(cmd, format!("`{k}` must be from {} to {}", a.min, a.max)))?;
        } else if k == "look" {
            let name = v.as_str().ok_or_else(|| bad(cmd, "`look` must be the name of a look"))?;
            all.insert(k.clone(), json!(look_name(cmd, name)?));
            continue;
        } else if Grade3d::COLORS.contains(&k.as_str()) {
            grade_color(v).ok_or_else(|| bad(cmd, format!("`{k}` must be a colour like \"#ffc890\"")))?;
        } else if k == "curve" {
            let points = v.as_array().filter(|a| a.len() <= MAX_CURVE_POINTS);
            let good =
                |p: &Value| p.as_array().is_some_and(|p| p.len() == 2 && p.iter().all(|x| x.as_f64().is_some_and(|x| (0.0..=1.0).contains(&x))));
            points
                .filter(|a| a.iter().all(good))
                .ok_or_else(|| bad(cmd, format!("`curve` must be at most {MAX_CURVE_POINTS} points [from, to], both from 0 (black) to 1 (white)")))?;
        } else {
            return Err(bad(cmd, format!("There is no adjustment `{k}`: use {}.", names())));
        }
        all.insert(k.clone(), v.clone());
    }
    *g = Grade3d::of(&Value::Object(all));
    Ok(())
}

/// A grade from the fields of a document or of `render3d`: `{look, lookAmount, ...}`.
pub fn from_fields(cmd: &str, base: &Grade3d, v: &Value) -> Result<Grade3d> {
    let mut g = base.clone();
    match v {
        Value::String(t) => g = words::apply(cmd, &g, t)?.0,
        Value::Object(o) => merge(cmd, &mut g, o)?,
        _ => return Err(bad(cmd, "`grade` must be an object like {\"contrast\": 10}, or words like \"warmer, a little more contrast\"")),
    }
    Ok(g)
}

/// A grade in a building document, checked; what is wrong in a sentence.
pub fn checked(v: &Value) -> std::result::Result<Value, String> {
    let o = v.as_object().ok_or("`grade` must be an object of numbers.")?;
    let mut g = Grade3d::default();
    merge("", &mut g, o).map_err(|e| crate::as_sentence(&e.reprompt_message()))?;
    Ok(json!(g))
}

/// The grade of an entry: its `grade` with its `look`.
pub fn of_entry(e: &Map<String, Value>) -> std::result::Result<Grade3d, String> {
    let mut g = e.get("grade").map(Grade3d::of).unwrap_or_default();
    if let Some(l) = e.get("look").and_then(Value::as_str) {
        g.look = look_name("", l).map_err(|e| crate::as_sentence(&e.reprompt_message()))?;
    }
    Ok(g)
}

pub fn names() -> String {
    let names: Vec<&str> = ADJUSTMENTS.iter().map(|a| a.key).chain(Grade3d::COLORS).chain(["curve", "look"]).collect();
    names.join(", ")
}

/// The form of a grade.
pub fn schema() -> Value {
    let mut props = Map::new();
    for a in &ADJUSTMENTS {
        props.insert(a.key.into(), json!({ "type": "number", "minimum": a.min, "maximum": a.max, "description": a.about }));
    }
    for c in Grade3d::COLORS {
        props.insert(c.into(), json!({ "type": "string", "pattern": "^#[0-9a-fA-F]{6}$" }));
    }
    let point = json!({ "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 1 }, "minItems": 2, "maxItems": 2 });
    props.insert(
        "curve".into(),
        json!({ "type": "array", "items": point, "maxItems": MAX_CURVE_POINTS, "description": "From the brightness of the picture to that wanted" }),
    );
    let looks: Vec<&str> = LOOKS.iter().map(|l| l.name).collect();
    props.insert(
        "look".into(),
        json!({ "enum": looks, "description": "A ready-made look of the picture (not of a material) that the rest is added to" }),
    );
    json!({ "type": "object", "properties": props, "additionalProperties": false })
}

pub fn look_checked(cmd: &str, name: &str) -> Result<String> {
    look_name(cmd, name)
}

fn answer(s: &Session, t: &Target, message: String) -> Result<Value> {
    let g = read(s, t)?;
    let own: Vec<String> = takers(s).iter().filter(|(_, m)| m.grade().is_some()).map(|(_, m)| m.name.clone()).collect();
    let is_own = matches!(t, Target::One(_, m) if m.grade().is_some());
    let mut r = json!({ "target": t.json(), "grade": g, "own": is_own, "withTheirOwn": own });
    if let Some(o) = r.as_object_mut().filter(|_| !message.is_empty()) {
        o.insert("message".into(), json!(message));
    }
    Ok(r)
}

const OWN: [&str; 7] = ["target", "add", "words", "reset", "copyTo", "grade", "amount"];

fn run_grade(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "render.grade";
    let t = target(cmd, s, p)?;
    let asks = p.as_object().is_some_and(|o| o.iter().any(|(k, v)| k != "target" && !v.is_null()));
    if !asks {
        return answer(s, &t, String::new());
    }
    let mut g = read(s, &t)?;
    let mut said = Vec::new();
    let reset = super::flag(cmd, p, "reset", false)?;
    if reset {
        g = Grade3d::default();
    }
    if let Some(v) = p.get("grade").filter(|v| !v.is_null()) {
        // A whole one, in place of what was there.
        g = from_fields(cmd, &Grade3d::default(), v)?;
    }
    let fields: Map<String, Value> =
        p.as_object().into_iter().flatten().filter(|(k, _)| !OWN.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    merge(cmd, &mut g, &fields)?;
    if let Some(v) = p.get("add").filter(|v| !v.is_null()) {
        let o = v.as_object().ok_or_else(|| bad(cmd, "`add` must be an object like {\"contrast\": 5}"))?;
        for k in o.keys() {
            let n = num_opt(cmd, v, k)?.unwrap_or(0.0);
            let had = g.get(k).ok_or_else(|| bad(cmd, format!("`add` cannot change `{k}`: only numbers like exposure or contrast")))?;
            g.set(k, had + n);
        }
    }
    if let Some(t) = str_param(p, "words").filter(|t| !t.trim().is_empty()) {
        let (new, what) = words::apply(cmd, &g, t)?;
        g = new;
        said.push(what);
    }
    // A camera with nothing set takes what the drawing says; asked to be plain, it stays plain.
    let changed_only_back = reset && fields.is_empty() && ["add", "words", "grade"].iter().all(|k| p.get(k).is_none_or(Value::is_null));
    let new = if changed_only_back && matches!(t, Target::One(..)) { None } else { Some(g) };
    write(s, cmd, t.clone(), new)?;
    let mut t = again(s, t);
    if let Some(v) = p.get("copyTo").filter(|v| !v.is_null()) {
        said.push(copy(s, cmd, &t, v)?);
        t = again(s, t);
    }
    answer(s, &t, said.join(" "))
}

/// The same target as the drawing has it now.
fn again(s: &Session, t: Target) -> Target {
    match t {
        Target::One(h, m) => Target::One(h, takers(s).into_iter().find(|(i, _)| *i == h).map_or(m, |(_, m)| Box::new(m))),
        t => t,
    }
}

/// Give other pictures the same: all of them, or some cameras and animations.
fn copy(s: &mut Session, cmd: &str, from: &Target, to: &Value) -> Result<String> {
    let g = read(s, from)?;
    if to.as_str().is_some_and(|t| t.trim().eq_ignore_ascii_case("all")) {
        write(s, cmd, Target::Drawing, Some(g))?;
        for (h, m) in takers(s) {
            // They all take that of the drawing now.
            write(s, cmd, Target::One(h, Box::new(m)), None)?;
        }
        return Ok("All pictures have it now.".into());
    }
    let names: Vec<&str> = match to {
        Value::String(t) => vec![t],
        Value::Array(a) => {
            a.iter().map(|v| v.as_str().ok_or_else(|| bad(cmd, "`copyTo` must be \"all\" or names of cameras"))).collect::<Result<_>>()?
        }
        _ => return Err(bad(cmd, "`copyTo` must be \"all\" or names of cameras")),
    };
    let goals =
        names.iter().map(|n| if n.eq_ignore_ascii_case("drawing") { Ok(Target::Drawing) } else { taker(cmd, s, n) }).collect::<Result<Vec<_>>>()?;
    let n = goals.len();
    for t in goals {
        write(s, cmd, t, Some(g.clone()))?;
    }
    Ok(if n == 1 { "Copied to one more.".into() } else { format!("Copied to {n} more.") })
}

fn run_look(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "render.look";
    let t = target(cmd, s, p)?;
    let amount = num_opt(cmd, p, "amount")?;
    if amount.is_some_and(|a| !(0.0..=100.0).contains(&a)) {
        return Err(bad(cmd, "`amount` must be from 0 to 100"));
    }
    let name = str_param(p, "look");
    if name.is_none() && amount.is_none() {
        let list: Vec<Value> = LOOKS.iter().map(|l| json!({ "name": l.name, "about": l.about, "grade": l.grade() })).collect();
        let g = read(s, &t)?;
        return Ok(json!({ "target": t.json(), "look": g.look, "amount": g.look_amount, "looks": list }));
    }
    let mut g = read(s, &t)?;
    if let Some(n) = name {
        g.look = look_name(cmd, n)?;
        g.look_amount = 100.0;
    }
    if let Some(a) = amount {
        g.set("lookAmount", a);
    }
    write(s, cmd, t.clone(), Some(g))?;
    let t = again(s, t);
    answer(s, &t, String::new())
}

const GRADE: Guide = guide("render.grade", &[Q::Text { key: "words", msg: "What should change? (warmer, a little more contrast)", optional: false }]);
const LOOK: Guide = guide(
    "render.look",
    &[
        Q::Text { key: "look", msg: "Enter name of the look (natural, warm evening, magazine...), or none", optional: false },
        guide::num("amount", "Specify how much of it in percent", 100.0),
    ],
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("render.grade", "Colour of the Picture", run_grade)
            .menu(&["3D", "Colour of the Picture"])
            .params(
                "{target?: drawing (default: every picture) | name or handle of a camera or animation, words?: \"warmer, a little more contrast\", exposure? (stops, -5 to 5), contrast?, highlights?, shadows?, whites?, blacks?, temperature?, tint?, saturation?, vibrance?, vignette? (-100 to 100), sharpness?, glow?, grain?, softness?, shadowsAmount?, lightsAmount?, lookAmount? (0 to 100), shadowsColor?, lightsColor? (#rrggbb), curve?: [[from, to], ...] (0 to 1), look?, add?: {contrast: 5, ...}, grade?: {...} (in place of all), reset?, copyTo?: all|[names]} \u{2192} {target, grade, own, withTheirOwn, message?}; without changes it answers what is set",
            )
            .interactive(|_| guide::run(&GRADE)),
        CommandSpec::new("render.look", "Look of the Picture", run_look)
            .menu(&["3D", "Look of the Picture"])
            .params("{look?: name|none, amount? (0 to 100), target?: drawing|name or handle of a camera or animation} \u{2192} {target, grade, own}; without `look` it lists the looks")
            .interactive(|_| guide::run(&LOOK)),
    ]
}
