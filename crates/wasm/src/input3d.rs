//! Pointer, wheel and keyboard in the 3D view.
//!
//! - Middle drag turns the view around the point grabbed; with Shift it slides, with Ctrl it comes
//!   closer; a double middle click shows everything. The wheel zooms to what is under the cursor.
//! - A finger turns, two slide and pinch, a tap clicks.
//! - While walking, dragging looks around and the keys move.
//! - A click picks what it hits. At a point prompt it gives a point: a corner, midpoint or edge
//!   near the cursor, else the surface hit, else the plane of the current level. Commands work
//!   in the plan, so the height goes to the ones that ask for it as their Elevation option.

use bidcad_engine as engine;
use bidcad_engine::doc::Handle;
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_engine::interact::GripHit;
use bidcad_engine::snap::mode;
use bidcad_protocol::{self as p, ErrorInfo, map};
use bidcad_render_gpu::overlay::{self, GripState};
use bidcad_render_gpu::view3d::{Hit, MAX_OVER_LINES, Over3d, Snap3d, SnapKind, SnapModes};

use crate::facade::{CLICK_SLOP, Facade, finite};
use crate::render::Renderer;
use crate::view3d::{keys, level};

type Fallible<T> = Result<T, ErrorInfo>;

/// A surface this level counts as something to stand on.
const LEVEL_SURFACE: f64 = 0.9;
/// Farthest a point may be from the eye, metres.
const MAX_REACH: f64 = 1e6;
/// Most feature lines drawn of what a command moves.
const MAX_GHOST_LINES: usize = 6000;
/// Most fingers followed.
const MAX_TOUCHES: usize = 10;
/// Fewest pixels a grip or snap reaches with a finger.
const TOUCH_REACH: f64 = 22.0;
/// A walking step per notch of the wheel, seconds.
const WHEEL_STEP: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drag3d {
    Orbit(Option<Vec3>),
    Pan(Option<Vec3>),
    /// Closer and farther, to the point grabbed at that pixel.
    Zoom(Option<Vec3>, [f64; 2]),
    Look,
}

/// What the pointer is doing in the 3D view.
#[derive(Clone, Debug, Default)]
pub(crate) struct Input3d {
    pub drag: Option<Drag3d>,
    last: [f64; 2],
    /// Where the primary button (or the finger) went down.
    press: Option<[f64; 2]>,
    /// The first corner of a selection window.
    window: Option<[f64; 2]>,
    /// A hot grip follows the pointer pressed on it.
    grip: bool,
    touches: Vec<(i32, [f64; 2])>,
    pub hovered: Option<Handle>,
    /// Height of the plane the running command works in, metres (from its first point on).
    plane: Option<f64>,
    /// Elevation given to the running command, drawing units.
    given: Option<f64>,
}

/// What the cursor points at.
#[derive(Clone, Copy, Debug)]
struct Aim {
    /// Metres.
    at: Vec3,
    snap: Option<Snap3d>,
    hit: Option<Hit>,
    /// It lies on something to stand on, whose height is `at.z`.
    level: bool,
}

/// A coordinate from single-precision meshes as people would write it.
fn tidy(v: f64, metres: f64) -> f64 {
    let noise = (v.abs() * metres).max(1.0) * 2.4e-7 / metres;
    let step = 10f64.powf(noise.log10().ceil());
    let r = (v / step).round() * step;
    // Dividing by the reciprocal gives the shortest decimal (0.1 instead of 0.1000…01).
    let r = if step < 1.0 { (v / step).round() / (1.0 / step).round() } else { r };
    if r.is_finite() { r } else { v }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Input3d {
    /// Another command runs (none: the last one ended).
    pub fn command_changed(&mut self, running: Option<&str>) {
        // Pulling a grip set up its plane when it started.
        if running != Some("grip") {
            (self.plane, self.given, self.grip) = (None, None, false);
        }
    }
    pub fn cancel_window(&mut self) -> bool {
        self.window.take().is_some()
    }
}

impl<R: Renderer> Facade<R> {
    pub(crate) fn in3d(&self) -> bool {
        crate::view3d::showing(&self.session)
    }

    /// Height of the plane points are given in, metres.
    fn plane(&self) -> f64 {
        self.view3d.input.plane.unwrap_or_else(|| self.level_height())
    }

    fn level_height(&self) -> f64 {
        self.session.doc().map_or(0.0, |d| level(d).elevation * self.view3d.metres)
    }

    fn on_plane(&self, px: [f64; 2], z: f64) -> Option<Vec3> {
        let r = self.view3d.view.ray(px);
        let t = (z - r.origin.z) / r.dir.z;
        // The sky, or so flat along the plane that a pixel is a street.
        (r.dir.z.abs() > 1e-4 && t > 0.0 && t < MAX_REACH).then(|| r.origin + r.dir * t)
    }

    fn snap_modes(&self, shift: bool) -> SnapModes {
        let m = self.session.settings.osmode;
        if m & mode::OFF != 0 || shift {
            return SnapModes { vertex: false, midpoint: false, edge: false, face: false };
        }
        let on = |bits: u32| m & bits != 0;
        SnapModes { vertex: on(mode::END | mode::INT), midpoint: on(mode::MID), edge: on(mode::NEA), face: false }
    }

    /// The point the cursor gives at `prompt` (none: what it points at).
    fn aim(&self, px: [f64; 2], prompt: Option<&engine::Prompt>, shift: bool) -> Option<Aim> {
        let view = &self.view3d.view;
        let (hit, base) = (view.pick(px), prompt.and_then(|q| q.base));
        let reach = self.session.settings.aperture.max(if self.session.touch_pointer { TOUCH_REACH } else { 0.0 });
        if prompt.is_some_and(engine::pointmod::accepts)
            && let Some(s) = view.snap(px, reach, self.snap_modes(shift))
        {
            return Some(Aim { at: s.point, snap: Some(s), hit, level: true });
        }
        let Some(b) = base else {
            return match hit {
                Some(h) => Some(Aim { at: h.point, snap: None, hit, level: h.normal.z > LEVEL_SURFACE }),
                None => self.on_plane(px, self.plane()).map(|at| Aim { at, snap: None, hit, level: false }),
            };
        };
        // From the second point on the cursor slides in the plane of the first.
        let (z, k) = (self.plane(), self.view3d.metres);
        let from = Vec3::new(b.x * k, b.y * k, z);
        let mut at = self.on_plane(px, z).unwrap_or_else(|| view.camera().point_at(px, Some(from)));
        if self.session.settings.orthomode != shift && !prompt.is_some_and(|q| q.corner) {
            if (at.x - from.x).abs() >= (at.y - from.y).abs() { at.y = from.y } else { at.x = from.x }
        }
        at.is_finite().then_some(Aim { at, snap: None, hit, level: false })
    }

    /// The point of the plan under (or over) a point of the scene.
    fn plan_point(&self, at: Vec3) -> Vec2 {
        let k = self.view3d.metres;
        Vec2::new(tidy(at.x / k, k), tidy(at.y / k, k))
    }

    /// Answer a point prompt.
    fn give_point(&mut self, aim: Aim, prompt: &engine::Prompt) {
        let k = self.view3d.metres;
        if prompt.base.is_none() {
            let base = self.level_height() / k;
            let z = if aim.level { tidy(aim.at.z / k, k) } else { base };
            let now = self.view3d.input.given.unwrap_or(base);
            if (z - now).abs() * k > 1e-4 && prompt.keywords.iter().any(|w| w == "Elevation") {
                let r = self.session.input(engine::Input::Keyword("Elevation".into()));
                let r = r.and_then(|()| self.session.input(engine::Input::Text(format!("{z}"))));
                if r.is_err() {
                    return self.report(r);
                }
                self.view3d.input.given = Some(z);
            }
            self.view3d.input.plane = Some(if aim.level { aim.at.z } else { base * k });
        }
        let at = self.plan_point(aim.at);
        self.session.cursor = at;
        let r = self.session.input(engine::Input::Point(at));
        self.report(r);
    }

    /// The grip under a pixel (no command running).
    fn grip3d(&self, px: [f64; 2]) -> Option<GripHit> {
        if self.session.prompting() {
            return None;
        }
        let size = f64::from(self.session.settings.gripsize as f32);
        let reach = if self.session.touch_pointer { size.max(TOUCH_REACH) } else { size + 2.0 };
        let mut best: Option<(f64, GripHit)> = None;
        for (at, handle, index, plan) in self.grips3d() {
            let Some((q, _)) = self.view3d.view.camera().project(at) else { continue };
            let d = dist(q, px);
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, GripHit::Object { handle, index, at: plan }));
            }
        }
        best.map(|b| b.1)
    }

    /// The grips of the selected objects, at the foot of each.
    fn grips3d(&self) -> Vec<(Vec3, Handle, usize, Vec2)> {
        let (s, k) = (&self.session, self.view3d.metres);
        let sel = s.selection();
        if sel.is_empty() || !s.shows_grips(sel.len()) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for h in sel.iter().take(overlay::MAX_GRIP_OBJECTS) {
            let Some((lo, _)) = self.view3d.view.bounds_of(&[*h]) else { continue };
            for (i, g) in s.grips_of(*h).unwrap_or_default().into_iter().enumerate() {
                out.push((Vec3::new(g.x * k, g.y * k, lo.z), *h, i, g));
                if out.len() >= overlay::MAX_GRIPS {
                    return out;
                }
            }
        }
        out
    }

    /// Start a drag that moves the camera.
    fn grab(&mut self, px: [f64; 2], m: p::Modifiers) {
        let at = self.view3d.view.pick(px).map(|h| h.point);
        let i = &mut self.view3d.input;
        i.last = px;
        i.drag = Some(if self.view3d.walking {
            Drag3d::Look
        } else if m.shift {
            Drag3d::Pan(at)
        } else if m.ctrl {
            Drag3d::Zoom(at, px)
        } else {
            Drag3d::Orbit(at)
        });
    }

    /// The camera follows the pointer. Nothing happens without a drag.
    fn drag3d(&mut self, px: [f64; 2]) {
        let Some(d) = self.view3d.input.drag else { return };
        let last = std::mem::replace(&mut self.view3d.input.last, px);
        let (dx, dy) = (px[0] - last[0], px[1] - last[1]);
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let c = self.view3d.view.camera_mut();
        let canvas = c.canvas();
        // Across the shorter side of the canvas: half a turn.
        let turn = std::f64::consts::PI / canvas.css_width.min(canvas.css_height).max(100.0);
        match d {
            // The model turns with the hand.
            Drag3d::Orbit(at) => c.orbit(-dx * turn, dy * turn, at),
            Drag3d::Pan(at) => c.pan(dx, dy, at),
            Drag3d::Zoom(at, from) => c.zoom((-dy * 0.01).exp(), from, at),
            Drag3d::Look => c.look(dx * turn * 0.5, -dy * turn * 0.5),
        }
        self.view3d.store(&mut self.session);
    }

    /// A click (not on a grip) at a pixel.
    fn click3d(&mut self, px: [f64; 2], shift: bool) {
        if let Some(a) = self.view3d.input.window.take() {
            return self.take_window(a, px, shift);
        }
        let prompt = self.session.current_prompt();
        if self.session.prompting() && !prompt.as_ref().is_some_and(|q| q.accept.select) {
            let Some(q) = prompt.filter(engine::pointmod::accepts) else { return };
            match self.aim(px, Some(&q), shift) {
                Some(a) => self.give_point(a, &q),
                None => {
                    self.report(Err(engine::EngineError::Other("There is nothing there to put a point on: click the model or the ground.".into())))
                }
            }
            return;
        }
        match self.view3d.view.pick(px) {
            Some(h) => {
                let r = self.session.pick_cycled(h.handle, shift);
                self.report(r);
            }
            None => self.view3d.input.window = Some(px),
        }
    }

    /// Select what a window takes: with its second corner on the left also what it touches.
    fn take_window(&mut self, a: [f64; 2], b: [f64; 2], shift: bool) {
        let hs = self.view3d.view.pick_window(a, b, b[0] < a[0]);
        if self.session.prompting() {
            if !hs.is_empty() {
                let r = self.session.input(engine::Input::Pick(hs));
                self.report(r);
            }
            return;
        }
        let pickadd = self.session.settings.pickadd;
        let mut sel = if pickadd || shift { self.session.selection() } else { Vec::new() };
        if shift && pickadd {
            let gone: std::collections::HashSet<Handle> = hs.into_iter().collect();
            sel.retain(|h| !gone.contains(h));
        } else {
            let had: std::collections::HashSet<Handle> = sel.iter().copied().collect();
            sel.extend(hs.into_iter().filter(|h| !had.contains(h)));
        }
        self.session.set_selection(sel);
    }

    pub(crate) fn pointer3d(&mut self, e: &p::PointerEvent) -> Fallible<()> {
        let px = [finite(e.x, "x")?, finite(e.y, "y")?];
        finite(e.time, "time")?;
        self.view3d.sync(&mut self.session, None);
        let touch = e.pointer == Some(p::PointerType::Touch);
        (self.session.ctrl_down, self.session.touch_pointer) = (e.modifiers.ctrl, touch);
        if touch {
            return self.finger(e, px);
        }
        let shift = e.modifiers.shift;
        match (e.kind, e.button) {
            (p::PointerKind::Leave, _) => {
                self.drag3d(px);
                let i = &mut self.view3d.input;
                (i.drag, i.hovered) = (None, None);
                self.view3d.view.set_over(Over3d::default());
                return Ok(());
            }
            (p::PointerKind::Move, _) if self.view3d.input.drag.is_some() => {
                self.drag3d(px);
                self.mark3d(px, shift, false);
                return Ok(());
            }
            (p::PointerKind::Down, 1) => {
                if self.double_middle(e) {
                    self.view3d.input.drag = None;
                    self.view3d.fit();
                    return Ok(());
                }
                self.grab(px, e.modifiers);
                return Ok(());
            }
            (p::PointerKind::Up, 1) => {
                self.drag3d(px);
                self.view3d.input.drag = None;
            }
            (p::PointerKind::Down, 2) => {
                if self.session.prompting() {
                    let r = self.session.input(engine::Input::Enter);
                    self.report(r);
                }
                return Ok(());
            }
            (p::PointerKind::Down, 0) if self.view3d.walking && !self.session.prompting() => {
                // The primary button looks around too; without moving it picks.
                self.grab(px, p::Modifiers::default());
                self.view3d.input.press = Some(px);
                return Ok(());
            }
            (p::PointerKind::Down, 0) => {
                let i = &mut self.view3d.input;
                (i.press, i.grip) = (Some(px), false);
                self.press3d(px, shift);
            }
            (p::PointerKind::Up, 0) => {
                self.drag3d(px);
                let looked = self.view3d.input.drag.take().is_some();
                let press = self.view3d.input.press.take();
                let dragged = press.is_some_and(|a| dist(a, px) > CLICK_SLOP);
                if looked {
                    if !dragged {
                        self.click3d(px, shift);
                        self.view3d.input.window = None;
                    }
                } else {
                    self.release3d(px, shift, dragged);
                }
            }
            _ => {}
        }
        self.mark3d(px, shift, true);
        Ok(())
    }

    /// The primary button went down.
    fn press3d(&mut self, px: [f64; 2], shift: bool) {
        if self.view3d.input.window.is_none()
            && let Some(hit) = self.grip3d(px)
        {
            if let GripHit::Object { handle, .. } = hit {
                self.view3d.input.plane = self.view3d.view.bounds_of(&[handle]).map(|b| b.0.z);
            }
            let plane = self.view3d.input.plane;
            let r = self.session.start_grip(hit);
            self.view3d.input.grip = r.is_ok();
            self.view3d.input.plane = plane;
            return self.report(r);
        }
        self.click3d(px, shift);
    }

    /// The primary button went up: the end of a window or of a grip pulled along.
    fn release3d(&mut self, px: [f64; 2], shift: bool, dragged: bool) {
        let grip = std::mem::take(&mut self.view3d.input.grip);
        if !dragged {
            return;
        }
        let pulled = grip && self.session.running.as_ref().is_some_and(|r| r.id == "grip");
        if pulled || (self.view3d.input.window.is_some() && self.session.settings.pickdrag) {
            self.click3d(px, shift);
        }
    }

    /// A finger: one turns the view (or taps), two slide and pinch.
    fn finger(&mut self, e: &p::PointerEvent, px: [f64; 2]) -> Fallible<()> {
        let id = e.pointer_id.unwrap_or(0);
        let shift = e.modifiers.shift;
        match e.kind {
            p::PointerKind::Down => {
                let i = &mut self.view3d.input;
                i.touches.retain(|t| t.0 != id);
                if i.touches.len() < MAX_TOUCHES {
                    i.touches.push((id, px));
                }
                i.last = px;
                (i.press, i.drag) = (if i.touches.len() == 1 { Some(px) } else { None }, None);
            }
            p::PointerKind::Move => {
                let before = self.view3d.input.touches.clone();
                match self.view3d.input.touches.iter_mut().find(|t| t.0 == id) {
                    Some(t) => t.1 = px,
                    None => return Ok(()),
                }
                if let ([a0, b0, ..], [a1, b1, ..]) = (before.as_slice(), self.view3d.input.touches.as_slice()) {
                    let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    let (m0, m1) = (mid(a0.1, b0.1), mid(a1.1, b1.1));
                    let (d0, d1) = (dist(a0.1, b0.1), dist(a1.1, b1.1));
                    let at = match self.view3d.input.drag {
                        Some(Drag3d::Pan(at)) => at,
                        _ => self.view3d.view.pick(m0).map(|h| h.point),
                    };
                    self.view3d.input.drag = Some(Drag3d::Pan(at));
                    let c = self.view3d.view.camera_mut();
                    c.pan(m1[0] - m0[0], m1[1] - m0[1], at);
                    if d0 > 8.0 && d1 > 8.0 {
                        c.zoom((d1 / d0).clamp(0.2, 5.0), m1, at);
                    }
                    self.view3d.store(&mut self.session);
                    return Ok(());
                }
                if self.view3d.input.drag.is_some() {
                    self.drag3d(px);
                } else if let Some(a) = self.view3d.input.press.filter(|a| dist(*a, px) > CLICK_SLOP * 2.0) {
                    self.view3d.input.press = None;
                    self.grab(a, p::Modifiers::default());
                    self.view3d.input.last = px;
                }
            }
            p::PointerKind::Up | p::PointerKind::Leave => {
                let i = &mut self.view3d.input;
                i.touches.retain(|t| t.0 != id);
                i.drag = None;
                // The finger left goes on turning the view from where it is.
                if let Some(t) = i.touches.first() {
                    i.last = t.1;
                    i.press = Some(t.1);
                } else if let Some(a) = i.press.take()
                    && e.kind == p::PointerKind::Up
                {
                    self.press3d(a, shift);
                    self.view3d.input.grip = false;
                    // A tap on nothing clears no window behind it: windows need a mouse.
                    self.view3d.input.window = None;
                    self.mark3d(a, shift, true);
                }
            }
        }
        Ok(())
    }

    /// What the cursor shows: the crosshair, the snap marker, the rubber band, the grips, and what
    /// it is over.
    fn mark3d(&mut self, px: [f64; 2], shift: bool, aim: bool) {
        let settings = &self.session.settings;
        let prompt = self.session.current_prompt();
        let picks = self.session.picking_objects();
        let mut over = Over3d {
            pointer: (!self.session.touch_pointer).then_some(px),
            arm: (self.view3d.view.camera().canvas().css_height * settings.cursorsize / 100.0) as f32,
            pickbox: if picks { overlay::pickbox_half(settings.pickbox) } else { None },
            grip: (settings.gripsize as f32).clamp(1.0, 64.0),
            ..Over3d::default()
        };
        if let Some(a) = self.view3d.input.window {
            over.window = Some((a, px));
            over.window_fill = overlay::selection_area_fill(settings, px[0] < a[0]);
        }
        let hot = prompt.as_ref().filter(|_| self.session.running.as_ref().is_some_and(|r| r.id == "grip")).and_then(|q| q.base);
        if !self.session.prompting() || hot.is_some() {
            for (at, _, _, plan) in self.grips3d() {
                let near = self.view3d.view.camera().project(at).is_some_and(|q| dist(q.0, px) <= f64::from(over.grip) + 2.0);
                let state = if hot.is_some_and(|b| b.dist(plan) * self.view3d.metres < 1e-4) {
                    GripState::Hot
                } else if near {
                    GripState::Hover
                } else {
                    GripState::Cold
                };
                over.grips.push((at, state));
            }
        }
        let found = if aim { self.aim(px, prompt.as_ref(), shift) } else { None };
        if aim {
            let hovers = self.session.previews_selection() && over.window.is_none();
            self.view3d.input.hovered = found.filter(|_| hovers).and_then(|a| a.hit).map(|h| h.handle);
        }
        if let Some(a) = found {
            let at = self.plan_point(a.at);
            self.session.cursor = at;
            if let Some(s) = a.snap {
                over.snap = Some((s.point, s.kind));
            }
            if self.session.prompting() {
                // The plane the first point would set.
                let z = match &prompt {
                    Some(q) if q.base.is_none() => {
                        if a.level {
                            a.at.z
                        } else {
                            self.plane()
                        }
                    }
                    _ => self.plane(),
                };
                over.lines = self.rubber_band(at, z);
            }
            self.cursor = Some(self.cursor3d(a, at));
        }
        self.view3d.view.set_over(over);
        self.view3d.view.highlight(&self.session.selection(), self.view3d.input.hovered);
    }

    fn cursor3d(&self, a: Aim, at: Vec2) -> p::Cursor {
        let k = self.view3d.metres;
        let name = |s: &Snap3d| match s.kind {
            SnapKind::Vertex => (mode::END, "Endpoint"),
            SnapKind::Midpoint => (mode::MID, "Midpoint"),
            SnapKind::Edge | SnapKind::Face => (mode::NEA, "Nearest"),
        };
        p::Cursor {
            world: map::point(at),
            snapped: map::point(at),
            snap: a.snap.as_ref().map(|s| p::SnapInfo { point: map::point(at), mode: name(s).0, name: name(s).1.into() }),
            tracking: false,
            wait: false,
            track: None,
            grip: None,
            cycling: false,
            point3d: Some(p::Point3 { x: at.x, y: at.y, z: tidy(a.at.z / k, k) }),
            hovered: self.view3d.input.hovered.and_then(|h| self.candidates(vec![h]).pop()),
        }
    }

    /// The running command's preview at the point `at`, as lines at height `z` (metres), and the
    /// feature lines of what it moves.
    fn rubber_band(&self, at: Vec2, z: f64) -> Vec<[Vec3; 2]> {
        let (s, k) = (&self.session, self.view3d.metres);
        let mut out = Vec::new();
        let mut entities = s.preview(at);
        if let Some((d, extra)) = s.drag(at) {
            entities.extend(extra);
            if !d.clipboard {
                let m = d.matrix;
                let to = |v: Vec3| {
                    let q = m.apply(Vec2::new(v.x / k, v.y / k));
                    Vec3::new(q.x * k, q.y * k, v.z)
                };
                out.extend(self.view3d.view.edges_of(&d.handles, MAX_GHOST_LINES).into_iter().map(|e| e.map(to)));
            }
        }
        let Ok(d) = s.doc() else { return out };
        if entities.is_empty() {
            return out;
        }
        let c = self.view3d.view.camera();
        let depth = c.depth(Vec3::new(at.x * k, at.y * k, z)).abs().max(0.1);
        let o = engine::render::Options { tolerance: (c.pixel_size(depth) * 0.5 / k).max(1e-9), fill: false, ..Default::default() };
        let list = engine::render::build_entities(d, &entities, &o);
        let lift = |v: &Vec2| Vec3::new(v.x * k, v.y * k, z);
        for q in &list.prims {
            let points = list.points(q);
            match q.kind {
                engine::render::Kind::Polyline => out.extend(points.windows(2).filter_map(|w| Some([lift(w.first()?), lift(w.last()?)]))),
                engine::render::Kind::Tris => {
                    out.extend(points.as_chunks::<3>().0.iter().flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]]).map(|[a, b]| [lift(a), lift(b)]))
                }
                _ => {}
            }
            if out.len() >= MAX_OVER_LINES {
                out.truncate(MAX_OVER_LINES);
                break;
            }
        }
        out
    }

    /// The objects one behind the other under the cursor, nearest first.
    pub(crate) fn candidates3d(&mut self) -> Vec<Handle> {
        self.view3d.sync(&mut self.session, None);
        match self.view3d.view.over().pointer {
            Some(px) if self.session.picking_objects() => self.view3d.view.pick_all(px, 50).into_iter().map(|h| h.handle).collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn wheel3d(&mut self, px: [f64; 2], pixels: f64) {
        self.view3d.sync(&mut self.session, None);
        let factor = self.session.wheel_zoom_factor(-pixels);
        if self.view3d.walking {
            let forward = if factor > 1.0 { 1.0 } else { -1.0 };
            self.view3d.view.walk(bidcad_render_gpu::view3d::WalkInput { forward, speed: 1.5, ..Default::default() }, WHEEL_STEP);
        } else {
            let at = self.view3d.view.pick(px).map(|h| h.point).or_else(|| self.on_plane(px, self.level_height()).filter(|q| self.near(*q)));
            self.view3d.view.camera_mut().zoom(factor, px, at);
        }
        self.view3d.store(&mut self.session);
    }

    /// Whether a point of the ground is about as far as what the view looks at (zooming to the
    /// horizon would throw the camera there).
    fn near(&self, at: Vec3) -> bool {
        let c = self.view3d.view.camera();
        (at - c.eye()).len() < c.pose().distance * 3.0
    }

    /// A key in the 3D view. True when it was for walking.
    pub(crate) fn key3d(&mut self, e: &p::KeyEvent) -> bool {
        let down = e.kind == p::KeyKind::Down;
        let m = e.modifiers;
        if !self.view3d.walking {
            return false;
        }
        if e.key == "Shift" {
            self.view3d.running = down;
            return true;
        }
        // By position, so WASD is the same place on every keyboard.
        let bit = match e.code.as_str() {
            "KeyW" | "ArrowUp" => keys::FORWARD,
            "KeyS" | "ArrowDown" => keys::BACK,
            "KeyA" | "ArrowLeft" => keys::LEFT,
            "KeyD" | "ArrowRight" => keys::RIGHT,
            "KeyE" | "PageUp" => keys::UP,
            "KeyQ" | "PageDown" => keys::DOWN,
            "Escape" if down && !self.session.prompting() => {
                self.view3d.stop_walking();
                return true;
            }
            _ => return false,
        };
        if down && (m.ctrl || m.alt || m.meta) {
            return false;
        }
        self.view3d.running = m.shift;
        if down {
            self.view3d.held |= bit
        } else {
            self.view3d.held &= !bit
        }
        true
    }
}
