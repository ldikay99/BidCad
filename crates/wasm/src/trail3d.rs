//! The views somebody has been at, to go back to and forward again, and how the hand moves them.

use bidcad_protocol::{ErrorCode, ErrorInfo, Go3dTo, Movement3d, Trail3d};
use bidcad_render_gpu::view3d::Pose3d;

use crate::view3d::Host3d;

/// Moves this close to each other are one, ms.
const PAUSE_MS: f64 = 600.0;
const MOST: usize = 60;

#[derive(Clone, Debug, Default)]
pub(crate) struct Trail {
    list: Vec<Pose3d>,
    at: usize,
    /// The view in the last frame, and when it last changed.
    last: Option<(Pose3d, f64)>,
    /// The size of the canvas then: a view that is fitted to another one was not moved by anybody.
    size: (f64, f64),
}

/// Whether two views look different.
fn differ(a: &Pose3d, b: &Pose3d) -> bool {
    let turned = |x: f64, y: f64| {
        let d = (x - y).rem_euclid(std::f64::consts::TAU);
        d.min(std::f64::consts::TAU - d) > 0.02
    };
    let size = a.distance.min(b.distance).max(1e-3);
    (a.target - b.target).len() > size * 0.02
        || (a.distance - b.distance).abs() > size * 0.02
        || turned(a.azimuth, b.azimuth)
        || turned(a.elevation, b.elevation)
        || a.parallel != b.parallel
}

impl Trail {
    fn keep(&mut self, p: Pose3d) {
        if self.list.get(self.at).is_some_and(|q| !differ(&p, q)) {
            return;
        }
        self.list.truncate(self.at + 1);
        self.list.push(p);
        if self.list.len() > MOST {
            self.list.remove(0);
        }
        self.at = self.list.len() - 1;
    }

    /// The view as a frame shows it: where it rested before a new move is kept.
    pub fn follow(&mut self, p: Pose3d, size: (f64, f64), now: f64) {
        if self.size != size {
            self.size = size;
            self.last = None;
        }
        match self.last {
            Some((q, _)) if q == p => {}
            Some((q, when)) => {
                if now - when > PAUSE_MS {
                    self.keep(q);
                }
                self.last = Some((p, now));
            }
            None => self.last = Some((p, now)),
        }
    }

    /// Somebody walks: the next view is a new beginning.
    pub fn pause(&mut self) {
        self.last = None;
    }

    pub fn ways(&self, p: &Pose3d) -> Trail3d {
        let away = self.list.get(self.at).is_some_and(|q| differ(p, q));
        Trail3d { back: away || self.at > 0, forward: !away && self.at + 1 < self.list.len() }
    }

    fn turn(&mut self, p: Pose3d, back: bool) -> Option<Pose3d> {
        let ways = self.ways(&p);
        if !(if back { ways.back } else { ways.forward }) {
            return None;
        }
        self.keep(p);
        self.at = if back { self.at.checked_sub(1)? } else { self.at + 1 };
        // The way there is not a view of its own, however long ago the last frame was.
        self.last = Some((p, f64::INFINITY));
        self.list.get(self.at).copied()
    }
}

impl Host3d {
    /// `view3d.movement`.
    pub fn set_movement(&mut self, m: Movement3d) -> Result<(), ErrorInfo> {
        if ![m.turn, m.slide, m.zoom, m.look].iter().all(|v| (0.1..=5.0).contains(v)) {
            return Err(ErrorInfo::new(ErrorCode::BadParams, "Speeds of moving must be from 0.1 to 5; 1 is the usual one."));
        }
        self.movement = m;
        Ok(())
    }

    /// `view3d.go`.
    pub fn go_along(&mut self, to: Go3dTo) {
        if self.walking {
            self.walk_back();
        }
        let pose = match to {
            Go3dTo::Home => {
                let first = bidcad_engine::cmd::View3dState::default();
                self.view.bounds().map(|(lo, hi)| {
                    let mut c = self.view.camera().clone();
                    c.set_parallel(first.parallel);
                    c.set_fov(first.fov);
                    c.fitted(lo, hi, crate::view3d::MARGIN, first.azimuth, first.elevation)
                })
            }
            Go3dTo::Back | Go3dTo::Forward => self.trail.turn(self.view.camera().goal(), to == Go3dTo::Back),
        };
        if let Some(p) = pose {
            self.go(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (800.0, 600.0);

    #[test]
    fn view3d_trail_goes_back_and_forward() {
        let p = |a: f64| Pose3d { azimuth: a, ..Pose3d::default() };
        let mut t = Trail::default();
        assert_eq!(t.ways(&p(0.0)), Trail3d::default());
        t.follow(p(0.0), SIZE, 0.0);
        // One long gesture.
        for i in 1..=10 {
            t.follow(p(f64::from(i) * 0.05), SIZE, 1000.0 + f64::from(i) * 16.0);
        }
        assert_eq!(t.ways(&p(0.5)), Trail3d { back: true, forward: false });
        t.follow(p(1.0), SIZE, 5000.0);
        assert_eq!(t.turn(p(1.0), true), Some(p(0.5)));
        // On its way there nothing is kept.
        t.follow(p(0.7), SIZE, 5200.0);
        t.follow(p(0.5), SIZE, 5250.0);
        assert_eq!(t.ways(&p(0.5)), Trail3d { back: true, forward: true });
        assert_eq!(t.turn(p(0.5), true), Some(p(0.0)));
        assert_eq!(t.turn(p(0.0), true), None);
        assert_eq!(t.turn(p(0.0), false), Some(p(0.5)));
        // Somewhere else: what was ahead is gone.
        t.follow(p(0.5), SIZE, 6010.0);
        t.follow(p(2.0), SIZE, 9000.0);
        t.follow(p(3.0), SIZE, 12000.0);
        assert_eq!(t.turn(p(3.0), false), None);
        assert_eq!(t.turn(p(3.0), true), Some(p(2.0)));
        // Fitted to a canvas of another size: nothing to go back from.
        let mut t = Trail::default();
        t.follow(p(0.0), SIZE, 0.0);
        t.follow(p(0.4), (400.0, 600.0), 5000.0);
        t.follow(p(0.5), (400.0, 600.0), 5016.0);
        assert_eq!(t.ways(&p(0.5)), Trail3d::default());
    }
}
