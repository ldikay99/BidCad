//! The plan and the 3D view side by side: where the halves lie on the canvas, which one an event
//! is for, and which one is in use.
//!
//! The canvas stays one: the main thread sends events in its pixels and lays its controls out by
//! the rectangles it is told. A press belongs to the half it began in until every button and finger
//! is up, so a drag that leaves its half never ends up in the other one.

use std::collections::BTreeMap;

use bidcad_engine::View;
use bidcad_engine::cmd::SplitView;
use bidcad_engine::doc::{Handle, Space};
use bidcad_protocol::{CanvasRect, Half3d, PointerEvent, PointerKind, Split3dInfo, SplitDirection};

use crate::facade::{Facade, Fallible, finite};
use crate::render::{Overlay, Renderer};
use crate::view3d::showing;

/// Room between the halves for the divider, CSS pixels.
const GAP: f64 = 6.0;
/// Shortest side of a half along the way the canvas is divided, and across it.
const MIN_ALONG: f64 = 200.0;
const MIN_ACROSS: f64 = 160.0;
/// Most buttons and fingers followed.
const MAX_CONTACTS: usize = 32;

/// Where the halves are: whole device pixels, so nothing is resampled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub plan: CanvasRect,
    pub model: CanvasRect,
    /// The same in device pixels: x, y, width, height.
    pub device: [[u32; 4]; 2],
    pub stacked: bool,
}

impl Layout {
    pub fn of(&self, half: Half3d) -> CanvasRect {
        if half == Half3d::Plan { self.plan } else { self.model }
    }

    /// The half at a point of the canvas; the gap goes to the nearer one.
    pub fn at(&self, x: f64, y: f64) -> Half3d {
        let (v, p, m) = if self.stacked { (y, self.plan.y, self.model.y) } else { (x, self.plan.x, self.model.x) };
        let (first, second) = if p <= m { (self.plan, self.model) } else { (self.model, self.plan) };
        let middle = if self.stacked { (first.y + first.height + second.y) / 2.0 } else { (first.x + first.width + second.x) / 2.0 };
        if (v < middle) == (p <= m) { Half3d::Plan } else { Half3d::Model }
    }
}

/// Divide a canvas of `width` x `height` CSS pixels. None when it is too small for two halves.
pub(crate) fn layout(width: f64, height: f64, dpr: f64, how: &SplitView) -> Option<Layout> {
    let wide = width >= height;
    let fits = |stacked: bool| {
        let (along, across) = if stacked { (height, width) } else { (width, height) };
        along >= 2.0 * MIN_ALONG + GAP && across >= MIN_ACROSS
    };
    let wanted = match how.direction {
        "columns" => false,
        "rows" => true,
        _ => !wide,
    };
    // The other way when only that leaves two usable halves.
    let stacked = if fits(wanted) {
        wanted
    } else if fits(!wanted) {
        !wanted
    } else {
        return None;
    };
    let (w, h) = ((width * dpr).round(), (height * dpr).round());
    let (along, across) = if stacked { (h, w) } else { (w, h) };
    let gap = (GAP * dpr).round().max(1.0);
    let least = (MIN_ALONG * dpr).ceil();
    let room = along - gap;
    let plan = (room * how.ratio).round().clamp(least, (room - least).max(least));
    let model = room - plan;
    let (p0, m0) = if how.swap { (model + gap, 0.0) } else { (0.0, plan + gap) };
    let part = |from: f64, size: f64| if stacked { [0.0, from, across, size] } else { [from, 0.0, size, across] };
    let device = [part(p0, plan), part(m0, model)];
    let [a, b] = device.map(|[x, y, w, h]| CanvasRect { x: x / dpr, y: y / dpr, width: w / dpr, height: h / dpr });
    // Sizes were checked on the way in: they are whole and small.
    Some(Layout { plan: a, model: b, device: device.map(|r| r.map(|v| v.max(0.0) as u32)), stacked })
}

pub(crate) fn half_of(name: &str) -> Half3d {
    if name == "model" { Half3d::Model } else { Half3d::Plan }
}

pub(crate) fn half_name(half: Half3d) -> &'static str {
    if half == Half3d::Model { "model" } else { "plan" }
}

pub(crate) fn direction_of(name: &str) -> SplitDirection {
    match name {
        "columns" => SplitDirection::Columns,
        "rows" => SplitDirection::Rows,
        _ => SplitDirection::Auto,
    }
}

/// How much farther out the views of a drawing look since they share the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fitted {
    /// Drawing units per pixel of the plan, now over alone.
    pub plan: f64,
    /// Height of its half, and the canvas, when that was last so.
    pub height: f64,
    pub canvas: (f64, f64),
    /// The camera's distance, now over alone.
    pub model: f64,
}

/// The canvas and what is on it.
#[derive(Debug, Default)]
pub(crate) struct Halves {
    /// Size of the whole canvas, CSS pixels.
    pub canvas: (f64, f64),
    pub layout: Option<Layout>,
    /// What the renderer and the views were last told: canvas, pixel ratio, layout.
    pub applied: Option<((f64, f64), f64, Option<Layout>)>,
    /// The half that was in use, to notice when another one is.
    used: Half3d,
    /// The 3D view had the canvas to itself.
    pub alone: bool,
    /// The half the pointer is in.
    pub over: Option<Half3d>,
    /// The half that holds the buttons and fingers that are down.
    held: Option<Half3d>,
    contacts: Vec<(i32, i16)>,
    /// What the plan was told the pointer is over in 3D.
    pub told: Option<Handle>,
    pub fitted: BTreeMap<u64, Fitted>,
}

impl Halves {
    /// The half an event is for.
    pub fn route(&mut self, e: &PointerEvent, layout: &Layout) -> Half3d {
        // Whoever knows the point of the drawing means the plan.
        if e.world.is_some() {
            return Half3d::Plan;
        }
        let here = layout.at(e.x, e.y);
        let id = e.pointer_id.unwrap_or(0);
        match e.kind {
            PointerKind::Down => {
                // Its release got lost: it does not hold anything any more.
                if self.contacts.contains(&(id, e.button)) {
                    self.contacts.clear();
                }
                if self.contacts.is_empty() {
                    self.held = Some(here);
                }
                if self.contacts.len() < MAX_CONTACTS {
                    self.contacts.push((id, e.button));
                }
                self.held.unwrap_or(here)
            }
            PointerKind::Up => {
                let half = self.held.unwrap_or(here);
                self.contacts.retain(|c| *c != (id, e.button));
                if self.contacts.is_empty() {
                    self.held = None;
                }
                half
            }
            PointerKind::Leave => {
                let half = self.held.or(self.over).unwrap_or(here);
                self.contacts.retain(|c| c.0 != id);
                if self.contacts.is_empty() {
                    self.held = None;
                }
                half
            }
            PointerKind::Move => self.held.unwrap_or(here),
        }
    }

    /// The halves are elsewhere now: nothing is held in them.
    pub fn let_go(&mut self) {
        (self.held, self.over) = (None, None);
        self.contacts.clear();
    }

    pub fn held(&self) -> bool {
        self.held.is_some()
    }
}

impl<R: Renderer> Facade<R> {
    /// The 3D view is on the canvas, on all of it or in its half.
    pub(crate) fn shows3d(&self) -> bool {
        showing(&self.session) && (self.halves.layout.is_some() || !self.asks_for_both() || self.active() == Half3d::Model)
    }

    /// The keyboard and the view tools are for the 3D view: it has the canvas, or its half is in
    /// use. Pointers go where they point ([`Facade::pointer`]).
    pub(crate) fn in3d(&self) -> bool {
        showing(&self.session) && (!self.asks_for_both() || self.active() == Half3d::Model)
    }

    fn asks_for_both(&self) -> bool {
        self.session.state().is_ok_and(|st| st.view3d.split)
    }

    pub(crate) fn active(&self) -> Half3d {
        half_of(self.session.split_view.active)
    }

    /// `half` is in use from now on. Keys held in the 3D view do not go on by themselves.
    pub(crate) fn activate(&mut self, half: Half3d) {
        self.session.split_view.active = half_name(half);
        self.follow_active();
    }

    /// A command may have said which half is in use, too.
    fn follow_active(&mut self) {
        let now = self.active();
        if std::mem::replace(&mut self.halves.used, now) != now && now == Half3d::Plan {
            self.view3d.let_go_of_keys();
        }
    }

    /// The canvas has room for the plan and the 3D view.
    pub(crate) fn has_room(&self) -> bool {
        let (w, h) = self.halves.canvas;
        layout(w, h, self.dpr, &self.session.split_view).is_some()
    }

    /// Lay the canvas out as the drawing shown asks for, and tell the renderer and the views when
    /// that changed. After everything that may have changed it: a command, another drawing or
    /// space, the size of the window.
    pub(crate) fn arrange(&mut self) {
        let (w, h) = self.halves.canvas;
        // No size yet.
        if w < 1.0 || h < 1.0 {
            return;
        }
        let both = self.asks_for_both() && showing(&self.session);
        let new = if both { layout(w, h, self.dpr, &self.session.split_view) } else { None };
        let old = self.halves.layout;
        if both && self.halves.alone {
            // It was looked at: it stays in use beside the plan.
            self.activate(Half3d::Model);
        }
        self.halves.alone = !both && showing(&self.session);
        self.follow_active();
        let next = Some(((w, h), self.dpr, new));
        if self.halves.applied != next {
            self.halves.applied = next;
            self.halves.layout = new;
            let whole = CanvasRect { x: 0.0, y: 0.0, width: w, height: h };
            let (plan, model) = new.map_or((whole, whole), |l| (l.plan, l.model));
            self.session.viewport_px = (plan.width.max(1.0), plan.height.max(1.0));
            self.view3d.resize(model.width, model.height, self.dpr);
            self.renderer.divide(new.as_ref());
            let places = |l: &Option<Layout>| l.map(|l| (l.stacked, l.plan.x <= l.model.x && l.plan.y <= l.model.y));
            if places(&old) != places(&new) {
                self.let_go();
            }
        }
        self.fit_views(both && new.is_some());
        self.show_cameras();
        self.show_plan_handle();
    }

    /// The pointers are over something else now: drags and half-drawn windows end where they are.
    /// The command that runs goes on.
    fn let_go(&mut self) {
        self.halves.let_go();
        (self.press, self.pan, self.grip_press) = (None, None, None);
        self.view3d.input.let_go();
        self.view3d.drop_handle(&self.session);
        self.view3d.view.set_over(Default::default());
        self.hover_in_plan(None);
        self.renderer.overlay(&self.session, &Overlay::default());
    }

    /// The plan `k` times farther out (or closer).
    fn scale_plan(&mut self, k: f64) {
        if let Ok(st) = self.session.state_mut()
            && k.is_finite()
            && k > 0.0
            && st.space == Space::Model
        {
            let v = st.view();
            st.set_view_quiet(View { center: v.center, height: v.height * k });
        }
    }

    /// What a view shows on the whole canvas still shows in its half: both look from farther away
    /// while they share it, and come back when they do not.
    fn fit_views(&mut self, both: bool) {
        let Ok(st) = self.session.state() else { return };
        // A sheet has the canvas while it shows; the model waits as it is.
        if st.space != Space::Model {
            return;
        }
        let (uid, asked) = (st.uid, st.view3d.fit.is_some());
        let known = self.halves.fitted.get(&uid).copied();
        let ((w, h), plan) = (self.halves.canvas, self.session.viewport_px);
        match (both, known) {
            (true, None) => {
                let open: Vec<u64> = self.session.docs.iter().map(|d| d.uid).collect();
                self.halves.fitted.retain(|k, _| open.contains(k));
                // Heights in drawing units: the width that showed still does.
                let k = ((w / h) * (plan.1 / plan.0)).max(1.0);
                self.scale_plan(k);
                let model = if self.view3d.walking { 1.0 } else { self.view3d.farther((w, h)) };
                // Everything asked for is fitted into the half, from that much farther away as well.
                if !asked {
                    self.view3d.look_from(&mut self.session, model);
                }
                self.halves.fitted.insert(uid, Fitted { plan: k * h / plan.1, height: plan.1, canvas: (w, h), model });
            }
            (true, Some(f)) if f.height != plan.1 || f.canvas != (w, h) => {
                // Moving the divider uncovers more of the plan, it does not zoom it. A window of
                // another size does, as it does without halves.
                if f.canvas == (w, h) {
                    self.scale_plan(plan.1 / f.height);
                }
                self.halves.fitted.insert(uid, Fitted { height: plan.1, canvas: (w, h), ..f });
            }
            (false, Some(f)) => {
                self.halves.fitted.remove(&uid);
                self.scale_plan(h / f.height / f.plan);
                if !self.view3d.walking && !asked {
                    self.view3d.look_from(&mut self.session, 1.0 / f.model);
                }
            }
            _ => {}
        }
    }

    /// A pointer event over the halves.
    pub(crate) fn pointer_in_half(&mut self, e: &PointerEvent, l: &Layout) -> Fallible<()> {
        finite(e.x, "x")?;
        finite(e.y, "y")?;
        let half = self.halves.route(e, l);
        let within = |half: Half3d| {
            let r = l.of(half);
            PointerEvent { x: e.x - r.x, y: e.y - r.y, ..e.clone() }
        };
        if let Some(was) = self.halves.over.filter(|was| *was != half) {
            // The other half has no pointer any more.
            let out = PointerEvent { kind: PointerKind::Leave, button: -1, ..within(was) };
            self.halves.over = None;
            if was == Half3d::Plan {
                self.pointer2d(&out)?
            } else {
                self.pointer3d(&out)?
            }
            self.hover_in_plan(None);
        }
        self.halves.over = (e.kind != PointerKind::Leave || self.halves.held()).then_some(half);
        let presses = e.kind == PointerKind::Down;
        if presses && e.button == 0 {
            // A window begun in the other half is given up.
            if half == Half3d::Model {
                self.session.pending_window = None;
            } else {
                self.view3d.input.cancel_window();
            }
        }
        // Looking around while a command runs does not take it to the other half; answering it there
        // does ([`Facade::click3d`]).
        if presses && (!self.session.prompting() || (half == Half3d::Plan && e.button == 0)) {
            self.activate(half);
        }
        let q = within(half);
        if half == Half3d::Plan {
            self.pointer2d(&q)?;
            self.hover_from_plan(e.kind == PointerKind::Leave);
        } else {
            self.pointer3d(&q)?;
            self.hover_in_plan(self.view3d.input.hovered);
        }
        Ok(())
    }

    /// The 3D view marks what the pointer is over in the plan.
    fn hover_from_plan(&mut self, left: bool) {
        let s = &self.session;
        let hovers = !left && s.previews_selection() && s.pending_window.is_none() && self.pan.is_none() && !self.halves.held();
        let found = s.state().ok().filter(|_| hovers).and_then(|st| bidcad_render_gpu::scene::hovered(s, st, s.cursor, s.pixel_size()));
        // Things that are only in the plan change nothing in 3D.
        let found = found.filter(|h| self.view3d.view.bounds_of(&[*h]).is_some());
        if self.view3d.input.hovered != found {
            self.view3d.input.hovered = found;
            self.view3d.view.highlight(&self.session.selection(), found);
        }
    }

    /// The plan marks what the pointer is over in the 3D view.
    fn hover_in_plan(&mut self, hovered: Option<Handle>) {
        if self.halves.told != hovered {
            self.halves.told = hovered;
            self.renderer.overlay(&self.session, &Overlay { hover: hovered, drag: self.plan_drag(), ..Overlay::default() });
        }
    }

    /// What the main thread lays its controls out by.
    pub(crate) fn split_info(&self) -> Option<Split3dInfo> {
        if !self.asks_for_both() {
            return None;
        }
        let (how, l) = (&self.session.split_view, self.halves.layout);
        Some(Split3dInfo {
            shown: l.is_some(),
            plan: l.map_or_else(CanvasRect::default, |l| l.plan),
            model: l.map_or_else(CanvasRect::default, |l| l.model),
            stacked: l.is_some_and(|l| l.stacked),
            ratio: how.ratio,
            swap: how.swap,
            direction: direction_of(how.direction),
            active: self.active(),
        })
    }
}

#[cfg(test)]
#[path = "split_tests.rs"]
mod tests;
