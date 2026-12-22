//! The 3D view in the engine worker: one [`View3d`] shown instead of the plan while the active
//! drawing's `View3dState::on` says so. It lives beside the renderer, not in it, so picking,
//! snapping and the camera work the same with WebGPU, WebGL2, the 2D canvas and in native tests.
//!
//! The engine says what to show ([`Host3d::sync`]); where the person moves the camera goes back
//! into the engine's state, so commands start from what is on screen. The scene is evaluated only
//! when the drawing changed, never while the camera is dragged.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_engine::doc::{Category3d, Drawing, Handle, Space};
use bidcad_engine::geom::Vec3;
use bidcad_engine::{Session, cmd::View3dState};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, map};
use bidcad_render_gpu::view3d::{EYE_HEIGHT, Options3d, Pose3d, Ray, Style3d, Textures3d, View3d, WalkInput};
use bidcad_render_gpu::{Canvas, Rgba};
use bidcad_scene::Scene;

use crate::render::Renderer;

/// Side of the images baked for a material's pattern, pixels.
const TEXTURE_PIXELS: u32 = 512;
/// How long the camera takes to a view a command asks for, ms.
const TRANSITION_MS: f64 = 320.0;
/// Free canvas around what is fitted.
const MARGIN: f64 = 0.08;
/// Most drawings whose section and hidden objects are remembered.
const MAX_REMEMBERED: usize = 64;

/// Keys held while walking.
pub(crate) mod keys {
    pub const FORWARD: u8 = 1;
    pub const BACK: u8 = 2;
    pub const LEFT: u8 = 4;
    pub const RIGHT: u8 = 8;
    pub const UP: u8 = 16;
    pub const DOWN: u8 = 32;
}

/// What the person set in the 3D view of one drawing.
#[derive(Clone, Debug, Default)]
struct Extras {
    section_box: Option<(Vec3, Vec3)>,
    section_plane: Option<(Vec3, Vec3)>,
    hidden: p::Hidden3d,
    options: p::View3dOptions,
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
    pub input: crate::input3d::Input3d,
    clock: f64,
    /// Images to bake are left.
    textures: bool,
    device: u64,
    stats: p::Stats3dInfo,
    /// Frames drawn in 3D.
    pub frames: u64,
    stored: Option<Pose3d>,
    sent_info: Option<p::View3dInfo>,
    sent_camera: Option<p::Camera3dInfo>,
    /// Solids made for earlier scenes.
    cache: bidcad_scene::Cache,
    /// Scenes evaluated.
    pub builds: u32,
}

impl Default for Host3d {
    fn default() -> Self {
        Host3d {
            view: View3d::new(),
            metres: 1.0,
            active: false,
            shown: None,
            docs: BTreeMap::new(),
            walking: false,
            held: 0,
            running: false,
            input: crate::input3d::Input3d::default(),
            clock: 0.0,
            textures: false,
            device: 0,
            stats: p::Stats3dInfo::default(),
            frames: 0,
            stored: None,
            sent_info: None,
            sent_camera: None,
            cache: bidcad_scene::Cache::default(),
            builds: 0,
        }
    }
}

/// Whether the canvas shows the active drawing in 3D: a layout always shows its sheet.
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

fn style_of(name: &str) -> (Style3d, p::View3dStyle) {
    use p::View3dStyle as P;
    match name {
        "shadedEdges" => (Style3d::ShadedEdges, P::ShadedEdges),
        "flat" => (Style3d::Flat, P::Flat),
        "white" => (Style3d::White, P::White),
        "hiddenLine" => (Style3d::HiddenLine, P::HiddenLine),
        "wireframe" => (Style3d::Wireframe, P::Wireframe),
        "xRay" => (Style3d::XRay, P::XRay),
        _ => (Style3d::Shaded, P::Shaded),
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
            self.view.set_scene(Arc::new(Scene::default()));
            self.dress(uid);
        }
        // A LISP routine that draws a lot would have the scene made again for every step.
        let later = !other && s.lisp_busy() && self.stats.scene_ms > 30.0;
        let changed = self.shown.as_ref().is_none_or(|k| other || !Arc::ptr_eq(&k.doc, &doc));
        let build = changed && (other || (!later && self.input.drag.is_none()));
        if build {
            self.build(&doc);
        }
        self.view.set_style(style_of(state.style).0);
        let moved = other || self.shown.as_ref().is_none_or(|k| k.revision != state.revision);
        // Asked for before the canvas had a size.
        let unfitted = state.fit.is_some() && !self.view.camera().moving();
        if moved || unfitted {
            if self.walking && self.stored.is_some_and(|q| q != pose_of(&state)) {
                self.stop_walking();
            }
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
        self.view.highlight(&s.selection(), self.input.hovered);
        self.store(s);
    }

    /// Put the camera where the person moved it into the engine's state.
    pub fn store(&mut self, s: &mut Session) {
        let pose = self.view.camera().pose();
        if self.view.camera().moving() || self.stored == Some(pose) {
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

    fn build(&mut self, doc: &Drawing) {
        let t0 = crate::render::now();
        let scene = bidcad_scene::build_with(doc, &bidcad_scene::BuildOptions::default(), Some(&mut self.cache));
        self.metres = bidcad_scene::metres_per_unit(doc);
        let colors: Vec<(String, Rgba)> = doc
            .layers
            .iter()
            .map(|l| {
                let c = l.color.resolve(l.color, bidcad_engine::doc::color::Color::Index(7));
                (l.name.clone(), Rgba::rgb(c.0, c.1, c.2))
            })
            .collect();
        self.view.set_scene(Arc::new(scene));
        self.view.set_layer_colors(&colors);
        self.builds = self.builds.saturating_add(1);
        self.textures = true;
        self.stats.scene_ms = (crate::render::now() - t0).max(0.0);
    }

    /// Section, hidden things and options of a drawing.
    fn dress(&mut self, uid: u64) {
        let x = self.docs.get(&uid).cloned().unwrap_or_default();
        self.view.set_section_box(x.section_box);
        self.view.set_section_plane(x.section_plane);
        self.view.set_hidden(
            &x.hidden.categories.iter().filter_map(|c| category(c)).collect::<Vec<_>>(),
            &x.hidden.layers,
            &map::handles(&x.hidden.handles).unwrap_or_default(),
        );
        let o = x.options;
        self.view.set_options(Options3d {
            edge_width: o.edge_width,
            shadows: o.shadows,
            contact_shading: o.contact_shading,
            ground: o.ground,
            grid: o.grid,
            exposure: o.exposure,
        });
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
        self.change(|x| x.options = o);
        Ok(())
    }

    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) {
        self.view.resize(Canvas::new(width, height, dpr));
    }

    /// Show everything (the double click of the middle button).
    pub fn fit(&mut self) {
        let Some((lo, hi)) = self.view.bounds() else { return };
        let c = self.view.camera();
        let (pose, now) = (c.fitted(lo, hi, MARGIN, c.pose().azimuth, c.pose().elevation), self.clock);
        self.stop_walking();
        if self.frames > 0 { self.view.camera_mut().go(pose, now, TRANSITION_MS) } else { self.view.camera_mut().set_pose(pose) }
    }

    /// Turn around the middle of the selection, else around what the canvas shows in its middle.
    pub fn orbit(&mut self, s: &Session, right: f64, up: f64) {
        let c = self.view.camera().canvas();
        let selected = Some(s.selection()).filter(|h| !h.is_empty()).and_then(|h| self.view.bounds_of(&h)).map(|b| (b.0 + b.1) * 0.5);
        let pivot = selected.or_else(|| self.view.pick([c.css_width / 2.0, c.css_height / 2.0]).map(|h| h.point));
        self.stop_walking();
        self.view.camera_mut().orbit(right, up, pivot);
    }

    pub fn turn(&mut self, azimuth: f64, elevation: f64, smooth: bool) {
        self.stop_walking();
        let half = std::f64::consts::FRAC_PI_2;
        let pose = Pose3d { azimuth, elevation: elevation.clamp(-half, half), ..self.view.camera().pose() };
        let now = self.clock;
        if smooth && self.frames > 0 { self.view.camera_mut().go(pose, now, TRANSITION_MS) } else { self.view.camera_mut().set_pose(pose) }
    }

    /// Stand on the floor in front of what is shown, looking the same way.
    pub fn start_walking(&mut self, d: &Drawing) {
        if self.walking {
            return;
        }
        let c = self.view.camera();
        let (eye, target) = (c.eye(), c.pose().target);
        let back = eye - target;
        // From far away or above, a few steps back from what the view looks at.
        let away = back.x.hypot(back.y);
        let at = if away > 1e-6 { target + Vec3::new(back.x, back.y, 0.0) * (away.min(12.0) / away) } else { target };
        let level = level(d).elevation * self.metres;
        let above = Vec3::new(at.x, at.y, level + EYE_HEIGHT);
        let floor = self.view.pick_ray(Ray { origin: above, dir: -Vec3::Z }).filter(|h| h.distance < 4.0).map_or(level, |h| h.point.z);
        self.view.camera_mut().stand(Vec3::new(at.x, at.y, floor));
        (self.walking, self.held, self.running) = (true, 0, false);
    }

    pub fn stop_walking(&mut self) {
        if self.walking {
            self.view.camera_mut().walking = false;
        }
        (self.walking, self.held) = (false, 0);
    }

    /// Move for `ms` with the keys held.
    fn step(&mut self, ms: f64) {
        let on = |k: u8| f64::from(u8::from(self.held & k != 0));
        let input = WalkInput {
            forward: on(keys::FORWARD) - on(keys::BACK),
            right: on(keys::RIGHT) - on(keys::LEFT),
            up: on(keys::UP) - on(keys::DOWN),
            speed: if self.running { 3.0 } else { 1.0 },
            ..WalkInput::default()
        };
        self.view.walk(input, ms / 1000.0);
    }

    /// One animation frame.
    pub fn frame<R: Renderer>(&mut self, s: &mut Session, r: &mut R, now: f64) {
        if !self.active {
            self.active = true;
            self.view.mark_dirty();
        }
        self.sync(s, Some(now));
        if self.walking && self.held != 0 {
            self.step((now - self.clock).clamp(0.0, 100.0));
        }
        self.clock = now;
        // A new device: draw again, and bake its images again.
        let device = r.device();
        if device != self.device {
            self.device = device;
            self.textures = true;
            self.view.mark_dirty();
        }
        let t0 = crate::render::now();
        if let Some(d) = r.frame3d(&mut self.view, now) {
            self.frames += 1;
            self.stats = p::Stats3dInfo {
                scene_ms: self.stats.scene_ms,
                draw_ms: (crate::render::now() - t0).max(0.0),
                draws: d.draws,
                triangles: d.triangles as f64,
                nodes: d.nodes,
                waiting: d.waiting,
                too_large: d.too_large,
            };
        } else if self.view.camera().moving() {
            // Nothing draws (no canvas): transitions still end.
            self.view.camera_mut().tick(now);
        }
        self.bake(r);
        self.store(s);
    }

    /// Bake the images of one material, when there is nothing more urgent.
    fn bake<R: Renderer>(&mut self, r: &R) {
        if !self.textures || !r.textures() || self.view.needs_redraw() || self.input.drag.is_some() || self.held != 0 {
            return;
        }
        let missing = self.view.missing_textures();
        self.textures = missing.len() > 1;
        self.stats.waiting = u32::try_from(missing.len()).unwrap_or(u32::MAX);
        let Some(&i) = missing.first() else { return };
        let Some(m) = self.view.scene().materials.get(i) else { return };
        let b = bidcad_scene::pattern::bake(m, TEXTURE_PIXELS);
        let t = Textures3d {
            width: b.width,
            height: b.height,
            color: b.base_color,
            roughness: b.roughness_metallic.as_chunks::<4>().0.iter().map(|c| c[1]).collect(),
            normal: b.normal,
            size: b.size.map(|v| v as f32),
        };
        if !self.view.set_textures(i, t) {
            // Its images are no good: stop asking.
            log::warn!("The pattern of material {i} could not be used");
            self.textures = false;
        }
    }

    /// The plan is shown again.
    pub fn leave(&mut self) {
        if std::mem::take(&mut self.active) {
            self.stop_walking();
            self.input = crate::input3d::Input3d::default();
        }
    }

    pub fn wants_frame<R: Renderer>(&self, s: &Session, r: &R) -> bool {
        if r.wants_poll() || self.unsent(s, r) {
            return true;
        }
        let Ok(st) = s.state() else { return false };
        let stale = self.shown.as_ref().is_none_or(|k| k.uid != st.uid || k.revision != st.view3d.revision || !Arc::ptr_eq(&k.doc, &st.doc));
        (r.ready() && (self.view.needs_redraw() || (self.textures && r.textures()))) || stale || self.view.camera().moving() || self.held != 0
    }

    fn unsent<R: Renderer>(&self, s: &Session, r: &R) -> bool {
        self.sent_camera != Some(self.camera()) || self.sent_info.as_ref() != Some(&self.info(s, r))
    }

    /// The camera when it moved since the last call.
    pub fn take_camera(&mut self) -> Option<p::Camera3dInfo> {
        let c = self.camera();
        (self.sent_camera.replace(c) != Some(c)).then_some(c)
    }

    /// The view's state when it changed since the last call.
    pub fn take_info<R: Renderer>(&mut self, s: &Session, r: &R) -> Option<p::View3dInfo> {
        let i = self.info(s, r);
        // Nobody has seen the 3D view of this session yet.
        if self.sent_info.is_none() && !i.on {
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
        }
    }

    pub fn info<R: Renderer>(&self, s: &Session, r: &R) -> p::View3dInfo {
        let on = showing(s);
        let Ok(st) = s.state() else { return p::View3dInfo::default() };
        let (style, level) = (style_of(st.view3d.style).1, level(&st.doc));
        if self.shown.as_ref().is_none_or(|k| k.uid != st.uid) {
            let metres_per_unit = bidcad_scene::metres_per_unit(&st.doc);
            return p::View3dInfo { on, style, level, metres_per_unit, approximate: r.approximate(), ..p::View3dInfo::default() };
        }
        let k = 1.0 / self.metres;
        let of = |b: (Vec3, Vec3)| p::Box3 { min: (b.0 * k).into(), max: (b.1 * k).into() };
        let x = self.docs.get(&st.uid).cloned().unwrap_or_default();
        let scene = self.view.scene();
        p::View3dInfo {
            on,
            style,
            walking: self.walking,
            approximate: r.approximate(),
            level,
            problems: scene
                .problems
                .iter()
                .take(p::MAX_PROBLEMS_3D)
                .map(|(h, m)| p::Problem3d { handle: map::hex(*h), message: m.clone() })
                .collect(),
            problem_count: map::to_u32(scene.problems.len()),
            objects: map::to_u32(scene.nodes.len()),
            bounds: self.view.bounds().map(of),
            section_box: x.section_box.map(of),
            section_plane: x.section_plane.map(|(at, n)| p::Plane3 { point: (at * k).into(), normal: n.into() }),
            hidden: x.hidden,
            options: x.options,
            metres_per_unit: self.metres,
        }
    }

    /// The scene for the render workers with the camera to render from first and active.
    pub fn scene_for_render(&self, s: &Session, q: &p::Scene3dParams) -> Result<(p::Scene3dFile, Vec<u8>), ErrorInfo> {
        let refused = |m: String| ErrorInfo::new(ErrorCode::BadParams, m);
        let mut scene = Scene::clone(self.view.scene());
        if scene.nodes.is_empty() {
            return Err(refused("There are no 3D objects to render yet: draw a wall or a solid first.".into()));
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
        if let Some(t) = wanted {
            let c = scene
                .cameras
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(t) || c.handle.hex().eq_ignore_ascii_case(t))
                .ok_or_else(|| refused(format!("There is no camera called \"{}\".", t.chars().take(60).collect::<String>())))?;
            name.clone_from(&c.name);
            scene.settings.camera = c.handle.hex();
        } else if showing(s) {
            let (transform, fov, ortho) = self.view.camera().to_scene();
            // A handle no object has: 0 is never given out.
            let c = bidcad_scene::SceneCamera { name: String::new(), handle: Handle(0), transform, fov, ortho, exposure: 1.0 };
            scene.settings.camera = c.handle.hex();
            scene.cameras.insert(0, c);
        } else if let Some(c) = scene.cameras.iter().find(|c| c.handle.hex().eq_ignore_ascii_case(scene.settings.camera.trim())) {
            name.clone_from(&c.name);
        }
        let triangles: f64 = scene.nodes.iter().filter_map(|n| scene.meshes.get(n.mesh as usize)).map(|m| (m.indices.len() / 3) as f64).sum();
        let bytes = bidcad_raytrace::scene_to_bytes(&scene);
        let set = &scene.settings;
        let file = p::Scene3dFile {
            byte_length: map::to_u32(bytes.len()),
            camera: name,
            width: set.width,
            height: set.height,
            samples: set.samples,
            triangles,
        };
        Ok((file, bytes))
    }
}

#[cfg(test)]
#[path = "view3d_tests.rs"]
mod tests;
