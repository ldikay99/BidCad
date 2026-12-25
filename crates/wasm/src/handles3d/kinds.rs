//! What the handle is like on things that do not simply go anywhere: doors and windows keep to
//! their wall, walls take their corners along, pictures stay on the wall they hang on, and lights have
//! something they shine at.

use bidcad_engine::doc::{Drawing, Entity, EntityKind, Handle, LightKind, Model3d, Shape3d};
use bidcad_engine::geom::{Mat3, Mat4, Vec2, Vec3};
use bidcad_engine::wallpath::{WallPath, faces};
use bidcad_engine::{Drag, Session, outline, xf};
use bidcad_protocol as p;
use bidcad_render_gpu::handle::{Axis, Ends, Eye, Faces, FlatEye, Handle as Grip, Part, Parts};
use serde_json::{Value, json};

use super::{APART, Held, On, SMALL, Subject, clean, parts, sight};
use crate::view3d::Host3d;

/// How far beside a door somebody may click, metres.
const BESIDE: f64 = 0.04;
/// How far away a light shines at something when nobody said so, metres.
const LIT_AT: f64 = 3.0;

fn model(d: &Drawing, h: Handle) -> Option<&Model3d> {
    match &d.entity(h)?.kind {
        EntityKind::Model3d(m) => Some(m),
        _ => None,
    }
}

/// The axes of a direction on the floor, those nearest to the axes of the world.
fn nearest(d: Vec2) -> [Vec3; 3] {
    let quarter = |v: Vec2| Vec2::new(-v.y, v.x);
    let all = [d, quarter(d), -d, -quarter(d)];
    let x = all.into_iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(d);
    [x.to3(0.0), quarter(x).to3(0.0), Vec3::Z]
}

/// The direction of a straight wall.
fn direction(m: &Model3d) -> Option<Vec2> {
    let Shape3d::Wall { path, closed: false, .. } = &m.shape else { return None };
    let [a, b] = path.as_slice() else { return None };
    let v = (m.placement.apply(b.p.to3(0.0)) - m.placement.apply(a.p.to3(0.0))).xy();
    (a.bulge == 0.0 && outline::upright(&m.placement) && v.len() > 1e-9).then(|| v.normalized())
}

/// A wall is moved along itself and across, and what hangs on a wall along that and up.
pub(super) fn beside_walls(d: &Drawing, h: Handle, grip: &mut Grip, own: bool) {
    if let Some(v) = model(d, h).and_then(direction) {
        grip.axes = nearest(v);
    } else if let Some(v) = bidcad_engine::hangs_on(d, h) {
        let axes = nearest(v);
        if !own {
            grip.axes = axes;
        }
        let across = |a: Vec3| a.xy().dot(v).abs();
        grip.level = if across(grip.axes[0]) < across(grip.axes[1]) { Axis::X } else { Axis::Y };
    }
}

/// A door or a window in its wall, metres: the middle of its sill, the way along the wall, across and
/// up; half its width and half the thickness of the wall, and its height.
struct Place {
    at: Vec3,
    axes: [Vec3; 3],
    half: Vec2,
    tall: f64,
}

/// `by`: moved so far along its wall and up, drawing units.
fn place(m: &Model3d, i: usize, by: [f64; 2], metres: f64) -> Option<Place> {
    let Shape3d::Wall { path, closed, openings, thickness, side, .. } = &m.shape else { return None };
    let o = openings.get(i)?;
    let (p, dir) = WallPath::new(path, *closed).at(o.offset + by[0] + o.width / 2.0)?;
    let (l, r) = faces(*side, *thickness);
    let to = |v: Vec3| m.placement.apply(v);
    let (o0, x, z) = (to(Vec3::ZERO), to(dir.to3(0.0)), to(Vec3::Z));
    let (x, z) = ((x - o0).normalized(), (z - o0).normalized());
    let at = to((p + Vec2::new(-dir.y, dir.x) * ((l + r) / 2.0)).to3(o.sill + by[1])) * metres;
    at.is_finite().then(|| Place { at, axes: [x, z.cross(x), z], half: Vec2::new(o.width, *thickness) * (metres / 2.0), tall: o.height * metres })
}

/// What an opening can do in its wall: so far back and forth along it, and down and up.
fn room(m: &Model3d, i: usize) -> Option<[(f64, f64); 2]> {
    let Shape3d::Wall { path, closed, openings, height, .. } = &m.shape else { return None };
    let o = openings.get(i)?;
    let w = WallPath::new(path, *closed);
    let n = w.segment_of(o)?;
    let (mut lo, mut hi) = (*w.starts.get(n)?, w.starts.get(n)? + w.segments.get(n)?.len());
    let (mut low, mut high) = (0.0f64, *height);
    let tiny = 1e-6 * o.width.max(1e-9);
    for (_, q) in openings.iter().enumerate().filter(|q| q.0 != i) {
        let over = q.sill < o.sill + o.height - tiny && q.sill + q.height > o.sill + tiny;
        let with = q.offset < o.offset + o.width - tiny && q.offset + q.width > o.offset + tiny;
        if over && q.offset >= o.offset + o.width - tiny {
            hi = hi.min(q.offset);
        } else if over && q.offset + q.width <= o.offset + tiny {
            lo = lo.max(q.offset + q.width);
        }
        if with && q.sill >= o.sill + o.height - tiny {
            high = high.min(q.sill);
        } else if with && q.sill + q.height <= o.sill + tiny {
            low = low.max(q.sill + q.height);
        }
    }
    let of = |lo: f64, hi: f64| (clean(lo).min(0.0), clean(hi).max(0.0));
    Some([of(lo - o.offset, hi - o.offset - o.width), of(low - o.sill, high - o.sill - o.height)])
}

/// Where a light is and what it shines at, drawing units.
fn aimed(m: &Model3d, metres: f64) -> Option<(Vec3, Vec3)> {
    let Shape3d::Light { kind: LightKind::Spot | LightKind::Area | LightKind::Sun, .. } = m.shape else { return None };
    let [_, _, back, _] = xf::axes(&m.placement);
    let far = m.info.get("distance").and_then(|t| t.parse::<f64>().ok()).filter(|d| *d > 0.0 && d.is_finite()).unwrap_or(LIT_AT / metres);
    let (at, to) = (m.origin(), m.origin() - back.normalized() * far);
    (at.is_finite() && to.is_finite()).then_some((at, to))
}

/// The sides of an object that can be pulled; not its foot, that stands on something.
pub(super) fn ends(d: &Drawing, h: Handle, mode: p::HandleMode, metres: f64) -> Option<Ends> {
    if !matches!(mode, p::HandleMode::Size | p::HandleMode::All) {
        return None;
    }
    let q = bidcad_engine::sides(d, model(d, h)?)?;
    let [x, y, z] = q.has;
    Some(Ends { axes: q.axes, at: q.at.map(|a| a.map(|v| v * metres)), has: [[x, x], [y, y], [false, z]], alone: mode == p::HandleMode::Size })
}

/// What a side pulled out by so much (metres) does to what is drawn: it gets longer from the other side on.
pub(super) fn pulled(e: &Ends, axis: Axis, far: bool, by: f64) -> Option<Mat4> {
    let ((side, out), (stays, _)) = (e.side(axis, far), e.side(axis, !far));
    let long = (side - stays).dot(out);
    let [x, y, z] = e.axes;
    let mut k = [1.0; 3];
    match axis {
        Axis::X => k[0] = (long + by) / long,
        Axis::Y => k[1] = (long + by) / long,
        Axis::Z => k[2] = (long + by) / long,
    }
    let own = xf::frame(x, y, z, stays);
    let m = own.mul(&xf::scale_about(Vec3::ZERO, Vec3::new(k[0], k[1], k[2]))).mul(&xf::inverse(&own)?);
    xf::is_finite(&m).then_some(m)
}

/// The faces of something that are pulled `way`.
pub(super) fn side_of(all: &Faces, way: Vec3) -> Faces {
    Faces {
        upright: all.upright.iter().filter(|f| f.out.dot(way.xy()) > 0.999).copied().collect(),
        level: all.level.iter().filter(|l| if l.top { way.z > 0.999 } else { way.z < -0.999 }).copied().collect(),
    }
}

impl Host3d {
    /// Something was clicked at a point (metres): when it is a door or a window of the wall that is
    /// selected, the handle is on that.
    pub(crate) fn note_opening(&mut self, s: &Session, h: Handle, at: Vec3) {
        self.hold.opening = self.opening_at(s, h, at);
    }

    fn opening_at(&self, s: &Session, h: Handle, at: Vec3) -> Option<(Handle, usize)> {
        let m = model(s.doc().ok()?, h).filter(|_| s.selection() == [h])?;
        let Shape3d::Wall { path, closed, openings, .. } = &m.shape else { return None };
        let q = xf::inverse(&m.placement)?.apply(at * (1.0 / self.metres));
        let (on, near) = (WallPath::new(path, *closed).project(q.xy())?.offset, BESIDE / self.metres);
        let i = openings
            .iter()
            .position(|o| (o.offset - near..=o.offset + o.width + near).contains(&on) && (o.sill - near..=o.sill + o.height + near).contains(&q.z))?;
        Some((h, i))
    }

    pub(super) fn opening_held(&self, s: &Session) -> Option<Subject> {
        let (h, i) = self.hold.opening.filter(|o| s.selection() == [o.0])?;
        let m = model(s.doc().ok()?, h)?;
        let (p, all) = (place(m, i, [0.0; 2], self.metres)?, parts(self.hold.mode));
        let Shape3d::Wall { openings, .. } = &m.shape else { return None };
        let window = openings.get(i)?.sill > 0.0 || openings.get(i)?.kind.is_window();
        let on = all.free;
        let has = Parts { moves: [on, false, on && window], ..Parts::default() };
        Some(Subject {
            on: On::Opening(h, i),
            grip: Grip { at: p.at, axes: p.axes, about: p.axes, parts: has, scale: 1.0, level: Axis::Z, ends: None },
        })
    }

    /// The handle on what a light shines at, where that is far enough from the light.
    pub(super) fn aim_held(&self, s: &Session, flat: Option<FlatEye>) -> Option<Subject> {
        let sel = s.selection();
        let [h] = sel.as_slice() else { return None };
        let (at, to) = aimed(model(s.doc().ok()?, *h)?, self.metres_of(s))?;
        let k = self.metres_of(s);
        let (at, to, eye) = (at * k, to * k, sight(&self.view, flat));
        let (p, q) = (eye.show(at), eye.show(to)?);
        let all = parts(self.hold.mode);
        if !all.free || p.is_some_and(|p| (p[0] - q[0]).hypot(p[1] - q[1]) < APART) {
            return None;
        }
        let axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z];
        let grip = Grip { at: to, axes, about: axes, parts: Parts { turns: [false; 3], ..all }, scale: SMALL, level: Axis::Z, ends: None };
        Some(Subject { on: On::Aim(*h), grip })
    }

    /// How far what is in the hand can go.
    pub(super) fn find_room(&mut self, s: &Session) {
        if let Some(h) = &mut self.hold.held
            && let On::Opening(w, i) = h.on.on
        {
            h.room = s.doc().ok().and_then(|d| room(model(d, w)?, i));
        }
    }
}

/// Nothing gets shorter than this by pulling, metres.
const SHORTEST: f64 = 0.001;

impl Held {
    /// How long the object was along the side that is pulled, drawing units.
    pub(super) fn long(&self, metres: f64) -> f64 {
        let Part::Size(a, far) = self.pull.part else { return 0.0 };
        self.on.grip.ends.map_or(0.0, |e| clean((e.side(a, far).0 - e.side(a, !far).0).len() / metres))
    }

    /// Work out how long it is now, and keep something of it.
    pub(super) fn size_now(&mut self, typed: bool, metres: f64) {
        if !matches!(self.pull.part, Part::Size(..)) {
            return;
        }
        let now = self.long(metres);
        let mut long = clean(now + self.by[0]);
        if !typed {
            long = long.max(now.min(SHORTEST / metres));
        }
        self.by[0] = long - now;
        self.size = Some(long);
    }

    fn room_now(&self) -> Option<(f64, f64)> {
        self.room.map(|[x, z]| if self.pull.part == Part::Move(Axis::Z) { z } else { x })
    }

    /// A door does not leave its wall.
    pub(super) fn kept_in(&self, by: [f64; 2]) -> [f64; 2] {
        self.room_now().map_or(by, |(lo, hi)| [by[0].clamp(lo, hi.max(lo)), 0.0])
    }

    /// It can go no farther.
    pub(super) fn at_end(&self) -> bool {
        self.room_now().is_some_and(|(lo, hi)| self.by[0] <= lo || self.by[0] >= hi)
    }

    /// Along its wall and up.
    fn slid(&self) -> [f64; 2] {
        if self.pull.part == Part::Move(Axis::Z) { [0.0, self.by[0]] } else { [self.by[0], 0.0] }
    }

    /// The light as it is now, aimed at where the handle is.
    fn aims(&self, m: &Model3d, metres: f64) -> Option<Mat4> {
        xf::look_at(m.origin() * metres, self.at(metres), Vec3::Z)
    }

    /// Every object that is drawn elsewhere, and where.
    pub(super) fn carried(&self, s: &Session, metres: f64) -> Vec<(Handle, Mat4)> {
        let Ok(d) = s.doc() else { return Vec::new() };
        match &self.on.on {
            On::Things(l) | On::Drawn(l) => {
                let by = self.matrix(metres);
                let with = self.with.as_ref().filter(|_| !self.copy);
                let mut out: Vec<(Handle, Mat4)> = l.iter().chain(with.iter().flat_map(|w| &w.whole)).map(|h| (*h, by)).collect();
                if let (Some(w), false) = (with, matches!(self.pull.part, Part::Turn(_))) {
                    let v = by.apply(Vec3::ZERO) * (1.0 / metres);
                    out.extend(w.stretched(d, v).into_iter().map(|(h, mut t)| {
                        // Metres instead of drawing units: only how far it goes is a length.
                        t.m.iter_mut().take(3).for_each(|r| r[3] *= metres);
                        (h, t)
                    }));
                }
                out
            }
            On::Aim(h) => {
                let turned = || {
                    let m = model(d, *h)?;
                    let was = xf::look_at(m.origin() * metres, self.on.grip.at, Vec3::Z)?;
                    Some(self.aims(m, metres)?.mul(&xf::inverse(&was)?))
                };
                turned().map(|t| vec![(*h, t)]).unwrap_or_default()
            }
            On::Camera(_) | On::Opening(..) => Vec::new(),
        }
    }

    /// The same for the plan: the objects drawn elsewhere by a transform, and those of another shape.
    pub(super) fn in_plan(&self, s: &Session, metres: f64) -> Option<(Drag, Vec<Entity>)> {
        let d = s.doc().ok()?;
        let as_is = |h: Handle, m: Model3d| Some(Entity { handle: h, common: d.entity(h)?.common.clone(), kind: EntityKind::Model3d(Box::new(m)) });
        let drag = |handles: Vec<Handle>, t: &Mat4| {
            let [x, y, ..] = t.m;
            let matrix = Mat3 { a: x[0], b: y[0], c: x[1], d: y[1], e: x[3] / metres, f: y[3] / metres };
            Drag { handles, matrix, extra: Vec::new(), clipboard: false }
        };
        match &self.on.on {
            On::Things(l) | On::Drawn(l) => {
                let by = self.matrix(metres);
                let with = self.with.as_ref().filter(|_| !self.copy);
                let handles = l.iter().chain(with.iter().flat_map(|w| &w.whole)).copied().collect();
                let ends = with.filter(|_| !matches!(self.pull.part, Part::Turn(_)));
                let joined = ends.and_then(|w| w.joined(d, by.apply(Vec3::ZERO) * (1.0 / metres)).ok()).unwrap_or_default();
                Some((drag(handles, &by), joined.into_iter().filter_map(|(h, m)| as_is(h, m)).collect()))
            }
            On::Aim(h) => {
                let mut m = model(d, *h)?.clone();
                let to = self.at(metres) * (1.0 / metres);
                m.placement = xf::look_at(m.origin(), to, Vec3::Z)?;
                Some((drag(Vec::new(), &Mat4::IDENTITY), vec![as_is(*h, m)?]))
            }
            On::Camera(_) | On::Opening(..) => None,
        }
    }

    /// The command for what is not simply moved; the inner `None`: nothing to do.
    pub(super) fn command_of_kind(&self, metres: f64) -> Option<Option<(&'static str, Value)>> {
        match self.on.on {
            On::Things(ref l) if matches!(self.pull.part, Part::Size(..)) => {
                let (Part::Size(a, far), [h], Some(long)) = (self.pull.part, l.as_slice(), self.size) else { return Some(None) };
                let side = format!("{}{}", if far { "+" } else { "-" }, a.letter().to_lowercase());
                Some(Some(("3dscale", json!({ "handles": [h.hex()], "side": side, "length": long, "along": true }))))
            }
            On::Opening(h, i) => {
                let [x, z] = self.slid();
                Some(Some(("opening.edit", json!({ "wall": h.hex(), "index": i, "by": x, "up": z }))))
            }
            On::Aim(h) => {
                let v = self.at(metres) * (1.0 / metres);
                Some(Some(("camera.edit", json!({ "handle": h.hex(), "to": [clean(v.x), clean(v.y), clean(v.z)] }))))
            }
            _ => None,
        }
    }
}

/// The lines of what has no body of its own in the view: a door where it goes, the ray of a light.
pub(super) fn frame(h: &Held, s: &Session, metres: f64) -> Vec<[Vec3; 2]> {
    let Ok(d) = s.doc() else { return Vec::new() };
    match h.on.on {
        On::Opening(w, i) => {
            let Some(p) = model(d, w).and_then(|m| place(m, i, h.slid(), metres)) else { return Vec::new() };
            let [x, y, z] = p.axes;
            let c = |i: f64, j: f64, k: f64| p.at + x * (i * p.half.x) + y * (j * p.half.y) + z * (k * p.tall);
            let mut out = Vec::new();
            for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let (i1, j1) = (-j, i);
                out.extend([[c(i, j, 0.0), c(i, j, 1.0)], [c(i, j, 0.0), c(i1, j1, 0.0)], [c(i, j, 1.0), c(i1, j1, 1.0)]]);
            }
            out
        }
        On::Aim(l) => model(d, l).map(|m| vec![[m.origin() * metres, h.at(metres)]]).unwrap_or_default(),
        _ => Vec::new(),
    }
}
