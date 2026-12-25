//! The 3D view in the engine worker: one [`View3d`] shown instead of the plan while the active
//! drawing's `View3dState::on` says so. It lives beside the renderer, not in it, so picking,
//! snapping and the camera work the same with WebGPU, WebGL2, the 2D canvas and in native tests.
//!
//! The engine says what to show ([`Host3d::sync`]); where the person moves the camera goes back
//! into the engine's state, so commands start from what is on screen. The scene is evaluated only
//! when the drawing changed, never while the camera is dragged.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_engine::doc::{Category3d, Drawing, EntityKind, Handle, Space};
use bidcad_engine::geom::Vec3;
use bidcad_engine::{Session, cmd::View3dState};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, map};
use bidcad_render_gpu::Canvas;
use bidcad_render_gpu::view3d::{Options3d, Picture3d, Pose3d, Style3d, View3d};
use bidcad_scene::Scene;

use crate::loading::Progress;
use crate::render::Renderer;
use crate::scene3d::{Making, QUICK_MS, SHARED_MS, SLICE_MS, SLOW_MS};

/// Materials that move are drawn anew this often, ms: the card rests in between.
const MOVES_MS: f64 = 1000.0 / 30.0;
/// How long the camera takes to a view a command asks for, ms.
const TRANSITION_MS: f64 = 320.0;
/// Free canvas around what is fitted.
pub(crate) const MARGIN: f64 = 0.08;
/// Most drawings whose section and hidden objects are remembered.
const MAX_REMEMBERED: usize = 64;

/// How fast the keys turn the view, radians per second.
const KEY_TURN: f64 = 1.3;
/// How fast they slide it, canvases per second.
const KEY_SLIDE: f64 = 0.45;
/// How much closer they bring it in a second.
const KEY_ZOOM: f64 = 2.6;
/// What a key does at once when it goes down, seconds of holding it: a tap must show.
const KEY_TAP: f64 = 0.05;
/// How close zooming comes to what it points at, metres.
const CLOSEST: f64 = 0.15;
/// Farthest the eye goes from the middle of the model, times its radius (metres at least).
const FARTHEST: (f64, f64) = (12.0, 50.0);
/// The same for the point looked at.
const ASTRAY: (f64, f64) = (3.0, 15.0);

/// Keys held while the view turns, slides and zooms.
pub(crate) mod nav {
    pub const LEFT: u16 = 1;
    pub const RIGHT: u16 = 2;
    pub const UP: u16 = 4;
    pub const DOWN: u16 = 8;
    /// The arrows with Shift: the same bits moved by this.
    pub const SLIDE: u16 = 4;
    pub const IN: u16 = 256;
    pub const OUT: u16 = 512;
}

/// Keys held while walking.
pub(crate) mod keys {
    pub const FORWARD: u8 = 1;
    pub const BACK: u8 = 2;
    pub const LEFT: u8 = 4;
    pub const RIGHT: u8 = 8;
    pub const UP: u8 = 16;
    pub const DOWN: u8 = 32;
    pub const TURN_LEFT: u8 = 64;
    pub const TURN_RIGHT: u8 = 128;
}

/// What the person set in the 3D view of one drawing.
#[derive(Clone, Debug, Default)]
struct Extras {
    section_box: Option<(Vec3, Vec3)>,
    section_plane: Option<(Vec3, Vec3)>,
    hidden: p::Hidden3d,
    options: p::View3dOptions,
    /// The grid was chosen, not left to the mode.
    grid: bool,
}

/// What the view shows now.
struct Shown {
    uid: u64,
    /// The drawing the scene was made from (kept, so its address is not used again).
    doc: Arc<Drawing>,
    /// The engine's view revision followed.
    revision: u64,
}

pub(crate) struct Host3d {
    pub view: View3d,
    /// Metres per drawing unit.
    pub metres: f64,
    /// The view was on in the last frame.
    active: bool,
    shown: Option<Shown>,
    docs: BTreeMap<u64, Extras>,
    pub walking: bool,
    pub held: u8,
    pub running: bool,
    /// Where the view was before walking.
    pub before: Option<Pose3d>,
    /// How somebody walks, and the views somebody was at before.
    pub walk: crate::walk3d::Walk,
    pub trail: crate::trail3d::Trail,
    /// What opens and closes.
    pub(crate) hands: crate::hands3d::Hands,
    /// How the hand moves the view.
    pub movement: p::Movement3d,
    /// What the primary button does when it is dragged.
    pub tool: p::Tool3d,
    /// Keys held while not walking, and the point they turn about and zoom to.
    keys: u16,
    keys_at: Option<Vec3>,
    /// The frame before moved the view for keys held.
    stepping: bool,
    /// The frame before played a tour.
    touring: bool,
    /// What is open or on in the view only.
    pub(crate) wishes: crate::hands3d::Wishes,
    pub input: crate::input3d::Input3d,
    /// The cameras one sees, and the one that is dragged.
    pub(crate) cams: crate::cameras3d::Cams,
    /// The UI knows of the small picture of a camera.
    pub(crate) pictured: bool,
    /// The handle on what is selected.
    pub(crate) hold: crate::handles3d::Hold,
    /// The tour in the view, and what is being recorded.
    pub(crate) tours: crate::tour3d::Tours3d,
    pub(crate) clock: f64,
    device: u64,
    /// When the last frame began, and whether it drew with more of the scene to come: then the next
    /// one follows at once and tells how long the picture took.
    last: (f64, bool),
    stats: p::Stats3dInfo,
    /// Meshes that wait for the graphics card.
    uploads: u32,
    /// Most meshes and images that waited since nothing did.
    details: u32,
    /// Frames drawn in 3D.
    pub frames: u64,
    /// A picture with the model was drawn since the view was opened: the first ones may show the sky alone.
    seen: bool,
    stored: Option<Pose3d>,
    sent_info: Option<p::View3dInfo>,
    sent_camera: Option<p::Camera3dInfo>,
    /// The scene and the images that are being made.
    pub making: Making,
    /// What the main thread knows about work that takes long, files included: scenes say most.
    pub loading: Progress,
}

impl Default for Host3d {
    fn default() -> Self {
        Host3d {
            view: {
                let mut v = View3d::new();
                v.clock = crate::render::now;
                v
            },
            metres: 1.0,
            active: false,
            shown: None,
            docs: BTreeMap::new(),
            walking: false,
            held: 0,
            running: false,
            before: None,
            walk: crate::walk3d::Walk::default(),
            trail: crate::trail3d::Trail::default(),
            hands: crate::hands3d::Hands::default(),
            movement: p::Movement3d::default(),
            tool: p::Tool3d::Turn,
            keys: 0,
            keys_at: None,
            stepping: false,
            touring: false,
            wishes: crate::hands3d::Wishes::default(),
            input: crate::input3d::Input3d::default(),
            cams: crate::cameras3d::Cams::default(),
            hold: crate::handles3d::Hold::default(),
            pictured: false,
            tours: crate::tour3d::Tours3d::default(),
            clock: 0.0,
            device: 0,
            last: (0.0, false),
            stats: p::Stats3dInfo::default(),
            uploads: 0,
            frames: 0,
            seen: false,
            stored: None,
            sent_info: None,
            sent_camera: None,
            making: Making::default(),
            details: 0,
            loading: Progress::default(),
        }
    }
}

/// Whether the active drawing shows in 3D, on all of the canvas or beside the plan
/// ([`crate::split`]): a layout always shows its sheet.
pub(crate) fn showing(s: &Session) -> bool {
    s.state().is_ok_and(|st| st.view3d.on) && s.layout_space() == Space::Model
}

/// The level new objects stand on: the current one, else the ELEVATION variable.
pub(crate) fn level(d: &Drawing) -> p::Level3dInfo {
    let sc = &d.scene3d;
    let current = sc.levels.iter().find(|l| !sc.current_level.is_empty() && l.name.eq_ignore_ascii_case(&sc.current_level));
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    match current {
        Some(l) => p::Level3dInfo { name: l.name.clone(), elevation: finite(l.elevation), height: Some(finite(l.height)) },
        None => p::Level3dInfo { name: String::new(), elevation: finite(d.header.f64("ELEVATION", 0.0)), height: None },
    }
}

pub(crate) fn style_of(name: &str) -> (Style3d, p::View3dStyle) {
    use p::View3dStyle as P;
    match name {
        "shadedEdges" => (Style3d::ShadedEdges, P::ShadedEdges),
        "flat" => (Style3d::Flat, P::Flat),
        "white" => (Style3d::White, P::White),
        "hiddenLine" => (Style3d::HiddenLine, P::HiddenLine),
        "wireframe" => (Style3d::Wireframe, P::Wireframe),
        "visibleLines" => (Style3d::VisibleLines, P::VisibleLines),
        "xRay" => (Style3d::XRay, P::XRay),
        _ => (Style3d::Shaded, P::Shaded),
    }
}

fn mode_of(name: &str) -> p::View3dMode {
    match name {
        "wireframe" => p::View3dMode::Wireframe,
        "solid" => p::View3dMode::Solid,
        "rendered" => p::View3dMode::Rendered,
        _ => p::View3dMode::Materials,
    }
}

fn pose_of(v: &View3dState) -> Pose3d {
    Pose3d { target: v.target, distance: v.distance, azimuth: v.azimuth, elevation: v.elevation, fov: v.fov, parallel: v.parallel }
}

fn category(name: &str) -> Option<Category3d> {
    serde_json::from_value(serde_json::Value::String(name.to_string())).ok()
}

pub(crate) fn finite3(v: p::Point3, what: &str) -> Result<Vec3, ErrorInfo> {
    let v = Vec3::from(v);
    if v.is_finite() { Ok(v) } else { Err(ErrorInfo::protocol(format!("`{what}` must be finite numbers"))) }
}

impl Host3d {
    /// Follow the engine: the drawing's scene, the view a command asked for, the style, the
    /// selection. `now`: the frame's time, to move there smoothly; without it the camera jumps.
    pub fn sync(&mut self, s: &mut Session, now: Option<f64>) {
        let Ok(st) = s.state() else { return };
        let (uid, doc, state) = (st.uid, Arc::clone(&st.doc), st.view3d.clone());
        let other = self.shown.as_ref().is_none_or(|k| k.uid != uid);
        if other {
            self.input = crate::input3d::Input3d::default();
            self.stop_walking();
            self.tours = crate::tour3d::Tours3d::default();
            self.trail = crate::trail3d::Trail::default();
            self.hands = crate::hands3d::Hands::default();
            self.wishes = crate::hands3d::Wishes::default();
            self.cams = crate::cameras3d::Cams::default();
            self.hold.clear();
            self.view.set_scene(Arc::new(Scene::default()));
            self.dress(uid);
        }
        // A LISP routine that draws a lot would have the scene made again for every step.
        let later = !other && s.lisp_busy() && self.making.scene_ms > 30.0;
        let changed = self.shown.as_ref().is_none_or(|k| other || !Arc::ptr_eq(&k.doc, &doc));
        let again = self.wishes.remake && !later && !self.making.building();
        let build = again || (changed && (other || (!later && self.input.drag.is_none() && !self.hold.pulls())));
        if build {
            if let Some(k) = self.shown.as_ref().filter(|_| changed && !other) {
                self.wishes.follow(&k.doc, &doc);
            }
            (self.wishes.remake, self.wishes.only) = (false, !changed && self.hands.walked() && self.hands.of(self.view.scene()));
            self.making.by_hand = self.wishes.next(&self.hands);
            self.metres = bidcad_scene::metres_per_unit(&doc);
            self.making.start(&mut self.view, &doc, !other);
            // Whoever asks right after an edit sees it, unless it takes long.
            if now.is_none() {
                self.making.work(&mut self.view, QUICK_MS);
                self.follow_hands();
            }
        }
        self.view.set_style(style_of(s.view_mode.style()).0);
        if s.view_mode.mode != "rendered" {
            self.view.drop_picture();
        }
        // The grid comes and goes with the style and the ground of the scene.
        let grid =
            self.docs.get(&uid).map_or_else(|| self.options(&Extras::default(), self.view.style()), |x| self.options(x, self.view.style())).grid;
        if grid != self.view.options().grid {
            self.dress(uid);
        }
        let moved = other || self.shown.as_ref().is_none_or(|k| k.revision != state.revision);
        // Asked for before the canvas had a size.
        let unfitted = state.fit.is_some() && !self.view.camera().moving();
        if moved || unfitted {
            if self.walking && self.stored.is_some_and(|q| q != pose_of(&state)) {
                self.stop_walking();
            }
            self.keys = 0;
            let mut to = pose_of(&state);
            if let Some((lo, hi)) = state.fit {
                let mut c = self.view.camera().clone();
                c.set_pose(to);
                to = c.fitted(lo, hi, MARGIN, to.azimuth, to.elevation);
            }
            match now.filter(|_| !other && self.frames > 0) {
                Some(now) if self.view.camera().pose() != to => self.view.camera_mut().go(to, now, TRANSITION_MS),
                _ => self.view.camera_mut().set_pose(to),
            }
        }
        let doc = match self.shown.take() {
            Some(k) if !build && !other => k.doc,
            _ => doc,
        };
        self.shown = Some(Shown { uid, doc, revision: state.revision });
        self.follow_tour(s);
        self.view.highlight(&s.selection(), self.input.hovered);
        self.store(s);
    }

    /// Put the camera where the person moved it into the engine's state.
    pub fn store(&mut self, s: &mut Session) {
        let pose = self.view.camera().pose();
        // What was asked for can be where the camera is already: then it is done, too.
        let reached = |st: &bidcad_engine::DocState| {
            st.view3d.fit.is_some() && self.shown.as_ref().is_some_and(|k| k.uid == st.uid && k.revision == st.view3d.revision)
        };
        if self.view.camera().moving() || (self.stored == Some(pose) && !s.state().is_ok_and(reached)) {
            return;
        }
        // A canvas without a size cannot fit anything yet: keep what was asked for.
        if self.view.camera().canvas().css_width < 2.0 {
            return;
        }
        if let Ok(st) = s.state_mut() {
            let v = &mut st.view3d;
            (v.target, v.distance, v.azimuth, v.elevation) = (pose.target, pose.distance, pose.azimuth, pose.elevation);
            (v.fov, v.parallel, v.fit) = (pose.fov, pose.parallel, None);
            self.stored = Some(pose);
        }
    }

    /// Section, hidden things and options of a drawing.
    fn dress(&mut self, uid: u64) {
        let x = self.docs.get(&uid).cloned().unwrap_or_default();
        let o = self.options(&x, self.view.style());
        dress(&mut self.view, x.section_box, x.section_plane, &x.hidden, &o);
    }

    /// The options as they apply: a real sky and a lawn have no grid unless someone wants it.
    fn options(&self, x: &Extras, style: Style3d) -> p::View3dOptions {
        let bare = !(style.real() && self.view.scene().settings.ground && x.options.ground);
        p::View3dOptions { grid: if x.grid { x.options.grid } else { bare }, ..x.options }
    }

    fn change(&mut self, f: impl FnOnce(&mut Extras)) {
        let Some(uid) = self.shown.as_ref().map(|k| k.uid) else { return };
        if self.docs.len() >= MAX_REMEMBERED && !self.docs.contains_key(&uid) {
            self.docs.pop_first();
        }
        f(self.docs.entry(uid).or_default());
        self.dress(uid);
    }

    pub fn set_section(&mut self, q: &p::Section3dParams) -> Result<(), ErrorInfo> {
        let k = self.metres;
        let section_box = match q.r#box {
            Some(b) => Some((finite3(b.min, "box")? * k, finite3(b.max, "box")? * k)),
            None => None,
        };
        let section_plane = match q.plane {
            Some(c) => {
                let n = finite3(c.normal, "normal")?;
                if n.len() < 1e-9 {
                    return Err(ErrorInfo::new(ErrorCode::BadParams, "The section plane needs a direction (`normal`)."));
                }
                Some((finite3(c.point, "point")? * k, n.normalized()))
            }
            None => None,
        };
        self.change(|x| (x.section_box, x.section_plane) = (section_box, section_plane));
        Ok(())
    }

    pub fn set_hidden(&mut self, h: p::Hidden3d) -> Result<(), ErrorInfo> {
        let bad = |m: String| ErrorInfo::new(ErrorCode::BadParams, m);
        if h.categories.len().max(h.layers.len()).max(h.handles.len()) > p::MAX_HIDDEN_3D {
            return Err(ErrorInfo::new(ErrorCode::TooLarge, "Too many things to hide."));
        }
        if let Some(c) = h.categories.iter().find(|c| category(c).is_none()) {
            return Err(bad(format!("There is no category \"{}\".", c.chars().take(40).collect::<String>())));
        }
        map::handles(&h.handles).map_err(bad)?;
        self.change(|x| x.hidden = h);
        Ok(())
    }

    pub fn set_options(&mut self, o: p::View3dOptions) -> Result<(), ErrorInfo> {
        if !(o.edge_width.is_finite() && (0.0..=20.0).contains(&o.edge_width) && o.exposure.is_finite() && o.exposure.abs() <= 16.0) {
            return Err(ErrorInfo::new(ErrorCode::BadParams, "`edgeWidth` must be from 0 to 20 pixels and `exposure` from -16 to 16 stops"));
        }
        let shown = self.shown.as_ref().and_then(|k| self.docs.get(&k.uid)).cloned().unwrap_or_default();
        let grid = shown.grid || self.options(&shown, self.view.style()).grid != o.grid;
        self.change(|x| (x.options, x.grid) = (o, grid));
        Ok(())
    }

    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) {
        self.view.resize(Canvas::new(width, height, dpr));
    }

    /// Nobody holds a key for the 3D view any more. Who walks stays where they are.
    pub fn let_go_of_keys(&mut self) {
        (self.keys, self.held, self.running) = (0, 0, false);
    }

    /// The camera `k` times farther from what it looks at, in the view and in the engine's state.
    pub fn look_from(&mut self, s: &mut Session, k: f64) {
        // A tour says where its camera is, on any canvas; farther back there may be a wall.
        if self.on_tour() {
            self.pose_tour();
            self.store(s);
            return;
        }
        let Ok(st) = s.state_mut() else { return };
        if !(k.is_finite() && k > 0.0) || k == 1.0 {
            return;
        }
        st.view3d.distance *= k;
        // A drawing or a view that is not shown yet comes from the state.
        if self.shown.as_ref().is_some_and(|w| w.uid == st.uid && w.revision == st.view3d.revision) {
            let pose = pose_of(&st.view3d);
            self.view.camera_mut().set_pose(pose);
            self.stored = Some(self.view.camera().pose());
        }
    }

    /// How much farther away it takes to see on the canvas as it is what showed on one of `whole`
    /// CSS pixels.
    pub fn farther(&self, whole: (f64, f64)) -> f64 {
        let (mut c, now) = (self.view.camera().clone(), self.view.camera().canvas());
        let new = c.half_tangents();
        c.resize(Canvas::new(whole.0, whole.1, now.dpr));
        let old = c.half_tangents();
        (old.0 / new.0).max(old.1 / new.1).max(1.0)
    }

    /// What the person set for a drawing.
    pub(crate) fn options_of(&self, uid: u64) -> p::View3dOptions {
        self.docs.get(&uid).map(|x| x.options).unwrap_or_default()
    }

    /// The drawing shown.
    pub fn document(&self) -> Option<&Drawing> {
        self.shown.as_ref().map(|k| &*k.doc)
    }

    /// Go smoothly to a pose (jump there before anything was drawn).
    pub fn go(&mut self, pose: Pose3d) {
        let now = self.clock;
        if self.frames > 0 { self.view.camera_mut().go(pose, now, TRANSITION_MS) } else { self.view.camera_mut().set_pose(pose) }
    }

    /// Show everything (Home, the double click of the middle button).
    pub fn fit(&mut self) {
        if let Some(b) = self.view.bounds() {
            self.fit_box(b);
        }
    }

    fn fit_box(&mut self, (lo, hi): (Vec3, Vec3)) {
        self.stop_walking();
        let c = self.view.camera();
        let pose = c.fitted(lo, hi, MARGIN, c.pose().azimuth, c.pose().elevation);
        self.go(pose);
    }

    /// Show the selected objects. False without any in the scene.
    pub fn fit_selection(&mut self, s: &Session) -> bool {
        let b = Some(s.selection()).filter(|h| !h.is_empty()).and_then(|h| self.view.bounds_of(&h));
        if let Some(b) = b {
            self.fit_box(b);
        }
        b.is_some()
    }

    /// Go to what was double-clicked at `at`: all of it when it is small, closer to the place
    /// clicked when it is a wall or the ground.
    pub fn go_to(&mut self, handle: Handle, at: Vec3) {
        let c = self.view.camera();
        let (q, away) = (c.pose(), (at - c.eye()).len());
        let whole = self.view.bounds_of(&[handle]).map(|(lo, hi)| c.fitted(lo, hi, 0.25, q.azimuth, q.elevation));
        let eye = |p: &Pose3d| p.target - c.basis().forward * p.distance;
        let pose = match whole {
            Some(w) if (at - eye(&w)).len() < away * 0.9 => w,
            _ => Pose3d { target: at, distance: if q.parallel { q.distance * 0.5 } else { (away * 0.5).max(away.min(1.0)) }, ..q },
        };
        self.go(pose);
    }

    /// The point to turn about and zoom to when nothing is under the cursor: the middle of the
    /// model while it is in front of the camera, else what the middle of the canvas shows.
    fn middle(&self) -> Vec3 {
        let c = self.view.camera();
        let canvas = c.canvas();
        let middle = self.view.bounds().map(|b| (b.0 + b.1) * 0.5);
        let seen = middle.filter(|m| {
            c.project(*m).is_some_and(|(q, depth)| {
                (c.pose().parallel || depth > 0.1) && (0.0..=canvas.css_width).contains(&q[0]) && (0.0..=canvas.css_height).contains(&q[1])
            })
        });
        seen.or_else(|| self.view.pick([canvas.css_width / 2.0, canvas.css_height / 2.0]).map(|h| h.point)).unwrap_or(c.pose().target)
    }

    /// The point grabbed at a pixel: the model, the ground among it, else the middle of the model.
    pub fn grabbed(&self, px: [f64; 2], ground: f64) -> Vec3 {
        if let Some(h) = self.view.pick(px) {
            return h.point;
        }
        let r = self.view.ray(px);
        let at = r.origin + r.dir * ((ground - r.origin.z) / r.dir.z);
        let ahead = (at - r.origin).dot(r.dir) > 0.0;
        let among = |(lo, hi): (Vec3, Vec3)| (lo.x..=hi.x).contains(&at.x) && (lo.y..=hi.y).contains(&at.y);
        if at.is_finite() && ahead && self.view.bounds().is_some_and(among) { at } else { self.middle() }
    }

    /// What keys and buttons turn about: the selection, else what the middle of the canvas shows,
    /// else the middle of the model.
    fn centre(&self, s: &Session) -> Vec3 {
        let c = self.view.camera().canvas();
        let selected = Some(s.selection()).filter(|h| !h.is_empty()).and_then(|h| self.view.bounds_of(&h)).map(|b| (b.0 + b.1) * 0.5);
        selected.or_else(|| self.view.pick([c.css_width / 2.0, c.css_height / 2.0]).map(|h| h.point)).unwrap_or_else(|| self.middle())
    }

    /// Turn around the selection, else around what the canvas shows in its middle (the view cube).
    pub fn orbit(&mut self, s: &Session, right: f64, up: f64) {
        let pivot = self.centre(s);
        self.stop_walking();
        self.view.camera_mut().orbit(right, up, Some(pivot));
    }

    /// Turn with the hand. The eye does not go under the model from above it: seen from below,
    /// everything is upside down for most people. The view cube goes there.
    pub fn turn_about(&mut self, right: f64, up: f64, pivot: Vec3) {
        let low = self.view.bounds().map_or(f64::NEG_INFINITY, |b| b.0.z + 0.01);
        let c = self.view.camera_mut();
        let (pose, above) = (c.pose(), c.eye().z >= low);
        c.orbit(right, up, Some(pivot));
        if above && c.eye().z < low {
            c.set_pose(pose);
            c.orbit(right, 0.0, Some(pivot));
        }
    }

    /// Slide the view with the hand by pixels, holding the point `at`.
    pub fn slide(&mut self, dx: f64, dy: f64, at: Vec3) {
        let pose = self.view.camera().pose();
        self.view.camera_mut().pan(dx, dy, Some(at));
        self.confine(pose);
    }

    /// Come `factor` times closer to the point `at` under the pixel `px`, never through it.
    pub fn zoom(&mut self, factor: f64, px: [f64; 2], at: Vec3) {
        let pose = self.view.camera().pose();
        // A point in the plane of `at` under the cursor when `at` is the middle of the model.
        let at = self.view.camera().point_at(px, Some(at));
        let small = self.view.bounds().map_or(1.0, |b| (b.1 - b.0).len() / 2.0);
        self.view.camera_mut().approach(factor, px, at, (small * 0.2).clamp(0.03, CLOSEST));
        self.confine(pose);
    }

    /// Nobody gets lost: a move that takes the eye or what it looks at too far from the model
    /// (from `before`) does not happen.
    fn confine(&mut self, before: Pose3d) {
        let Some((lo, hi)) = self.view.bounds() else { return };
        let (middle, radius) = ((lo + hi) * 0.5, (hi - lo).len() / 2.0);
        let c = self.view.camera().clone();
        let measure = |p: Pose3d| ((p.target - c.basis().forward * p.distance - middle).len(), (p.target - middle).len());
        let ((e0, t0), (e1, t1)) = (measure(before), measure(c.pose()));
        let limit = |l: (f64, f64)| (radius * l.0).max(l.1);
        if (e1 > limit(FARTHEST) && e1 > e0) || (t1 > limit(ASTRAY) && t1 > t0 && e1 > limit(ASTRAY)) {
            self.view.camera_mut().set_pose(before);
        }
    }

    /// Keys that move the view went down (`bits` of [`nav`]).
    pub fn press_keys(&mut self, s: &Session, bits: u16) {
        if self.keys == 0 {
            self.keys_at = Some(self.centre(s));
            self.stepping = false;
        }
        if self.keys & bits != bits {
            self.keys |= bits;
            self.move_by_keys(bits, KEY_TAP);
        }
    }

    pub fn release_keys(&mut self, bits: u16) {
        self.keys &= !bits;
    }

    #[cfg(test)]
    pub fn keys_held(&self) -> u16 {
        self.keys
    }

    /// Turn, slide and zoom for `seconds` with the keys `bits`. What is shown goes the way of the
    /// arrow, as with the hand.
    fn move_by_keys(&mut self, bits: u16, seconds: f64) {
        let Some(at) = self.keys_at else { return };
        let speed = self.movement;
        let on = |k: u16| f64::from(u8::from(bits & k != 0));
        let axis = |a: u16, b: u16| on(a) - on(b);
        let (right, up) = (axis(nav::LEFT, nav::RIGHT), axis(nav::DOWN, nav::UP));
        if right != 0.0 || up != 0.0 {
            let by = KEY_TURN * speed.turn * seconds;
            self.turn_about(right * by, up * by, at);
        }
        let canvas = self.view.camera().canvas();
        let dx = axis(nav::RIGHT << nav::SLIDE, nav::LEFT << nav::SLIDE) * canvas.css_width;
        let dy = axis(nav::DOWN << nav::SLIDE, nav::UP << nav::SLIDE) * canvas.css_height;
        if dx != 0.0 || dy != 0.0 {
            let by = KEY_SLIDE * speed.slide * seconds;
            self.slide(dx * by, dy * by, at);
        }
        let closer = axis(nav::IN, nav::OUT);
        if closer != 0.0 {
            self.zoom(KEY_ZOOM.powf(closer * speed.zoom * seconds), [canvas.css_width / 2.0, canvas.css_height / 2.0], at);
        }
    }

    pub fn turn(&mut self, azimuth: f64, elevation: f64, smooth: bool) {
        self.stop_walking();
        let half = std::f64::consts::FRAC_PI_2;
        let pose = Pose3d { azimuth, elevation: elevation.clamp(-half, half), ..self.view.camera().pose() };
        let now = self.clock;
        if smooth && self.frames > 0 { self.view.camera_mut().go(pose, now, TRANSITION_MS) } else { self.view.camera_mut().set_pose(pose) }
    }

    /// Furniture that has closed needs no inside any more.
    fn empty_what_is_shut(&mut self) {
        let (metres, Some(doc)) = (self.metres, self.shown.as_ref().map(|k| Arc::clone(&k.doc))) else { return };
        let made_open = |h: Handle| match doc.entity(h).map(|e| &e.kind) {
            Some(EntityKind::Model3d(m)) => bidcad_scene::moving::movers(m, metres).iter().any(|m| !m.ready && !m.kind.is_switch()),
            _ => false,
        };
        self.wishes.shut(&self.hands, made_open);
    }

    pub fn stop_walking(&mut self) {
        if self.walking {
            self.view.camera_mut().walking = false;
            self.end_walk();
        }
        (self.walking, self.held, self.before) = (false, 0, None);
    }

    /// Stop walking and return to the view before.
    pub fn walk_back(&mut self) {
        let before = self.before;
        self.stop_walking();
        if let Some(pose) = before {
            self.go(pose);
        }
    }

    /// One animation frame.
    /// `beside`: the plan is on the canvas too, and nobody working in it waits for this.
    pub fn frame<R: Renderer>(&mut self, s: &mut Session, r: &mut R, now: f64, beside: bool) {
        let opens = !self.active;
        if opens {
            self.active = true;
            self.seen = false;
            self.view.mark_dirty();
        }
        let begun = crate::render::now();
        self.sync(s, Some(now));
        let pressed = if self.walking { self.walks_on() } else { self.keys != 0 };
        if pressed {
            let ms = (now - self.clock).clamp(0.0, 200.0);
            // The first frame after a pause: the time before it did not count.
            let ms = if self.stepping { ms } else { ms.min(17.0) };
            if self.walking { self.step(ms) } else { self.move_by_keys(self.keys, ms / 1000.0) }
        }
        self.stepping = pressed;
        // Doors go on closing when nobody moves.
        let went = self.hands.moving();
        self.step_hands((now - self.clock).clamp(0.0, 50.0));
        self.input.again |= went && !self.hands.moving();
        if self.wishes.waits() && !self.hands.moving() {
            self.empty_what_is_shut();
        }
        if self.walking || self.making.building() {
            self.trail.pause();
        } else {
            let c = self.view.camera().canvas();
            self.trail.follow(self.view.camera().pose(), (c.css_width, c.css_height), now);
        }
        let ms = if self.touring { (now - self.clock).clamp(0.0, 250.0) } else { 0.0 };
        self.step_tour(now, ms);
        if !self.on_tour() {
            // The lens is that of the tour's camera.
            self.view.set_lens(None);
        }
        self.touring = self.tours.running();
        self.clock = now;
        // Water and signs move on; while a tour plays or stands still, with its time.
        self.view.set_time(self.tours.time().unwrap_or_else(|| (now / MOVES_MS).floor() * MOVES_MS / 1000.0));
        // Whoever moves the camera wants to see it move, and uploading takes its share.
        let moving = self.input.drag.is_some() || self.hold.pulls() || pressed || self.touring || self.view.camera().moving();
        let slice = if moving || beside || self.uploads > 0 { SHARED_MS } else { SLICE_MS };
        let (since, drew) = (begun - self.last.0, std::mem::take(&mut self.last.1));
        if drew {
            self.making.took(since);
        }
        self.last.0 = begun;
        // Where a picture takes long, short slices would leave most of the time unused.
        let slice = if moving || !drew { slice } else { slice.max((self.making.picture_ms() / 2.0).min(SLOW_MS)) };
        self.making.work(&mut self.view, slice - (crate::render::now() - begun));
        self.follow_hands();
        self.prepare_walk(self.walk_slice(moving));
        // A new scene has the light of the drawing.
        self.light_tour();
        // The step of a move comes before what is marked: that would be seen from the frame before, and
        // stay so when the move ends. It also ends where nothing draws (no canvas).
        if self.view.camera().moving() {
            self.view.camera_mut().tick(now);
        }
        self.mark_cameras(s);
        self.mark_handle(s);
        // Going through a large drawing took this frame; setting up the first picture takes another.
        if opens && self.making.building() && crate::render::now() - begun > SHARED_MS {
            self.say(r);
            return;
        }
        // A new device: draw again, and bake its images again.
        let device = r.device();
        if device != self.device {
            self.device = device;
            self.making.look_for_images();
            self.view.mark_dirty();
        }
        // Seen from nearer, a pattern may need larger images.
        if self.view.needs_redraw() {
            self.making.look_for_images();
        }
        self.view.pace(self.making.building(), if moving { 0.0 } else { self.making.picture_ms() });
        let t0 = crate::render::now();
        if let Some(d) = r.frame3d(&mut self.view, now) {
            self.frames += 1;
            self.last.1 = self.making.building();
            self.uploads = d.waiting;
            // With nothing on its way what is not in the picture is somewhere else.
            self.seen |= d.nodes > 0 || (d.waiting == 0 && !self.making.building());
            self.stats = p::Stats3dInfo {
                scene_ms: self.making.scene_ms,
                draw_ms: (crate::render::now() - t0).max(0.0),
                draws: d.draws,
                triangles: d.triangles as f64,
                nodes: d.nodes,
                waiting: d.waiting,
                too_large: d.too_large,
            };
        }
        // What was not drawn has changed as well.
        self.view.turn();
        // Images when there is nothing more urgent.
        let idle = !self.making.building() && !self.view.needs_redraw() && self.input.drag.is_none() && !pressed;
        if idle && self.making.wants_images() && r.textures() {
            self.making.make_images(&mut self.view, if beside { SHARED_MS } else { SLICE_MS });
        }
        self.stats.waiting = self.uploads.saturating_add(self.making.left(&self.view));
        self.say(r);
        self.store(s);
    }

    /// Tell what is still being made: the scene, then the meshes and images that it waits for.
    fn say<R: Renderer>(&mut self, r: &R) {
        let (building, some) = (self.making.building(), !self.view.scene().nodes.is_empty());
        self.seen &= building || some;
        // Until the model can be seen its view is being prepared, whatever is ready behind the sky. Only as long
        // as a picture is still to come.
        let comes = r.wants_poll() || (r.ready() && (building || self.view.needs_redraw()));
        if !self.seen && comes && (building || some) {
            self.loading.say(p::LoadingStage::Scene, 0, self.making.objects());
            return;
        }
        if building {
            let (done, all) = (self.making.shown(), self.making.objects());
            // The last ones are seen in the next frame: nothing new to tell.
            if done < all {
                self.loading.say(self.making.stage(), done, all);
            }
            return;
        }
        let left = self.uploads.saturating_add(if r.textures() { self.making.missed(&self.view) } else { 0 });
        if left == 0 {
            self.details = 0;
            self.loading.done();
            return;
        }
        self.details = self.details.max(left);
        self.loading.say(p::LoadingStage::Details, (self.details - left) as usize, self.details as usize);
    }

    /// What opens in a new scene goes on from where it was.
    fn follow_hands(&mut self) {
        if self.making.building() {
            return self.hands.half(&self.view);
        }
        if !self.hands.of(self.view.scene()) {
            self.hands.follow(&mut self.view);
            self.input.again = true;
        } else if !self.walking && self.hands.working() && !self.hands.hang(&mut self.view) {
            // What the pointer is on has a node of its own now, and lights up.
            self.input.again = true;
        }
    }

    /// Finish the scene now: something needs all of it.
    pub(crate) fn complete(&mut self) {
        if self.making.building() {
            self.loading.say(self.making.stage(), self.making.shown(), self.making.objects());
            self.making.finish(&mut self.view);
        }
    }

    /// The plan is shown again.
    pub fn leave(&mut self) {
        if std::mem::take(&mut self.active) {
            self.stop_walking();
            self.view.drop_picture();
            self.keys = 0;
            self.tours.pause();
            self.input = crate::input3d::Input3d::default();
            self.view.put_back();
            self.hold.clear();
            if self.loading.in_frames() {
                self.loading.done();
            }
        }
    }

    pub fn wants_frame<R: Renderer>(&self, s: &Session, r: &R, how: (bool, Option<p::Split3dInfo>)) -> bool {
        if r.wants_poll() || self.unsent(s, r, how) {
            return true;
        }
        let Ok(st) = s.state() else { return false };
        let stale = self.shown.as_ref().is_none_or(|k| k.uid != st.uid || k.revision != st.view3d.revision || !Arc::ptr_eq(&k.doc, &st.doc));
        (r.ready() && (self.view.needs_redraw() || ((self.making.wants_images() || self.view.moves()) && r.textures())))
            || self.making.building()
            || self.wishes.remake
            || stale
            || self.view.camera().moving()
            || self.walks_on()
            || self.preparing_walk()
            || self.hands.moving()
            || (self.hands.working() && !self.walking)
            || self.input.again
            || self.keys != 0
            || self.tours.running()
    }

    fn unsent<R: Renderer>(&self, s: &Session, r: &R, (on, split): (bool, Option<p::Split3dInfo>)) -> bool {
        self.sent_camera != Some(self.camera()) || self.sent_info.as_ref() != Some(&self.info(s, r, on, split))
    }

    /// The camera when it moved since the last call.
    pub fn take_camera(&mut self) -> Option<p::Camera3dInfo> {
        let c = self.camera();
        let new = self.sent_camera.as_ref() != Some(&c);
        if new {
            self.sent_camera = Some(c.clone());
        }
        new.then_some(c)
    }

    /// The view's state when it changed since the last call.
    pub fn take_info<R: Renderer>(&mut self, s: &Session, r: &R, on: bool, split: Option<p::Split3dInfo>) -> Option<p::View3dInfo> {
        let i = self.info(s, r, on, split);
        // Nobody has seen the 3D view of this session yet.
        if self.sent_info.is_none() && !i.on && i.split.is_none() {
            return None;
        }
        if self.sent_info.as_ref() == Some(&i) {
            return None;
        }
        self.sent_info = Some(i.clone());
        Some(i)
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn frame_stats(&self) -> Option<p::Stats3dInfo> {
        self.active.then_some(self.stats)
    }

    pub fn camera(&self) -> p::Camera3dInfo {
        let c = self.view.camera();
        let (q, b, k) = (c.pose(), c.basis(), 1.0 / self.metres);
        let (canvas, (turn, scene)) = (c.canvas(), self.view.last_turn());
        let pixels = |v: f64| (v * canvas.dpr).round().clamp(0.0, 65_536.0) as u32;
        p::Camera3dInfo {
            eye: (c.eye() * k).into(),
            target: (q.target * k).into(),
            right: b.right.into(),
            up: b.up.into(),
            forward: b.forward.into(),
            distance: q.distance * k,
            azimuth: q.azimuth,
            elevation: q.elevation,
            fov: q.fov,
            parallel: q.parallel,
            moving: c.moving(),
            tour_time: self.tours.time(),
            turn,
            scene,
            width: pixels(canvas.css_width),
            height: pixels(canvas.css_height),
            grade: self.view.scene().settings.grade.text(),
        }
    }

    /// Show a picture of the view in place of the model, if the view is as it was when it was made and the mode
    /// asks for pictures.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn show_picture(&mut self, s: &Session, picture: Picture3d, turn: u32) -> bool {
        s.view_mode.mode == "rendered" && showing(s) && self.view.show_picture(picture, turn)
    }

    /// `on`: it is on the canvas; `split`: beside the plan.
    pub fn info<R: Renderer>(&self, s: &Session, r: &R, on: bool, split: Option<p::Split3dInfo>) -> p::View3dInfo {
        let Ok(st) = s.state() else { return p::View3dInfo::default() };
        let (mode, style, level) = (mode_of(s.view_mode.mode), style_of(s.view_mode.style()).1, level(&st.doc));
        if self.shown.as_ref().is_none_or(|k| k.uid != st.uid) {
            let metres_per_unit = bidcad_scene::metres_per_unit(&st.doc);
            return p::View3dInfo {
                on,
                split,
                mode,
                style,
                level,
                metres_per_unit,
                building: on,
                tool: self.tool,
                approximate: r.approximate(),
                ..p::View3dInfo::default()
            };
        }
        let k = 1.0 / self.metres;
        let of = |b: (Vec3, Vec3)| p::Box3 { min: (b.0 * k).into(), max: (b.1 * k).into() };
        let x = self.docs.get(&st.uid).cloned().unwrap_or_default();
        let scene = self.view.scene();
        p::View3dInfo {
            on,
            split,
            mode,
            style,
            walking: self.walking,
            building: self.making.building(),
            tool: self.tool,
            approximate: r.approximate(),
            level,
            problems: scene
                .problems
                .iter()
                .take(p::MAX_PROBLEMS_3D)
                .map(|(h, m)| p::Problem3d { handle: map::hex(*h), message: m.clone() })
                .collect(),
            problem_count: map::to_u32(scene.problems.len()),
            objects: map::to_u32(self.hands.objects(&self.view).saturating_sub(self.making.lines)),
            bounds: self.view.bounds().map(of),
            section_box: x.section_box.map(of),
            section_plane: x.section_plane.map(|(at, n)| p::Plane3 { point: (at * k).into(), normal: n.into() }),
            options: self.options(&x, style_of(s.view_mode.style()).0),
            hidden: x.hidden,
            metres_per_unit: self.metres,
            tour: self.tours.shown(),
            recording: self.tours.recording(),
            walk: self.walk_info(),
            trail: (!self.walking).then(|| self.trail.ways(&self.view.camera().goal())),
        }
    }

    /// The scene for the render workers with the camera to render from first and active.
    pub fn scene_for_render(&mut self, s: &Session, q: &p::Scene3dParams) -> Result<(p::Scene3dFile, Vec<u8>), ErrorInfo> {
        let refused = |m: String| ErrorInfo::new(ErrorCode::BadParams, m);
        self.complete();
        let of_tour = match &q.moment {
            Some(at) => Some(crate::tour3d::moment(self.document().ok_or_else(|| refused("There is no drawing.".into()))?, at)?),
            None => None,
        };
        let time = q.moment.as_ref().map_or(0.0, |m| m.time);
        let opened = of_tour.as_ref().filter(|(_, t)| t.opens()).and_then(|(_, t)| {
            let d = &self.shown.as_ref()?.doc;
            Some(self.making.whole(d, t.by_hand(d, (!q.film.unwrap_or(false)).then_some(time))))
        });
        let mut scene = opened.unwrap_or_else(|| {
            let mut scene = Scene::clone(self.view.scene());
            self.hands.pose(&self.view, &mut scene);
            scene
        });
        if scene.nodes.is_empty() {
            return Err(refused("There are no 3D objects to render yet: draw a wall or a solid first.".into()));
        }
        if let Some((_, t)) = of_tour.as_ref().filter(|(_, t)| t.builds())
            && let Some(d) = self.shown.as_ref().map(|k| &k.doc)
        {
            let film = q.film.unwrap_or(false);
            if !film {
                // Nothing of it may be there yet: then the picture is of the ground and the sky.
                bidcad_scene::tour::built(d, &mut scene, t.stage(time));
            } else if t.draws_plan() && t.built_from().is_none_or(|from| time < from) {
                bidcad_scene::tour::draw_plan(d, &mut scene);
            }
        }
        if q.hidden
            && let Some(x) = s.state().ok().and_then(|st| self.docs.get(&st.uid))
        {
            let gone: Vec<Category3d> = x.hidden.categories.iter().filter_map(|c| category(c)).collect();
            let handles = map::handles(&x.hidden.handles).unwrap_or_default();
            scene.nodes.retain(|n| !(gone.contains(&n.category) || x.hidden.layers.contains(&n.layer) || handles.contains(&n.handle)));
        }
        let wanted = q.camera.as_deref().map(str::trim).filter(|t| !t.is_empty());
        let mut name = String::new();
        let mut view = None;
        if let Some((mut c, tracks)) = of_tour {
            tracks.at(time).put(&mut scene.settings);
            name.clone_from(&c.name);
            narrow(&mut c, q.shape, SAVED_SHAPE);
            scene.settings.camera = c.handle.hex();
            scene.cameras.insert(0, c);
        } else if let Some(t) = wanted {
            let c = scene
                .cameras
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(t) || c.handle.hex().eq_ignore_ascii_case(t))
                .ok_or_else(|| refused(format!("There is no camera called \"{}\".", t.chars().take(60).collect::<String>())))?;
            name.clone_from(&c.name);
            scene.settings.camera = c.handle.hex();
        } else if q.view.is_some() || showing(s) {
            let camera = self.view.camera();
            let (mut c, shape) = match &q.view {
                Some(v) => view_camera(v).ok_or_else(|| refused("This is not the view of a picture.".into()))?,
                None => {
                    let (transform, fov, ortho) = camera.to_scene();
                    let (across, up) = camera.half_tangents();
                    // A handle no object has: 0 is never given out.
                    (
                        bidcad_scene::SceneCamera {
                            name: String::new(),
                            handle: Handle(0),
                            transform,
                            fov,
                            ortho,
                            exposure: 1.0,
                            focus: 0.0,
                            opening: 0.0,
                        },
                        across / up,
                    )
                }
            };
            view = Some(view_numbers(&c, shape));
            narrow(&mut c, q.shape, shape);
            scene.settings.camera = c.handle.hex();
            scene.cameras.insert(0, c);
        } else if let Some(c) = scene.cameras.iter().find(|c| c.handle.hex().eq_ignore_ascii_case(scene.settings.camera.trim())) {
            name.clone_from(&c.name);
        }
        if q.moment.is_none()
            && !name.is_empty()
            && let Some(c) = scene.cameras.iter_mut().find(|c| c.handle.hex().eq_ignore_ascii_case(scene.settings.camera.trim()))
        {
            narrow(c, q.shape, SAVED_SHAPE);
        }
        if let Some(d) = self.document() {
            scene.settings.grade = bidcad_scene::picture_looks::grade_for(d, Handle::parse_hex(&scene.settings.camera));
        }
        let triangles: f64 = scene.nodes.iter().filter_map(|n| scene.meshes.get(n.mesh as usize)).map(|m| (m.indices.len() / 3) as f64).sum();
        scene.time = q.moment.as_ref().map_or(self.view.time(), |m| m.time);
        let bytes = bidcad_raytrace::scene_to_bytes(&scene);
        let set = &scene.settings;
        let tracks = match (&q.moment, self.document()) {
            (Some(at), Some(d)) if q.film.unwrap_or(false) => crate::tour3d::film_tracks(d, at)?,
            _ => String::new(),
        };
        let file = p::Scene3dFile {
            byte_length: map::to_u32(bytes.len()),
            camera: name,
            width: set.width,
            height: set.height,
            samples: set.samples,
            triangles,
            grade: set.grade.text(),
            tracks,
            view,
        };
        Ok((file, bytes))
    }
}

/// What the person set for the view: sections in metres, hidden things and options.
pub(crate) fn dress(
    view: &mut View3d,
    section_box: Option<(Vec3, Vec3)>,
    section_plane: Option<(Vec3, Vec3)>,
    hidden: &p::Hidden3d,
    o: &p::View3dOptions,
) {
    view.set_section_box(section_box);
    view.set_section_plane(section_plane);
    view.set_hidden(
        &hidden.categories.iter().filter_map(|c| category(c)).collect::<Vec<_>>(),
        &hidden.layers,
        &map::handles(&hidden.handles).unwrap_or_default(),
    );
    view.set_options(Options3d {
        edge_width: o.edge_width,
        shadows: o.shadows,
        contact_shading: o.contact_shading,
        ground: o.ground,
        grid: o.grid,
        exposure: o.exposure,
        living: true,
    });
}

pub(crate) use bidcad_scene::SAVED_SHAPE;

/// A view as numbers: its matrix by rows, the angle and the width it sees, and the shape of its canvas.
fn view_numbers(c: &bidcad_scene::SceneCamera, shape: f64) -> Vec<f64> {
    c.transform.m.iter().flatten().copied().chain([c.fov, c.ortho, shape]).collect()
}

/// The camera and the shape of [`view_numbers`]; `None` for numbers no view has.
fn view_camera(v: &[f64]) -> Option<(bidcad_scene::SceneCamera, f64)> {
    let (matrix, rest) = v.split_first_chunk::<16>()?;
    let &[fov, ortho, shape] = rest else { return None };
    let mut transform = bidcad_engine::geom::Mat4::IDENTITY;
    for (to, from) in transform.m.iter_mut().flatten().zip(matrix) {
        *to = *from;
    }
    // It turns and moves, and nothing else.
    let [x, y, z, last] = &transform.m;
    let axes = [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]];
    let straight = axes.iter().enumerate().all(|(i, a)| {
        axes.iter().enumerate().all(|(j, b)| {
            let dot: f64 = a.iter().zip(b).map(|(a, b)| a * b).sum();
            (dot - if i == j { 1.0 } else { 0.0 }).abs() < 1e-6
        })
    });
    let near = matrix.iter().all(|x| x.abs() < 1e9) && *last == [0.0, 0.0, 0.0, 1.0];
    let sees = fov > 0.0 && fov < std::f64::consts::PI && (0.0..1e9).contains(&ortho) && shape > 1e-3 && shape < 1e3;
    (straight && near && sees).then_some((
        bidcad_scene::SceneCamera { name: String::new(), handle: Handle(0), transform, fov, ortho, exposure: 1.0, focus: 0.0, opening: 0.0 },
        shape,
    ))
}

/// [`bidcad_scene::SceneCamera::narrow`] for a picture that may have no shape of its own.
pub(crate) fn narrow(c: &mut bidcad_scene::SceneCamera, shape: Option<f64>, view: f64) {
    if let Some(shape) = shape {
        c.narrow(shape, view);
    }
}

#[cfg(test)]
#[path = "view3d_tests.rs"]
pub(crate) mod tests;
