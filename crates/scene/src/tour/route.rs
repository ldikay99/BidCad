//! Ways from one place to another that go round things: on foot through the doors, or outside
//! around the building.

use std::cell::OnceCell;
use std::rc::Rc;

use bidcad_geom::{Vec2, Vec3};

use super::nav::Nav;
use super::{EYE_HEIGHT, Pose, Sample, Solids, wrap};
use crate::Scene;

/// Walking speed, metres per second, and turning speed, radians per second, unless told otherwise.
pub(super) const WALK: f64 = 0.9;
pub(super) const TURN: f64 = 0.8;
/// How far ahead somebody walking looks, metres.
const AHEAD: f64 = 1.5;
/// Room kept from walls when the corners of a way are rounded, metres.
const ELBOW: f64 = 0.42;
/// Eyes higher than this over the floor are not those of somebody standing there, metres.
const TALL: f64 = 2.6;

/// The model as something to walk in.
#[derive(Clone)]
pub(super) struct Ground<'a> {
    pub solids: &'a Solids,
    scene: &'a Scene,
    /// Surveyed for the first who asks for it, and for all who share it.
    nav: Rc<OnceCell<Option<Nav>>>,
}

impl<'a> Ground<'a> {
    pub fn new(scene: &'a Scene, solids: &'a Solids) -> Ground<'a> {
        Ground { solids, scene, nav: Rc::default() }
    }

    pub fn nav(&self) -> Option<&Nav> {
        self.nav.get_or_init(|| Nav::new(self.scene, self.solids)).as_ref()
    }

    /// Whether one can move in a straight line.
    fn free(&self, a: Vec3, b: Vec3) -> bool {
        let d = b - a;
        let side = Vec3::new(-d.y, d.x, 0.0).normalized() * 0.12;
        [Vec3::ZERO, side, -side].iter().all(|s| self.solids.between(a + *s, b + *s).is_none())
            && self.solids.between(a - Vec3::Z * 0.12, b - Vec3::Z * 0.12).is_none()
            && self.solids.ground().is_none_or(|z| (a.z - z) * (b.z - z) > 0.0 || self.solids.ground_is_open(a.xy()))
    }

    /// The way on foot as a line of eyes a step apart, round and in the middle of doors.
    pub fn walk(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let nav = self.nav()?;
        self.walk_between(self.foot(nav, from)?, self.foot(nav, to)?)
    }

    /// Where somebody with the eye at `eye` stands: not on the other side of a wall.
    fn foot(&self, nav: &Nav, eye: Vec3) -> Option<u32> {
        nav.nearest_free(eye, 1.0, TALL, |p| self.solids.between(eye, p + Vec3::Z * EYE_HEIGHT).is_none())
    }

    pub fn walk_between(&self, a: u32, b: u32) -> Option<Vec<Vec3>> {
        let nav = self.nav()?;
        let way = nav.way(a, b)?;
        Some(self.rounded(nav, way))
    }

    fn rounded(&self, nav: &Nav, way: Vec<Vec3>) -> Vec<Vec3> {
        let mut p = way;
        let keep: Vec<f64> = p.iter().map(|q| nav.clear(*q).min(ELBOW)).collect();
        // The corners of the grid go first; walls are kept away from.
        for _ in 0..160 {
            let old = p.clone();
            for (i, q) in p.iter_mut().enumerate().skip(1) {
                let (Some(a), Some(b), Some(room)) = (old.get(i - 1), old.get(i + 1), keep.get(i)) else { continue };
                let want = q.xy() * 0.5 + (a.xy() + b.xy()) * 0.25;
                let at = want.to3(q.z);
                if nav.clear(at) >= *room - 1e-6
                    && let Some(z) = nav.floor(at)
                {
                    *q = want.to3(z);
                }
            }
        }
        // The eye does not hop over steps.
        for _ in 0..12 {
            let old: Vec<f64> = p.iter().map(|q| q.z).collect();
            for (i, q) in p.iter_mut().enumerate().skip(1) {
                if let (Some(a), Some(b)) = (old.get(i - 1), old.get(i + 1)) {
                    q.z = q.z * 0.5 + (a + b) * 0.25;
                }
            }
        }
        p.into_iter().map(|q| q + Vec3::Z * EYE_HEIGHT).collect()
    }

    /// Outside around the building: along a circle, or over the roof when there is no room.
    fn around(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let (lo, hi) = self.solids.bounds?;
        let middle = ((lo + hi) * 0.5).xy();
        let far = (hi - lo).xy().len() / 2.0;
        let polar = |p: Vec3| {
            let d = p.xy() - middle;
            (d.y.atan2(d.x), d.len())
        };
        let ((a0, r0), (a1, r1)) = (polar(from), polar(to));
        let turn = wrap(a1 - a0);
        let other = turn - turn.signum() * std::f64::consts::TAU;
        for wide in [1.05, 1.3] {
            for lift in [0.0, (hi.z + 2.0 - from.z.min(to.z)).max(0.0)] {
                for sweep in [turn, other] {
                    let n = ((sweep.abs() * far.max(1.0) / 0.5).ceil() as usize).clamp(4, 2000);
                    let r = far * wide + 1.0;
                    let ring = |i: usize| {
                        let s = i as f64 / n as f64;
                        // Out to the circle, along it and in again.
                        let bump = (std::f64::consts::PI * s).sin().max(0.0).sqrt();
                        let straight = r0 + (r1 - r0) * s;
                        let q = middle + Vec2::from_angle(a0 + sweep * s) * (straight + (r.max(straight) - straight) * bump);
                        q.to3(from.z + (to.z - from.z) * s + lift * bump)
                    };
                    let line: Vec<Vec3> = (0..=n).map(ring).collect();
                    if self.clear_line(&line) {
                        return Some(line);
                    }
                }
            }
        }
        None
    }

    fn clear_line(&self, line: &[Vec3]) -> bool {
        line.iter().zip(line.iter().skip(1)).all(|(a, b)| self.free(*a, *b))
    }

    /// From high up to the ground and on foot from there.
    fn down(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let nav = self.nav()?;
        let (lo, hi) = self.solids.bounds?;
        let end = self.foot(nav, to)?;
        let (middle, half) = (((lo + hi) * 0.5).xy(), (hi - lo).xy() * 0.5);
        let floor = self.solids.ground().unwrap_or(lo.z);
        // Straight down, and in rings around the building from far to near: gardens have trees.
        let ring = |i: usize| {
            let (r, a) = (i / 32, Vec2::from_angle(std::f64::consts::TAU * (i % 32) as f64 / 32.0));
            let (share, more) = [(1.0, 2.0), (1.0, 0.0), (0.85, 0.0), (0.7, 0.0), (0.55, 0.0), (0.4, 0.0)].get(r).copied().unwrap_or((1.0, 2.0));
            middle + Vec2::new(a.x * (half.x * share + more), a.y * (half.y * share + more))
        };
        let place = |narrow: f64| {
            let (cost, _) = nav.reach(end, narrow, None);
            let mut best: Option<(f64, u32, Vec3)> = None;
            for p in std::iter::once(from.xy()).chain((0..6 * 32).map(ring)) {
                let Some(k) = nav.nearest(p.to3(floor + EYE_HEIGHT), 1.5, TALL) else { continue };
                let Some(c) = cost.get(k as usize).filter(|c| c.is_finite()) else { continue };
                let Some(eye) = nav.point(k).map(|q| q + Vec3::Z * EYE_HEIGHT) else { continue };
                let total = f64::from(*c) + (eye - from).len();
                if best.is_none_or(|b| total < b.0) && self.free(from, eye) {
                    best = Some((total, k, eye));
                }
            }
            best
        };
        // Through narrow doors only when needed.
        let (_, k, eye) = [0.3, 0.2, 0.12].into_iter().find_map(place)?;
        let mut line = straight(from, eye);
        line.extend(self.walk_between(k, end)?.into_iter().skip(1));
        Some(line)
    }

    /// Let a line begin at `at` exactly, and come to its own way within a metre; straight to it
    /// where a wall or the frame of a door is nearer than that.
    fn blend(&self, line: &mut Vec<Vec3>, at: Vec3) {
        let Some(off) = line.first().map(|p| at - *p) else { return };
        for long in [1.0, 0.6, 0.35] {
            let mut bent = line.clone();
            let (mut run, mut last, mut touched) = (0.0, None::<Vec3>, 0);
            for p in &mut bent {
                run += last.map_or(0.0, |l| (*p - l).len());
                last = Some(*p);
                let s = (1.0 - run / (off.len() * 1.5).max(long)).clamp(0.0, 1.0);
                touched += usize::from(s > 0.0);
                *p = *p + off * (s * s * (3.0 - 2.0 * s));
            }
            if bent.get(..(touched + 1).min(bent.len())).is_some_and(|l| self.clear_line(l)) {
                *line = bent;
                return;
            }
        }
        if let Some(first) = line.first().copied()
            && off.len() > 0.02
        {
            line.splice(..1, straight(at, first));
        }
    }

    /// The best way between two eyes.
    pub fn between(&self, from: Vec3, to: Vec3) -> Option<(Leg, Vec<Vec3>)> {
        if self.free(from, to) {
            return Some((Leg::Straight, straight(from, to)));
        }
        let ends = |mut l: Vec<Vec3>| {
            // The eye starts and arrives at its own height and place.
            self.blend(&mut l, from);
            l.reverse();
            self.blend(&mut l, to);
            l.reverse();
            l
        };
        if let Some(l) = self.walk(from, to) {
            return Some((Leg::OnFoot, ends(l)));
        }
        if let Some(l) = self.around(from, to) {
            return Some((Leg::Around, l));
        }
        if let Some(l) = self.down(from, to) {
            return Some((Leg::Around, ends(l)));
        }
        let mut l = self.down(to, from)?;
        l.reverse();
        Some((Leg::Around, ends(l)))
    }
}

/// How a way goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    Straight,
    OnFoot,
    Around,
}

fn straight(a: Vec3, b: Vec3) -> Vec<Vec3> {
    let n = (((b - a).len() / 0.25).ceil() as usize).clamp(1, 4000);
    (0..=n).map(|i| a + (b - a) * (i as f64 / n as f64)).collect()
}

/// How fast a camera goes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pace {
    pub speed: f64,
    pub turn: f64,
}

fn smooth(s: f64) -> f64 {
    let s = s.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// The camera along a line of eyes: it leaves with the look of `a`, looks where it goes and
/// arrives with the look of `b`. Added after the last moment of `out`.
pub(super) fn travel(line: &[Vec3], a: &Pose, b: &Pose, pace: Pace, leg: Leg, out: &mut Vec<Sample>) {
    let mut far = Vec::with_capacity(line.len());
    let mut run = 0.0;
    for (i, p) in line.iter().enumerate() {
        if let Some(q) = i.checked_sub(1).and_then(|j| line.get(j)) {
            run += (*p - *q).len();
        }
        far.push(run);
    }
    let long = run.max(1e-9);
    // The look changes over the first and the last metres; on short ways over all of it.
    let turn_in = (long * 0.5).min(2.2);
    let at = |s: f64| -> Vec3 {
        let i = far.partition_point(|f| *f < s).clamp(1, line.len().max(2) - 1);
        let (Some(p), Some(q), Some(f), Some(g)) = (line.get(i - 1), line.get(i), far.get(i - 1), far.get(i)) else {
            return line.last().copied().unwrap_or(a.eye);
        };
        *p + (*q - *p) * ((s - f) / (g - f).max(1e-9)).clamp(0.0, 1.0)
    };
    let mut heading = a.azimuth;
    let mut poses: Vec<Pose> = Vec::with_capacity(line.len());
    for (i, p) in line.iter().enumerate() {
        let s = far.get(i).copied().unwrap_or(0.0);
        let d = at((s + AHEAD).min(long)) - *p;
        if d.xy().len() > 0.3 {
            heading = d.x.atan2(d.y);
        }
        let share = s / long;
        let mix = |x: f64, y: f64| x + (y - x) * share;
        // Outside and in a straight line the look goes from one to the other.
        let (own, tilt) = match leg {
            Leg::OnFoot => (heading, 0.05),
            _ => (a.azimuth + wrap(b.azimuth - a.azimuth) * smooth(share), mix(a.elevation, b.elevation)),
        };
        let (go, come) = (smooth(s / turn_in), smooth((long - s) / turn_in));
        let mut azimuth = own + wrap(a.azimuth - own) * (1.0 - go);
        azimuth += wrap(b.azimuth - azimuth) * (1.0 - come);
        let elevation = tilt + (a.elevation - tilt) * (1.0 - go) + (b.elevation - tilt) * (1.0 - come);
        poses.push(Pose {
            eye: *p,
            azimuth,
            elevation,
            distance: mix(a.distance, b.distance),
            fov: mix(a.fov, b.fov),
            roll: mix(a.roll, b.roll),
            focus: 0.0,
            blur: mix(a.blur, b.blur),
        });
    }
    // Time: as fast as the walk or the turn allows, slower at the ends.
    let speed = if leg == Leg::OnFoot { pace.speed } else { pace.speed.max(long / 7.0) };
    let mut dt: Vec<f64> = poses
        .iter()
        .zip(poses.iter().skip(1))
        .zip(&far)
        .map(|((p, q), s)| {
            let slow = ((s.min(long - s) + 0.08) / 0.9).clamp(0.1, 1.0).sqrt();
            let turned = wrap(q.azimuth - p.azimuth).abs().max((q.elevation - p.elevation).abs());
            ((q.eye - p.eye).len() / (speed * slow)).max(turned / pace.turn)
        })
        .collect();
    for _ in 0..6 {
        let old = dt.clone();
        let get = |i: usize| old.get(i).copied();
        for (i, v) in dt.iter_mut().enumerate() {
            let (l, r) = (i.checked_sub(1).and_then(get).unwrap_or(*v), get(i + 1).unwrap_or(*v));
            *v = *v * 0.5 + (l + r) * 0.25;
        }
    }
    let mut now = out.last().map_or(0.0, |s| s.time);
    let first = out.is_empty();
    for (i, p) in poses.into_iter().enumerate() {
        if let Some(j) = i.checked_sub(1) {
            now += dt.get(j).copied().unwrap_or(0.0).max(1e-3);
        }
        if i > 0 || first {
            out.push(Sample { time: now, pose: p });
        }
    }
}

/// Turn on the spot from the last pose to `to`, and wait there.
pub(super) fn look(to: &Pose, pace: Pace, wait: f64, out: &mut Vec<Sample>) {
    let Some(last) = out.last().copied() else {
        out.push(Sample { time: 0.0, pose: *to });
        return;
    };
    let (turn, tilt) = (wrap(to.azimuth - last.pose.azimuth), to.elevation - last.pose.elevation);
    // An eased turn is half as fast again in its middle.
    let long = (turn.abs().max(tilt.abs()) * 1.5 / pace.turn).max(0.05);
    let n = ((long / 0.1).ceil() as usize).max(2);
    for i in 1..=n {
        let (s, t) = (smooth(i as f64 / n as f64), i as f64 / n as f64);
        let p = Pose { azimuth: last.pose.azimuth + turn * s, elevation: last.pose.elevation + tilt * s, eye: last.pose.eye, ..*to };
        out.push(Sample { time: last.time + long * t, pose: p });
    }
    if wait > 0.0 {
        out.push(Sample { time: last.time + long + wait, pose: Pose { eye: last.pose.eye, ..*to } });
    }
}

/// Stops between two poses that go round what is in the way, both of them included; `None` when
/// there is no way.
pub fn route(scene: &Scene, solids: &Solids, from: Pose, to: Pose, speed: Option<f64>) -> Option<(Leg, Vec<bidcad_doc::TourStop3d>)> {
    let g = Ground::new(scene, solids);
    let (leg, line) = g.between(from.eye, to.eye)?;
    let mut list = Vec::new();
    travel(&line, &from, &to, Pace { speed: speed.unwrap_or(WALK), turn: TURN }, leg, &mut list);
    Some((leg, super::ready::stops(&list, solids)))
}
