//! The handle on what is selected in the 3D view: arrows, squares, a middle and rings to move and
//! turn things without a command ([`bidcad_render_gpu::handle`] has its arithmetic).
//!
//! While it is pulled the things are only drawn elsewhere; the drawing changes once, by one
//! command, when it is let go. Escape puts everything back. It goes by steps people count in, comes
//! to walls and neighbours, and by fifteen degrees; Shift makes it fine, Ctrl lets go of all that. A
//! number typed is exactly that number. Alt, or C, leaves the original and moves a copy.

use std::sync::Arc;

use bidcad_engine::doc::Entity;
use bidcad_engine::doc::{Drawing, EntityKind, Handle, Shape3d};
use bidcad_engine::geom::{Mat4, Vec3};
use bidcad_engine::{self as engine, Along, Session, outline, xf};
use bidcad_protocol::{self as p, ErrorInfo};
use bidcad_render_gpu::handle::{
    Axis, Change, Eye, Faces, Figure, Flat, FlatEye, Handle as Grip, Part, Parts, Pull, Sight, along, on_floor, parallel,
};
use bidcad_render_gpu::view3d::View3d;
use serde_json::{Value, json};

use crate::cameras3d::{Body, What, Who};
use crate::facade::{CLICK_SLOP, Facade};
use crate::reach3d::{faces, numbers};
use crate::render::{Overlay, Renderer};
use crate::view3d::Host3d;

/// Angles it turns by, and those of somebody who wants it fine, degrees.
const TURNS: f64 = 15.0;
const TURNS_FINE: f64 = 1.0;
/// How near the direction of a wall is taken, degrees.
const TURN_REACH: f64 = 5.0;
/// Fewest pixels of a step, and how near a wall is taken.
const STEP_PX: f64 = 3.0;
const REACH_PX: f64 = 9.0;
/// Most letters of a number.
const MAX_TEXT: usize = 24;
/// Widest the controls at the left edge can be, CSS pixels.
const MAX_LEFT: f64 = 4096.0;
/// Most lines that show where the original of a copy is.
const MAX_LINES: usize = 3000;
/// The handle of what a camera looks at is a smaller one, and only there when it is so far from the
/// camera's own, CSS pixels.
const SMALL: f64 = 0.66;
const APART: f64 = 130.0;
/// A camera so near to who looks is not seen, metres.
const NEAR: f64 = 0.35;
/// How near to straight up or down a camera can look, degrees.
const STEEP: f64 = 89.0;

/// What the handle is on.
#[derive(Clone, Debug, PartialEq)]
enum On {
    Things(Vec<Handle>),
    /// Of the plan, or also of the plan.
    Drawn(Vec<Handle>),
    /// The eye of a camera or of a key, or what it looks at.
    Camera(What),
    /// A door or a window: its wall and its number there.
    Opening(Handle, usize),
    /// What a light shines at.
    Aim(Handle),
}

#[derive(Clone, Debug, PartialEq)]
struct Subject {
    on: On,
    grip: Grip,
}

impl Subject {
    fn things(&self) -> &[Handle] {
        match &self.on {
            On::Things(l) | On::Drawn(l) => l,
            On::Camera(_) | On::Opening(..) | On::Aim(_) => &[],
        }
    }
}

/// A part of it in the hand.
#[derive(Clone, Debug)]
struct Held {
    /// Over the plan.
    flat: bool,
    /// Metres per unit of the drawing.
    metres: f64,
    on: Subject,
    pull: Pull,
    /// Where it was taken, and which finger has it.
    from: [f64; 2],
    finger: Option<i32>,
    moved: bool,
    /// What it comes to: along the axes of the part, drawing units or degrees.
    by: [f64; 2],
    /// How long the object is that way then, for a side that is pulled.
    size: Option<f64>,
    /// It was clicked and waits for a number.
    asks: bool,
    text: Option<String>,
    /// Which way it was pulled when somebody began to type.
    way: Option<[f64; 2]>,
    copy: bool,
    /// The edges it came to.
    caught: Vec<[Vec3; 2]>,
    /// The faces of what is in the hand and of everything else, found when it first moves.
    near: Option<Arc<(Faces, Faces)>>,
    /// Where the original is.
    ghost: Vec<[Vec3; 2]>,
    /// The camera as it was.
    body: Option<Body>,
    /// What goes along.
    with: Option<Arc<Along>>,
    /// How far it can go, drawing units: along its first and its last axis.
    room: Option<[(f64, f64); 2]>,
}

/// How a pointer pulls.
#[derive(Clone, Copy, Debug, Default)]
struct How {
    fine: bool,
    free: bool,
    copy: bool,
}

impl How {
    fn of(m: &p::Modifiers) -> How {
        How { fine: m.shift, free: m.ctrl, copy: m.alt }
    }
}

type Seen = (Arc<Drawing>, Vec<Handle>, Option<Subject>);

#[derive(Default)]
pub(crate) struct Hold {
    held: Option<Held>,
    hover: Option<(On, Part)>,
    /// What it is on in the 3D view and in the plan, and for which drawing and selection that was found.
    seen: [Option<Seen>; 2],
    mode: p::HandleMode,
    own_axes: bool,
    /// The door or the window that was clicked, of the wall that is selected.
    opening: Option<(Handle, usize)>,
    /// The person holds a copy without a key.
    copies: bool,
    /// What stands in the 3D view.
    shown: Vec<Grip>,
    /// How wide the controls at its left edge are, CSS pixels.
    pub(crate) left: f64,
}

impl Hold {
    /// Somebody has hold of it.
    pub fn held(&self) -> bool {
        self.held.as_ref().is_some_and(|h| !h.asks)
    }
    /// Things are on their way with it.
    pub fn pulls(&self) -> bool {
        self.held.as_ref().is_some_and(|h| h.moved)
    }
    /// It has arrows.
    pub fn has_arrows(&self) -> bool {
        parts(self.mode).free
    }
    /// Another drawing, or the plan alone: the choices stay.
    pub fn clear(&mut self) {
        *self = Hold { mode: self.mode, own_axes: self.own_axes, left: self.left, ..Hold::default() };
    }
    /// The part that has the pointer, and of what.
    fn lit(&self) -> Option<(On, Part)> {
        self.held.as_ref().map(|h| (h.on.on.clone(), h.pull.part)).or_else(|| self.hover.clone())
    }
    /// Where the original of a copy is, as lines.
    pub fn ghost(&self) -> &[[Vec3; 2]] {
        self.held.as_ref().filter(|h| h.copy && h.moved).map_or(&[], |h| &h.ghost)
    }
}

mod kinds;

/// Who looks at the handle.
fn sight(view: &View3d, flat: Option<FlatEye>) -> Sight<'_> {
    flat.map_or(Sight::Space(view.camera()), Sight::Flat)
}

pub(crate) fn joined(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> (Vec3, Vec3) {
    (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
}

/// The length on a scale people count in that is at least `least`.
fn step(least: f64) -> f64 {
    let least = if least.is_finite() { least.clamp(1e-9, 1e9) } else { 1.0 };
    let ten = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0].into_iter().map(|k| k * ten).find(|s| *s >= least * 0.999).unwrap_or(10.0 * ten)
}

/// The same in a drawing of feet and inches: parts of an inch, inches, feet. `inch`: how long one is.
fn step_inches(least: f64, inch: f64) -> f64 {
    let sizes = [1.0 / 16.0, 0.125, 0.25, 0.5, 1.0, 2.0, 6.0, 12.0, 24.0, 60.0, 120.0];
    sizes.into_iter().map(|k| k * inch).find(|s| *s >= least * 0.999).unwrap_or_else(|| step(least / (12.0 * inch)) * 12.0 * inch)
}

/// The nearest multiple of a step, written the shortest way.
fn rounded(v: f64, step: f64) -> f64 {
    let n = (v / step).round();
    // Dividing by the reciprocal gives the shortest decimal (0.3 instead of 0.30…04).
    let r = if step < 1.0 && ((1.0 / step) - (1.0 / step).round()).abs() < 1e-6 { n / (1.0 / step).round() } else { n * step };
    if r.is_finite() { r + 0.0 } else { v }
}

/// Without the last digits, that only come from sums.
fn clean(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r.is_finite() && v.abs() < 1e6 { r + 0.0 } else { v }
}

fn part_name(part: Part) -> p::HandlePart {
    use p::HandlePart as H;
    match part {
        Part::Move(a) => a.of(&[H::MoveX, H::MoveY, H::MoveZ]),
        Part::Plane(a) => a.of(&[H::PlaneX, H::PlaneY, H::PlaneZ]),
        Part::Free => H::Free,
        Part::Turn(a) => a.of(&[H::TurnX, H::TurnY, H::TurnZ]),
        Part::Size(a, _) => a.of(&[H::SizeX, H::SizeY, H::SizeZ]),
    }
}

fn parts(mode: p::HandleMode) -> Parts {
    let on = |b: bool| [b; 3];
    let (moves, turns) = (matches!(mode, p::HandleMode::Move | p::HandleMode::All), matches!(mode, p::HandleMode::Turn | p::HandleMode::All));
    Parts { moves: on(moves), planes: on(moves), free: moves, turns: on(turns), whole_rings: mode == p::HandleMode::Turn }
}

impl Host3d {
    /// The camera or the keys of the animation that are chosen: the handles of its eye and of what it
    /// looks at.
    fn cameras_held(&self, s: &Session, flat: Option<FlatEye>) -> Vec<Subject> {
        let sight = sight(&self.view, flat);
        let free = self.tours.play.as_ref().filter(|q| q.free());
        let keys = free.map(|q| q.keys.as_slice()).unwrap_or_default();
        let seen = self.camera_options(s).0 != p::Cameras3d::None;
        let who = match (keys, s.selection().as_slice()) {
            ([k, ..], _) if seen => Who::Key(*k),
            (_, [h]) => Who::Saved(*h),
            _ => return Vec::new(),
        };
        let Some(b) = self.body_of(s, who) else { return Vec::new() };
        let metres = |v: Vec3| sight.show(v);
        let own = [b.level(), Vec3::Z.cross(b.level()), Vec3::Z];
        let axes = if self.hold.own_axes { own } else { [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z] };
        let mut out = Vec::new();
        let (alone, all) = (keys.len() < 2, parts(self.hold.mode));
        if flat.is_some() || (b.eye - self.view.camera().eye()).len() > NEAR {
            // Only the keys of an animation lean; several are moved, not turned.
            let turns = [alone && all.turns[0], alone && all.turns[1] && matches!(who, Who::Key(_)), alone && all.turns[2]];
            let grip = Grip { at: b.eye, axes, about: own, parts: Parts { turns, ..all }, scale: 1.0, level: Axis::Z, ends: None };
            out.push(Subject { on: On::Camera(What::Eye(who)), grip });
        }
        let apart = match (metres(b.eye), metres(b.target)) {
            (Some(p), Some(q)) => out.is_empty() || (p[0] - q[0]).hypot(p[1] - q[1]) > APART,
            (_, q) => q.is_some(),
        };
        if alone && apart && all.free {
            let grip = Grip { at: b.target, axes, about: axes, parts: Parts { turns: [false; 3], ..all }, scale: SMALL, level: Axis::Z, ends: None };
            out.push(Subject { on: On::Camera(What::Target(who)), grip });
        }
        out
    }

    /// Whether a camera's point has a handle, that takes the pointer in its place.
    pub(crate) fn has_handle(&mut self, s: &Session, what: What, flat: Option<FlatEye>) -> bool {
        match what {
            What::Way(_) => true,
            // In the plan there is no arrow up.
            What::Height(_) => flat.is_none(),
            What::Lens(_) | What::Roll(_) => false,
            w => self.grips(s, flat).iter().any(|q| q.on == On::Camera(w)),
        }
    }

    /// The things that are selected and can be moved by the handle.
    fn things(&mut self, s: &Session, flat: bool) -> Option<Subject> {
        let doc = &s.state().ok()?.doc;
        let selection = s.selection();
        let [space, plan] = &self.hold.seen;
        if let Some(k) = if flat { plan } else { space }
            && Arc::ptr_eq(&k.0, doc)
            && k.1 == selection
        {
            return k.2.clone();
        }
        let metres = bidcad_scene::metres_per_unit(doc);
        let mut handles = Vec::new();
        let mut all: Option<(Vec3, Vec3)> = None;
        let (mut turned, mut drawn) = (None, false);
        for h in &selection {
            let Some(e) = doc.entity(*h) else { continue };
            let EntityKind::Model3d(m) = &e.kind else {
                let b = outline::entity_bounds(doc, e);
                if flat && b.min.is_finite() && b.max.is_finite() && b.min.x <= b.max.x {
                    drawn = true;
                    handles.push(*h);
                    let b = (b.min.to3(0.0), b.max.to3(0.0));
                    all = Some(all.map_or(b, |a| joined(a, b)));
                }
                continue;
            };
            if matches!(m.shape, Shape3d::Tour { .. }) {
                continue;
            }
            let b = outline::box_of(m);
            if !(b.0.is_finite() && b.1.is_finite()) {
                continue;
            }
            handles.push(*h);
            turned = turned.or_else(|| own_axes(&m.placement));
            all = Some(all.map_or(b, |a| joined(a, b)));
        }
        let own = self.hold.own_axes;
        let found = all.map(|(a, b)| {
            let at = Vec3::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, a.z) * metres;
            let axes = turned.filter(|_| own).unwrap_or([Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z]);
            let mut grip = Grip { at, axes, about: axes, parts: parts(self.hold.mode), scale: 1.0, level: Axis::Z, ends: None };
            if let [one] = handles.as_slice() {
                kinds::beside_walls(doc, *one, &mut grip, own);
                grip.ends = kinds::ends(doc, *one, self.hold.mode, metres);
            }
            Subject { on: if drawn { On::Drawn(handles) } else { On::Things(handles) }, grip }
        });
        let [space, plan] = &mut self.hold.seen;
        *(if flat { plan } else { space }) = Some((Arc::clone(doc), selection, found.clone()));
        found
    }

    /// The handles that can be taken now.
    fn grips(&mut self, s: &Session, flat: Option<FlatEye>) -> Vec<Subject> {
        if (flat.is_none() && self.walking) || s.prompting() || (flat.is_none() && self.on_tour()) || self.hold.mode == p::HandleMode::Select {
            return Vec::new();
        }
        let mut out = self.cameras_held(s, flat);
        // One camera alone is not a thing as well.
        let one = matches!(out.first(), Some(Subject { on: On::Camera(What::Eye(Who::Saved(_)) | What::Target(Who::Saved(_))), .. }));
        if !one {
            let door = self.opening_held(s).filter(|_| flat.is_none());
            if door.is_none() {
                out.extend(self.things(s, flat.is_some()));
                out.extend(self.aim_held(s, flat));
            }
            out.extend(door);
        }
        if flat.is_some() {
            // Two arrows, a square between them and one ring; the grip in the middle is there already.
            for q in &mut out {
                let p = &mut q.grip.parts;
                *p = Parts {
                    moves: [p.moves[0], p.moves[1], false],
                    planes: [false, false, p.planes[2]],
                    turns: [false, false, p.turns[2]],
                    ..Parts::default()
                };
                q.grip.ends = None;
            }
        }
        out
    }

    /// The part of one of them at a pixel.
    fn grip_at(&mut self, s: &Session, px: [f64; 2], finger: bool, flat: Option<FlatEye>) -> Option<(Subject, Part)> {
        let all = self.grips(s, flat);
        let eye = sight(&self.view, flat);
        all.into_iter().find_map(|q| q.grip.hit(&eye, px, finger).map(|part| (q, part)))
    }

    /// Whether a grip at a pixel would be in the way of the handle.
    pub(crate) fn under_handle(&self, px: [f64; 2]) -> bool {
        self.hold.shown.iter().any(|g| g.covers(self.view.camera(), px))
    }

    /// Which handles stand in the view now: grips under them are not shown.
    pub(crate) fn note_handles(&mut self, s: &Session) {
        self.hold.shown = self.grips(s, None).into_iter().map(|q| q.grip).collect();
    }

    /// Put the handle over the view as it is seen now.
    pub(crate) fn mark_handle(&mut self, s: &Session) {
        let figure = if self.hold.held.as_ref().is_some_and(|h| h.moved && h.flat) {
            Figure::default()
        } else if let Some(h) = self.hold.held.as_ref().filter(|h| h.moved) {
            let grip = h.grip(h.metres);
            let turned = matches!(h.pull.part, Part::Turn(_)).then(|| (h.pull.from, h.by[0].to_radians()));
            let mut f = Figure::held(&grip, self.view.camera(), h.pull.part, turned);
            for [a, b] in kinds::frame(h, s, h.metres) {
                if let Some([a, b]) = self.view.segment(a, b) {
                    f.frame(a, b);
                }
            }
            for [a, b] in &h.caught {
                if let Some([a, b]) = self.view.segment(*a, *b) {
                    f.catch(a, b);
                }
            }
            f
        } else {
            let lit = self.hold.lit();
            let mut f = Figure::default();
            let all = self.grips(s, None);
            self.hold.shown = all.iter().map(|q| q.grip).collect();
            for q in all {
                let lit = lit.as_ref().filter(|l| l.0 == q.on).map(|l| l.1);
                f.join(Figure::of(&q.grip, self.view.camera(), lit));
            }
            f
        };
        self.view.set_handle(figure);
    }

    /// The handle over the plan.
    pub(crate) fn flat_handle(&mut self, s: &Session) -> Flat {
        let metres = self.metres_of(s);
        let mut f = Flat { metres, ..Flat::default() };
        let Some(eye) = FlatEye::of(s, metres) else { return f };
        if let Some(h) = self.hold.held.as_ref().filter(|h| h.moved) {
            if h.flat {
                let turned = matches!(h.pull.part, Part::Turn(_)).then(|| (h.pull.from, h.by[0].to_radians()));
                f.held = Some((h.grip(metres), h.pull.part, turned));
                f.caught.clone_from(&h.caught);
            }
            return f;
        }
        let lit = self.hold.lit();
        let part = |q: &Subject| lit.as_ref().filter(|l| l.0 == q.on).map(|l| l.1);
        f.grips = self.grips(s, Some(eye)).into_iter().map(|q| (q.grip, part(&q))).collect();
        f
    }

    /// Give up what is pulled. False without anything.
    pub(crate) fn drop_handle(&mut self, s: &Session) -> bool {
        let Some(h) = self.hold.held.take() else { return false };
        self.hold.copies = false;
        self.view.put_back();
        if matches!(h.on.on, On::Camera(_)) {
            self.drop_camera(s);
        }
        self.mark_handle(s);
        h.moved || h.asks
    }

    /// What stands beside the pointer about the handle.
    pub(crate) fn handle_hint(&self) -> Option<p::HandleHint> {
        let Some(h) = &self.hold.held else {
            let part = part_name(self.hold.hover.as_ref()?.1);
            return Some(p::HandleHint { part, by: None, size: None, text: None, wrong: false, asks: None, copy: false, caught: false });
        };
        let two = h.pull.ways().1;
        let asks = h.asks.then(|| h.on.grip.place(self.view.camera(), h.pull.part).unwrap_or(h.from));
        Some(p::HandleHint {
            part: part_name(h.pull.part),
            by: (h.moved || h.asks).then(|| if two { h.by.to_vec() } else { vec![h.by[0]] }),
            size: h.size,
            text: h.text.clone(),
            wrong: h.text.as_ref().is_some_and(|t| h.read(t, h.metres).is_none()),
            asks,
            copy: h.copy,
            caught: !h.caught.is_empty() || h.at_end(),
        })
    }

    /// Steps of the drawing that are at least so many metres.
    fn step_of(&self, s: &Session, metres: f64) -> f64 {
        let k = self.metres_of(s);
        let least = metres / k;
        // Feet and inches for who writes them; who writes plain numbers counts in tens.
        let feet = s.doc().is_ok_and(|d| matches!(d.header.i64("LUNITS", 2), 3..=5));
        if feet && bidcad_engine::imperial(s) { step_inches(least, 0.0254 / k) } else { step(least) }
    }

    /// Show the things where the handle has them.
    fn show_held(&mut self, s: &Session) {
        let Some(h) = &self.hold.held else { return };
        if let On::Camera(what) = &h.on.on {
            let to = h.camera(*what, h.metres);
            if let Some((what, to)) = to {
                self.hold_camera(s, what, to);
            }
            return;
        }
        let (things, shadows) = (h.carried(s, h.metres), !self.view.is_large());
        if !things.is_empty() {
            self.view.carry(&things, shadows);
        }
    }
}

/// The directions of an object, when they are at right angles.
fn own_axes(m: &Mat4) -> Option<[Vec3; 3]> {
    let [x, y, z, _] = xf::axes(m);
    let u = [x.normalized(), y.normalized(), z.normalized()];
    let right = |a: Vec3, b: Vec3| a.dot(b).abs() < 1e-6;
    (u.iter().all(|v| v.is_finite() && v.len() > 0.5) && right(u[0], u[1]) && right(u[1], u[2]) && right(u[0], u[2])).then(|| {
        // Right-handed, also for something mirrored.
        [u[0], u[1], u[0].cross(u[1])]
    })
}

impl Held {
    /// What becomes of the things, metres and radians.
    fn change(&self, metres: f64) -> Change {
        match self.pull.part {
            Part::Turn(_) => self.pull.change([self.by[0].to_radians(), 0.0]),
            _ => self.pull.change(self.by.map(|v| v * metres)),
        }
    }

    fn matrix(&self, metres: f64) -> Mat4 {
        match self.change(metres) {
            Change::Move(v) => xf::translate(v),
            Change::Turn { axis, angle } => xf::rotate_about(self.on.grip.at, axis, angle),
            Change::Size { axis, far, by } => self.on.grip.ends.and_then(|e| kinds::pulled(&e, axis, far, by)).unwrap_or(Mat4::IDENTITY),
        }
    }

    /// What of a camera goes where: its eye, what it looks at, or how it leans (degrees, as x).
    fn camera(&self, what: What, metres: f64) -> Option<(What, Vec3)> {
        let b = self.body.as_ref()?;
        let who = match what {
            What::Eye(w) | What::Target(w) | What::Lens(w) | What::Height(w) | What::Roll(w) => w,
            What::Way(_) => return None,
        };
        Some(match (self.change(metres), self.pull.part) {
            (Change::Turn { angle, .. }, Part::Turn(Axis::Y)) => {
                (What::Roll(who), Vec3::new(clean(b.lean.to_degrees() + angle.to_degrees()), 0.0, 0.0))
            }
            (Change::Turn { axis, angle }, _) => (What::Target(who), xf::rotate_about(b.eye, axis, angle).apply(b.target)),
            (Change::Size { .. }, _) => return None,
            (Change::Move(v), _) => (what, if matches!(what, What::Target(_)) { b.target } else { b.eye } + v),
        })
    }

    /// Where the handle is now.
    fn at(&self, metres: f64) -> Vec3 {
        match self.change(metres) {
            Change::Move(v) => self.on.grip.at + v,
            Change::Turn { .. } | Change::Size { .. } => self.on.grip.at,
        }
    }

    /// The handle as it is now.
    fn grip(&self, metres: f64) -> Grip {
        let ends = match self.change(metres) {
            Change::Size { axis, far, by } => self.on.grip.ends.map(|e| e.pulled(axis, far, by)),
            _ => self.on.grip.ends,
        };
        Grip { at: self.at(metres), ends, ..self.on.grip }
    }

    /// A camera tilts until it looks nearly straight up or down.
    fn not_over(&self, deg: f64) -> f64 {
        let (Some(b), Part::Turn(Axis::X)) = (&self.body, self.pull.part) else { return deg };
        let now = b.tilt().to_degrees();
        deg.clamp((-STEEP - now).min(0.0), (STEEP - now).max(0.0))
    }

    /// The number typed, as it is for this part. One without a sign goes the way it is pulled.
    fn read(&self, text: &str, metres: f64) -> Option<[f64; 2]> {
        let (turn, two) = (matches!(self.pull.part, Part::Turn(_)), self.pull.ways().1);
        let v = numbers(text, metres, two, turn)?;
        // The pointer may go on meanwhile, and not turn the number round.
        let raw = self.way.unwrap_or_else(|| self.pull.raw());
        let signed = text.trim_start().starts_with(['-', '+']);
        match v.as_slice() {
            [a, b] => Some([*a, *b]),
            [a] if two => {
                let l = raw[0].hypot(raw[1]);
                Some(if l > 1e-9 { [a * raw[0] / l, a * raw[1] / l] } else { [*a, 0.0] })
            }
            [a] if matches!(self.pull.part, Part::Size(..)) => {
                // The size itself; with a sign, how much more or less.
                let by = if signed { *a } else { a - self.long(metres) };
                (self.long(metres) + by > 0.0).then_some([by, 0.0])
            }
            [a] => Some([if !signed && raw[0] < 0.0 { -a } else { *a }, 0.0]),
            _ => None,
        }
    }

    /// The command that does it.
    fn command(&self, metres: f64) -> Option<(&'static str, Value)> {
        let handles: Vec<String> = self.on.things().iter().map(|h| h.hex()).collect();
        let v = |v: Vec3| json!([v.x, v.y, v.z]);
        if self.by.iter().all(|b| *b == 0.0) {
            return None;
        }
        let ([a, b], _) = self.pull.ways();
        if let On::Drawn(_) = self.on.on {
            let at = self.on.grip.at * (1.0 / metres);
            let by = a * self.by[0] + b * self.by[1];
            return Some(match (self.pull.part, self.copy) {
                (Part::Turn(_), copy) => ("rotate", json!({ "handles": handles, "base": [at.x, at.y], "angle": self.by[0], "copy": copy })),
                (_, copy) => (if copy { "copy" } else { "move" }, json!({ "handles": handles, "delta": [by.x, by.y] })),
            });
        }
        if let Some(ask) = self.command_of_kind(metres) {
            return ask;
        }
        let (id, mut ask) = match self.pull.part {
            Part::Turn(_) => {
                ("3drotate", json!({ "handles": handles, "axis": v(a), "angle": self.by[0], "at": v(self.on.grip.at * (1.0 / metres)) }))
            }
            _ => ("3dmove", json!({ "handles": handles, "by": v(a * self.by[0] + b * self.by[1]) })),
        };
        if let Some(o) = ask.as_object_mut() {
            // What stands on it goes along; a copy goes alone.
            o.insert(if self.copy { "copy" } else { "along" }.into(), json!(true));
        }
        Some((id, ask))
    }
}

impl<R: Renderer> Facade<R> {
    /// The same for the host, that has both views on one canvas.
    pub(crate) fn told_handle(&self) -> Option<p::HandleHint> {
        let mut hint = self.view3d.handle_hint()?;
        if let (Some(at), Some(l)) = (&mut hint.asks, self.halves.layout) {
            *at = [at[0] + l.model.x, at[1] + l.model.y];
        }
        Some(hint)
    }

    /// Whether the handle takes a pointer before the points of cameras do: not where there is one that
    /// has no handle, or another camera.
    pub(crate) fn handle_first(&mut self, px: [f64; 2], finger: bool, alt: bool, flat: Option<FlatEye>) -> bool {
        // With Alt a camera goes up and down: there are no copies of it.
        self.view3d.grip_at(&self.session, px, finger, flat).is_some_and(|(q, part)| !(alt && part == Part::Free && matches!(q.on, On::Camera(_))))
            && self.camera_at(px, finger, flat.is_none()).is_none_or(|w| self.view3d.has_handle(&self.session, w, flat))
    }

    /// The handle takes the pointer before what is behind it. False: it is not for the handle.
    pub(crate) fn pointer_on_handle(&mut self, e: &p::PointerEvent, px: [f64; 2], flat: Option<FlatEye>) -> bool {
        let touch = e.pointer == Some(p::PointerType::Touch);
        let finger = if touch { Some(e.pointer_id.unwrap_or(0)) } else { None };
        if let Some(h) = &self.view3d.hold.held {
            if h.asks {
                if e.kind != p::PointerKind::Down {
                    return false;
                }
                // Whoever goes on elsewhere is done with the number.
                self.finish_handle();
            } else if h.finger != finger || h.flat != flat.is_some() {
                return true;
            } else {
                let how = How::of(&e.modifiers);
                match (e.kind, e.button) {
                    (p::PointerKind::Leave, _) => {
                        self.view3d.drop_handle(&self.session);
                        self.show_plan_handle();
                    }
                    (p::PointerKind::Move, _) => self.pull_handle(px, how),
                    (p::PointerKind::Up, 0) => {
                        self.pull_handle(px, how);
                        return self.release_handle(e, px);
                    }
                    _ => {}
                }
                return true;
            }
        }
        match (e.kind, e.button) {
            (p::PointerKind::Down, 0) => {
                let v = &mut self.view3d;
                let Some((on, part)) = v.grip_at(&self.session, px, touch, flat).filter(|_| v.input.window_free()) else { return false };
                let Some(pull) = Pull::new(&on.grip, &sight(&v.view, flat), part, px) else { return false };
                let body = match &on.on {
                    On::Camera(What::Eye(w) | What::Target(w)) => v.body_of(&self.session, *w),
                    _ => None,
                };
                v.hold.copies = false;
                let metres = v.metres_of(&self.session);
                v.hold.held = Some(Held {
                    flat: flat.is_some(),
                    metres,
                    body,
                    on,
                    pull,
                    from: px,
                    finger,
                    moved: false,
                    by: [0.0; 2],
                    size: None,
                    asks: false,
                    text: None,
                    way: None,
                    copy: false,
                    caught: Vec::new(),
                    near: None,
                    ghost: Vec::new(),
                    with: None,
                    room: None,
                });
                self.view3d.find_room(&self.session);
                if flat.is_none() {
                    self.activate(p::Half3d::Model);
                }
                self.mark_handles();
                true
            }
            (p::PointerKind::Move | p::PointerKind::Leave, _) => {
                let v = &self.view3d;
                let free = !touch && e.kind == p::PointerKind::Move && !v.input.busy();
                let hover = if free && self.handle_first(px, false, false, flat) {
                    self.view3d.grip_at(&self.session, px, false, flat).map(|(q, part)| (q.on, part))
                } else {
                    None
                };
                let v = &mut self.view3d;
                let (changed, over) = (v.hold.hover != hover, hover.is_some());
                if changed {
                    v.hold.hover = hover;
                    self.mark_handles();
                }
                let v = &mut self.view3d;
                if over && flat.is_none() {
                    v.input.at = Some(px);
                    v.input.hovered = None;
                    self.mark3d(px, e.modifiers.shift, false);
                    if changed {
                        self.tell_handle();
                    }
                }
                over
            }
            _ => false,
        }
    }

    /// What it says beside the pointer.
    fn tell_handle(&mut self) {
        self.view3d.input.told = true;
        self.cursor = Some(self.cursor3d(None, self.session.cursor));
    }

    /// The handle in both views as it is now.
    fn mark_handles(&mut self) {
        self.view3d.mark_handle(&self.session);
        self.show_plan_handle();
    }

    /// The handle over the plan, where that is seen.
    pub(crate) fn show_plan_handle(&mut self) {
        let seen = !self.in3d() || self.halves.layout.is_some();
        let flat = if seen { self.view3d.flat_handle(&self.session) } else { Flat::default() };
        self.renderer.handle(&flat);
    }

    /// What is in the hand as the plan shows it.
    pub(crate) fn plan_drag(&self) -> Option<(engine::Drag, Vec<Entity>)> {
        let h = self.view3d.hold.held.as_ref().filter(|h| h.moved)?;
        h.in_plan(&self.session, self.view3d.metres_of(&self.session))
    }

    fn eye_of(&self, flat: bool) -> Option<FlatEye> {
        flat.then(|| FlatEye::of(&self.session, self.view3d.metres_of(&self.session))).flatten()
    }

    fn pull_handle(&mut self, px: [f64; 2], how: How) {
        let Some(flat) = self.view3d.hold.held.as_ref().map(|h| h.flat) else { return };
        let (eye, k) = (self.eye_of(flat), self.view3d.metres_of(&self.session));
        if flat && eye.is_none() {
            return;
        }
        let v = &mut self.view3d;
        let copies = v.hold.copies;
        let Some(h) = &mut v.hold.held else { return };
        if !h.moved && (px[0] - h.from[0]).hypot(px[1] - h.from[1]) <= CLICK_SLOP {
            return;
        }
        if !h.moved {
            h.moved = true;
            // Cameras go through walls.
            if let On::Things(l) = &h.on.on {
                h.ghost = v.view.edges_of(l, MAX_LINES);
                if let Ok(d) = self.session.doc() {
                    let with = if matches!(h.pull.part, Part::Size(..)) { Along::default() } else { bidcad_engine::along(d, l) };
                    let hand: Vec<Handle> = l.iter().chain(&with.whole).copied().collect();
                    h.near = Some(Arc::new(faces(d, &hand, &with.walls(), k)));
                    h.with = Some(Arc::new(with));
                }
            }
        }
        h.pull.go(&sight(&v.view, eye), px, how.fine);
        h.copy = (how.copy || copies) && matches!(h.on.on, On::Things(_) | On::Drawn(_));
        self.set_held(how);
        if !flat {
            self.mark3d(px, false, false);
        }
        self.tell_handle();
    }

    /// Work out what the pull comes to, and show it.
    fn set_held(&mut self, how: How) {
        let k = self.view3d.metres_of(&self.session);
        let v = &self.view3d;
        let Some(h) = &v.hold.held else { return };
        let raw = h.pull.raw();
        let typed = h.text.as_ref().and_then(|t| h.read(t, k));
        let mut caught = Vec::new();
        let by = if let Some(by) = typed {
            if matches!(h.pull.part, Part::Turn(_)) { [h.not_over(by[0]), 0.0] } else { by }
        } else if h.asks {
            [0.0; 2]
        } else if let Part::Turn(axis) = h.pull.part {
            let deg = raw[0].to_degrees();
            let mut to = rounded(deg, if how.fine { TURNS_FINE } else { TURNS });
            if how.free {
                to = clean(deg);
            } else if !how.fine
                && axis == Axis::Z
                && let Some(near) = &h.near
                && let Some(a) = parallel(&near.0, &near.1, h.on.grip.at.xy(), raw[0], TURN_REACH.to_radians())
                && (a.to_degrees() - deg).abs() < (to - deg).abs() + 1e-6
            {
                to = clean(a.to_degrees());
            }
            [h.not_over(to), 0.0]
        } else if let Part::Size(axis, far) = h.pull.part {
            let pixel = sight(&v.view, None).pixel(h.on.grip.ends.map_or(h.on.grip.at, |e| e.side(axis, far).0));
            let size = v.step_of(&self.session, pixel * if how.fine { STEP_PX / 10.0 } else { STEP_PX });
            let now = h.long(k);
            let mut by = raw[0] / k;
            // It is the size that is round, not how much it grows.
            by = if how.free { by } else { rounded(now + by, size) - now };
            if !how.free
                && !how.fine
                && let (Some(near), ([a, _], _)) = (&h.near, h.pull.ways())
            {
                let c = along(&kinds::side_of(&near.0, a), &near.1, a * (by * k), a, pixel * REACH_PX);
                if !c.lines.is_empty() {
                    by += c.by.dot(a) / k;
                    caught = c.lines;
                }
            }
            [by, 0.0]
        } else {
            let pixel = sight(&v.view, self.eye_of(h.flat)).pixel(h.on.grip.at);
            let size = v.step_of(&self.session, pixel * if how.fine { STEP_PX / 10.0 } else { STEP_PX });
            let mut by = if how.free { raw.map(|r| clean(r / k)) } else { raw.map(|r| rounded(r / k, size)) };
            if !how.free
                && !how.fine
                && let Some(near) = &h.near
            {
                let reach = pixel * REACH_PX;
                let ([a, b], two) = h.pull.ways();
                let to = a * (by[0] * k) + b * (by[1] * k);
                let c = if !two {
                    along(&near.0, &near.1, to, a, reach)
                } else if a.z.abs() + b.z.abs() < 1e-9 {
                    on_floor(&near.0, &near.1, to, reach)
                } else {
                    // Up to what is over or under it, and then beside it.
                    let up = along(&near.0, &near.1, to, Vec3::Z, reach);
                    let flat = if a.z.abs() < 1e-9 { a } else { b };
                    let side = along(&near.0, &near.1, to + up.by, flat, reach);
                    let lines = up.lines.into_iter().chain(side.lines).collect();
                    bidcad_render_gpu::handle::Caught { by: up.by + side.by, lines }
                };
                if !c.lines.is_empty() {
                    by = [clean(by[0] + c.by.dot(a) / k), if two { clean(by[1] + c.by.dot(b) / k) } else { 0.0 }];
                    caught = c.lines;
                }
            }
            by
        };
        let v = &mut self.view3d;
        if let Some(h) = &mut v.hold.held {
            (h.by, h.caught) = (h.kept_in(by), caught);
            h.size_now(typed.is_some(), k);
            h.moved |= typed.is_some();
        }
        v.input.hovered = None;
        let camera = v.hold.held.as_ref().is_some_and(|h| matches!(h.on.on, On::Camera(_)));
        v.show_held(&self.session);
        if camera {
            self.show_cameras();
        }
        self.mark_handles();
        if !self.in3d() || self.halves.layout.is_some() {
            let drag = self.plan_drag();
            self.renderer.overlay(&self.session, &Overlay { drag, ..Overlay::default() });
        }
    }

    /// It is let go: the drawing changes, once. False: it was a click, for what is behind the handle.
    fn release_handle(&mut self, e: &p::PointerEvent, px: [f64; 2]) -> bool {
        let Some(h) = &mut self.view3d.hold.held else { return false };
        if !h.moved {
            if let (Part::Free, On::Camera(what)) = (h.pull.part, &h.on.on) {
                // The point of the camera itself: chosen, or looked through.
                let what = *what;
                self.view3d.hold.held = None;
                return self.click_camera(what, e);
            }
            // The second click of a double click is for what is behind it.
            if h.flat || matches!(h.pull.part, Part::Free | Part::Plane(_)) || self.view3d.input.pairs(px, e.time) {
                self.view3d.hold.held = None;
                self.mark_handles();
                return false;
            }
            // A click on an arrow or a ring asks for a number.
            h.asks = true;
            self.double3d(px, e.time);
            // A second click may be for a door behind it, that leaves the selection alone.
            self.view3d.input.had = self.session.selection();
            self.view3d.mark_handle(&self.session);
            self.tell_handle();
            return true;
        }
        let flat = h.flat;
        self.finish_handle();
        if !flat {
            self.mark3d(px, false, false);
        }
        self.tell_handle();
        true
    }

    /// The things stay where the handle has them.
    fn finish_handle(&mut self) {
        let Some(h) = self.view3d.hold.held.take() else { return };
        self.view3d.hold.copies = false;
        if matches!(h.on.on, On::Camera(_)) {
            if h.moved && h.by.iter().any(|b| *b != 0.0) {
                self.commit_camera();
            } else {
                self.view3d.drop_camera(&self.session);
            }
            self.show_cameras();
            self.mark_handles();
            return;
        }
        let made = h.command(h.metres).filter(|_| h.moved).map(|(id, ask)| self.session.execute(id, &ask));
        if h.copy
            && let Some(Ok(v)) = &made
        {
            // Whoever goes on goes on with the copy.
            let new = v.get("handles").and_then(Value::as_array).into_iter().flatten().filter_map(|h| Handle::parse_hex(h.as_str()?)).collect();
            self.session.set_selection(new);
        }
        if !matches!(made, Some(Ok(_))) {
            // Nothing changed: it is where it was. Else the next scene has it there.
            self.view3d.view.put_back();
        }
        // Nothing of it could be moved.
        let stuck = matches!(&made, Some(Ok(v)) if v.get("moved").and_then(Value::as_u64) == Some(0));
        let made = if stuck { Some(Err(engine::EngineError::Other("It is on a locked layer: unlock that to move it.".into()))) } else { made };
        self.report(made.map_or(Ok(()), |r| r.map(|_| ())));
        self.mark_handles();
        if !self.in3d() || self.halves.layout.is_some() {
            self.renderer.overlay(&self.session, &Overlay::default());
        }
    }

    /// The number of the part in the hand, all of it.
    fn type_handle(&mut self, text: &str) {
        let Some(h) = &mut self.view3d.hold.held else { return };
        let text: String = text.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect();
        h.text = Some(text).filter(|t| !t.is_empty());
        h.way = h.text.as_ref().map(|_| h.way.unwrap_or_else(|| h.pull.raw()));
        self.set_held(How::default());
        self.tell_handle();
    }

    /// A key while the handle is in the hand: a number, C for a copy, Enter. False: it is for something else.
    pub(crate) fn key_on_handle(&mut self, e: &p::KeyEvent) -> bool {
        let Some(h) = self.view3d.hold.held.as_ref().filter(|h| h.moved || h.asks) else { return false };
        if e.kind != p::KeyKind::Down || e.modifiers.ctrl || e.modifiers.meta {
            return false;
        }
        let mut text = h.text.clone().unwrap_or_default();
        let mut one = e.key.chars();
        match (e.key.as_str(), one.next().filter(|_| one.next().is_none())) {
            ("Enter", _) => {
                self.finish_handle();
                self.tell_handle();
                return true;
            }
            ("Backspace", _) => {
                text.pop();
            }
            (_, Some('c' | 'C')) if text.is_empty() => {
                let v = &mut self.view3d.hold;
                v.copies = !v.copies;
                let copies = v.copies;
                if let Some(h) = &mut v.held {
                    h.copy = copies;
                }
                self.tell_handle();
                return true;
            }
            (_, Some(c)) if c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | '\'' | '"' | '/') => text.push(c),
            // Units come after a number.
            (_, Some(c)) if !text.is_empty() && (c.is_ascii_alphabetic() || c == ' ') => text.push(c),
            _ => return false,
        }
        self.type_handle(&text);
        true
    }

    /// `view3d.handle`
    pub(crate) fn handle3d(&mut self, q: &p::Handle3dParams) -> Result<(), ErrorInfo> {
        if q.mode.is_some() || q.own_axes.is_some() {
            let told = self.view3d.handle_hint().is_some();
            self.view3d.drop_handle(&self.session);
            let v = &mut self.view3d.hold;
            (v.mode, v.own_axes) = (q.mode.unwrap_or(v.mode), q.own_axes.unwrap_or(v.own_axes));
            (v.seen, v.hover) = (Default::default(), None);
            self.mark_handles();
            if told {
                self.tell_handle();
            }
        }
        if let Some(left) = q.left {
            self.view3d.hold.left = if left.is_finite() { left.clamp(0.0, MAX_LEFT) } else { 0.0 };
        }
        if let Some(t) = &q.text {
            self.type_handle(t);
        }
        match q.act {
            Some(p::HandleAct::Done) => self.finish_handle(),
            Some(p::HandleAct::Drop) => {
                self.view3d.drop_handle(&self.session);
            }
            None => return Ok(()),
        }
        self.tell_handle();
        Ok(())
    }
}

#[cfg(test)]
#[path = "handles3d_tests.rs"]
mod tests;
