//! The handle on what is selected in the 3D view: arrows, squares, a middle and rings to move and
//! turn things without a command ([`bidcad_render_gpu::handle`] has its arithmetic).
//!
//! While it is pulled the things are only drawn elsewhere; the drawing changes once, by one
//! command, when it is let go. Escape puts everything back.

use std::sync::Arc;

use bidcad_engine::doc::{Drawing, EntityKind, Handle, Shape3d};
use bidcad_engine::geom::{Mat4, Vec3};
use bidcad_engine::{Session, outline, xf};
use bidcad_protocol as p;
use bidcad_render_gpu::handle::{Change, Figure, Handle as Grip, Part, Parts, Pull};
use serde_json::{Value, json};

use crate::facade::{CLICK_SLOP, Facade};
use crate::render::Renderer;
use crate::view3d::Host3d;

/// Angles it turns by, and those of somebody who wants it fine, degrees.
const TURNS: f64 = 15.0;
const TURNS_FINE: f64 = 1.0;
/// Fewest pixels of a step.
const STEP_PX: f64 = 3.0;

/// What the handle is on.
#[derive(Clone, Debug, PartialEq)]
struct Subject {
    handles: Vec<Handle>,
    grip: Grip,
}

/// A part of it in the hand.
#[derive(Clone, Debug)]
struct Held {
    on: Subject,
    pull: Pull,
    /// Where it was taken, and which finger has it.
    from: [f64; 2],
    finger: Option<i32>,
    moved: bool,
    /// What it comes to: along the axes of the part, drawing units or degrees.
    by: [f64; 2],
}

#[derive(Default)]
pub(crate) struct Hold {
    held: Option<Held>,
    hover: Option<Part>,
    /// What it is on, and for which drawing and selection that was found.
    seen: Option<(Arc<Drawing>, Vec<Handle>, Option<Subject>)>,
}

impl Hold {
    /// Somebody has hold of it.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    /// Things are on their way with it.
    pub fn pulls(&self) -> bool {
        self.held.as_ref().is_some_and(|h| h.moved)
    }
}

/// The length on a scale people count in that is at least `least`; metres and the drawing's feet and inches.
fn step(least: f64) -> f64 {
    let least = if least.is_finite() { least.clamp(1e-9, 1e9) } else { 1.0 };
    let ten = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0].into_iter().map(|k| k * ten).find(|s| *s >= least * 0.999).unwrap_or(10.0 * ten)
}

/// The nearest multiple of a step, written the shortest way.
fn rounded(v: f64, step: f64) -> f64 {
    let n = (v / step).round();
    // Dividing by the reciprocal gives the shortest decimal (0.3 instead of 0.30…04).
    let r = if step < 1.0 { n / (1.0 / step).round() } else { n * step };
    if r.is_finite() { r + 0.0 } else { v }
}

impl Host3d {
    /// What is selected and can be moved by the handle.
    fn subject(&mut self, s: &Session) -> Option<Subject> {
        let doc = &s.state().ok()?.doc;
        let selection = s.selection();
        if let Some(k) = &self.hold.seen
            && Arc::ptr_eq(&k.0, doc)
            && k.1 == selection
        {
            return k.2.clone();
        }
        let metres = bidcad_scene::metres_per_unit(doc);
        let mut handles = Vec::new();
        let mut all: Option<(Vec3, Vec3)> = None;
        for h in &selection {
            let Some(EntityKind::Model3d(m)) = doc.entity(*h).map(|e| &e.kind) else { continue };
            if matches!(m.shape, Shape3d::Tour { .. }) {
                continue;
            }
            let b = outline::box_of(m);
            if !(b.0.is_finite() && b.1.is_finite()) {
                continue;
            }
            handles.push(*h);
            all = Some(all.map_or(b, |a| {
                (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
            }));
        }
        let found = all.map(|(a, b)| {
            let at = Vec3::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, a.z) * metres;
            let axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z];
            let parts = Parts { moves: [true; 3], planes: [true; 3], free: true, turns: [true; 3], whole_rings: false };
            Subject { handles, grip: Grip { at, axes, parts } }
        });
        self.hold.seen = Some((Arc::clone(doc), selection, found.clone()));
        found
    }

    /// The handle where it can be taken now.
    fn grip(&mut self, s: &Session) -> Option<Subject> {
        let clear = self.walking || s.prompting() || self.on_tour();
        if clear { None } else { self.subject(s) }
    }

    /// Whether a grip at a pixel would be in the way of the handle.
    pub(crate) fn under_handle(&self, px: [f64; 2]) -> bool {
        self.hold.seen.as_ref().and_then(|k| k.2.as_ref()).is_some_and(|q| q.grip.covers(self.view.camera(), px))
    }

    /// Put the handle over the view as it is seen now.
    pub(crate) fn mark_handle(&mut self, s: &Session) {
        let figure = if let Some(h) = self.hold.held.as_ref().filter(|h| h.moved) {
            let grip = Grip { at: h.at(self.metres), ..h.on.grip };
            let turned = matches!(h.pull.part, Part::Turn(_)).then(|| (h.pull.from, h.by[0].to_radians()));
            Figure::held(&grip, self.view.camera(), h.pull.part, turned)
        } else {
            let lit = self.hold.held.as_ref().map(|h| h.pull.part).or(self.hold.hover);
            self.grip(s).map(|q| Figure::of(&q.grip, self.view.camera(), lit)).unwrap_or_default()
        };
        self.view.set_handle(figure);
    }

    /// Give up what is pulled. False without anything.
    pub(crate) fn drop_handle(&mut self, s: &Session) -> bool {
        let Some(h) = self.hold.held.take() else { return false };
        self.view.put_back();
        self.mark_handle(s);
        h.moved
    }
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
        }
    }

    /// Where the handle is now.
    fn at(&self, metres: f64) -> Vec3 {
        match self.change(metres) {
            Change::Move(v) => self.on.grip.at + v,
            Change::Turn { .. } => self.on.grip.at,
        }
    }

    /// The command that does it.
    fn command(&self, metres: f64) -> Option<(&'static str, Value)> {
        let handles: Vec<String> = self.on.handles.iter().map(|h| h.hex()).collect();
        let v = |v: Vec3| json!([v.x, v.y, v.z]);
        if self.by.iter().all(|b| *b == 0.0) {
            return None;
        }
        Some(match self.pull.part {
            Part::Turn(_) => {
                let ([axis, _], _) = self.pull.ways();
                ("3drotate", json!({ "handles": handles, "axis": v(axis), "angle": self.by[0], "at": v(self.on.grip.at * (1.0 / metres)) }))
            }
            _ => {
                let ([a, b], _) = self.pull.ways();
                ("3dmove", json!({ "handles": handles, "by": v(a * self.by[0] + b * self.by[1]) }))
            }
        })
    }
}

impl<R: Renderer> Facade<R> {
    /// The handle takes the pointer before what is behind it. False: it is not for the handle.
    pub(crate) fn pointer_on_handle(&mut self, e: &p::PointerEvent, px: [f64; 2]) -> bool {
        let touch = e.pointer == Some(p::PointerType::Touch);
        let finger = if touch { Some(e.pointer_id.unwrap_or(0)) } else { None };
        if let Some(h) = &self.view3d.hold.held {
            if h.finger != finger {
                return true;
            }
            match (e.kind, e.button) {
                (p::PointerKind::Leave, _) => {
                    self.view3d.drop_handle(&self.session);
                }
                (p::PointerKind::Move, _) => self.pull_handle(px, e.modifiers.shift),
                (p::PointerKind::Up, 0) => {
                    self.pull_handle(px, e.modifiers.shift);
                    return self.release_handle();
                }
                _ => {}
            }
            return true;
        }
        match (e.kind, e.button) {
            (p::PointerKind::Down, 0) => {
                let v = &mut self.view3d;
                let Some(on) = v.grip(&self.session).filter(|_| v.input.window_free()) else { return false };
                let Some(part) = on.grip.hit(v.view.camera(), px, touch) else { return false };
                let Some(pull) = Pull::new(&on.grip, v.view.camera(), part, px) else { return false };
                v.hold.held = Some(Held { on, pull, from: px, finger, moved: false, by: [0.0; 2] });
                self.activate(p::Half3d::Model);
                self.view3d.mark_handle(&self.session);
                true
            }
            (p::PointerKind::Move | p::PointerKind::Leave, _) => {
                let v = &mut self.view3d;
                let free = !touch && e.kind == p::PointerKind::Move && !v.input.busy() && !v.cams.hovers();
                let hover = v.grip(&self.session).filter(|_| free).and_then(|q| q.grip.hit(v.view.camera(), px, false));
                if v.hold.hover != hover {
                    v.hold.hover = hover;
                    v.mark_handle(&self.session);
                }
                if hover.is_some() {
                    v.input.at = Some(px);
                    v.input.hovered = None;
                    self.mark3d(px, e.modifiers.shift, false);
                }
                hover.is_some()
            }
            _ => false,
        }
    }

    fn pull_handle(&mut self, px: [f64; 2], fine: bool) {
        let v = &mut self.view3d;
        let Some(h) = &mut v.hold.held else { return };
        if !h.moved && (px[0] - h.from[0]).hypot(px[1] - h.from[1]) <= CLICK_SLOP {
            return;
        }
        let c = v.view.camera();
        h.moved = true;
        h.pull.go(c, px, fine);
        let raw = h.pull.raw();
        h.by = match h.pull.part {
            Part::Turn(_) => [rounded(raw[0].to_degrees(), if fine { TURNS_FINE } else { TURNS }), 0.0],
            _ => {
                let size = c.pixel_size(c.depth(h.on.grip.at)) / v.metres;
                let by = step(size * if fine { STEP_PX / 10.0 } else { STEP_PX });
                raw.map(|r| rounded(r / v.metres, by))
            }
        };
        let (by, handles) = (h.matrix(v.metres), h.on.handles.clone());
        let shadows = !v.view.is_large();
        v.view.carry(&handles, &by, shadows);
        v.input.hovered = None;
        v.mark_handle(&self.session);
        self.mark3d(px, false, false);
    }

    /// It is let go: the drawing changes, once. False: it was a click, for what is behind the handle.
    fn release_handle(&mut self) -> bool {
        let Some(h) = self.view3d.hold.held.take() else { return false };
        if !h.moved {
            self.view3d.mark_handle(&self.session);
            return false;
        }
        let made = h.command(self.view3d.metres).map(|(id, ask)| self.session.execute(id, &ask));
        if !matches!(made, Some(Ok(_))) {
            // Nothing changed: it is where it was. Else the next scene has it there.
            self.view3d.view.put_back();
        }
        self.report(made.map_or(Ok(()), |r| r.map(|_| ())));
        self.view3d.mark_handle(&self.session);
        true
    }
}

#[cfg(test)]
#[path = "handles3d_tests.rs"]
mod tests;
