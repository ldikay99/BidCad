//! Ready-made tours: around the building, through its rooms, and from one saved camera to the
//! next.

use std::f64::consts::TAU;

use bidcad_doc::{Category3d, Handle, TourStop3d};
use bidcad_geom::{Vec2, Vec3};

use super::calm::Paces;
use super::route::{Ground, Leg, Pace, TURN, WALK, look, travel};
use super::seen::Worth;
use super::solid::crossing;
use super::{Close, EYE_HEIGHT, LENS, Motion, Pose, Room, Sample, Solids, fov_of, heading, simplify, wrap};
use crate::Scene;

/// Directions looked in from a place.
const HEADINGS: usize = 24;
/// Farther views count no more, metres.
const LONG_VIEW: f64 = 12.0;
/// The lens of a tour of the rooms, millimetres.
const WIDE: f64 = 20.0;
/// Most stops a ready-made tour gets.
const MOST: usize = 400;

/// The look follows the way without haste: each moment looks where the second around it does.
fn steady(list: &[Sample]) -> Vec<Sample> {
    const AROUND: f64 = 0.7;
    let mut turned = Vec::with_capacity(list.len());
    let mut last = list.first().map_or(0.0, |s| s.pose.azimuth);
    for s in list {
        last += wrap(s.pose.azimuth - last);
        turned.push(last);
    }
    let end = list.last().map_or(0.0, |s| s.time);
    let begin = list.first().map_or(0.0, |s| s.time);
    let mut from = 0;
    let mut out = list.to_vec();
    for s in &mut out {
        // The first and the last look are as they were asked for.
        let reach = AROUND.min(s.time - begin).min(end - s.time);
        while list.get(from).is_some_and(|q| q.time < s.time - AROUND) {
            from += 1;
        }
        let (mut sum, mut all) = (0.0, 0.0);
        for (q, a) in list.iter().zip(&turned).skip(from).take_while(|(q, _)| q.time <= s.time + reach) {
            let w = 1.0 - ((q.time - s.time) / (reach + 0.05)).powi(2);
            if w > 0.0 {
                (sum, all) = (sum + a * w, all + w);
            }
        }
        if all > 0.0 {
            s.pose.azimuth = sum / all;
        }
    }
    out
}

/// Few stops for a journey; stretches that go through something get more of them.
pub(super) fn stops(list: &[Sample], solids: &Solids) -> Vec<TourStop3d> {
    let wrong = |m: &Motion| (0..m.stretches()).filter(|i| crossing(m, *i, solids).is_some()).collect::<Vec<_>>();
    let list = steady(list);
    let mut out = simplify(&list, Close::MADE, MOST, &wrong);
    // What is still wrong is a curve that swings out: straight it follows the way.
    for _ in 0..2 {
        let Some(m) = Motion::new(&out, false) else { break };
        let bad = wrong(&m);
        if bad.is_empty() {
            break;
        }
        for i in bad.iter().flat_map(|i| [*i, *i + 1]) {
            if let Some(s) = out.get_mut(i) {
                s.flow *= 0.4;
            }
        }
    }
    out
}

/// A tour around the building.
#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    /// The box to go round, metres.
    pub around: (Vec3, Vec3),
    pub lens: f64,
    pub seconds: f64,
    /// Metres from the middle; `None`: as far as shows all of it.
    pub radius: Option<f64>,
    /// Metres over the lowest point; `None`: as high as looks down a little.
    pub height: Option<f64>,
    /// Where it begins, as seen from the middle: radians from +X.
    pub from: f64,
    pub clockwise: bool,
}

/// The stops of an orbit, and whether nothing is in its way.
pub fn orbit(o: &Orbit, solids: &Solids) -> (Vec<TourStop3d>, bool) {
    const STOPS: usize = 12;
    let (lo, hi) = o.around;
    let size = hi - lo;
    let middle = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z + size.z * 0.35);
    // The picture is wide: its height decides (9 : 16).
    let half = ((fov_of(o.lens) / 2.0).tan() * 9.0 / 16.0).atan();
    let across = (size.x.hypot(size.y) / 2.0).max(1.0);
    let fit = (across / (fov_of(o.lens) / 2.0).sin()).max((size.z / 2.0 + across * 0.45) / half.sin()) * 1.05;
    let make = |far: f64, high: f64| {
        let n = STOPS as f64;
        // The first and the last stretch take longer: the camera gets under way in them.
        let each = o.seconds.max(1.0) / (n + 1.0);
        (0..STOPS)
            .map(|i| {
                let a = o.from + TAU * i as f64 / n * if o.clockwise { -1.0 } else { 1.0 };
                TourStop3d {
                    position: middle.xy().to3(high) + Vec3::new(a.cos(), a.sin(), 0.0) * far,
                    target: middle,
                    lens: o.lens.clamp(LENS.0, LENS.1),
                    seconds: if i == 0 || i == STOPS - 1 { each * 1.5 } else { each },
                    ..TourStop3d::default()
                }
            })
            .collect::<Vec<_>>()
    };
    let clear = |s: &[TourStop3d]| Motion::new(s, true).is_some_and(|m| (0..m.stretches()).all(|i| crossing(&m, i, solids).is_none()));
    let mut first = None;
    for (wide, tilt) in [(1.0, 0.38f64), (1.15, 0.38), (1.0, 0.55), (1.0, 0.75), (1.3, 0.55), (0.85, 0.75), (1.3, 0.9)] {
        let slant = o.radius.unwrap_or(fit * wide * tilt.cos());
        let high = o.height.map_or(middle.z + slant * tilt.tan(), |h| lo.z + h);
        let s = make(slant, high);
        if clear(&s) {
            return (s, true);
        }
        first.get_or_insert(s);
        if o.radius.is_some() && o.height.is_some() {
            break;
        }
    }
    (first.unwrap_or_default(), false)
}

/// How a tour of the rooms goes.
#[derive(Clone, Debug, Default)]
pub struct RoomTour {
    /// Millimetres.
    pub lens: Option<f64>,
    /// Metres per second.
    pub speed: Option<f64>,
    /// These rooms, in this order; empty: all of them, the nearest one first.
    pub order: Vec<Handle>,
    /// Eyes over the floor, metres.
    pub eye: Option<f64>,
    /// How long it is to take. Without haste there may be no time for all rooms: the least interesting ones are left out
    /// then, but those of `order` never; it takes longer instead.
    pub seconds: Option<f64>,
}

/// A ready-made tour.
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub stops: Vec<TourStop3d>,
    /// What it visits, with the second it gets there.
    pub visits: Vec<(String, Handle, f64)>,
    /// What it does not visit, and why.
    pub left_out: Vec<(String, Handle, String)>,
    /// How many of these, the first ones, are left out because there is no time for them.
    pub no_time: usize,
    /// How long it takes, seconds; and how long all of its rooms take at least without the camera being too fast.
    pub seconds: f64,
    pub needs: f64,
}

/// A way through some rooms that has not got its time yet.
struct Way {
    made: Made,
    paces: Paces,
}

impl Way {
    fn within(self, seconds: Option<f64>) -> Made {
        let mut out = self.made;
        let stops = self.paces.within(seconds);
        let arrivals = |s: &[TourStop3d]| Motion::new(s, false).map(|m| (m.arrivals(), m.duration())).unwrap_or_default();
        let ((old, _), (new, long)) = (arrivals(&out.stops), arrivals(&stops));
        let at = |t: f64| {
            let i = old.partition_point(|a| *a < t).clamp(1, old.len().max(2) - 1);
            let of = |l: &[f64], i: usize| l.get(i).copied().unwrap_or(long);
            let (a, b) = (of(&old, i - 1), of(&old, i));
            let k = if b > a { ((t - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
            of(&new, i - 1) + (of(&new, i) - of(&new, i - 1)) * k
        };
        out.visits.iter_mut().for_each(|v| v.2 = at(v.2));
        (out.stops, out.seconds, out.needs) = (stops, long, self.paces.least);
        out
    }
}

/// A place of a room and the looks from there.
struct Spot {
    at: u32,
    views: Vec<(f64, f64)>,
}

fn box2(l: &[Vec2]) -> (Vec2, Vec2) {
    l.iter().fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(a, b), p| {
        (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y)))
    })
}

impl Ground<'_> {
    /// Places of a room where somebody can stand.
    pub(super) fn places(&self, r: &Room) -> Vec<(u32, Vec3, f64)> {
        let Some(nav) = &self.nav else { return Vec::new() };
        let (lo, hi) = box2(&r.outline);
        let every = ((hi - lo).x.max((hi - lo).y) / 14.0).clamp(0.2, 2.0);
        let mut all = nav.over(|p| r.holds(p), r.z, lo, hi, every);
        all.retain(|p| p.2 >= 0.2);
        all
    }

    /// The best place of a room to look around: a long view, elbow room, and not a long walk.
    fn spot(&self, r: &Room, rooms: &[Room], cost: &[f32]) -> Option<Spot> {
        let inside = |p: Vec3| rooms.iter().any(|q| (q.z - r.z).abs() < 0.5 && q.holds(p.xy()));
        // Out of an open door there is only grass: a view ends where the rooms do.
        let view = |eye: Vec3, way: Vec3| {
            let long = self.solids.free(eye, way, LONG_VIEW);
            if inside(eye + way * (long - 0.4).max(0.0)) {
                return long;
            }
            let (mut a, mut b) = (0.0, long);
            for _ in 0..6 {
                let m = (a + b) / 2.0;
                *(if inside(eye + way * m) { &mut a } else { &mut b }) = m;
            }
            a
        };
        let turn = TAU / HEADINGS as f64;
        let mut best: Option<(f64, Spot)> = None;
        for (k, at, clear) in self.places(r) {
            let Some(walk) = cost.get(k as usize).filter(|c| c.is_finite()) else { continue };
            let eye = at + Vec3::Z * EYE_HEIGHT;
            let views: Vec<f64> = (0..HEADINGS).map(|i| view(eye, heading(i as f64 * turn))).collect();
            // As long as the shortest of three neighbouring directions: a slit is no view.
            let wide = |i: usize| [0, 1, HEADINGS - 1].iter().filter_map(|j| views.get((i + j) % HEADINGS)).fold(f64::INFINITY, |a, b| a.min(*b));
            let longest = |but: Option<usize>| {
                (0..HEADINGS)
                    .filter(|i| but.is_none_or(|b| wrap((*i as f64 - b as f64) * turn).abs() > 1.3))
                    .map(|i| (i, wide(i)))
                    .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
            };
            let one = longest(None);
            // A small room is seen from its door; nobody walks to the end of a store room.
            let lazy = if r.area < 7.0 { 0.9 } else { 0.12 };
            let score = one.1 + clear.min(1.2) * 1.5 - f64::from(*walk) * lazy;
            if best.as_ref().is_none_or(|b| score > b.0) {
                let mut list = vec![one];
                let two = longest(Some(one.0));
                if r.area > 9.0 && two.1 > 2.5 {
                    list.push(two);
                }
                best = Some((score, Spot { at: k, views: list.into_iter().map(|(i, l)| (i as f64 * turn, l)).collect() }));
            }
        }
        best.map(|b| b.1)
    }

    /// How much there is to see in a room: its best view from where there is most room to stand; large rooms show more, those of service less.
    fn interest(&self, r: &Room, worth: &Worth, fov: f64) -> f64 {
        let Some((_, at, _)) = self.places(r).into_iter().max_by(|a, b| a.2.total_cmp(&b.2)) else { return 0.0 };
        let view = |i: usize| Pose {
            eye: at + Vec3::Z * EYE_HEIGHT,
            azimuth: i as f64 * TAU / HEADINGS as f64,
            elevation: 0.12,
            distance: 3.0,
            fov,
            ..Pose::default()
        };
        (0..HEADINGS).step_by(2).map(|i| worth.picture(&view(i))).fold(0.0, f64::max) * r.area.max(0.0).sqrt() * super::part::appeal(r)
    }

    /// Where people come in: just inside a door that leads outside.
    fn entrance(&self, rooms: &[Room]) -> Option<(u32, f64)> {
        let nav = self.nav.as_ref()?;
        crate::walk::ways_in(&self.solids.doors, rooms).into_iter().find_map(|w| {
            let k = nav.nearest(w.at + Vec3::Z * EYE_HEIGHT, 0.6, 2.0)?;
            Some((k, w.azimuth))
        })
    }
}

/// A tour of the rooms, one after another through the doors, at eye height. It never hurries: see [`RoomTour::seconds`].
pub fn rooms_in_order(scene: &Scene, solids: &Solids, rooms: &[Room], o: &RoomTour) -> Result<Made, String> {
    let g = Ground::new(scene, solids);
    let all = walk(&g, rooms, o, None)?;
    let needs = all.paces.least;
    let Some(seconds) = o.seconds.filter(|s| s.is_finite() && *s < needs && o.order.is_empty()) else {
        return Ok(all.within(o.seconds.filter(|s| s.is_finite())));
    };
    let worth = Worth::new(solids, rooms);
    let fov = fov_of(o.lens.unwrap_or(WIDE));
    let seen = all.made.visits.iter().filter_map(|v| rooms.iter().find(|r| r.handle == v.1));
    let mut best: Vec<(f64, Handle)> = seen.map(|r| (g.interest(r, &worth, fov), r.handle)).collect();
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    let with = |n: usize| walk(&g, rooms, o, Some(&best.iter().take(n).map(|b| b.1).collect::<Vec<_>>()));
    // As many of the best rooms as there is time for, at least one.
    let mut way = with(1)?;
    let (mut few, mut many) = (1, if way.paces.least > seconds { 1 } else { best.len() });
    while many > few + 1 {
        let n = few.midpoint(many);
        match with(n)? {
            w if w.paces.least <= seconds => (way, few) = (w, n),
            _ => many = n,
        }
    }
    let made = way.within(Some(seconds));
    let gone = all.made.visits.iter().filter(|v| !made.visits.iter().any(|m| m.1 == v.1));
    let list: Vec<_> = gone.map(|v| (v.0.clone(), v.1, "There is no time for it: the camera would turn too fast.".to_string())).collect();
    Ok(Made { no_time: list.len(), left_out: list.into_iter().chain(all.made.left_out).collect(), needs, ..made })
}

/// The tour at its own pace; `only`: through no other rooms.
fn walk(g: &Ground, rooms: &[Room], o: &RoomTour, only: Option<&[Handle]>) -> Result<Way, String> {
    let fov = fov_of(o.lens.unwrap_or(WIDE));
    let pace = Pace { speed: o.speed.unwrap_or(WALK).clamp(0.1, 20.0), turn: TURN };
    let mut out = Made::default();
    let mut left: Vec<&Room> =
        if o.order.is_empty() { rooms.iter().collect() } else { o.order.iter().filter_map(|h| rooms.iter().find(|r| r.handle == *h)).collect() };
    if let Some(only) = only {
        left.retain(|r| only.contains(&r.handle));
    }
    if left.is_empty() {
        return Err("There are no rooms: a room is a floor with walls around it.".into());
    }
    let nav = g.nav.as_ref().ok_or("There is no floor to walk on.")?;
    let start = if o.order.is_empty() { g.entrance(rooms) } else { None };
    let (mut here, arrive) = match start {
        Some(s) => s,
        None => {
            // From the middle of the first room that has a place to stand.
            let first = left.iter().find_map(|r| g.places(r).into_iter().max_by(|a, b| a.2.total_cmp(&b.2)));
            (first.ok_or("There is no free place to stand in any room.")?.0, 0.0)
        }
    };
    let mut list: Vec<Sample> = Vec::new();
    let eye_of = |k: u32| nav.point(k).map(|p| p + Vec3::Z * EYE_HEIGHT);
    let pose = |eye: Vec3, (azimuth, long): (f64, f64)| Pose {
        eye,
        azimuth,
        elevation: if long > 4.0 { 0.05 } else { 0.12 },
        distance: 3.0,
        fov,
        ..Pose::default()
    };
    let mut now = pose(eye_of(here).ok_or("There is no floor to walk on.")?, (arrive, 5.0));
    if start.is_some() {
        look(&now, pace, 0.0, &mut list);
    }
    while !left.is_empty() {
        let (cost, _) = nav.reach(here, 0.12, None);
        let spots: Vec<Option<Spot>> = left.iter().map(|r| g.spot(r, rooms, &cost)).collect();
        let price = |s: &Spot| cost.get(s.at as usize).copied().unwrap_or(f32::INFINITY);
        let next = if o.order.is_empty() {
            let near = spots.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|s| (i, price(s)))).min_by(|a, b| a.1.total_cmp(&b.1));
            near.map(|n| n.0)
        } else {
            spots.iter().position(Option::is_some)
        };
        let Some(i) = next else { break };
        // Rooms asked for before it that cannot be reached.
        let skipped = if o.order.is_empty() { 0 } else { i };
        for r in left.drain(..skipped) {
            out.left_out.push((r.name.clone(), r.handle, "There is no way to it, or no free place to stand in it.".into()));
        }
        let room = left.remove(i - skipped);
        let Some(mut spot) = spots.into_iter().nth(i).flatten() else { break };
        let Some(line) = g.walk_between(here, spot.at) else { continue };
        let Some(eye) = line.last().copied() else { continue };
        // The look closest to the way it comes in goes first.
        let come = line.iter().rev().find(|p| (**p - eye).xy().len() > 0.6).map_or(now.azimuth, |p| {
            let d = eye - *p;
            d.x.atan2(d.y)
        });
        spot.views.sort_by(|a, b| wrap(a.0 - come).abs().total_cmp(&wrap(b.0 - come).abs()));
        for (n, v) in spot.views.iter().enumerate() {
            let to = pose(eye, *v);
            if n > 0 || line.len() < 3 {
                look(&to, pace, 0.4, &mut list);
            } else {
                travel(&line, &now, &to, pace, Leg::OnFoot, &mut list);
                look(&to, pace, 0.4, &mut list);
            }
            if n == 0 {
                out.visits.push((room.name.clone(), room.handle, list.last().map_or(0.0, |s| s.time)));
            }
            now = to;
        }
        here = spot.at;
    }
    let why = "There is no way to it on foot, or no free place to stand in it.";
    out.left_out.extend(left.iter().map(|r| (r.name.clone(), r.handle, why.to_string())));
    if out.visits.is_empty() {
        return Err("No room can be reached on foot: check that they have doors.".into());
    }
    if let Some(e) = o.eye {
        list.iter_mut().for_each(|s| s.pose.eye.z += e.clamp(0.3, 2.5) - EYE_HEIGHT);
    }
    out.stops = stops(&list, g.solids);
    Ok(Way { paces: Paces::new(out.stops.clone(), o.speed.is_some()), made: out })
}

/// A tour from one pose to the next, on foot through doors or around the building where the
/// straight way is closed. Also the number of each pose that could not be reached from the one
/// before it: there the way is straight, whatever is in it.
pub fn through(scene: &Scene, solids: &Solids, poses: &[Pose], speed: Option<f64>) -> (Vec<TourStop3d>, Vec<usize>) {
    let g = Ground::new(scene, solids);
    let pace = Pace { speed: speed.unwrap_or(WALK).clamp(0.1, 20.0), turn: TURN };
    let mut out: Vec<TourStop3d> = Vec::new();
    let mut blocked = Vec::new();
    let mut parts = Vec::new();
    for (i, (a, b)) in poses.iter().zip(poses.iter().skip(1)).enumerate() {
        let (leg, line) = g.between(a.eye, b.eye).unwrap_or_else(|| {
            blocked.push(i + 1);
            (Leg::Straight, vec![a.eye, b.eye])
        });
        let mut list = Vec::new();
        travel(&line, a, b, pace, leg, &mut list);
        look(b, pace, 0.0, &mut list);
        let mut part = stops(&list, solids);
        // At rest at every camera: what comes after cannot bend the way to it.
        if let Some(l) = part.last_mut() {
            l.pause = 0.6;
        }
        parts.push(part);
    }
    for p in parts {
        // The last stop of a part is the first one of the next.
        let pause = out.pop().map_or(0.0, |s| s.pause);
        let from = out.len();
        out.extend(p);
        if let Some(s) = out.get_mut(from) {
            s.pause += pause;
        }
    }
    (out, blocked)
}

/// The box around the building itself, without what grows and stands around it.
pub fn building(scene: &Scene) -> Option<(Vec3, Vec3)> {
    let own =
        |c: Category3d| !matches!(c, Category3d::Vegetation | Category3d::Site | Category3d::Vehicle | Category3d::Decoration | Category3d::Generic);
    let of = |keep: &dyn Fn(Category3d) -> bool| {
        let mut b: Option<(Vec3, Vec3)> = None;
        for n in scene.nodes.iter().filter(|n| keep(n.category)) {
            let Some(m) = scene.meshes.get(n.mesh as usize) else { continue };
            for [x, y, z] in &m.positions {
                let p = n.transform.apply(Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z)));
                if p.is_finite() {
                    let (a, c) = b.unwrap_or((p, p));
                    b = Some((Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(c.x.max(p.x), c.y.max(p.y), c.z.max(p.z))));
                }
            }
        }
        b
    };
    of(&own).or_else(|| of(&|_| true))
}
