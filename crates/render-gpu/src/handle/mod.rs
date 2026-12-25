//! The handle on what is selected: arrows to move it, squares to move it in a plane, a middle to
//! move it freely on the floor, and rings to turn it. Here is where its parts are on screen, which
//! one is under a pointer, and what pulling it does. The 3D view and the plan share it: each says
//! how it sees the scene ([`Eye`]).
//!
//! Lengths in the scene are metres, on screen CSS pixels.

mod figure;
mod flat;
mod magnets;
mod pull;

use std::f64::consts::{FRAC_PI_2, TAU};

use bidcad_engine::geom::Vec3;

pub use figure::Figure;
pub use flat::{Flat, FlatEye, Sight};
pub use magnets::{Caught, Face, Faces, Level, along, on_floor, parallel, under};
pub use pull::{Change, Pull};

use crate::view3d::{Camera3d, Ray};

/// Length of an arrow, and where it begins.
const ARROW: f64 = 82.0;
const ARROW_FROM: f64 = 15.0;
/// Radius of the ring about the upright axis: it goes round everything else.
const RING: f64 = 102.0;
/// Radius of the two others, between the arrows.
const ARC: f64 = 60.0;
/// Where a square begins and ends.
const SQUARE: (f64, f64) = (25.0, 41.0);
/// A pointer so near to a line is on it, pixels.
const ON_IT: f64 = 5.0;
const MIDDLE: f64 = 7.5;
/// Pieces of a whole ring.
const PIECES: usize = 72;
/// An arrow seen shorter than this part of its length is not there: pulling it would do anything.
const SHORT: f64 = 0.24;
/// A square or a ring seen flatter than this is not there.
const FLAT: f64 = 0.16;
/// How near a part is taken by a mouse and by a finger.
const REACH: f64 = 7.0;
const REACH_FINGER: f64 = 19.0;
/// Free space around the middle of the handle.
const MARGIN: f64 = 56.0;
/// Half a side of the ends that size an object, and how far from the middle they are clear of the arrows, pixels.
const END: f64 = 5.0;
const CLEAR: f64 = 96.0;
/// The toolbar of the 3D view, and room for the near side of the ring over it, pixels.
const TOOLS: f64 = 84.0;

pub(crate) type Px = [f64; 2];

/// How somebody sees the scene.
pub trait Eye {
    /// Where a point shows; none behind the eye.
    fn show(&self, p: Vec3) -> Option<Px>;
    fn ray(&self, px: Px) -> Ray;
    /// Metres a pixel is at a point.
    fn pixel(&self, p: Vec3) -> f64;
    /// From a point to the eye, length 1.
    fn towards(&self, p: Vec3) -> Vec3;
    /// Where what is far away in a direction shows; none where all lines of that direction are parallel, or behind the eye.
    fn vanish(&self, dir: Vec3) -> Option<Px>;
    fn canvas(&self) -> Px;
    /// Pixels at the bottom of the canvas that the tools lie over.
    fn covered(&self) -> f64 {
        0.0
    }
}

impl Eye for Camera3d {
    fn show(&self, p: Vec3) -> Option<Px> {
        (self.pose().parallel || self.depth(p) > 0.05).then(|| self.project(p)).flatten().map(|q| q.0)
    }
    fn ray(&self, px: Px) -> Ray {
        self.ray_from(px, 1e4)
    }
    fn pixel(&self, p: Vec3) -> f64 {
        self.pixel_size(self.depth(p))
    }
    fn towards(&self, p: Vec3) -> Vec3 {
        if self.pose().parallel { -self.basis().forward } else { (self.eye() - p).normalized() }
    }
    fn vanish(&self, dir: Vec3) -> Option<Px> {
        if self.pose().parallel {
            return None;
        }
        self.project(self.eye() + dir.normalized()).filter(|q| q.1 > 1e-3).map(|q| q.0)
    }
    fn canvas(&self) -> Px {
        let c = Camera3d::canvas(self);
        [c.css_width, c.css_height]
    }
    fn covered(&self) -> f64 {
        TOOLS
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn of<T: Copy>(self, v: &[T; 3]) -> T {
        let [x, y, z] = *v;
        match self {
            Axis::X => x,
            Axis::Y => y,
            Axis::Z => z,
        }
    }
    /// The two others, so that turning goes from the first to the second.
    pub fn others(self) -> [Axis; 2] {
        match self {
            Axis::X => [Axis::Y, Axis::Z],
            Axis::Y => [Axis::Z, Axis::X],
            Axis::Z => [Axis::X, Axis::Y],
        }
    }
    pub fn letter(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }
}

/// A part of the handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// Along an axis.
    Move(Axis),
    /// In the plane an axis stands on.
    Plane(Axis),
    /// Anywhere on the floor, or on the wall it hangs on.
    Free,
    /// About an axis.
    Turn(Axis),
    /// The side of the object along one of its own axes (`true`) or against it.
    Size(Axis, bool),
}

/// What there is of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub moves: [bool; 3],
    pub planes: [bool; 3],
    pub free: bool,
    pub turns: [bool; 3],
    /// Rings of its own size for all axes: there are no arrows between them.
    pub whole_rings: bool,
}

impl Parts {
    pub fn any(&self) -> bool {
        self.free || self.moves.iter().chain(&self.planes).chain(&self.turns).any(|b| *b)
    }
}

/// The sides of an object that can be pulled to size it, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends {
    /// Its own directions, of length 1.
    pub axes: [Vec3; 3],
    /// The middles of its sides: against each axis, and along it.
    pub at: [[Vec3; 2]; 3],
    pub has: [[bool; 2]; 3],
    /// There is nothing else: they are shown wherever they are.
    pub alone: bool,
}

impl Ends {
    /// The middle of a side, and the way out of it.
    pub fn side(&self, a: Axis, far: bool) -> (Vec3, Vec3) {
        let ([near, along], v) = (a.of(&self.at), a.of(&self.axes));
        if far { (along, v) } else { (near, -v) }
    }

    /// The same with a side that was pulled out so far.
    pub fn pulled(mut self, a: Axis, far: bool, by: f64) -> Ends {
        let v = self.side(a, far).1 * by;
        let [x, y, z] = &mut self.at;
        let [near, along] = match a {
            Axis::X => x,
            Axis::Y => y,
            Axis::Z => z,
        };
        let side = if far { along } else { near };
        *side = *side + v;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handle {
    /// What it turns about, and where it is.
    pub at: Vec3,
    /// Of length 1 and at right angles.
    pub axes: [Vec3; 3],
    /// The axes it turns about; a camera is moved along those of the world and tilts about its own.
    pub about: [Vec3; 3],
    pub parts: Parts,
    /// Its size against the ordinary one.
    pub scale: f64,
    /// The middle moves in the plane this axis stands on: the floor, or the wall something hangs on.
    pub level: Axis,
    /// The sides that can be pulled.
    pub ends: Option<Ends>,
}

/// A part as it is on screen.
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Arrow(Px, Px),
    Patch([Px; 4]),
    Ring(Vec<Px>),
    Middle(Px),
    End(Px),
}

fn add(a: Px, b: Px, k: f64) -> Px {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}

fn sub(a: Px, b: Px) -> Px {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Px, b: Px) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn away(a: Px, b: Px) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How far `p` is from the stretch `a` to `b`.
fn beside(p: Px, a: Px, b: Px) -> f64 {
    let d = sub(b, a);
    let l = dot(d, d);
    let t = if l > 1e-12 { (dot(sub(p, a), d) / l).clamp(0.0, 1.0) } else { 0.0 };
    away(p, add(a, d, t))
}

fn inside(p: Px, q: &[Px; 4]) -> bool {
    let side = |a: Px, b: Px| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let [a, b, c, d] = *q;
    let s = [side(a, b), side(b, c), side(c, d), side(d, a)];
    s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
}

impl Handle {
    /// Where it is drawn: at its place, or as near to it as the canvas allows.
    pub fn seat(&self, eye: &impl Eye) -> Option<Vec3> {
        let ([w, h], q) = (eye.canvas(), eye.show(self.at)?);
        let fit = |v: f64, most: f64, end: f64| if most > MARGIN + end { v.clamp(MARGIN, most - end) } else { most / 2.0 };
        let to = [fit(q[0], w, MARGIN), fit(q[1], h, MARGIN + eye.covered())];
        if to == q {
            return Some(self.at);
        }
        // As far from the eye as it is.
        let (a, b) = (eye.ray(q), eye.ray(to));
        let far = (self.at - a.origin).dot(a.dir);
        let at = b.origin + b.dir * far;
        at.is_finite().then_some(at)
    }

    /// What there is of it as seen from here, from back to front.
    fn shapes(&self, eye: &impl Eye) -> Vec<(Part, Shape)> {
        let Some(seat) = self.seat(eye) else { return Vec::new() };
        let (Some(o), unit, look) = (eye.show(seat), eye.pixel(seat) * self.scale, eye.towards(seat)) else { return Vec::new() };
        let mut out = Vec::new();
        let (p, dir) = (&self.parts, |a: Axis| a.of(&self.axes));
        let on = |v: Vec3, k: f64| eye.show(seat + v * (k * unit));
        for a in [Axis::X, Axis::Y, Axis::Z].into_iter().filter(|a| a.of(&p.turns)) {
            let whole = a == Axis::Z || p.whole_rings;
            // The upright axis is what furniture turns about: its ring stays, seen from the side as well.
            let about = |a: Axis| a.of(&self.about);
            if a != Axis::Z && about(a).dot(look).abs() < FLAT {
                continue;
            }
            let (radius, [u, v]) = (if whole { RING } else { ARC }, a.others().map(about));
            let radius = if p.whole_rings && a != Axis::Z { RING * 0.86 } else { radius };
            let (from, to) = if whole { (0.0, TAU) } else { (0.14 * FRAC_PI_2, 0.86 * FRAC_PI_2) };
            let n = if whole { PIECES } else { PIECES / 4 };
            let at = |i: usize| from + (to - from) * i as f64 / n as f64;
            let ring: Option<Vec<Px>> = (0..=n).map(|i| on(u * at(i).cos() + v * at(i).sin(), radius)).collect();
            out.extend(ring.map(|r| (Part::Turn(a), Shape::Ring(r))));
        }
        for a in Axis::ALL.into_iter().filter(|a| a.of(&p.planes) && a.of(&self.axes).dot(look).abs() >= FLAT) {
            let ([u, v], (n, f)) = (a.others().map(dir), SQUARE);
            let c = [(n, n), (f, n), (f, f), (n, f)].map(|(i, j)| on(u * i + v * j, 1.0));
            if let [Some(a0), Some(b), Some(c), Some(d)] = c {
                out.push((Part::Plane(a), Shape::Patch([a0, b, c, d])));
            }
        }
        for a in Axis::ALL.into_iter().filter(|a| a.of(&p.moves)) {
            if let (Some(from), Some(to)) = (on(dir(a), ARROW_FROM), on(dir(a), ARROW))
                && away(o, to) > ARROW * SHORT * self.scale
            {
                out.push((Part::Move(a), Shape::Arrow(from, to)));
            }
        }
        if p.free && dir(self.level).dot(look).abs() >= FLAT * 0.5 {
            out.push((Part::Free, Shape::Middle(o)));
        }
        if let Some(e) = &self.ends {
            for (a, far) in Axis::ALL.into_iter().flat_map(|a| [(a, false), (a, true)]) {
                let ([near, along], (at, _)) = (a.of(&e.has), e.side(a, far));
                // Not among the arrows: a small object has them when nothing else is wanted.
                if (if far { along } else { near })
                    && let Some(q) = eye.show(at)
                    && (e.alone || away(q, o) > CLEAR * self.scale)
                {
                    out.push((Part::Size(a, far), Shape::End(q)));
                }
            }
        }
        out
    }

    /// The part under a pointer, or under a finger.
    pub fn hit(&self, eye: &impl Eye, px: Px, finger: bool) -> Option<Part> {
        let reach = if finger { REACH_FINGER } else { REACH };
        let mut best: Option<(f64, Part)> = None;
        let mut on_arrow: Option<(f64, Part)> = None;
        let mut on_arc = false;
        for (part, shape) in self.shapes(eye) {
            // Small parts first: they lie between the large ones.
            let d = match &shape {
                Shape::Middle(o) => away(px, *o) - MIDDLE,
                Shape::End(o) => away(px, *o) - END,
                Shape::Patch(q) if inside(px, q) => -2.0,
                Shape::Patch(q) => {
                    let [a, b, c, d] = *q;
                    [(a, b), (b, c), (c, d), (d, a)].iter().map(|(a, b)| beside(px, *a, *b)).fold(f64::INFINITY, f64::min) + 1.0
                }
                Shape::Arrow(a, b) => {
                    let d = beside(px, *a, *b) - 2.0;
                    if d < 1.0 && on_arrow.is_none_or(|b| d < b.0) {
                        on_arrow = Some((d, part));
                    }
                    d
                }
                Shape::Ring(r) => {
                    // The short arcs cross the ring that goes round everything: there is enough of it elsewhere.
                    let d = r.iter().zip(r.iter().skip(1)).map(|(a, b)| beside(px, *a, *b)).fold(f64::INFINITY, f64::min);
                    if r.len() < PIECES && d < ON_IT { d - ON_IT } else { d }
                }
            };
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, part));
                on_arc = matches!(&shape, Shape::Ring(r) if r.len() < PIECES);
            }
        }
        // Where an arc crosses an arrow it is the arrow: there is more of the arc elsewhere.
        on_arrow.filter(|_| on_arc).or(best).map(|b| b.1)
    }

    /// Whether something of it is so near to a pixel that a grip there would be in the way.
    pub fn covers(&self, eye: &impl Eye, px: Px) -> bool {
        self.hit(eye, px, false).is_some()
    }

    /// Where a part is taken: what a test pulls, and what a label stands beside.
    pub fn place(&self, eye: &impl Eye, part: Part) -> Option<Px> {
        self.shapes(eye).into_iter().find(|s| s.0 == part).and_then(|(_, s)| match s {
            Shape::Arrow(_, b) => Some(b),
            Shape::Patch([a, _, c, _]) => Some([(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0]),
            Shape::Middle(o) | Shape::End(o) => Some(o),
            // The nearest place of a ring on screen is its lowest.
            Shape::Ring(r) if r.len() > PIECES => r.into_iter().reduce(|a, b| if b[1] > a[1] { b } else { a }),
            Shape::Ring(r) => r.get(r.len() / 2).copied(),
        })
    }
}

#[cfg(test)]
mod tests;
