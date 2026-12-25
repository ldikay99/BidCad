//! Ready-made shots: slow moves of a few seconds whose pictures are worth looking at.
//!
//! A shot is about something: an object, the things of a room, the building. From every place where a
//! camera can stand its picture is measured with rays ([`Picture`]): what it shows, how much of it is
//! bare wall, what stands in the way, how deep it is. The best places get a move, and a move is as
//! good as the worst of its moments. Nothing here is chance: the same drawing gives the same shots.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};

use bidcad_doc::{Category3d, Handle, TourStop3d};
use bidcad_geom::{Vec2, Vec3, work};

use super::fit::stop_at;
use super::route::Ground;
use super::solid::{closet, crossing};
use super::{Motion, Pose, Room, Solids, fov_of, heading, wrap};
use crate::Scene;

/// Nothing in a picture is closer to the lens than this, metres.
pub const CLEAR: f64 = 0.4;
/// What the shots of the whole building are called.
pub const OUTSIDE: &str = "Outside";
/// Height over width of a picture.
const TALL: f64 = 9.0 / 16.0;
/// Rays of a picture: to compare places, and to judge a move.
const COARSE: (usize, usize) = (14, 8);
const FINE: (usize, usize) = (20, 11);
/// Farther counts no more, metres.
const FAR: f64 = 400.0;
/// Places looked from in a room, and the best ones that get a move.
const MOST_PLACES: usize = 44;
const MOVED: usize = 12;
/// Moves that are looked at with more rays, and places on each side of a thing that are tried with all lenses.
const CLOSELY: usize = 4;
const FROM_A_SIDE: usize = 5;
/// No other lens makes a place so much better.
const LENS_GAINS: f64 = 0.8;
/// How much better a move can be than the place it is made from.
const MOVE_GAINS: f64 = 0.25;
/// Less of a building than this in a picture breaks a rule.
const SEEN: f64 = 0.4;
/// Rooms a film looks into.
const MOST_ROOMS: usize = 24;
/// A film has so many shots at least, if there is something to see, and its shots are at least so good.
const ENOUGH: usize = 6;
const GOOD: f64 = 1.9;
/// Eyes over the floor indoors, metres.
const EYES: (f64, f64) = (1.0, 1.6);
/// Fastest a camera goes indoors and outside, metres per second.
const SLOW: (f64, f64) = (0.42, 1.6);
/// With less than this share of the building in it a picture is not one of the building.
const FIFTH: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShotKind {
    Reveal,
    HalfOrbit,
    Slide,
    PushIn,
    PullOut,
    Rise,
    Crane,
    Follow,
    Still,
}

impl ShotKind {
    pub const ALL: [(ShotKind, &'static str); 9] = [
        (ShotKind::Slide, "slide"),
        (ShotKind::PushIn, "pushIn"),
        (ShotKind::PullOut, "pullOut"),
        (ShotKind::Reveal, "reveal"),
        (ShotKind::HalfOrbit, "halfOrbit"),
        (ShotKind::Rise, "rise"),
        (ShotKind::Crane, "crane"),
        (ShotKind::Follow, "follow"),
        (ShotKind::Still, "still"),
    ];
    pub fn named(name: &str) -> Option<ShotKind> {
        ShotKind::ALL.iter().find(|k| k.1.eq_ignore_ascii_case(name.trim())).map(|k| k.0)
    }
    pub fn name(self) -> &'static str {
        ShotKind::ALL.iter().find(|k| k.0 == self).map_or("still", |k| k.1)
    }
    /// How long it takes unless told otherwise, seconds.
    pub fn seconds(self) -> f64 {
        match self {
            ShotKind::Still => 3.0,
            ShotKind::HalfOrbit | ShotKind::Crane | ShotKind::Follow => 5.0,
            ShotKind::Rise | ShotKind::Reveal => 4.5,
            _ => 4.0,
        }
    }
}

/// What a shot is of.
#[derive(Clone, Debug)]
pub enum About {
    /// These objects.
    Things(Vec<Handle>),
    Room(Handle),
    Building,
    /// What a camera sees now, from where it is.
    Seen(Pose),
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub kind: ShotKind,
    pub stops: Vec<TourStop3d>,
    /// What it shows.
    pub name: String,
    pub handle: Option<Handle>,
    /// How good its worst moment is; below 0 it breaks a rule.
    pub score: f64,
}

/// Something to look at; metres.
#[derive(Clone, Debug)]
struct Subject {
    handles: Vec<Handle>,
    lo: Vec3,
    hi: Vec3,
    name: String,
    handle: Option<Handle>,
    /// The building or something in the open.
    outside: bool,
    /// All that lies in its box belongs to it.
    whole: bool,
    /// How much less a picture of it is worth than one of what the room is for.
    less: f64,
}

impl Subject {
    fn middle(&self) -> Vec3 {
        (self.lo + self.hi) * 0.5
    }
    fn size(&self) -> f64 {
        (self.hi - self.lo).xy().len().max(0.3)
    }
    fn holds(&self, at: Vec3, h: Option<Handle>) -> bool {
        if self.whole {
            let r = Vec3::new(0.15, 0.15, 0.15);
            let (a, b) = (self.lo - r, self.hi + r);
            return at.x >= a.x && at.y >= a.y && at.z >= a.z && at.x <= b.x && at.y <= b.y && at.z <= b.z;
        }
        h.is_some_and(|h| self.handles.contains(&h))
    }
}

/// What a picture shows, as shares of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Picture {
    /// Closer than [`CLEAR`].
    pub touching: f64,
    /// Within reach of the lens, large and out of focus: the edge of a closet, the back of a chair.
    pub near: f64,
    /// In the way: clearly nearer than what it is of.
    pub front: f64,
    /// Bare walls and doors.
    pub bare: f64,
    pub ceiling: f64,
    pub floor: f64,
    pub sky: f64,
    /// The largest thing close by that it is not about: a closet, the frame of a door.
    pub filled: f64,
    pub subject: f64,
    /// How much of the subject is in the picture and not hidden.
    pub seen: f64,
    /// Different things worth seeing, no single one counting for much.
    pub things: f64,
    pub windows: f64,
    /// How deep it is, 0 to 1.
    pub depth: f64,
}

pub(super) fn content(c: Category3d) -> bool {
    use Category3d as C;
    matches!(c, C::Furniture | C::Fixture | C::Appliance | C::Decoration | C::Lighting | C::Vegetation | C::Vehicle | C::Stair | C::Railing)
}

/// Measure what a camera sees.
fn picture(solids: &Solids, q: &Pose, about: &Subject, (nx, ny): (usize, usize)) -> Picture {
    let (f, r) = (q.forward(), q.right());
    let up = r.cross(f);
    let (tx, all) = ((q.fov / 2.0).tan(), (nx * ny) as f64);
    let away = (about.middle() - q.eye).len();
    let mut out = Picture::default();
    let mut shares: HashMap<Handle, (f64, f64, Category3d)> = HashMap::new();
    let one = 1.0 / all;
    for i in 0..nx {
        for j in 0..ny {
            let x = (2.0 * (i as f64 + 0.5) / nx as f64 - 1.0) * tx;
            let y = (2.0 * (j as f64 + 0.5) / ny as f64 - 1.0) * tx * TALL;
            let dir = (f + r * x + up * y).normalized();
            let Some((d, at, h, c)) = solids.sight(q.eye, dir, FAR) else {
                // The ground, or the sky.
                if dir.z < -0.01 && solids.ground().is_some_and(|z| q.eye.z > z) {
                    out.floor += one;
                    out.depth += one * 0.5;
                } else {
                    out.sky += one;
                    out.depth += one;
                }
                continue;
            };
            out.depth += one * (d / if about.outside { 40.0 } else { 9.0 }).min(1.0);
            if d < CLEAR {
                out.touching += one;
            }
            if d < 1.2 && !matches!(c, Category3d::Floor | Category3d::Site) {
                out.near += one;
            }
            let own = about.holds(at, Some(h));
            if own {
                out.subject += one;
            } else if d < away * 0.55 && !matches!(c, Category3d::Floor | Category3d::Site | Category3d::Ceiling) {
                out.front += one;
            }
            match c {
                Category3d::Wall | Category3d::Door | Category3d::Structure | Category3d::Foundation => out.bare += one,
                Category3d::Ceiling | Category3d::Roof => out.ceiling += one,
                Category3d::Floor | Category3d::Site => out.floor += one,
                Category3d::Window => out.windows += one,
                _ => {}
            }
            let e = shares.entry(h).or_insert((0.0, f64::INFINITY, c));
            (e.0, e.1) = (e.0 + one, e.1.min(d));
        }
    }
    let mut kinds: Vec<_> = shares.into_iter().collect();
    // The order of a hash map is chance.
    kinds.sort_by_key(|k| k.0);
    for (h, (share, near, c)) in kinds {
        if c == Category3d::Furniture && solids.closet(h) && !about.handles.contains(&h) {
            out.bare += share * 0.8;
        } else if content(c) {
            out.things += share.min(0.09);
        }
        let own = !about.whole && about.handles.contains(&h);
        if !own && near < if about.outside { 3.0 } else { 2.2 } && !matches!(c, Category3d::Floor | Category3d::Site | Category3d::Ceiling) {
            out.filled = out.filled.max(share);
        }
    }
    out.seen = seen(solids, q, about);
    out
}

/// How good a picture is, without measuring all of it when too little of a building is seen: that alone breaks a rule.
fn rated(solids: &Solids, q: &Pose, about: &Subject, rays: (usize, usize)) -> (f64, Picture) {
    if about.outside {
        let p = Picture { seen: seen(solids, q, about), ..Picture::default() };
        if p.seen < SEEN {
            return (-1.0, p);
        }
    }
    let p = picture(solids, q, about, rays);
    (worth(&p, about.outside), p)
}

/// How much of the subject is in the picture and in sight: its middle and points around it.
fn seen(solids: &Solids, q: &Pose, about: &Subject) -> f64 {
    let (f, r) = (q.forward(), q.right());
    let up = r.cross(f);
    let (tx, m, half) = ((q.fov / 2.0).tan(), about.middle(), (about.hi - about.lo) * 0.5);
    let at = |x: f64, y: f64, z: f64| m + Vec3::new(half.x * x, half.y * y, half.z * z);
    const S: f64 = 0.7;
    let few = [at(0.0, 0.0, 0.0), at(0.0, 0.0, S), at(S, S, 0.5), at(-S, S, 0.5), at(S, -S, 0.5), at(-S, -S, 0.5), at(0.0, 0.0, -0.5)];
    // Of a house one wants to see both ends, the edge of the roof and where it stands on the ground.
    let corners = |z: f64| [at(0.94, 0.94, z), at(-0.94, 0.94, z), at(0.94, -0.94, z), at(-0.94, -0.94, z)];
    let ends = [corners(0.9), corners(-0.9)].concat();
    let points: &[Vec3] = if about.outside && about.whole { &ends } else { &few };
    let good = points.iter().filter(|p| {
        let v = **p - q.eye;
        let deep = v.dot(f);
        if deep < 0.05 || v.dot(r).abs() > deep * tx * 0.96 || v.dot(up).abs() > deep * tx * TALL * 0.96 {
            return false;
        }
        solids.sight(q.eye, v.normalized(), v.len() - 0.02).is_none_or(|(d, hit, h, _)| about.holds(hit, Some(h)) || d > v.len() - 0.25)
    });
    good.count() as f64 / points.len() as f64
}

fn over(v: f64, most: f64) -> f64 {
    (v - most).max(0.0)
}

/// How good a picture is; below 0 it breaks a rule.
fn worth(p: &Picture, outside: bool) -> f64 {
    let full = |v: f64, at: f64| (v / at).min(1.0);
    if outside {
        // Shares of sky: enough to breathe, not a picture of the sky.
        let sky = over(p.sky, 0.44) * 2.5 + over(0.16, p.sky) * 2.0;
        let s = 0.6 * full(p.subject, 0.25) + 1.5 * p.seen + 1.2 * p.things.min(0.35) + 0.6 * full(p.windows, 0.06) + 0.3 * p.depth
            - sky
            - 2.0 * over(p.front, 0.06)
            - 1.6 * over(p.bare, 0.38)
            - 1.4 * over(p.floor, 0.42)
            - 1.8 * over(p.subject, 0.45)
            - 1.5 * over(0.14, p.subject)
            - 2.0 * over(p.filled, 0.16);
        return if p.touching > 0.0 || p.filled > 0.4 || p.front > 0.4 || p.seen < SEEN { s.min(0.0) - 1.0 } else { s };
    }
    let s = 2.0 * p.things.min(0.45) + 0.5 * full(p.subject, 0.12) + 0.8 * p.seen + 0.7 * full(p.depth, 0.5) + 0.35 * full(p.windows, 0.07)
        - 2.4 * over(p.bare, 0.36)
        - 1.8 * over(p.ceiling, 0.12)
        - 1.4 * over(p.floor, 0.3)
        - 2.5 * over(p.front, 0.08)
        - 1.6 * over(p.filled, 0.22)
        - 3.0 * over(p.near, 0.02)
        - 1.2 * over(p.subject, 0.42);
    let bad = p.touching > 0.0 || p.filled > 0.42 || p.bare > 0.66 || p.front > 0.35 || p.ceiling > 0.34;
    if bad { s.min(0.0) - 1.0 } else { s }
}

/// A camera at a place and how it holds its subject.
#[derive(Clone, Debug)]
struct Frame {
    eye: Vec3,
    lens: f64,
    /// What it looks at, and how far that is from the middle of the picture, radians to the right and down.
    middle: Vec3,
    off: (f64, f64),
    /// Lowest and highest it may look down.
    tilt: (f64, f64),
    outside: bool,
}

impl Frame {
    /// Keeps the subject where it is in the picture from wherever it goes.
    fn from(&self, eye: Vec3) -> Pose {
        let v = self.middle - eye;
        let flat = v.xy().len();
        let elevation = ((-v.z).atan2(flat.max(1e-6)) - self.off.1).clamp(self.tilt.0, self.tilt.1);
        Pose { eye, azimuth: wrap(v.x.atan2(v.y) - self.off.0), elevation, distance: v.len().max(0.5), fov: fov_of(self.lens), ..Pose::default() }
    }

    /// The poses a move goes through. `side`: 1 to the right, -1 to the left; `amount`: 1 as far as usual.
    fn go(&self, kind: ShotKind, side: f64, amount: f64, seconds: f64) -> Vec<Pose> {
        let base = self.from(self.eye);
        let ahead = heading(base.azimuth);
        let right = Vec3::new(ahead.y, -ahead.x, 0.0);
        let away = (self.middle - self.eye).xy().len();
        let fastest = seconds * if self.outside { SLOW.1 } else { SLOW.0 };
        let far = |k: f64, lo: f64, hi: f64| (away * k * amount).clamp(lo * amount, hi * amount).min(fastest);
        let z0 = self.eye.z;
        match kind {
            ShotKind::Still => vec![base, base],
            ShotKind::Slide => {
                let half = if self.outside { far(0.24, 1.5, 7.0) } else { far(0.3, 0.45, 1.5) } * 0.5;
                let at = |s: f64| {
                    let eye = self.eye + right * (s * half * side);
                    let q = self.from(eye);
                    // It turns after its subject, but less than all the way: near and far move apart.
                    Pose { azimuth: wrap(base.azimuth + wrap(q.azimuth - base.azimuth) * 0.45), elevation: base.elevation, ..q }
                };
                vec![at(-1.0), at(1.0)]
            }
            ShotKind::PushIn | ShotKind::PullOut => {
                let step = if self.outside { far(0.26, 2.0, 9.0) } else { far(0.3, 0.4, 1.6) };
                let to = (self.middle - self.eye).xy().normalized().to3(0.0);
                let mut l = vec![base, self.from(self.eye + to * step)];
                if kind == ShotKind::PullOut {
                    l.reverse();
                }
                l
            }
            ShotKind::Reveal => {
                let step = if self.outside { far(0.35, 2.0, 9.0) } else { far(0.4, 0.6, 1.8) };
                let start = self.from(self.eye - right * (side * step));
                // From beside it: what it is about comes into the picture.
                let turned = Pose { azimuth: wrap(start.azimuth + side * fov_of(self.lens) * -0.42), elevation: base.elevation, ..start };
                vec![turned, base]
            }
            ShotKind::HalfOrbit => {
                let angle = side * (if self.outside { 0.95 } else { 0.62 } * amount).min(fastest / away.max(0.5));
                let n = 4;
                let around = |i: usize| {
                    let a = angle * (i as f64 / n as f64 - 0.5);
                    let v = (self.eye - self.middle).xy().rotate(a);
                    self.from((self.middle.xy() + v).to3(z0))
                };
                (0..=n).map(around).collect()
            }
            ShotKind::Rise | ShotKind::Crane => {
                let (lo, hi) = if self.outside {
                    (z0 - (1.6f64).min(fastest * 0.3), z0 + (3.4 * amount).min(fastest))
                } else {
                    // Between a child's eyes and a tall man's.
                    (z0 - USUAL + EYES.0, z0 - USUAL + EYES.1)
                };
                let to = (self.middle - self.eye).xy().normalized().to3(0.0);
                let step = if kind == ShotKind::Rise {
                    0.0
                } else if self.outside {
                    far(0.2, 1.5, 6.0)
                } else {
                    far(0.22, 0.3, 1.0)
                };
                let mut l = vec![self.from(self.eye.xy().to3(lo)), self.from((self.eye + to * step).xy().to3(hi))];
                // A crane comes down to the house; a rise shows what is behind.
                if self.outside && kind == ShotKind::Crane {
                    l = vec![self.from(self.eye.xy().to3(hi)), self.from((self.eye + to * step).xy().to3(lo))];
                }
                l
            }
            ShotKind::Follow => {
                let step = (seconds * if self.outside { 1.1 } else { 0.55 } * amount).min(away * 0.6);
                let to = (self.middle - self.eye).xy().normalized().to3(0.0);
                (0..=3).map(|i| self.from(self.eye + to * (step * f64::from(i) / 3.0))).collect()
            }
        }
    }
}

/// Eyes over the floor of the places looked from indoors, metres.
const USUAL: f64 = 1.3;

/// The stops of a move that takes `seconds`: it gets under way and comes to rest softly.
fn stops_of(poses: &[Pose], seconds: f64) -> Vec<TourStop3d> {
    let n = poses.len().saturating_sub(1).max(1);
    // The first and the last stretch of several take longer: the camera starts and stops in them.
    let (ends, each) = if n > 1 { (1.5, seconds / (n as f64 + 1.0)) } else { (1.0, seconds) };
    let last = poses.len().saturating_sub(1);
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    poses
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let mut s = stop_at(q);
            s.seconds = if i == last { TourStop3d::default().seconds } else { round(if i == 0 || i + 1 == last { each * ends } else { each }) };
            s
        })
        .collect()
}

/// Makes shots of one model.
pub struct Director<'a> {
    solids: &'a Solids,
    ground: Ground<'a>,
    rooms: &'a [Room],
    /// Boxes, names and kinds of the objects.
    things: Vec<Thing>,
    building: Option<(Vec3, Vec3)>,
    /// The way in, as a direction from the building.
    front: Option<Vec2>,
}

#[derive(Clone, Debug)]
struct Thing {
    handle: Handle,
    name: String,
    category: Category3d,
    lo: Vec3,
    hi: Vec3,
}

/// A frame, what it is of, and how good its picture is.
type Rated = (f64, Frame, usize);

impl<'a> Director<'a> {
    pub fn new(scene: &'a Scene, solids: &'a Solids, rooms: &'a [Room]) -> Director<'a> {
        Director::on(Ground::new(scene, solids), scene, rooms)
    }

    /// With a ground that others know as well.
    pub(super) fn on(ground: Ground<'a>, scene: &Scene, rooms: &'a [Room]) -> Director<'a> {
        let solids = ground.solids;
        let mut by: HashMap<Handle, usize> = HashMap::new();
        let mut things: Vec<Thing> = Vec::new();
        for (name, handle, category, lo, hi) in solids.things() {
            match by.get(&handle).and_then(|i| things.get_mut(*i)) {
                Some(t) => {
                    t.lo = Vec3::new(t.lo.x.min(lo.x), t.lo.y.min(lo.y), t.lo.z.min(lo.z));
                    t.hi = Vec3::new(t.hi.x.max(hi.x), t.hi.y.max(hi.y), t.hi.z.max(hi.z));
                }
                None => {
                    by.insert(handle, things.len());
                    things.push(Thing { handle, name: name.to_string(), category, lo, hi });
                }
            }
        }
        let mut out = Director { solids, ground, rooms, things, building: None, front: None };
        out.building = out.house().or_else(|| super::building(scene));
        out.front = out.way_in();
        out
    }

    /// The box of the house: what has a roof, not the walls of the plot.
    fn house(&self) -> Option<(Vec3, Vec3)> {
        let join = |keep: &dyn Fn(&Thing) -> bool| {
            self.things.iter().filter(|t| keep(t)).map(|t| (t.lo, t.hi)).reduce(|a, b| {
                (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
            })
        };
        let (lo, hi) = join(&|t| t.category == Category3d::Roof).or_else(|| join(&|t| t.category == Category3d::Ceiling))?;
        let base = self.rooms.iter().map(|r| r.z).fold(f64::INFINITY, f64::min);
        Some((lo.xy().to3(if base.is_finite() { base } else { 0.0 }.min(lo.z)), hi))
    }

    /// Where the door is that people come in by.
    fn way_in(&self) -> Option<Vec2> {
        let (lo, hi) = self.building?;
        let middle = ((lo + hi) * 0.5).xy();
        let mut best: Option<(f64, Vec2)> = None;
        for d in &self.solids.doors {
            let across = d.along.perp();
            let inside =
                |s: f64| self.rooms.iter().any(|r| (r.z - d.at.z).abs() < 0.6 && r.holds(d.at.xy() + across * (s * (d.thickness / 2.0 + 0.4))));
            let out = match (inside(1.0), inside(-1.0)) {
                (true, false) => -1.0,
                (false, true) => 1.0,
                _ => continue,
            };
            use bidcad_doc::OpeningKind as O;
            let weight = match d.kind {
                O::Door | O::DoubleDoor | O::PivotDoor => 2.0,
                O::GarageDoor | O::RollerDoor => 1.5,
                _ => 0.5,
            } + (d.at.xy() - middle).len() * 0.02;
            if best.is_none_or(|b| weight > b.0) {
                best = Some((weight, across * out));
            }
        }
        best.map(|b| b.1)
    }

    fn room_at(&self, p: Vec3) -> Option<&Room> {
        self.rooms.iter().filter(|r| r.holds(p.xy()) && (-0.2..3.5).contains(&(p.z - r.z))).max_by(|a, b| a.z.total_cmp(&b.z))
    }

    /// What there is to look at in a room, the best first: a piece of furniture with what stands around it.
    fn subjects(&self, r: &Room) -> Vec<Subject> {
        let here: Vec<&Thing> = self
            .things
            .iter()
            .filter(|t| {
                let m = (t.lo + t.hi) * 0.5;
                matches!(t.category, Category3d::Furniture | Category3d::Fixture | Category3d::Appliance | Category3d::Decoration)
                    && r.holds(m.xy())
                    && (-0.1..2.2).contains(&(m.z - r.z))
            })
            .collect();
        let weigh = |t: &Thing| {
            let s = t.hi - t.lo;
            let area = s.x * s.y;
            // Closets are furniture as well, but nobody looks at them.
            let closet = closet(s);
            area.clamp(0.02, 4.0).sqrt() * if closet { 0.25 } else { 1.0 } * if t.category == Category3d::Decoration { 0.6 } else { 1.0 }
        };
        let mut order: Vec<(f64, &Thing)> = here.iter().map(|t| (weigh(t), *t)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.handle.cmp(&b.1.handle)));
        let mut out: Vec<Subject> = Vec::new();
        let most = order.first().map_or(1.0, |o| o.0).max(1e-3);
        for (w, t) in order {
            if out.len() >= 3 || out.iter().any(|s| s.handles.contains(&t.handle)) {
                continue;
            }
            let mut s = Subject {
                handles: vec![t.handle],
                lo: t.lo,
                hi: t.hi,
                name: r.name.clone(),
                handle: Some(r.handle),
                outside: false,
                whole: false,
                less: 1.4 * (1.0 - w / most),
            };
            // Chairs belong to their table, night tables to the bed.
            for o in &here {
                let gap = Vec2::new((o.lo.x - t.hi.x).max(t.lo.x - o.hi.x).max(0.0), (o.lo.y - t.hi.y).max(t.lo.y - o.hi.y).max(0.0)).len();
                let (lo, hi) = (
                    Vec3::new(s.lo.x.min(o.lo.x), s.lo.y.min(o.lo.y), s.lo.z.min(o.lo.z)),
                    Vec3::new(s.hi.x.max(o.hi.x), s.hi.y.max(o.hi.y), s.hi.z.max(o.hi.z)),
                );
                if o.handle != t.handle && gap < 0.7 && (hi - lo).xy().len() < 3.6 && o.hi.z - r.z < 1.7 {
                    s.handles.push(o.handle);
                    (s.lo, s.hi) = (lo, hi);
                }
            }
            out.push(s);
        }
        if out.is_empty() {
            let (lo, hi) =
                r.outline.iter().fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(a, b), p| {
                    (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y)))
                });
            let m = (lo + hi) * 0.5;
            let half = ((hi - lo) * 0.25).to3(0.0);
            out.push(Subject {
                handles: Vec::new(),
                lo: m.to3(r.z + 0.5) - half,
                hi: m.to3(r.z + 1.3) + half,
                name: r.name.clone(),
                handle: Some(r.handle),
                outside: false,
                whole: true,
                less: 0.0,
            });
        }
        out
    }

    /// Where a camera can stand in a room or in its doors, eyes [`USUAL`] over the floor.
    fn places(&self, r: &Room) -> Vec<Vec3> {
        let mut all: Vec<Vec3> = self.ground.places(r).into_iter().filter(|p| p.2 >= 0.22).map(|p| p.1).collect();
        let step = all.len().div_ceil(MOST_PLACES).max(1);
        all = all.into_iter().step_by(step).collect();
        for d in &self.solids.doors {
            let across = d.along.perp();
            let into = [1.0, -1.0].into_iter().find(|s| r.holds(d.at.xy() + across * (*s * (d.thickness / 2.0 + 0.3))));
            if let Some(s) = into.filter(|_| (d.at.z - r.z).abs() < 0.4) {
                // Just inside, and a step back: small rooms are seen from their door.
                all.extend(
                    [0.35, -0.3].into_iter().filter(|k| *k > 0.0 || !d.shut()).map(|k| (d.at.xy() + across * (s * (d.thickness / 2.0 + k))).to3(r.z)),
                );
            }
        }
        all.into_iter().map(|p| p.xy().to3(r.z + USUAL)).collect()
    }

    fn frame(&self, eye: Vec3, s: &Subject, lens: f64, side: f64, low: f64) -> Frame {
        let (t, away) = ((fov_of(lens) / 2.0).tan(), (s.middle() - eye).len());
        // On a third; what fills the picture stays in its middle.
        let wide = (s.size() / 2.0 / away.max(0.1) / t).min(1.0);
        let off = side * (t / 3.0 * (1.0 - wide * 0.6)).atan();
        let down = if s.outside { t * TALL * low } else { t * TALL / 3.0 };
        // Verticals stay upright, nearly.
        let tilt = if s.outside { (-0.16, 0.5) } else { (-0.03, 0.2) };
        Frame { eye, lens, middle: s.middle(), off: (off, down.atan()), tilt, outside: s.outside }
    }

    /// The best places to look at these from, the best first.
    fn frames(&self, eyes: &[Vec3], subjects: &[Subject], lenses: &[f64]) -> Vec<Rated> {
        let mut out: Vec<Rated> = Vec::new();
        let all = (subjects.len() * eyes.len()) as f64;
        for (n, s) in subjects.iter().enumerate() {
            for (i, eye) in eyes.iter().enumerate() {
                if work::stop((n * eyes.len() + i) as f64 / all * 0.6) {
                    return Vec::new();
                }
                let v = s.middle() - *eye;
                let away = v.len();
                if away < s.size() * 0.45 + 0.6 || !away.is_finite() || self.solids.touching(*eye, 0.12) {
                    continue;
                }
                // Hidden, nothing else matters.
                let hidden =
                    self.solids.sight(*eye, v.normalized(), away - 0.02).is_some_and(|(d, at, h, _)| !s.holds(at, Some(h)) && d < away * 0.8);
                if hidden && !s.outside {
                    continue;
                }
                // At first only as wide as it goes.
                out.extend(self.framed(*eye, s, lenses.get(..1).unwrap_or_default(), &[0.0]).map(|(w, f)| (w, f, n)));
            }
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The best from every side are looked at with all lenses.
        let mut done: HashMap<(usize, i64), usize> = HashMap::new();
        let least = out.first().map_or(0.0, |q| q.0) - LENS_GAINS;
        for q in out.iter_mut().take_while(|q| q.0 >= least) {
            if work::stop(0.6) {
                return Vec::new();
            }
            let Some(s) = subjects.get(q.2) else { continue };
            let v = (q.1.eye - s.middle()).xy();
            let side = done.entry((q.2, (v.y.atan2(v.x) / (TAU / 8.0)).floor() as i64)).or_insert(0);
            *side += 1;
            if *side <= FROM_A_SIDE
                && let Some((w, f)) = self.framed(q.1.eye, s, lenses, if s.outside { &[0.0, 0.2] } else { &[0.0] })
            {
                (q.0, q.1) = (w, f);
            }
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out
    }

    /// The best way to hold a subject from a place; `lows`: how far under the middle it is.
    fn framed(&self, eye: Vec3, s: &Subject, lenses: &[f64], lows: &[f64]) -> Option<(f64, Frame)> {
        let away = (s.middle() - eye).len();
        let mut best: Option<(f64, Frame)> = None;
        for lens in lenses {
            // As wide as shows it with something around.
            if s.size() / away > 1.7 * (fov_of(*lens) / 2.0).tan() && *lens > 26.0 {
                continue;
            }
            for (side, low) in [1.0, -1.0].into_iter().flat_map(|a| lows.iter().map(move |b| (a, *b))) {
                let f = self.frame(eye, s, *lens, side, low);
                let q = f.from(eye);
                let mut w = rated(self.solids, &q, s, COARSE).0 + self.angle(eye, s) - s.less;
                // Long lenses look like cinema, wide ones like an advertisement.
                w += (lens - 24.0) * 0.006;
                if best.as_ref().is_none_or(|b| w > b.0) {
                    best = Some((w, f));
                }
            }
        }
        best
    }

    /// A house is seen best from a corner and from its front.
    fn angle(&self, eye: Vec3, s: &Subject) -> f64 {
        if !(s.outside && s.whole) {
            return 0.0;
        }
        let v = (eye - s.middle()).xy().normalized();
        let corner = (2.0 * v.x * v.y).abs();
        0.35 * corner + self.front.map_or(0.0, |f| 0.3 * v.dot(f))
    }

    /// How good a move is, all of it; `None` when the camera would go through something. `poor`: how poor it is matters as
    /// well, else it is not looked at further once it breaks a rule.
    fn judge(&self, stops: &[TourStop3d], s: &Subject, kind: ShotKind, (rays, moments): ((usize, usize), usize), poor: bool) -> Option<f64> {
        let m = Motion::new(stops, false)?;
        if (0..m.stretches()).any(|i| crossing(&m, i, self.solids).is_some()) {
            return None;
        }
        let long = m.duration();
        let mut worst = f64::INFINITY;
        let (mut sum, mut first, mut last) = (0.0, 0.0, 0.0);
        for i in 0..moments {
            // It is not worth anything then.
            if work::stop(0.0) {
                return None;
            }
            let part = i as f64 / (moments.max(2) - 1) as f64;
            let q = m.at(long * part);
            let (mut w, p) = if poor || kind == ShotKind::Reveal {
                let p = picture(self.solids, &q, s, rays);
                (worth(&p, s.outside), p)
            } else {
                rated(self.solids, &q, s, rays)
            };
            if kind == ShotKind::Reveal && part < 0.4 && p.touching == 0.0 && p.filled < 0.42 && p.bare < 0.7 {
                // It is meant not to show it yet.
                w = w.max(0.6);
            }
            if i == 0 {
                first = p.seen;
            }
            last = p.seen;
            (worst, sum) = (worst.min(w), sum + w);
            if !poor && worst <= -1.0 {
                return Some(worst);
            }
        }
        let mut score = worst * 0.65 + sum / moments.max(1) as f64 * 0.35;
        if kind == ShotKind::Reveal {
            score += (last - first).clamp(-0.5, 0.5) * 0.6;
        }
        Some(score)
    }

    /// The best shot of a kind from the best places, if there may be one better than `least`.
    fn shoot(&self, kind: ShotKind, seconds: f64, frames: &[Rated], subjects: &[Subject], least: f64) -> Option<(Shot, Frame)> {
        let mut found: Vec<(Shot, &Frame, &Subject, f64)> = Vec::new();
        let (mut most, poor) = (least, least == f64::NEG_INFINITY);
        for (i, (still, f, n)) in frames.iter().take(MOVED).enumerate() {
            if work::stop(i as f64 / MOVED as f64) {
                return None;
            }
            let Some(s) = subjects.get(*n) else { continue };
            // No move is much better than the place it is made from.
            if most > still + MOVE_GAINS {
                break;
            }
            for amount in [1.0, 0.6, 0.35] {
                let mut any = false;
                for side in [1.0, -1.0] {
                    let stops = stops_of(&f.go(kind, side, amount, seconds), seconds);
                    let Some(score) = self.judge(&stops, s, kind, (COARSE, 3), poor) else { continue };
                    // A move that is hardly one is no shot.
                    let less = (1.0 - amount) * 0.12 + s.less;
                    let score = score - less;
                    any |= score > 0.0;
                    most = most.max(score);
                    found.push((Shot { kind, stops, name: s.name.clone(), handle: s.handle, score }, f, s, less));
                    if matches!(kind, ShotKind::PushIn | ShotKind::PullOut | ShotKind::Rise | ShotKind::Crane | ShotKind::Follow | ShotKind::Still) {
                        break;
                    }
                }
                if any || kind == ShotKind::Still {
                    break;
                }
            }
        }
        // The few best are looked at closely.
        found.sort_by(|a, b| b.0.score.total_cmp(&a.0.score));
        let close = found.into_iter().take(CLOSELY).filter_map(|(mut shot, f, s, less)| {
            shot.score = self.judge(&shot.stops, s, kind, (FINE, 5), poor)? - less;
            Some((shot, f.clone()))
        });
        close.reduce(|a, b| if b.0.score > a.0.score { b } else { a })
    }

    /// Places around something in the open, in a ring.
    fn ring(&self, s: &Subject) -> Vec<Vec3> {
        let (m, across) = (s.middle(), s.size() / 2.0);
        let floor = if s.whole { self.solids.ground().unwrap_or(s.lo.z) } else { s.lo.z };
        let heights: &[f64] = if s.whole { &[1.7, 3.2, 6.0] } else { &[1.15, 1.5] };
        let fit = (across / (fov_of(28.0) / 2.0).tan()).max(across + 1.5);
        let mut out = Vec::new();
        for i in 0..32 {
            let a = TAU * f64::from(i) / 32.0;
            for far in [0.75, 1.0, 1.3, 1.7] {
                for h in heights {
                    let eye = (m.xy() + Vec2::new(a.cos(), a.sin()) * (fit * far)).to3(floor + h);
                    if self.room_at(eye).is_none() && !self.solids.holds(eye) {
                        out.push(eye);
                    }
                }
            }
        }
        out
    }

    fn house_subject(&self) -> Option<Subject> {
        let (lo, hi) = self.building?;
        Some(Subject { handles: Vec::new(), lo, hi, name: OUTSIDE.into(), handle: None, outside: true, whole: true, less: 0.0 })
    }

    /// Where something can be seen from, and what is to be seen of it.
    fn looks_at(&self, about: &About) -> Result<(Vec<Rated>, Vec<Subject>), String> {
        Ok(match about {
            About::Building => {
                let s = vec![self.house_subject().ok_or("There is no building to show.")?];
                (self.outside(&s), s)
            }
            About::Room(h) => {
                let r = self.rooms.iter().find(|r| r.handle == *h).ok_or("There is no such room.")?;
                self.inside(r)
            }
            About::Things(list) => {
                let boxes = self.things.iter().filter(|t| list.contains(&t.handle));
                let s = boxes.fold(None::<Subject>, |a, t| {
                    Some(match a {
                        None => Subject {
                            handles: list.clone(),
                            lo: t.lo,
                            hi: t.hi,
                            name: t.name.clone(),
                            handle: Some(t.handle),
                            outside: false,
                            whole: false,
                            less: 0.0,
                        },
                        Some(a) => Subject {
                            lo: Vec3::new(a.lo.x.min(t.lo.x), a.lo.y.min(t.lo.y), a.lo.z.min(t.lo.z)),
                            hi: Vec3::new(a.hi.x.max(t.hi.x), a.hi.y.max(t.hi.y), a.hi.z.max(t.hi.z)),
                            ..a
                        },
                    })
                });
                let mut s = s.ok_or("There is nothing to see of it in 3D.")?;
                let room = self.room_at(s.middle()).or_else(|| self.room_at(s.middle().xy().to3(s.lo.z + 0.1)));
                s.outside = room.is_none();
                let list = vec![s];
                let frames = match room {
                    Some(r) => self.frames(&self.places(r), &list, &[24.0, 28.0, 35.0, 50.0]),
                    None => self.outside(&list),
                };
                (frames, list)
            }
            About::Seen(q) => {
                let hit = self.solids.sight(q.eye, q.forward(), FAR);
                let at = hit.map_or(q.target(), |h| h.1);
                let r = Vec3::new(0.3, 0.3, 0.3);
                let outside = self.room_at(q.eye).is_none();
                let name = self.room_at(q.eye).map(|r| r.name.clone()).unwrap_or_default();
                let s = Subject {
                    handles: hit.map(|h| h.2).into_iter().collect(),
                    lo: at - r,
                    hi: at + r,
                    name,
                    handle: None,
                    outside,
                    whole: false,
                    less: 0.0,
                };
                let f = Frame { eye: q.eye, lens: super::lens_of(q.fov), middle: at, off: (0.0, 0.0), tilt: (-FRAC_PI_2, FRAC_PI_2), outside };
                (vec![(0.0, f, 0)], vec![s])
            }
        })
    }

    /// The best shot of a kind of something.
    pub fn shot(&self, kind: ShotKind, about: &About, seconds: f64) -> Result<Shot, String> {
        let nothing = "No place was found from which the picture would be good: choose another object or room, or another kind of shot.";
        let (frames, subjects) = work::part(0.0, 0.7, || self.looks_at(about))?;
        let seen = matches!(about, About::Seen(_));
        let found = work::part(0.7, 1.0, || self.shoot(kind, seconds, &frames, &subjects, if seen { f64::NEG_INFINITY } else { 0.0 })).map(|s| s.0);
        // Who asks for what the view shows chose the picture.
        found
            .filter(|s| seen || s.score > 0.0)
            .ok_or_else(|| if seen { "There is no room for this move from here: something stands in the way.".into() } else { nothing.to_string() })
    }

    /// The best shot of these kinds of the building, or of a room, if it is better than `least`.
    pub(super) fn best(&self, kinds: &[ShotKind], room: Option<&Room>, seconds: f64, least: f64) -> Option<Shot> {
        let (frames, subjects) = match room {
            Some(r) => work::part(0.0, 0.7, || self.inside(r)),
            None => {
                let s = vec![self.house_subject()?];
                (work::part(0.0, 0.7, || self.outside(&s)), s)
            }
        };
        let mut best: Option<Shot> = None;
        let each = 0.3 / kinds.len() as f64;
        for (i, k) in kinds.iter().enumerate() {
            let least = best.as_ref().map_or(least.max(0.0), |b| b.score);
            let from = 0.7 + each * i as f64;
            let shot = work::part(from, from + each, || self.shoot(*k, seconds, &frames, &subjects, least));
            if let Some((s, _)) = shot.filter(|s| s.0.score > least) {
                best = Some(s);
            }
        }
        best
    }

    /// Whether a picture shows all of the building, and nothing stands before it.
    pub(super) fn shows_all(&self, q: &Pose) -> bool {
        let Some(s) = self.house_subject() else { return true };
        let p = picture(self.solids, q, &s, COARSE);
        p.subject >= FIFTH && p.seen >= 0.7 && p.bare <= 0.5 && p.filled <= 0.5
    }

    fn outside(&self, s: &[Subject]) -> Vec<Rated> {
        let Some(first) = s.first() else { return Vec::new() };
        self.frames(&self.ring(first), s, &[24.0, 28.0, 35.0])
    }

    fn inside(&self, r: &Room) -> (Vec<Rated>, Vec<Subject>) {
        let s = self.subjects(r);
        (self.frames(&self.places(r), &s, &[24.0, 28.0, 35.0]), s)
    }

    /// A short film: the house from outside, its best rooms, and the house again; every shot of another
    /// kind than the one before.
    pub fn film(&self) -> Result<Vec<Shot>, String> {
        let mut out: Vec<Shot> = Vec::new();
        let house: Vec<Subject> = self.house_subject().into_iter().collect();
        let around = work::part(0.0, 0.15, || self.outside(&house));
        let mut taken: Vec<Vec2> = Vec::new();
        // From another side than the ones before: the cosine of the angle between them is under `near`.
        let from_outside = |kinds: &[ShotKind], before: Option<ShotKind>, near: f64, taken: &mut Vec<Vec2>| -> Option<Shot> {
            let m = house.first()?.middle();
            let apart = |f: &Frame| taken.iter().all(|t| (f.eye - m).xy().normalized().dot(*t) < near);
            let list: Vec<Rated> = around.iter().filter(|r| apart(&r.1)).cloned().collect();
            let mut best: Option<(Shot, Frame)> = None;
            for (i, k) in kinds.iter().filter(|k| Some(**k) != before).enumerate() {
                if let Some((mut s, f)) = self.shoot(*k, k.seconds(), &list, &house, 0.0) {
                    s.score -= i as f64 * 0.05;
                    if s.score > 0.0 && best.as_ref().is_none_or(|b| s.score > b.0.score) {
                        best = Some((s, f));
                    }
                }
            }
            let (s, f) = best?;
            taken.push((f.eye - m).xy().normalized());
            Some(s)
        };
        out.extend(work::part(0.15, 0.2, || from_outside(&[ShotKind::Crane, ShotKind::HalfOrbit, ShotKind::PushIn], None, 1.0, &mut taken)));
        let second = [ShotKind::Slide, ShotKind::HalfOrbit, ShotKind::PushIn];
        let second = work::part(0.2, 0.25, || from_outside(&second, out.last().map(|s| s.kind), 0.35, &mut taken));
        out.extend(second);

        // The rooms with the best pictures, as many as the film has room for.
        let mut rooms: Vec<(f64, &Room, Vec<Rated>, Vec<Subject>)> = Vec::new();
        let each = 0.35 / self.rooms.len().clamp(1, MOST_ROOMS) as f64;
        for (i, r) in self.rooms.iter().take(MOST_ROOMS).enumerate() {
            let from = 0.25 + each * i as f64;
            let (f, s) = work::part(from, from + each, || self.inside(r));
            let Some(best) = f.first().map(|f| f.0) else { continue };
            rooms.push((best + 0.12 * r.area.max(1.0).ln(), r, f, s));
        }
        rooms.retain(|r| r.0 > 0.8);
        rooms.sort_by(|a, b| b.0.total_cmp(&a.0));
        rooms.truncate(6);
        rooms.sort_by(|a, b| a.1.z.total_cmp(&b.1.z).then(b.1.area.total_cmp(&a.1.area)));
        let mut used: HashMap<ShotKind, u32> = HashMap::new();
        let make = |frames: &[Rated], subjects: &[Subject], used: &mut HashMap<ShotKind, u32>, before: Option<ShotKind>| {
            let kinds = [ShotKind::Slide, ShotKind::PushIn, ShotKind::HalfOrbit, ShotKind::Rise, ShotKind::Reveal, ShotKind::PullOut];
            let mut best: Option<(f64, Shot, Frame)> = None;
            for k in kinds {
                let Some((s, f)) = self.shoot(k, k.seconds(), frames, subjects, 0.0).filter(|s| s.0.score > 0.0) else { continue };
                let rank = s.score - f64::from(used.get(&k).copied().unwrap_or(0)) * 0.22 - if before == Some(k) { 0.5 } else { 0.0 };
                if best.as_ref().is_none_or(|b| rank > b.0) {
                    best = Some((rank, s, f));
                }
            }
            let (_, s, f) = best?;
            *used.entry(s.kind).or_insert(0) += 1;
            Some((s, f))
        };
        let inside = out.len();
        let each = 0.3 / rooms.len().max(1) as f64;
        for (i, (_, r, frames, subjects)) in rooms.iter().enumerate() {
            let before = out.last().map(|s| s.kind);
            let from = 0.6 + each * i as f64;
            let Some((shot, frame)) = work::part(from, from + each, || make(frames, subjects, &mut used, before)) else { continue };
            let kind = shot.kind;
            out.push(shot);
            // A large room is worth a second look, from the other side or at something else.
            if (r.area > 24.0 || (rooms.len() < 5 && r.area > 14.0)) && out.len() < 8 {
                let away =
                    |q: &Rated| (q.1.eye - frame.eye).len() > 1.5 && wrap(q.1.from(q.1.eye).azimuth - frame.from(frame.eye).azimuth).abs() > 0.9;
                let mut others: Vec<Rated> = frames.iter().filter(|q| away(q)).cloned().collect();
                let new = |q: &Rated| (q.1.middle - frame.middle).len() > 1.0;
                if others.iter().any(|q| new(q) && q.0 > GOOD) {
                    others.retain(new);
                }
                out.extend(make(&others, subjects, &mut used, Some(kind)).map(|s| s.0).filter(|s| s.score > GOOD));
            }
        }
        // Fewer shots are better than one that is only fair, if no move comes twice in a row by that.
        while out.len() >= ENOUGH {
            let next_to = |i: usize, o: usize| i.checked_add(o).and_then(|i| i.checked_sub(1)).and_then(|i| out.get(i)).map(|s: &Shot| s.kind);
            let fair = |(i, s): &(usize, &Shot)| s.score < GOOD && (next_to(*i, 0) != next_to(*i, 2));
            let Some(i) = out.iter().enumerate().skip(inside).filter(fair).min_by(|a, b| a.1.score.total_cmp(&b.1.score)).map(|a| a.0) else { break };
            out.remove(i);
        }
        let before = out.last().map(|s| s.kind);
        let last = work::part(0.9, 1.0, || from_outside(&[ShotKind::Rise, ShotKind::PullOut, ShotKind::HalfOrbit], before, 0.88, &mut taken));
        out.extend(last);
        if out.is_empty() {
            return Err("There is nothing to film: make rooms with furniture, or a building, first.".into());
        }
        Ok(out)
    }
}

/// The stops of one shot after another, with cuts between them.
pub fn cut_together(shots: &[Shot]) -> Vec<TourStop3d> {
    let mut out: Vec<TourStop3d> = Vec::new();
    for s in shots {
        let from = out.len();
        out.extend(s.stops.iter().cloned());
        if let Some(f) = out.get_mut(from) {
            f.cut = from > 0;
            f.name.clone_from(&s.name);
        }
    }
    out
}
