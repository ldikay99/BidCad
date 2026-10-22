//! What the pointer means outside a command's own prompts: the grip under the cursor (cold grips
//! of the selection, dynamic block grips), lasso selection, and the display formatting of the
//! distances and angles the UI shows beside the cursor (tracking tooltips).
//!
//! The UI never hit-tests: it forwards the pointer and the engine answers with these.

use bidcad_doc::dynblock::{self, GripPart, GripShape};
use bidcad_doc::{EntityKind, Handle};
use bidcad_geom::Vec2;

use crate::grips::{GripAction, grip_actions};
use crate::{Input, Result, Session, cmd, select, units};

/// At most this many selected objects are searched for the grip under the cursor (the renderer
/// draws the grips of no more either).
pub const MAX_GRIP_OBJECTS: usize = 1000;
/// Most points in one lasso (input-derived: a cap on the work per selection).
pub const MAX_LASSO_POINTS: usize = 10_000;

/// A grip under the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripHit {
    /// Grip `index` of `handle` (an index into `EntityKind::grips`).
    Object { handle: Handle, index: usize, at: Vec2 },
    /// A dynamic block reference's parameter grip.
    Dynamic { handle: Handle, node: i32, part: GripPart, at: Vec2 },
}

impl GripHit {
    pub fn at(&self) -> Vec2 {
        match self {
            GripHit::Object { at, .. } | GripHit::Dynamic { at, .. } => *at,
        }
    }
}

impl Session {
    /// The grip of a selected object under the cursor at `p`, when grips show and no command is
    /// running: within GRIPSIZE (+2) pixels, the nearest one. Objects on locked layers have no
    /// usable grips.
    pub fn grip_at(&self, p: Vec2) -> Option<GripHit> {
        // A selection window being closed takes the click, wherever it lands.
        if self.running.is_some() || self.pending_window.is_some() || self.lisp_prompt().is_some() || !p.is_finite() {
            return None;
        }
        let sel = self.selection();
        if sel.is_empty() || !self.shows_grips(sel.len()) {
            return None;
        }
        let d = self.doc().ok()?;
        let tol = self.pixel_size() * (self.settings.gripsize.clamp(1.0, 64.0) + 2.0);
        let near = |g: Vec2| (g.x - p.x).abs() <= tol && (g.y - p.y).abs() <= tol;
        let mut best: Option<(f64, GripHit)> = None;
        let mut offer = |dist: f64, hit: GripHit| {
            if best.is_none_or(|(d0, _)| dist < d0) {
                best = Some((dist, hit));
            }
        };
        for h in sel.into_iter().take(MAX_GRIP_OBJECTS) {
            if cmd::curves::is_locked(self, h) {
                continue;
            }
            let Some(e) = d.entity(h) else { continue };
            for (index, g) in e.kind.grips().into_iter().enumerate() {
                if near(g) {
                    offer(g.dist(p), GripHit::Object { handle: h, index, at: g });
                }
            }
            if matches!(e.kind, EntityKind::Insert(_)) {
                for g in dynblock::grips(d, h) {
                    // A list grip is chosen from, not dragged.
                    if g.shape != GripShape::List && near(g.at) {
                        offer(g.at.dist(p), GripHit::Dynamic { handle: h, node: g.node, part: g.part, at: g.at });
                    }
                }
            }
        }
        best.map(|(_, hit)| hit)
    }

    /// The multifunctional options of an object's grip (the grip menu shown on hover): Add/Remove
    /// Vertex, Convert to Arc/Line, Lengthen, Radius. Empty for grips that only stretch.
    pub fn grip_menu(&self, handle: Handle, index: usize) -> Vec<GripAction> {
        self.doc().ok().and_then(|d| d.entity(handle)).map(|e| grip_actions(&e.kind, index)).unwrap_or_default()
    }

    /// Start editing the grip `hit` (the UI's click on a grip): an object's grip becomes hot in
    /// STRETCH; a dynamic block grip starts its drag.
    pub fn start_grip(&mut self, hit: GripHit) -> Result<()> {
        match hit {
            GripHit::Object { handle, index, .. } => self.start_grip_edit(&[(handle, index)]),
            GripHit::Dynamic { handle, node, part, .. } => self.start_dyn_grip(handle, node, part),
        }
    }

    /// Select with a lasso (a free-hand polygon, drawing units): `crossing` takes what it touches,
    /// otherwise what lies entirely inside. At a command's "Select objects" the objects go to the
    /// command; with no command running they join or leave the selection by the PICKADD and Shift
    /// rules of a selection window. Fewer than three distinct points select nothing.
    pub fn lasso_select(&mut self, polygon: &[Vec2], crossing: bool, shift: bool) -> Result<()> {
        self.pending_window = None;
        let poly: Vec<Vec2> = polygon.iter().copied().filter(|p| p.is_finite()).take(MAX_LASSO_POINTS).collect();
        let mut distinct = poly.clone();
        distinct.dedup_by(|a, b| a.near(*b, 1e-12));
        if distinct.len() < 3 {
            return Ok(());
        }
        let selecting = match self.running.as_ref() {
            None => self.lisp_prompt().is_none(),
            Some(_) => self.select_mode.is_none() && self.current_prompt().is_some_and(|p| p.accept.select),
        };
        if !selecting {
            return Ok(());
        }
        let hs = select::select_polygon(self.doc()?, &self.space(), &distinct, crossing);
        let hs = cmd::groups::expand(self, hs);
        if self.running.is_some() {
            return self.input(Input::Pick(hs));
        }
        self.idle_window_result(hs, shift);
        Ok(())
    }

    /// A distance as the drawing shows lengths (LUNITS, LUPREC).
    pub fn format_length(&self, v: f64) -> String {
        let (lunits, luprec) = self.doc().map(|d| (d.header.i64("LUNITS", 2), d.header.i64("LUPREC", 4))).unwrap_or((2, 4));
        units::format_distance(v, lunits, luprec)
    }

    /// A direction (radians, counter-clockwise from +X) as the drawing shows angles (AUNITS,
    /// AUPREC, measured from ANGBASE in the ANGDIR sense).
    pub fn format_direction(&self, a: f64) -> String {
        let (aunits, auprec) = self.doc().map(|d| (d.header.i64("AUNITS", 0), d.header.i64("AUPREC", 0))).unwrap_or((0, 0));
        let shown = self.angle_settings().shown(a);
        let text = units::format_angle(shown, aunits, auprec);
        if aunits == 0 { format!("{text}°") } else { text }
    }
}

#[cfg(test)]
#[path = "interact_tests.rs"]
mod tests;
