//! Walking through a model by hand: where one can stand, what stops a step, ways round furniture
//! and through doors.
//!
//! [`Survey`] looks at a scene bit by bit and gives [`Floors`]; nothing here changes a drawing.

mod leaf;

use std::sync::Arc;

use bidcad_doc::{Drawing, OpeningKind};
use bidcad_geom::{Vec2, Vec3};

use crate::Scene;
use crate::tour::nav::{self, Nav};
use crate::tour::{Door, Room, Solids};

pub use crate::tour::nav::worth;
pub use leaf::OPEN;

/// Rooms and streets are looked at up to this far around somebody in a large model, metres.
const AROUND: f64 = 32.0;
/// The same for a first look, which is there soon.
const FIRST: f64 = 11.0;
/// In a small model, whose rooms are full of furniture, and where the rest is known soon after.
const FIRST_INSIDE: f64 = 6.0;
/// In a large model nothing farther below or above the feet is looked at, metres.
const HEIGHTS: (f64, f64) = (6.0, 9.0);
/// Going up or down this near to the end of that, it is time to look again, metres.
const STOREY: f64 = 3.0;
/// Models up to this size are looked at as a whole, metres.
const WHOLE: f64 = 90.0;
/// Closer than this to the end of what was looked at, it is time to look again, metres.
const EDGE: f64 = 12.0;
/// How far from walls and edges is only told up to here, metres.
const FREE: f64 = 1.2;
/// A place up to this much higher or lower still is the one that was asked for, metres.
const STEP: f64 = 0.6;

/// A place just inside a door that leads outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayIn {
    /// On the floor.
    pub at: Vec3,
    /// Away from the door, clockwise from +Y.
    pub azimuth: f64,
    /// Its number among the doors.
    pub door: usize,
}

/// Where people come into a building, the main door first.
pub fn ways_in(doors: &[Door], rooms: &[Room]) -> Vec<WayIn> {
    let mut out: Vec<(f64, WayIn)> = Vec::new();
    for (door, d) in doors.iter().enumerate() {
        let across = d.along.perp();
        let side = |s: f64| {
            let p = d.at.xy() + across * (s * (d.thickness / 2.0 + 0.5));
            rooms.iter().find(|r| (r.z - d.at.z).abs() < 0.6 && r.holds(p))
        };
        let (inside, room) = match (side(1.0), side(-1.0)) {
            (Some(r), None) => (across, r),
            (None, Some(r)) => (-across, r),
            _ => continue,
        };
        let kind = match d.kind {
            OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::PivotDoor | OpeningKind::SwingDoor => 0.0,
            OpeningKind::Hole => 40.0,
            OpeningKind::SlidingDoor | OpeningKind::WallSlidingDoor => 60.0,
            OpeningKind::GlassSlider | OpeningKind::FoldingDoor => 80.0,
            _ => 200.0,
        };
        let name = room.name.to_lowercase();
        let hall = ["hall", "entr", "foyer", "lobby", "vestib", "recib", "porch"].iter().any(|w| name.contains(w));
        let living = ["living", "sala", "salon"].iter().any(|w| name.contains(w));
        let score = kind - if hall { 30.0 } else { 0.0 } - if living { 20.0 } else { 0.0 } - room.area.min(40.0) * 0.4;
        let at = (d.at.xy() + inside * (d.thickness / 2.0 + 0.7)).to3(room.z);
        out.push((score, WayIn { at, azimuth: inside.x.atan2(inside.y), door }));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|w| w.1).collect()
}

/// Finds out where one can walk, in steps of a millisecond or so.
pub struct Survey {
    scene: Arc<Scene>,
    inner: nav::Survey<'static>,
    seen: Seen,
    /// It is a first look at a model that is looked at as a whole then.
    part: bool,
}

/// The box that was looked at; endless where the model ends before it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    lo: Vec3,
    hi: Vec3,
}

impl Seen {
    fn all() -> Seen {
        let far = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        Seen { lo: far * -1.0, hi: far }
    }
}

impl Survey {
    /// Around `at` (feet) in a large model, everywhere in others; at `first` only the nearest part.
    /// `None` when there is nothing to stand on.
    pub fn new(d: &Drawing, scene: Arc<Scene>, at: Vec3, first: bool) -> Option<Survey> {
        let (lo, hi) = scene.bounds?;
        let size = (hi - lo).xy();
        let small = size.x.max(size.y) <= WHOLE;
        // Even a small house has a lot of ground around it: nobody waits for all of that.
        let (whole, part) = (small && !first, small && first);
        let reach = match (first, small) {
            (true, true) => FIRST_INSIDE,
            (true, false) => FIRST,
            _ => AROUND,
        };
        let r = Vec2::new(reach, reach);
        let (low, high) = (at.z - HEIGHTS.0, at.z + HEIGHTS.1);
        let mut seen = Seen::all();
        if !whole {
            let cut = |inside: bool, v: f64, end: f64| if inside || part { v } else { end };
            seen.lo.x = cut(at.x - reach > lo.x, at.x - reach, seen.lo.x);
            seen.lo.y = cut(at.y - reach > lo.y, at.y - reach, seen.lo.y);
            seen.lo.z = cut(low > lo.z, low, seen.lo.z);
            seen.hi.x = cut(at.x + reach < hi.x, at.x + reach, seen.hi.x);
            seen.hi.y = cut(at.y + reach < hi.y, at.y + reach, seen.hi.y);
            seen.hi.z = cut(high < hi.z, high, seen.hi.z);
        }
        let solids = Solids::outline(d, &scene);
        let open = leaf::passable(&solids.doors);
        let solid: nav::Solid<'static> = Box::new(move |n, m| leaf::without(n, m, &open));
        let inner = nav::Survey::new(&scene, &solids, if whole { None } else { Some((at.xy() - r, at.xy() + r)) }, solid)?.enough(FREE);
        let inner = if whole { inner } else { inner.between(low, high) };
        Some(Survey { scene, inner, seen, part })
    }

    /// A bit more; true once all is done.
    pub fn step(&mut self) -> bool {
        self.inner.step(&self.scene)
    }

    /// `None` when there is nothing to stand on, or it is not done.
    pub fn finish(self) -> Option<Floors> {
        Some(Floors { nav: self.inner.finish()?, seen: self.seen, part: self.part })
    }
}

/// Where one can stand and walk. Points are on the floor, in metres.
#[derive(Clone, Debug)]
pub struct Floors {
    nav: Nav,
    seen: Seen,
    part: bool,
}

impl Floors {
    /// The floor under `at`, at most `down` metres below it or a step above.
    pub fn under(&self, at: Vec3, down: f64) -> Option<Vec3> {
        let i = self.nav.under(at, 0.3, down)?;
        self.nav.point(i).map(|p| at.xy().to3(p.z))
    }

    /// Metres from there to what is in the way.
    pub fn room(&self, at: Vec3) -> f64 {
        self.nav.room(at.xy(), at.z).0
    }

    /// Where somebody at `from` is after a step: beside walls and furniture, up and down stairs,
    /// never over an edge.
    pub fn slide(&self, from: Vec3, step: Vec2) -> Vec3 {
        self.nav.slide(from, step)
    }

    /// `at` itself when it is a good place to stand, or the nearest one; where somebody at `from` can
    /// walk to if it is given. [`Self::way`] leads exactly there.
    pub fn near(&self, at: Vec3, reach: f64, from: Option<Vec3>) -> Option<Vec3> {
        let part = match from {
            Some(f) => Some(self.nav.part(self.foot(f)?)),
            None => None,
        };
        self.stop(at, reach, part).map(|s| s.1)
    }

    /// The nearest good place to stand of the floor at that height: the top of a wall or of a ceiling a
    /// bit lower is none.
    pub fn near_level(&self, at: Vec3, reach: f64) -> Option<Vec3> {
        self.nav.point(self.nav.close_to(at, reach, 0.2, None)?)
    }

    fn stop(&self, at: Vec3, reach: f64, part: Option<u32>) -> Option<(u32, Vec3)> {
        self.nav.exact(at, STEP, part).or_else(|| {
            let i = self.nav.close_to(at, reach, STEP, part)?;
            Some((i, self.nav.point(i)?))
        })
    }

    fn foot(&self, at: Vec3) -> Option<u32> {
        self.nav.under(at, 0.3, 0.3).filter(|i| self.nav.part(*i) != 0).or_else(|| self.nav.close_to(at, 0.6, STEP, None))
    }

    /// The way from one place to another, a point every tenth of a metre.
    pub fn way(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let a = self.foot(from)?;
        let (b, end) = self.stop(to, 0.3, Some(self.nav.part(a)))?;
        let column = self.nav.point(b)?;
        let mut way = self.nav.find(a, |_, p| p == column, |p| (p - column).xy().len())?;
        // The last step is to the place itself and not to the middle of its column.
        if way.len() > 1 {
            way.pop();
        }
        way.push(end);
        Some(self.from(from, &way))
    }

    /// The way to the first place at a height `done` says yes to inside a box of the plan: the other
    /// end of a stair.
    pub fn climb(&self, from: Vec3, (lo, hi): (Vec2, Vec2), done: impl Fn(f64) -> bool) -> Option<Vec<Vec3>> {
        let gap = |v: f64, a: f64, b: f64| (a - v).max(v - b).max(0.0);
        let away = |p: Vec3| gap(p.x, lo.x, hi.x).hypot(gap(p.y, lo.y, hi.y));
        let way = self.nav.find(self.foot(from)?, |k, p| away(p) <= 0.0 && done(p.z) && k.roomy(), away)?;
        Some(self.from(from, &way))
    }

    /// The way begins where somebody stands, not in the middle of a column.
    fn from(&self, from: Vec3, way: &[Vec3]) -> Vec<Vec3> {
        let mut way = way.to_vec();
        if let Some(p) = way.first_mut()
            && (*p - from).len() < 0.3
        {
            *p = from;
        }
        self.nav.eased(&way)
    }

    /// Whether this was only a first look at a model that is looked at as a whole then.
    pub fn is_part(&self) -> bool {
        self.part
    }

    /// Whether what is around `at` was looked at: if not, a way there may end too soon.
    pub fn knows(&self, at: Vec3) -> bool {
        let (a, b) = (at - self.seen.lo, self.seen.hi - at);
        [a.x, a.y, b.x, b.y].iter().all(|d| *d > 1.0) && a.z.min(b.z) > 0.0
    }

    /// Whether somebody there will soon come to the end of what was looked at.
    pub fn ends_near(&self, at: Vec3) -> bool {
        let (a, b) = (at - self.seen.lo, self.seen.hi - at);
        [a.x, a.y, b.x, b.y].iter().any(|d| *d < EDGE) || a.z.min(b.z) < STOREY
    }
}

/// The doors of a drawing, in metres.
pub fn doors(d: &Drawing) -> Vec<Door> {
    crate::tour::solid::doors(d)
}
