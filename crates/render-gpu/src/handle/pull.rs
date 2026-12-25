//! What pulling a part of the handle does. The pointer says how far, move by move: slower while
//! somebody wants it fine, and never farther than makes sense where a pixel is a street.

use std::f64::consts::{PI, TAU};

use bidcad_engine::geom::Vec3;

use super::figure::angle_on;
use super::{ARC, Axis, Eye, FLAT, Handle, Part, Px, RING, add, dot, sub};

/// How far towards where all lines meet the pointer counts: there things are fifty times as far away.
const HORIZON: f64 = 0.98;
/// How many times farther than it began a move in a plane may lead, from the eye.
const FARTHEST: f64 = 40.0;
/// The part of a move that counts while somebody wants it fine.
const FINE: f64 = 0.2;

/// What becomes of the things on the handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Metres.
    Move(Vec3),
    /// About a line through the handle's place, right-handed, radians.
    Turn { axis: Vec3, angle: f64 },
    /// A side goes out so far (metres); the other one stays.
    Size { axis: Axis, far: bool, by: f64 },
}

/// A part in the hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Pull {
    pub part: Part,
    /// The handle as it was, and where it was drawn.
    pub start: Handle,
    seat: Vec3,
    last: Px,
    /// How far so far, as the pointer says: along the axes of the part, metres, or an angle.
    raw: [f64; 2],
    /// Where on its ring it was taken.
    pub from: f64,
}

/// The point of a line that shows nearest to a pixel, as a distance from `at` along `axis` (length 1).
fn along(eye: &impl Eye, at: Vec3, axis: Vec3, px: Px) -> Option<f64> {
    let (o, unit) = (eye.show(at)?, eye.pixel(at));
    // The way the line goes on screen, seen from its place.
    let near = [1.0, -1.0].iter().find_map(|k| eye.show(at + axis * (k * unit)).map(|q| sub(q, o).map(|c| c * k)))?;
    let l = near[0].hypot(near[1]);
    if l < 0.05 {
        // It points at the eye: up is away.
        let away = if axis.dot(eye.towards(at)) > 0.0 { -1.0 } else { 1.0 };
        return Some((o[1] - px[1]) * unit * away);
    }
    let mut t = dot(sub(px, o), near) / l;
    // Not beyond where the line ends for the eye.
    if let Some(v) = eye.vanish(if axis.dot(eye.towards(at)) > 0.0 { -axis } else { axis }) {
        let end = dot(sub(v, o), near) / l;
        t = if end >= 0.0 { t.min(end * HORIZON) } else { t.max(end * HORIZON) };
    }
    let q = add(o, near, t / l);
    let r = eye.ray(q);
    // Where the ray and the line are nearest: they meet, but for rounding.
    let (w, c) = (at - r.origin, axis.dot(r.dir));
    let k = 1.0 - c * c;
    if k < 1e-12 {
        return Some(t * unit);
    }
    Some((c * r.dir.dot(w) - axis.dot(w)) / k).filter(|t| t.is_finite())
}

/// Where a ray meets the plane through `at` that `normal` stands on, not too far away.
fn onto(eye: &impl Eye, at: Vec3, normal: Vec3, px: Px) -> Option<Vec3> {
    let r = eye.ray(px);
    let (down, far) = (r.dir.dot(normal), (at - r.origin).len());
    let t = (at - r.origin).dot(normal) / down;
    (down.abs() > 1e-6 && t > 0.0 && t < far * FARTHEST).then(|| r.origin + r.dir * t)
}

/// The same for a pointer near the horizon or over it: as far that way as it can be.
fn onto_or_near(eye: &impl Eye, at: Vec3, normal: Vec3, from: Px, px: Px) -> Option<Vec3> {
    if let Some(q) = onto(eye, at, normal, px) {
        return Some(q);
    }
    let (mut good, mut bad) = (0.0, 1.0);
    let on = |k: f64| onto(eye, at, normal, add(from, sub(px, from), k));
    let mut found = on(0.0)?;
    for _ in 0..24 {
        let k = (good + bad) / 2.0;
        match on(k) {
            Some(q) => (good, found) = (k, q),
            None => bad = k,
        }
    }
    Some(found)
}

fn wrap(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// How far a pointer goes round a ring from one pixel to the next.
fn round(eye: &impl Eye, seat: Vec3, h: &Handle, axis: Axis, from: Px, to: Px) -> Option<f64> {
    let (o, unit) = (eye.show(seat)?, eye.pixel(seat) * h.scale);
    let [u, v] = axis.others().map(|a| a.of(&h.about));
    let radius = if axis == Axis::Z { RING } else { ARC };
    let on = |v: Vec3| Some(sub(eye.show(seat + v * (radius * unit))?, eye.show(seat - v * (radius * unit))?).map(|c| c / 2.0));
    let (a, b) = (on(u)?, on(v)?);
    let det = a[0] * b[1] - a[1] * b[0];
    let radius = radius * h.scale;
    if det.abs() > FLAT * radius * radius {
        // The ring is an ellipse on screen, and there the pointer is taken back to it.
        let at = |p: Px| {
            let d = sub(p, o);
            ((a[0] * d[1] - a[1] * d[0]) / det).atan2((d[0] * b[1] - d[1] * b[0]) / det)
        };
        return Some(wrap(at(to) - at(from)));
    }
    // From the side it is a line: what is nearest to the eye goes with the pointer.
    let n = axis.of(&h.about);
    let front = n.cross(eye.towards(seat));
    if front.len() < 1e-6 {
        return Some(0.0);
    }
    let way = on(front.normalized())?;
    let l = dot(way, way).sqrt().max(1.0);
    Some(dot(sub(to, from), way) / l / radius)
}

impl Pull {
    /// Take a part at a pixel. None where nothing can come of it.
    pub fn new(h: &Handle, eye: &impl Eye, part: Part, px: Px) -> Option<Pull> {
        let seat = h.seat(eye)?;
        let from = match part {
            Part::Turn(a) => {
                let n = a.of(&h.about);
                onto(eye, seat, n, px).map_or(0.0, |q| angle_on(h, a, q - seat))
            }
            _ => 0.0,
        };
        Some(Pull { part, start: *h, seat, last: px, raw: [0.0; 2], from })
    }

    /// The axes of the plane it moves in.
    fn plane(&self) -> [Vec3; 2] {
        let a = if let Part::Plane(a) = self.part { a } else { self.start.level };
        a.others().map(|a| a.of(&self.start.axes))
    }

    /// The pointer went to a pixel.
    pub fn go(&mut self, eye: &impl Eye, px: Px, fine: bool) {
        let from = std::mem::replace(&mut self.last, px);
        let (h, seat) = (&self.start, self.seat);
        let step = match self.part {
            Part::Move(a) => {
                let v = a.of(&h.axes);
                along(eye, seat, v, px).zip(along(eye, seat, v, from)).map(|(a, b)| [a - b, 0.0])
            }
            Part::Turn(a) => round(eye, seat, h, a, from, px).map(|a| [a, 0.0]),
            Part::Size(a, far) => h.ends.and_then(|e| {
                let (at, v) = e.side(a, far);
                along(eye, at, v, px).zip(along(eye, at, v, from)).map(|(a, b)| [a - b, 0.0])
            }),
            Part::Plane(_) | Part::Free => {
                let [u, v] = self.plane();
                let n = u.cross(v);
                let start = eye.show(seat).unwrap_or(from);
                let on = |p: Px| onto_or_near(eye, seat, n, start, p);
                on(px).zip(on(from)).map(|(a, b)| [(a - b).dot(u), (a - b).dot(v)])
            }
        };
        if let Some([a, b]) = step.filter(|s| s.iter().all(|v| v.is_finite())) {
            let k = if fine { FINE } else { 1.0 };
            self.raw = [self.raw[0] + a * k, self.raw[1] + b * k];
        }
    }

    /// How far the pointer went: along the axes of the part, or an angle.
    pub fn raw(&self) -> [f64; 2] {
        self.raw
    }

    /// The directions [`Self::raw`] counts in, and whether both count.
    pub fn ways(&self) -> ([Vec3; 2], bool) {
        match self.part {
            Part::Move(a) => ([a.of(&self.start.axes), Vec3::ZERO], false),
            Part::Turn(a) => ([a.of(&self.start.about), Vec3::ZERO], false),
            Part::Size(a, far) => ([self.start.ends.map_or(Vec3::ZERO, |e| e.side(a, far).1), Vec3::ZERO], false),
            Part::Plane(_) | Part::Free => (self.plane(), true),
        }
    }

    /// What so much of it does.
    pub fn change(&self, by: [f64; 2]) -> Change {
        let ([u, v], _) = self.ways();
        match self.part {
            Part::Turn(_) => Change::Turn { axis: u, angle: by[0] },
            Part::Size(axis, far) => Change::Size { axis, far, by: by[0] },
            _ => Change::Move(u * by[0] + v * by[1]),
        }
    }
}
