//! Where the camera of a tour is at every moment.
//!
//! Between stops the camera follows cubic curves in time. The speed of the eye, of the turn and
//! of the lens is the same on both sides of every stop, and zero at the beginning, at the end and
//! at every pause, so nothing ever jerks. A stop with less `flow` is passed more slowly, down to
//! a standstill, which also straightens the stretches next to it.
//!
//! A stretch with an `ease` goes the same way, but how fast is what the person says: its curve
//! tells how much of the way is behind at each moment. The smooth stretches next to it take over
//! its speed. A cut takes no time and no speed goes over it: every shot begins and ends at rest.
//!
//! The look is kept as two angles, not as a point carried through space: a target that passes
//! close to the eye would whip the camera round. Two stops that look at the same point are the
//! exception: between them the camera keeps looking exactly at it.

use std::f64::consts::{FRAC_PI_2, PI};

use bidcad_doc::{Ease3d, Handle, MAX_TOUR_STOPS, TourStop3d};
use bidcad_geom::{Mat4, Vec3};

use super::{LONGEST, SHORTEST, fov_of, wrap};
use crate::SceneCamera;

/// Targets closer than this are the same point, metres.
const SAME: f64 = 0.01;
/// Looking this close to straight down or up, the direction in the plan says nothing.
const STEEP: f64 = 1e-4;
/// How much faster than the slower stretch beside it a stop may be passed.
const RUSH: f64 = 1.5;
/// How much faster than on the average a smooth stretch may begin or end: more would swing past.
const MOST: f64 = 3.0;
/// A curve is never steeper than this at its ends for the stretch beside it.
const SLOPE: f64 = 4.0;
/// Farthest the camera may lean, degrees: ten turns.
const LEAN: f64 = 3600.0;

/// Where the camera is and how it looks; metres and radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub eye: Vec3,
    /// Clockwise from +Y, seen from above.
    pub azimuth: f64,
    /// How far it looks down.
    pub elevation: f64,
    /// From the eye to what it looks at.
    pub distance: f64,
    /// Horizontal.
    pub fov: f64,
    /// How far it leans to the right.
    pub roll: f64,
    /// From the eye to what is sharp; 0: what it looks at.
    pub focus: f64,
    /// The f-number; 0: all is sharp.
    pub blur: f64,
}

/// Width of the film that lenses and f-numbers are told for, metres.
const FILM: f64 = 0.036;

impl Pose {
    pub fn forward(&self) -> Vec3 {
        let ((sa, ca), (se, ce)) = (self.azimuth.sin_cos(), self.elevation.sin_cos());
        Vec3::new(sa * ce, ca * ce, -se)
    }
    /// Level, whatever the roll.
    pub fn right(&self) -> Vec3 {
        let (s, c) = self.azimuth.sin_cos();
        Vec3::new(c, -s, 0.0)
    }
    pub fn target(&self) -> Vec3 {
        self.eye + self.forward() * self.distance
    }
    /// From the eye to what is sharp.
    pub fn sharp(&self) -> f64 {
        if self.focus > 0.0 { self.focus } else { self.distance }
    }
    /// Radius of the opening of the lens in metres: that of a camera with film 36 mm wide. 0: all is sharp.
    pub fn opening(&self) -> f64 {
        let r = if self.blur > 0.0 { FILM / (4.0 * (self.fov / 2.0).tan() * self.blur) } else { 0.0 };
        if r.is_finite() { r.clamp(0.0, 1.0) } else { 0.0 }
    }
    /// Camera to world: it looks along its -Z, +Y up.
    pub fn transform(&self) -> Mat4 {
        let (f, level, e) = (self.forward(), self.right(), self.eye);
        let up = level.cross(f);
        let (s, c) = self.roll.sin_cos();
        let (r, u) = (level * c - up * s, up * c + level * s);
        Mat4 { m: [[r.x, u.x, -f.x, e.x], [r.y, u.y, -f.y, e.y], [r.z, u.z, -f.z, e.z], [0.0, 0.0, 0.0, 1.0]] }
    }
    pub fn camera(&self, name: &str) -> SceneCamera {
        SceneCamera {
            name: name.to_owned(),
            handle: Handle(0),
            transform: self.transform(),
            fov: self.fov,
            ortho: 0.0,
            exposure: 1.0,
            focus: self.sharp(),
            opening: self.opening(),
        }
    }
}

const AZIMUTH: usize = 0;
const ELEVATION: usize = 1;
/// Logarithms: sizes change by the same share in the same time.
const DISTANCE: usize = 2;
const ZOOM: usize = 3;
/// Radians.
const ROLL: usize = 4;
/// Logarithm too.
const FOCUS: usize = 5;
/// One over the f-number: 0 is all sharp.
const APERTURE: usize = 6;
/// Everything about a camera but its place.
type Look = [f64; 7];

/// How the camera changes: over a whole stretch, or in a second.
#[derive(Clone, Copy, Debug, Default)]
struct Rate {
    eye: Vec3,
    look: Look,
}

impl Rate {
    fn times(&self, k: f64) -> Rate {
        Rate { eye: self.eye * k, look: self.look.map(|v| v * k) }
    }
}

/// The cubic from `a` to `b` with its slopes at both ends; beyond them it goes on straight.
fn curve(a: f64, m: f64, b: f64, n: f64, s: f64) -> f64 {
    if s < 0.0 {
        return a + m * s;
    }
    if s > 1.0 {
        return b + n * (s - 1.0);
    }
    let (s2, s3) = (s * s, s * s * s);
    a * (2.0 * s3 - 3.0 * s2 + 1.0) + m * (s3 - 2.0 * s2 + s) + b * (3.0 * s2 - 2.0 * s3) + n * (s3 - s2)
}

/// How much of a stretch is behind when `x` of its time has passed.
pub(super) fn eased(c: &[f64; 4], x: f64) -> f64 {
    let [x1, y1, x2, y2] = *c;
    let (x1, x2) = (x1.clamp(0.0, 1.0), x2.clamp(0.0, 1.0));
    let at = |p: f64, q: f64, u: f64| {
        let v = 1.0 - u;
        3.0 * v * v * u * p + 3.0 * v * u * u * q + u * u * u
    };
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..48 {
        let u = (lo + hi) / 2.0;
        if at(x1, x2, u) < x { lo = u } else { hi = u }
    }
    at(y1.clamp(-1.0, 2.0), y2.clamp(-1.0, 2.0), (lo + hi) / 2.0)
}

/// The slopes of a curve at its beginning and its end.
pub(super) fn slopes(c: &[f64; 4]) -> (f64, f64) {
    let [x1, y1, x2, y2] = *c;
    let of = |points: [(f64, f64); 3]| {
        let first = points.into_iter().find(|(x, y)| x.abs() > 1e-6 || y.abs() > 1e-6);
        first.map_or(1.0, |(x, y)| if x > 1e-6 { (y / x).clamp(-SLOPE, SLOPE) } else { SLOPE.copysign(y) })
    };
    (of([(x1, y1), (x2, y2), (1.0, 1.0)]), of([(1.0 - x2, 1.0 - y2), (1.0 - x1, 1.0 - y1), (1.0, 1.0)]))
}

#[derive(Clone, Copy, Debug)]
struct Knot {
    eye: Vec3,
    target: Vec3,
    look: Look,
    /// What is sharp is what it looks at.
    follows: bool,
    flow: f64,
    arrive: f64,
    leave: f64,
    /// The camera does not move here, or not any more.
    rests: bool,
}

/// How a stretch passes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Smooth,
    Eased([f64; 4]),
    /// It stays, then jumps.
    Hold,
    /// There is no time between.
    Cut,
}

#[derive(Clone, Copy, Debug)]
struct Stretch {
    way: Way,
    /// Slopes over the whole stretch at its beginning and end.
    from: Rate,
    to: Rate,
    /// Along it the camera looks at one point.
    fixed: bool,
}

/// One shot of a tour: from one cut to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotSpan {
    /// Its stops, counting from 0.
    pub first: usize,
    pub last: usize,
    /// Seconds.
    pub from: f64,
    pub to: f64,
}

/// The journey of a tour, by time.
#[derive(Clone, Debug)]
pub struct Motion {
    knots: Vec<Knot>,
    /// Between knot `i` and the next one.
    between: Vec<Stretch>,
    stops: usize,
}

/// The rate at a stop between two stretches: the parabola through the three values, but never
/// much faster than the slower side, and zero where the value turns back.
pub(super) fn level_rate(before: f64, h0: f64, after: f64, h1: f64) -> f64 {
    if before * after <= 0.0 {
        return 0.0;
    }
    let v = (before * h1 + after * h0) / (h0 + h1);
    let most = before.abs().min(after.abs()) * RUSH;
    v.clamp(-most, most)
}

fn seconds(v: f64, least: f64) -> f64 {
    if v.is_finite() { v.clamp(least, LONGEST) } else { least.max(1.0) }
}

/// What changes from one stop to the next.
fn change(a: &Knot, b: &Knot) -> Rate {
    let mut look = a.look;
    for (v, w) in look.iter_mut().zip(&b.look) {
        *v = w - *v;
    }
    look[AZIMUTH] = wrap(look[AZIMUTH]);
    Rate { eye: b.eye - a.eye, look }
}

/// A slope taken over from the stretch beside it, never so steep that the camera would go back.
fn taken(v: &Rate, all: &Rate) -> Rate {
    let far = all.eye.len() * MOST;
    let mut look = v.look;
    for (v, w) in look.iter_mut().zip(&all.look) {
        *v = if *v * *w <= 0.0 { 0.0 } else { v.clamp(-w.abs() * MOST, w.abs() * MOST) };
    }
    Rate { eye: v.eye * (far / v.eye.len().max(1e-12)).min(1.0), look }
}

impl Motion {
    /// The motion through `stops` (metres). Stops that are not finite are left out.
    pub fn new(stops: &[TourStop3d], closed: bool) -> Option<Motion> {
        let list: Vec<&TourStop3d> =
            stops.iter().filter(|s| s.position.is_finite() && s.target.is_finite() && s.lens.is_finite()).take(MAX_TOUR_STOPS).collect();
        let closed = closed && list.len() > 1;
        let count = list.len();
        let list: Vec<&TourStop3d> = list.iter().chain(list.first().filter(|_| closed)).copied().collect();
        let mut knots = Vec::with_capacity(list.len());
        let mut between = Vec::with_capacity(count);
        let mut now = 0.0;
        for (i, s) in list.iter().enumerate() {
            let away = s.target - s.position;
            let flat = away.x.hypot(away.y);
            let distance = away.len();
            let elevation = if distance > 1e-9 { (-away.z).atan2(flat) } else { 0.0 };
            // The heading of a stop that looks straight down comes later, from its neighbours.
            let azimuth = if flat > STEEP * distance.max(1e-6) { away.x.atan2(away.y) } else { f64::NAN };
            let leave = now + if i == count { 0.0 } else { seconds(s.pause, 0.0) };
            let distance = distance.max(0.01).ln();
            let good = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
            let focus = good(s.focus, 0.0, 1e9);
            let blur = good(s.blur, 0.0, 1e6);
            knots.push(Knot {
                eye: s.position,
                target: s.target,
                look: [
                    azimuth,
                    elevation.clamp(-FRAC_PI_2, FRAC_PI_2),
                    distance,
                    (fov_of(s.lens) / 2.0).tan().ln(),
                    good(s.roll, -LEAN, LEAN).to_radians(),
                    if focus > 0.0 { focus.max(1e-3).ln() } else { distance },
                    if blur > 0.0 { 1.0 / blur.max(0.1) } else { 0.0 },
                ],
                follows: focus <= 0.0,
                flow: if s.flow.is_finite() { s.flow.clamp(0.0, 1.0) } else { 1.0 },
                arrive: now,
                leave,
                rests: leave > now,
            });
            let Some(next) = list.get(i + 1) else { break };
            let way = match s.ease.filter(Ease3d::usable) {
                _ if next.cut => Way::Cut,
                Some(Ease3d::Hold) => Way::Hold,
                Some(Ease3d::Curve(c)) => Way::Eased(c),
                None => Way::Smooth,
            };
            between.push(Stretch { way, from: Rate::default(), to: Rate::default(), fixed: false });
            now = leave + if way == Way::Cut { 0.0 } else { seconds(s.seconds, SHORTEST) };
        }
        let last = knots.len().checked_sub(1)?;
        for (i, k) in knots.iter_mut().enumerate() {
            let jumps = |j: Option<usize>| j.and_then(|j| between.get(j)).is_some_and(|b| matches!(b.way, Way::Hold | Way::Cut));
            k.rests |= i == 0 || i == last || jumps(i.checked_sub(1)) || jumps(Some(i));
        }
        settle_headings(&mut knots);
        for (b, (p, q)) in between.iter_mut().zip(knots.iter().zip(knots.iter().skip(1))) {
            b.fixed = !matches!(b.way, Way::Hold | Way::Cut) && same_target(p, q);
        }
        let mut m = Motion { knots, between, stops: count };
        m.set_slopes();
        Some(m)
    }

    /// How fast the camera goes through knot `i`, in a second.
    fn pass(&self, i: usize) -> Rate {
        let (Some(j), Some(b)) = (i.checked_sub(1), self.knots.get(i)) else { return Rate::default() };
        let (Some(a), Some(c)) = (self.knots.get(j), self.knots.get(i + 1)) else { return Rate::default() };
        // It stands still here.
        if b.rests {
            return Rate::default();
        }
        let (h0, h1) = (b.arrive - a.leave, c.arrive - b.leave);
        let (p, q) = (change(a, b).times(1.0 / h0), change(b, c).times(1.0 / h1));
        let v = (p.eye * h1 + q.eye * h0) * (1.0 / (h0 + h1));
        let most = p.eye.len().min(q.eye.len()) * RUSH;
        let mut out = Rate { eye: v * (b.flow * (most / v.len().max(1e-12)).min(1.0)), look: [0.0; 7] };
        for (o, (x, y)) in out.look.iter_mut().zip(p.look.iter().zip(&q.look)) {
            *o = level_rate(*x, h0, *y, h1);
        }
        if [j, i].iter().any(|j| self.between.get(*j).is_some_and(|s| s.fixed)) {
            // As fast as the point goes by.
            let (d, w) = (b.target - b.eye, -out.eye);
            let flat = d.x.hypot(d.y).max(1e-9);
            let all = d.len().max(1e-9);
            out.look[AZIMUTH] = (d.y * w.x - d.x * w.y) / (flat * flat);
            out.look[ELEVATION] = (d.z * (d.x * w.x + d.y * w.y) / flat - flat * w.z) / (all * all);
            out.look[DISTANCE] = d.dot(w) / (all * all);
        }
        if b.follows {
            out.look[FOCUS] = out.look[DISTANCE];
        }
        out
    }

    fn set_slopes(&mut self) {
        let pass: Vec<Rate> = (0..self.knots.len()).map(|i| self.pass(i)).collect();
        let get = |i: usize| pass.get(i).copied().unwrap_or_default();
        let old = self.knots.clone();
        let pair = |i: usize| old.get(i).zip(old.get(i + 1));
        // First where the person says how fast.
        for (i, s) in self.between.iter_mut().enumerate().filter(|(_, s)| matches!(s.way, Way::Eased(_))) {
            let Some((a, b)) = pair(i) else { continue };
            let (all, h) = (change(a, b), b.arrive - a.leave);
            // Along the way it goes as far in every part of the curve: the curve alone says how fast.
            let end = |k: &Knot, v: Rate| {
                if k.rests {
                    return all;
                }
                let dir = v.eye.normalized() * k.flow + all.eye.normalized() * (1.0 - k.flow);
                Rate { eye: if v.eye == Vec3::ZERO { all.eye } else { dir.normalized() * all.eye.len() }, look: v.times(h).look }
            };
            (s.from, s.to) = (end(a, get(i)), end(b, get(i + 1)));
        }
        // The smooth stretches beside them go on as fast.
        let given = self.between.clone();
        let speed = |i: Option<usize>, ending: bool| -> Option<Rate> {
            let i = i?;
            let s = given.get(i)?;
            let Way::Eased(c) = &s.way else { return None };
            let (a, b) = pair(i)?;
            let (first, last) = slopes(c);
            Some(if ending { s.to.times(last) } else { s.from.times(first) }.times(1.0 / (b.arrive - a.leave)))
        };
        for (i, s) in self.between.iter_mut().enumerate().filter(|(_, s)| s.way == Way::Smooth) {
            let Some((a, b)) = pair(i) else { continue };
            let (all, h) = (change(a, b), b.arrive - a.leave);
            let end = |k: &Knot, own: Rate, beside: Option<Rate>| match beside {
                Some(v) if !k.rests => taken(&v.times(h), &all),
                _ => own.times(h),
            };
            (s.from, s.to) = (end(a, get(i), speed(i.checked_sub(1), true)), end(b, get(i + 1), speed(Some(i + 1), false)));
        }
    }

    /// Seconds from the first moment to the last one.
    pub fn duration(&self) -> f64 {
        self.knots.last().map_or(0.0, |k| k.leave)
    }

    /// Stretches between stops: one less than the stops, as many when the tour is closed.
    pub fn stretches(&self) -> usize {
        self.between.len()
    }

    /// When the camera leaves stop `i` and when it comes to the next one. `None` where it jumps:
    /// at a cut, and at the end of a stretch that is held.
    pub fn stretch(&self, i: usize) -> Option<(f64, f64)> {
        self.between.get(i).filter(|b| !matches!(b.way, Way::Cut | Way::Hold))?;
        let (from, to) = (self.knots.get(i)?.leave, self.knots.get(i + 1)?);
        // At the very moment of a cut the camera is already in the next shot.
        let gone = to.leave <= to.arrive && self.between.get(i + 1).is_some_and(|b| matches!(b.way, Way::Cut));
        Some((from, if gone { (to.arrive - 1e-7).max(from) } else { to.arrive }))
    }

    /// When the camera comes to each stop.
    pub fn arrivals(&self) -> Vec<f64> {
        self.knots.iter().take(self.stops).map(|k| k.arrive).collect()
    }

    /// The shots, in their order: at least one.
    pub fn shots(&self) -> Vec<ShotSpan> {
        let cuts = self.between.iter().take(self.stops.saturating_sub(1)).enumerate().filter(|(_, b)| b.way == Way::Cut).map(|(i, _)| i + 1);
        let firsts: Vec<usize> = std::iter::once(0).chain(cuts).collect();
        let time = |i: usize| self.knots.get(i).map_or(0.0, |k| k.arrive);
        let next = |n: usize| firsts.get(n + 1).copied();
        let shot = |(n, f): (usize, &usize)| ShotSpan {
            first: *f,
            last: next(n).unwrap_or(self.stops).saturating_sub(1),
            from: time(*f),
            to: next(n).map_or_else(|| self.duration(), time),
        };
        firsts.iter().enumerate().map(shot).collect()
    }

    /// The moments the camera jumps to another place, seconds.
    pub fn jumps(&self) -> Vec<f64> {
        let at = self.knots.iter().skip(1).zip(&self.between).filter(|(_, b)| matches!(b.way, Way::Cut | Way::Hold));
        let end = self.duration();
        at.map(|(k, _)| k.arrive).filter(|t| *t < end).collect()
    }

    /// The knot the camera left last, or is at.
    fn index(&self, t: f64) -> usize {
        let i = self.knots.partition_point(|k| k.arrive <= t).saturating_sub(1);
        // At the very end of a journey that begins again with a cut, it has not begun again.
        let over = i + 1 == self.knots.len() && i >= self.stops && self.between.last().is_some_and(|b| matches!(b.way, Way::Cut));
        i - usize::from(over)
    }

    /// The camera at a moment; before the beginning and after the end it stands still.
    pub fn at(&self, time: f64) -> Pose {
        let t = if time.is_finite() { time.clamp(0.0, self.duration()) } else { 0.0 };
        let i = self.index(t);
        let Some(a) = self.knots.get(i) else { return Pose::default() };
        let of = |eye: Vec3, l: Look, follows: bool| Pose {
            eye,
            azimuth: wrap(l[AZIMUTH]),
            elevation: l[ELEVATION].clamp(-FRAC_PI_2, FRAC_PI_2),
            distance: l[DISTANCE].min(50.0).exp().max(0.01),
            fov: (2.0 * l[ZOOM].min(50.0).exp().atan()).clamp(0.01, PI - 0.05),
            roll: l[ROLL],
            focus: if follows { 0.0 } else { l[FOCUS].min(50.0).exp() },
            blur: if l[APERTURE] > 1e-6 { 1.0 / l[APERTURE] } else { 0.0 },
        };
        let still = || of(a.eye, a.look, a.follows);
        let (Some(b), Some(w)) = (self.knots.get(i + 1).filter(|b| t > a.leave && t < b.arrive), self.between.get(i)) else { return still() };
        let s = ((t - a.leave) / (b.arrive - a.leave)).clamp(0.0, 1.0);
        let s = match &w.way {
            Way::Smooth => s,
            Way::Eased(c) => eased(c, s),
            Way::Hold | Way::Cut => return still(),
        };
        let axis = |f: &dyn Fn(Vec3) -> f64| curve(f(a.eye), f(w.from.eye), f(b.eye), f(w.to.eye), s);
        let eye = Vec3::new(axis(&|v| v.x), axis(&|v| v.y), axis(&|v| v.z));
        let all = change(a, b);
        let mut look = a.look;
        for ((v, d), (m, n)) in look.iter_mut().zip(&all.look).zip(w.from.look.iter().zip(&w.to.look)) {
            *v = curve(*v, *m, *v + d, *n, s);
        }
        if w.fixed {
            let target = a.target + (b.target - a.target) * (s * s * (3.0 - 2.0 * s)).clamp(0.0, 1.0);
            let d = target - eye;
            let flat = d.x.hypot(d.y);
            if flat > SAME {
                (look[AZIMUTH], look[ELEVATION], look[DISTANCE]) = (d.x.atan2(d.y), (-d.z).atan2(flat), d.len().ln());
            }
        }
        of(eye, look, a.follows && b.follows)
    }

    /// How fast the eye goes at a moment, metres in a second.
    pub fn speed(&self, time: f64) -> f64 {
        let t = if time.is_finite() { time.clamp(0.0, self.duration()) } else { 0.0 };
        let Some((from, to)) = self.stretch(self.index(t)) else { return 0.0 };
        if t < from {
            return 0.0;
        }
        let (p, q) = ((t - 1e-4).max(from), (t + 1e-4).min(to));
        if q > p { (self.at(q).eye - self.at(p).eye).len() / (q - p) } else { 0.0 }
    }

    /// Frames of a film of `rate` images a second: N seconds have N times `rate` of them.
    pub fn frames(&self, rate: f64) -> u64 {
        let n = (self.duration() * rate).round();
        if n.is_finite() && n >= 1.0 { n.min(1e9) as u64 } else { 1 }
    }

    /// The way of the eye, for drawing it: one line for each part without a jump, with the seconds
    /// of its points. Where the camera only looks about, the line is one point.
    pub fn lines(&self, per_stretch: usize) -> Vec<Vec<(f64, Vec3)>> {
        let n = per_stretch.clamp(1, 64);
        let mut out: Vec<Vec<(f64, Vec3)>> = vec![Vec::new()];
        for (i, k) in self.knots.iter().enumerate() {
            let before = i.checked_sub(1).and_then(|j| Some((j, self.knots.get(j)?, self.between.get(j)?)));
            match before {
                Some((_, _, w)) if matches!(w.way, Way::Cut | Way::Hold) => {
                    if i >= self.stops {
                        break;
                    }
                    out.push(Vec::new());
                }
                Some((j, a, w)) => {
                    let along = |v: Vec3| v.cross(k.eye - a.eye).len() < 1e-9;
                    let n = if along(w.from.eye) && along(w.to.eye) && w.way == Way::Smooth { 1 } else { n };
                    if let (Some(l), Some((from, to))) = (out.last_mut(), self.stretch(j)) {
                        l.extend((1..n).map(|j| from + (to - from) * j as f64 / n as f64).map(|t| (t, self.at(t).eye)));
                    }
                }
                None => {}
            }
            if let Some(l) = out.last_mut() {
                l.push((k.arrive, k.eye));
            }
        }
        out
    }

    /// All points of [`Motion::lines`].
    pub fn line(&self, per_stretch: usize) -> Vec<Vec3> {
        self.lines(per_stretch).into_iter().flatten().map(|p| p.1).collect()
    }
}

/// Stops that look straight down or up head the way of the last stop that has a heading.
fn settle_headings(knots: &mut [Knot]) {
    let mut last = knots.iter().map(|k| k.look[AZIMUTH]).find(|a| a.is_finite()).unwrap_or(0.0);
    for k in knots {
        if k.look[AZIMUTH].is_finite() {
            last = k.look[AZIMUTH];
        } else {
            k.look[AZIMUTH] = last;
        }
    }
}

/// Whether both stops look at one point that the way between them does not come close to.
fn same_target(a: &Knot, b: &Knot) -> bool {
    if (a.target - b.target).len() > SAME {
        return false;
    }
    let (p, q, c) = (a.eye.xy(), b.eye.xy(), a.target.xy());
    let d = q - p;
    let t = if d.len() > 1e-9 { ((c - p).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
    let near = (p + d * t).dist(c);
    near > 0.3 && near > (q - p).len() * 0.15
}
