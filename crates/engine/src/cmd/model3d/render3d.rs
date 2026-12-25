//! RENDER3D: a picture of the model with light, shadow and materials. The picture is made by the
//! host ([`set_render3d`]), because the program that traces light is large and this crate also
//! goes to the browser, where it is loaded on its own when somebody asks for a picture.

use std::sync::OnceLock;

use bidcad_doc::{Drawing, EntityKind, Grade3d, Handle, Shape3d};
use bidcad_geom::Vec3;
use bidcad_scene::tour::{Stage, Tracks};
use bidcad_scene::{SAVED_SHAPE, SceneCamera};
use serde_json::{Map, Value, json};

use super::guide::{self, Guide, Q, guide};
use super::{count_opt, num_opt, per_metre, pt3_opt, xf};
use crate::cmd::{CommandSpec, bad, exchange, file, refused, str_param};
use crate::{Result, Session};

const CMD: &str = "render3d";
/// Largest side of a picture in pixels, and most pixels in all.
const MAX_SIDE: u64 = 16_384;
/// (A0 at 300 dots per inch.)
const MAX_PIXELS: u64 = 150_000_000;
const MAX_SAMPLES: u64 = 4096;
/// A day.
const MAX_TIME: f64 = 86_400.0;

/// Where a picture is taken from.
#[derive(Clone, Debug, PartialEq)]
pub enum Shot {
    /// The active camera of the drawing; without one the host chooses.
    Active,
    /// The whole building from outside.
    Exterior,
    /// The largest room.
    Interior,
    /// This camera (scene coordinates, metres).
    Camera(SceneCamera),
}

/// A picture to make. The host builds the scene of the drawing with `bidcad_scene::build`.
#[derive(Clone, Debug, PartialEq)]
pub struct Render3d {
    pub shot: Shot,
    pub width: u32,
    pub height: u32,
    /// Light paths per pixel.
    pub samples: u32,
    /// What is done with its light, its look included.
    pub grade: Grade3d,
    /// Measure exposure and white from the picture first; the rest of the grade is added to that.
    pub automatic: bool,
    /// The moment, seconds: water, rain and signs that move are where they are then.
    pub time: f64,
    /// How much of the model is there, in a film in which it is built (`bidcad_scene::tour::built`).
    pub built: Option<Stage>,
}

/// A picture made.
#[derive(Clone, Debug, PartialEq)]
pub struct Rendered3d {
    /// The bytes of a PNG file.
    pub bytes: Vec<u8>,
    /// The grade it has: another than asked for when it was measured.
    pub grade: Grade3d,
}

/// Make a picture of a drawing.
pub type Render3dHook = fn(&Drawing, &Render3d) -> std::result::Result<Rendered3d, String>;

static RENDER: OnceLock<Render3dHook> = OnceLock::new();

/// Install the host's renderer.
pub fn set_render3d(h: Render3dHook) {
    let _ = RENDER.set(h);
}

/// Straight down on everything, as a camera without perspective.
fn top(d: &Drawing, aspect: f64) -> Option<SceneCamera> {
    let scene = bidcad_scene::build(d, &bidcad_scene::BuildOptions { tolerance: 0.05, ..Default::default() });
    let (lo, hi) = scene.bounds?;
    let (c, size) = ((lo + hi) * 0.5, hi - lo);
    let high = Vec3::new(c.x, c.y, hi.z + size.len().max(1.0));
    let mut m = xf::translate(high);
    // North up when the plan is turned.
    m = m.mul(&xf::rotate_about(Vec3::ZERO, Vec3::Z, d.scene3d.north - std::f64::consts::FRAC_PI_2));
    let ortho = (size.x.max(size.y * aspect) * 1.05).max(0.1);
    Some(SceneCamera { name: "Top".into(), handle: Handle(0), transform: m, fov: 0.9, ortho, exposure: 1.0, focus: 0.0, opening: 0.0 })
}

fn camera_of(s: &Session, h: Handle) -> Result<SceneCamera> {
    let d = s.doc()?;
    let Some(EntityKind::Model3d(m)) = d.entity(h).map(|e| &e.kind) else {
        return Err(refused(CMD, format!("There is no object {} in the drawing.", h.hex())));
    };
    let Shape3d::Camera { fov, ortho, exposure } = &m.shape else { return Err(refused(CMD, "That object is not a camera.")) };
    let k = bidcad_scene::metres_per_unit(d);
    // The axes without the scale of the object, and its place in metres.
    let [x, y, z, o] = xf::axes(&m.placement);
    let transform = xf::frame(x.normalized(), y.normalized(), z.normalized(), o * k);
    Ok(SceneCamera { name: m.name.clone(), handle: h, transform, fov: *fov, ortho: ortho * k, exposure: *exposure, focus: 0.0, opening: 0.0 })
}

/// A camera by handle or by name, or given by the points it looks from and to.
fn shot(s: &Session, p: &Value, aspect: f64) -> Result<(Shot, Option<(Tracks, f64)>)> {
    if let Some(v) = p.get("camera").filter(|v| v.get("tour").is_some() && p.get("view").is_none_or(Value::is_null)) {
        let (mut camera, tracks, at) = super::tour::camera_at(CMD, s, v)?;
        camera.narrow(aspect, SAVED_SHAPE);
        return Ok((Shot::Camera(camera), Some((tracks, at)).filter(|t| !t.0.is_empty())));
    }
    still(s, p, aspect).map(|q| (q, None))
}

fn still(s: &Session, p: &Value, aspect: f64) -> Result<Shot> {
    // A picture narrower than the view of the camera is the middle of it.
    let framed = |mut c: SceneCamera| {
        c.narrow(aspect, SAVED_SHAPE);
        Shot::Camera(c)
    };
    let view = match p.get("view") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let t = v.as_str().map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default();
            if !["exterior", "interior", "top", "current"].contains(&t.as_str()) {
                return Err(bad(CMD, "`view` must be exterior, interior, top or current"));
            }
            Some(t)
        }
    };
    let cameras = || super::visible(s).into_iter().filter(|(_, m)| matches!(m.shape, Shape3d::Camera { .. })).collect::<Vec<_>>();
    if let Some(v) = p.get("camera").filter(|v| !v.is_null()) {
        if view.is_some() {
            return Err(bad(CMD, "Give `camera` or `view`, not both"));
        }
        if v.is_object() {
            let k = 1.0 / per_metre(s);
            let (from, to) = (pt3_opt(CMD, v, "from", 0.0)?, pt3_opt(CMD, v, "to", 0.0)?);
            let (Some(from), Some(to)) = (from, to) else { return Err(bad(CMD, "`camera` needs `from` and `to`: [x, y, z]")) };
            let fov = super::angle_opt(CMD, v, "fov")?.unwrap_or(1.2);
            if !(0.02..3.0).contains(&fov) {
                return Err(bad(CMD, "`camera.fov` must be from 2 to 170 degrees"));
            }
            let transform = xf::look_at(from * k, to * k, Vec3::Z).ok_or_else(|| bad(CMD, "The camera must look at a point away from it."))?;
            return Ok(framed(SceneCamera {
                name: "Camera".into(),
                handle: Handle(0),
                transform,
                fov,
                ortho: 0.0,
                exposure: 1.0,
                focus: 0.0,
                opening: 0.0,
            }));
        }
        let name = v.as_str().map_or_else(|| v.to_string(), |t| t.trim().to_string());
        let list = cameras();
        let by_name =
            list.iter().find(|(_, m)| m.name.eq_ignore_ascii_case(&name) || m.info.get("id").is_some_and(|i| i.eq_ignore_ascii_case(&name)));
        let found = by_name.or_else(|| list.iter().find(|(h, _)| h.hex().eq_ignore_ascii_case(name.trim_start_matches('#'))));
        let Some((h, _)) = found else {
            let names: Vec<&str> = list.iter().take(20).map(|(_, m)| m.name.as_str()).collect();
            let known =
                if names.is_empty() { "The drawing has no cameras: use `view`.".to_string() } else { format!("Cameras: {}.", names.join(", ")) };
            return Err(refused(CMD, format!("There is no camera \"{name}\". {known}")));
        };
        return Ok(framed(camera_of(s, *h)?));
    }
    Ok(match view.as_deref() {
        Some("exterior") => Shot::Exterior,
        Some("interior") => Shot::Interior,
        Some("top") => Shot::Camera(top(s.doc()?, aspect).ok_or_else(|| refused(CMD, "There is nothing to see: make 3D objects first."))?),
        Some("current") => {
            let v = &s.state()?.view3d;
            let transform =
                xf::look_at(v.eye(), v.target, Vec3::Z).ok_or_else(|| refused(CMD, "The 3D view looks straight down: use `view`: \"top\"."))?;
            let ortho = if v.parallel { 2.0 * v.distance * (v.fov / 2.0).tan() } else { 0.0 };
            framed(SceneCamera { name: "View".into(), handle: Handle(0), transform, fov: v.fov, ortho, exposure: 1.0, focus: 0.0, opening: 0.0 })
        }
        _ => Shot::Active,
    })
}

/// What the picture is graded with: `grade` and `look` over that of its camera or of the drawing.
fn grade(s: &Session, p: &Value, shot: &Shot) -> Result<Grade3d> {
    let d = s.doc()?;
    let tour = p.get("camera").filter(|c| c.get("tour").is_some()).map(|c| super::tour::handle_of(CMD, s, c)).transpose()?;
    let with = match shot {
        Shot::Camera(c) if c.handle.0 != 0 => Some(c.handle),
        Shot::Active => u64::from_str_radix(d.scene3d.camera.trim(), 16).ok().map(Handle),
        _ => tour,
    };
    let mut g = bidcad_scene::picture_looks::grade_for(d, with);
    if let Some(v) = p.get("grade").filter(|v| !v.is_null()) {
        g = super::grade::from_fields(CMD, &g, v)?;
    }
    if let Some(l) = p.get("look").filter(|v| !v.is_null()) {
        g.look = super::grade::look_checked(CMD, l.as_str().ok_or_else(|| bad(CMD, "`look` must be the name of a look"))?)?;
        g.look_amount = 100.0;
    }
    Ok(g)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let set = &s.doc()?.scene3d;
    let (w0, h0, n0) = (u64::from(set.width), u64::from(set.height), u64::from(set.samples));
    let (w, h) = (count_opt(CMD, p, "width", MAX_SIDE)?, count_opt(CMD, p, "height", MAX_SIDE)?);
    // One side alone keeps the shape of the picture.
    let keep = |v: u64, a: u64, b: u64| (v.saturating_mul(a) / b.max(1)).max(1);
    let (width, height) = match (w, h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, keep(w, h0, w0)),
        (None, Some(h)) => (keep(h, w0, h0), h),
        (None, None) => (w0.max(1), h0.max(1)),
    };
    // Never another size than the one asked for.
    if width.max(height) > MAX_SIDE || width * height > MAX_PIXELS {
        return Err(bad(
            CMD,
            format!(
                "A picture of {width} x {height} pixels is too large: at most {MAX_SIDE} on a side and {} million in all",
                MAX_PIXELS / 1_000_000
            ),
        ));
    }
    let samples = count_opt(CMD, p, "samples", MAX_SAMPLES)?.unwrap_or(n0.clamp(1, MAX_SAMPLES));
    if str_param(p, "format").is_some_and(|f| !f.trim().trim_start_matches('.').eq_ignore_ascii_case("png")) {
        return Err(bad(CMD, "`format` must be png"));
    }
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty());
    if path.is_some_and(|f| !f.to_ascii_lowercase().ends_with(".png")) {
        return Err(bad(CMD, "`path` must end in .png"));
    }
    let (shot, moves) = shot(s, p, width as f64 / height as f64)?;
    // A picture of a tour is of that moment of the tour.
    let of_tour = p.get("camera").filter(|c| c.get("tour").is_some()).unwrap_or(&Value::Null);
    let time = match num_opt(CMD, p, "time")? {
        Some(t) => Some(t),
        None => num_opt(CMD, of_tour, "time")?,
    };
    let time = time.unwrap_or(0.0);
    if !(0.0..=MAX_TIME).contains(&time) {
        return Err(bad(CMD, "`time` must be from 0 to 86400 seconds"));
    }
    let small = |v: u64| u32::try_from(v).unwrap_or(1);
    let grade = grade(s, p, &shot)?;
    let automatic = super::flag(CMD, p, "automatic", false)?;
    let built = moves.as_ref().filter(|m| m.0.builds()).map(|(tracks, at)| tracks.stage(*at));
    let what = Render3d { built, shot, width: small(width), height: small(height), samples: small(samples), time, grade, automatic };
    let Some(render) = RENDER.get() else {
        return Err(refused(
            CMD,
            "Pictures are not made here. Open the 3D view and choose Render, use the command-line program, or export the model for Blender (EXPORT3D, format blender) and render it there.",
        ));
    };
    if !s.doc()?.model.iter().any(
        |e| matches!(&e.kind, EntityKind::Model3d(m) if !matches!(m.shape, Shape3d::Camera { .. } | Shape3d::Light { .. } | Shape3d::Tour { .. })),
    ) {
        return Err(refused(CMD, "There is nothing to see: make 3D objects first."));
    }
    let mut d = std::borrow::Cow::Borrowed(s.doc()?);
    if let Some((tracks, at)) = &moves {
        // The sun of that moment of the tour, and what is open then.
        let d = d.to_mut();
        tracks.at(*at).put(&mut d.scene3d);
        tracks.open(d, *at);
    }
    let Rendered3d { bytes, grade } = render(&d, &what).map_err(|e| refused(CMD, crate::as_sentence(&e)))?;
    let mut o = Map::new();
    o.insert("format".into(), json!("png"));
    o.insert("width".into(), json!(width));
    o.insert("height".into(), json!(height));
    o.insert("bytes".into(), json!(bytes.len()));
    if !grade.is_plain() {
        o.insert("grade".into(), json!(grade));
    }
    let message = match path {
        Some(f) => {
            exchange::write_file(CMD, f, &bytes)?;
            o.insert("path".into(), json!(f));
            format!("Picture saved: {f}")
        }
        None => {
            o.insert("data".into(), json!(file::base64_encode(&bytes)));
            format!("Picture of {width} x {height} pixels made.")
        }
    };
    o.insert("message".into(), json!(message));
    Ok(Value::Object(o))
}

const RENDER3D: Guide = guide(
    CMD,
    &[
        Q::Choice {
            key: "view",
            msg: "Picture of what?",
            options: &[("Exterior", "exterior"), ("Interior", "interior"), ("Top", "top"), ("Current view", "current")],
        },
        Q::Text { key: "path", msg: "Enter name of the PNG file", optional: false },
    ],
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Render Picture", run)
            .menu(&["3D", "Render Picture"])
            .params(
                "{camera?: name | id | handle | {from: [x, y, z], to: [x, y, z], fov? (degrees)} | {tour: name, time: seconds} | view?: exterior|interior|top|current (default: the active camera), width?, height?, samples? (default: the scene settings), time? (seconds, for water, rain and signs that move; default: that of the tour, or 0), grade?: {contrast: 10, ...} | \"warmer, more contrast\", look?: name|none, automatic? (measure exposure and white), format?: png, path? (else returns base64 `data`)} \u{2192} {format, width, height, bytes, grade?, path? | data, message}",
            )
            .noundo()
            .interactive(|_| guide::run(&RENDER3D)),
    ]
}
