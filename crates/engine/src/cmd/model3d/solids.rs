//! Basic solids by their sizes.

use bidcad_doc::{Category3d, Model3d, Shape3d, TextAlign3d};
use bidcad_geom::Vec3;
use serde_json::Value;

use super::guide::{self, COMMON, ELEVATION, Guide, MATERIAL, Q, ROTATION, dist, dist_from, guide, num, point};
use super::{angle_opt, count_opt, elevation, flag, make, num_opt, per_metre, pt3, pt3_opt, radius, size_opt, standing, with_common, xf};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

fn solid(name: &str, shape: Shape3d) -> Model3d {
    Model3d::new(name, Category3d::Generic, shape)
}

/// `length`, `width`, `height` (or `size: [l, w, h]`, or the opposite corner `to`) and where the
/// low corner goes.
fn boxed(cmd: &'static str, s: &Session, p: &Value) -> Result<(Vec3, Vec3)> {
    let z = elevation(cmd, s, p)?;
    let at = pt3(cmd, p, "at", z)?;
    let given = pt3_opt(cmd, p, "size", 0.0)?;
    let side = |key: &str, i: usize| -> Result<Option<f64>> {
        let from_size = given.map(|g| [g.x, g.y, g.z]).and_then(|g| g.get(i).copied());
        Ok(num_opt(cmd, p, key)?.or(from_size))
    };
    let to = pt3_opt(cmd, p, "to", at.z)?;
    let need =
        |v: Option<f64>, what: &str| v.filter(|v| v.abs() > 1e-9).ok_or_else(|| bad(cmd, format!("`{what}` (a number, not zero) is required")));
    let tall = to.map(|t| t.z - at.z).filter(|h| h.abs() > 1e-9);
    let (l, w) = match to {
        Some(t) => (Some(t.x - at.x), Some(t.y - at.y)),
        None => (side("length", 0)?, side("width", 1)?),
    };
    let size = Vec3::new(need(l, "length")?, need(w, "width")?, need(side("height", 2)?.or(tall), "height")?);
    // Sizes may run either way from the corner.
    let low = |a: f64, d: f64| if d < 0.0 { a + d } else { a };
    let corner = Vec3::new(low(at.x, size.x), low(at.y, size.y), low(at.z, size.z));
    Ok((corner, Vec3::new(size.x.abs(), size.y.abs(), size.z.abs())))
}

fn build_box(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let (at, size) = boxed("box", s, p)?;
    Ok(vec![standing("box", p, at, solid("Box", Shape3d::Box { size }))?])
}

fn build_wedge(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let (at, size) = boxed("wedge", s, p)?;
    Ok(vec![standing("wedge", p, at, solid("Wedge", Shape3d::Wedge { size }))?])
}

/// A solid of revolution standing on `at`, or along the axis to `to`.
fn on_axis(cmd: &str, s: &Session, p: &Value, name: &str, shape: impl Fn(f64) -> Shape3d) -> Result<Vec<Model3d>> {
    let at = pt3(cmd, p, "at", elevation(cmd, s, p)?)?;
    let to = pt3_opt(cmd, p, "axisTo", at.z)?;
    if let Some(to) = to {
        let axis = to - at;
        if axis.len() <= 1e-9 {
            return Err(bad(cmd, "`axisTo` must be away from `at`"));
        }
        let mut m = solid(name, shape(axis.len()));
        m.placement = xf::facing(axis, at);
        return Ok(vec![m]);
    }
    let h = num_opt(cmd, p, "height")?.filter(|h| h.abs() > 1e-9).ok_or_else(|| bad(cmd, "`height` (a number, not zero) is required"))?;
    let mut m = solid(name, shape(h.abs()));
    if h < 0.0 {
        // Downwards from the point.
        m.placement = xf::frame(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 0.0, -1.0), Vec3::ZERO);
    }
    Ok(vec![standing(cmd, p, at, m)?])
}

fn need_radius(cmd: &str, p: &Value) -> Result<f64> {
    radius(cmd, p)?.ok_or_else(|| bad(cmd, "`radius` (or `diameter`) is required"))
}

/// A radius that may be zero (the tip of a cone).
fn top(cmd: &str, p: &Value) -> Result<Option<f64>> {
    match num_opt(cmd, p, "topRadius")? {
        Some(v) if v < 0.0 => Err(bad(cmd, "`topRadius` must be zero or a positive number")),
        v => Ok(v),
    }
}

fn build_cylinder(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let r = need_radius("cylinder", p)?;
    let t = top("cylinder", p)?.unwrap_or(r);
    on_axis("cylinder", s, p, "Cylinder", |height| Shape3d::Cylinder { radius: r, top_radius: t, height })
}

fn build_cone(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let r = need_radius("cone", p)?;
    let t = top("cone", p)?.unwrap_or(0.0);
    on_axis("cone", s, p, "Cone", |height| Shape3d::Cylinder { radius: r, top_radius: t, height })
}

fn build_pyramid(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let n = count_opt("pyramid", p, "sides", 1024)?.unwrap_or(4);
    if n < 3 {
        return Err(crate::cmd::bad("pyramid", "`sides` must be 3 or more"));
    }
    let sides = u32::try_from(n).unwrap_or(4);
    // The radius goes to the corners; `inscribed: false` gives it to the middle of the sides.
    let widen = if super::flag("pyramid", p, "inscribed", true)? { 1.0 } else { 1.0 / (std::f64::consts::PI / f64::from(sides)).cos() };
    let r = need_radius("pyramid", p)? * widen;
    let t = top("pyramid", p)?.unwrap_or(0.0) * widen;
    let mut v = on_axis("pyramid", s, p, "Pyramid", |height| Shape3d::Pyramid { sides, radius: r, top_radius: t, height })?;
    if super::num_opt("pyramid", p, "rotation")?.is_none() && p.get("axisTo").is_none() {
        // With one side along X, as a square base is drawn.
        let turn = xf::rotate_about(Vec3::ZERO, Vec3::Z, std::f64::consts::PI / f64::from(sides));
        v.iter_mut().for_each(|m| m.placement = m.placement.mul(&turn));
    }
    Ok(v)
}

fn build_sphere(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let at = pt3("sphere", p, "at", elevation("sphere", s, p)?)?;
    Ok(vec![standing("sphere", p, at, solid("Sphere", Shape3d::Sphere { radius: need_radius("sphere", p)? }))?])
}

fn build_torus(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let at = pt3("torus", p, "at", elevation("torus", s, p)?)?;
    let radius = need_radius("torus", p)?;
    let tube = size_opt("torus", p, "tube")?.unwrap_or(radius / 4.0);
    Ok(vec![standing("torus", p, at, solid("Torus", Shape3d::Torus { radius, tube }))?])
}

pub const ALIGNS: &[&str] = &["center", "left", "right"];

/// Letters in space. They read along `rotation`, as a text of the plan does; in their own
/// coordinates they are read from +Y.
pub fn build_text(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "text3d";
    let text = str_param(p, "text").filter(|t| !t.trim().is_empty()).ok_or_else(|| bad(cmd, "`text` (what it says) is required"))?;
    let at = pt3(cmd, p, "at", elevation(cmd, s, p)?)?;
    let height = size_opt(cmd, p, "height")?.unwrap_or(0.3 * per_metre(s));
    let align = match str_param(p, "align").map(str::to_ascii_lowercase).as_deref() {
        None | Some("center") => TextAlign3d::Center,
        Some("left") => TextAlign3d::Left,
        Some("right") => TextAlign3d::Right,
        Some(_) => return Err(bad(cmd, format!("`align` must be one of: {}", ALIGNS.join(", ")))),
    };
    let shape = Shape3d::Text {
        text: text.trim().into(),
        font: str_param(p, "font").unwrap_or_default().trim().into(),
        bold: flag(cmd, p, "bold", false)?,
        italic: flag(cmd, p, "italic", false)?,
        height,
        depth: size_opt(cmd, p, "depth")?.unwrap_or(height / 5.0),
        spacing: num_opt(cmd, p, "spacing")?.unwrap_or(1.0),
        align,
        radius: num_opt(cmd, p, "radius")?.unwrap_or(0.0),
    };
    // Whether it fits its circle and has letters at all, only the font can say.
    super::check::shape(&shape).map_err(|e| bad(cmd, e.message))?;
    bidcad_scene::letter_plan(&shape, 1.0 / per_metre(s)).map_err(|e| refused(cmd, e))?;
    let mut m = solid("Text", shape);
    m.placement = super::upright_at(at, std::f64::consts::PI + angle_opt(cmd, p, "rotation")?.unwrap_or(0.0));
    Ok(vec![m])
}

const CORNER: Q = Q::Corner { key: "to", msg: "Specify opposite corner", from: "at" };
const HEIGHT: Q = dist_from("height", "Specify height", "at", 1000.0, 36.0);
const BOX: Guide = guide("box", &[point("at", "Specify first corner of the box"), CORNER, HEIGHT]).options(COMMON).preview(build_box);
const WEDGE: Guide = guide("wedge", &[point("at", "Specify first corner of the wedge"), CORNER, HEIGHT]).options(COMMON).preview(build_wedge);
const RADIUS: Q = dist_from("radius", "Specify radius of the base", "at", 500.0, 18.0);
const TOP: (&str, Q) = ("TOpradius", num("topRadius", "Specify radius of the top", 0.0));
const CYLINDER: Guide = guide("cylinder", &[point("at", "Specify centre of the base"), RADIUS, HEIGHT]).options(COMMON).preview(build_cylinder);
const CONE: Guide =
    guide("cone", &[point("at", "Specify centre of the base"), RADIUS, HEIGHT]).options(&[ELEVATION, ROTATION, MATERIAL, TOP]).preview(build_cone);
const PYRAMID: Guide = guide("pyramid", &[num("sides", "Enter number of sides", 4.0), point("at", "Specify centre of the base"), RADIUS, HEIGHT])
    .options(&[ELEVATION, ROTATION, MATERIAL, TOP])
    .preview(build_pyramid);
const SPHERE: Guide = guide("sphere", &[point("at", "Specify centre of the sphere"), dist_from("radius", "Specify radius", "at", 500.0, 18.0)])
    .options(COMMON)
    .preview(build_sphere);
const TORUS: Guide = guide(
    "torus",
    &[
        point("at", "Specify centre of the ring"),
        dist_from("radius", "Specify radius of the ring", "at", 500.0, 18.0),
        dist("tube", "Specify radius of the tube", 100.0, 4.0),
    ],
)
.options(COMMON)
.preview(build_torus);

const FONT: (&str, Q) = ("Font", Q::Text { key: "font", msg: "Enter font name", optional: true });
const SPACING: (&str, Q) = ("Spacing", num("spacing", "Enter spacing of the letters (1 is the usual one)", 1.0));
const CURVE: (&str, Q) = ("Curve", num("radius", "Enter radius of the front they follow (0 for a straight one)", 0.0));
const ALIGN: (&str, Q) = (
    "Align",
    Q::Choice {
        key: "align",
        msg: "Which part of the text goes to the point?",
        options: &[("Center", "center"), ("Left", "left"), ("Right", "right")],
    },
);
const TEXT: Guide = guide(
    "text3d",
    &[
        Q::Text { key: "text", msg: "Enter text", optional: false },
        dist("height", "Specify height of a capital letter", 300.0, 12.0),
        dist("depth", "Specify depth of the letters", 60.0, 2.5),
        point("at", "Specify the foot of the text"),
    ],
)
.options(&[FONT, SPACING, ALIGN, CURVE, ELEVATION, ROTATION, MATERIAL])
.preview(build_text);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("box", "Box", |s, p| make(s, p, "box", build_box))
            .interactive(|_| guide::run(&BOX))
            .menu(&["3D", "Solids", "Box"])
            .params(with_common!("at: [x, y, z?], to: [x, y, z?] | length, width | size: [l, w, h], height")),
        CommandSpec::new("wedge", "Wedge", |s, p| make(s, p, "wedge", build_wedge))
            .interactive(|_| guide::run(&WEDGE))
            .menu(&["3D", "Solids", "Wedge"])
            .alias(&["we"])
            .params(with_common!("at: [x, y, z?], to: [x, y, z?] | length, width | size: [l, w, h], height")),
        CommandSpec::new("cylinder", "Cylinder", |s, p| make(s, p, "cylinder", build_cylinder))
            .interactive(|_| guide::run(&CYLINDER))
            .menu(&["3D", "Solids", "Cylinder"])
            .alias(&["cyl"])
            .params(with_common!("at: [x, y, z?], radius | diameter, height | axisTo: [x, y, z], topRadius?")),
        CommandSpec::new("cone", "Cone", |s, p| make(s, p, "cone", build_cone))
            .interactive(|_| guide::run(&CONE))
            .menu(&["3D", "Solids", "Cone"])
            .params(with_common!("at: [x, y, z?], radius | diameter, height | axisTo: [x, y, z], topRadius? (0)")),
        CommandSpec::new("pyramid", "Pyramid", |s, p| make(s, p, "pyramid", build_pyramid))
            .interactive(|_| guide::run(&PYRAMID))
            .menu(&["3D", "Solids", "Pyramid"])
            .alias(&["pyr"])
            .params(with_common!("at: [x, y, z?], sides? (4), radius | diameter, inscribed? (true), height | axisTo: [x, y, z], topRadius? (0)")),
        CommandSpec::new("sphere", "Sphere", |s, p| make(s, p, "sphere", build_sphere))
            .interactive(|_| guide::run(&SPHERE))
            .menu(&["3D", "Solids", "Sphere"])
            .params(with_common!("at: [x, y, z?] (the centre), radius | diameter")),
        CommandSpec::new("torus", "Torus", |s, p| make(s, p, "torus", build_torus))
            .interactive(|_| guide::run(&TORUS))
            .menu(&["3D", "Solids", "Torus"])
            .alias(&["tor"])
            .params(with_common!("at: [x, y, z?] (the centre), radius | diameter (of the ring), tube? (its radius)")),
        CommandSpec::new("text3d", "3D Text", |s, p| make(s, p, "text3d", build_text))
            .interactive(|_| guide::run(&TEXT))
            .menu(&["3D", "Solids", "3D Text"])
            .params(with_common!(
                "text, at: [x, y, z?] (the foot of its last line), height? (of a capital letter), depth?, font?, bold?, italic?, spacing? (1), align?: center|left|right, radius? (of a round front: above zero in front of it, below zero inside)"
            )),
    ]
}
