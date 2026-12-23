//! The 3D view as commands change it. The engine draws nothing: hosts show [`View3dState`] and
//! follow its revision, and send back where the person moved the camera with `view3d.camera`.
//! Everything here is in scene metres, +Z up, whatever the units of the drawing.

use bidcad_doc::Shape3d;
use bidcad_geom::Vec3;
use serde::Serialize;
use serde_json::{Value, json};

use super::guide::{self, Def, Guide, Q, guide, num};
use super::{angle_opt, flag, lights, model_param, num_opt, per_metre, plan, pt3_opt, size_opt, xf};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

/// What the host should show in the 3D view of a drawing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View3dState {
    /// Goes up with every change made by a command.
    pub revision: u64,
    /// The 3D view is showing: instead of the plan, or beside it with `split`.
    pub on: bool,
    /// The plan and the 3D view show side by side (never without `on`).
    pub split: bool,
    /// The point the view turns about, metres.
    pub target: Vec3,
    /// From the eye to the target, metres.
    pub distance: f64,
    /// Direction the view looks in, clockwise from +Y, radians.
    pub azimuth: f64,
    /// How far the view looks down, radians.
    pub elevation: f64,
    /// Angle of view across the picture, radians.
    pub fov: f64,
    pub parallel: bool,
    /// Show this box entirely (metres), looking in the same direction. Hosts that know the shape
    /// of their canvas fit it exactly; `target` and `distance` suit a square one.
    pub fit: Option<(Vec3, Vec3)>,
}

impl Default for View3dState {
    fn default() -> Self {
        let iso = (0.5f64).sqrt().atan();
        View3dState {
            revision: 0,
            on: false,
            split: false,
            target: Vec3::ZERO,
            distance: 20.0,
            azimuth: std::f64::consts::FRAC_PI_4,
            elevation: iso,
            fov: 0.9,
            parallel: false,
            fit: None,
        }
    }
}

/// Which way the plan and the 3D view lie when both show, by their JSON name: `auto` puts them side
/// by side on a wide canvas and one above the other on a tall one.
pub const DIRECTIONS: [&str; 3] = ["auto", "columns", "rows"];
/// The halves, by their JSON name.
pub const HALVES: [&str; 2] = ["plan", "model"];
/// Smallest and largest share of the canvas the plan takes. Hosts also keep both halves usable.
pub const SHARE: (f64, f64) = (0.1, 0.9);

/// How the plan and the 3D view share the canvas. It belongs to the workspace, not to a drawing:
/// hosts remember it. Which drawing shows both is [`View3dState::split`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitView {
    /// The plan's share of the canvas.
    pub ratio: f64,
    /// The 3D view comes first (left or above).
    pub swap: bool,
    /// One of [`DIRECTIONS`].
    pub direction: &'static str,
    /// The half in use, one of [`HALVES`]: the keyboard and the view tools go to it.
    pub active: &'static str,
}

impl Default for SplitView {
    fn default() -> Self {
        SplitView { ratio: 0.5, swap: false, direction: "auto", active: "plan" }
    }
}

/// The styles the 3D view knows, by their JSON name.
pub const STYLES: [&str; 8] = ["shaded", "shadedEdges", "flat", "white", "hiddenLine", "wireframe", "visibleLines", "xRay"];
/// How much work the 3D view takes, by the JSON name of the mode, from the lightest: lines only, plain
/// volumes, materials in the sun, and the path tracer live in the view.
pub const MODES: [&str; 4] = ["wireframe", "solid", "materials", "rendered"];

/// How the 3D view shows the model. Like [`SplitView`] it belongs to the workspace, and hosts
/// remember it. Every mode keeps the style it was used with.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewMode {
    /// One of [`MODES`].
    pub mode: &'static str,
    /// The styles of the first three modes, from [`STYLES`].
    pub wireframe: &'static str,
    pub solid: &'static str,
    pub materials: &'static str,
}

impl Default for ViewMode {
    fn default() -> Self {
        ViewMode { mode: "materials", wireframe: "wireframe", solid: "flat", materials: "shaded" }
    }
}

impl ViewMode {
    /// The style shown. The live render stands in for the shaded view until its picture is there.
    pub fn style(&self) -> &'static str {
        match self.mode {
            "wireframe" => self.wireframe,
            "solid" => self.solid,
            "materials" => self.materials,
            _ => "shaded",
        }
    }
    /// Show a style, in the mode it belongs to.
    fn show(&mut self, style: &'static str) {
        match style {
            "wireframe" | "visibleLines" | "hiddenLine" => (self.mode, self.wireframe) = ("wireframe", style),
            "flat" | "xRay" => (self.mode, self.solid) = ("solid", style),
            _ => (self.mode, self.materials) = ("materials", style),
        }
    }
}
/// Nearest and farthest the eye goes from its target, metres.
const REACH: (f64, f64) = (0.01, 1e7);

impl View3dState {
    /// The direction the view looks in.
    pub fn forward(&self) -> Vec3 {
        let (ce, se) = (self.elevation.cos(), self.elevation.sin());
        Vec3::new(self.azimuth.sin() * ce, self.azimuth.cos() * ce, -se)
    }
    pub fn eye(&self) -> Vec3 {
        self.target - self.forward() * self.distance
    }
    fn look(&mut self, eye: Vec3, target: Vec3) {
        let d = target - eye;
        self.distance = d.len().clamp(REACH.0, REACH.1);
        let f = d.normalized();
        self.elevation = (-f.z).clamp(-1.0, 1.0).asin();
        if f.xy().len() > 1e-9 {
            self.azimuth = f.x.atan2(f.y);
        }
        self.target = target;
        self.fit = None;
    }
    fn show(&mut self, b: (Vec3, Vec3)) {
        let radius = ((b.1 - b.0).len() / 2.0).max(0.05);
        self.target = (b.0 + b.1) * 0.5;
        self.distance = (radius / (self.fov / 2.0).sin().max(0.01) * 1.05).clamp(REACH.0, REACH.1);
        self.fit = Some(b);
    }
    fn json(&self, how: ViewMode) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.insert("mode".into(), how.mode.into());
            o.insert("style".into(), how.style().into());
            let eye = self.eye();
            o.insert("eye".into(), json!({ "x": eye.x, "y": eye.y, "z": eye.z }));
        }
        v
    }
}

/// Box around everything visible, metres.
fn everything(s: &Session, handles: Option<&[(bidcad_doc::Handle, bidcad_doc::Model3d)]>) -> Option<(Vec3, Vec3)> {
    let k = 1.0 / per_metre(s);
    let all;
    let list = match handles {
        Some(l) => l,
        None => {
            all = super::visible(s);
            &all
        }
    };
    let solid =
        list.iter().filter(|(_, m)| handles.is_some() || !matches!(m.shape, Shape3d::Camera { .. } | Shape3d::Light { .. } | Shape3d::Tour { .. }));
    let b = solid.map(|(_, m)| plan::box_of(m)).reduce(|a, b| {
        (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
    })?;
    Some((b.0 * k, b.1 * k))
}

/// Change the view state; the revision goes up when it really changed.
fn update(s: &mut Session, f: impl FnOnce(&mut View3dState)) -> Result<Value> {
    let st = s.state_mut()?;
    let before = st.view3d.clone();
    f(&mut st.view3d);
    if st.view3d != before {
        st.view3d.revision = before.revision.wrapping_add(1);
        st.revision += 1;
    }
    let v = st.view3d.clone();
    Ok(v.json(s.view_mode))
}

/// Change how the model shows. A view that shows goes up a revision; one that never did must still
/// know that it never did.
fn show_as(s: &mut Session, how: ViewMode) -> Result<()> {
    if how != s.view_mode {
        let st = s.state_mut()?;
        if st.view3d.on {
            st.view3d.revision = st.view3d.revision.wrapping_add(1);
        }
        st.revision += 1;
        s.view_mode = how;
    }
    Ok(())
}

fn run_view(s: &mut Session, p: &Value) -> Result<Value> {
    let now = s.state()?.view3d.on;
    let on = flag("view3d", p, "on", !now)?;
    let first = s.state()?.view3d.revision == 0;
    let all = everything(s, None).filter(|_| on && first);
    let mut how = s.view_mode;
    if let Some(m) = one_of("view3d", p, "mode", &MODES)? {
        how.mode = m;
    }
    if let Some(t) = style_param("view3d", p, "style")? {
        how.show(t);
    }
    show_as(s, how)?;
    update(s, |v| {
        // Asked for alone, plan or 3D: not side by side any more.
        (v.on, v.split) = (on, false);
        // The first time there is something to look at: show all of it.
        if let Some(b) = all {
            v.show(b);
        }
    })
}

/// A name out of a list, if one is given.
fn one_of(cmd: &str, p: &Value, key: &str, of: &'static [&'static str]) -> Result<Option<&'static str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let t = v.as_str().unwrap_or_default().trim();
            of.iter()
                .find(|n| n.eq_ignore_ascii_case(t))
                .copied()
                .map(Some)
                .ok_or_else(|| bad(cmd, format!("`{key}` must be one of: {}", of.join(", "))))
        }
    }
}

/// Show the plan and the 3D view side by side, or change how they share the canvas.
fn run_split(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "view3d.split";
    let ratio = num_opt(cmd, p, "ratio")?;
    if ratio.is_some_and(|r| !(0.0..=1.0).contains(&r)) {
        return Err(bad(cmd, "`ratio` is the share of the plan, from 0 to 1"));
    }
    let (direction, active) = (one_of(cmd, p, "direction", &DIRECTIONS)?, one_of(cmd, p, "active", &HALVES)?);
    let given = |key: &str| p.get(key).is_some_and(|v| !v.is_null());
    let mut to = s.split_view;
    to.ratio = ratio.map_or(to.ratio, |r| r.clamp(SHARE.0, SHARE.1));
    to.swap = flag(cmd, p, "swap", to.swap)?;
    to.direction = direction.unwrap_or(to.direction);
    to.active = active.unwrap_or(to.active);
    let now = s.state()?.view3d.split;
    // Without `on`: the other way round, unless something else is asked for.
    let only = !(given("ratio") || given("swap") || direction.is_some() || active.is_some());
    let on = flag(cmd, p, "on", now != only)?;
    let first = s.state()?.view3d.revision == 0;
    let all = everything(s, None).filter(|_| on && first);
    s.split_view = to;
    let mut out = update(s, |v| {
        if on {
            (v.on, v.split) = (true, true);
        } else if v.split {
            // Back to the plan. Whoever wants the 3D view alone asks for it.
            (v.on, v.split) = (false, false);
        }
        if let Some(b) = all {
            v.show(b);
        }
    })?;
    if let (Some(o), Ok(Value::Object(how))) = (out.as_object_mut(), serde_json::to_value(to)) {
        o.extend(how);
    }
    Ok(out)
}

fn style_param(cmd: &str, p: &Value, key: &str) -> Result<Option<&'static str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let t = v.as_str().unwrap_or_default();
            let plain: String = t.chars().filter(char::is_ascii_alphanumeric).collect();
            STYLES
                .iter()
                .find(|n| n.eq_ignore_ascii_case(&plain))
                .copied()
                .map(Some)
                .ok_or_else(|| bad(cmd, format!("`{key}` must be one of: {}", STYLES.join(", "))))
        }
    }
}

fn run_style(s: &mut Session, p: &Value) -> Result<Value> {
    let t = style_param("view3d.style", p, "style")?.ok_or_else(|| bad("view3d.style", format!("`style` is required: {}", STYLES.join(", "))))?;
    let mut how = s.view_mode;
    how.show(t);
    show_as(s, how)?;
    update(s, |v| v.on = true)
}

/// Choose how much work the 3D view takes, and how it looks in that mode.
fn run_mode(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "view3d.mode";
    let mode = one_of(cmd, p, "mode", &MODES)?;
    let style = style_param(cmd, p, "style")?;
    let hidden = one_of(cmd, p, "hiddenLines", &["faint", "gone"])?;
    if mode.is_none() && style.is_none() && hidden.is_none() {
        return Err(bad(cmd, format!("`mode` is required: {}", MODES.join(", "))));
    }
    let mut how = s.view_mode;
    if let Some(h) = hidden {
        how.wireframe = if h == "gone" { "visibleLines" } else { "wireframe" };
    }
    if let Some(t) = style {
        how.show(t);
        if mode.is_some_and(|m| m != how.mode) {
            return Err(bad(cmd, format!("The style {t} belongs to the mode {}.", how.mode)));
        }
    }
    if let Some(m) = mode {
        how.mode = m;
    }
    // `show: false` only sets it, as hosts do with what they remember.
    let show = flag(cmd, p, "show", true)?;
    let first = s.state()?.view3d.revision == 0;
    let all = everything(s, None).filter(|_| show && first);
    show_as(s, how)?;
    update(s, |v| {
        v.on |= show;
        if let Some(b) = all {
            v.show(b);
        }
    })
}

/// Standard views: name, direction and how far down they look, degrees.
const VIEWS: [(&str, f64, f64); 10] = [
    ("top", 0.0, 90.0),
    ("bottom", 0.0, -90.0),
    ("front", 0.0, 0.0),
    ("back", 180.0, 0.0),
    ("left", 90.0, 0.0),
    ("right", -90.0, 0.0),
    ("southWest", 45.0, 35.264_389_682_754_654),
    ("southEast", -45.0, 35.264_389_682_754_654),
    ("northEast", -135.0, 35.264_389_682_754_654),
    ("northWest", 135.0, 35.264_389_682_754_654),
];

fn run_standard(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "view3d.standard";
    let names = || VIEWS.map(|v| v.0).join(", ");
    let t: String = p.get("view").and_then(Value::as_str).unwrap_or_default().chars().filter(char::is_ascii_alphanumeric).collect();
    let t = t.strip_suffix("iso").or(t.strip_suffix("Iso")).unwrap_or(&t).to_string();
    let (_, azimuth, elevation) =
        VIEWS.iter().find(|v| v.0.eq_ignore_ascii_case(&t)).copied().ok_or_else(|| bad(cmd, format!("`view` must be one of: {}", names())))?;
    let parallel = match p.get("parallel") {
        None | Some(Value::Null) => None,
        Some(_) => Some(flag(cmd, p, "parallel", false)?),
    };
    let all = everything(s, None);
    update(s, |v| {
        v.on = true;
        (v.azimuth, v.elevation) = (azimuth.to_radians(), elevation.to_radians());
        v.parallel = parallel.unwrap_or(v.parallel);
        if let Some(b) = all {
            v.show(b);
        }
    })
}

fn run_fit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "view3d.fit";
    let chosen = if p.get("handles").is_some() || p.get("handle").is_some() || (flag(cmd, p, "selection", false)? && !s.selection().is_empty()) {
        Some(super::models(cmd, s, p)?)
    } else {
        None
    };
    let b = everything(s, chosen.as_deref()).ok_or_else(|| refused(cmd, "There are no 3D objects to show yet: draw a wall or a solid first."))?;
    update(s, |v| {
        v.on = true;
        v.show(b);
    })
}

fn run_camera(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "view3d.camera";
    let old = s.state()?.view3d.clone();
    // Points come in drawing units unless the host says they are metres already.
    let k = if flag(cmd, p, "metres", false)? { 1.0 } else { 1.0 / per_metre(s) };
    let eye = pt3_opt(cmd, p, "eye", old.eye().z / k)?.map(|v| v * k);
    let target = pt3_opt(cmd, p, "target", old.target.z / k)?.map(|v| v * k);
    let distance = size_opt(cmd, p, "distance")?.map(|d| d * k);
    let azimuth = angle_opt(cmd, p, "azimuth")?;
    let elevation = angle_opt(cmd, p, "elevation")?;
    if elevation.is_some_and(|e| e.abs() > std::f64::consts::FRAC_PI_2 + 1e-9) {
        return Err(bad(cmd, "`elevation` must be from -90 to 90 degrees"));
    }
    let fov = match (size_opt(cmd, p, "lens")?, num_opt(cmd, p, "fov")?) {
        (Some(mm), _) => Some(2.0 * (18.0 / mm).atan()),
        (None, Some(d)) if (1.0..=160.0).contains(&d) => Some(d.to_radians()),
        (None, Some(_)) => return Err(bad(cmd, "`fov` must be from 1 to 160 degrees")),
        (None, None) => None,
    };
    let parallel = flag(cmd, p, "parallel", old.parallel)?;
    if let (Some(e), Some(t)) = (eye, target)
        && (e - t).len() < 1e-6
    {
        return Err(bad(cmd, "The eye must be away from the point it looks at."));
    }
    update(s, |v| {
        v.on = true;
        v.parallel = parallel;
        v.fov = fov.unwrap_or(v.fov).clamp(0.02, 2.8);
        match (eye, target) {
            (Some(e), t) => v.look(e, t.unwrap_or(v.target)),
            (None, Some(t)) => (v.target, v.fit) = (t, None),
            _ => {}
        }
        if let Some(d) = distance {
            (v.distance, v.fit) = (d.clamp(REACH.0, REACH.1), None);
        }
        if let Some(a) = azimuth {
            v.azimuth = a;
        }
        if let Some(e) = elevation {
            v.elevation = e;
        }
    })
}

fn run_orbit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "3dorbit";
    let (yaw, pitch) = (angle_opt(cmd, p, "yaw")?.unwrap_or(0.0), angle_opt(cmd, p, "pitch")?.unwrap_or(0.0));
    let all = everything(s, None).filter(|_| s.state().is_ok_and(|st| st.view3d.revision == 0));
    update(s, |v| {
        v.on = true;
        if let Some(b) = all {
            v.show(b);
        }
        // Yaw goes round to the right; pitch climbs over the top.
        v.azimuth = (v.azimuth - yaw).rem_euclid(bidcad_geom::TAU);
        v.elevation = (v.elevation + pitch).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
    })
}

/// Look through a camera of the drawing.
fn run_through(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "view3d.fromcamera";
    let chosen = match model_param(cmd, s, p, "handle")? {
        Some(c) => Some(c),
        None => {
            let current = s.doc()?.scene3d.camera.clone();
            let cams: Vec<_> = super::visible(s).into_iter().filter(|(_, m)| matches!(m.shape, Shape3d::Camera { .. })).collect();
            let named = p.get("name").and_then(Value::as_str).map(str::trim);
            match named {
                Some(n) => Some(
                    cams.iter()
                        .find(|(_, m)| m.name.eq_ignore_ascii_case(n))
                        .cloned()
                        .ok_or_else(|| refused(cmd, format!("There is no camera called \"{n}\".")))?,
                ),
                None => cams.iter().find(|(h, _)| h.hex() == current).or(cams.first()).cloned(),
            }
        }
    };
    let (_, m) = chosen.ok_or_else(|| refused(cmd, "There are no cameras yet: draw one with the Camera command."))?;
    let Shape3d::Camera { fov, ortho, .. } = m.shape else { return Err(refused(cmd, "That object is not a camera.")) };
    let k = 1.0 / per_metre(s);
    let [_, _, back, eye] = xf::axes(&m.placement);
    let away = m.info.get("distance").and_then(|t| t.parse::<f64>().ok()).filter(|d| d.is_finite() && *d > 0.0).map_or(3.0, |d| d * k);
    update(s, |v| {
        v.on = true;
        v.parallel = ortho > 0.0;
        v.fov = fov.clamp(0.02, 2.8);
        v.look(eye * k, eye * k - back.normalized() * away);
        if ortho > 0.0 {
            // As far away as makes the picture this wide.
            v.distance = (ortho * k / (2.0 * (v.fov / 2.0).tan())).clamp(REACH.0, REACH.1);
        }
    })
}

/// Keep what the 3D view shows as a camera of the drawing.
fn run_keep(s: &mut Session, p: &Value) -> Result<Value> {
    let v = s.state()?.view3d.clone();
    let u = per_metre(s);
    let (e, t) = (v.eye() * u, v.target * u);
    let mut q = json!({ "from": [e.x, e.y, e.z], "to": [t.x, t.y, t.z], "lens": lights::lens_of(v.fov), "current": flag("view3d.tocamera", p, "current", true)? });
    if v.parallel
        && let Some(o) = q.as_object_mut()
    {
        o.insert("ortho".into(), json!(2.0 * v.distance * u * (v.fov / 2.0).tan()));
    }
    if let (Some(n), Some(o)) = (p.get("name").filter(|n| !n.is_null()), q.as_object_mut()) {
        o.insert("name".into(), n.clone());
    }
    let spec = crate::cmd::find_command("camera").ok_or_else(|| refused("view3d.tocamera", "Cameras cannot be made here."))?;
    (spec.run)(s, &q)
}

const VIEW: Guide = guide("view3d", &[Q::YesNo { key: "on", msg: "Show the 3D view?", default: true }]);
const SPLIT: Guide = guide("view3d.split", &[Q::YesNo { key: "on", msg: "Show the plan and the 3D view side by side?", default: true }]);
const STYLE: Guide = guide(
    "view3d.style",
    &[Q::Choice {
        key: "style",
        msg: "Which style?",
        options: &[
            ("Shaded", "shaded"),
            ("shaded with Edges", "shadedEdges"),
            ("Flat colours", "flat"),
            ("wHite", "white"),
            ("hidden Line", "hiddenLine"),
            ("Wireframe", "wireframe"),
            ("Visible lines", "visibleLines"),
            ("X-ray", "xRay"),
        ],
    }],
);
const MODE: Guide = guide(
    "view3d.mode",
    &[Q::Choice {
        key: "mode",
        msg: "How should the 3D view show the model?",
        options: &[("Wireframe", "wireframe"), ("Solid", "solid"), ("Materials", "materials"), ("Rendered", "rendered")],
    }],
);
const STANDARD: Guide = guide(
    "view3d.standard",
    &[Q::Choice {
        key: "view",
        msg: "Which view?",
        options: &[
            ("Top", "top"),
            ("Bottom", "bottom"),
            ("Front", "front"),
            ("bacK", "back"),
            ("Left", "left"),
            ("Right", "right"),
            ("SouthWest", "southWest"),
            ("SouthEast", "southEast"),
            ("NorthEast", "northEast"),
            ("NorthWest", "northWest"),
        ],
    }],
);
const CAMERA: Guide = guide(
    "view3d.camera",
    &[guide::point("eye", "Specify where the viewer stands"), guide::point_from("target", "Specify what the view looks at", "eye")],
)
.options(&[("Lens", num("lens", "Specify lens in millimetres", 24.0))]);
const ORBIT: Guide = guide(
    "3dorbit",
    &[
        Q::Num { key: "yaw", msg: "Specify how far to turn to the right in degrees", def: Def::Num(15.0) },
        Q::Num { key: "pitch", msg: "Specify how far to climb in degrees (negative goes down)", def: Def::Num(0.0) },
    ],
);
const KEEP: Guide = guide("view3d.tocamera", &[Q::Text { key: "name", msg: "Enter a name for the camera, or press Enter", optional: true }]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("view3d", "3D View", run_view)
            .menu(&["View", "3D View", "Show or Hide"])
            .params("{on? (else the other way round), mode?, style?} → the 3D view: {revision, on, split, mode, style, target, distance, azimuth, elevation, fov, parallel, fit, eye} in metres and radians")
            .noundo()
            .interactive(|_| guide::run(&VIEW)),
        CommandSpec::new("view3d.split", "Plan and 3D Side by Side", run_split)
            .menu(&["View", "3D View", "Plan and 3D"])
            .key("F4")
            .alias(&["sidebyside", "split3d"])
            .params(
                "{on? (else the other way round, unless something else is given), ratio? (the plan's share, 0 to 1), swap? (3D first), direction?: auto|columns|rows, active?: plan|model (the half in use)} → the 3D view with {split, ratio, swap, direction, active}",
            )
            .noundo()
            .transparent()
            .interactive(|_| guide::run(&SPLIT)),
        CommandSpec::new("view3d.mode", "3D View Mode", run_mode)
            .menu(&["View", "3D View", "Mode"])
            .alias(&["viewmode", "visualmode"])
            .params(
                "{mode: wireframe|solid|materials|rendered, from the lightest to the most realistic, style? (as view3d.style, of that mode), hiddenLines?: faint|gone (wireframe), show? (true; false only sets it and leaves the plan)} → the 3D view",
            )
            .noundo()
            .transparent()
            .interactive(|_| guide::run(&MODE)),
        CommandSpec::new("view3d.style", "3D View Style", run_style)
            .menu(&["View", "3D View", "Style"])
            .params("{style: wireframe|visibleLines|hiddenLine (mode wireframe), flat|xRay (solid), shaded|shadedEdges|white (materials)} → the 3D view")
            .noundo()
            .interactive(|_| guide::run(&STYLE)),
        CommandSpec::new("view3d.standard", "3D Standard Views", run_standard)
            .menu(&["View", "3D View", "Standard Views"])
            .params("{view: top|bottom|front|back|left|right|southWest|southEast|northEast|northWest, parallel?} → the 3D view")
            .noundo()
            .interactive(|_| guide::run(&STANDARD)),
        CommandSpec::new("view3d.fit", "Show Everything in 3D", run_fit)
            .menu(&["View", "3D View", "Show Everything"])
            .params("{handles? | selection? (only the selected objects)} → the 3D view")
            .noundo(),
        CommandSpec::new("view3d.camera", "Place 3D View", run_camera)
            .menu(&["View", "3D View", "Place"])
            .params(
                "{eye?: [x, y, z], target?: [x, y, z], distance?, azimuth?, elevation?, lens? (mm) | fov? (all angles in degrees), parallel?, metres? (points are in metres, not drawing units)} → the 3D view",
            )
            .noundo()
            .interactive(|_| guide::run(&CAMERA)),
        CommandSpec::new("view3d.get", "Get 3D View", |s, _| Ok(s.state()?.view3d.json(s.view_mode)))
            .params("{} → the 3D view: {revision, on, split, mode, style, target, distance, azimuth, elevation, fov, parallel, fit, eye} in metres and radians")
            .noundo(),
        CommandSpec::new("view3d.fromcamera", "Look Through Camera", run_through)
            .menu(&["View", "3D View", "Look Through Camera"])
            .params("{handle? | name? (else the current camera)} → the 3D view")
            .noundo(),
        CommandSpec::new("view3d.tocamera", "Keep View as Camera", run_keep)
            .menu(&["View", "3D View", "Keep as Camera"])
            .params("{name?, current? (true)} → {handle}")
            .interactive(|_| guide::run(&KEEP)),
        CommandSpec::new("3dorbit", "Orbit", run_orbit)
            .menu(&["View", "3D View", "Orbit"])
            .alias(&["3do", "orbit"])
            .params("{yaw? (degrees to the right), pitch? (degrees up)} → the 3D view")
            .noundo()
            .interactive(|_| guide::run(&ORBIT)),
    ]
}
