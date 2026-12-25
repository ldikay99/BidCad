//! Cameras that can be seen: the way of the animation in the view with its keys, the saved cameras,
//! and the camera that moves, over the model and over the plan alike.
//!
//! A click chooses a key or a camera, a double click looks through it. A key is dragged to where the
//! eye should be, level (with Alt, or by the handle above it: up and down); the way between two keys
//! bends to the pointer, by a key at that moment. What is chosen has handles for what it looks at and
//! for its lens. While something is dragged everybody sees what it will be; the drawing changes
//! once, when it is let go.

use std::sync::Arc;

use bidcad_engine::Session;
use bidcad_engine::doc::{Drawing, EntityKind, Handle, Model3d, Shape3d, Space};
use bidcad_engine::geom::Vec3;
use bidcad_protocol as p;
use bidcad_render_gpu::marks::{Dot, Line, Marks, Tone};
use bidcad_render_gpu::view3d::Pose3d;
use bidcad_scene::tour::lens_of;
use serde_json::{Value, json};

use crate::facade::{CLICK_SLOP, Facade};
use crate::render::Renderer;
use crate::tour3d::Play;
use crate::view3d::Host3d;

/// Points of the way between two keys.
const POINTS: usize = 16;
/// Most pieces of the way that are looked at for walls, and most marks of seconds.
const MAX_TESTED: usize = 6000;
const MAX_SECONDS: usize = 3600;
/// Longest piece of the way, metres.
const PIECE: f64 = 0.5;
/// Most bodies drawn.
const MAX_BODIES: usize = 300;
/// How near a handle and the way are taken, CSS pixels, by a mouse and by a finger.
const REACH: f64 = 9.0;
const REACH_WAY: f64 = 6.0;
const REACH_FINGER: f64 = 22.0;
/// From the eye to the picture of a camera, and to its handle for up and down, metres.
const DEEP: f64 = 0.5;
const ABOVE: f64 = 0.45;
/// The small picture of the camera that is moved: what part of the view it is wide, its least and most, and how far from the
/// edges it stands, CSS pixels.
const PICTURE: (f64, f64, f64) = (0.3, 150.0, 260.0);
const EDGE: f64 = 8.0;
/// Room for the switches above a view less wide than this, and for the tools below.
const NARROW: f64 = 740.0;
const SWITCHES: f64 = 56.0;
const TOOLS: f64 = 92.0;
/// Longest step of a drag, metres: farther the pointer is near the horizon.
const MAX_STEP: f64 = 50.0;
/// While it plays, the camera in the plan moves so often, ms.
const PLAN_MS: f64 = 66.0;

/// A camera somebody can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    /// Of the animation in the view, from 0.
    Key(usize),
    Saved(Handle),
}

/// What is taken of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum What {
    Eye(Who),
    Target(Who),
    Lens(Who),
    /// The eye, up and down.
    Height(Who),
    /// How it leans, about the way it looks: degrees, as the x of a point.
    Roll(Who),
    /// The way of the animation at a moment.
    Way(f64),
}

/// A camera as it is drawn; metres.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Body {
    pub eye: Vec3,
    pub target: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    fov: f64,
    /// Radians.
    pub lean: f64,
    name: String,
}

impl Body {
    /// The view through it.
    fn pose(&self) -> Pose3d {
        let f = self.forward;
        Pose3d {
            target: self.target,
            distance: (self.target - self.eye).len().max(1e-3),
            azimuth: f.x.atan2(f.y),
            elevation: (-f.z).clamp(-1.0, 1.0).asin(),
            fov: self.fov,
            parallel: false,
        }
    }

    /// To its right, level.
    pub fn level(&self) -> Vec3 {
        let side = self.forward.cross(Vec3::Z);
        if side.len() > 1e-6 { side.normalized() } else { Vec3::new(1.0, 0.0, 0.0) }
    }

    /// How far up it looks, radians.
    pub fn tilt(&self) -> f64 {
        self.forward.z.clamp(-1.0, 1.0).asin()
    }

    fn new(eye: Vec3, target: Vec3, fov: f64, roll: f64, name: String) -> Body {
        let v = target - eye;
        let forward = if v.len() > 1e-9 { v.normalized() } else { Vec3::new(0.0, 1.0, 0.0) };
        let side = forward.cross(Vec3::Z);
        // Straight down or up any side will do.
        let level = if side.len() > 1e-6 { side.normalized() } else { Vec3::new(1.0, 0.0, 0.0) };
        let (up, (s, c)) = (level.cross(forward), roll.sin_cos());
        Body { eye, target, right: level * c - up * s, up: up * c + level * s, forward, fov: fov.clamp(0.01, 3.1), lean: roll, name }
    }

    fn saved(m: &Model3d, metres: f64) -> Option<Body> {
        let Shape3d::Camera { fov, .. } = m.shape else { return None };
        let r = &m.placement.m;
        let column = |i: usize| Vec3::new(*r[0].get(i).unwrap_or(&0.0), *r[1].get(i).unwrap_or(&0.0), *r[2].get(i).unwrap_or(&0.0));
        let (eye, forward) = (column(3) * metres, -column(2).normalized());
        if !(eye.is_finite() && forward.is_finite() && fov.is_finite()) {
            return None;
        }
        let far = m.info.get("distance").and_then(|t| t.parse::<f64>().ok()).filter(|d| *d > 0.0 && d.is_finite()).map_or(3.0, |d| d * metres);
        let up = column(1).normalized();
        let mut b = Body::new(eye, eye + forward * far, fov, 0.0, m.name.clone());
        if up.is_finite() {
            (b.up, b.right) = (up, forward.cross(up));
        }
        Some(b)
    }

    /// The middle of the right edge of its picture: where its lens is changed.
    fn edge(&self) -> Vec3 {
        self.eye + self.forward * DEEP + self.right * (DEEP * (self.fov / 2.0).tan().min(4.0))
    }

    fn handle(&self, what: What) -> Vec3 {
        match what {
            What::Target(_) => self.target,
            What::Lens(_) => self.edge(),
            What::Height(_) => self.eye + Vec3::Z * ABOVE,
            What::Eye(_) | What::Way(_) | What::Roll(_) => self.eye,
        }
    }

    /// Its lines: what it sees, and with `whole` its case.
    fn draw(&self, out: &mut Marks, tone: Tone, whole: bool) {
        let width = if tone == Tone::Quiet { 1.0 } else { 1.4 };
        let mut line = |a: Vec3, b: Vec3| out.lines.push(Line { a, b, tone, width });
        let (w, middle) = ((self.fov / 2.0).tan().min(4.0) * DEEP, self.eye + self.forward * DEEP);
        let h = w * 9.0 / 16.0;
        let corner = |x: f64, y: f64| middle + self.right * (w * x) + self.up * (h * y);
        let c = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
        for (i, a) in c.iter().enumerate() {
            line(self.eye, *a);
            if let Some(b) = c.get((i + 1) % 4) {
                line(*a, *b);
            }
        }
        // Which side is up.
        let top = middle + self.up * (h * 1.45);
        line(corner(-0.35, 1.08), top);
        line(top, corner(0.35, 1.08));
        line(corner(-0.35, 1.08), corner(0.35, 1.08));
        if whole {
            let (r, u, b) = (self.right * 0.06, self.up * 0.08, self.forward * -0.24);
            let ring = [r + u, u - r, -r - u, r - u].map(|v| self.eye + v);
            for (i, a) in ring.iter().enumerate() {
                line(*a, *a + b);
                if let Some(n) = ring.get((i + 1) % 4) {
                    line(*a, *n);
                    line(*a + b, *n + b);
                }
            }
        }
    }
}

/// Somebody drags one.
#[derive(Clone, Debug)]
struct Drag {
    what: What,
    /// Where the button went down and where the pointer was last, pixels.
    from: [f64; 2],
    last: [f64; 2],
    /// Where what is dragged is now, metres.
    at: Vec3,
    /// The camera as it was.
    body: Option<Body>,
    /// The keys that go along, and those that were chosen.
    with: Vec<(usize, Vec3)>,
    had: Vec<usize>,
    began: Vec3,
    moved: bool,
    /// By the handle: every digit counts.
    exact: bool,
    /// What `model3d.tour.change` or `camera.edit` will be asked.
    ask: Option<Value>,
}

#[derive(Default)]
pub(crate) struct Cams {
    drag: Option<Drag>,
    hover: Option<What>,
    /// The way as it is drawn, and what it was made of: the version of the tour, the scenes built.
    way: Option<((u64, u32, bool), Marks)>,
    /// Its pieces with the moments they begin and end.
    pieces: Vec<[(f64, Vec3); 2]>,
    /// The 3D view has the way of this key.
    given: Option<(u64, u32, bool)>,
    /// What can be taken now, and whether it shows in the 3D view as well.
    handles: Vec<(What, Vec3, bool)>,
    /// The last click on one of them: when, and on what.
    clicked: Option<(f64, What)>,
    /// The saved cameras of a drawing (kept, so its address is not used again).
    saved: Option<(Arc<Drawing>, Vec<(Handle, Body)>)>,
    /// When the camera in the plan moved last.
    told: f64,
    /// For the plan, drawing units.
    pub plan: Marks,
}

impl Cams {
    /// Somebody has hold of one.
    pub fn held(&self) -> bool {
        self.drag.is_some()
    }
}

fn away(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How far `p` is from the line `a` to `b` and which part of it is nearest.
fn beside(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 1e-12 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    (away(p, [a[0] + d[0] * t, a[1] + d[1] * t]), t)
}

/// How exact a point is: where the hand has it, and where a number put it, metres.
const BY_HAND: f64 = 1e-4;
const EXACT: f64 = 1e-10;

/// A point in drawing units.
fn point(v: Vec3, metres: f64, exact: f64) -> Value {
    let step = 10f64.powf((exact / metres).log10().floor());
    let r = |v: f64| {
        let n = v / metres;
        let m = if step < 1.0 { (n / step).round() / (1.0 / step).round() } else { (n / step).round() * step };
        if m.is_finite() { m } else { n }
    };
    json!([r(v.x), r(v.y), r(v.z)])
}

/// A line with no piece longer than [`PIECE`], if `most` for one of them are enough.
fn finer(line: &[(f64, Vec3)], most: usize, at: impl Fn(f64) -> Vec3) -> Vec<(f64, Vec3)> {
    let mut out: Vec<(f64, Vec3)> = line.first().copied().into_iter().collect();
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        let n = ((b.1 - a.1).len() / PIECE).ceil().clamp(1.0, most as f64) as usize;
        out.extend((1..n).map(|j| a.0 + (b.0 - a.0) * j as f64 / n as f64).map(|t| (t, at(t))));
        out.push(*b);
    }
    out
}

fn key_body(q: &Play, i: usize) -> Option<Body> {
    let k = q.tour.stops.get(i)?;
    Some(Body::new(k.position, k.target, bidcad_scene::tour::fov_of(k.lens), k.roll.to_radians(), k.name.trim().to_string()))
}

impl Host3d {
    pub(crate) fn camera_options(&self, s: &Session) -> (p::Cameras3d, bool) {
        let o = s.state().map(|st| self.options_of(st.uid)).unwrap_or_default();
        (o.cameras, o.path)
    }

    /// The saved cameras that are drawn.
    fn saved(&mut self, s: &Session, which: p::Cameras3d) -> Vec<(Handle, Body)> {
        let Ok(st) = s.state() else { return Vec::new() };
        let metres = bidcad_scene::metres_per_unit(&st.doc);
        let of = |h: Handle, k: &EntityKind| match k {
            EntityKind::Model3d(m) => Some((h, Body::saved(m, metres)?)),
            _ => None,
        };
        let mut list = match which {
            p::Cameras3d::None => return Vec::new(),
            p::Cameras3d::Active => {
                s.selection().iter().take(MAX_BODIES).filter_map(|h| st.doc.entity(*h).and_then(|e| of(*h, &e.kind))).collect::<Vec<_>>()
            }
            p::Cameras3d::All => {
                if self.cams.saved.as_ref().is_none_or(|(d, _)| !Arc::ptr_eq(d, &st.doc)) {
                    let all = st.doc.model.iter().filter(|e| st.doc.is_visible(e)).filter_map(|e| of(e.handle, &e.kind)).take(MAX_BODIES).collect();
                    self.cams.saved = Some((Arc::clone(&st.doc), all));
                }
                self.cams.saved.as_ref().map(|q| q.1.clone()).unwrap_or_default()
            }
        };
        // The one that is dragged is where the pointer has it.
        if let Some(Drag { what: What::Eye(w) | What::Target(w) | What::Lens(w) | What::Height(w), body: Some(b), at, moved: true, .. }) =
            &self.cams.drag
            && let Who::Saved(h) = w
            && let Some(found) = list.iter_mut().find(|q| q.0 == *h)
            && let Some(what) = self.cams.drag.as_ref().map(|d| d.what)
        {
            found.1 = dragged(b, what, *at);
        }
        list
    }

    /// The way of the tour in the view: red where it goes through something, a dot for each second.
    fn make_way(&mut self) {
        let Some(q) = &self.tours.play else {
            (self.cams.way, self.cams.pieces) = (None, Vec::new());
            return;
        };
        let key = (q.version, self.making.builds, self.making.building());
        if self.cams.way.as_ref().is_some_and(|w| w.0 == key) {
            return;
        }
        let m = &q.tour.motion;
        let (mut out, mut pieces) = (Marks::default(), Vec::new());
        let most = (MAX_TESTED / m.stretches().max(1)).clamp(3, POINTS);
        for part in m.lines(most) {
            // Straight ways come in one piece: only a part of it goes through the wall.
            let part = finer(&part, most, |t| m.at(t).eye);
            for (a, b) in part.iter().zip(part.iter().skip(1)) {
                let wall = pieces.len() < MAX_TESTED && self.view.between(a.1, b.1);
                out.lines.push(Line { a: a.1, b: b.1, tone: if wall { Tone::Warning } else { Tone::Way }, width: 2.0 });
                pieces.push([*a, *b]);
            }
        }
        let long = m.duration().min(MAX_SECONDS as f64) as usize;
        out.dots = (1..=long).map(|i| Dot { at: m.at(i as f64).eye, tone: Tone::Way, half: 2.2, handle: false }).collect();
        (self.cams.way, self.cams.pieces) = (Some((key, out)), pieces);
    }

    /// Put the cameras and the way over the 3D view, and get ready what the plan shows.
    pub(crate) fn mark_cameras(&mut self, s: &Session) {
        let (which, path) = self.camera_options(s);
        let saved = self.saved(s, which);
        let selection = s.selection();
        if which == p::Cameras3d::None && !path {
            let had = self.cams.drag.take().is_some_and(|d| d.moved);
            if had {
                let _ = self.preview_tour(s, None);
            }
        }
        if path {
            self.make_way();
        } else {
            (self.cams.way, self.cams.pieces) = (None, Vec::new());
        }
        let eye = self.view.camera().eye();
        let (through, free, playing) = (self.on_tour(), self.tours.play.as_ref().is_some_and(Play::free), self.tours.running());
        // Whoever looks through the moving camera, or walks, sees what is there and nothing else.
        let clear = (playing && !free) || self.walking;
        let (mut marks, mut handles) = (Marks::default(), Vec::new());
        let (mut flat, mut only) = (Marks::default(), Marks::default());
        let (hover, held) = (self.cams.hover, self.cams.drag.as_ref().map(|d| d.what));
        let lit = |w: What| hover == Some(w) || held == Some(w);
        let near = |v: Vec3| (v - eye).len() < 0.35;
        let seen = self.view.camera().clone();
        let ahead = |v: Vec3| seen.pose().parallel || seen.depth(v) > 0.35;
        // The handle has an arrow for that.
        let arrows = self.hold.has_arrows();
        let mut show = |who: Who, b: &Body, chosen: bool, whole: bool, label: Option<String>| {
            let tone = if chosen {
                Tone::Hot
            } else if lit(What::Eye(who)) {
                Tone::Hover
            } else if matches!(who, Who::Saved(_)) {
                Tone::Quiet
            } else {
                Tone::Way
            };
            let in3d = !clear && !near(b.eye);
            let mut one = Marks::default();
            if whole || chosen {
                b.draw(&mut one, tone, matches!(who, Who::Saved(_)) || chosen);
            }
            if chosen {
                // From the eye of who looks, or behind it, it would be a bar across the picture.
                let sight = Line { a: b.eye, b: b.target, tone: Tone::Quiet, width: 1.0 };
                flat.lines.push(sight);
                if in3d && ahead(b.eye) {
                    only.lines.push(sight);
                }
                for w in [What::Target(who), What::Lens(who)] {
                    let tone = if lit(w) { Tone::Hover } else { Tone::Hot };
                    one.dots.push(Dot { at: b.handle(w), tone, half: 3.5, handle: true });
                    handles.push((w, b.handle(w), in3d));
                }
                // Up and down has no place in the plan.
                if in3d && !arrows {
                    let w = What::Height(who);
                    only.lines.push(Line { a: b.eye, b: b.handle(w), tone: Tone::Hot, width: 1.0 });
                    only.dots.push(Dot { at: b.handle(w), tone: if lit(w) { Tone::Hover } else { Tone::Hot }, half: 3.5, handle: true });
                    handles.push((w, b.handle(w), true));
                }
            }
            one.dots.push(Dot { at: b.eye, tone, half: if chosen { 5.0 } else { 4.0 }, handle: true });
            handles.push((What::Eye(who), b.eye, in3d));
            if let Some(n) = label {
                one.names.push((b.eye, n, tone));
            }
            let to = |out: &mut Marks| {
                out.lines.extend_from_slice(&one.lines);
                out.dots.extend_from_slice(&one.dots);
                out.names.extend(one.names.iter().cloned());
            };
            if in3d {
                to(&mut marks);
            }
            to(&mut flat);
        };
        for (h, b) in &saved {
            show(Who::Saved(*h), b, selection.contains(h), true, Some(b.name.clone()).filter(|n| !n.is_empty()));
        }
        if let Some(q) = self.tours.play.as_ref().filter(|_| path || which != p::Cameras3d::None) {
            for i in 0..q.tour.stops.len() {
                let Some(b) = key_body(q, i) else { continue };
                let chosen = q.keys.contains(&i);
                let label = if !b.name.is_empty() {
                    Some(b.name.clone())
                } else {
                    (chosen || lit(What::Eye(Who::Key(i))) || which == p::Cameras3d::All).then(|| (i + 1).to_string())
                };
                show(Who::Key(i), &b, chosen && which != p::Cameras3d::None, which == p::Cameras3d::All && i < MAX_BODIES, label);
            }
            // The camera that moves.
            let at = q.tour.motion.at(q.time);
            if which != p::Cameras3d::None {
                let b = Body::new(at.eye, at.target(), at.fov, at.roll, String::new());
                let mut one = Marks::default();
                b.draw(&mut one, Tone::Hot, true);
                one.dots.push(Dot { at: b.eye, tone: Tone::Hot, half: 3.0, handle: false });
                if !through && !clear && !near(b.eye) {
                    marks.lines.extend_from_slice(&one.lines);
                    marks.dots.extend_from_slice(&one.dots);
                }
                flat.lines.append(&mut one.lines);
                flat.dots.append(&mut one.dots);
            }
        }
        marks.lines.append(&mut only.lines);
        marks.dots.append(&mut only.dots);
        self.cams.handles = handles;
        self.view.set_marks(marks);
        let way = self.cams.way.as_ref();
        let given = way.filter(|_| !clear).map(|w| w.0);
        if self.cams.given != given || given.is_none() {
            self.cams.given = given;
            self.view.set_path(way.filter(|_| !clear).map(|w| w.1.clone()).unwrap_or_default());
        }
        // The plan is a picture of its own: a camera that plays moves less often there.
        if !playing || !(0.0..PLAN_MS).contains(&(self.clock - self.cams.told)) {
            self.cams.told = self.clock;
            let mut all = way.map(|w| w.1.clone()).unwrap_or_default();
            all.lines.append(&mut flat.lines);
            all.dots.append(&mut flat.dots);
            all.names.append(&mut flat.names);
            self.cams.plan = all.scaled(1.0 / self.metres_of(s));
        }
        // Whoever moves a camera sees what it sees.
        let moved = if clear || through { None } else { self.camera_in_hand() };
        let peek = moved.map(|b| (b.pose(), b.lean, self.peek_place(b.eye)));
        self.view.set_peek(peek);
    }

    /// The camera that is moved as it will be.
    fn camera_in_hand(&self) -> Option<Body> {
        let d = self.cams.drag.as_ref().filter(|d| d.moved)?;
        match d.what {
            What::Way(t) => {
                let at = self.tours.play.as_ref()?.tour.motion.at(t);
                Some(Body::new(at.eye, at.target(), at.fov, at.roll, String::new()))
            }
            What::Eye(w) | What::Target(w) | What::Lens(w) | What::Height(w) | What::Roll(w) => match w {
                // The preview has it already.
                Who::Key(i) => key_body(self.tours.play.as_ref()?, i),
                Who::Saved(_) => d.body.as_ref().map(|b| dragged(b, d.what, d.at)),
            },
        }
    }

    /// Where its picture stands: at the left above beside the controls there, or below when the camera itself is there.
    fn peek_place(&self, eye: Vec3) -> [f64; 4] {
        let c = self.view.camera().canvas();
        let w = (c.css_width * PICTURE.0).clamp(PICTURE.1, PICTURE.2).round();
        let h = (w * 9.0 / 16.0).round();
        let top = if c.css_width < NARROW { SWITCHES } else { EDGE };
        // Beside the controls at this edge, unless the view has no room for it there.
        let beside = EDGE + self.hold.left + if self.hold.left > 0.0 { EDGE } else { 0.0 };
        let left = if beside + w + EDGE < c.css_width { beside } else { EDGE };
        let near = |p: [f64; 2]| p[0] > left - 40.0 && p[0] < left + w + 40.0 && p[1] < top + h + 40.0;
        let low = c.css_height - TOOLS - h;
        let y = if low > top + h && self.view.camera().project(eye).is_some_and(|p| near(p.0)) { low } else { top };
        [left.round(), y.round(), w, h]
    }

    pub(crate) fn metres_of(&self, s: &Session) -> f64 {
        s.doc().map_or(1.0, bidcad_scene::metres_per_unit)
    }

    /// What of the cameras is at a pixel. `at` says where points show; `in3d`: in the 3D view.
    fn camera_under(&self, px: [f64; 2], touch: bool, in3d: bool, at: impl Fn(Vec3) -> Option<[f64; 2]>) -> Option<What> {
        let reach = if touch { REACH_FINGER } else { REACH };
        let mut best: Option<(f64, What)> = None;
        for (w, v, shown) in &self.cams.handles {
            let Some(d) = at(*v).filter(|_| *shown || !in3d).map(|q| away(q, px)) else { continue };
            // The handles of what is chosen lie over eyes, and eyes over the way.
            let d = if matches!(w, What::Eye(_)) { d } else { d * 0.8 };
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, *w));
            }
        }
        if best.is_some() || (in3d && self.cams.given.is_none()) {
            return best.map(|b| b.1);
        }
        let reach = if touch { REACH_FINGER } else { REACH_WAY };
        for [a, b] in &self.cams.pieces {
            let (Some(p), Some(q)) = (at(a.1), at(b.1)) else { continue };
            let (d, t) = beside(px, p, q);
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, What::Way(a.0 + (b.0 - a.0) * t)));
            }
        }
        best.map(|b| b.1)
    }

    pub(crate) fn body_of(&self, s: &Session, who: Who) -> Option<Body> {
        match who {
            Who::Key(i) => key_body(self.tours.play.as_ref()?, i),
            Who::Saved(h) => match &s.doc().ok()?.entity(h)?.kind {
                EntityKind::Model3d(m) => Body::saved(m, self.metres_of(s)),
                _ => None,
            },
        }
    }

    /// Take hold of a camera, a handle or the way.
    fn take_camera_at(&mut self, s: &Session, what: What, px: [f64; 2]) {
        let (body, at) = match what {
            What::Way(t) => (None, self.tours.play.as_ref().map(|q| q.tour.motion.at(t).eye)),
            What::Eye(w) | What::Target(w) | What::Lens(w) | What::Height(w) | What::Roll(w) => {
                let b = self.body_of(s, w);
                let at = b.as_ref().map(|b| match what {
                    What::Height(_) => b.eye,
                    What::Roll(_) => Vec3::new(b.lean.to_degrees(), 0.0, 0.0),
                    _ => b.handle(what),
                });
                (b, at)
            }
        };
        let Some(at) = at else { return };
        let had = self.tours.play.as_ref().map(|q| q.keys.clone()).unwrap_or_default();
        let with = match (what, &self.tours.play) {
            (What::Eye(Who::Key(i)) | What::Height(Who::Key(i)), Some(q)) if had.contains(&i) => {
                had.iter().filter(|k| **k != i).filter_map(|k| Some((*k, q.tour.stops.get(*k)?.position))).collect()
            }
            _ => Vec::new(),
        };
        self.cams.drag = Some(Drag { what, from: px, last: px, at, body, with, had, began: at, moved: false, exact: false, ask: None });
    }

    /// The drag goes on by `step` (metres), or to where the lens sees `at`.
    fn drag_camera(&mut self, s: &Session, step: Vec3) {
        let metres = self.metres_of(s);
        let Some(d) = &mut self.cams.drag else { return };
        let to = d.at + step;
        if !to.is_finite() {
            return;
        }
        d.at = to;
        let (by, fine) = (to - d.began, if d.exact { EXACT } else { BY_HAND });
        let ask = match (d.what, &d.body) {
            (What::Way(t), _) => Some(json!([{ "do": "add", "time": t, "position": point(to, metres, fine) }])),
            (What::Eye(Who::Key(i)) | What::Height(Who::Key(i)), _) => {
                let one = |k: usize, v: Vec3| json!({ "do": "set", "keys": [k + 1], "position": point(v, metres, fine) });
                let mut first = one(i, to);
                // One camera goes on looking at the same thing; several move with what they look at.
                if d.with.is_empty()
                    && let (Some(o), Some(b)) = (first.as_object_mut(), &d.body)
                {
                    o.insert("target".into(), point(b.target, metres, fine));
                }
                Some(Value::Array(std::iter::once(first).chain(d.with.iter().map(|(k, v)| one(*k, *v + by))).collect()))
            }
            (What::Target(Who::Key(i)), _) => Some(json!([{ "do": "set", "keys": [i + 1], "target": point(to, metres, fine) }])),
            (What::Roll(Who::Key(i)), _) => Some(json!([{ "do": "set", "keys": [i + 1], "roll": to.x }])),
            (What::Lens(Who::Key(i)), Some(b)) => Some(json!([{ "do": "set", "keys": [i + 1], "lens": lens(b, to) }])),
            (What::Eye(Who::Saved(h)) | What::Height(Who::Saved(h)), _) => Some(json!({ "handle": h.hex(), "from": point(to, metres, fine) })),
            (What::Target(Who::Saved(h)), _) => Some(json!({ "handle": h.hex(), "to": point(to, metres, fine) })),
            (What::Lens(Who::Saved(h)), Some(b)) => Some(json!({ "handle": h.hex(), "lens": lens(b, to) })),
            _ => None,
        };
        let Some(ask) = ask else { return };
        let changes = ask.is_array();
        if changes {
            if matches!(d.what, What::Way(_))
                && let Some(q) = &mut self.tours.play
            {
                // The numbers of the keys after the new one are others.
                q.keys.clear();
            }
            // What cannot be stays as it was the moment before.
            if self.preview_tour(s, Some(&ask)).is_err() {
                return;
            }
        }
        if let Some(d) = &mut self.cams.drag {
            d.ask = Some(ask);
        }
    }

    /// The handle has `what` of a camera at a point.
    pub(crate) fn hold_camera(&mut self, s: &Session, what: What, to: Vec3) {
        if self.cams.drag.as_ref().is_none_or(|d| d.what != what) {
            self.take_camera_at(s, what, [0.0; 2]);
        }
        let Some(d) = &mut self.cams.drag else { return };
        (d.moved, d.exact) = (true, true);
        let step = to - d.at;
        self.drag_camera(s, step);
    }

    /// Give up what is dragged. False without a drag.
    pub(crate) fn drop_camera(&mut self, s: &Session) -> bool {
        let Some(d) = self.cams.drag.take() else { return false };
        if d.moved {
            let _ = self.preview_tour(s, None);
            if let Some(q) = &mut self.tours.play {
                q.keys = d.had;
            }
            self.mark_cameras(s);
        }
        d.moved
    }

    /// How far a drag from `from` to `to` (pixels of the 3D view) moves a point: level, or up and down.
    fn dragged_by(&self, at: Vec3, from: [f64; 2], to: [f64; 2], upright: bool) -> Vec3 {
        let c = self.view.camera();
        let b = c.basis();
        let (flat, size) = ((c.point_at(to, Some(at)) - c.point_at(from, Some(at))), c.pixel_size(c.depth(at)));
        if upright {
            let up = flat.dot(b.up);
            return Vec3::Z * if b.up.z.abs() > 0.2 { up / b.up.z } else { up };
        }
        let on = |px: [f64; 2]| {
            let r = self.view.ray(px);
            let t = (at.z - r.origin.z) / r.dir.z;
            (r.dir.z.abs() > 0.15 && t > 0.0).then(|| r.origin + r.dir * t)
        };
        if let (Some(p), Some(q)) = (on(from), on(to)) {
            let v = q - p;
            if v.len() < MAX_STEP {
                return Vec3::new(v.x, v.y, 0.0);
            }
        }
        // Near the horizon a pixel would be a street: up on the screen is away, as far as to the side.
        let ahead = Vec3::new(b.forward.x, b.forward.y, 0.0);
        let ahead = if ahead.len() > 1e-6 { ahead.normalized() } else { Vec3::new(b.up.x, b.up.y, 0.0) };
        let side = Vec3::new(b.right.x, b.right.y, 0.0);
        ahead * ((from[1] - to[1]) * size) + side * ((to[0] - from[0]) * size)
    }
}

/// The lens of a camera whose picture ends at `at`, to a tenth of a millimetre.
fn lens(b: &Body, at: Vec3) -> f64 {
    let v = at - b.eye;
    let (side, deep) = (v.dot(b.right).abs(), v.dot(b.forward).max(1e-3));
    (lens_of(2.0 * (side / deep).atan()) * 10.0).round() / 10.0
}

/// The camera as it is while `what` of it is dragged to `at`.
fn dragged(b: &Body, what: What, at: Vec3) -> Body {
    let name = b.name.clone();
    match what {
        What::Eye(_) | What::Height(_) => Body::new(at, b.target, b.fov, 0.0, name),
        What::Target(_) => Body::new(b.eye, at, b.fov, 0.0, name),
        What::Lens(_) => Body { fov: bidcad_scene::tour::fov_of(lens(b, at)), ..b.clone() },
        What::Way(_) | What::Roll(_) => b.clone(),
    }
}

impl<R: Renderer> Facade<R> {
    /// Cameras and their ways where they are now, over the plan and over the 3D view.
    pub(crate) fn show_cameras(&mut self) {
        let model = self.session.layout_space() == Space::Model;
        if model {
            self.view3d.follow_tour(&self.session);
            self.view3d.mark_cameras(&self.session);
        }
        let none = Marks::default();
        self.renderer.marks(if model { &self.view3d.cams.plan } else { &none });
    }

    /// Cameras take the pointer first, as grips do, unless a command runs. `in3d`: over the 3D view.
    /// False: it is not for them.
    pub(crate) fn pointer_on_cameras(&mut self, e: &p::PointerEvent, in3d: bool) -> bool {
        let px = [e.x, e.y];
        let touch = e.pointer == Some(p::PointerType::Touch);
        if self.session.prompting() || (in3d && self.view3d.walking) || (!in3d && self.session.layout_space() != Space::Model) {
            self.view3d.drop_camera(&self.session);
            self.view3d.cams.hover = None;
            return false;
        }
        match (e.kind, e.button) {
            (p::PointerKind::Leave, _) => {
                self.view3d.cams.hover = None;
                self.view3d.drop_camera(&self.session)
            }
            (p::PointerKind::Down, 0) => {
                let Some(what) = self.camera_at(px, touch, in3d) else { return false };
                self.view3d.take_camera_at(&self.session, what, px);
                self.view3d.cams.drag.is_some()
            }
            (p::PointerKind::Move, _) if self.view3d.cams.drag.is_some() => {
                self.pull_camera(e, px, in3d);
                true
            }
            // Another button changes nothing meanwhile.
            (p::PointerKind::Down, _) => self.view3d.cams.drag.is_some(),
            (p::PointerKind::Up, 0) if self.view3d.cams.drag.is_some() => {
                self.pull_camera(e, px, in3d);
                self.release_camera(e)
            }
            (p::PointerKind::Up, _) => self.view3d.cams.drag.is_some(),
            (p::PointerKind::Move, _) => {
                let busy = in3d && self.view3d.input.drag.is_some();
                let hover = if busy || touch { None } else { self.camera_at(px, touch, in3d) };
                let hover = match hover {
                    // The way is one thing.
                    Some(What::Way(_)) => Some(What::Way(0.0)),
                    h => h,
                };
                if self.view3d.cams.hover != hover {
                    self.view3d.cams.hover = hover;
                    self.show_cameras();
                }
                false
            }
        }
    }

    pub(crate) fn camera_at(&self, px: [f64; 2], touch: bool, in3d: bool) -> Option<What> {
        let v = &self.view3d;
        if in3d {
            return v.camera_under(px, touch, true, |q| v.view.mark_at(q));
        }
        let s = &self.session;
        let (view, size, k) = (s.state().ok()?.view(), s.pixel_size(), v.metres_of(s));
        let (w, h) = s.viewport_px;
        let at = |q: Vec3| {
            let at = [w / 2.0 + (q.x / k - view.center.x) / size, h / 2.0 - (q.y / k - view.center.y) / size];
            at.iter().all(|v| v.is_finite()).then_some(at)
        };
        v.camera_under(px, touch, false, at)
    }

    fn pull_camera(&mut self, e: &p::PointerEvent, px: [f64; 2], in3d: bool) {
        let Some(d) = &mut self.view3d.cams.drag else { return };
        if !d.moved && away(d.from, px) <= CLICK_SLOP {
            return;
        }
        d.moved = true;
        let last = std::mem::replace(&mut d.last, px);
        if last == px {
            return;
        }
        let (what, at) = (d.what, d.at);
        let upright = !matches!(what, What::Lens(_)) && (e.modifiers.alt || matches!(what, What::Height(_)));
        let by = if in3d {
            if matches!(what, What::Lens(_)) {
                let c = self.view3d.view.camera();
                c.point_at(px, Some(at)) - c.point_at(last, Some(at))
            } else {
                self.view3d.dragged_by(at, last, px, upright)
            }
        } else {
            let k = self.session.pixel_size() * self.view3d.metres_of(&self.session);
            let (x, y) = ((px[0] - last[0]) * k, (last[1] - px[1]) * k);
            if upright { Vec3::Z * y } else { Vec3::new(x, y, 0.0) }
        };
        self.view3d.drag_camera(&self.session, by);
        self.show_cameras();
    }

    /// It is let go: the drawing changes, or it was a click. False: the click is for what is under it.
    fn release_camera(&mut self, e: &p::PointerEvent) -> bool {
        let Some(d) = self.view3d.cams.drag.take() else { return false };
        if !d.moved {
            return self.click_camera(d.what, e);
        }
        self.view3d.cams.drag = Some(d);
        self.commit_camera();
        true
    }

    /// The drawing has the camera where it is dragged.
    pub(crate) fn commit_camera(&mut self) {
        let Some(d) = self.view3d.cams.drag.take() else { return };
        let Some(ask) = d.ask else {
            let _ = self.view3d.preview_tour(&self.session, None);
            return;
        };
        let made = if ask.is_array() {
            let tour = self.view3d.tours.play.as_ref().map(|q| q.handle.hex());
            self.session.execute("model3d.tour.change", &json!({ "tour": tour, "changes": ask }))
        } else {
            self.session.execute("camera.edit", &ask)
        };
        // The drawing has it now, or it was refused.
        let _ = self.view3d.preview_tour(&self.session, None);
        self.view3d.follow_tour(&self.session);
        let keys = match (&made, d.what) {
            (Ok(v), What::Way(_)) => v
                .get("selected")
                .and_then(Value::as_array)
                .map(|l| l.iter().filter_map(|n| usize::try_from(n.as_u64()?).ok()?.checked_sub(1)).collect())
                .unwrap_or_default(),
            _ => d.had,
        };
        if let Some(q) = &mut self.view3d.tours.play {
            q.keys = keys;
        }
        self.report(made.map(|_| ()));
        self.show_cameras();
    }

    pub(crate) fn click_camera(&mut self, what: What, e: &p::PointerEvent) -> bool {
        let more = e.modifiers.shift || e.modifiers.ctrl;
        let who = match what {
            What::Way(t) => {
                // Looking through the camera, the click is for the thing seen there.
                let free = self.view3d.tours.play.as_ref().is_some_and(Play::free);
                if free {
                    self.seek(Some(t), None);
                }
                return free;
            }
            What::Eye(w) | What::Target(w) | What::Lens(w) | What::Height(w) | What::Roll(w) => w,
        };
        let eye = What::Eye(who);
        let twice =
            self.view3d.cams.clicked.is_some_and(|(t, w)| t > 0.0 && w == eye && (0.0..=crate::facade::DOUBLE_CLICK_MS).contains(&(e.time - t)));
        self.view3d.cams.clicked = (!twice).then_some((e.time, eye));
        match who {
            Who::Key(i) => {
                let mut time = None;
                if let Some(q) = &mut self.view3d.tours.play {
                    match q.keys.iter().position(|k| *k == i) {
                        Some(at) if more => {
                            q.keys.remove(at);
                        }
                        _ if more => q.keys.push(i),
                        _ => q.keys = vec![i],
                    }
                    q.keys.sort_unstable();
                    if twice || q.free() {
                        time = q.tour.motion.arrivals().get(i).copied();
                    }
                }
                if time.is_some() {
                    self.seek(time, twice.then_some(p::TourLook::Camera));
                }
            }
            Who::Saved(h) => {
                let mut sel = if more { self.session.selection() } else { Vec::new() };
                match sel.iter().position(|q| *q == h) {
                    Some(i) => {
                        sel.remove(i);
                    }
                    None => sel.push(h),
                }
                self.session.set_selection(sel);
                if twice && let Some(b) = self.view3d.body_of(&self.session, who) {
                    self.view3d.tours.pause();
                    let v = |v: Vec3| [v.x, v.y, v.z];
                    let ask = json!({ "eye": v(b.eye), "target": v(b.target), "lens": lens_of(b.fov), "metres": true, "parallel": false });
                    let r = self.session.execute("view3d.camera", &ask);
                    self.report(r.map(|_| ()));
                }
            }
        }
        self.show_cameras();
        true
    }

    /// The playhead goes to a moment.
    fn seek(&mut self, time: Option<f64>, look: Option<p::TourLook>) {
        let q = p::Tour3dParams { action: p::Tour3dAction::Seek, time, look, ..Default::default() };
        let now = self.view3d.clock;
        if self.view3d.tour(&self.session, &q, now).is_ok() {
            self.view3d.store(&mut self.session);
        }
    }

    /// A click on nothing: no key is chosen any more.
    pub(crate) fn no_keys(&mut self) {
        if let Some(q) = &mut self.view3d.tours.play {
            q.keys.clear();
        }
    }
}

#[cfg(test)]
#[path = "cameras3d_tests.rs"]
mod tests;
