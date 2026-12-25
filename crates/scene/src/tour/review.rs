//! What is wrong with the shots of a tour as pictures: a camera that looks at a bare wall or at nothing,
//! that has something right before it, that goes or turns too fast to see anything. What it goes through is
//! found by [`super::crossings`].

use bidcad_doc::{Category3d, Handle};
use bidcad_geom::Vec3;

use super::seen::Worth;
use super::shots::CLEAR;
use super::{Motion, Pose, Room, Solids};

/// Seconds between two looks, and most looks at one tour.
const EVERY: f64 = 0.25;
const MOST: f64 = 1600.0;
/// Rays of a look, across and up; the height of its picture over its width.
const RAYS: (usize, usize) = (9, 5);
const TALL: f64 = 9.0 / 16.0;
/// How long something has to be so to be told, seconds; in a shorter shot, half of it.
const LASTS: f64 = 1.0;
/// How long an empty picture outside may last, seconds.
const EMPTY_FOR: f64 = 1.5;
/// Fastest the eye may go under a roof and in the open, metres in a second, and turn, radians in a second.
pub(super) const FAST: (f64, f64) = (3.5, 12.0);
pub(super) const TURNS: f64 = 1.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FaultKind {
    /// Most of the picture is a bare wall or a door.
    FacesWall,
    /// Something is right before the lens.
    TooClose,
    /// Only sky.
    Nothing,
    /// Outside: grass, the wall of the plot and sky, for a while.
    Empty,
    /// The eye goes too fast.
    TooFast,
    /// The camera turns too fast.
    TurnsFast,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    pub kind: FaultKind,
    /// Of the tour's [`Motion::shots`].
    pub shot: usize,
    /// When it is worst, seconds.
    pub time: f64,
    /// A share of the picture, metres a second, radians a second, or how many seconds it lasts.
    pub amount: f64,
    /// What is in the way.
    pub handle: Option<Handle>,
}

/// A look at one moment: how much there is of each fault, and of what.
struct Look {
    time: f64,
    bare: f64,
    close: f64,
    sky: f64,
    wall: Option<Handle>,
    near: Option<Handle>,
}

fn look(solids: &Solids, q: &Pose, time: f64) -> Look {
    let (f, r) = (q.forward(), q.right());
    let up = r.cross(f);
    let wide = (q.fov / 2.0).tan();
    let one = 1.0 / (RAYS.0 * RAYS.1) as f64;
    let mut out = Look { time, bare: 0.0, close: 0.0, sky: 0.0, wall: None, near: None };
    for i in 0..RAYS.0 {
        for j in 0..RAYS.1 {
            let x = (2.0 * (i as f64 + 0.5) / RAYS.0 as f64 - 1.0) * wide;
            let y = (2.0 * (j as f64 + 0.5) / RAYS.1 as f64 - 1.0) * wide * TALL;
            let dir = (f + r * x + up * y).normalized();
            let Some((d, _, h, c)) = solids.sight(q.eye, dir, 400.0) else {
                // The ground is something to see.
                if !(dir.z < -0.01 && solids.ground().is_some_and(|z| q.eye.z > z)) {
                    out.sky += one;
                }
                continue;
            };
            if d < CLEAR {
                out.close += one;
                out.near = Some(h);
            }
            if matches!(c, Category3d::Wall | Category3d::Door | Category3d::Structure) && d < 4.0 {
                out.bare += one;
                out.wall = Some(h);
            }
        }
    }
    out
}

/// The faults of every shot, in their order: each kind once a shot, where it is worst.
pub fn review(m: &Motion, solids: &Solids, rooms: &[Room]) -> Vec<Fault> {
    let worth = Worth::new(solids, rooms);
    let empty = worth.empty(m);
    let every = EVERY.max(m.duration() / MOST);
    let mut out = Vec::new();
    for (shot, s) in m.shots().iter().enumerate() {
        // At its end the next one may already show.
        let (from, to) = (s.from, (s.to - 1e-3).max(s.from));
        let count = ((to - from) / every).ceil().clamp(1.0, MOST) as usize;
        let times = (0..=count).map(|i| from + (to - from) * i as f64 / count as f64);
        let looks: Vec<Look> = times.map(|t| look(solids, &m.at(t), t)).collect();
        let long = LASTS.min((to - from) * 0.5);
        let mut lasting = |kind: FaultKind, most: f64, of: &dyn Fn(&Look) -> (f64, Option<Handle>)| {
            let mut best: Option<Fault> = None;
            for run in looks.chunk_by(|a, b| (of(a).0 > most) == (of(b).0 > most)) {
                let (Some(a), Some(b)) = (run.first(), run.last()) else { continue };
                if of(a).0 <= most || b.time - a.time + 1e-9 < long {
                    continue;
                }
                for l in run {
                    let (amount, handle) = of(l);
                    if best.is_none_or(|w| amount > w.amount) {
                        best = Some(Fault { kind, shot, time: l.time, amount, handle });
                    }
                }
            }
            out.extend(best);
        };
        lasting(FaultKind::FacesWall, 0.8, &|l| (l.bare, l.wall));
        lasting(FaultKind::TooClose, 0.15, &|l| (l.close, l.near));
        lasting(FaultKind::Nothing, 0.85, &|l| (l.sky, None));
        let blank = out.last().is_some_and(|f| f.shot == shot && f.kind == FaultKind::Nothing);
        let spans = empty.iter().map(|(a, b)| (a.max(from), b.min(to))).filter(|(a, b)| b - a >= EMPTY_FOR && !blank);
        if let Some((a, b)) = spans.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))) {
            out.push(Fault { kind: FaultKind::Empty, shot, time: a, amount: b - a, handle: None });
        }
        let mut worst = [(1.0, from); 2];
        for l in &looks {
            let q = m.at(l.time);
            let roofed = solids.free(q.eye, Vec3::Z, 12.0) < 12.0;
            let most = if roofed { FAST.0 } else { FAST.1 };
            let then = (l.time + 0.1).min(to);
            // At the end of a shot the two moments may be the same but for the last bit.
            let angle = if then - l.time > 1e-3 { q.forward().dot(m.at(then).forward()).clamp(-1.0, 1.0).acos() / (then - l.time) } else { 0.0 };
            for (w, over) in worst.iter_mut().zip([m.speed(l.time) / most, angle / TURNS]) {
                if over > w.0 {
                    *w = (over, l.time);
                }
            }
        }
        for (kind, (over, time)) in [FaultKind::TooFast, FaultKind::TurnsFast].into_iter().zip(worst) {
            if over > 1.0 {
                let amount = if kind == FaultKind::TooFast { m.speed(time) } else { over * TURNS };
                out.push(Fault { kind, shot, time, amount, handle: None });
            }
        }
    }
    out
}
