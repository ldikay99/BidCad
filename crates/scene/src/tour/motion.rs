//! Where the camera of a tour is at every moment.
//!
//! Between stops the camera follows cubic curves in time. The speed of the eye, of the turn and
//! of the lens is the same on both sides of every stop, and zero at the beginning, at the end and
//! at every pause, so nothing ever jerks. A stop with less `flow` is passed more slowly, down to
//! a standstill, which also straightens the stretches next to it.
//!
//! The look is kept as two angles, not as a point carried through space: a target that passes
//! close to the eye would whip the camera round. Two stops that look at the same point are the
//! exception: between them the camera keeps looking exactly at it.

use std::f64::consts::{FRAC_PI_2, PI};

use bidcad_doc::{Handle, MAX_TOUR_STOPS, TourStop3d};
use bidcad_geom::{Mat4, Vec3};

use super::{LONGEST, SHORTEST, fov_of, wrap};
use crate::SceneCamera;

/// Targets closer than this are the same point, metres.
const SAME: f64 = 0.01;
/// Looking this close to straight down or up, the direction in the plan says nothing.
const STEEP: f64 = 1e-4;
/// How much faster than the slower stretch beside it a stop may be passed.
const RUSH: f64 = 1.5;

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
}

impl Pose {
    pub fn forward(&self) -> Vec3 {
        let ((sa, ca), (se, ce)) = (self.azimuth.sin_cos(), self.elevation.sin_cos());
        Vec3::new(sa * ce, ca * ce, -se)
    }
    pub fn right(&self) -> Vec3 {
        let (s, c) = self.azimuth.sin_cos();
        Vec3::new(c, -s, 0.0)
    }
    pub fn target(&self) -> Vec3 {
        self.eye + self.forward() * self.distance
    }
    /// Camera to world: it looks along its -Z, +Y up.
    pub fn transform(&self) -> Mat4 {
        let (f, r, e) = (self.forward(), self.right(), self.eye);
        let u = r.cross(f);
        Mat4 { m: [[r.x, u.x, -f.x, e.x], [r.y, u.y, -f.y, e.y], [r.z, u.z, -f.z, e.z], [0.0, 0.0, 0.0, 1.0]] }
    }
    pub fn camera(&self, name: &str) -> SceneCamera {
        SceneCamera { name: name.to_owned(), handle: Handle(0), transform: self.transform(), fov: self.fov, ortho: 0.0, exposure: 1.0 }
    }
}

/// A number and how fast it changes.
#[derive(Clone, Copy, Debug, Default)]
struct Rate {
    v: f64,
    d: f64,
}

fn curve(a: Rate, b: Rate, h: f64, s: f64) -> f64 {
    let (s2, s3) = (s * s, s * s * s);
    a.v * (2.0 * s3 - 3.0 * s2 + 1.0) + a.d * h * (s3 - 2.0 * s2 + s) + b.v * (3.0 * s2 - 2.0 * s3) + b.d * h * (s3 - s2)
}

#[derive(Clone, Copy, Debug)]
struct Knot {
    eye: Vec3,
    speed: Vec3,
    target: Vec3,
    azimuth: Rate,
    elevation: Rate,
    /// Logarithms: sizes change by the same share in the same time.
    distance: Rate,
    zoom: Rate,
    arrive: f64,
    leave: f64,
}

/// The journey of a tour, by time.
#[derive(Clone, Debug)]
pub struct Motion {
    knots: Vec<Knot>,
    /// Between knot `i` and the next one the camera looks at one point.
    fixed: Vec<bool>,
    stops: usize,
}

/// The rate at a stop between two stretches: the parabola through the three values, but never
/// much faster than the slower side, and zero where the value turns back.
fn level_rate(before: f64, h0: f64, after: f64, h1: f64) -> f64 {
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

impl Motion {
    /// The motion through `stops` (metres). Stops that are not finite are left out.
    pub fn new(stops: &[TourStop3d], closed: bool) -> Option<Motion> {
        let list: Vec<TourStop3d> =
            stops.iter().filter(|s| s.position.is_finite() && s.target.is_finite() && s.lens.is_finite()).take(MAX_TOUR_STOPS).copied().collect();
        let closed = closed && list.len() > 1;
        let count = list.len();
        let list: Vec<TourStop3d> = list.iter().chain(list.first().filter(|_| closed)).copied().collect();
        let mut knots = Vec::with_capacity(list.len());
        let mut now = 0.0;
        for (i, s) in list.iter().enumerate() {
            let away = s.target - s.position;
            let flat = away.x.hypot(away.y);
            let distance = away.len();
            let elevation = if distance > 1e-9 { (-away.z).atan2(flat) } else { 0.0 };
            // The heading of a stop that looks straight down comes later, from its neighbours.
            let azimuth = if flat > STEEP * distance.max(1e-6) { away.x.atan2(away.y) } else { f64::NAN };
            let leave = now + if i == count { 0.0 } else { seconds(s.pause, 0.0) };
            knots.push(Knot {
                eye: s.position,
                speed: Vec3::ZERO,
                target: s.target,
                azimuth: Rate { v: azimuth, d: 0.0 },
                elevation: Rate { v: elevation.clamp(-FRAC_PI_2, FRAC_PI_2), d: 0.0 },
                distance: Rate { v: distance.max(0.01).ln(), d: 0.0 },
                zoom: Rate { v: (fov_of(s.lens) / 2.0).tan().ln(), d: 0.0 },
                arrive: now,
                leave,
            });
            now = leave + seconds(s.seconds, SHORTEST);
        }
        if knots.is_empty() {
            return None;
        }
        settle_headings(&mut knots);
        let fixed: Vec<bool> = knots.iter().zip(knots.iter().skip(1)).map(|(a, b)| same_target(a, b)).collect();
        let mut m = Motion { knots, fixed, stops: count };
        m.speeds(&list);
        Some(m)
    }

    fn speeds(&mut self, list: &[TourStop3d]) {
        let old = self.knots.clone();
        for (i, k) in self.knots.iter_mut().enumerate().skip(1) {
            let (Some(a), Some(b), Some(c)) = (old.get(i - 1), old.get(i), old.get(i + 1)) else { continue };
            // It stands still here.
            if b.leave > b.arrive {
                continue;
            }
            let (h0, h1) = (b.arrive - a.leave, c.arrive - b.leave);
            let (d0, d1) = ((b.eye - a.eye) * (1.0 / h0), (c.eye - b.eye) * (1.0 / h1));
            let v = (d0 * h1 + d1 * h0) * (1.0 / (h0 + h1));
            let most = d0.len().min(d1.len()) * RUSH;
            let flow = list.get(i).map_or(1.0, |s| if s.flow.is_finite() { s.flow.clamp(0.0, 1.0) } else { 1.0 });
            k.speed = v * (flow * (most / v.len().max(1e-12)).min(1.0));
            let rate = |f: &dyn Fn(&Knot) -> f64| level_rate((f(b) - f(a)) / h0, h0, (f(c) - f(b)) / h1, h1);
            k.zoom.d = rate(&|k| k.zoom.v);
            let looks_at_one = [i - 1, i].iter().any(|j| self.fixed.get(*j).copied().unwrap_or(false));
            if looks_at_one {
                // As fast as the point goes by.
                let (d, w) = (b.target - b.eye, -k.speed);
                let flat = d.x.hypot(d.y).max(1e-9);
                let all = d.len().max(1e-9);
                k.azimuth.d = (d.y * w.x - d.x * w.y) / (flat * flat);
                k.elevation.d = (d.z * (d.x * w.x + d.y * w.y) / flat - flat * w.z) / (all * all);
                k.distance.d = d.dot(w) / (all * all);
            } else {
                k.azimuth.d = level_rate(wrap(b.azimuth.v - a.azimuth.v) / h0, h0, wrap(c.azimuth.v - b.azimuth.v) / h1, h1);
                k.elevation.d = rate(&|k| k.elevation.v);
                k.distance.d = rate(&|k| k.distance.v);
            }
        }
    }

    /// Seconds from the first moment to the last one.
    pub fn duration(&self) -> f64 {
        self.knots.last().map_or(0.0, |k| k.leave)
    }

    /// Stretches between stops: one less than the stops, as many when the tour is closed.
    pub fn stretches(&self) -> usize {
        self.knots.len().saturating_sub(1)
    }

    /// When the camera leaves stop `i` and when it comes to the next one.
    pub fn stretch(&self, i: usize) -> Option<(f64, f64)> {
        Some((self.knots.get(i)?.leave, self.knots.get(i + 1)?.arrive))
    }

    /// When the camera comes to each stop.
    pub fn arrivals(&self) -> Vec<f64> {
        self.knots.iter().take(self.stops).map(|k| k.arrive).collect()
    }

    /// The camera at a moment; before the beginning and after the end it stands still.
    pub fn at(&self, time: f64) -> Pose {
        let t = if time.is_finite() { time.clamp(0.0, self.duration()) } else { 0.0 };
        let i = self.knots.partition_point(|k| k.arrive <= t).saturating_sub(1);
        let Some(a) = self.knots.get(i) else { return Pose::default() };
        let still = || Pose {
            eye: a.eye,
            azimuth: wrap(a.azimuth.v),
            elevation: a.elevation.v,
            distance: a.distance.v.exp(),
            fov: 2.0 * a.zoom.v.exp().atan(),
        };
        let Some(b) = self.knots.get(i + 1).filter(|_| t > a.leave) else { return still() };
        let h = b.arrive - a.leave;
        let s = ((t - a.leave) / h).clamp(0.0, 1.0);
        let axis = |f: &dyn Fn(Vec3) -> f64| curve(Rate { v: f(a.eye), d: f(a.speed) }, Rate { v: f(b.eye), d: f(b.speed) }, h, s);
        let eye = Vec3::new(axis(&|v| v.x), axis(&|v| v.y), axis(&|v| v.z));
        let fov = 2.0 * curve(a.zoom, b.zoom, h, s).exp().atan();
        if self.fixed.get(i).copied().unwrap_or(false) {
            let target = a.target + (b.target - a.target) * (s * s * (3.0 - 2.0 * s));
            let d = target - eye;
            let flat = d.x.hypot(d.y);
            if flat > SAME {
                return Pose { eye, azimuth: d.x.atan2(d.y), elevation: (-d.z).atan2(flat), distance: d.len(), fov };
            }
        }
        let to = Rate { v: a.azimuth.v + wrap(b.azimuth.v - a.azimuth.v), d: b.azimuth.d };
        Pose {
            eye,
            azimuth: wrap(curve(a.azimuth, to, h, s)),
            elevation: curve(a.elevation, b.elevation, h, s).clamp(-FRAC_PI_2, FRAC_PI_2),
            distance: curve(a.distance, b.distance, h, s).exp().max(0.01),
            fov: fov.clamp(0.01, PI - 0.05),
        }
    }

    /// Frames of a film of `rate` images a second: N seconds have N times `rate` of them.
    pub fn frames(&self, rate: f64) -> u64 {
        let n = (self.duration() * rate).round();
        if n.is_finite() && n >= 1.0 { n.min(1e9) as u64 } else { 1 }
    }

    /// The way of the eye as a line, for drawing it.
    pub fn line(&self, per_stretch: usize) -> Vec<Vec3> {
        let n = per_stretch.clamp(1, 64);
        let mut out: Vec<Vec3> = self.knots.first().map(|k| k.eye).into_iter().collect();
        for (a, b) in self.knots.iter().zip(self.knots.iter().skip(1)) {
            let straight = a.speed == Vec3::ZERO && b.speed == Vec3::ZERO;
            let n = if straight { 1 } else { n };
            out.extend((1..n).map(|j| self.at(a.leave + (b.arrive - a.leave) * j as f64 / n as f64).eye));
            out.push(b.eye);
        }
        out
    }
}

/// Stops that look straight down or up head the way of the last stop that has a heading.
fn settle_headings(knots: &mut [Knot]) {
    let mut last = knots.iter().map(|k| k.azimuth.v).find(|a| a.is_finite()).unwrap_or(0.0);
    for k in knots {
        if k.azimuth.v.is_finite() {
            last = k.azimuth.v;
        } else {
            k.azimuth.v = last;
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
