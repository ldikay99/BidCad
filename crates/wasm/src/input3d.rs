//! Pointer, wheel and keyboard in the 3D view.
//!
//! - Dragging with the primary button turns the model around the point grabbed (or does what
//!   [`p::Tool3d`] says), with the secondary button it slides. Shift with the primary button draws
//!   a selection window. Commands get clicks; dragging moves the view for them too.
//! - Middle drag turns; with Shift it slides, with Ctrl it comes closer; a double middle click
//!   shows everything. The wheel zooms to what is under the cursor, two fingers on a trackpad slide.
//! - Arrows turn, with Shift they slide; `+` and `-` zoom, Home shows everything, F the selection.
//! - A finger turns, two slide and pinch, a tap clicks.
//! - While walking, dragging and two fingers look around, keys move, a click goes to the place or
//!   through the door it points at, on a wall or a thing as near to it as one gets, a double click
//!   in front of a thing, and the wheel makes faster. Ctrl or Shift with a click selects.
//! - What opens or is switched does so with a double click, on foot with one click or the key E when
//!   it is within reach; with Shift all leaves of it.
//! - A press decides nothing until the pointer moves or the button comes up: a click picks what it
//!   hits, a second one soon after goes there. At a point prompt it gives a point: a corner, midpoint or edge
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
use serde_json::json;

use crate::facade::{CLICK_SLOP, DOUBLE_CLICK_MS, Facade, finite};
use crate::hands3d::{REACH, Under};
use crate::render::Renderer;
use crate::view3d::{keys, level, nav};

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
/// How much of the picture's width a drag of that width turns the head, on foot: a bit more than all.
const HAND: f64 = 1.5;
/// Turning by two fingers, radians a pixel.
const TWO_FINGERS: f64 = 0.0035;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drag3d {
    Orbit(Vec3),
    Pan(Vec3),
    /// Closer and farther, to the point grabbed at that pixel.
    Zoom(Vec3, [f64; 2]),
    Look,
}

/// What the pointer is doing in the 3D view.
#[derive(Clone, Debug, Default)]
pub(crate) struct Input3d {
    pub drag: Option<Drag3d>,
    /// The button that holds the drag.
    by: i16,
    last: [f64; 2],
    /// Where the primary button (or the finger) went down.
    press: Option<[f64; 2]>,
    /// That press may still become a click or a drag.
    waits: bool,
    /// Where the secondary button went down, until the view slides with it.
    second: Option<[f64; 2]>,
    /// Where the pointer is; none outside the canvas and for fingers.
    pub at: Option<[f64; 2]>,
    /// The last click with nothing running: when, and where.
    clicked: Option<(f64, [f64; 2])>,
    /// What was selected before it.
    pub(crate) had: Vec<Handle>,
    /// Something else may be under a pointer at rest: a leaf went by, or a new scene came.
    pub again: bool,
    /// The host shows something about what the pointer is on.
    pub told: bool,
    /// The first corner of a selection window.
    window: Option<[f64; 2]>,
    /// The window ends where the button comes up, not at a second click.
    pulled: bool,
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
pub(crate) struct Aim {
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
    /// Whether a click here would be the second of a double click.
    pub(crate) fn pairs(&self, px: [f64; 2], time: f64) -> bool {
        // Events without a time (0) never pair up.
        self.clicked.is_some_and(|(t, at)| t > 0.0 && (0.0..=DOUBLE_CLICK_MS).contains(&(time - t)) && dist(at, px) <= CLICK_SLOP)
    }

    /// Another command runs (none: the last one ended).
    pub fn command_changed(&mut self, running: Option<&str>) {
        // Pulling a grip set up its plane when it started.
        if running != Some("grip") {
            (self.plane, self.given, self.grip) = (None, None, false);
        }
    }
    /// Drags and windows end where they are, and the pointer is elsewhere. What the running command
    /// was given stays.
    pub fn let_go(&mut self) {
        let (plane, given) = (self.plane, self.given);
        *self = Input3d { plane, given, ..Input3d::default() };
    }
    /// No selection window is drawn.
    pub fn window_free(&self) -> bool {
        self.window.is_none()
    }
    /// A button is down, or a window is drawn.
    pub fn busy(&self) -> bool {
        self.drag.is_some() || self.press.is_some() || self.second.is_some() || self.window.is_some()
    }
    pub fn cancel_window(&mut self) -> bool {
        self.window.take().is_some()
    }
}

impl<R: Renderer> Facade<R> {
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
    pub(crate) fn grip3d(&self, px: [f64; 2]) -> Option<GripHit> {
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
    pub(crate) fn grips3d(&self) -> Vec<(Vec3, Handle, usize, Vec2)> {
        let (s, k) = (&self.session, self.view3d.metres);
        let sel = s.selection();
        if sel.is_empty() || !s.shows_grips(sel.len()) || self.view3d.hold.pulls() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for h in sel.iter().take(overlay::MAX_GRIP_OBJECTS) {
            let Some((lo, _)) = self.view3d.view.bounds_of(&[*h]) else { continue };
            for (i, g) in s.grips_of(*h).unwrap_or_default().into_iter().enumerate() {
                let at = Vec3::new(g.x * k, g.y * k, lo.z);
                // The handle has the place.
                if !s.prompting() && self.view3d.view.mark_at(at).is_some_and(|q| self.view3d.under_handle(q)) {
                    continue;
                }
                out.push((at, *h, i, g));
                if out.len() >= overlay::MAX_GRIPS {
                    return out;
                }
            }
        }
        out
    }

    /// Start a drag that moves the camera (never one that draws a window).
    fn grab(&mut self, px: [f64; 2], tool: p::Tool3d) {
        let at = self.view3d.grabbed(px, self.level_height());
        let i = &mut self.view3d.input;
        i.last = px;
        i.drag = Some(match tool {
            _ if self.view3d.walking => Drag3d::Look,
            p::Tool3d::Slide => Drag3d::Pan(at),
            p::Tool3d::Zoom => Drag3d::Zoom(at, px),
            p::Tool3d::Turn | p::Tool3d::Select => Drag3d::Orbit(at),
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
        let canvas = self.view3d.view.camera().canvas();
        // Across the shorter side of the canvas: half a turn.
        let turn = std::f64::consts::PI / canvas.css_width.min(canvas.css_height).max(100.0);
        let speed = self.view3d.movement;
        match d {
            // The model turns with the hand.
            Drag3d::Orbit(at) => self.view3d.turn_about(-dx * turn * speed.turn, dy * turn * speed.turn, at),
            Drag3d::Pan(at) => self.view3d.slide(dx * speed.slide, dy * speed.slide, at),
            Drag3d::Zoom(at, from) => self.view3d.zoom((-dy * 0.01 * speed.zoom).exp(), from, at),
            Drag3d::Look => {
                // The hand pulls the picture, or turns the head.
                let k = 2.0 * self.view3d.view.camera().half_tangents().0 / canvas.css_width.max(1.0);
                let k = k * HAND * speed.look * if speed.look_back { -1.0 } else { 1.0 };
                self.view3d.look_around(-dx * k, dy * k);
            }
        }
        self.view3d.store(&mut self.session);
    }

    /// Whether clicks pick objects: nothing runs, or a command asks for objects.
    fn selects(&self) -> bool {
        !self.session.prompting() || self.session.current_prompt().is_some_and(|q| q.accept.select)
    }

    /// The primary button moved away from where it went down: a window or the tool's drag.
    fn begin3d(&mut self, from: [f64; 2], shift: bool) {
        let tool = self.view3d.tool;
        let windows = !self.view3d.walking && self.selects() && (shift || tool == p::Tool3d::Select);
        let i = &mut self.view3d.input;
        (i.waits, i.clicked) = (false, None);
        (i.window, i.pulled) = (windows.then_some(from), windows);
        if !windows {
            self.grab(from, tool);
            self.view3d.input.by = 0;
        }
    }

    /// Whether a click at `px` is the second of a double click; the first is kept.
    pub(crate) fn double3d(&mut self, px: [f64; 2], time: f64) -> bool {
        let i = &mut self.view3d.input;
        let double = i.pairs(px, time);
        i.clicked = (!double).then_some((time, px));
        double
    }

    /// A click (not on a grip) at a pixel.
    fn click3d(&mut self, px: [f64; 2], shift: bool) {
        // Whoever answers a command here goes on here.
        self.activate(p::Half3d::Model);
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
                self.view3d.note_opening(&self.session, h.handle, h.point);
                self.report(r);
            }
            // With the Select tool, and while a command asks for objects, two clicks make a window.
            None if self.session.prompting() || (self.view3d.tool == p::Tool3d::Select && !self.view3d.walking) => {
                (self.view3d.input.window, self.view3d.input.pulled) = (Some(px), false);
            }
            None if !shift => {
                self.session.set_selection(Vec::new());
                self.no_keys();
            }
            None => {}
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
        if self.view3d.input.drag.is_none() && self.view3d.input.touches.is_empty() {
            let held = self.view3d.cams.held() || self.view3d.hold.held();
            let first = self.view3d.hold.held() || (e.kind == p::PointerKind::Down && self.handle_first(px, touch, e.modifiers.alt, None));
            if (!first && self.pointer_on_cameras(e, true)) || self.pointer_on_handle(e, px, None) {
                return Ok(());
            }
            if held && e.kind == p::PointerKind::Up {
                // A click on the way or on the handle that is for what is behind it.
                self.click_or_go(px, e.modifiers.shift, e.time);
                return Ok(());
            }
        }
        if touch {
            return self.finger(e, px);
        }
        let shift = e.modifiers.shift;
        self.view3d.input.at = (e.kind != p::PointerKind::Leave).then_some(px);
        match (e.kind, e.button) {
            (p::PointerKind::Leave, _) => {
                self.drag3d(px);
                let i = &mut self.view3d.input;
                (i.drag, i.hovered, i.press, i.waits, i.second) = (None, None, None, false, None);
                self.view3d.view.set_over(Over3d::default());
                self.view3d.view.highlight(&self.session.selection(), None);
                self.view3d.view.light_up(Vec::new());
                return Ok(());
            }
            (p::PointerKind::Move, _) => {
                let i = &mut self.view3d.input;
                let far = |a: &[f64; 2]| dist(*a, px) > CLICK_SLOP;
                if i.drag.is_none() {
                    if let Some(a) = i.press.filter(far).filter(|_| i.waits) {
                        self.begin3d(a, shift);
                    } else if let Some(a) = i.second.filter(far) {
                        i.second = None;
                        self.grab(a, p::Tool3d::Slide);
                        self.view3d.input.by = 2;
                    }
                }
                if self.view3d.input.drag.is_some() {
                    self.drag3d(px);
                    self.mark3d(px, shift, false);
                    return Ok(());
                }
            }
            // Another button while one drags changes nothing. The same one again: its release got lost.
            (p::PointerKind::Down, b) if self.view3d.input.drag.is_some() && b != self.view3d.input.by => return Ok(()),
            (p::PointerKind::Down, 1) => {
                if self.double_middle(e) {
                    self.view3d.fit();
                    return Ok(());
                }
                self.grab(
                    px,
                    if shift {
                        p::Tool3d::Slide
                    } else if e.modifiers.ctrl {
                        p::Tool3d::Zoom
                    } else {
                        p::Tool3d::Turn
                    },
                );
                self.view3d.input.by = 1;
                return Ok(());
            }
            // A click of the secondary button is Enter or a menu: the host knows which.
            (p::PointerKind::Down, 2) => {
                self.view3d.input.second = Some(px);
                return Ok(());
            }
            (p::PointerKind::Up, button @ (1 | 2)) => {
                // The last moves may have been left out: the release carries the position.
                let second = self.view3d.input.second.take_if(|_| button == 2);
                if let Some(a) = second.filter(|a| dist(*a, px) > CLICK_SLOP && self.view3d.input.drag.is_none()) {
                    self.grab(a, p::Tool3d::Slide);
                    self.view3d.input.by = 2;
                }
                if self.view3d.input.by == button {
                    self.drag3d(px);
                    self.view3d.input.drag = None;
                }
            }
            (p::PointerKind::Down, 0) => {
                let i = &mut self.view3d.input;
                (i.press, i.waits, i.grip) = (Some(px), true, false);
                // The first click on a door shows the grips of its wall: the second is not for them.
                let opens = self.view3d.input.pairs(px, e.time) && self.hand3d(px).is_some();
                if !opens && self.grip_pressed(px) {
                    self.view3d.input.waits = false;
                }
            }
            (p::PointerKind::Up, 0) => self.release3d(px, shift, e.time),
            _ => {}
        }
        self.mark3d(px, shift, true);
        Ok(())
    }

    /// The primary button went down on a grip: it turns hot. False without one there.
    fn grip_pressed(&mut self, px: [f64; 2]) -> bool {
        let Some(hit) = self.grip3d(px).filter(|_| self.view3d.input.window.is_none() && !self.view3d.walking) else { return false };
        if let GripHit::Object { handle, .. } = hit {
            self.view3d.input.plane = self.view3d.view.bounds_of(&[handle]).map(|b| b.0.z);
        }
        let plane = self.view3d.input.plane;
        let r = self.session.start_grip(hit);
        self.view3d.input.grip = r.is_ok();
        self.view3d.input.plane = plane;
        self.report(r);
        true
    }

    /// What opens at a pixel; on foot only within reach.
    fn hand3d(&self, px: [f64; 2]) -> Option<Under> {
        let selects = self.view3d.walking && self.session.ctrl_down;
        if selects || self.session.prompting() || self.view3d.input.window.is_some() {
            return None;
        }
        let view = &self.view3d.view;
        let hit = view.pick(px).filter(|h| !self.view3d.walking || h.distance <= REACH)?;
        self.view3d.hands.under(view, &hit, view.ray(px))
    }

    /// Open or close it. Somebody who walks looks around: the drawing stays as it is for them.
    fn use3d(&mut self, u: Under, all: bool) {
        self.activate(p::Half3d::Model);
        if self.view3d.walking {
            return self.view3d.take_in_hand(u, all);
        }
        let ask = json!({ "object": u.handle.hex(), "part": u.mover, "all": all });
        let r = self.session.execute("model3d.open", &ask).map(|_| ());
        self.report(r);
    }

    /// A click; the second of a double click with nothing running goes to what it hits.
    fn click_or_go(&mut self, a: [f64; 2], shift: bool, time: f64) {
        let free = !self.session.prompting() && self.view3d.input.window.is_none();
        let (idle, double) = (free && !shift, free && self.double3d(a, time));
        // On foot the first click does it, and the second one goes there.
        if double != self.view3d.walking
            && let Some(u) = self.hand3d(a)
        {
            if double {
                // The first click selected the wall: opening its door selects nothing.
                let had = std::mem::take(&mut self.view3d.input.had);
                self.session.set_selection(had);
            }
            return self.use3d(u, shift);
        }
        if free && !double {
            self.view3d.input.had = self.session.selection();
        }
        if self.view3d.walking {
            if idle && !self.session.ctrl_down {
                self.view3d.click_walk(a, double);
                self.activate(p::Half3d::Model);
                return;
            }
        } else if idle
            && double
            && let Some(h) = self.view3d.view.pick(a)
        {
            return self.view3d.go_to(h.handle, h.point);
        }
        self.click3d(a, shift);
    }

    /// The primary button came up: a click where it went down, or the end of a drag.
    fn release3d(&mut self, px: [f64; 2], shift: bool, time: f64) {
        let i = &mut self.view3d.input;
        let (waits, grip) = (std::mem::take(&mut i.waits), std::mem::take(&mut i.grip));
        let Some(a) = i.press.take() else { return };
        let moved = dist(a, px) > CLICK_SLOP;
        if waits && moved {
            self.begin3d(a, shift);
        }
        self.drag3d(px);
        if self.view3d.input.drag.take().is_some() {
            return;
        }
        if waits && !moved {
            return self.click_or_go(a, shift, time);
        }
        if std::mem::take(&mut self.view3d.input.pulled) {
            if let Some(from) = self.view3d.input.window.take() {
                // Shift is what draws the window with the other tools: it takes nothing away there.
                self.take_window(from, px, shift && self.view3d.tool == p::Tool3d::Select);
            }
        } else if grip && moved && self.session.running.as_ref().is_some_and(|r| r.id == "grip") {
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
                        _ => self.view3d.grabbed(m0, self.level_height()),
                    };
                    self.view3d.input.drag = Some(Drag3d::Pan(at));
                    self.view3d.slide(m1[0] - m0[0], m1[1] - m0[1], at);
                    if d0 > 8.0 && d1 > 8.0 {
                        self.view3d.zoom((d1 / d0).clamp(0.2, 5.0), m1, at);
                    }
                    self.view3d.store(&mut self.session);
                    return Ok(());
                }
                if self.view3d.input.drag.is_some() {
                    self.drag3d(px);
                } else if let Some(a) = self.view3d.input.press.filter(|a| dist(*a, px) > CLICK_SLOP * 2.0) {
                    self.view3d.input.press = None;
                    self.grab(a, p::Tool3d::Turn);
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
                    if !self.grip_pressed(a) {
                        self.click_or_go(a, shift, e.time);
                    }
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
    pub(crate) fn mark3d(&mut self, px: [f64; 2], shift: bool, aim: bool) {
        self.view3d.note_handles(&self.session);
        let settings = &self.session.settings;
        let prompt = self.session.current_prompt();
        let picks = self.session.picking_objects();
        // The crosshair is for pointing: while the hand moves the view the host shows a hand.
        let points =
            self.view3d.input.drag.is_none() && (self.session.prompting() || (self.view3d.tool == p::Tool3d::Select && !self.view3d.walking));
        let mut over = Over3d {
            pointer: (points && !self.session.touch_pointer).then_some(px),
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
        over.lines = self.view3d.hold.ghost().to_vec();
        let found = if aim { self.aim(px, prompt.as_ref(), shift) } else { None };
        let hand = if aim && self.view3d.input.drag.is_none() { self.hand3d(px) } else { None };
        let mut lit = Vec::new();
        if aim {
            let hovers = self.session.previews_selection() && over.window.is_none();
            // On foot a click opens what is within reach or goes there, and does not pick what is there.
            let leads = !shift && !self.session.ctrl_down;
            let goes = self.view3d.walking && !self.session.prompting() && (leads || hand.is_some());
            if goes && hand.is_none() {
                self.view3d.mark_walk(px, &mut over);
            }
            // The leaf that will move lights up, and not all of the wall it is in.
            let whole = hovers && !goes && hand.is_none();
            self.view3d.input.hovered = found.filter(|_| whole).and_then(|a| a.hit).map(|h| h.handle);
            lit = hand.filter(|_| hovers).map(|u| self.view3d.hands.moves(&self.view3d.view, u, shift)).unwrap_or_default();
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
            self.cursor = Some(p::Cursor { hand: hand.and_then(|u| self.hint3d(u)), ..self.cursor3d(Some(a), at) });
            self.view3d.input.told = hand.is_some() || self.view3d.input.hovered.is_some();
        } else if std::mem::take(&mut self.view3d.input.told) {
            // Nothing is there, or the view turns: what was said of a thing is over.
            self.cursor = Some(self.cursor3d(None, self.session.cursor));
        }
        self.view3d.view.set_over(over);
        self.view3d.view.highlight(&self.session.selection(), self.view3d.input.hovered);
        self.view3d.view.light_up(lit);
    }

    /// Look once more at what a pointer at rest is on, when something moved under it.
    pub(crate) fn point_again(&mut self) {
        let i = &mut self.view3d.input;
        let rests = std::mem::take(&mut i.again) && i.drag.is_none() && i.press.is_none() && i.second.is_none() && i.window.is_none();
        if let Some(px) = i.at.filter(|_| rests && !self.session.prompting()) {
            self.mark3d(px, false, true);
        }
    }

    fn hint3d(&self, u: Under) -> Option<p::HandHint> {
        let (act, part) = self.view3d.hands.act(u)?;
        Some(p::HandHint { act, part: part.into(), near: self.view3d.walking })
    }

    pub(crate) fn cursor3d(&self, a: Option<Aim>, at: Vec2) -> p::Cursor {
        let k = self.view3d.metres;
        let name = |s: &Snap3d| match s.kind {
            SnapKind::Vertex => (mode::END, "Endpoint"),
            SnapKind::Midpoint => (mode::MID, "Midpoint"),
            SnapKind::Edge | SnapKind::Face => (mode::NEA, "Nearest"),
        };
        p::Cursor {
            world: map::point(at),
            snapped: map::point(at),
            snap: a.and_then(|a| a.snap).as_ref().map(|s| p::SnapInfo { point: map::point(at), mode: name(s).0, name: name(s).1.into() }),
            tracking: false,
            wait: false,
            track: None,
            grip: None,
            cycling: false,
            point3d: a.map(|a| p::Point3 { x: at.x, y: at.y, z: tidy(a.at.z / k, k) }),
            hovered: self.view3d.input.hovered.and_then(|h| self.candidates(vec![h]).pop()),
            hand: None,
            handle: self.told_handle(),
            picture: None,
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
        match self.view3d.input.at {
            Some(px) if self.session.picking_objects() => self.view3d.view.pick_all(px, 50).into_iter().map(|h| h.handle).collect(),
            _ => Vec::new(),
        }
    }

    /// The wheel (`pixels` of it) or two fingers on a trackpad.
    pub(crate) fn wheel3d(&mut self, e: &p::WheelEvent, px: [f64; 2], pixels: f64) {
        self.view3d.sync(&mut self.session, None);
        let factor = self.session.wheel_zoom_factor(-pixels);
        // A pinch comes with Ctrl.
        let slides = e.trackpad && !e.modifiers.ctrl;
        let speed = self.view3d.movement;
        let (dx, dy) = (e.delta_x.clamp(-400.0, 400.0), pixels.clamp(-400.0, 400.0));
        if self.view3d.walking {
            if slides {
                let k = TWO_FINGERS * speed.look * if speed.look_back { -1.0 } else { 1.0 };
                self.view3d.look_around(dx * k, -dy * k);
            } else if e.trackpad {
                self.view3d.stride_by(factor.ln() * 1.6);
            } else {
                self.view3d.change_pace(factor.clamp(0.8, 1.25));
            }
        } else {
            let at = self.view3d.grabbed(px, self.level_height());
            if slides && e.modifiers.shift {
                self.view3d.turn_about(dx * TWO_FINGERS * speed.turn, -dy * TWO_FINGERS * speed.turn, at);
            } else if slides {
                // The model follows the fingers.
                self.view3d.slide(-e.delta_x * speed.slide, -pixels * speed.slide, at);
            } else {
                let closer = speed.zoom * if speed.wheel_back && !e.trackpad { -1.0 } else { 1.0 };
                self.view3d.zoom(factor.powf(closer), px, at);
            }
        }
        self.view3d.store(&mut self.session);
    }

    /// Keys that move the view while nobody walks. The host sends them when no text waits.
    fn view_key(&mut self, e: &p::KeyEvent) -> bool {
        let (down, m) = (e.kind == p::KeyKind::Down, e.modifiers);
        let arrow = match e.code.as_str() {
            "ArrowLeft" => nav::LEFT,
            "ArrowRight" => nav::RIGHT,
            "ArrowUp" => nav::UP,
            "ArrowDown" => nav::DOWN,
            _ => 0,
        };
        let zoom = match (e.key.as_str(), e.code.as_str()) {
            ("+" | "=", _) | (_, "NumpadAdd") => nav::IN,
            ("-" | "_", _) | (_, "NumpadSubtract") => nav::OUT,
            _ => 0,
        };
        if !down {
            // Shift may have come up first.
            self.view3d.release_keys(arrow | (arrow << nav::SLIDE) | zoom);
            return arrow | zoom != 0;
        }
        if m.ctrl || m.alt || m.meta {
            return false;
        }
        if arrow | zoom != 0 {
            self.view3d.press_keys(&self.session, if m.shift { (arrow << nav::SLIDE) | zoom } else { arrow | zoom });
            self.view3d.store(&mut self.session);
            return true;
        }
        match e.key.as_str() {
            "Home" => self.view3d.fit(),
            "f" | "F" if !self.session.prompting() => return self.view3d.fit_selection(&self.session),
            _ => return false,
        }
        true
    }

    /// A key in the 3D view. True when it moved the view.
    pub(crate) fn key3d(&mut self, e: &p::KeyEvent) -> bool {
        let down = e.kind == p::KeyKind::Down;
        let m = e.modifiers;
        if !self.view3d.walking {
            return self.view_key(e);
        }
        if e.key == "Shift" {
            self.view3d.running = down;
            return true;
        }
        if down && e.code == "KeyE" && !e.repeat && !(m.ctrl || m.alt || m.meta) {
            // What the pointer is on, or whoever has no pointer looks at.
            let c = self.view3d.view.camera().canvas();
            let px = self.view3d.input.at.unwrap_or([c.css_width / 2.0, c.css_height / 2.0]);
            if let Some(u) = self.hand3d(px) {
                self.use3d(u, m.shift);
                self.mark3d(px, m.shift, true);
                return true;
            }
        }
        // By position, so WASD is the same place on every keyboard.
        let bit = match e.code.as_str() {
            "KeyW" | "ArrowUp" => keys::FORWARD,
            "KeyS" | "ArrowDown" => keys::BACK,
            "KeyA" | "ArrowLeft" => keys::LEFT,
            "KeyD" | "ArrowRight" => keys::RIGHT,
            "KeyE" if self.view3d.movement.side_keys == p::SideKeys3d::Turn => keys::TURN_RIGHT,
            "KeyQ" if self.view3d.movement.side_keys == p::SideKeys3d::Turn => keys::TURN_LEFT,
            "KeyE" => keys::UP,
            "KeyQ" => keys::DOWN,
            "PageUp" | "PageDown" => {
                if down && !e.repeat {
                    self.view3d.take_stairs(if e.code == "PageUp" { 1 } else { -1 });
                }
                return true;
            }
            "Escape" if down && !self.session.prompting() => {
                self.view3d.walk_back();
                return true;
            }
            _ => return false,
        };
        if down && (m.ctrl || m.alt || m.meta) {
            return false;
        }
        self.view3d.running = m.shift;
        if down && bit & (keys::UP | keys::DOWN) != 0 {
            self.view3d.set_flying(true);
        }
        if down {
            self.view3d.held |= bit
        } else {
            self.view3d.held &= !bit
        }
        true
    }
}
