//! Lights and cameras.

use bidcad_doc::{Category3d, LightKind, Model3d, Shape3d};
use bidcad_geom::{Vec2, Vec3};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, ELEVATION, Guide, Q, dist, guide, num, point, point_from};
use super::{
    angle_opt, base_level, elevation, flag, length, make, model_param, num_opt, one_of, per_metre, pt3, pt3_opt, size_opt, storey, with_common, xf,
};
use crate::cmd::{CommandSpec, bad};
use crate::{Result, Session};

/// The width of the picture a lens length is measured against, millimetres.
const FILM: f64 = 36.0;

/// An sRGB value as linear light.
fn linear(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The colour of light at a temperature in kelvin (2700 warm, 6500 daylight), linear.
pub fn warm(k: f64) -> [f32; 3] {
    let t = k.clamp(1000.0, 15_000.0) / 100.0;
    let (r, g, b) = if t <= 66.0 {
        (255.0, 99.470_802_586 * t.ln() - 161.119_568_166, if t <= 19.0 { 0.0 } else { 138.517_731_223 * (t - 10.0).ln() - 305.044_792_730 })
    } else {
        (329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2), 288.122_169_528 * (t - 60.0).powf(-0.075_514_849_2), 255.0)
    };
    [r, g, b].map(|v| linear((v / 255.0).clamp(0.0, 1.0)) as f32)
}

/// `color` as `"#rrggbb"`, a colour name or `[r, g, b]` (linear, 0 to 1), or a `temperature`.
fn light_color(cmd: &str, p: &Value) -> Result<[f32; 3]> {
    match p.get("lightColor") {
        None | Some(Value::Null) => Ok(warm(num_opt(cmd, p, "temperature")?.unwrap_or(4000.0))),
        Some(v) => {
            let c = super::materials::srgb(cmd, "lightColor", v)?;
            Ok(if v.is_array() { c } else { c.map(|v| linear(f64::from(v)) as f32) })
        }
    }
}

const KINDS: &[&str] = &["point", "spot", "area", "sun"];

pub fn build_light(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "light";
    let kind: LightKind = one_of(cmd, p, "kind", KINDS)?.unwrap_or_default();
    // Just under the ceiling unless told where.
    let z = num_opt(cmd, p, "elevation")?.unwrap_or_else(|| base_level(s) + storey(s) - 0.1 * per_metre(s));
    let at = pt3(cmd, p, "at", z)?;
    let power = match num_opt(cmd, p, "power")? {
        Some(v) if v < 0.0 => return Err(bad(cmd, "`power` must be zero or a positive number of watts")),
        Some(v) => v,
        None => match kind {
            LightKind::Sun => 3.0,
            LightKind::Area => 40.0,
            LightKind::Spot => 15.0,
            LightKind::Point => 10.0,
        },
    };
    let size = match (size_opt(cmd, p, "width")?, size_opt(cmd, p, "depth")?) {
        (None, None) if kind == LightKind::Area => Vec2::new(length(s, 600.0, 24.0), length(s, 600.0, 24.0)),
        (None, None) => Vec2::new(length(s, 50.0, 2.0), 0.0),
        (w, d) => {
            let w = w.or(d).unwrap_or(0.0);
            Vec2::new(w, d.unwrap_or(if kind == LightKind::Area { w } else { 0.0 }))
        }
    };
    let angle = match angle_opt(cmd, p, "angle")? {
        Some(a) => a,
        None if kind == LightKind::Spot => 60f64.to_radians(),
        None if kind == LightKind::Sun => 0.53f64.to_radians(),
        None => 0.0,
    };
    let blend = num_opt(cmd, p, "blend")?.unwrap_or(if kind == LightKind::Spot { 0.3 } else { 0.0 });
    let name = match kind {
        LightKind::Point => "Lamp",
        LightKind::Spot => "Spotlight",
        LightKind::Area => "Light Panel",
        LightKind::Sun => "Sun",
    };
    let mut m = Model3d::new(name, Category3d::Lighting, Shape3d::Light { kind, power, color: light_color(cmd, p)?, size, angle, blend });
    m.placement = match pt3_opt(cmd, p, "target", base_level(s))? {
        Some(t) => {
            // Where it shines, to aim it later from there.
            m.info.insert("distance".into(), far_text((t - at).len()));
            xf::look_at(at, t, Vec3::Z).ok_or_else(|| bad(cmd, "The target must be away from the light."))?
        }
        // Straight down.
        None => super::upright_at(at, angle_opt(cmd, p, "rotation")?.unwrap_or(0.0)),
    };
    Ok(vec![m])
}

/// The horizontal angle of view of a lens, or the angle given in degrees.
fn view_angle(cmd: &str, p: &Value) -> Result<Option<f64>> {
    if let Some(mm) = size_opt(cmd, p, "lens")? {
        return Ok(Some(2.0 * (FILM / 2.0 / mm).atan()));
    }
    match angle_opt(cmd, p, "fov")? {
        Some(a) if !(1f64.to_radians()..=175f64.to_radians()).contains(&a) => Err(bad(cmd, "`fov` must be from 1 to 175 degrees")),
        a => Ok(a),
    }
}

/// The lens length that sees an angle.
pub fn lens_of(fov: f64) -> f64 {
    FILM / 2.0 / (fov / 2.0).tan().max(1e-9)
}

/// How far away the point is that a camera or a light looks at: exactly, or it moves by itself when it is aimed again.
fn far_text(v: f64) -> String {
    format!("{v}")
}

pub fn build_camera(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "camera";
    // Eye height above the floor.
    let eye = elevation(cmd, s, p)? + size_opt(cmd, p, "eyeHeight")?.unwrap_or_else(|| length(s, 1600.0, 63.0));
    let from = pt3(cmd, p, "from", eye)?;
    let to = pt3(cmd, p, "to", from.z)?;
    let fov = view_angle(cmd, p)?.unwrap_or_else(|| 2.0 * (FILM / 2.0 / 24.0f64).atan());
    let shape = Shape3d::Camera { fov, ortho: num_opt(cmd, p, "ortho")?.unwrap_or(0.0), exposure: num_opt(cmd, p, "exposure")?.unwrap_or(1.0) };
    let mut m = Model3d::new("Camera", Category3d::Generic, shape);
    m.placement = xf::look_at(from, to, Vec3::Z).ok_or_else(|| bad(cmd, "The camera must look at a point away from it."))?;
    // Where it looks, to turn round it and to edit it later.
    let away = (to - from).len();
    m.info.insert("distance".into(), far_text(away));
    Ok(vec![m])
}

fn run_camera(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "camera";
    let first = s.doc()?.scene3d.camera.is_empty();
    let current = flag(cmd, p, "current", first)?;
    // Each camera has its own name.
    let named = p.get("name").and_then(Value::as_str).is_some_and(|n| !n.trim().is_empty());
    let count = super::visible(s).iter().filter(|(_, m)| matches!(m.shape, Shape3d::Camera { .. })).count();
    let p = if named { p.clone() } else { super::with(p, "name", json!(format!("Camera {}", count + 1))) };
    let r = make(s, &p, cmd, build_camera)?;
    if current && let Some(h) = r.get("handle").and_then(Value::as_str) {
        s.doc_mut()?.scene3d.camera = h.to_string();
    }
    Ok(r)
}

/// Point an existing camera or light somewhere else, or change its lens.
fn run_aim(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "camera.edit";
    let (h, mut m) = match model_param(cmd, s, p, "handle")? {
        Some(v) => v,
        None => super::models(cmd, s, p)?.into_iter().next().ok_or_else(|| bad(cmd, "`handle` is required"))?,
    };
    if !matches!(m.shape, Shape3d::Camera { .. } | Shape3d::Light { .. }) {
        return Err(bad(cmd, "Only cameras and lights can be aimed: select one of them."));
    }
    let old = m.origin();
    let [_, _, back, _] = xf::axes(&m.placement);
    let away = m.info.get("distance").and_then(|t| t.parse::<f64>().ok()).filter(|d| *d > 0.0 && d.is_finite()).unwrap_or_else(|| per_metre(s) * 3.0);
    let was = old - back.normalized() * away;
    let from = pt3_opt(cmd, p, "from", old.z)?;
    let to = pt3_opt(cmd, p, "to", was.z)?;
    if from.is_some() || to.is_some() {
        let (from, to) = (from.unwrap_or(old), to.unwrap_or(was));
        m.placement = xf::look_at(from, to, Vec3::Z).ok_or_else(|| bad(cmd, "It must look at a point away from it."))?;
        m.info.insert("distance".into(), far_text((to - from).len()));
    }
    let angle = view_angle(cmd, p)?;
    let (new_ortho, new_exposure) = (num_opt(cmd, p, "ortho")?, num_opt(cmd, p, "exposure")?);
    if let Shape3d::Camera { fov, ortho, exposure } = &mut m.shape {
        *fov = angle.unwrap_or(*fov);
        *ortho = new_ortho.unwrap_or(*ortho);
        *exposure = new_exposure.unwrap_or(*exposure);
    }
    if flag(cmd, p, "current", false)? {
        s.doc_mut()?.scene3d.camera = h.hex();
    }
    super::replace(s, cmd, h, m)?;
    Ok(json!({ "handle": h.hex(), "handles": [h.hex()] }))
}

fn is(a: &Map<String, Value>, kinds: &[&str]) -> bool {
    a.get("kind").and_then(Value::as_str).is_some_and(|k| kinds.contains(&k))
}
const LIGHT: Guide = guide(
    "light",
    &[
        Q::Choice { key: "kind", msg: "Which kind of light?", options: &[("Point", "point"), ("Spot", "spot"), ("pAnel", "area"), ("sUn", "sun")] },
        point("at", "Specify where the light is"),
        Q::If { when: |a| is(a, &["spot", "sun"]), ask: &point_from("target", "Specify the point it lights", "at") },
        num("power", "Specify power in watts", 10.0),
    ],
)
.options(&[
    (
        "Elevation",
        Q::Num {
            key: "elevation",
            msg: "Specify elevation of the light",
            def: Def::From(|s, _| Some(base_level(s) + storey(s) - 0.1 * per_metre(s))),
        },
    ),
    ("Temperature", num("temperature", "Specify colour temperature in kelvin (2700 warm, 6500 daylight)", 4000.0)),
    ("beam angLe", num("angle", "Specify angle of the beam in degrees", 60.0)),
    ("Width", dist("width", "Specify width of the panel", 600.0, 24.0)),
])
.preview(build_light);
const CAMERA: Guide = guide(
    "camera",
    &[
        point("from", "Specify where the camera stands"),
        point_from("to", "Specify what it looks at", "from"),
        num("lens", "Specify lens in millimetres (18 wide, 24 rooms, 50 details)", 24.0),
        Q::Text { key: "name", msg: "Enter a name, or press Enter", optional: true },
    ],
)
.options(&[ELEVATION, ("eyeHeight", dist("eyeHeight", "Specify height of the eye above the floor", 1600.0, 63.0))])
.preview(build_camera);
const AIM: Guide = guide(
    "camera.edit",
    &[
        guide::object("handle", "Select a camera or a light"),
        Q::Point { key: "from", msg: "Specify where it stands, or press Enter to leave it there", from: None, optional: true },
        Q::Point { key: "to", msg: "Specify what it points at, or press Enter to keep it", from: Some("from"), optional: true },
    ],
)
.options(&[("Lens", num("lens", "Specify lens in millimetres", 24.0))]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("light", "Light", |s, p| make(s, p, "light", build_light))
            .menu(&["3D", "Lights and Cameras", "Light"])
            .params(with_common!(
                "kind? (point|spot|area|sun), at: [x, y, z?], target?: [x, y, z?], power? (watts; watts per square metre for a sun), temperature? (kelvin) | lightColor? (#rrggbb), width?, depth?, angle? (degrees, of a spot), blend? (0 to 1)"
            ))
            .interactive(|_| guide::run(&LIGHT)),
        CommandSpec::new("camera", "Camera", run_camera)
            .menu(&["3D", "Lights and Cameras", "Camera"])
            .alias(&["cam"])
            .params(with_common!(
                "from: [x, y, z?], to: [x, y, z?], lens? (mm, 24) | fov? (degrees), eyeHeight? (above the level, when from has no z), ortho? (width of a parallel view), exposure?, current? (use it for the picture)"
            ))
            .interactive(|_| guide::run(&CAMERA)),
        CommandSpec::new("camera.edit", "Aim Camera or Light", run_aim)
            .menu(&["3D", "Lights and Cameras", "Aim Camera or Light"])
            .params("{handle, from?: [x, y, z?], to?: [x, y, z?], lens? (mm) | fov? (degrees), ortho?, exposure?, current?}")
            .interactive(|_| guide::run(&AIM)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenses_and_temperatures() {
        assert!((lens_of(2.0 * (18.0f64 / 35.0).atan()) - 35.0).abs() < 1e-9);
        let (w, d) = (warm(2700.0), warm(6500.0));
        assert!(w[0] > w[2] * 2.0 && (d[0] - d[2]).abs() < 0.1, "{w:?} {d:?}");
        assert!(warm(1e9).iter().chain(&warm(0.0)).all(|v| (0.0..=1.0).contains(v)));
    }
}
