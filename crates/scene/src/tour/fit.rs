//! A journey known at many moments becomes a few stops a person can edit.

use bidcad_doc::{MAX_TOUR_STOPS, TourStop3d};
use bidcad_geom::Vec3;

use super::{Motion, Pose, lens_of, wrap};

/// Most moments of a recording that are looked at.
pub const MAX_SAMPLES: usize = 200_000;
/// How far the camera of the stops may be from the journey: metres, radians.
#[derive(Clone, Copy, Debug)]
pub struct Close {
    pub off: f64,
    pub turned: f64,
}

impl Close {
    /// For what a person did: it looks the same.
    pub const RECORDED: Close = Close { off: 0.15, turned: 0.12 };
    /// For ways that were only thought out: few stops matter more.
    pub const MADE: Close = Close { off: 0.4, turned: 0.45 };
}

/// A stop where the camera is, exactly (metres).
pub fn stop_at(p: &Pose) -> TourStop3d {
    TourStop3d {
        position: p.eye,
        target: p.target(),
        lens: round(lens_of(p.fov), 1e-3),
        roll: round(p.roll.to_degrees(), 1e-4),
        focus: p.focus,
        blur: round(p.blur, 1e-3),
        ..TourStop3d::default()
    }
}

/// Closer than this two poses are the same one.
const STILL: (f64, f64) = (0.015, 0.006);

/// Stops are not closer than this, seconds: shorter stretches than [`super::SHORTEST`] would be made
/// longer, and everything after them would come late.
const BETWEEN: f64 = 0.12;

/// The camera at a moment, seconds from any beginning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub time: f64,
    pub pose: Pose,
}

fn apart(a: &Pose, b: &Pose) -> (f64, f64) {
    let turn = wrap(a.azimuth - b.azimuth).abs() * a.elevation.cos().abs().max(0.05);
    ((a.eye - b.eye).len(), turn.max((a.elevation - b.elevation).abs()).max((a.fov - b.fov).abs()))
}

fn round(v: f64, to: f64) -> f64 {
    (v / to).round() * to
}

fn stop(s: &Sample, seconds: f64) -> TourStop3d {
    let tidy = |v: Vec3| Vec3::new(round(v.x, 1e-3), round(v.y, 1e-3), round(v.z, 1e-3));
    let p = Pose { distance: s.pose.distance.clamp(0.5, 1e6), ..s.pose };
    TourStop3d {
        position: tidy(p.eye),
        target: tidy(p.target()),
        lens: round(lens_of(p.fov), 0.1),
        seconds: seconds.max(super::SHORTEST),
        roll: round(p.roll.to_degrees(), 0.01),
        focus: round(p.focus, 1e-3),
        blur: round(p.blur, 0.01),
        ..TourStop3d::default()
    }
}

fn stops_at(list: &[Sample], chosen: &[usize]) -> Vec<TourStop3d> {
    let get = |i: &usize| list.get(*i).copied().unwrap_or_default();
    // Moments are rounded, not the time between them: that would add up.
    let begin = list.first().map_or(0.0, |s| s.time);
    let at = |i: &usize| ((get(i).time - begin) * 100.0).round();
    chosen.iter().enumerate().map(|(n, i)| stop(&get(i), chosen.get(n + 1).map_or(1.0, |j| (at(j) - at(i)) / 100.0))).collect()
}

/// The fewest stops whose camera stays close to the journey. `wrong` tells which stretches of a
/// motion cannot be used (they go through a wall); these get more stops.
pub fn simplify(list: &[Sample], close: Close, most: usize, wrong: &dyn Fn(&Motion) -> Vec<usize>) -> Vec<TourStop3d> {
    let mut list: Vec<Sample> = list
        .iter()
        .take(MAX_SAMPLES)
        .filter(|s| {
            s.time.is_finite() && s.pose.eye.is_finite() && s.pose.azimuth.is_finite() && s.pose.elevation.is_finite() && s.pose.fov.is_finite()
        })
        .copied()
        .collect();
    let mut last = f64::NEG_INFINITY;
    // Times go up; moments that do not are left out.
    list.retain(|s| {
        let good = s.time - last >= 1e-3;
        if good {
            last = s.time;
        }
        good
    });
    let most = most.clamp(2, MAX_TOUR_STOPS);
    let Some(end) = list.len().checked_sub(1).filter(|n| *n > 0) else { return stops_at(&list, &(0..list.len()).collect::<Vec<_>>()) };
    let begin = list.first().map_or(0.0, |s| s.time);
    let mut chosen = vec![0, end];
    for _ in 0..24 {
        let stops = stops_at(&list, &chosen);
        let Some(m) = Motion::new(&stops, false) else { break };
        let mut more = Vec::new();
        for pair in chosen.windows(2) {
            let [a, b] = pair else { continue };
            let time = |i: usize| list.get(i).map_or(0.0, |s| s.time);
            let (from, to) = (time(*a) + BETWEEN, time(*b) - BETWEEN);
            let worst = (*a + 1..*b)
                .filter_map(|i| list.get(i).map(|s| (i, s)))
                .filter(|(_, s)| (from..=to).contains(&s.time))
                .map(|(i, s)| {
                    let (off, turned) = apart(&m.at(s.time - begin), &s.pose);
                    (i, off / close.off + turned / close.turned)
                })
                .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
            if worst.1 > 1.0 {
                more.push(worst);
            }
        }
        if more.is_empty() {
            for i in wrong(&m) {
                if let (Some(a), Some(b)) = (chosen.get(i), chosen.get(i + 1))
                    && let half = (a + b) / 2
                    && let Some([s, m, e]) = list.get(*a).zip(list.get(half)).zip(list.get(*b)).map(|((s, m), e)| [s, m, e].map(|v| v.time))
                    && m - s >= BETWEEN
                    && e - m >= BETWEEN
                {
                    more.push((half, 0.0));
                }
            }
        }
        if more.is_empty() || chosen.len() >= most {
            break;
        }
        more.sort_by(|a, b| b.1.total_cmp(&a.1));
        more.truncate(most - chosen.len());
        chosen.extend(more.iter().map(|m| m.0));
        chosen.sort_unstable();
        chosen.dedup();
    }
    rest(stops_at(&list, &chosen))
}

/// Shorter rests than this are none, seconds.
const BLINK: f64 = 0.2;

/// Standing still between two equal stops becomes a pause at one.
fn rest(stops: Vec<TourStop3d>) -> Vec<TourStop3d> {
    let same = |a: &TourStop3d, b: &TourStop3d| {
        let turn = (a.target - a.position).normalized().dot((b.target - b.position).normalized()).clamp(-1.0, 1.0).acos();
        (a.position - b.position).len() < STILL.0 && turn < STILL.1 && (a.lens - b.lens).abs() < 0.2
    };
    let mut out: Vec<TourStop3d> = Vec::with_capacity(stops.len());
    for s in stops {
        match out.last_mut() {
            Some(l) if same(l, &s) => {
                l.pause += l.seconds;
                l.seconds = s.seconds;
            }
            _ => out.push(s),
        }
    }
    // Nobody sees such a short one: it goes into the way that follows.
    let last = out.len().saturating_sub(1);
    for s in out.iter_mut().take(last).filter(|s| s.pause < BLINK) {
        s.seconds += std::mem::take(&mut s.pause);
    }
    out
}

/// Bring a whole tour to `seconds`.
pub fn stretch_to(stops: &mut [TourStop3d], closed: bool, seconds: f64) {
    // The stretch before a cut takes no time.
    let moves = |i: usize| stops.get(i + 1).or(stops.first().filter(|_| closed)).is_some_and(|n| !n.cut);
    let all: f64 = stops.iter().enumerate().map(|(i, s)| s.pause + if moves(i) { s.seconds } else { 0.0 }).sum();
    if all > 0.0 {
        let k = seconds / all;
        for s in stops {
            s.seconds = (s.seconds * k).clamp(super::SHORTEST, super::LONGEST);
            s.pause = (s.pause * k).min(super::LONGEST);
        }
    }
}
