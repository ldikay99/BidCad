//! The time a walk through the rooms needs so that its camera neither goes nor turns too fast to see anything.

use bidcad_doc::TourStop3d;

use super::review::{FAST, TURNS};
use super::{Motion, stretch_to};

/// Not on the very edge of what is too fast.
const EDGE: f64 = 0.95;
/// A walk in a hurry takes this part of its usual time.
const HASTE: f64 = 0.7;

/// How many times too fast the camera is on a stretch, at its worst.
fn over(m: &Motion, i: usize) -> f64 {
    let Some((from, to)) = m.stretch(i) else { return 0.0 };
    let n = ((to - from) / 0.05).ceil().clamp(4.0, 4000.0);
    let each = ((to - from) / n).max(1e-9);
    (0..n as usize)
        .map(|j| {
            let t = from + j as f64 * each;
            let turn = m.at(t).forward().dot(m.at(t + each).forward()).clamp(-1.0, 1.0).acos() / each;
            (turn / TURNS).max(m.speed(t) / FAST.0) / EDGE
        })
        .fold(0.0, f64::max)
}

/// More time for the stretches that are too fast, and only for them.
fn slowed(stops: &mut [TourStop3d]) {
    for _ in 0..12 {
        let Some(m) = Motion::new(stops, false) else { return };
        let mut fine = true;
        for (i, s) in stops.iter_mut().enumerate().take(m.stretches()) {
            let k = over(&m, i);
            if k > 1.0 {
                fine = false;
                s.seconds = (s.seconds * k.min(4.0) * 1.01).min(super::LONGEST);
            }
        }
        if fine {
            return;
        }
    }
}

fn long(stops: &[TourStop3d]) -> f64 {
    Motion::new(stops, false).map_or(0.0, |m| m.duration())
}

/// The same tour in the two paces it can have.
#[derive(Clone, Debug, Default)]
pub(super) struct Paces {
    /// As it was made; in no hurry, but for the pace that was asked for.
    pub usual: Vec<TourStop3d>,
    /// As fast as one can still see everything, and how many seconds that takes.
    quick: Vec<TourStop3d>,
    pub least: f64,
}

impl Paces {
    /// `free`: it goes as fast as it was asked to when there is time for it.
    pub fn new(made: Vec<TourStop3d>, free: bool) -> Paces {
        let mut calm = made.clone();
        slowed(&mut calm);
        let mut quick = calm.clone();
        stretch_to(&mut quick, false, long(&calm) * HASTE);
        slowed(&mut quick);
        // Slower stretches beside faster ones may need more than all of them slow.
        if long(&quick) > long(&calm) {
            quick.clone_from(&calm);
        }
        Paces { least: long(&quick), quick, usual: if free { made } else { calm } }
    }

    /// The tour in so many seconds, or in as few as it needs; `None`: at its usual pace.
    pub fn within(&self, seconds: Option<f64>) -> Vec<TourStop3d> {
        let Some(seconds) = seconds else { return self.usual.clone() };
        let mut calm = self.usual.clone();
        slowed(&mut calm);
        let mut out = if seconds >= long(&calm) { calm } else { self.quick.clone() };
        stretch_to(&mut out, false, seconds.max(self.least));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bidcad_geom::Vec3;

    fn stop(x: f64, look: (f64, f64), seconds: f64) -> TourStop3d {
        let position = Vec3::new(x, 0.0, 1.6);
        TourStop3d { position, target: position + Vec3::new(look.0, look.1, 0.0), seconds, ..TourStop3d::default() }
    }

    fn worst(s: &[TourStop3d]) -> f64 {
        let m = Motion::new(s, false).unwrap();
        (0..m.stretches()).map(|i| over(&m, i)).fold(0.0, f64::max)
    }

    #[test]
    fn a_spin_in_one_place_gets_more_time_and_the_rest_keeps_its_own() {
        let made = vec![stop(0.0, (1.0, 0.0), 10.0), stop(9.0, (1.0, 0.0), 0.8), stop(9.1, (-1.0, 0.2), 10.0), stop(0.0, (-1.0, 0.0), 1.0)];
        assert!(worst(&made) > 3.0);
        let p = Paces::new(made.clone(), false);
        let calm = p.within(None);
        assert!(worst(&calm) <= 1.0 && calm[0].seconds < 11.0 && calm[2].seconds < 11.0, "{calm:?}");
        assert!(long(&calm) < 28.0, "{}", long(&calm));
        // In a hurry it walks faster, and turns as fast as one can still see.
        assert!(p.least < long(&calm) * 0.95 && p.least > 14.0, "{}", p.least);
        for (asked, takes) in [(1.0, p.least), (p.least + 1.0, p.least + 1.0), (60.0, 60.0)] {
            let s = p.within(Some(asked));
            assert!((long(&s) - takes).abs() < 1e-6 && worst(&s) <= 1.0 + 1e-6, "{asked}: {} {}", long(&s), worst(&s));
        }
        // The pace that was asked for stays.
        assert_eq!(Paces::new(made.clone(), true).within(None), made);
        assert!(Paces::new(Vec::new(), false).within(Some(5.0)).is_empty());
    }
}
