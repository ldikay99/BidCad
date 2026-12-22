//! `model3d.fromPlan`: the floor plan of the drawing becomes a furnished 3D model in one step.
//! The recognition itself is [`bidcad_scene::plan`]; this command reads its options, puts the
//! result in the drawing and tells what was found, assumed and left out.

use crate::order::Arrange as _;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use bidcad_doc::{Drawing, EntityKind, Handle, Model3d};
use bidcad_geom::Vec2;
use bidcad_scene::plan::{self, LayerRule, PlanChoice, PlanObject, PlanOptions, PlanResult, RoofChoice};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide, point};
use super::measure::{Unit, closest};
use super::{check, complete, flag, in_model_space, layers3d, per_metre, pick};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

const CMD: &str = "model3d.fromplan";
/// `info` entry that says where an object comes from.
pub const FROM: &str = "from";
/// Its value for objects this command made.
pub const PLAN: &str = "plan";
/// Most objects of each list in the answer.
const LISTED: usize = 500;

const FIELDS: &[&str] = &[
    "preview",
    "keep",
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

fn roof(p: &Value, l: &Lengths) -> Result<RoofChoice> {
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

/// The options of the recognition from the parameters of the command.
fn options(s: &Session, p: &Value) -> Result<PlanOptions> {
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !FIELDS.contains(&k.as_str()))) {
        return Err(unknown("", k, FIELDS));
    }
    let u = per_metre(s);
    let unit = match p.get("units").filter(|v| !v.is_null()) {
        _ if flag(CMD, p, "drawingUnits", false)? => Unit::named("drawing", u),
        None => Unit::named("m", u),
        Some(v) => v.as_str().and_then(|t| Unit::named(t, u)),
    };
    let unit = unit.ok_or_else(|| bad(CMD, "`units` must be one of: m, cm, mm, ft, in, drawing"))?;
    let l = Lengths(unit);
    let mut o = PlanOptions { layers: rules(p)?, roof: roof(p, &l)?, ..PlanOptions::default() };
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
        Some(Value::String(t)) if t.eq_ignore_ascii_case("all") => {}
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
    o.height_from_levels = flag(CMD, p, "heightFromLevels", !asked)?;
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

/// Objects an earlier run made.
fn earlier(s: &Session) -> Result<Vec<Handle>> {
    let from = |m: &Model3d| m.info.get(FROM).is_some_and(|v| v == PLAN);
    Ok(s.doc()?.model.iter().filter(|e| matches!(&e.kind, EntityKind::Model3d(m) if from(m))).map(|e| e.handle).collect())
}

/// What the answer says about the result, with handles as the drawing shows them.
fn report(r: &PlanResult) -> Map<String, Value> {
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
    ] {
        o.insert(k.into(), v);
    }
    o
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

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// The plan of the drawing, and whether it was known. `keep` it for the next call, which mostly
/// asks for the same.
fn recognised(doc: &Arc<Drawing>, options: PlanOptions, keep: bool) -> (Arc<PlanResult>, bool) {
    let seen = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let same = |x: &Seen| x.options == options && x.doc.upgrade().is_some_and(|d| Arc::ptr_eq(&d, doc));
    let known = seen().take_if(|x| !keep || same(x)).filter(same).map(|x| x.found);
    let (found, was) = match known {
        Some(f) => (f, true),
        None => (Arc::new(plan::recognise(doc, &options)), false),
    };
    if keep {
        *seen() = Some(Seen { doc: Arc::downgrade(doc), options, found: found.clone() });
    }
    (found, was)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(CMD, s)?;
    let o = options(s, p)?;
    let (preview, keep) = (flag(CMD, p, "preview", false)?, flag(CMD, p, "keep", false)?);
    let (r, _) = recognised(&s.state()?.doc, o, preview);
    let mut answer = report(&r);
    answer.insert("preview".into(), json!(preview));
    if preview {
        answer.insert("made".into(), json!(0));
        answer.insert("doubtful".into(), json!(r.objects.iter().filter_map(|x| doubtful(x, None)).take(LISTED).collect::<Vec<_>>()));
        answer.insert("message".into(), json!(sentence(&r, r.objects.len(), 0, true)));
        return Ok(Value::Object(answer));
    }
    if r.objects.is_empty() {
        return Err(nothing(&r));
    }
    let old = if keep { Vec::new() } else { earlier(s)? };
    for h in &old {
        super::unlocked(CMD, s, *h)?;
    }
    let d = s.doc_mut()?;
    for h in &old {
        d.remove_entity(*h);
    }
    let mut ids = super::document::Ids::of(s);
    let mut handles: Vec<Option<Handle>> = Vec::with_capacity(r.objects.len());
    let mut warnings = r.report.warnings.clone();
    let mut unsure = Vec::new();
    for x in &r.objects {
        let mut m = x.model.clone();
        m.info.insert(FROM.into(), PLAN.into());
        ids.name(&mut m);
        complete(s, &mut m);
        if let Err(e) = check::model(&m) {
            warnings.push(format!("{} could not be made: {}", if m.name.is_empty() { m.shape.type_name() } else { &m.name }, e.message));
            handles.push(None);
            continue;
        }
        let h = s.add_entity(EntityKind::Model3d(Box::new(m)))?;
        layers3d::put(s, h, &x.layer)?;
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
    answer.insert("warnings".into(), json!(warnings));
    answer.insert("doubtful".into(), json!(unsure));
    answer.insert("made".into(), json!(made.len()));
    answer.insert("replaced".into(), json!(old.len()));
    answer.insert("camera".into(), json!(camera.map(Handle::hex)));
    answer.insert("handles".into(), json!(made.iter().map(|h| h.hex()).collect::<Vec<_>>()));
    answer.insert("message".into(), json!(sentence(&r, made.len(), old.len(), false)));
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
    if replaced > 0 {
        t += &format!(" It took the place of the {} made from the plan before.", many(replaced, "object", "objects"));
    }
    if p.doubtful > 0 {
        t += &format!(" {} to look at: see `doubtful`.", many(p.doubtful, "object needs somebody", "objects need somebody"));
    }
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
])
.fixed(&[("drawingUnits", true)]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "3D from Plan", run)
            .menu(&["3D", "3D from Plan"])
            .alias(&["planto3d", "3dfromplan"])
            .params(
                "{preview? (true: only report), keep? (true: do not replace what an earlier run made), units? (m|cm|mm|ft|in|drawing, for the lengths here; default m), handles? | window?: [[x, y], [x, y]] (drawing units; default: the whole drawing), wallHeight? (2.7; else from the levels on the plan), heightFromLevels?, roof?: flat|gable|hip|none | {kind, angle? (degrees), overhang?, parapet?}, layers?: {\"A-WALL*\": \"wall\"}, plans?: \"all\" | [0, 1], floors?, ceilings?, furniture?, site?, services?, lamps?, sun?, cameras?, doorOpen? (0 to 1), wallThickness?: [thinnest, thickest], centreLineThickness?, slabThickness?, maxGap?, openings?: {door|slidingDoor|glassSlider|garageDoor|window|pictureWindow|highWindow|kitchenWindow|passage: {sill, head}}, materials?: {wall, ceiling, roof, pitchedRoof, slab, column, floors: {kitchen: name, other: name}}, hiddenLayers?, metresPerUnit?} \u{2192} {made, replaced, counts, rooms, plans, levels, assumptions, warnings, doubtful: [{handle, name, confidence, doubt, suggestion}], leftOut: [{handle, what, reason, suggestion}], camera, handles, message}. The 2D plan stays as it is",
            )
            .interactive(|_| guide::run(&FROM_PLAN)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_read_once_until_it_changes() {
        let mut doc = Arc::new(Drawing::new_metric());
        let thick = PlanOptions { max_gap: 9.0, ..PlanOptions::default() };
        let known = |doc: &Arc<Drawing>, o: &PlanOptions, keep: bool| recognised(doc, o.clone(), keep).1;
        let plain = PlanOptions::default();
        assert!(!known(&doc, &plain, true));
        assert!(known(&doc, &plain, true));
        assert!(!known(&doc, &thick, true), "other options");
        assert!(known(&doc, &thick, false), "creating after the preview");
        assert!(!known(&doc, &thick, true), "kept for one creation only");
        Arc::make_mut(&mut doc).scene3d.ground = true;
        assert!(!known(&doc, &thick, true), "the drawing changed");
        let same = Arc::new((*doc).clone());
        assert!(!known(&same, &thick, false), "another drawing");
    }
}
