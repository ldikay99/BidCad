//! `model3d.fromPlan`: the floor plan of the drawing becomes a furnished 3D model in one step.
//! The recognition itself is [`bidcad_scene::plan`]; this command reads its options, puts the
//! result in the drawing and tells what was found, assumed and left out.

use crate::order::Arrange as _;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use bidcad_doc::{Drawing, EntityKind, FromPlan3d, Handle, Model3d, PlanRun3d};
use bidcad_geom::Vec2;
use bidcad_scene::plan::{self, LayerRule, PlanChoice, PlanObject, PlanOptions, PlanResult, RoofChoice};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide, point};
use super::measure::{Unit, closest};
use super::storeys::{self, Said, checks};
use super::{check, flag, in_model_space, layers3d, pick};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

pub const CMD: &str = "model3d.fromplan";
/// `info` entry that says where an object comes from.
pub const FROM: &str = "from";
/// Its value for objects this command made.
pub const PLAN: &str = "plan";
/// Most objects of each list in the answer.
const LISTED: usize = 500;

/// What says how the plan is read.
const FIELDS: &[&str] = &[
    "units",
    "drawingUnits",
    "handles",
    "area",
    "window",
    "p1",
    "p2",
    "hiddenLayers",
    "metresPerUnit",
    "layers",
    "plans",
    "wallHeight",
    "heightFromLevels",
    "wallThickness",
    "centreLineThickness",
    "slabThickness",
    "maxGap",
    "openings",
    "doorOpen",
    "floors",
    "ceilings",
    "roof",
    "roofAngle",
    "overhang",
    "parapet",
    "furniture",
    "site",
    "services",
    "lamps",
    "sun",
    "cameras",
    "materials",
];

/// Reads a length of the parameters into metres.
struct Lengths(Unit);

impl Lengths {
    fn one(&self, key: &str, v: &Value) -> Result<f64> {
        let m = self.0.read(v).map(|v| v / self.0.per_metre).filter(|v| *v >= 0.0);
        m.ok_or_else(|| bad(CMD, format!("`{key}` must be a length, zero or more: a number in {}, or a text like \"270 cm\"", self.0.name)))
    }
    fn set(&self, p: &Value, key: &str, slot: &mut f64) -> Result<()> {
        if let Some(v) = p.get(key).filter(|v| !v.is_null()) {
            *slot = self.one(key, v)?;
        }
        Ok(())
    }
}

fn within(key: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if (lo..=hi).contains(&v) { Ok(()) } else { Err(bad(CMD, format!("`{key}` must be from {lo} to {hi} metres: it is {v:.3}"))) }
}

/// What says what to do with it.
const OWN: &[&str] = &["preview", "keep", "follow", "answers", "accept"];

fn unknown(at: &str, key: &str, known: &[&str]) -> crate::EngineError {
    let near = closest(key, known.iter().copied()).map(|n| format!(" Did you mean `{n}`?")).unwrap_or_default();
    bad(CMD, format!("There is no option `{at}{key}`.{near} Use {}.", known.join(", ")))
}

/// Names and values of an object parameter, refusing names that do not exist.
fn entries<'a>(p: &'a Value, key: &str, known: &[&str]) -> Result<Vec<(&'a String, &'a Value)>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(Vec::new()) };
    let o = v.as_object().ok_or_else(|| bad(CMD, format!("`{key}` must be an object with any of: {}", known.join(", "))))?;
    if let Some(k) = o.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(unknown(&format!("{key}."), k, known));
    }
    Ok(o.iter().filter(|(_, v)| !v.is_null()).collect())
}

fn rules(p: &Value) -> Result<Vec<LayerRule>> {
    let read = |pattern: &str, role: &Value| -> Result<LayerRule> {
        let role = serde_json::from_value(role.clone()).map_err(|_| {
            bad(CMD, format!("The role of layer \"{pattern}\" must be one of: wall, door, window, stair, column, railing, furniture, fixture, soft, site, plant, pool, fence, overhead, pattern, annotation, light, cold, hot, drain, vent, gas, supply, return, exhaust, power, data, ignore"))
        })?;
        Ok(LayerRule { pattern: pattern.to_string(), role })
    };
    match p.get("layers") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Object(o)) => o.iter().take(1000).map(|(k, v)| read(k, v)).collect(),
        Some(Value::Array(a)) => a
            .iter()
            .take(1000)
            .map(|r| match (r.get("pattern").and_then(Value::as_str), r.get("role")) {
                (Some(k), Some(v)) => read(k, v),
                _ => Err(bad(CMD, "Each entry of `layers` must be {\"pattern\": \"A-WALL*\", \"role\": \"wall\"}")),
            })
            .collect(),
        Some(_) => Err(bad(CMD, "`layers` must be an object like {\"A-WALL*\": \"wall\", \"A-FURN\": \"furniture\"}")),
    }
}

fn roof(p: &Value, l: &Lengths, base: RoofChoice) -> Result<RoofChoice> {
    if ["roof", "roofAngle", "overhang", "parapet"].iter().all(|k| p.get(*k).is_none_or(Value::is_null)) {
        return Ok(base);
    }
    // Everything about the roof in one object, or the kind alone with its measures beside it.
    let r = p.get("roof").filter(|v| !v.is_null());
    let (kind, own) = match r {
        Some(Value::Object(o)) => {
            if let Some(k) = o.keys().find(|k| !["type", "kind", "angle", "overhang", "parapet"].contains(&k.as_str())) {
                return Err(unknown("roof.", k, &["kind", "angle", "overhang", "parapet"]));
            }
            (o.get("kind").or_else(|| o.get("type")).cloned(), r.cloned().unwrap_or_default())
        }
        Some(Value::Bool(false)) => (Some(json!("none")), Value::Null),
        v => (v.cloned(), json!({ "angle": p.get("roofAngle"), "overhang": p.get("overhang"), "parapet": p.get("parapet") })),
    };
    let sloped = p.get("roofAngle").is_some_and(|v| !v.is_null());
    let kind = match &kind {
        None => if sloped { "gable" } else { "flat" }.to_string(),
        Some(k) => k.as_str().map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default(),
    };
    let angle = super::num_opt(CMD, &own, "angle")?.unwrap_or(25.0);
    if !(2.0..=70.0).contains(&angle) {
        return Err(bad(CMD, "The slope of the roof must be from 2 to 70 degrees."));
    }
    let (mut overhang, mut parapet) = (0.5, 0.4);
    l.set(&own, "overhang", &mut overhang)?;
    l.set(&own, "parapet", &mut parapet)?;
    within("overhang", overhang, 0.0, 3.0)?;
    within("parapet", parapet, 0.0, 5.0)?;
    let angle = angle.to_radians();
    match kind.as_str() {
        "flat" => Ok(RoofChoice::Flat { parapet }),
        "gable" => Ok(RoofChoice::Gable { angle, overhang }),
        "hip" => Ok(RoofChoice::Hip { angle, overhang }),
        "none" => Ok(RoofChoice::None),
        _ => Err(bad(CMD, "`roof` must be one of: flat, gable, hip, none")),
    }
}

/// Refuse parameters that do not exist: `own` are those of the command besides the options.
pub fn known_only(p: &Value, own: &[&str]) -> Result<()> {
    let all: Vec<&str> = own.iter().chain(FIELDS).copied().collect();
    match p.as_object().and_then(|o| o.keys().find(|k| !all.contains(&k.as_str()))) {
        Some(k) => Err(unknown("", k, &all)),
        None => Ok(()),
    }
}

/// Whether there is any option of the recognition among the parameters.
pub fn has_options(p: &Value) -> bool {
    p.as_object().is_some_and(|o| {
        o.iter().any(|(k, v)| !v.is_null() && FIELDS.contains(&k.as_str()) && !["units", "drawingUnits", "area"].contains(&k.as_str()))
    })
}

/// The options of the recognition from the parameters of the command; what is not said is as in
/// `base`.
pub fn options(s: &Session, p: &Value, base: PlanOptions) -> Result<PlanOptions> {
    let unit = storeys::unit_of(CMD, s, p)?;
    let l = Lengths(unit);
    let mut o = PlanOptions { roof: roof(p, &l, base.roof)?, ..base };
    if p.get("layers").is_some_and(|v| !v.is_null()) {
        o.layers = rules(p)?;
    }
    if p.get("handles").is_some_and(|v| !v.is_null()) {
        o.only = Some(crate::cmd::targets(s, p)?.into_iter().collect::<BTreeSet<Handle>>());
    }
    let corners: Vec<Vec2> = match p.get("window").filter(|v| !v.is_null()) {
        Some(_) => crate::cmd::points_param(p, "window")
            .filter(|w| w.len() == 2)
            .ok_or_else(|| bad(CMD, "`window` must be two opposite corners in drawing units: [[x, y], [x, y]]"))?,
        None => pick(CMD, p, "p1")?.into_iter().chain(pick(CMD, p, "p2")?).collect(),
    };
    if let [a, b] = corners.as_slice() {
        if (a.x - b.x).abs() <= 1e-9 || (a.y - b.y).abs() <= 1e-9 {
            return Err(bad(CMD, "The corners of the window must be apart in both directions."));
        }
        o.window = Some([Vec2::new(a.x.min(b.x), a.y.min(b.y)), Vec2::new(a.x.max(b.x), a.y.max(b.y))]);
    }
    if let Some(m) = super::size_opt(CMD, p, "metresPerUnit")? {
        if !(1e-6..=1e4).contains(&m) {
            return Err(bad(CMD, "`metresPerUnit` must be from 0.000001 to 10000 (0.001 for millimetres)"));
        }
        o.metres_per_unit = Some(m);
    }
    match p.get("plans") {
        None | Some(Value::Null) => {}
        Some(Value::String(t)) if t.eq_ignore_ascii_case("all") => o.plans = PlanChoice::default(),
        Some(v) => {
            let list = v.as_array().and_then(|a| a.iter().take(100).map(|n| usize::try_from(n.as_u64()?).ok()).collect::<Option<Vec<_>>>());
            o.plans = PlanChoice::Pick(
                list.filter(|l| !l.is_empty())
                    .ok_or_else(|| bad(CMD, "`plans` must be \"all\" or a list of the numbers `preview` shows, lowest storey first: [0, 1]"))?,
            );
        }
    }
    l.set(p, "wallHeight", &mut o.wall_height)?;
    within("wallHeight", o.wall_height, 1.0, 20.0)?;
    // A height that was asked for wins over the levels written on the plans.
    let asked = p.get("wallHeight").is_some_and(|v| !v.is_null());
    o.height_from_levels = flag(CMD, p, "heightFromLevels", o.height_from_levels && !asked)?;
    if let Some(v) = p.get("wallThickness").filter(|v| !v.is_null()) {
        let Some([a, b]) = v.as_array().map(Vec::as_slice) else {
            return Err(bad(CMD, "`wallThickness` must be the thinnest and the thickest wall to look for: [0.05, 0.5]"));
        };
        o.wall_thickness = [l.one("wallThickness[0]", a)?, l.one("wallThickness[1]", b)?];
        let [a, b] = o.wall_thickness;
        if !(a > 0.005 && b > a && b <= 2.0) {
            return Err(bad(CMD, "`wallThickness` must go from more than 5 mm to at most 2 m, the thinner first."));
        }
    }
    for (key, slot, lo, hi) in [
        ("centreLineThickness", &mut o.centre_line_thickness, 0.01, 2.0),
        ("slabThickness", &mut o.slab_thickness, 0.02, 2.0),
        ("maxGap", &mut o.max_gap, 0.0, 10.0),
    ] {
        l.set(p, key, slot)?;
        within(key, *slot, lo, hi)?;
    }
    openings(p, &l, &mut o)?;
    if let Some(v) = super::num_opt(CMD, p, "doorOpen")? {
        if !(0.0..=1.0).contains(&v) {
            return Err(bad(CMD, "`doorOpen` must be from 0 (closed) to 1 (wide open)"));
        }
        o.door_open = v;
    }
    for (key, slot) in [
        ("hiddenLayers", &mut o.hidden_layers),
        ("floors", &mut o.floors),
        ("ceilings", &mut o.ceilings),
        ("furniture", &mut o.furniture),
        ("site", &mut o.site),
        ("services", &mut o.services),
        ("lamps", &mut o.lamps),
        ("sun", &mut o.sun),
        ("cameras", &mut o.cameras),
    ] {
        *slot = flag(CMD, p, key, *slot)?;
    }
    materials(s, p, &mut o)?;
    Ok(o)
}

fn openings(p: &Value, l: &Lengths, o: &mut PlanOptions) -> Result<()> {
    const KINDS: &[&str] = &["door", "slidingDoor", "glassSlider", "garageDoor", "window", "pictureWindow", "highWindow", "kitchenWindow", "passage"];
    let k = &mut o.openings;
    for (kind, v) in entries(p, "openings", KINDS)? {
        let slot = match kind.as_str() {
            "door" => &mut k.door,
            "slidingDoor" => &mut k.sliding_door,
            "glassSlider" => &mut k.glass_slider,
            "garageDoor" => &mut k.garage_door,
            "window" => &mut k.window,
            "pictureWindow" => &mut k.picture_window,
            "highWindow" => &mut k.high_window,
            "kitchenWindow" => &mut k.kitchen_window,
            _ => &mut k.passage,
        };
        let at = format!("openings.{kind}");
        let form = || bad(CMD, format!("`{at}` must say the height of its bottom and its top: {{\"sill\": 0.9, \"head\": 2.1}}"));
        let size = v.as_object().filter(|o| o.keys().all(|k| k == "sill" || k == "head")).ok_or_else(form)?;
        for (key, v) in size {
            let m = l.one(&format!("{at}.{key}"), v)?;
            *if key == "sill" { &mut slot.sill } else { &mut slot.head } = m;
        }
        if slot.head <= slot.sill {
            return Err(bad(CMD, format!("`{at}.head` must be above its sill")));
        }
    }
    Ok(())
}

fn materials(s: &Session, p: &Value, o: &mut PlanOptions) -> Result<()> {
    let m = &mut o.materials;
    let d = s.doc()?;
    let name = |at: &str, v: &Value| -> Result<String> {
        let t = v.as_str().map(str::trim).ok_or_else(|| bad(CMD, format!("`{at}` must be the name of a material")))?;
        if super::catalogue::material_known(d, t) {
            return Ok(t.to_string());
        }
        let near = closest(t, super::catalogue::library_materials().iter().map(|m| m.name.as_str())).map(|n| format!(" Did you mean \"{n}\"?"));
        Err(refused(CMD, format!("`{at}`: there is no material \"{t}\".{} model3d.materials lists them.", near.unwrap_or_default())))
    };
    for (key, v) in entries(p, "materials", &["wall", "ceiling", "roof", "pitchedRoof", "slab", "column", "floors"])? {
        let slot = match key.as_str() {
            "wall" => &mut m.wall,
            "ceiling" => &mut m.ceiling,
            "roof" => &mut m.roof,
            "pitchedRoof" => &mut m.pitched_roof,
            "slab" => &mut m.slab,
            "column" => &mut m.column,
            _ => {
                let list = v
                    .as_object()
                    .ok_or_else(|| bad(CMD, "`materials.floors` must be an object like {\"kitchen\": \"tile.stone\", \"other\": \"floor.oak\"}"))?;
                for (room, v) in list {
                    let kind = serde_json::from_value(json!(room)).map_err(|_| {
                        bad(CMD, format!("`materials.floors.{room}`: rooms are living, kitchen, dining, bedroom, study, hall, bathroom, wc, laundry, storage, closet, plant, garage, stairs, terrace, pool, driveway, carport, garden and other"))
                    })?;
                    m.floors.insert(kind, name(&format!("materials.floors.{room}"), v)?);
                }
                continue;
            }
        };
        *slot = name(&format!("materials.{key}"), v)?;
    }
    Ok(())
}

/// Objects marked as made from the plan. A copy somebody made of one is marked as well.
pub fn marked(d: &Drawing) -> impl Iterator<Item = Handle> + '_ {
    let from = |m: &Model3d| m.info.get(FROM).is_some_and(|v| v == PLAN);
    d.model.iter().filter(move |e| matches!(&e.kind, EntityKind::Model3d(m) if from(m))).map(|e| e.handle)
}

/// Objects an earlier run made, that are still there.
fn earlier(d: &Drawing) -> Vec<Handle> {
    match &d.scene3d.from_plan {
        Some(l) if !l.runs.is_empty() => l.made().map(|m| m.handle).filter(|h| super::follow::model_of(d, *h).is_some()).collect(),
        // Made before the drawing kept what they come from.
        _ => marked(d).collect(),
    }
}

/// There is nothing to update.
pub fn none_yet() -> crate::EngineError {
    refused(super::follow::UPDATE, "There is no 3D model made from the plan yet: run 3D from Plan first.")
}

pub fn several() -> crate::EngineError {
    refused(
        super::follow::UPDATE,
        "This model was made in several times, each with its own settings: update it without options, or make it again with 3D from Plan.",
    )
}

/// What the answer says about the result, with handles as the drawing shows them.
pub fn report(r: &PlanResult) -> Map<String, Value> {
    let p = &r.report;
    let left: Vec<Value> = p
        .left_out
        .iter()
        .take(LISTED)
        .map(|l| json!({ "handle": l.handle.hex(), "what": l.what, "reason": l.reason, "suggestion": l.suggestion }))
        .collect();
    let more = p.left_out_more + p.left_out.len().saturating_sub(LISTED);
    let mut o = Map::new();
    for (k, v) in [
        ("counts", json!(p.counts)),
        ("rooms", json!(p.rooms)),
        ("plans", json!(p.plans)),
        ("levels", json!(r.levels)),
        ("metresPerUnit", json!(p.metres_per_unit)),
        ("assumptions", json!(p.assumptions)),
        ("warnings", json!(p.warnings)),
        ("leftOut", json!(left)),
        ("leftOutMore", json!(more)),
        ("unsure", json!(p.unsure.iter().take(LISTED).map(|x| unsure(x, p.metres_per_unit)).collect::<Vec<_>>())),
    ] {
        o.insert(k.into(), v);
    }
    o
}

/// What may be there too and stays lines: points as they are drawn, lengths in metres.
fn unsure(x: &plan::Unsure, metre: f64) -> Value {
    let m = |v: f64| (v * metre * 1e6).round() / 1e6;
    json!({
        "what": x.what,
        "likely": x.likely,
        "line": x.line.map(|p| [p.x, p.y]),
        "length": m(x.line[0].dist(x.line[1])),
        "thickness": m(x.thickness),
        "handles": x.handles.iter().take(50).map(|h| h.hex()).collect::<Vec<_>>(),
        "reason": x.reason,
    })
}

/// What stays lines and why, in a sentence.
fn as_lines(p: &plan::PlanReport) -> String {
    let count = |what: &str| p.unsure.iter().filter(|x| x.what == what).count();
    let one = |n: usize, one: &str, more: &str| if n == 0 { None } else { Some(format!("{n} {}", if n == 1 { one } else { more })) };
    let parts = [
        one(count("wall"), "pair of lines may be a wall", "pairs of lines may be walls"),
        one(count("thing"), "outline may be a piece of furniture", "outlines may be pieces of furniture"),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    if parts.is_empty() {
        return String::new();
    }
    let it = if p.unsure.len() == 1 { "It stays as it is drawn" } else { "They stay as they are drawn" };
    format!(" {}, but the drawing does not settle it. {it}: see `unsure`.", parts.join(" and "))
}

fn doubtful(x: &PlanObject, handle: Option<&str>) -> Option<Value> {
    let sure = x.model.info.get("confidence")?;
    let at = x.model.origin();
    Some(json!({
        "handle": handle, "name": x.model.name, "confidence": sure.parse::<f64>().ok(), "doubt": x.model.info.get("doubt"), "at": [at.x, at.y],
        "sources": x.sources.iter().take(20).map(|h| h.hex()).collect::<Vec<_>>(),
        "suggestion": "Look at it in the 3D view: keep it, or replace or erase it.",
    }))
}

fn nothing(r: &PlanResult) -> crate::EngineError {
    let why = r.report.warnings.first().cloned().unwrap_or_else(|| "No walls were found in the drawing.".into());
    refused(
        CMD,
        format!(
            "{why} Show the layers of the plan, choose it with a window, or say which layer has the walls, for example {{\"layers\": {{\"A-WALL\": \"wall\"}}}}."
        ),
    )
}

/// What the last preview found: creating the model right after it need not read the plan again.
struct Seen {
    /// Any change of the drawing makes another one of it, and so does closing it.
    doc: Weak<Drawing>,
    options: PlanOptions,
    found: Arc<PlanResult>,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
/// Most of them kept: a drawing seldom has more than one plan converted by itself.
const MAX_SEEN: usize = 4;

/// The plan of the drawing, and whether it was known: it is as long as nothing the recognition
/// reads has changed. `keep` it for the next call, which mostly asks for the same.
pub fn recognised(doc: &Arc<Drawing>, options: PlanOptions, keep: bool) -> (Arc<PlanResult>, bool) {
    let seen = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let same = |x: &Seen| x.options == options && x.doc.upgrade().is_some_and(|d| Arc::ptr_eq(&d, doc) || plan::same_plan(&d, doc));
    let known = {
        let mut l = seen();
        l.retain(|x| x.doc.strong_count() > 0);
        let at = l.iter().position(same);
        at.map(|i| l.remove(i).found)
    };
    let (found, was) = match known {
        Some(f) => (f, true),
        None => (Arc::new(plan::recognise(doc, &options)), false),
    };
    if keep {
        let mut l = seen();
        if l.len() >= MAX_SEEN {
            l.remove(0);
        }
        l.push(Seen { doc: Arc::downgrade(doc), options, found: found.clone() });
    }
    (found, was)
}

/// The drawing `doc` has the plan another one had, of which `known` is what was read: only its
/// model changed.
pub fn still_seen(doc: &Arc<Drawing>, options: PlanOptions, known: Arc<PlanResult>) {
    let mut l = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    l.retain(|x| x.options != options && x.doc.strong_count() > 0);
    if l.len() >= MAX_SEEN {
        l.remove(0);
    }
    l.push(Seen { doc: Arc::downgrade(doc), options, found: known });
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(CMD, s)?;
    known_only(p, OWN)?;
    let (preview, keep) = (flag(CMD, p, "preview", false)?, flag(CMD, p, "keep", false)?);
    let before = s.doc()?.scene3d.from_plan.clone().unwrap_or_default();
    // A model beside another one is read by itself: the storeys are those of the first.
    let own = !keep || before.runs.is_empty();
    let stored = if own { storeys::kept(s.doc()?) } else { None };
    let mut base = storeys::pending(stored.as_ref()).unwrap_or_default();
    if own && base.said.is_empty() {
        // What was said about the plan holds for the next model of it too.
        base.said = super::follow::first_settings(s.doc()?).map(|o| o.said).unwrap_or_default();
    }
    let mut o = options(s, p, base)?;
    let read = storeys::read(CMD, &s.state()?.doc.clone(), storeys::choose_again(stored, p), o.clone(), &Said::of(CMD, p)?, true)?;
    let r = read.found.clone();
    // What was picked is in the storeys from here on.
    o.storeys = None;
    let mut answer = report(&r);
    answer.insert("preview".into(), json!(preview));
    answer.insert("storeys".into(), json!(storeys::storeys_json(&read, &storeys::unit_of(CMD, s, p)?)));
    answer.insert("questions".into(), json!(storeys::questions_json(&read)));
    if preview {
        answer.insert("made".into(), json!(0));
        answer.insert("doubtful".into(), json!(r.objects.iter().filter_map(|x| doubtful(x, None)).take(LISTED).collect::<Vec<_>>()));
        answer.insert("message".into(), json!(sentence(&r, r.objects.len(), 0, true)));
        return Ok(Value::Object(answer));
    }
    if r.objects.is_empty() {
        return Err(nothing(&r));
    }
    if let Some(why) = storeys::unanswered(&r).or_else(|| storeys::impossible(&read)) {
        return Err(refused(CMD, why));
    }
    let follow = flag(CMD, p, "follow", before.follow)?;
    if keep && before.runs.len() >= bidcad_doc::MAX_PLAN_RUNS {
        return Err(refused(CMD, "There are too many models made one beside the other: make this one without keeping the others."));
    }
    let old = if keep { Vec::new() } else { earlier(s.doc()?) };
    for h in &old {
        super::unlocked(CMD, s, *h)?;
    }
    let (settings, newer) = super::follow::keep_settings(s.doc()?, &o);
    let d = s.doc_mut()?;
    for h in &old {
        d.remove_entity(*h);
    }
    let mut ids = super::document::Ids::of(s);
    let mut handles: Vec<Option<Handle>> = Vec::with_capacity(r.objects.len());
    let mut warnings = r.report.warnings.clone();
    let mut unsure = Vec::new();
    let mut record = Vec::with_capacity(r.objects.len());
    for x in &r.objects {
        let mut m = super::follow::prepared(s, x);
        ids.name(&mut m);
        if let Err(e) = check::model(&m) {
            warnings.push(format!("{} could not be made: {}", if m.name.is_empty() { m.shape.type_name() } else { &m.name }, e.message));
            handles.push(None);
            continue;
        }
        let base = Arc::new(m.clone());
        let h = s.add_entity(EntityKind::Model3d(Box::new(m)))?;
        layers3d::put(s, h, &x.layer)?;
        record.push(super::follow::record(x, h, base));
        if unsure.len() < LISTED {
            unsure.extend(doubtful(x, Some(&h.hex())));
        }
        handles.push(Some(h));
    }
    let made: Vec<Handle> = handles.iter().flatten().copied().collect();
    let sc = &mut s.doc_mut()?.scene3d;
    if keep {
        for l in &r.levels {
            if !sc.levels.iter().any(|o| o.name.eq_ignore_ascii_case(&l.name)) {
                sc.levels.push(l.clone());
            }
        }
        sc.levels.arrange_by(|a, b| a.elevation.total_cmp(&b.elevation));
    } else {
        sc.levels.clone_from(&r.levels);
        if !sc.levels.iter().any(|l| l.name.eq_ignore_ascii_case(&sc.current_level)) {
            sc.current_level.clear();
        }
    }
    if let Some(n) = r.scene.north {
        sc.north = n;
    }
    sc.ground_level = r.scene.ground_level;
    sc.ground = true;
    sc.sun = r.scene.sun;
    let camera = r.scene.camera.and_then(|i| handles.get(i).copied().flatten());
    let gone = old.iter().any(|h| h.hex().eq_ignore_ascii_case(&sc.camera));
    if let Some(h) = camera {
        sc.camera = h.hex();
    } else if gone {
        sc.camera.clear();
    }
    if own {
        // (The settings of the proposal are those of the model now.)
        sc.storeys = Some(Arc::new(bidcad_doc::Storeys3d { options: None, ..read.storeys.clone() }.sane()));
    }
    let known = serde_json::from_value(settings.clone()).unwrap_or(o);
    let mut runs = if keep { before.runs.clone() } else { Vec::new() };
    runs.push(PlanRun3d { options: settings, newer, scene: super::follow::gave(&r), made: record });
    sc.from_plan = Some(Arc::new(FromPlan3d { follow, runs }));
    let doc = s.state()?.doc.clone();
    let known = if own { super::follow::first_reading(&doc).unwrap_or(known) } else { known };
    still_seen(&doc, known, r.clone());
    answer.insert("follow".into(), json!(follow));
    answer.insert("warnings".into(), json!(warnings));
    answer.insert("doubtful".into(), json!(unsure));
    answer.insert("made".into(), json!(made.len()));
    answer.insert("replaced".into(), json!(old.len()));
    answer.insert("camera".into(), json!(camera.map(Handle::hex)));
    answer.insert("handles".into(), json!(made.iter().map(|h| h.hex()).collect::<Vec<_>>()));
    // One beside another is no building by itself: the first one is looked at.
    let read = if own { read } else { storeys::now(CMD, s)? };
    let open = checks::put(s, &read, &mut answer)?;
    answer.insert("message".into(), json!(format!("{}{}", sentence(&r, made.len(), old.len(), false), checks::told(open))));
    Ok(Value::Object(answer))
}

fn sentence(r: &PlanResult, made: usize, replaced: usize, preview: bool) -> String {
    let p = &r.report;
    let many = |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    let count = |k: &str| p.counts.get(k).copied().unwrap_or(0);
    let mut t = format!(
        "{} {}: {}, {}, {}, {}.",
        if preview { "The plan would become" } else { "The plan became" },
        many(made, "3D object", "3D objects"),
        many(count("walls"), "wall", "walls"),
        many(count("doors") + count("sliding doors") + count("garage doors"), "door", "doors"),
        many(count("windows"), "window", "windows"),
        many(p.rooms.len(), "room", "rooms"),
    );
    if preview && !r.questions.is_empty() {
        t += &format!(" {} about the storeys to answer first: see `questions`.", many(r.questions.len(), "question", "questions"));
    }
    if replaced > 0 {
        t += &format!(" It took the place of the {} made from the plan before.", many(replaced, "object", "objects"));
    }
    if p.doubtful > 0 {
        t += &format!(" {} to look at: see `doubtful`.", many(p.doubtful, "object needs somebody", "objects need somebody"));
    }
    t += &as_lines(p);
    let left = p.left_out.len() + p.left_out_more;
    if left > 0 {
        t += &format!(" {} of the plan left out: see `leftOut`.", many(left, "object was", "objects were"));
    }
    if !preview {
        t += " VIEW3D shows the model.";
    }
    t
}

fn by_window(a: &Map<String, Value>) -> bool {
    a.get("area").and_then(Value::as_str) == Some("window")
}
const FROM_PLAN: Guide = guide(
    CMD,
    &[
        Q::Choice { key: "area", msg: "Which part of the drawing?", options: &[("Whole drawing", "whole"), ("wIndow", "window")] },
        Q::If { when: by_window, ask: &point("p1", "Specify first corner around the plan") },
        Q::If { when: by_window, ask: &Q::Corner { key: "p2", msg: "Specify opposite corner", from: "p1" } },
        Q::Num { key: "wallHeight", msg: "Specify wall height, or press Enter for the one of the plan (else 2.7 m)", def: Def::Skip },
        Q::Choice { key: "roof", msg: "Which kind of roof?", options: &[("Flat", "flat"), ("Gable", "gable"), ("Hip", "hip"), ("None", "none")] },
    ],
)
.options(&[
    ("fUrniture", Q::YesNo { key: "furniture", msg: "Furnish it from the plan?", default: true }),
    ("Keep", Q::YesNo { key: "keep", msg: "Keep what was made from the plan before?", default: false }),
    ("Accept", Q::YesNo { key: "accept", msg: "Take what is proposed for the storeys where the plan does not say it?", default: true }),
])
.fixed(&[("drawingUnits", true)]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "3D from Plan", run)
            .menu(&["3D", "3D from Plan"])
            .alias(&["planto3d", "3dfromplan"])
            .params(
                "{preview? (true: only report), keep? (true: do not replace what an earlier run made), follow? (true: keep the model up to date with the plan from here on), answers? (to the `questions` a preview or model3d.storeys gives: {\"height:1\": 3.2, \"order\": [1, 2]} or {\"height:1\": {option: 0}}; nothing is built while one is open), accept? (true: what is not answered is as it is proposed), units? (m|cm|mm|ft|in|drawing, for the lengths here; default m), handles? | window?: [[x, y], [x, y]] (drawing units; default: the whole drawing), wallHeight? (2.7; else from the levels on the plan), heightFromLevels?, roof?: flat|gable|hip|none | {kind, angle? (degrees), overhang?, parapet?}, layers?: {\"A-WALL*\": \"wall\"}, plans?: \"all\" | [0, 1], floors?, ceilings?, furniture?, site?, services?, lamps?, sun?, cameras?, doorOpen? (0 to 1), wallThickness?: [thinnest, thickest], centreLineThickness?, slabThickness?, maxGap?, openings?: {door|slidingDoor|glassSlider|garageDoor|window|pictureWindow|highWindow|kitchenWindow|passage: {sill, head}}, materials?: {wall, ceiling, roof, pitchedRoof, slab, column, floors: {kitchen: name, other: name}}, hiddenLayers?, metresPerUnit?} \u{2192} {made, replaced, follow, counts, rooms, plans, levels, storeys, questions, assumptions, warnings, doubtful: [{handle, name, confidence, doubt, suggestion}], leftOut: [{handle, what, reason, suggestion}], unsure (what stays lines): [{what: wall|thing, likely (a component), line, length, thickness, handles, reason}], camera, handles, findings: [as model3d.check], findingsMore, errors, dismissed (how many), note, message}. The 2D plan stays as it is",
            )
            .interactive(|_| guide::run(&FROM_PLAN)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_read_once_until_it_changes() {
        let doc = Arc::new(Drawing::new_metric());
        let thick = PlanOptions { max_gap: 9.0, ..PlanOptions::default() };
        let known = |doc: &Arc<Drawing>, o: &PlanOptions, keep: bool| recognised(doc, o.clone(), keep).1;
        let plain = PlanOptions::default();
        assert!(!known(&doc, &plain, true));
        assert!(known(&doc, &plain, true));
        assert!(!known(&doc, &thick, true), "other options");
        assert!(known(&doc, &thick, false), "creating after the preview");
        assert!(!known(&doc, &thick, true), "kept for one creation only");
        let mut next = (*doc).clone();
        next.scene3d.ground = true;
        let next = Arc::new(next);
        assert!(known(&next, &thick, true), "the plan is as it was");
        let mut next = (*next).clone();
        let line = EntityKind::Line(bidcad_doc::Line { a: bidcad_geom::Vec3::ZERO, b: bidcad_geom::Vec3::new(1.0, 0.0, 0.0) });
        next.add(&bidcad_doc::Space::Model, bidcad_doc::Common::default(), line).unwrap();
        assert!(!known(&Arc::new(next), &thick, false), "the plan changed");
        drop(doc);
    }
}
