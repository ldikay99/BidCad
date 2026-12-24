//! What makes a 3D object valid, and reading one from JSON with every problem reported by the path
//! of the field it is in. All commands, `model3d.add` and `model3d.set` go through here.

use crate::order::Arrange as _;
use bidcad_doc::{
    LightKind, MAX_MESH_TRIANGLES, MAX_SHAPE_DEPTH, MAX_TEXT3D, MAX_TOUR_STOPS, MAX_TOUR_TRACKS, MAX_TRACK_KEYS, Material3d, Model3d, Opening3d,
    Placed3d, Profile3d, RoofKind, Shape3d, TourStop3d, Track3d,
};
use bidcad_geom::{Line, MAX_COORD, Mat4, PolyVertex, Polyline, Vec2, Vec3, line_line};
use serde_json::{Value, json};

use super::fronts::MAX_TIERS;
use super::wallpath::WallPath;
use super::xf;
pub use read::{normalize_shape, read};

mod read;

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
        K::Gate => "gate",
        k if k.is_window() => "window",
        _ => "door",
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
        let least = o.kind.least_open();
        if o.each.len() > 40 || !o.each.iter().chain([&o.open]).all(|v| (least..=1.0).contains(v)) {
            let other = if least < 0.0 { ", or down to -1 the other way" } else { "" };
            return fail(at("open"), format!("How open it is goes from 0 (closed) to 1 (fully open){other}."));
        }
        if o.panels > 100 {
            return fail(at("panels"), "Use at most 100 panels.");
        }
    }
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.arrange_by(|a, b| {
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
        Shape3d::Building { rule: b } => {
            profile("profile", &b.profile)?;
            size("floorHeight", "height of a storey", b.floor_height)?;
            size("groundHeight", "height of the ground floor", b.ground_height)?;
            for (at, what, v) in [
                ("bay", "width of a bay", b.bay),
                ("windowWidth", "width of the windows", b.window_width),
                ("windowHeight", "height of the windows", b.window_height),
                ("sill", "height under the windows", b.sill),
                ("parapet", "height of the parapet", b.parapet),
            ] {
                size0(at, what, v)?;
            }
            for (at, what, v) in
                [("lit", "share of lit windows", b.lit), ("awnings", "share of shops with an awning", b.awnings), ("age", "age of a building", b.age)]
            {
                if !(0.0..=1.0).contains(&v) {
                    return fail(at, format!("The {what} goes from 0 to 1."));
                }
            }
            if b.names.chars().take(MAX_TEXT3D * 4 + 1).count() > MAX_TEXT3D * 4 {
                return fail("names", format!("The names of the shops have at most {} characters together.", MAX_TEXT3D * 4));
            }
            number("seed", "seed", b.seed)?;
            if b.tiers.is_empty() || b.tiers.len() > MAX_TIERS {
                return fail("tiers", format!("A building has from 1 to {MAX_TIERS} tiers."));
            }
            for (i, t) in b.tiers.iter().enumerate() {
                size0(&format!("tiers[{i}].inset"), "inset", t.inset)?;
                if let Some(o) = &t.outline {
                    outline(&format!("tiers[{i}].outline"), "outline of the tier", o)?;
                }
            }
            if b.blind.len() > MAX_TIERS || !b.blind.iter().all(|p| p.is_finite()) {
                return fail("blind", format!("`blind` has at most {MAX_TIERS} points, all of them numbers."));
            }
            Ok(())
        }
        Shape3d::Text { text, font, height, depth, spacing, radius, .. } => {
            if text.chars().all(|c| c.is_whitespace() || c.is_control()) {
                return fail("text", "Write what it says: it has no letters.");
            }
            if text.chars().take(MAX_TEXT3D + 1).count() > MAX_TEXT3D {
                return fail("text", format!("A text in space has at most {MAX_TEXT3D} characters."));
            }
            name("font", "font", font)?;
            size("height", "height of the letters", *height)?;
            size("depth", "depth of the letters", *depth)?;
            if !(spacing.is_finite() && (0.2..=10.0).contains(spacing)) {
                return fail("spacing", "The spacing of the letters goes from 0.2 to 10; 1 is the usual one.");
            }
            number("radius", "radius", *radius)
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
        Shape3d::Tour { stops, tracks, .. } => tour(stops).and_then(|()| tour_tracks(tracks)),
    }
}

fn tour(stops: &[TourStop3d]) -> Check {
    use bidcad_scene::tour::{LENS, LONGEST};
    if stops.is_empty() {
        return fail("stops", "A tour needs at least one stop.");
    }
    if stops.len() > MAX_TOUR_STOPS {
        return fail("stops", format!("A tour can have at most {MAX_TOUR_STOPS} stops."));
    }
    for (i, s) in stops.iter().enumerate() {
        let at = |key: &str| format!("stops[{i}].{key}");
        for (key, p) in [("from", s.position), ("to", s.target)] {
            if ![p.x, p.y, p.z].iter().all(|v| bidcad_geom::in_range(*v)) {
                return fail(at(key), "This point is not usable: give finite coordinates.");
            }
        }
        if (s.target - s.position).len() < 1e-9 {
            return fail(at("to"), "The camera must look at a point away from it.");
        }
        if !(s.lens.is_finite() && (LENS.0..=LENS.1).contains(&s.lens)) {
            return fail(at("lens"), format!("The lens must be from {} to {} millimetres.", LENS.0, LENS.1));
        }
        for (key, v, least) in [("seconds", s.seconds, bidcad_scene::tour::SHORTEST), ("pause", s.pause, 0.0)] {
            if !(v.is_finite() && (least..=LONGEST).contains(&v)) {
                return fail(at(key), format!("Use a time from {least} to {LONGEST} seconds."));
            }
        }
        if !(s.flow.is_finite() && (0.0..=1.0).contains(&s.flow)) {
            return fail(at("flow"), "Use a number from 0 (it stops here) to 1 (it goes through without slowing down).");
        }
        if !(s.roll.is_finite() && s.roll.abs() <= 3600.0) {
            return fail(at("roll"), "The camera may lean from -3600 to 3600 degrees.");
        }
        if !(s.focus >= 0.0 && bidcad_geom::in_range(s.focus)) {
            return fail(at("focus"), "The distance of what is sharp must be greater than zero, or 0 for what the camera looks at.");
        }
        if !(s.blur == 0.0 || (0.5..=1000.0).contains(&s.blur)) {
            return fail(at("blur"), "Use an f-number from 0.5 (much blur) to 1000, or 0 for all sharp.");
        }
        if s.ease.is_some_and(|e| !e.usable()) {
            return fail(at("ease"), "A curve is [x1, y1, x2, y2] with x from 0 to 1 and y from -1 to 2.");
        }
        if s.name.chars().count() > 200 {
            return fail(at("name"), "The name of a shot can have at most 200 letters.");
        }
    }
    Ok(())
}

fn tour_tracks(tracks: &[Track3d]) -> Check {
    if tracks.len() > MAX_TOUR_TRACKS {
        return fail("tracks", format!("A tour can have at most {MAX_TOUR_TRACKS} tracks."));
    }
    for t in tracks {
        let at = |what: &str| format!("tracks[{}].{what}", t.channel);
        if t.keys.len() > MAX_TRACK_KEYS {
            return fail(at("keys"), format!("A track can have at most {MAX_TRACK_KEYS} keys."));
        }
        // Channels of a newer version are not ours to judge.
        let Some((lo, hi)) = bidcad_scene::tour::bounds(&t.channel) else { continue };
        for k in &t.keys {
            if !(k.time >= 0.0 && k.time <= 1e7) {
                return fail(at("time"), "The time of a key is in seconds from 0.");
            }
            if !(lo..=hi).contains(&k.value) {
                return fail(at("value"), format!("Its values go from {lo} to {hi}."));
            }
            if k.ease.is_some_and(|e| !e.usable()) {
                return fail(at("ease"), "A curve is [x1, y1, x2, y2] with x from 0 to 1 and y from -1 to 2.");
            }
        }
    }
    Ok(())
}

fn operand(p: &Placed3d, depth: usize, parts: &mut usize) -> Check {
    if matches!(p.shape, Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. }) {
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
    for (path, v) in [("sheen", m.sheen), ("thin", m.thin), ("coatRoughness", m.coat_roughness), ("iridescence", m.iridescence)] {
        unit(path, v)?;
    }
    range("anisotropy", m.anisotropy, -1.0, 1.0)?;
    if m.layers.len() > bidcad_doc::MAX_LAYERS {
        return fail("layers", format!("A material can have at most {} layers.", bidcad_doc::MAX_LAYERS));
    }
    for (i, l) in m.layers.iter().enumerate() {
        let at = |key: &str| format!("layers[{i}].{key}");
        let said = |v: Option<f32>, key: &str, lo: f32, hi: f32| v.map_or(Ok(()), |v| range(&at(key), v, lo, hi));
        said(l.amount, "amount", 0.0, 1.0)?;
        said(l.scale, "scale", 1e-4, 1000.0)?;
        said(l.roughness, "roughness", 0.0, 1.0)?;
        said(l.metallic, "metallic", 0.0, 1.0)?;
        said(l.height, "height", -1.0, 1.0)?;
        said(l.speed, "speed", -20.0, 20.0)?;
        said(l.mask.from, "mask.from", -1e4, 1e4)?;
        said(l.mask.to, "mask.to", -1e4, 1e4)?;
        l.color.iter().flatten().try_for_each(|v| unit(&at("color"), *v))?;
        said(l.turn, "turn", -360.0, 360.0)?;
        said(l.glow, "glow", 0.0, 1e4)?;
        l.size.iter().flatten().try_for_each(|v| range(&at("size"), *v, 1e-3, 1e4))?;
        l.at.iter().flatten().try_for_each(|v| range(&at("at"), *v, -1e5, 1e5))?;
        if l.kind == bidcad_doc::LayerKind3d::Picture {
            if l.picture_name().is_none() {
                return fail(at("picture"), "Give the name of a picture of the drawing: picture.add brings one in, picture.list shows them.");
            }
            if m.layers.iter().take(i).any(|o| o.kind == l.kind) {
                return fail(at("kind"), "A material can show one picture.");
            }
        }
        if l.seed > 65_535 {
            return fail(at("seed"), "Use a whole number from 0 to 65535.");
        }
    }
    m.pattern_size.iter().try_for_each(|v| range("patternSize", *v, 1e-4, 1e4))
}

#[cfg(test)]
mod tests;
