//! Sun, sky, picture settings and building levels.

use crate::order::Arrange as _;
use bidcad_doc::{Grade3d, Level3d, Scene3d};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide, num};
use super::{angle_opt, catalogue, count_opt, flag, length, model_param, num_opt, plan, size_opt, solar, text_param, xf};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

/// The scene settings as people read them: angles in degrees.
pub fn settings_json(sc: &Scene3d) -> Value {
    json!({
        "sun": sc.sun, "azimuth": sc.sun_azimuth.to_degrees(), "altitude": sc.sun_altitude.to_degrees(), "sunStrength": sc.sun_strength,
        "skyStrength": sc.sky_strength, "north": sc.north.to_degrees(), "ground": sc.ground, "groundLevel": sc.ground_level,
        "groundMaterial": sc.ground_material, "exposure": sc.exposure, "camera": sc.camera, "width": sc.width, "height": sc.height,
        "samples": sc.samples, "grade": sc.grade, "levels": sc.levels, "currentLevel": sc.current_level,
    })
}

fn range(cmd: &str, p: &Value, key: &str, lo: f64, hi: f64) -> Result<Option<f64>> {
    match num_opt(cmd, p, key)? {
        Some(v) if !(lo..=hi).contains(&v) => Err(bad(cmd, format!("`{key}` must be from {lo} to {hi}"))),
        v => Ok(v),
    }
}

fn sun_from_place(cmd: &str, p: &Value) -> Result<solar::Sun> {
    let day = text_param(cmd, p, "date")?;
    let (y, m, d) = solar::date(day).ok_or_else(|| bad(cmd, "`date` must be a day like 2026-06-21 (year-month-day)"))?;
    let hours = match p.get("time") {
        Some(Value::Number(n)) => n.as_f64().filter(|h| (0.0..=24.0).contains(h)),
        Some(Value::String(t)) => solar::time(t),
        None | Some(Value::Null) => Some(12.0),
        _ => None,
    };
    let hours = hours.ok_or_else(|| bad(cmd, "`time` must be a time of day like 14:30"))?;
    let need = |key: &str, v: Option<f64>| v.ok_or_else(|| bad(cmd, format!("`{key}` (degrees) is required with a date")));
    let lat = need("latitude", range(cmd, p, "latitude", -90.0, 90.0)?)?;
    let lon = need("longitude", range(cmd, p, "longitude", -180.0, 180.0)?)?;
    // Clock time from Greenwich; without it, the time zone the place would naturally have.
    let zone = range(cmd, p, "utcOffset", -14.0, 14.0)?.unwrap_or_else(|| (lon / 15.0).round());
    Ok(solar::sun(y, m, d, hours - zone, lat, lon))
}

fn run_sun(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "sun";
    let mut sc = s.doc()?.scene3d.clone();
    let mut message = String::new();
    if p.get("date").is_some_and(|v| !v.is_null()) {
        let at = sun_from_place(cmd, p)?;
        (sc.sun_azimuth, sc.sun_altitude) = (at.azimuth, at.altitude);
        sc.sun = true;
    } else {
        if let Some(a) = angle_opt(cmd, p, "azimuth")? {
            sc.sun_azimuth = bidcad_geom::norm_angle(a);
            sc.sun = true;
        }
        if let Some(a) = range(cmd, p, "altitude", -90.0, 90.0)? {
            sc.sun_altitude = a.to_radians();
            sc.sun = true;
        }
    }
    sc.sun = flag(cmd, p, "on", sc.sun)?;
    if sc.sun && sc.sun_altitude <= 0.0 {
        message = "The sun is below the horizon: it is evening or night, and the light comes from the sky and the lamps.".into();
    }
    if let Some(k) = range(cmd, p, "strength", 0.0, 100.0)? {
        sc.sun_strength = k;
    }
    if let Some(n) = angle_opt(cmd, p, "north")? {
        sc.north = bidcad_geom::norm_angle(n);
    }
    let r = json!({ "on": sc.sun, "azimuth": sc.sun_azimuth.to_degrees(), "altitude": sc.sun_altitude.to_degrees(), "message": message });
    if s.doc()?.scene3d != sc {
        s.doc_mut()?.scene3d = sc;
    }
    Ok(r)
}

fn run_settings(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "scene.settings";
    let known = [
        "sun",
        "azimuth",
        "altitude",
        "sunStrength",
        "skyStrength",
        "north",
        "ground",
        "groundLevel",
        "groundMaterial",
        "exposure",
        "camera",
        "width",
        "height",
        "samples",
        "grade",
        "look",
    ];
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !known.contains(&k.as_str()))) {
        return Err(bad(cmd, format!("There is no setting `{k}`: use {}.", known.join(", "))));
    }
    let mut sc = s.doc()?.scene3d.clone();
    sc.sun = flag(cmd, p, "sun", sc.sun)?;
    sc.ground = flag(cmd, p, "ground", sc.ground)?;
    if let Some(a) = angle_opt(cmd, p, "azimuth")? {
        sc.sun_azimuth = bidcad_geom::norm_angle(a);
    }
    if let Some(a) = angle_opt(cmd, p, "north")? {
        sc.north = bidcad_geom::norm_angle(a);
    }
    if let Some(a) = range(cmd, p, "altitude", -90.0, 90.0)? {
        sc.sun_altitude = a.to_radians();
    }
    for (key, lo, hi, slot) in [
        ("sunStrength", 0.0, 100.0, &mut sc.sun_strength),
        ("skyStrength", 0.0, 100.0, &mut sc.sky_strength),
        ("groundLevel", -1e5, 1e5, &mut sc.ground_level),
        ("exposure", -20.0, 20.0, &mut sc.exposure),
    ] {
        if let Some(v) = range(cmd, p, key, lo, hi)? {
            *slot = v;
        }
    }
    for (key, max, slot) in [("width", 16_384, &mut sc.width), ("height", 16_384, &mut sc.height), ("samples", 100_000, &mut sc.samples)] {
        if let Some(v) = count_opt(cmd, p, key, max)? {
            *slot = u32::try_from(v).unwrap_or(*slot);
        }
    }
    if let Some(t) = str_param(p, "groundMaterial") {
        if !catalogue::material_known(s.doc()?, t) {
            return Err(refused(cmd, format!("There is no material \"{t}\": model3d.materials lists them.")));
        }
        sc.ground_material = t.trim().to_string();
    }
    if let Some(v) = p.get("grade").filter(|v| !v.is_null()) {
        // A whole one: what is not named is not done.
        let base = if v.is_string() { sc.grade.clone() } else { Grade3d::default() };
        sc.grade = super::grade::from_fields(cmd, &base, v)?;
    }
    if let Some(t) = str_param(p, "look") {
        (sc.grade.look, sc.grade.look_amount) = (super::grade::look_checked(cmd, t)?, 100.0);
    }
    if p.get("camera").is_some_and(|v| v.as_str() == Some("")) {
        sc.camera.clear();
    } else if let Some((h, m)) = model_param(cmd, s, p, "camera")? {
        if !matches!(m.shape, bidcad_doc::Shape3d::Camera { .. }) {
            return Err(refused(cmd, "`camera` must be a camera: draw one with the Camera command."));
        }
        sc.camera = h.hex();
    }
    let r = settings_json(&sc);
    if s.doc()?.scene3d != sc {
        s.doc_mut()?.scene3d = sc;
    }
    Ok(r)
}

// ---------- levels ----------

const MAX_LEVELS: usize = 1000;

fn level_index(s: &Session, name: &str) -> Result<Option<usize>> {
    Ok(s.doc()?.scene3d.levels.iter().position(|l| l.name.eq_ignore_ascii_case(name.trim())))
}

fn need_level(cmd: &str, s: &Session, p: &Value) -> Result<usize> {
    let name = text_param(cmd, p, "name")?;
    level_index(s, name)?.ok_or_else(|| {
        let names: Vec<String> = s.doc().map(|d| d.scene3d.levels.iter().map(|l| l.name.clone()).collect()).unwrap_or_default();
        let hint = if names.is_empty() { "make one with level.new".to_string() } else { format!("there are {}", names.join(", ")) };
        refused(cmd, format!("There is no level \"{name}\": {hint}."))
    })
}

fn levels_json(sc: &Scene3d) -> Value {
    json!({ "levels": sc.levels, "current": sc.current_level })
}

fn sorted(sc: &mut Scene3d) {
    sc.levels.arrange_by(|a, b| a.elevation.total_cmp(&b.elevation));
}

fn run_level_new(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "level.new";
    let sc = s.doc()?.scene3d.clone();
    let name = match str_param(p, "name").map(str::trim).filter(|t| !t.is_empty()) {
        Some(n) => n.to_string(),
        None => (sc.levels.len() + 1..)
            .map(|i| format!("Level {i}"))
            .find(|n| !sc.levels.iter().any(|l| l.name.eq_ignore_ascii_case(n)))
            .unwrap_or_default(),
    };
    if name.chars().count() > 255 {
        return Err(bad(cmd, "`name` must have at most 255 characters"));
    }
    if level_index(s, &name)?.is_some() {
        return Err(refused(cmd, format!("There is already a level called \"{name}\".")));
    }
    if sc.levels.len() >= MAX_LEVELS {
        return Err(refused(cmd, format!("A drawing can have at most {MAX_LEVELS} levels.")));
    }
    let height = size_opt(cmd, p, "height")?.unwrap_or_else(|| sc.levels.last().map_or_else(|| length(s, 2700.0, 108.0), |l| l.height));
    // On top of the highest one, with the thickness of a usual floor in between.
    let above = sc.levels.last().map_or(0.0, |l| l.elevation + l.height + length(s, 300.0, 12.0));
    let level = Level3d { name: name.clone(), elevation: num_opt(cmd, p, "elevation")?.unwrap_or(above), height };
    let current = flag(cmd, p, "current", true)?;
    let sc = &mut s.doc_mut()?.scene3d;
    sc.levels.push(level);
    sorted(sc);
    if current {
        sc.current_level = name;
    }
    Ok(levels_json(sc))
}

fn run_level_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "level.edit";
    let i = need_level(cmd, s, p)?;
    let old = s.doc()?.scene3d.levels.get(i).cloned().unwrap_or_default();
    let mut new = old.clone();
    if let Some(n) = str_param(p, "rename").map(str::trim).filter(|t| !t.is_empty()) {
        if level_index(s, n)?.is_some_and(|j| j != i) {
            return Err(refused(cmd, format!("There is already a level called \"{n}\".")));
        }
        new.name = n.to_string();
    }
    new.elevation = num_opt(cmd, p, "elevation")?.unwrap_or(old.elevation);
    new.height = size_opt(cmd, p, "height")?.unwrap_or(old.height);
    let by = new.elevation - old.elevation;
    let mut moved = 0;
    if flag(cmd, p, "moveObjects", false)? && by != 0.0 {
        // What stands on the level: from its floor (and the slab under it) to the next one.
        let next = s.doc()?.scene3d.levels.get(i + 1).map_or(f64::INFINITY, |l| l.elevation);
        let stands = |m: &bidcad_doc::Model3d| {
            let (lo, hi) = plan::box_of(m);
            // The floor of a level is level with it and goes down from there.
            (old.elevation - 1e-6..next - 1e-6).contains(&if hi.z <= old.elevation + 1e-6 { hi.z } else { lo.z })
        };
        let own: Vec<_> = super::visible(s).into_iter().filter(|(_, m)| stands(m)).collect();
        moved = own.len();
        super::change(s, cmd, own, |m| {
            m.placement = xf::translate(bidcad_geom::Vec3::new(0.0, 0.0, by)).mul(&m.placement);
            Ok(())
        })?;
    }
    let sc = &mut s.doc_mut()?.scene3d;
    if sc.current_level.eq_ignore_ascii_case(&old.name) {
        sc.current_level.clone_from(&new.name);
    }
    if let Some(l) = sc.levels.get_mut(i) {
        *l = new;
    }
    sorted(sc);
    let mut r = levels_json(sc);
    if let Some(o) = r.as_object_mut() {
        o.insert("moved".into(), json!(moved));
    }
    Ok(r)
}

fn run_level_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let i = need_level("level.delete", s, p)?;
    let sc = &mut s.doc_mut()?.scene3d;
    let gone = sc.levels.remove(i);
    if sc.current_level.eq_ignore_ascii_case(&gone.name) {
        sc.current_level.clear();
    }
    let mut r = levels_json(sc);
    if let Some(o) = r.as_object_mut() {
        o.insert("message".into(), json!(format!("Level \"{}\" was deleted; its objects stay where they are.", gone.name)));
    }
    Ok(r)
}

fn run_level(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "level";
    if p.get("name").is_none_or(|v| v.is_null()) {
        return Ok(levels_json(&s.doc()?.scene3d));
    }
    if str_param(p, "name").is_some_and(|n| n.trim().is_empty() || n.trim() == "0") {
        if !s.doc()?.scene3d.current_level.is_empty() {
            s.doc_mut()?.scene3d.current_level.clear();
        }
        return Ok(levels_json(&s.doc()?.scene3d));
    }
    let i = need_level(cmd, s, p)?;
    let l = s.doc()?.scene3d.levels.get(i).cloned().unwrap_or_default();
    if s.doc()?.scene3d.current_level != l.name {
        s.doc_mut()?.scene3d.current_level.clone_from(&l.name);
    }
    let mut r = levels_json(&s.doc()?.scene3d);
    if let Some(o) = r.as_object_mut() {
        let at = guide::number_text(l.elevation);
        o.insert("message".into(), json!(format!("New 3D objects now stand on \"{}\", at elevation {at}.", l.name)));
    }
    Ok(r)
}

fn by_date(a: &Map<String, Value>) -> bool {
    a.get("how").and_then(Value::as_str) == Some("date")
}
fn by_angle(a: &Map<String, Value>) -> bool {
    !by_date(a)
}
const SUN: Guide = guide(
    "sun",
    &[
        Q::Choice {
            key: "how",
            msg: "Place the sun by its direction or by date and place?",
            options: &[("Direction", "direction"), ("dAte", "date")],
        },
        Q::If { when: by_angle, ask: &num("azimuth", "Specify direction of the sun in degrees clockwise from north", 220.0) },
        Q::If { when: by_angle, ask: &num("altitude", "Specify height of the sun above the horizon in degrees", 42.0) },
        Q::If { when: by_date, ask: &Q::Text { key: "date", msg: "Enter date (year-month-day)", optional: false } },
        Q::If { when: by_date, ask: &Q::Text { key: "time", msg: "Enter time of day (14:30), or press Enter for noon", optional: true } },
        Q::If { when: by_date, ask: &num("latitude", "Specify latitude in degrees, north positive", 40.0) },
        Q::If { when: by_date, ask: &num("longitude", "Specify longitude in degrees, east positive", 0.0) },
    ],
);
const SETTINGS: Guide = guide(
    "scene.settings",
    &[
        Q::Num { key: "width", msg: "Specify width of the picture in pixels", def: Def::From(|s, _| Some(f64::from(s.doc().ok()?.scene3d.width))) },
        Q::Num {
            key: "height",
            msg: "Specify height of the picture in pixels",
            def: Def::From(|s, _| Some(f64::from(s.doc().ok()?.scene3d.height))),
        },
        Q::Num { key: "exposure", msg: "Specify exposure in stops (0 is normal)", def: Def::From(|s, _| Some(s.doc().ok()?.scene3d.exposure)) },
    ],
)
.options(&[
    ("Sky", num("skyStrength", "Specify strength of the sky light (1 is a clear day)", 1.0)),
    ("sUn", num("sunStrength", "Specify strength of the sun light (1 is a clear day)", 1.0)),
    ("North", num("north", "Specify direction of north in degrees from the X axis", 90.0)),
    ("Ground", Q::YesNo { key: "ground", msg: "Show the ground?", default: true }),
    ("saMples", num("samples", "Specify samples for each pixel of the final picture", 128.0)),
]);
const LEVEL_NEW: Guide = guide(
    "level.new",
    &[
        Q::Text { key: "name", msg: "Enter name of the new level, or press Enter for the next number", optional: true },
        Q::Num { key: "elevation", msg: "Specify its elevation, or press Enter to put it on top of the others", def: Def::Skip },
        Q::Num { key: "height", msg: "Specify its height, or press Enter for the usual one", def: Def::Skip },
    ],
);
const LEVEL: Guide = guide("level", &[Q::Text { key: "name", msg: "Enter the level new objects stand on (0 for none)", optional: false }]);
const LEVEL_DELETE: Guide = guide("level.delete", &[Q::Text { key: "name", msg: "Enter name of the level to delete", optional: false }]);
const LEVEL_EDIT: Guide = guide(
    "level.edit",
    &[
        Q::Text { key: "name", msg: "Enter name of the level to change", optional: false },
        Q::Text { key: "rename", msg: "Enter a new name, or press Enter to keep it", optional: true },
        Q::Num { key: "elevation", msg: "Specify new elevation, or press Enter to keep it", def: Def::Skip },
        Q::Num { key: "height", msg: "Specify new height, or press Enter to keep it", def: Def::Skip },
        Q::YesNo { key: "moveObjects", msg: "Move the objects of the level with it?", default: true },
    ],
);

/// Only for level commands that ask first.
fn show_levels(s: &mut Session) {
    let Ok(d) = s.doc() else { return };
    let list: Vec<String> = d.scene3d.levels.iter().map(|l| format!("{} ({})", l.name, guide::number_text(l.elevation))).collect();
    let text = if list.is_empty() { "There are no levels yet: level.new makes one.".to_string() } else { format!("Levels: {}", list.join(", ")) };
    s.echo(text);
}

struct Listed(Box<dyn crate::Interactive>);
impl crate::Interactive for Listed {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn prompt(&self, s: &Session) -> crate::Prompt {
        self.0.prompt(s)
    }
    fn begin(&mut self, s: &mut Session) -> Result<crate::Step> {
        show_levels(s);
        self.0.begin(s)
    }
    fn input(&mut self, s: &mut Session, i: crate::Input) -> Result<crate::Step> {
        self.0.input(s, i)
    }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("sun", "Sun", run_sun)
            .menu(&["3D", "Lights and Cameras", "Sun"])
            .params("{azimuth? (degrees clockwise from north), altitude? (degrees)} | {date: \"2026-06-21\", time? (\"14:30\", local), latitude, longitude, utcOffset? (hours)}, on?, strength?, north? (degrees from X) → {on, azimuth, altitude}")
            .interactive(|_| guide::run(&SUN)),
        CommandSpec::new("scene.settings", "Scene Settings", run_settings)
            .menu(&["3D", "Lights and Cameras", "Scene Settings"])
            .params("{sun?, azimuth?, altitude?, sunStrength?, skyStrength?, north?, ground?, groundLevel? (metres), groundMaterial?, exposure? (stops), camera?: handle, width?, height?, samples?} → every setting")
            .interactive(|_| guide::run(&SETTINGS)),
        CommandSpec::new("level", "Current Level", run_level)
            .menu(&["3D", "Building", "Levels", "Current Level"])
            .params("{name?} (\"\" for none) → {levels: [{name, elevation, height}], current}")
            .interactive(|_| guide::run(&LEVEL).map(|g| Box::new(Listed(g)) as Box<dyn crate::Interactive>)),
        CommandSpec::new("level.new", "New Level", run_level_new)
            .menu(&["3D", "Building", "Levels", "New Level"])
            .params("{name?, elevation? (on top of the highest), height?, current? (true)} → {levels, current}")
            .interactive(|_| guide::run(&LEVEL_NEW)),
        CommandSpec::new("level.edit", "Change Level", run_level_edit)
            .menu(&["3D", "Building", "Levels", "Change Level"])
            .params("{name, rename?, elevation?, height?, moveObjects? (with their level)} → {levels, current, moved}")
            .interactive(|_| guide::run(&LEVEL_EDIT).map(|g| Box::new(Listed(g)) as Box<dyn crate::Interactive>)),
        CommandSpec::new("level.delete", "Delete Level", run_level_delete)
            .menu(&["3D", "Building", "Levels", "Delete Level"])
            .params("{name} → {levels, current}")
            .interactive(|_| guide::run(&LEVEL_DELETE).map(|g| Box::new(Listed(g)) as Box<dyn crate::Interactive>)),
    ]
}
