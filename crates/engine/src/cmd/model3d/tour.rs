//! Camera tours: `model3d.tour.*`. A tour is an object of the drawing with its stops
//! ([`Shape3d::Tour`]); how the camera moves between them, what is in its way and the ready-made
//! ones are in [`bidcad_scene::tour`].

mod build;
mod flight;
mod keys;
mod sheet;
mod shots;
pub mod video;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use bidcad_doc::{Category3d, Drawing, Ease3d, Handle, MAX_TOUR_STOPS, Model3d, Shape3d, TourStop3d, Track3d};
use bidcad_geom::{Vec3, work};
use bidcad_scene::tour::{self as motion, Motion, Orbit, Pose, Room, RoomTour, Sample, Solids};
use bidcad_scene::{BuildOptions, Scene};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide, num};
use super::{Extras, add_models, angle_opt, count_opt, flag, in_model_space, lights, num_opt, per_metre, point_json, pt3_opt, size_opt};
use crate::cmd::{CommandSpec, bad, go_on, refused, str_param};
use crate::{EngineError, Result, Session};

pub use keys::preview;

/// Most frames one answer of `model3d.tour.path` has.
const MAX_FRAMES: u64 = 20_000;
/// Usual walking speed for new stretches, metres per second, and turning speed, radians.
const SPEED: f64 = 1.2;
const TURN: f64 = 0.8;
/// How finely round things are evaluated to look for what is in the way, metres.
const TOLERANCE: f64 = 0.01;

/// A tour of the drawing with its place in it.
#[derive(Clone)]
struct Tour {
    handle: Handle,
    model: Model3d,
}

impl Tour {
    fn stops(&self) -> &[TourStop3d] {
        if let Shape3d::Tour { stops, .. } = &self.model.shape { stops } else { &[] }
    }
    fn stops_mut(&mut self) -> Option<&mut Vec<TourStop3d>> {
        if let Shape3d::Tour { stops, .. } = &mut self.model.shape { Some(stops) } else { None }
    }
    fn tracks(&self) -> &[Track3d] {
        if let Shape3d::Tour { tracks, .. } = &self.model.shape { tracks } else { &[] }
    }
    /// New stops; the tracks and what a newer version wrote stay.
    fn set(&mut self, list: Vec<TourStop3d>, goes_back: bool) {
        if let Shape3d::Tour { stops, closed, .. } = &mut self.model.shape {
            (*stops, *closed) = (list, goes_back);
        }
    }
    fn closed(&self) -> bool {
        matches!(self.model.shape, Shape3d::Tour { closed: true, .. })
    }
    /// The stops in drawing units, where they are in the drawing.
    fn world(&self) -> Vec<TourStop3d> {
        motion::placed(self.stops(), &self.model.placement, 1.0)
    }
    fn motion(&self, metres: f64) -> Option<Motion> {
        Motion::new(&motion::placed(self.stops(), &self.model.placement, metres), self.closed())
    }
    /// What a flight was asked for, in drawing units, where it is in the drawing.
    fn plan(&self) -> Value {
        let Shape3d::Tour { plan, .. } = &self.model.shape else { return Value::Null };
        let (mut plan, at) = (plan.clone(), &self.model.placement);
        if *at != bidcad_geom::Mat4::IDENTITY {
            bidcad_doc::move_plan(&mut plan, &|p| at.apply(p), (at.apply(Vec3::Z) - at.apply(Vec3::ZERO)).len());
        }
        plan
    }
    fn set_plan(&mut self, new: Value) {
        if let Shape3d::Tour { plan, .. } = &mut self.model.shape {
            *plan = new;
        }
    }
    /// Put the stops where they are in the drawing, so that they can be changed there.
    fn settle(&mut self) {
        let (world, plan) = (self.world(), self.plan());
        if let Some(s) = self.stops_mut() {
            *s = world;
        }
        self.set_plan(plan);
        self.model.placement = bidcad_geom::Mat4::IDENTITY;
    }
}

fn tours(s: &Session) -> Vec<Tour> {
    super::visible(s).into_iter().filter(|(_, m)| matches!(m.shape, Shape3d::Tour { .. })).map(|(handle, model)| Tour { handle, model }).collect()
}

/// The tour `tour` names (name, id or handle), else the selected one, else the only one.
fn which(cmd: &str, s: &Session, p: &Value) -> Result<Tour> {
    let list = tours(s);
    if let Some(v) = p.get("tour").or(p.get("handle")).filter(|v| !v.is_null()) {
        let t = v.as_str().map_or_else(|| v.to_string(), |t| t.trim().to_string());
        let named = list.iter().find(|x| x.model.name.eq_ignore_ascii_case(&t) || x.model.info.get("id").is_some_and(|i| i.eq_ignore_ascii_case(&t)));
        let found = named.or_else(|| list.iter().find(|x| x.handle.hex().eq_ignore_ascii_case(t.trim_start_matches('#'))));
        return found.cloned().ok_or_else(|| {
            let names: Vec<&str> = list.iter().take(20).map(|x| x.model.name.as_str()).collect();
            let known = if names.is_empty() { "The drawing has no tours yet.".into() } else { format!("Tours: {}.", names.join(", ")) };
            refused(cmd, format!("There is no tour \"{t}\". {known}"))
        });
    }
    let selected = s.selection();
    let mut chosen = list.iter().filter(|x| selected.contains(&x.handle));
    if let (Some(x), None) = (chosen.next(), chosen.next()) {
        return Ok(x.clone());
    }
    match list.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err(refused(cmd, "The drawing has no tours yet: make one with model3d.tour.rooms, model3d.tour.orbit or model3d.tour.new.")),
        _ => {
            let names: Vec<&str> = list.iter().take(12).map(|t| t.model.name.as_str()).collect();
            Err(bad(cmd, format!("`tour` (its name or handle) is required: there are several ({})", names.join(", "))))
        }
    }
}

/// A name no other tour has.
fn free_name(s: &Session, wanted: Option<&str>, usual: &str) -> String {
    let taken: Vec<String> = tours(s).into_iter().map(|t| t.model.name).collect();
    let free = |n: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    let base = wanted.map(str::trim).filter(|t| !t.is_empty()).unwrap_or(usual);
    if free(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} {i}")).find(|n| free(n)).unwrap_or_default()
}

/// Seconds a camera takes from one stop to the next at an easy pace.
fn easy(a: &TourStop3d, b: &TourStop3d, metres: f64) -> f64 {
    let way = (b.position - a.position).len() * metres;
    let (p, q) = ((a.target - a.position).normalized(), (b.target - b.position).normalized());
    let turn = p.dot(q).clamp(-1.0, 1.0).acos();
    // Long ways are flown, not walked.
    let v = (way / SPEED).min(4.0 + way / 8.0).max(turn / TURN);
    ((v.clamp(1.5, 60.0)) * 10.0).round() / 10.0
}

fn range(cmd: &str, p: &Value, key: &str, lo: f64, hi: f64) -> Result<Option<f64>> {
    match num_opt(cmd, p, key)? {
        Some(v) if !(lo..=hi).contains(&v) => Err(bad(cmd, format!("`{key}` must be from {lo} to {hi}"))),
        v => Ok(v),
    }
}

fn lens(cmd: &str, p: &Value) -> Result<Option<f64>> {
    range(cmd, p, "lens", motion::LENS.0, motion::LENS.1)
}

/// The 3D view as a stop.
fn view_stop(s: &Session) -> Result<TourStop3d> {
    let v = &s.state()?.view3d;
    let u = per_metre(s);
    Ok(TourStop3d {
        position: v.eye() * u,
        target: v.target * u,
        lens: (lights::lens_of(v.fov).clamp(motion::LENS.0, motion::LENS.1) * 10.0).round() / 10.0,
        ..Default::default()
    })
}

/// A camera of the drawing as a stop.
fn camera_stop(s: &Session, h: Handle, m: &Model3d) -> TourStop3d {
    let fov = if let Shape3d::Camera { fov, .. } = m.shape { fov } else { 1.2 };
    let [_, _, back, eye] = super::xf::axes(&m.placement);
    let away = m.info.get("distance").and_then(|t| t.parse::<f64>().ok()).filter(|d| d.is_finite() && *d > 0.0).unwrap_or_else(|| per_metre(s) * 3.0);
    let _ = h;
    TourStop3d { position: eye, target: eye - back.normalized() * away, lens: motion::lens_of(fov), ..Default::default() }
}

fn cameras(s: &Session) -> Vec<(Handle, Model3d)> {
    super::visible(s).into_iter().filter(|(_, m)| matches!(m.shape, Shape3d::Camera { ortho, .. } if ortho <= 0.0)).collect()
}

fn camera_named(cmd: &str, s: &Session, v: &Value) -> Result<(Handle, Model3d)> {
    let t = v.as_str().map_or_else(|| v.to_string(), |t| t.trim().to_string());
    let list = cameras(s);
    let named = list.iter().find(|(_, m)| m.name.eq_ignore_ascii_case(&t) || m.info.get("id").is_some_and(|i| i.eq_ignore_ascii_case(&t)));
    let found = named.or_else(|| list.iter().find(|(h, _)| h.hex().eq_ignore_ascii_case(t.trim_start_matches('#'))));
    found.cloned().ok_or_else(|| refused(cmd, format!("There is no camera \"{t}\" that a tour can use (parallel views cannot be part of one).")))
}

/// What parameters say about a stop, over `old`. Also whether `seconds` was given.
fn read_stop(cmd: &str, s: &Session, p: &Value, old: TourStop3d) -> Result<(TourStop3d, bool)> {
    const KNOWN: [&str; 20] = [
        "from", "to", "position", "target", "lens", "fov", "seconds", "pause", "flow", "cut", "name", "roll", "focus", "blur", "ease", "tour",
        "handle", "stop", "after", "check",
    ];
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !KNOWN.contains(&k.as_str()) && !["camera", "view"].contains(&k.as_str()))) {
        return Err(bad(
            cmd,
            format!("A stop has no `{k}`: use from, to, lens, seconds, pause, flow, ease, cut, name, roll, focus, blur, camera or view"),
        ));
    }
    let mut stop = old;
    if let Some(v) = p.get("camera").filter(|v| !v.is_null()) {
        let (h, m) = camera_named(cmd, s, v)?;
        let c = camera_stop(s, h, &m);
        (stop.position, stop.target, stop.lens) = (c.position, c.target, c.lens);
    } else if let Some(v) = p.get("view").filter(|v| !v.is_null()) {
        if !(v.as_str().is_some_and(|t| t.eq_ignore_ascii_case("current")) || v.as_bool() == Some(true)) {
            return Err(bad(cmd, "`view` must be current"));
        }
        let c = view_stop(s)?;
        (stop.position, stop.target, stop.lens) = (c.position, c.target, c.lens);
    }
    let was = stop.target - stop.position;
    let from = pt3_opt(cmd, p, if p.get("from").is_some() { "from" } else { "position" }, stop.position.z)?;
    let to = pt3_opt(cmd, p, if p.get("to").is_some() { "to" } else { "target" }, from.map_or(stop.target.z, |f| f.z + was.z))?;
    if let Some(f) = from {
        // The look stays the same when only the place changes.
        (stop.position, stop.target) = (f, f + was);
    }
    if let Some(t) = to {
        stop.target = t;
    }
    if let Some(v) = lens(cmd, p)? {
        stop.lens = v;
    } else if let Some(a) = angle_opt(cmd, p, "fov")? {
        if !(0.03..3.0).contains(&a) {
            return Err(bad(cmd, "`fov` must be from 2 to 170 degrees"));
        }
        stop.lens = motion::lens_of(a);
    }
    let seconds = range(cmd, p, "seconds", motion::SHORTEST, motion::LONGEST)?;
    stop.seconds = seconds.unwrap_or(stop.seconds);
    stop.pause = range(cmd, p, "pause", 0.0, motion::LONGEST)?.unwrap_or(stop.pause);
    stop.flow = range(cmd, p, "flow", 0.0, 1.0)?.unwrap_or(stop.flow);
    stop.cut = flag(cmd, p, "cut", stop.cut)?;
    if let Some(v) = p.get("name").filter(|v| !v.is_null()) {
        stop.name = v.as_str().ok_or_else(|| bad(cmd, "`name` (of the shot that begins here) must be text"))?.trim().to_string();
    }
    stop.roll = range(cmd, p, "roll", -3600.0, 3600.0)?.unwrap_or(stop.roll);
    if let Some(v) = num_opt(cmd, p, "focus")? {
        if v < 0.0 {
            return Err(bad(cmd, "`focus` must be the distance to what is sharp, or 0 for what the camera looks at"));
        }
        stop.focus = v;
    }
    if let Some(v) = num_opt(cmd, p, "blur")? {
        if v != 0.0 && !(0.5..=1000.0).contains(&v) {
            return Err(bad(cmd, "`blur` must be an f-number from 0.5 (much blur) to 1000, or 0 for all sharp"));
        }
        stop.blur = v;
    }
    if let Some(v) = p.get("ease") {
        stop.ease = read_ease(cmd, v)?;
    }
    Ok((stop, seconds.is_some()))
}

/// A curve in time; null and "auto" are the smooth motion.
fn read_ease(cmd: &str, v: &Value) -> Result<Option<Ease3d>> {
    if v.is_null() || v.as_str().is_some_and(|t| ["", "auto", "smooth"].contains(&t.trim().to_ascii_lowercase().as_str())) {
        return Ok(None);
    }
    Ease3d::of(v)
        .map(Some)
        .ok_or_else(|| bad(cmd, "`ease` must be auto, linear, in, out, inOut, hold or [x1, y1, x2, y2] (x from 0 to 1, y from -1 to 2)"))
}

/// The stops of a list, one after another by their `seconds`, or each at its own `time`.
fn read_stops(cmd: &str, s: &Session, v: &Value) -> Result<Vec<TourStop3d>> {
    let list = v.as_array().ok_or_else(|| bad(cmd, "`stops` must be a list: [{from: [x, y, z], to: [x, y, z], seconds, lens?, pause?, flow?}]"))?;
    if list.len() > MAX_TOUR_STOPS {
        return Err(bad(cmd, format!("A tour can have at most {MAX_TOUR_STOPS} stops")));
    }
    let k = 1.0 / per_metre(s);
    let mut out: Vec<TourStop3d> = Vec::with_capacity(list.len());
    let mut timed = Vec::with_capacity(list.len());
    let mut times = Vec::new();
    let eye = super::base_level(s) + super::length(s, 1600.0, 63.0);
    for (i, v) in list.iter().enumerate() {
        let placed = ["from", "position", "camera", "view"].iter().any(|key| v.get(*key).is_some_and(|x| !x.is_null()));
        if !placed {
            return Err(bad(cmd, format!("`stops[{i}]` needs `from`: [x, y, z] (or `camera`, or `view`: \"current\")")));
        }
        // A point without a height is at eye height; without `to` it looks on the way it looked.
        let ahead = out.last().map_or(Vec3::new(0.0, per_metre(s) * 3.0, 0.0), |l| l.target - l.position);
        let base = TourStop3d { position: Vec3::new(0.0, 0.0, eye), target: Vec3::new(0.0, 0.0, eye) + ahead, ..Default::default() };
        if let Some(t) = range(cmd, v, "time", 0.0, 1e7).map_err(|e| bad(cmd, format!("stops[{i}]: {}", plain(&e.to_string(), cmd))))? {
            times.push(t);
        }
        let v = &keys::without(v, &["time"]);
        let (stop, seconds) = read_stop(cmd, s, v, base).map_err(|e| bad(cmd, format!("stops[{i}]: {}", plain(&e.to_string(), cmd))))?;
        out.push(stop);
        timed.push(seconds);
    }
    if !times.is_empty() {
        if times.len() != out.len() {
            return Err(bad(cmd, "Give every stop a `time`, or none of them (then each has the `seconds` to the next one)"));
        }
        return keys::at_times(cmd, out, &times);
    }
    for i in 0..out.len() {
        let next = out.get(i + 1).or(out.first()).cloned();
        if let (Some(false), Some(n), Some(a)) = (timed.get(i), next, out.get_mut(i)) {
            a.seconds = easy(a, &n, k);
        }
    }
    Ok(out)
}

/// An error without the name of the command it begins with.
fn plain(text: &str, cmd: &str) -> String {
    text.trim_start_matches(cmd).trim_start_matches([':', ' ']).to_string()
}

// ---------- what is in the way ----------

/// The meshes of the last look at the model: the next one is quick.
static KNOWN: Mutex<Option<bidcad_scene::Cache>> = Mutex::new(None);

/// The 3D objects of the drawing as meshes.
pub(super) fn built(d: &Drawing) -> Scene {
    let mut cache = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    bidcad_scene::build_with(d, &to_look_at(), Some(cache.get_or_insert_default()))
}

/// The same in a command that can be stopped.
fn built_for(cmd: &str, s: &Session) -> Result<Scene> {
    let mut cache = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let made = bidcad_scene::build_watched(&s.state()?.doc, &to_look_at(), cache.get_or_insert_default());
    made.ok_or_else(|| EngineError::Cancelled(cmd.into()))
}

fn to_look_at() -> BuildOptions {
    BuildOptions { tolerance: TOLERANCE, plan_objects: false, ..BuildOptions::default() }
}

/// The model, evaluated for looking at what is in the way.
struct Model {
    scene: Scene,
    solids: Solids,
}

impl Model {
    fn new(cmd: &str, s: &Session, region: Option<(Vec3, Vec3)>) -> Result<Model> {
        let scene = work::part(0.0, 0.7, || built_for(cmd, s))?;
        let solids = work::part(0.7, 1.0, || s.doc().map(|d| Solids::new(d, &scene, region)))?;
        go_on(cmd)?;
        Ok(Model { scene, solids })
    }

    /// Opens the doors a motion goes through and looks at the model with them; how many they were.
    fn open_doors(&mut self, cmd: &str, s: &mut Session, m: &Motion, eyes: &[Vec3]) -> Result<usize> {
        let n = open_doors(cmd, s, m, &self.solids, eyes)?;
        if n > 0 {
            let scene = built_for(cmd, s)?;
            self.solids = self.solids.again(&self.scene, s.doc()?, &scene);
            self.scene = scene;
        }
        Ok(n)
    }
}

/// The box around a motion with a margin, metres.
fn reach_of(m: &Motion) -> Option<(Vec3, Vec3)> {
    let pad = Vec3::new(0.3, 0.3, 0.3);
    let b = m.line(12).into_iter().fold(None::<(Vec3, Vec3)>, |b, p| {
        let (a, c) = b.unwrap_or((p, p));
        Some((Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(c.x.max(p.x), c.y.max(p.y), c.z.max(p.z))))
    })?;
    Some((b.0 - pad, b.1 + pad))
}

fn what(category: Option<Category3d>) -> &'static str {
    use Category3d as C;
    match category {
        Some(C::Wall) => "the wall",
        Some(C::Floor) => "the floor",
        Some(C::Ceiling) => "the ceiling",
        Some(C::Roof) => "the roof",
        Some(C::Window) => "the window",
        Some(C::Stair) => "the stair",
        Some(C::Vegetation) => "the plant",
        _ => "",
    }
}

/// What is wrong with a tour, each with the command that corrects it; and the doors it goes
/// through that are drawn shut.
fn findings(t: &Tour, m: &Motion, solids: &Solids, per: f64) -> Vec<Value> {
    let n = t.stops().len();
    let next = |i: usize| if i + 1 < n { i + 2 } else { 1 };
    let mut out: Vec<Value> = motion::crossings(m, solids)
        .into_iter()
        .map(|c| {
            let (a, b) = (c.stretch + 1, next(c.stretch));
            let thing = if c.handle.is_some() { format!("{} \"{}\"", what(c.category), c.name).trim().to_string() } else { c.name.clone() };
            if c.still {
                return json!({
                    "kind": "inside", "stretch": [a, a], "seconds": round(c.time), "at": point_json(c.at * per),
                    "object": c.handle.map(|h| h.hex()), "name": c.name,
                    "message": format!("At stop {a} the camera stands inside {thing}."),
                    "suggestion": format!("Move stop {a} (model3d.tour.editstop)."),
                });
            }
            json!({
                "kind": "crosses", "stretch": [a, b], "seconds": round(c.time), "at": point_json(c.at * per),
                "object": c.handle.map(|h| h.hex()), "name": c.name,
                "message": format!("From stop {a} to stop {b} the camera goes through {thing}, at {:.1} s.", c.time),
                "fix": { "command": "model3d.tour.route", "params": { "tour": t.handle.hex(), "stop": a } },
                "suggestion": format!("model3d.tour.route adds stops between them that go round it. Moving stop {a} or {b} works too."),
            })
        })
        .collect();
    let mut seen = BTreeSet::new();
    for (i, d) in motion::doors_passed(m, solids) {
        let Some(door) = solids.doors.get(d).filter(|x| x.shut() && seen.insert(d)) else { continue };
        let mark = if door.mark.is_empty() { String::new() } else { format!(" {}", door.mark) };
        out.push(json!({
            "kind": "shutDoor", "stretch": [i + 1, next(i)], "at": point_json(door.at * per), "object": door.wall.hex(), "opening": door.index,
            "message": format!("From stop {} to stop {} the camera goes through a door{mark} that is drawn shut.", i + 1, next(i)),
            "fix": { "command": "opening.edit", "params": { "wall": door.wall.hex(), "index": door.index, "open": 1 } },
            "suggestion": "Open the door so that its leaf is not in the picture.",
        }));
    }
    out
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn stop_json(i: usize, s: &TourStop3d) -> Value {
    json!({
        "stop": i + 1, "from": point_json(s.position), "to": point_json(s.target), "lens": round(s.lens), "seconds": round(s.seconds),
        "pause": round(s.pause), "flow": round(s.flow), "cut": s.cut, "name": s.name, "roll": round(s.roll), "focus": s.focus, "blur": round(s.blur),
        "ease": s.ease,
    })
}

fn tour_json(t: &Tour, metres: f64) -> Value {
    let m = t.motion(metres);
    let stops: Vec<Value> = t.world().iter().enumerate().map(|(i, s)| stop_json(i, s)).collect();
    json!({
        "handle": t.handle.hex(), "id": t.model.info.get("id"), "name": t.model.name, "closed": t.closed(),
        "seconds": round(m.as_ref().map_or(0.0, Motion::duration)),
        "arrivals": m.as_ref().map(|m| m.arrivals().into_iter().map(round).collect::<Vec<_>>()).unwrap_or_default(),
        "count": stops.len(), "stops": stops, "tracks": t.tracks(),
    })
}

/// The answer of the commands that make or change a tour.
fn report(cmd: &str, s: &Session, p: &Value, t: &Tour, message: String) -> Result<Map<String, Value>> {
    report_on(cmd, s, p, t, message, None)
}

/// The same by who has the whole model at hand.
fn report_on(cmd: &str, s: &Session, p: &Value, t: &Tour, message: String, model: Option<&Model>) -> Result<Map<String, Value>> {
    let metres = 1.0 / per_metre(s);
    let mut out = match tour_json(t, metres) {
        Value::Object(o) => o,
        _ => Map::new(),
    };
    let mut message = message;
    if flag(cmd, p, "check", true)?
        && let Some(m) = t.motion(metres)
    {
        let own = if model.is_none() { Some(Model::new(cmd, s, reach_of(&m))?) } else { None };
        let list = model.or(own.as_ref()).map_or_else(Vec::new, |k| findings(t, &m, &k.solids, per_metre(s)));
        let texts: Vec<&str> = list.iter().filter_map(|f| f.get("message").and_then(Value::as_str)).take(5).collect();
        if !texts.is_empty() {
            message = format!("{message} {}", texts.join(" ")).trim().to_string();
        }
        out.insert("ok".into(), json!(list.is_empty()));
        out.insert("findings".into(), json!(list));
    }
    out.insert("message".into(), json!(message));
    Ok(out)
}

fn add(cmd: &str, s: &mut Session, name: String, stops: Vec<TourStop3d>, closed: bool, tracks: Vec<Track3d>) -> Result<Tour> {
    let shape = Shape3d::Tour { stops, closed, tracks, plan: Value::Null, other: BTreeMap::default() };
    let m = Model3d::new(&name, Category3d::Generic, shape);
    let r = add_models(s, cmd, vec![m], &Extras::default())?;
    let h = r.get("handle").and_then(crate::cmd::curves::handle_value).ok_or_else(|| refused(cmd, "The tour could not be kept."))?;
    super::layers3d::put(s, h, bidcad_scene::plan::CAMERA_LAYER)?;
    find(cmd, s, h)
}

fn find(cmd: &str, s: &Session, h: Handle) -> Result<Tour> {
    tours_all(s).into_iter().find(|t| t.handle == h).ok_or_else(|| refused(cmd, "The tour is not in the drawing any more."))
}

/// Tours on hidden layers too.
fn tours_all(s: &Session) -> Vec<Tour> {
    let Ok(d) = s.doc() else { return Vec::new() };
    let is = |e: &std::sync::Arc<bidcad_doc::Entity>| match &e.kind {
        bidcad_doc::EntityKind::Model3d(m) if matches!(m.shape, Shape3d::Tour { .. }) => Some(Tour { handle: e.handle, model: (**m).clone() }),
        _ => None,
    };
    d.model.iter().filter_map(is).collect()
}

/// Put new stops into the tour `tour` names, or make a new tour of them.
fn keep(cmd: &str, s: &mut Session, p: &Value, usual: &str, stops: Vec<TourStop3d>, closed: bool) -> Result<Tour> {
    keep_planned(cmd, s, p, usual, stops, closed, Value::Null)
}

/// The same, with what it was asked for.
fn keep_planned(cmd: &str, s: &mut Session, p: &Value, usual: &str, mut stops: Vec<TourStop3d>, closed: bool, plan: Value) -> Result<Tour> {
    if let Some(t) = size_opt(cmd, p, "seconds")? {
        motion::stretch_to(&mut stops, closed, t);
    }
    if p.get("tour").is_some_and(|v| !v.is_null()) {
        let mut t = which(cmd, s, p)?;
        // Night and rising walls had the times of the film they were made for.
        if t.plan()["kind"] == "build"
            && let Shape3d::Tour { tracks, .. } = &mut t.model.shape
        {
            tracks.clear();
        }
        t.set(stops, closed);
        t.set_plan(plan);
        t.model.placement = bidcad_geom::Mat4::IDENTITY;
        if let Some(n) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
            t.model.name = n.to_string();
        }
        super::replace(s, cmd, t.handle, t.model.clone())?;
        return Ok(t);
    }
    let name = free_name(s, str_param(p, "name"), usual);
    let tracks = keys::read_tracks(cmd, s, p, &[])?;
    let mut t = add(cmd, s, name, stops, closed, tracks)?;
    if !plan.is_null() {
        t.set_plan(plan);
        super::replace(s, cmd, t.handle, t.model.clone())?;
    }
    Ok(t)
}

// ---------- commands ----------

fn run_new(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.new";
    in_model_space(cmd, s)?;
    let closed = flag(cmd, p, "closed", false)?;
    let stops = match p.get("stops").filter(|v| !v.is_null()) {
        Some(v) => read_stops(cmd, s, v)?,
        None => vec![view_stop(s)?],
    };
    let t = keep(cmd, s, &super::with(p, "tour", Value::Null), "Tour 1", stops, closed)?;
    let text = format!("Tour \"{}\" made with {} stops.", t.model.name, t.stops().len());
    report(cmd, s, p, &t, text).map(Value::Object)
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.edit";
    let mut t = which(cmd, s, p)?;
    let mut closed = t.closed();
    if let Some(v) = p.get("stops").filter(|v| !v.is_null()) {
        let stops = read_stops(cmd, s, v)?;
        t.settle();
        t.set(stops, closed);
    }
    if p.get("closed").is_some_and(|v| !v.is_null()) {
        closed = flag(cmd, p, "closed", closed)?;
        let k = 1.0 / per_metre(s);
        let (first, was) = (t.world().first().cloned(), t.closed());
        // The way back gets a time of its own.
        if closed
            && !was
            && let (Some(f), Some(l)) = (first, t.world().last().cloned())
            && let Some(x) = t.stops_mut().and_then(|x| x.last_mut())
        {
            x.seconds = easy(&l, &f, k);
        }
        if let Shape3d::Tour { closed: c, .. } = &mut t.model.shape {
            *c = closed;
        }
    }
    let list = keys::read_tracks(cmd, s, p, t.tracks())?;
    if let Shape3d::Tour { tracks, .. } = &mut t.model.shape {
        *tracks = list;
    }
    if let Some(v) = size_opt(cmd, p, "seconds")?
        && let Some(x) = t.stops_mut()
    {
        motion::stretch_to(x, closed, v);
    }
    if let Some(v) = lens(cmd, p)?
        && let Some(x) = t.stops_mut()
    {
        x.iter_mut().for_each(|s| s.lens = v);
    }
    if let Some(n) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
        if tours(s).iter().any(|o| o.handle != t.handle && o.model.name.eq_ignore_ascii_case(n)) {
            return Err(refused(cmd, format!("There is already a tour called \"{n}\".")));
        }
        t.model.name = n.to_string();
    }
    super::replace(s, cmd, t.handle, t.model.clone())?;
    report(cmd, s, p, &t, String::new()).map(Value::Object)
}

fn run_list(s: &mut Session, p: &Value) -> Result<Value> {
    let k = 1.0 / per_metre(s);
    let list = if p.get("tour").is_some_and(|v| !v.is_null()) { vec![which("model3d.tour.list", s, p)?] } else { tours(s) };
    let text: Vec<String> =
        list.iter().map(|t| format!("{} ({} stops, {:.1} s)", t.model.name, t.stops().len(), t.motion(k).map_or(0.0, |m| m.duration()))).collect();
    let message = if text.is_empty() { "The drawing has no tours.".to_string() } else { format!("Tours: {}.", text.join(", ")) };
    Ok(json!({ "tours": list.iter().map(|t| tour_json(t, k)).collect::<Vec<_>>(), "count": list.len(), "message": message }))
}

fn run_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.delete";
    let t = which(cmd, s, p)?;
    super::unlocked(cmd, s, t.handle)?;
    s.doc_mut()?.remove_entity(t.handle);
    Ok(json!({ "handle": t.handle.hex(), "name": t.model.name, "message": format!("Tour \"{}\" was deleted.", t.model.name) }))
}

/// The number of a stop, from 0.
fn index(cmd: &str, p: &Value, key: &str, count: usize) -> Result<usize> {
    let n = count_opt(cmd, p, key, MAX_TOUR_STOPS as u64)?.ok_or_else(|| bad(cmd, format!("`{key}` (the number of a stop, from 1) is required")))?
        as usize;
    if n > count { Err(refused(cmd, format!("The tour has {count} stops: there is no stop {n}."))) } else { Ok(n - 1) }
}

fn run_add_stop(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.addstop";
    in_model_space(cmd, s)?;
    // The first stop of the first tour makes the tour.
    if tours(s).is_empty() && p.get("tour").is_none_or(Value::is_null) {
        let (stop, _) = read_stop(cmd, s, p, view_stop(s)?)?;
        let t = add(cmd, s, "Tour 1".into(), vec![stop], false, Vec::new())?;
        return report(cmd, s, p, &t, "Tour \"Tour 1\" begins here.".into()).map(Value::Object);
    }
    let mut t = which(cmd, s, p)?;
    t.settle();
    let (stop, timed) = read_stop(cmd, s, p, view_stop(s)?)?;
    let k = 1.0 / per_metre(s);
    let count = t.stops().len();
    if count >= MAX_TOUR_STOPS {
        return Err(refused(cmd, format!("A tour can have at most {MAX_TOUR_STOPS} stops.")));
    }
    // `after: 0` puts it before the first one.
    let at = match p.get("after").filter(|v| !v.is_null()) {
        Some(v) if v.as_f64() == Some(0.0) => 0,
        Some(_) => index(cmd, p, "after", count)? + 1,
        None => count,
    };
    let closed = t.closed();
    let mut stop = stop;
    if let Some(list) = t.stops_mut() {
        let next = list.get(at).cloned().or(list.first().cloned().filter(|_| closed));
        if let Some(before) = at.checked_sub(1).and_then(|i| list.get_mut(i)) {
            let (one, two) = (easy(before, &stop, k), next.map(|n| easy(&stop, &n, k)));
            if let (Some(two), false) = (two, timed) {
                // The stretch it cuts in two keeps its time.
                let all = before.seconds;
                before.seconds = (all * one / (one + two)).max(motion::SHORTEST);
                stop.seconds = (all - before.seconds).max(motion::SHORTEST);
            } else {
                before.seconds = one;
            }
        } else if let (Some(n), false) = (next, timed) {
            stop.seconds = easy(&stop, &n, k);
        }
        list.insert(at, stop);
    }
    super::replace(s, cmd, t.handle, t.model.clone())?;
    let mut r = report(cmd, s, p, &t, format!("Stop {} of \"{}\".", at + 1, t.model.name))?;
    r.insert("stop".into(), json!(at + 1));
    Ok(Value::Object(r))
}

fn run_edit_stop(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.editstop";
    let mut t = which(cmd, s, p)?;
    let i = index(cmd, p, "stop", t.stops().len())?;
    t.settle();
    let old = t.stops().get(i).cloned().unwrap_or_default();
    let (stop, _) = read_stop(cmd, s, p, old)?;
    if let Some(x) = t.stops_mut().and_then(|l| l.get_mut(i)) {
        *x = stop;
    }
    super::replace(s, cmd, t.handle, t.model.clone())?;
    let mut r = report(cmd, s, p, &t, String::new())?;
    r.insert("stop".into(), json!(i + 1));
    Ok(Value::Object(r))
}

fn run_move_stop(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.movestop";
    let mut t = which(cmd, s, p)?;
    let count = t.stops().len();
    let (from, to) = (index(cmd, p, "stop", count)?, index(cmd, p, "to", count)?);
    if let Some(l) = t.stops_mut() {
        let x = l.remove(from);
        l.insert(to.min(l.len()), x);
    }
    super::replace(s, cmd, t.handle, t.model.clone())?;
    let mut r = report(cmd, s, p, &t, format!("Stop {} is now stop {}.", from + 1, to + 1))?;
    r.insert("stop".into(), json!(to + 1));
    Ok(Value::Object(r))
}

fn run_delete_stop(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.deletestop";
    let mut t = which(cmd, s, p)?;
    let count = t.stops().len();
    let i = index(cmd, p, "stop", count)?;
    if count == 1 {
        return Err(refused(cmd, "This is the only stop of the tour: delete the tour instead (model3d.tour.delete)."));
    }
    if let Some(l) = t.stops_mut() {
        let gone = l.remove(i);
        // A shot without its first stop begins at the next one; the way that is left keeps the time of both stretches.
        if gone.cut {
            if let Some(n) = l.get_mut(i).filter(|n| !n.cut) {
                (n.cut, n.name) = (true, gone.name);
            }
        } else if let Some(b) = i.checked_sub(1).and_then(|j| l.get_mut(j)) {
            b.seconds = (b.seconds + gone.seconds).min(motion::LONGEST);
        }
    }
    super::replace(s, cmd, t.handle, t.model.clone())?;
    report(cmd, s, p, &t, format!("Stop {} was deleted.", i + 1)).map(Value::Object)
}

fn run_check(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.check";
    let t = which(cmd, s, p)?;
    let m = t.motion(1.0 / per_metre(s)).ok_or_else(|| refused(cmd, "The tour has no usable stops."))?;
    let model = Model::new(cmd, s, reach_of(&m))?;
    let list = findings(&t, &m, &model.solids, per_metre(s));
    let texts: Vec<&str> = list.iter().filter_map(|f| f.get("message").and_then(Value::as_str)).take(10).collect();
    let message = if texts.is_empty() { "Nothing is in the way of the camera.".to_string() } else { texts.join(" ") };
    Ok(json!({ "handle": t.handle.hex(), "name": t.model.name, "ok": list.is_empty(), "findings": list, "message": message }))
}

/// A stop in metres as a pose.
fn pose_of(s: &TourStop3d) -> Option<Pose> {
    Motion::new(std::slice::from_ref(s), false).map(|m| m.at(0.0))
}

fn in_units(stops: Vec<TourStop3d>, per: f64) -> Vec<TourStop3d> {
    let tidy = |v: Vec3| {
        let v = v * per;
        // To a tenth of a millimetre.
        let r = |x: f64| (x / per * 1e4).round() / 1e4 * per;
        Vec3::new(r(v.x), r(v.y), r(v.z))
    };
    stops.into_iter().map(|s| TourStop3d { position: tidy(s.position), target: tidy(s.target), ..s }).collect()
}

fn run_route(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.route";
    let mut t = which(cmd, s, p)?;
    let per = per_metre(s);
    let count = t.stops().len();
    let i = index(cmd, p, "stop", count)?;
    let j = if i + 1 < count { i + 1 } else { 0 };
    if j == 0 && !t.closed() {
        return Err(refused(cmd, "That is the last stop: there is no stretch after it."));
    }
    if t.stops().get(j).is_some_and(|s| s.cut) {
        return Err(refused(cmd, format!("There is a cut between stop {} and stop {}: nothing is in the way of the camera.", i + 1, j + 1)));
    }
    let world = motion::placed(t.stops(), &t.model.placement, 1.0 / per);
    let ends = world.get(i).zip(world.get(j)).and_then(|(a, b)| pose_of(a).zip(pose_of(b)));
    let (a, b) = ends.ok_or_else(|| refused(cmd, "These stops cannot be used."))?;
    let model = Model::new(cmd, s, None)?;
    let speed = size_opt(cmd, p, "speed")?.map(|v| v / per);
    let Some((_, way)) = motion::route(&model.scene, &model.solids, a, b, speed) else {
        return Err(refused(
            cmd,
            format!(
                "There is no way from stop {} to stop {}: one of them is inside something, or no door leads there. Move one of them (model3d.tour.editstop).",
                i + 1,
                j + 1
            ),
        ));
    };
    let way = in_units(way, per);
    let added = way.len().saturating_sub(2);
    t.settle();
    if let Some(l) = t.stops_mut() {
        // The person's own stops stay as they are; only the time of the stretch is new.
        if let (Some(x), Some(f)) = (l.get_mut(i), way.first()) {
            (x.seconds, x.flow) = (f.seconds, x.flow.min(f.flow));
        }
        let between = way.iter().skip(1).take(added).cloned().collect::<Vec<_>>();
        l.splice(i + 1..i + 1, between);
    }
    if t.stops().len() > MAX_TOUR_STOPS {
        return Err(refused(cmd, format!("The tour would have more than {MAX_TOUR_STOPS} stops.")));
    }
    super::replace(s, cmd, t.handle, t.model.clone())?;
    let mut r = report(cmd, s, p, &t, format!("{added} stops were added between stop {} and stop {}.", i + 1, j + 1))?;
    r.insert("added".into(), json!(added));
    Ok(Value::Object(r))
}

/// The rooms a tour goes to: all, those of a level, or those named, in their order.
fn chosen_rooms(cmd: &str, s: &Session, p: &Value) -> Result<(Vec<Room>, Vec<Handle>)> {
    let mut rooms = motion::rooms(s.doc()?);
    if let Some(name) = str_param(p, "level").map(str::trim).filter(|t| !t.is_empty()) {
        let k = 1.0 / per_metre(s);
        let levels = &s.doc()?.scene3d.levels;
        let i =
            levels.iter().position(|l| l.name.eq_ignore_ascii_case(name)).ok_or_else(|| refused(cmd, format!("There is no level \"{name}\".")))?;
        let from = levels.get(i).map_or(f64::NEG_INFINITY, |l| l.elevation) * k - 0.6;
        let to = levels.get(i + 1).map_or(f64::INFINITY, |l| l.elevation * k - 0.6);
        rooms.retain(|r| (from..to).contains(&r.z));
    }
    let Some(v) = p.get("rooms").filter(|v| !v.is_null()) else { return Ok((rooms, Vec::new())) };
    let list = v.as_array().ok_or_else(|| bad(cmd, "`rooms` must be a list of names or handles of rooms"))?;
    let mut order = Vec::new();
    for v in list {
        let t = v.as_str().map_or_else(|| v.to_string(), |t| t.trim().to_string());
        let found = room_named(&rooms, &t, &order);
        let r = found.ok_or_else(|| {
            let names: Vec<&str> = rooms.iter().take(30).map(|r| r.name.as_str()).collect();
            refused(cmd, format!("There is no room \"{t}\". Rooms: {}.", names.join(", ")))
        })?;
        order.push(r.handle);
    }
    Ok((rooms, order))
}

/// A room by its name, its handle, a part of its name or what it is in another language ("cocina"); of several with one name the first
/// that is not in `taken`.
fn room_named<'a>(rooms: &'a [Room], t: &str, taken: &[Handle]) -> Option<&'a Room> {
    let (free, low) = (|r: &&Room| !taken.contains(&r.handle), t.trim().to_lowercase());
    let by_handle = || rooms.iter().find(|r| r.handle.hex().eq_ignore_ascii_case(t.trim_start_matches('#')));
    let in_part = || rooms.iter().filter(free).find(|r| low.chars().count() > 2 && r.name.to_lowercase().contains(&low));
    rooms.iter().filter(free).find(|r| r.name.to_lowercase() == low).or_else(by_handle).or_else(in_part).or_else(|| motion::room_for(rooms, t, taken))
}

/// Open the doors a motion goes through, but none in front of the cameras at `eyes`; how many.
fn open_doors(cmd: &str, s: &mut Session, m: &Motion, solids: &Solids, eyes: &[Vec3]) -> Result<usize> {
    let mut shut: Vec<(Handle, usize, f64)> = motion::doors_passed(m, solids)
        .into_iter()
        .filter_map(|(_, d)| solids.doors.get(d))
        .filter(|d| d.shut() && !crate::cmd::curves::is_locked(s, d.wall))
        .map(|d| (d.wall, d.index, d.opening(eyes)))
        .collect();
    shut.sort_by_key(|d| (d.0, d.1));
    shut.dedup_by_key(|d| (d.0, d.1));
    for (wall, i, open) in &shut {
        let mut model = match s.doc()?.entity(*wall).map(|e| &e.kind) {
            Some(bidcad_doc::EntityKind::Model3d(m)) => (**m).clone(),
            _ => continue,
        };
        if let Shape3d::Wall { openings, .. } = &mut model.shape
            && let Some(o) = openings.get_mut(*i)
        {
            (o.open, o.each) = (*open, Vec::new());
        }
        super::replace(s, cmd, *wall, model)?;
    }
    Ok(shut.len())
}

/// Whether a ready-made tour opens the doors on its way.
fn opens(cmd: &str, p: &Value) -> Result<bool> {
    match str_param(p, "doors").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "open") => Ok(true),
        Some("keep") => Ok(false),
        Some(_) => Err(bad(cmd, "`doors` must be open or keep")),
    }
}

fn run_rooms(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.rooms";
    in_model_space(cmd, s)?;
    let per = per_metre(s);
    let (rooms, order) = chosen_rooms(cmd, s, p)?;
    let o = RoomTour {
        lens: lens(cmd, p)?,
        speed: size_opt(cmd, p, "speed")?.map(|v| v / per),
        order,
        eye: size_opt(cmd, p, "eyeHeight")?.map(|v| v / per),
        seconds: size_opt(cmd, p, "seconds")?,
    };
    let (open, closed) = (opens(cmd, p)?, false);
    let mut made = motion::Made::default();
    let mut opened = 0;
    let mut model = Model::new(cmd, s, None)?;
    // Once more when doors were opened: their leaves stand in the rooms now.
    for _ in 0..3 {
        made = motion::rooms_in_order(&model.scene, &model.solids, &rooms, &o).map_err(|e| refused(cmd, e))?;
        let Some(m) = Motion::new(&made.stops, closed).filter(|_| open) else { break };
        let n = model.open_doors(cmd, s, &m, &[])?;
        opened += n;
        if n == 0 {
            break;
        }
    }
    // It has its time already.
    let t = keep(cmd, s, &super::with(p, "seconds", Value::Null), "Rooms", in_units(made.stops, per), closed)?;
    let count = made.visits.len();
    let mut text = format!("Tour \"{}\" goes through {count} {}.", t.model.name, if count == 1 { "room" } else { "rooms" });
    let say = |v: f64| guide::number_text((v * 10.0).round() / 10.0);
    let longer = o.seconds.filter(|a| made.seconds > a + 0.05);
    if let Some(asked) = longer {
        text += &format!(" {} s are too few to see anything: it takes {} s.", say(asked), say(made.seconds));
    }
    if opened > 0 {
        text += &format!(" {opened} doors on the way were opened.");
    }
    if !made.left_out.is_empty() {
        let names: Vec<&str> = made.left_out.iter().take(10).map(|r| r.0.as_str()).collect();
        text += &format!(" Left out: {}.", names.join(", "));
    }
    if made.no_time > 0 {
        text += &format!(" All of them need {} s.", say(made.needs.ceil()));
    }
    let mut r = report(cmd, s, p, &t, text)?;
    r.insert(
        "visits".into(),
        json!(made.visits.iter().map(|(n, h, at)| json!({ "room": n, "handle": h.hex(), "seconds": round(*at) })).collect::<Vec<_>>()),
    );
    r.insert(
        "leftOut".into(),
        json!(made.left_out.iter().map(|(n, h, why)| json!({ "room": n, "handle": h.hex(), "why": why })).collect::<Vec<_>>()),
    );
    let in_time = if longer.is_some() {
        "longer"
    } else if made.no_time > 0 {
        "roomsLeftOut"
    } else {
        "asked"
    };
    r.insert("inTime".into(), json!(in_time));
    r.insert("needs".into(), json!(made.needs.ceil()));
    r.insert("doorsOpened".into(), json!(opened));
    Ok(Value::Object(r))
}

fn run_orbit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.orbit";
    in_model_space(cmd, s)?;
    let per = per_metre(s);
    let model = Model::new(cmd, s, None)?;
    let around = if p.get("handles").is_some() || p.get("around").is_some() {
        let q = p.get("around").map_or_else(|| p.clone(), |v| super::with(p, "handles", if v.is_array() { v.clone() } else { json!([v]) }));
        let list = super::models(cmd, s, &q)?;
        list.iter()
            .map(|(_, m)| super::plan::box_of(m))
            .reduce(|a, b| {
                (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
            })
            .map(|(a, b)| (a * (1.0 / per), b * (1.0 / per)))
    } else {
        motion::building(&model.scene)
    };
    let around = around.ok_or_else(|| refused(cmd, "There is nothing to go round: make 3D objects first."))?;
    let o = Orbit {
        around,
        lens: lens(cmd, p)?.unwrap_or(28.0),
        seconds: range(cmd, p, "seconds", 1.0, 600.0)?.unwrap_or(24.0),
        radius: size_opt(cmd, p, "radius")?.map(|v| v / per),
        height: num_opt(cmd, p, "height")?.map(|v| v / per),
        from: angle_opt(cmd, p, "start")?.unwrap_or(-std::f64::consts::FRAC_PI_4 * 1.3),
        clockwise: flag(cmd, p, "clockwise", false)?,
    };
    let (stops, _) = motion::orbit(&o, &model.solids);
    drop(model);
    let q = super::with(p, "seconds", json!(o.seconds));
    let t = keep(cmd, s, &q, "Around the Model", in_units(stops, per), true)?;
    let text = format!("Tour \"{}\" goes once around in {} s.", t.model.name, guide::number_text(o.seconds));
    report(cmd, s, p, &t, text).map(Value::Object)
}

fn run_cameras(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.cameras";
    in_model_space(cmd, s)?;
    let per = per_metre(s);
    let list = match p.get("cameras").filter(|v| !v.is_null()) {
        Some(v) => {
            let l = v.as_array().ok_or_else(|| bad(cmd, "`cameras` must be a list of names or handles of cameras"))?;
            l.iter().map(|v| camera_named(cmd, s, v)).collect::<Result<Vec<_>>>()?
        }
        None => cameras(s),
    };
    if list.len() < 2 {
        return Err(refused(cmd, "A tour from cameras needs at least two of them: keep views as cameras first (view3d.tocamera)."));
    }
    let of = |(h, m): &(Handle, Model3d)| motion::placed(&[camera_stop(s, *h, m)], &bidcad_geom::Mat4::IDENTITY, 1.0 / per);
    let poses: Vec<Pose> = list.iter().flat_map(of).filter_map(|x| pose_of(&x)).collect();
    let closed = flag(cmd, p, "closed", false)?;
    let eyes: Vec<Vec3> = poses.iter().map(|p| p.eye).collect();
    let mut way = poses.clone();
    way.extend(poses.first().copied().filter(|_| closed));
    let speed = size_opt(cmd, p, "speed")?.map(|v| v / per);
    let (open, mut opened) = (opens(cmd, p)?, 0);
    let mut stops = Vec::new();
    let mut model = Model::new(cmd, s, None)?;
    for _ in 0..3 {
        stops = motion::through(&model.scene, &model.solids, &way, speed).0;
        let Some(m) = Motion::new(&stops, false).filter(|_| open) else { break };
        let n = model.open_doors(cmd, s, &m, &eyes)?;
        opened += n;
        if n == 0 {
            break;
        }
    }
    if closed {
        stops.pop();
    }
    if let Some(v) = lens(cmd, p)? {
        stops.iter_mut().for_each(|s| s.lens = v);
    }
    if stops.len() > MAX_TOUR_STOPS {
        return Err(refused(cmd, "The tour would have too many stops: use fewer cameras."));
    }
    let t = keep(cmd, s, p, "Cameras", in_units(stops, per), closed)?;
    let mut text = format!("Tour \"{}\" goes to {} cameras.", t.model.name, list.len());
    if opened > 0 {
        text += &format!(" {opened} doors on the way were opened.");
    }
    let mut r = report(cmd, s, p, &t, text)?;
    r.insert("doorsOpened".into(), json!(opened));
    Ok(Value::Object(r))
}

fn run_record(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.record";
    in_model_space(cmd, s)?;
    if p.get("samples").is_none_or(Value::is_null) {
        return Err(refused(cmd, "There is no walk to keep: record one in the 3D view, or give it as `samples`."));
    }
    let k = if flag(cmd, p, "metres", false)? { 1.0 } else { 1.0 / per_metre(s) };
    let list = p
        .get("samples")
        .and_then(Value::as_array)
        .ok_or_else(|| bad(cmd, "`samples` is required: [[seconds, x, y, z, azimuth, elevation, fov], ...]"))?;
    if list.len() > motion::MAX_SAMPLES {
        return Err(bad(cmd, format!("`samples` can have at most {} moments", motion::MAX_SAMPLES)));
    }
    let mut samples = Vec::with_capacity(list.len());
    for (i, v) in list.iter().enumerate() {
        let n: Option<Vec<f64>> = v.as_array().and_then(|a| a.iter().map(Value::as_f64).collect());
        let Some([time, x, y, z, azimuth, elevation, fov]) = n.as_deref().and_then(|n| <[f64; 7]>::try_from(n).ok()) else {
            return Err(bad(cmd, format!("`samples[{i}]` must have seven numbers: seconds, x, y, z, azimuth, elevation, fov")));
        };
        let eye = Vec3::new(x, y, z) * k;
        if !([x, y, z].iter().all(|v| bidcad_geom::in_range(*v))
            && eye.is_finite()
            && time.is_finite()
            && azimuth.is_finite()
            && (-90.0..=90.0).contains(&elevation)
            && (1.0..=170.0).contains(&fov))
        {
            return Err(bad(cmd, format!("`samples[{i}]` is not usable: angles are degrees, elevation from -90 to 90, fov from 1 to 170")));
        }
        let pose =
            Pose { eye, azimuth: azimuth.to_radians(), elevation: elevation.to_radians(), distance: 3.0, fov: fov.to_radians(), ..Pose::default() };
        samples.push(Sample { time, pose });
    }
    if samples.len() < 2 {
        return Err(refused(cmd, "There is nothing to keep: move the view while it is recorded."));
    }
    let most = count_opt(cmd, p, "most", MAX_TOUR_STOPS as u64)?.unwrap_or(120) as usize;
    let stops = motion::simplify(&samples, motion::Close::RECORDED, most, &|_| Vec::new());
    let t = keep(cmd, s, p, "Recorded Walk", in_units(stops, per_metre(s)), false)?;
    let text = format!("The walk is kept as tour \"{}\" with {} stops.", t.model.name, t.stops().len());
    report(cmd, s, p, &t, text).map(Value::Object)
}

fn run_path(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.path";
    let t = which(cmd, s, p)?;
    let per = per_metre(s);
    let m = t.motion(1.0 / per).ok_or_else(|| refused(cmd, "The tour has no usable stops."))?;
    let fps = range(cmd, p, "fps", 0.1, 240.0)?.unwrap_or(30.0);
    let frames = m.frames(fps);
    let first = match p.get("first").filter(|v| !v.is_null()) {
        Some(_) => num_opt(cmd, p, "first")?
            .filter(|v| *v >= 0.0 && v.fract() == 0.0)
            .ok_or_else(|| bad(cmd, "`first` must be a frame number from 0"))? as u64,
        None => 0,
    };
    let count = count_opt(cmd, p, "count", MAX_FRAMES)?.unwrap_or(MAX_FRAMES);
    let row = |i: u64| {
        let q = m.at(i as f64 / fps);
        let (e, a) = (q.eye * per, q.target() * per);
        json!([e.x, e.y, e.z, a.x, a.y, a.z, q.fov.to_degrees()])
    };
    let rows: Vec<Value> = (first..frames.min(first.saturating_add(count))).map(row).collect();
    Ok(
        json!({ "handle": t.handle.hex(), "name": t.model.name, "seconds": m.duration(), "fps": fps, "frames": frames, "first": first, "columns": ["x", "y", "z", "targetX", "targetY", "targetZ", "fov"], "poses": rows }),
    )
}

/// The tour a value names.
pub fn handle_of(cmd: &str, s: &Session, p: &Value) -> Result<Handle> {
    Ok(which(cmd, s, p)?.handle)
}

/// The camera of a tour at a moment (metres), what else moves in it, and the moment.
pub fn camera_at(cmd: &str, s: &Session, p: &Value) -> Result<(bidcad_scene::SceneCamera, motion::Tracks, f64)> {
    let t = which(cmd, s, p)?;
    let m = t.motion(1.0 / per_metre(s)).ok_or_else(|| refused(cmd, "The tour has no usable stops."))?;
    let at = range(cmd, p, "time", 0.0, f64::MAX)?.unwrap_or(0.0);
    Ok((m.at(at).camera(&t.model.name), motion::Tracks::new(t.tracks()), at))
}

// ---------- step by step ----------

const NAME: Q = Q::Text { key: "name", msg: "Enter a name for the tour, or press Enter", optional: true };
const TOUR: Q = Q::Text { key: "tour", msg: "Enter name of the tour, or press Enter for the only one", optional: true };
const STOP: Q = num("stop", "Specify number of the stop", 1.0);

const NEW: Guide = guide("model3d.tour.new", &[NAME]);
const EDIT: Guide = guide(
    "model3d.tour.edit",
    &[
        TOUR,
        Q::Text { key: "name", msg: "Enter a new name, or press Enter to keep it", optional: true },
        Q::Num { key: "seconds", msg: "Specify how long it takes in seconds, or press Enter to keep it", def: Def::Skip },
    ],
)
.options(&[
    ("Closed", Q::YesNo { key: "closed", msg: "Go back to the first stop at the end?", default: true }),
    ("Lens", num("lens", "Specify lens in millimetres", 24.0)),
]);
const DELETE: Guide = guide("model3d.tour.delete", &[TOUR]);
const ADD_STOP: Guide = guide("model3d.tour.addstop", &[TOUR]).options(&[
    ("Seconds", num("seconds", "Specify seconds to the next stop", 3.0)),
    ("Pause", num("pause", "Specify how long the camera waits here in seconds", 1.0)),
    ("After", num("after", "Specify number of the stop it comes after (0: first)", 0.0)),
]);
const EDIT_STOP: Guide = guide(
    "model3d.tour.editstop",
    &[
        TOUR,
        STOP,
        Q::Num { key: "seconds", msg: "Specify seconds to the next stop, or press Enter to keep them", def: Def::Skip },
        Q::Num { key: "pause", msg: "Specify how long the camera waits here in seconds, or press Enter to keep it", def: Def::Skip },
    ],
)
.options(&[
    ("From", Q::Point { key: "from", msg: "Specify where the camera is", from: None, optional: false }),
    ("To", Q::Point { key: "to", msg: "Specify what it looks at", from: None, optional: false }),
    ("Lens", num("lens", "Specify lens in millimetres", 24.0)),
]);
const MOVE_STOP: Guide = guide("model3d.tour.movestop", &[TOUR, STOP, num("to", "Specify its new number", 1.0)]);
const DELETE_STOP: Guide = guide("model3d.tour.deletestop", &[TOUR, STOP]);
const ROUTE: Guide = guide("model3d.tour.route", &[TOUR, num("stop", "Specify number of the stop the stretch begins at", 1.0)]);
const ROOMS: Guide = guide("model3d.tour.rooms", &[NAME]).options(&[
    ("Lens", num("lens", "Specify lens in millimetres (18 wide, 24 rooms)", 20.0)),
    ("Seconds", num("seconds", "Specify how long it takes in seconds", 60.0)),
]);
const ORBIT: Guide = guide("model3d.tour.orbit", &[num("seconds", "Specify how long it takes in seconds", 24.0), NAME])
    .options(&[("Lens", num("lens", "Specify lens in millimetres", 28.0))]);
const CAMERAS: Guide = guide("model3d.tour.cameras", &[NAME]);
const CHECK: Guide = guide("model3d.tour.check", &[TOUR]);

macro_rules! answer {
    () => {
        " \u{2192} {handle, name, closed, seconds, stops: [{stop, from, to, lens, seconds, pause, flow, cut, name, roll, focus, blur, ease}], tracks, arrivals, ok, findings: [{stretch, message, fix: {command, params}}]}"
    };
}
macro_rules! stop_fields {
    () => {
        "from: [x, y, z] (the eye), to: [x, y, z] (what it looks at) | camera: name | view: current; lens? (mm), seconds? (to the next stop), pause? (seconds it waits first), flow? (0 stops here, 1 goes through without slowing down), ease? (how the stretch to the next stop passes: auto|linear|in|out|inOut|hold|[x1, y1, x2, y2]), cut? (true: a new shot begins here, the camera jumps to it), name? (of that shot), roll? (degrees), focus? (distance of what is sharp, 0 what it looks at), blur? (f-number, 0 all sharp)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    const MENU: &str = "Camera Tours";
    let mut v = vec![
        CommandSpec::new("model3d.tour.rooms", "Tour of the Rooms", run_rooms)
            .menu(&["3D", MENU, "Tour of the Rooms"])
            .params(concat!("{name?, tour? (change this one), rooms?: [names or handles] (in this order; else all, the nearest first), level?, lens? (mm, 20), speed? (drawing units a second), seconds? (whole tour; it never turns too fast to see anything: with too few of them the least interesting rooms are left out, and rooms that are named take the time they need), eyeHeight?, doors?: open|keep (doors on the way are opened)}", answer!(), " and visits, leftOut: [{room, handle, why}], inTime: asked|roomsLeftOut|longer, needs (the fewest seconds for all of its rooms), doorsOpened"))
            .interactive(|_| guide::run(&ROOMS))
            .long(),
        CommandSpec::new("model3d.tour.orbit", "Tour Around the Model", run_orbit)
            .menu(&["3D", MENU, "Tour Around the Model"])
            .params(concat!("{name?, tour? (change this one), around?: handles, radius?, height? (over the lowest point), lens? (mm, 28), seconds? (24), start? (degrees), clockwise?}", answer!()))
            .interactive(|_| guide::run(&ORBIT))
            .long(),
        CommandSpec::new("model3d.tour.cameras", "Tour from Cameras", run_cameras)
            .menu(&["3D", MENU, "Tour from Cameras"])
            .params(concat!("{name?, tour? (change this one), cameras?: [names or handles] (else all), closed?, lens?, speed?, seconds?, doors?: open|keep}", answer!()))
            .interactive(|_| guide::run(&CAMERAS)),
        CommandSpec::new("model3d.tour.new", "New Tour", run_new)
            .menu(&["3D", MENU, "New Tour"])
            .params(concat!("{name?, stops?: [{", stop_fields!(), "}] (else the current 3D view; each may have `time`, seconds from the beginning, instead of `seconds`), tracks?: [{channel: exposure|sunAltitude|sunAzimuth|plan|build (how much of its lines and of the model is there, 0 to 1), keys: [{time, value, ease?}]}], closed?, seconds? (whole tour), check?}", answer!()))
            .interactive(|_| guide::run(&NEW)),
        CommandSpec::new("model3d.tour.edit", "Change Tour", run_edit)
            .menu(&["3D", MENU, "Change Tour"])
            .params(concat!("{tour?: name or handle, name?, stops? (all of them), tracks? (all of them), closed?, seconds? (whole tour), lens? (all stops), check?}", answer!()))
            .interactive(|_| guide::run(&EDIT)),
        CommandSpec::new("model3d.tour.delete", "Delete Tour", run_delete)
            .menu(&["3D", MENU, "Delete Tour"])
            .params("{tour?: name or handle} \u{2192} {handle, name}")
            .interactive(|_| guide::run(&DELETE)),
        CommandSpec::new("model3d.tour.list", "List Tours", run_list)
            .menu(&["3D", MENU, "List Tours"])
            .params("{tour?} \u{2192} {tours: [{handle, name, closed, seconds, arrivals, stops: [{stop, from, to, lens, seconds, pause, flow}]}], count}")
            .noundo(),
        CommandSpec::new("model3d.tour.addstop", "Add Tour Stop", run_add_stop)
            .menu(&["3D", MENU, "Add Stop"])
            .params(concat!("{tour?, after? (number of a stop, 0 for the first place; else last), ", stop_fields!(), " (else the current 3D view), check?}", answer!()))
            .interactive(|_| guide::run(&ADD_STOP)),
        CommandSpec::new("model3d.tour.editstop", "Change Tour Stop", run_edit_stop)
            .menu(&["3D", MENU, "Change Stop"])
            .params(concat!("{tour?, stop: number, ", stop_fields!(), ", check?}", answer!()))
            .interactive(|_| guide::run(&EDIT_STOP)),
        CommandSpec::new("model3d.tour.movestop", "Reorder Tour Stops", run_move_stop)
            .menu(&["3D", MENU, "Reorder Stops"])
            .params(concat!("{tour?, stop: number, to: its new number, check?}", answer!()))
            .interactive(|_| guide::run(&MOVE_STOP)),
        CommandSpec::new("model3d.tour.deletestop", "Delete Tour Stop", run_delete_stop)
            .menu(&["3D", MENU, "Delete Stop"])
            .params(concat!("{tour?, stop: number, check?}", answer!()))
            .interactive(|_| guide::run(&DELETE_STOP)),
        CommandSpec::new("model3d.tour.check", "Check Tour", run_check)
            .menu(&["3D", MENU, "Check Tour"])
            .params("{tour?} \u{2192} {ok, findings: [{kind: crosses|shutDoor, stretch: [stop, stop], at, object, message, fix: {command, params}}]}")
            .noundo()
            .interactive(|_| guide::run(&CHECK)),
        CommandSpec::new("model3d.tour.route", "Go Round Obstacles", run_route)
            .menu(&["3D", MENU, "Go Round Obstacles"])
            .params(concat!("{tour?, stop: number the stretch begins at, speed?} (adds stops that go through the doors or around the building)", answer!()))
            .interactive(|_| guide::run(&ROUTE)),
        CommandSpec::new("model3d.tour.record", "Keep Recorded Walk", run_record)
            .params(concat!("{samples: [[seconds, x, y, z, azimuth, elevation, fov]] (degrees), metres?, name?, tour?, most? (stops)}", answer!())),
        CommandSpec::new("model3d.tour.path", "Tour Frames", run_path)
            .params("{tour?, fps? (30), first? (frame), count?} \u{2192} {seconds, frames, poses: [[x, y, z, targetX, targetY, targetZ, fov]]}")
            .noundo(),
    ];
    v.extend(keys::specs());
    v.extend(shots::specs());
    v.extend(flight::specs());
    v.extend(build::specs());
    v.extend(video::specs());
    v.extend(sheet::specs());
    v
}
