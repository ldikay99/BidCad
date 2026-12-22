//! What makes a 3D object valid, and reading one from JSON with every problem reported by the path
//! of the field it is in. All commands, `model3d.add` and `model3d.set` go through here.

use bidcad_doc::{LightKind, MAX_MESH_TRIANGLES, MAX_SHAPE_DEPTH, Material3d, Model3d, Opening3d, Placed3d, Profile3d, RoofKind, Shape3d};
use bidcad_geom::{Line, MAX_COORD, Mat4, PolyVertex, Polyline, Vec2, Vec3, line_line};
use serde_json::{Map, Value, json};

use super::wallpath::WallPath;
use super::xf;

/// Most vertices of one outline or path.
pub const MAX_VERTICES: usize = 10_000;
pub const MAX_HOLES: usize = 1_000;
pub const MAX_OPENINGS: usize = 500;
pub const MAX_STEPS: u32 = 500;
/// Most parts in all the levels of one combined solid.
pub const MAX_OPERANDS: usize = 2_000;
const MAX_SECTIONS: usize = 500;
const MAX_NAME: usize = 255;
const MAX_ENTRIES: usize = 256;
const MAX_INFO: usize = 4096;
/// Outlines up to this many edges are checked for crossing themselves.
const MAX_CROSS_CHECK: usize = 400;

/// One thing wrong with an object: where, and what to do about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// `shape.openings[2].width`; empty when the object as a whole is wrong.
    pub path: String,
    /// A sentence for people.
    pub message: String,
}

impl Problem {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Problem { path: path.into(), message: message.into() }
    }
    fn under(mut self, parent: &str) -> Self {
        let dot = if parent.is_empty() || self.path.is_empty() || self.path.starts_with('[') { "" } else { "." };
        self.path = format!("{parent}{dot}{}", self.path);
        self
    }
    pub fn json(&self) -> Value {
        json!({ "path": self.path, "message": self.message })
    }
}

pub type Check = Result<(), Problem>;

fn fail(path: impl Into<String>, message: impl Into<String>) -> Check {
    Err(Problem::new(path, message))
}

/// A size: positive, and small enough to draw.
fn size(path: &str, what: &str, v: f64) -> Check {
    if v.is_finite() && v > 1e-9 && v <= MAX_COORD { Ok(()) } else { fail(path, format!("The {what} must be a number greater than zero.")) }
}

/// A size that may be zero.
fn size0(path: &str, what: &str, v: f64) -> Check {
    if v.is_finite() && (0.0..=MAX_COORD).contains(&v) { Ok(()) } else { fail(path, format!("The {what} must be zero or a positive number.")) }
}

fn number(path: &str, what: &str, v: f64) -> Check {
    if bidcad_geom::in_range(v) { Ok(()) } else { fail(path, format!("The {what} is not a usable number.")) }
}

fn name(path: &str, what: &str, v: &str) -> Check {
    if v.chars().count() > MAX_NAME {
        return fail(path, format!("The {what} is too long: use at most {MAX_NAME} characters."));
    }
    if v.chars().any(char::is_control) { fail(path, format!("The {what} has characters that cannot be shown.")) } else { Ok(()) }
}

fn outline(path: &str, what: &str, vs: &[PolyVertex]) -> Check {
    if vs.len() > MAX_VERTICES {
        return fail(path, format!("The {what} has too many points: use at most {MAX_VERTICES}."));
    }
    for (i, v) in vs.iter().enumerate() {
        if !(bidcad_geom::in_range(v.p.x) && bidcad_geom::in_range(v.p.y) && v.bulge.is_finite() && v.bulge.abs() < 1e6) {
            return fail(format!("{path}[{i}]"), "This point is not usable: give finite coordinates.");
        }
    }
    let round = vs.iter().any(|v| v.bulge.abs() > 1e-12);
    if vs.len() < if round { 2 } else { 3 } {
        return fail(path, format!("The {what} needs at least three points."));
    }
    let line = Polyline { vertices: vs.to_vec(), closed: true };
    let area = line.area().abs();
    let b = line.bounds();
    if !(area.is_finite() && area > (b.width() + b.height()).powi(2) * 1e-12) {
        return fail(path, format!("The {what} encloses no area: its points are in a line or repeated."));
    }
    if let Some(p) = crossing(vs, round) {
        return fail(path, format!("The {what} crosses itself near {:.3}, {:.3}: move a point so that its sides only meet at their ends.", p.x, p.y));
    }
    Ok(())
}

/// Where a straight-sided outline crosses itself.
fn crossing(vs: &[PolyVertex], round: bool) -> Option<Vec2> {
    let n = vs.len();
    if round || !(4..=MAX_CROSS_CHECK).contains(&n) {
        return None;
    }
    let side = |i: usize| Some(Line::new(vs.get(i)?.p, vs.get((i + 1) % n)?.p));
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b) = (side(i)?, side(j)?);
            // Touching at a shared corner (a hole reached by a slit) is fine; crossing is not.
            if let Some(p) = line_line(&a, &b) {
                let tol = (a.len() + b.len()) * 1e-9;
                if ![a.a, a.b, b.a, b.b].iter().any(|q| q.near(p, tol)) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn profile(path: &str, p: &Profile3d) -> Check {
    outline(&format!("{path}.outer"), "outline", &p.outer)?;
    if p.holes.len() > MAX_HOLES {
        return fail(format!("{path}.holes"), format!("Too many holes: use at most {MAX_HOLES}."));
    }
    p.holes.iter().enumerate().try_for_each(|(i, h)| outline(&format!("{path}.holes[{i}]"), "hole", h))
}

fn path3(path: &str, what: &str, pts: &[Vec3]) -> Check {
    if pts.len() > MAX_VERTICES {
        return fail(path, format!("The {what} has too many points: use at most {MAX_VERTICES}."));
    }
    for (i, p) in pts.iter().enumerate() {
        if ![p.x, p.y, p.z].iter().all(|v| bidcad_geom::in_range(*v)) {
            return fail(format!("{path}[{i}]"), "This point is not usable: give finite coordinates.");
        }
    }
    let moves = pts.windows(2).any(|w| matches!(w, [a, b] if (*b - *a).len() > 1e-9));
    if moves { Ok(()) } else { fail(path, format!("The {what} needs at least two different points.")) }
}

fn placement(path: &str, m: &Mat4) -> Check {
    if !xf::is_finite(m) || m.m.get(3) != Some(&[0.0, 0.0, 0.0, 1.0]) {
        return fail(path, "The placement must be a matrix of finite numbers whose last row is 0, 0, 0, 1.");
    }
    let d = xf::det(m).abs();
    if !(d.is_finite() && d > 1e-18) { fail(path, "The placement flattens the object: its scale must not be zero in any direction.") } else { Ok(()) }
}

/// The opening as people call it.
pub fn opening_name(o: &Opening3d) -> &'static str {
    use bidcad_doc::OpeningKind as K;
    match o.kind {
        K::Hole => "opening",
        K::Door | K::DoubleDoor | K::SlidingDoor | K::GlassSlider | K::GarageDoor => "door",
        K::Window | K::SlidingWindow | K::AwningWindow | K::FixedWindow => "window",
    }
}

/// Openings lie inside their wall, on one straight or curved stretch, and do not overlap.
fn openings(path: &str, w: &WallPath, height: f64, list: &[Opening3d]) -> Check {
    if list.len() > MAX_OPENINGS {
        return fail(path, format!("Too many openings in one wall: use at most {MAX_OPENINGS}."));
    }
    let tol = height.abs() * 1e-9 + 1e-9;
    for (i, o) in list.iter().enumerate() {
        let at = |f: &str| format!("{path}[{i}].{f}");
        let what = opening_name(o);
        size(&at("width"), &format!("width of the {what}"), o.width)?;
        size(&at("height"), &format!("height of the {what}"), o.height)?;
        size0(&at("sill"), &format!("sill height of the {what}"), o.sill)?;
        name(&at("mark"), "mark", &o.mark)?;
        if !o.offset.is_finite() || o.offset < -tol || o.offset + o.width > w.length + tol {
            return fail(
                at("offset"),
                format!("The {what} does not fit in the wall: it must start and end within the {:.4} of its length.", w.length),
            );
        }
        if w.segment_of(o).is_none() {
            return fail(at("offset"), format!("The {what} runs across a corner of the wall: move it so that it lies on one side of the corner."));
        }
        if o.sill + o.height > height + tol {
            return fail(at("height"), format!("The {what} is taller than the wall: its sill plus its height must be at most {height:.4}."));
        }
        if !(o.open.is_finite() && (0.0..=1.0).contains(&o.open)) {
            return fail(at("open"), "How open it is goes from 0 (closed) to 1 (fully open).");
        }
        if o.panels > 100 {
            return fail(at("panels"), "Use at most 100 panels.");
        }
    }
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|a, b| {
        let of = |i: &usize| list.get(*i).map_or(0.0, |o| o.offset);
        of(a).total_cmp(&of(b))
    });
    for (k, i) in order.iter().enumerate() {
        for j in order.iter().skip(k + 1) {
            let (Some(a), Some(b)) = (list.get(*i), list.get(*j)) else { continue };
            if b.offset >= a.offset + a.width - tol {
                break;
            }
            if a.sill < b.sill + b.height - tol && b.sill < a.sill + a.height - tol {
                let (later, first) = (i.max(j), i.min(j));
                return fail(
                    format!("{path}[{later}].offset"),
                    format!(
                        "The {} overlaps the {} at {:.4} along the wall: move it or make it narrower.",
                        list.get(*later).map_or("opening", opening_name),
                        list.get(*first).map_or("opening", opening_name),
                        list.get(*first).map_or(0.0, |o| o.offset)
                    ),
                );
            }
        }
    }
    Ok(())
}

/// A definition; the path of a problem starts inside the shape.
pub fn shape(s: &Shape3d) -> Check {
    let mut parts = 0;
    shape_at(s, 0, &mut parts)
}

fn shape_at(s: &Shape3d, depth: usize, parts: &mut usize) -> Check {
    if depth > MAX_SHAPE_DEPTH {
        return fail("", format!("Combined solids can be nested at most {MAX_SHAPE_DEPTH} deep."));
    }
    *parts += 1;
    if *parts > MAX_OPERANDS {
        return fail("", format!("A combined solid can have at most {MAX_OPERANDS} parts."));
    }
    let all = |v: &Vec3| size("size.x", "length", v.x).and(size("size.y", "width", v.y)).and(size("size.z", "height", v.z));
    let slope = |path: &str, what: &str, a: f64, least: f64| {
        if a.is_finite() && (least..=89f64.to_radians()).contains(&a) {
            Ok(())
        } else {
            fail(path, format!("The {what} must be less than 89 degrees."))
        }
    };
    match s {
        Shape3d::Box { size } | Shape3d::Wedge { size } => all(size),
        Shape3d::Cylinder { radius, top_radius, height } | Shape3d::Pyramid { radius, top_radius, height, .. } => {
            size0("radius", "radius", *radius)?;
            size0("topRadius", "top radius", *top_radius)?;
            if radius.max(*top_radius) <= 1e-9 {
                return fail("radius", "The radius must be a number greater than zero.");
            }
            size("height", "height", *height)?;
            match s {
                Shape3d::Pyramid { sides, .. } if !(3..=1024).contains(sides) => fail("sides", "Use from 3 to 1024 sides."),
                _ => Ok(()),
            }
        }
        Shape3d::Sphere { radius } => size("radius", "radius", *radius),
        Shape3d::Torus { radius, tube } => {
            size("radius", "radius", *radius)?;
            size("tube", "tube radius", *tube)?;
            if tube > radius { fail("tube", "The tube must not be thicker than the ring: make its radius smaller.") } else { Ok(()) }
        }
        Shape3d::Extrude { profile: p, height, taper } => {
            profile("profile", p)?;
            number("height", "height", *height)?;
            if height.abs() <= 1e-9 {
                return fail("height", "The height must not be zero.");
            }
            slope("taper", "taper angle", *taper, -89f64.to_radians())
        }
        Shape3d::Revolve { profile: p, angle } => {
            profile("profile", p)?;
            let reach = Polyline { vertices: p.outer.clone(), closed: true }.bounds();
            if reach.min.x < -1e-9 * (1.0 + reach.width()) {
                return fail("profile.outer", "The outline crosses the axis it turns around: keep it all on one side.");
            }
            let full = bidcad_geom::TAU + 1e-9;
            if angle.is_finite() && angle.abs() > 1e-9 && angle.abs() <= full {
                Ok(())
            } else {
                fail("angle", "The angle must be from 0 to 360 degrees.")
            }
        }
        Shape3d::Sweep { profile: p, path, corner, .. } => {
            profile("profile", p)?;
            path3("path", "path", path)?;
            size0("corner", "corner radius", *corner)
        }
        Shape3d::Loft { sections, .. } => {
            if !(2..=MAX_SECTIONS).contains(&sections.len()) {
                return fail("sections", format!("Give from 2 to {MAX_SECTIONS} outlines to join."));
            }
            sections.iter().enumerate().try_for_each(|(i, c)| {
                outline(&format!("sections[{i}].outline"), "outline", &c.outline)?;
                placement(&format!("sections[{i}].placement"), &c.placement)
            })
        }
        Shape3d::Mesh { mesh } => {
            let n = mesh.points.len();
            if mesh.triangles.is_empty() || mesh.triangles.len() > MAX_MESH_TRIANGLES {
                return fail("mesh.triangles", format!("A mesh needs from 1 to {MAX_MESH_TRIANGLES} triangles."));
            }
            if let Some(i) = mesh.triangles.iter().position(|t| t.iter().any(|i| usize::try_from(*i).map_or(true, |i| i >= n))) {
                return fail(format!("mesh.triangles[{i}]"), format!("This triangle names a point that does not exist: the mesh has {n} points."));
            }
            if (!mesh.normals.is_empty() && mesh.normals.len() != n) || (!mesh.uvs.is_empty() && mesh.uvs.len() != n) {
                return fail("mesh", "Normals and texture coordinates must be left out, or be one for each point.");
            }
            let fine = mesh.points.iter().chain(&mesh.normals).flatten().chain(mesh.uvs.iter().flatten()).all(|v| v.is_finite());
            if fine { Ok(()) } else { fail("mesh.points", "The mesh has coordinates that are not finite numbers.") }
        }
        Shape3d::Boolean { base, tools, .. } => {
            if tools.is_empty() {
                return fail("tools", "Give at least one object to combine with.");
            }
            operand(base, depth, parts).map_err(|p| p.under("base"))?;
            tools.iter().enumerate().try_for_each(|(i, t)| operand(t, depth, parts).map_err(|p| p.under(&format!("tools[{i}]"))))
        }
        Shape3d::Wall { path, closed, thickness, height, openings: list, .. } => {
            if path.len() > MAX_VERTICES {
                return fail("path", format!("The wall has too many points: use at most {MAX_VERTICES}."));
            }
            if let Some(i) = path.iter().position(|v| {
                let ok = bidcad_geom::in_range(v.p.x) && bidcad_geom::in_range(v.p.y) && v.bulge.is_finite() && v.bulge.abs() < 1e6;
                !ok
            }) {
                return fail(format!("path[{i}]"), "This point is not usable: give finite coordinates.");
            }
            let w = WallPath::new(path, *closed);
            if path.len() < 2 || w.length <= 1e-9 {
                return fail("path", "The wall needs at least two different points.");
            }
            if *closed && path.len() < 3 && path.iter().all(|v| v.bulge == 0.0) {
                return fail("path", "A closed wall needs at least three points.");
            }
            size("thickness", "thickness of the wall", *thickness)?;
            size("height", "height of the wall", *height)?;
            openings("openings", &w, *height, list)
        }
        Shape3d::Slab { profile: p, thickness } => {
            profile("profile", p)?;
            size("thickness", "thickness", *thickness)
        }
        Shape3d::Roof { outline: o, kind, angle, overhang, thickness, ridge } => {
            outline("outline", "outline of the roof", o)?;
            size0("overhang", "overhang", *overhang)?;
            size("thickness", "thickness of the roof", *thickness)?;
            number("ridge", "ridge direction", *ridge)?;
            slope("angle", "slope of the roof", *angle, 0.0)?;
            if *kind != RoofKind::Flat && *angle < 1e-6 {
                return fail("angle", "A sloping roof needs a slope: give an angle greater than zero, or make it flat.");
            }
            Ok(())
        }
        Shape3d::Stair { width, height, run, steps, .. } => {
            size("width", "width of the stair", *width)?;
            size("height", "height of the stair", *height)?;
            size("run", "length of the stair", *run)?;
            if (2..=MAX_STEPS).contains(steps) { Ok(()) } else { fail("steps", format!("Use from 2 to {MAX_STEPS} steps.")) }
        }
        Shape3d::Railing { path, height, .. } => {
            path3("path", "path of the railing", path)?;
            size("height", "height of the railing", *height)
        }
        Shape3d::Run { path, size: s, corner } => {
            path3("path", "path", path)?;
            size("size.x", "size", s.x)?;
            size0("size.y", "height", s.y)?;
            size0("corner", "corner radius", *corner)
        }
        Shape3d::Component { id, params } => {
            if id.trim().is_empty() {
                return fail("id", "Give the id of a component (model3d.components lists them).");
            }
            name("id", "id", id)?;
            if params.len() > MAX_ENTRIES {
                return fail("params", format!("Use at most {MAX_ENTRIES} parameters."));
            }
            for (k, v) in params {
                number(&format!("params.{k}"), "parameter", *v)?;
                if super::catalogue::SIDES.contains(&k.as_str()) {
                    size(&format!("params.{k}"), "size of the component", *v)?;
                }
            }
            if super::catalogue::component(id).is_some() {
                return Ok(());
            }
            let near = super::catalogue::similar(id);
            let hint = if near.is_empty() { "model3d.components lists the ones there are".into() } else { format!("perhaps {}", near.join(", ")) };
            fail("id", format!("There is no component `{id}` in the library: {hint}."))
        }
        Shape3d::Light { kind, power, color, size: s, angle, blend } => {
            size0("power", "power", *power)?;
            if !color.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)) {
                return fail("color", "Each part of the colour goes from 0 to 1.");
            }
            size0("size.x", "size", s.x)?;
            size0("size.y", "size", s.y)?;
            if *kind == LightKind::Area && s.x <= 0.0 {
                return fail("size", "A light panel needs a size.");
            }
            if !(angle.is_finite() && (0.0..=std::f64::consts::PI).contains(angle)) || (*kind == LightKind::Spot && *angle < 1e-3) {
                return fail("angle", "The angle of the beam must be from 1 to 180 degrees.");
            }
            if blend.is_finite() && (0.0..=1.0).contains(blend) { Ok(()) } else { fail("blend", "The soft edge goes from 0 to 1.") }
        }
        Shape3d::Camera { fov, ortho, exposure } => {
            size0("ortho", "width of the view", *ortho)?;
            size0("exposure", "exposure", *exposure)?;
            let widest = 175f64.to_radians();
            if *ortho > 0.0 || (fov.is_finite() && (1e-3..=widest).contains(fov)) {
                Ok(())
            } else {
                fail("fov", "The angle of view must be from 1 to 175 degrees.")
            }
        }
    }
}

fn operand(p: &Placed3d, depth: usize, parts: &mut usize) -> Check {
    if matches!(p.shape, Shape3d::Light { .. } | Shape3d::Camera { .. }) {
        return fail("shape", "Lights and cameras cannot be combined with solids.");
    }
    placement("placement", &p.placement)?;
    shape_at(&p.shape, depth + 1, parts).map_err(|e| e.under("shape"))
}

/// A whole object.
pub fn model(m: &Model3d) -> Check {
    name("name", "name", &m.name)?;
    name("material", "material name", &m.material)?;
    if m.parts.len() > MAX_ENTRIES {
        return fail("parts", format!("Use at most {MAX_ENTRIES} parts."));
    }
    m.parts.iter().try_for_each(|(k, v)| name(&format!("parts.{k}"), "part name", k).and(name(&format!("parts.{k}"), "material name", v)))?;
    if m.info.len() > MAX_ENTRIES || m.info.iter().any(|(k, v)| k.len() > MAX_NAME || v.len() > MAX_INFO) {
        return fail("info", format!("Use at most {MAX_ENTRIES} entries of at most {MAX_INFO} characters."));
    }
    placement("placement", &m.placement)?;
    shape(&m.shape).map_err(|p| p.under("shape"))
}

/// A material with every number in range.
pub fn material(m: &Material3d) -> Check {
    if m.name.trim().is_empty() {
        return fail("name", "Give the material a name.");
    }
    name("name", "name", &m.name)?;
    let unit = |path: &str, v: f32| if v.is_finite() && (0.0..=1.0).contains(&v) { Ok(()) } else { fail(path, "Use a number from 0 to 1.") };
    for (path, c) in [("color", &m.color), ("color2", &m.color2), ("emission", &m.emission)] {
        c.iter().try_for_each(|v| unit(path, *v))?;
    }
    for (path, v) in
        [("roughness", m.roughness), ("metallic", m.metallic), ("opacity", m.opacity), ("transmission", m.transmission), ("clearcoat", m.clearcoat)]
    {
        unit(path, v)?;
    }
    let range = |path: &str, v: f32, lo: f32, hi: f32| {
        if v.is_finite() && (lo..=hi).contains(&v) { Ok(()) } else { fail(path, format!("Use a number from {lo} to {hi}.")) }
    };
    range("ior", m.ior, 1.0, 4.0)?;
    range("emissionStrength", m.emission_strength, 0.0, 1e6)?;
    range("bump", m.bump, -10.0, 10.0)?;
    m.pattern_size.iter().try_for_each(|v| range("patternSize", *v, 1e-4, 1e4))
}

// ---------- reading JSON ----------

/// Every kind of shape, by the name it has in JSON.
pub const TYPES: [&str; 21] = [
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_reads_and_no_kind_is_missing() {
        for t in TYPES {
            let v = example(t).unwrap();
            let s: Shape3d = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{t}: {e}"));
            // The example has every field of the kind.
            let full = serde_json::to_value(&s).unwrap();
            for k in full.as_object().unwrap().keys() {
                assert!(v.get(k).is_some(), "{t}.{k} is not in the example");
            }
        }
    }

    #[test]
    fn short_forms_read() {
        let m = read(
            &json!({"name": "W", "category": "wall", "shape": {"type": "wall", "path": [[0, 0], [5, 0], [5, 4, 0.2]], "thickness": 0.2, "height": 3,
            "openings": [{"kind": "door", "offset": 1, "width": 0.9, "height": 2.1}]}}),
            &[],
        );
        assert!(m.is_ok(), "{m:?}");
        let b = read(
            &json!({"shape": {"type": "boolean", "op": "subtract", "base": {"type": "box", "size": [2, 2, 2]},
            "tools": [{"shape": {"type": "cylinder", "radius": 0.5, "height": 3}}]}}),
            &[],
        );
        assert!(b.is_ok(), "{b:?}");
        assert!(read(&json!({"shape": {"type": "extrude", "profile": [[0, 0], [1, 0], [1, 1]], "height": 2}}), &[]).is_ok());
        assert!(read(&json!({"shape": {"type": "run", "path": [[0, 0, 3], [1, 0, 3]], "size": 0.1}}), &[]).is_ok());
    }

    fn problem(v: Value) -> (String, String) {
        let p = read(&v, &[]).unwrap_err().remove(0);
        (p.path, p.message)
    }

    #[test]
    fn problems_name_the_field() {
        for (v, path, says) in [
            (json!({}), "shape", "required"),
            (json!({"shape": {"type": "cube"}}), "shape.type", "one of"),
            (json!({"shape": {"type": "box", "size": [1, "x", 1]}}), "shape.size", "number"),
            (json!({"shape": {"type": "box"}}), "shape.size", "required"),
            (json!({"shape": {"type": "box", "size": [1, 1, 1], "heigth": 2}}), "shape.heigth", "no field"),
            (json!({"shape": {"type": "box", "size": [1, 0, 1]}}), "shape.size.y", "greater than zero"),
            (json!({"colour": 1, "shape": {"type": "sphere", "radius": 1}}), "colour", "no field"),
            (json!({"category": "boat", "shape": {"type": "sphere", "radius": 1}}), "category", "no"),
            (
                json!({"shape": {"type": "wall", "path": [[0, 0], [5, 0]], "thickness": 0.2, "height": 3, "openings": [{"width": 1, "height": 1}, {"width": "x"}]}}),
                "shape.openings[1]",
                "number",
            ),
            (json!({"shape": {"type": "wall", "path": [[0, 0], [5]], "thickness": 0.2, "height": 3}}), "shape.path[1]", "point"),
            (
                json!({"shape": {"type": "boolean", "base": {"type": "box", "size": [1, 1, 1]}, "tools": [{"type": "sphere", "radius": -1}]}}),
                "shape.tools[0].shape.radius",
                "greater than zero",
            ),
            (
                json!({"shape": {"type": "slab", "profile": [[0, 0], [4, 4], [4, 0], [0, 2]], "thickness": 1}}),
                "shape.profile.outer",
                "crosses itself",
            ),
        ] {
            let (p, m) = problem(v.clone());
            assert_eq!(p, path, "{v}: {m}");
            assert!(m.contains(says), "{v}: {m}");
            assert!(crate::is_sentence(&m) || m.starts_with('`'), "{m}");
        }
    }

    #[test]
    fn openings_stay_in_their_wall_and_apart() {
        let wall = |o: Value| {
            read(&json!({"shape": {"type": "wall", "path": [[0, 0], [5, 0], [5, 5]], "thickness": 0.2, "height": 3, "openings": o}}), &[])
                .map_err(|p| p[0].clone())
        };
        let door = |x: f64| json!({"kind": "door", "offset": x, "width": 1, "height": 2});
        assert!(wall(json!([door(0.0), door(1.0), door(5.0)])).is_ok());
        assert!(wall(json!([door(-1.0)])).unwrap_err().message.contains("does not fit"));
        assert!(wall(json!([door(9.5)])).unwrap_err().message.contains("does not fit"));
        assert!(wall(json!([door(4.5)])).unwrap_err().message.contains("corner"));
        let e = wall(json!([door(2.0), door(1.5)])).unwrap_err();
        assert!(e.message.contains("overlaps") && e.path == "shape.openings[1].offset", "{e:?}");
        // A window above a door is fine.
        assert!(wall(json!([door(1.0), {"kind": "fixedWindow", "offset": 1, "width": 1, "height": 0.5, "sill": 2.2}])).is_ok());
        assert!(wall(json!([{"offset": 1, "width": 1, "height": 3.5}])).unwrap_err().message.contains("taller"));
    }

    #[test]
    fn nesting_and_counts_are_capped() {
        let mut s = Shape3d::Sphere { radius: 1.0 };
        for _ in 0..MAX_SHAPE_DEPTH + 2 {
            s = Shape3d::Boolean {
                op: Default::default(),
                base: Box::new(Placed3d { shape: s, placement: Mat4::IDENTITY }),
                tools: vec![Placed3d { shape: Shape3d::Sphere { radius: 1.0 }, placement: Mat4::IDENTITY }],
            };
        }
        assert!(shape(&s).unwrap_err().message.contains("nested"));
        let mut deep = json!({"type": "sphere", "radius": 1});
        for _ in 0..200 {
            deep = json!({"type": "boolean", "base": deep, "tools": [{"type": "sphere", "radius": 1}]});
        }
        assert!(read(&json!({ "shape": deep }), &[]).is_err());
    }
}
