//! Walking inside the model: the rooms, where a person comes in and what stops them.
//!
//! Walls, windows and railings stop a walker, who slides along them: going through a wall loses
//! people, and an empty grey picture says nothing. Doors let everybody through, open or closed:
//! closed ones open ahead of whoever comes ([`crate::hands3d`]).
//! Once it is known where one can stand ([`go`]), furniture is walked round as well, stairs are
//! climbed and nobody falls. Until then rays tell what is in the way.

mod aim;
mod go;
mod plan;

use bidcad_engine::doc::{Category3d, Drawing, EntityKind, Handle, Model3d, OpeningKind, Shape3d};
use bidcad_engine::geom::{PolyVertex, Vec2, Vec3, point_in_polygon};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, map};
use bidcad_render_gpu::view3d::{EYE_HEIGHT, Hit, Pose3d, Ray};
use bidcad_scene::walk::{self, ways_in};

use crate::view3d::{Host3d, level};

pub(crate) use go::Walk;

/// Closest a walker comes to a wall, metres.
const BODY: f64 = 0.3;
/// Free space wanted around somebody who comes in, metres.
const ELBOW: f64 = 0.35;
/// Heights above the floor at which something is in the way, metres.
const KNEE: f64 = 0.5;
/// Farther views count no more, metres.
const LONG_VIEW: f64 = 12.0;
/// A rug is this thick at most, metres.
const RUG: f64 = 0.08;
/// Directions looked in from a place.
const HEADINGS: usize = 24;
/// Places tried along each side of a room.
const PLACES: usize = 6;
/// Half the short side of the picture as somebody sees it who walks, lying and upright, and the
/// most and least of the long side (tangents): in a low picture of the usual lens there is no
/// floor to click.
const LENS: (f64, f64) = (0.5, 0.42);
const LENS_RANGE: (f64, f64) = (0.483, 0.9);
/// The floor before a wall shows this far under the middle of the picture (1 is its edge), as long
/// as nobody has to look down more, or less, than this (radians).
const FLOOR_AT: f64 = 0.25;
const NOD_DOWN: (f64, f64) = (0.1, 0.28);
/// Something low, like a sofa, shortens a view to what lies this far behind it, metres.
const OVER_LOW: f64 = 1.5;
/// Where the floor ends before this, there is not much to see that way, metres.
const FLOOR_AHEAD: f64 = 3.0;
/// A floor open to the sky with a room this far under it is a roof, metres.
const STOREY: f64 = 1.8;
/// Looking for an open place around what is shown: rings this far apart, how many, and the view
/// wanted there, metres.
const RING_STEP: f64 = 3.0;
const RINGS: u32 = 20;
const OPEN_VIEW: f64 = 5.0;
/// Openings with a sill this low let people through, metres.
const STEP_OVER: f64 = 0.4;

/// A floor of the model, in metres.
pub(crate) struct Room {
    pub handle: Handle,
    pub name: String,
    pub area: f64,
    outline: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
    z: f64,
}

/// Where to stand and which way to look (azimuth).
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: Vec3,
    azimuth: f64,
    indoors: bool,
}

fn outline(path: &[PolyVertex], m: &Model3d, metres: f64) -> Vec<Vec2> {
    path.iter().map(|v| m.placement.apply(Vec3::new(v.p.x, v.p.y, 0.0)) * metres).map(|q| Vec2::new(q.x, q.y)).collect()
}

fn area(q: &[Vec2]) -> f64 {
    let next = q.iter().cycle().skip(1);
    (q.iter().zip(next).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0).abs()
}

fn models(d: &Drawing) -> impl Iterator<Item = (Handle, &Model3d)> {
    d.model.iter().filter_map(|e| match &e.kind {
        EntityKind::Model3d(m) => Some((e.handle, &**m)),
        _ => None,
    })
}

/// The rooms of a drawing, the largest first.
pub(crate) fn rooms(d: &Drawing, metres: f64) -> Vec<Room> {
    let mut out: Vec<Room> = models(d)
        .filter(|(_, m)| m.category == Category3d::Floor)
        .filter_map(|(handle, m)| {
            let Shape3d::Slab { profile, .. } = &m.shape else { return None };
            let holes: Vec<Vec<Vec2>> = profile.holes.iter().map(|h| outline(h, m, metres)).collect();
            let r = Room {
                handle,
                name: m.info.get("room").map_or(m.name.as_str(), String::as_str).trim().chars().take(120).collect(),
                area: 0.0,
                outline: outline(&profile.outer, m, metres),
                holes,
                z: m.placement.apply(Vec3::ZERO).z * metres,
            };
            let size = area(&r.outline) - r.holes.iter().map(|h| area(h)).sum::<f64>();
            (size > 0.5 && size.is_finite() && r.z.is_finite()).then_some(Room { area: size, ..r })
        })
        .collect();
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    out.truncate(p::MAX_ROOMS_3D);
    out
}

impl Room {
    fn holds(&self, q: Vec2) -> bool {
        point_in_polygon(&self.outline, q) && !self.holes.iter().any(|h| point_in_polygon(h, q))
    }

    /// Places all over the room.
    fn places(&self) -> Vec<Vec2> {
        let (mut lo, mut hi) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
        for q in &self.outline {
            (lo.x, lo.y) = (lo.x.min(q.x), lo.y.min(q.y));
            (hi.x, hi.y) = (hi.x.max(q.x), hi.y.max(q.y));
        }
        let share = |i: usize| (i as f64 + 0.5) / PLACES as f64;
        (0..PLACES * PLACES)
            .map(|i| Vec2::new(lo.x + (hi.x - lo.x) * share(i % PLACES), lo.y + (hi.y - lo.y) * share(i / PLACES)))
            .filter(|q| self.holds(*q))
            .collect()
    }
}

/// A level direction by its azimuth.
fn heading(azimuth: f64) -> Vec3 {
    Vec3::new(azimuth.sin(), azimuth.cos(), 0.0)
}

/// Whether a point of a wall lies in one of its doors (or in a hole one can walk through).
fn in_door(m: &Model3d, metres: f64, at: Vec3) -> bool {
    let Shape3d::Wall { path, closed, openings, .. } = &m.shape else { return false };
    let (line, at) = (outline(path, m, metres), Vec2::new(at.x, at.y));
    let ends = line.iter().skip(1).chain(if *closed { line.first() } else { None });
    let (mut run, mut best) = (0.0, (f64::INFINITY, 0.0));
    for (a, b) in line.iter().zip(ends) {
        let (d, l) = (*b - *a, a.dist(*b));
        let t = if l > 1e-9 { ((at - *a).dot(d) / l).clamp(0.0, l) } else { 0.0 };
        let off = (*a + d * (t / l.max(1e-9))).dist(at);
        if off < best.0 {
            best = (off, run + t);
        }
        run += l;
    }
    openings.iter().any(|o| {
        let passable = o.kind == OpeningKind::Hole || o.kind.is_door();
        let (from, to) = (o.offset * metres, (o.offset + o.width) * metres);
        passable && o.sill * metres <= STEP_OVER && (from - 0.03..=to + 0.03).contains(&best.1)
    })
}

impl Host3d {
    /// `view3d.rooms`.
    pub fn rooms(&self, d: &Drawing) -> p::Rooms3d {
        let room = |r: Room| p::Room3d { handle: map::hex(r.handle), name: r.name, area: r.area };
        p::Rooms3d { rooms: rooms(d, self.metres).into_iter().map(room).collect() }
    }

    fn free_way(&self, origin: Vec3, dir: Vec3) -> f64 {
        self.view.pick_ray(Ray { origin, dir }).map_or(f64::INFINITY, |h| h.distance)
    }

    /// How far one sees from `eye` that way, and the way a floor `KNEE` lower down is free.
    fn long_view(&self, eye: Vec3, low: f64, azimuth: f64) -> (f64, f64) {
        let (far, near) = (self.free_way(eye, heading(azimuth)), self.free_way(eye - Vec3::Z * low, heading(azimuth)));
        (far.min(near + OVER_LOW).min(LONG_VIEW), near)
    }

    /// Whether there is something to stand on so far from an eye that way.
    fn floor_ahead(&self, eye: Vec3, azimuth: f64, metres: f64) -> bool {
        self.free_way(eye + heading(azimuth) * metres, -Vec3::Z) < EYE_HEIGHT + STEP_OVER
    }

    /// The same as `long_view` for somebody who stands on a floor: nobody is made to look over its edge.
    fn view_over_floor(&self, eye: Vec3, azimuth: f64) -> (f64, f64) {
        let (far, near) = self.long_view(eye, EYE_HEIGHT - KNEE, azimuth);
        let ends = far > FLOOR_AHEAD && !self.floor_ahead(eye, azimuth, FLOOR_AHEAD);
        (if ends { FLOOR_AHEAD } else { far }, near)
    }

    /// Whether a floor is the roof of a room: nothing over it nor around it, and rooms below.
    fn is_roof(&self, r: &Room, at: Vec2, rooms: &[Room]) -> bool {
        let eye = Vec3::new(at.x, at.y, r.z + EYE_HEIGHT);
        let turn = std::f64::consts::TAU / HEADINGS as f64;
        rooms.iter().any(|l| l.z < r.z - STOREY && l.holds(at))
            && self.free_way(eye, Vec3::Z).is_infinite()
            && (0..HEADINGS).filter(|i| self.free_way(eye, heading(*i as f64 * turn)) > LONG_VIEW).count() * 2 > HEADINGS
    }

    /// Look the way `azimuth` from where one stands so that there is floor in the picture, whatever
    /// its shape.
    fn look_in(&mut self, azimuth: f64) {
        let c = self.view.camera();
        let (w, h) = (c.canvas().css_width.max(1.0), c.canvas().css_height.max(1.0));
        let long = (if w >= h { LENS.0 * w / h } else { LENS.1 * h / w }).clamp(LENS_RANGE.0, LENS_RANGE.1);
        let tall = if w >= h { long * h / w } else { long };
        let wall = self.long_view(c.eye(), EYE_HEIGHT - KNEE, azimuth).0.max(0.5);
        // To the end of the floor, where one is drawn.
        let floor = (1..=LONG_VIEW as u32).take_while(|m| self.floor_ahead(c.eye(), azimuth, f64::from(*m))).last();
        let far = floor.map_or(wall, |m| wall.min(f64::from(m) + 1.0));
        let down = (EYE_HEIGHT / far).atan() - (FLOOR_AT * tall).atan();
        let pose = Pose3d { azimuth, fov: 2.0 * long.atan(), ..c.pose() };
        let eye = c.eye();
        let c = self.view.camera_mut();
        c.set_pose(pose);
        c.stand(eye - Vec3::Z * EYE_HEIGHT);
        c.look(0.0, -down.clamp(NOD_DOWN.0, NOD_DOWN.1));
    }

    /// The best place of a room to stand in: the longest view, with elbow room.
    fn spot(&self, r: &Room) -> Option<Spot> {
        let mut best: Option<(f64, Spot)> = None;
        for q in r.places() {
            let eye = Vec3::new(q.x, q.y, r.z + EYE_HEIGHT);
            let Some(floor) = self.view.pick_ray(Ray { origin: eye, dir: -Vec3::Z }) else { continue };
            // On a table, or in a pool.
            if (floor.point.z - r.z).abs() > RUG {
                continue;
            }
            let above = self.free_way(eye, Vec3::Z);
            let turn = std::f64::consts::TAU / HEADINGS as f64;
            let (views, low): (Vec<f64>, Vec<f64>) = (0..HEADINGS).map(|i| self.view_over_floor(eye, i as f64 * turn)).unzip();
            let room = views.iter().chain(&low).copied().fold(f64::INFINITY, f64::min);
            if room < ELBOW || above < 0.2 {
                continue;
            }
            // The view is as long as the shortest of three neighbouring directions, so that a
            // slit between two things does not count.
            let around = |i: usize| views.get(i % HEADINGS).copied().unwrap_or(0.0);
            let long = (0..HEADINGS)
                .map(|i| (i, around(i).min(around(i + 1)).min(around(i + HEADINGS - 1))))
                .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
            let score = long.1 + room.min(1.2) * 1.5;
            if best.is_none_or(|b| score > b.0) {
                let at = Vec3::new(q.x, q.y, r.z);
                best = Some((score, Spot { at, azimuth: long.0 as f64 * turn, indoors: above < 8.0 }));
            }
        }
        best.map(|b| b.1)
    }

    /// Just inside the main door, looking into the room.
    fn inside_door(&self, d: &Drawing) -> Option<Spot> {
        let turn = std::f64::consts::TAU / HEADINGS as f64;
        for w in ways_in(&bidcad_scene::walk::doors(d), &bidcad_scene::tour::rooms(d)).into_iter().take(6) {
            for step in [0.0, 0.5] {
                let at = w.at + heading(w.azimuth) * step;
                let eye = at + Vec3::Z * EYE_HEIGHT;
                let floor = self.view.pick_ray(Ray { origin: eye, dir: -Vec3::Z });
                if floor.is_none_or(|f| (f.point.z - at.z).abs() > RUG) {
                    continue;
                }
                let away = |i: usize| w.azimuth + (i as f64 - HEADINGS as f64 / 2.0) * turn;
                let views: Vec<f64> = (0..=HEADINGS).map(|i| self.view_over_floor(eye, away(i)).0).collect();
                if views.iter().copied().fold(f64::INFINITY, f64::min) < ELBOW * 0.7 {
                    continue;
                }
                let around = |i: usize| (i.saturating_sub(1)..=i + 1).filter_map(|j| views.get(j)).copied().fold(f64::INFINITY, f64::min);
                // Into the room, as long as there is something to see there.
                let best = (HEADINGS / 6..=HEADINGS - HEADINGS / 6)
                    .map(|i| (i, around(i)))
                    .filter(|v| v.1 >= 2.0)
                    .map(|(i, long)| (i, long.min(7.0) + (away(i) - w.azimuth).cos() * 3.0))
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, _)) = best {
                    return Some(Spot { at, azimuth: away(i), indoors: true });
                }
            }
        }
        None
    }

    /// The room in the middle of the picture, when it fills a good part of it.
    fn looked_at<'a>(&self, rooms: &'a [Room]) -> Option<&'a Room> {
        let c = self.view.camera().canvas();
        let ray = self.view.ray([c.css_width / 2.0, c.css_height / 2.0]);
        // A roof hides the rooms under it: nobody looks at them.
        let seen = self.view.pick_ray(ray)?.point.z;
        rooms
            .iter()
            .filter_map(|r| {
                let t = (r.z - ray.origin.z) / ray.dir.z;
                let at = ray.origin + ray.dir * t;
                (t.is_finite() && t > 0.0 && (-0.3..2.0).contains(&(seen - r.z)) && r.holds(at.xy())).then_some((t, at, r))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|(_, at, r)| {
                let camera = self.view.camera();
                r.area.sqrt() / camera.pixel_size(camera.depth(*at)) > c.css_width.min(c.css_height) * 0.3
            })
            .filter(|(_, at, r)| !self.is_roof(r, at.xy(), rooms))
            .map(|found| found.2)
    }

    /// Go inside: to `room` (a handle), else to the room looked at, else just behind the main door,
    /// else to the largest room with a roof over it. Without rooms, stand in front of what is shown.
    pub fn start_walking(&mut self, d: &Drawing, room: Option<&str>) -> Result<(), ErrorInfo> {
        // Walls and furniture decide where one can stand.
        self.complete();
        if self.walking && room.is_none() {
            return Ok(());
        }
        let list = rooms(d, self.metres);
        let spot = match room {
            Some(h) => {
                let refused = |m: &str| ErrorInfo::new(ErrorCode::BadParams, m);
                let r = list.iter().find(|r| map::hex(r.handle).eq_ignore_ascii_case(h.trim())).ok_or_else(|| refused("There is no such room."))?;
                Some(self.spot(r).ok_or_else(|| refused("There is no free place to stand in this room."))?)
            }
            None => self.looked_at(&list).and_then(|r| self.spot(r)).or_else(|| self.inside_door(d)).or_else(|| {
                let mut outside = None;
                for r in &list {
                    match self.spot(r) {
                        Some(s) if s.indoors => return Some(s),
                        s => outside = outside.or(s),
                    }
                }
                outside
            }),
        };
        if !self.walking {
            self.before = Some(self.view.camera().pose());
        }
        self.walk.stop();
        match spot {
            Some(s) => {
                let pose = Pose3d { azimuth: s.azimuth, ..self.view.camera().pose() };
                self.view.camera_mut().set_pose(pose);
                self.view.camera_mut().stand(s.at);
            }
            None => self.stand_in_front(d),
        }
        self.look_in(self.view.camera().pose().azimuth);
        // Eyes of another height than the camera's own.
        let pose = self.view.camera().pose();
        self.view.camera_mut().set_pose(Pose3d { target: pose.target + Vec3::Z * (self.walk.eyes - EYE_HEIGHT), ..pose });
        (self.walking, self.held, self.running) = (true, 0, false);
        Ok(())
    }

    /// An open place near `at`, under the sky and not in a wall: looking the way `azimuth` when there
    /// is something to see, else where one sees far. Buildings without rooms are hollow, and dark inside.
    fn outdoors(&self, at: Vec3, level: f64, azimuth: f64) -> Option<Spot> {
        let turn = std::f64::consts::TAU / HEADINGS as f64;
        let mut best: Option<(f64, Spot)> = None;
        for ring in 0..=RINGS {
            let n = if ring == 0 { 1 } else { 12 };
            for i in 0..n {
                let q = at + heading(std::f64::consts::TAU * f64::from(i) / f64::from(n)) * (f64::from(ring) * RING_STEP);
                let above = Vec3::new(q.x, q.y, level + EYE_HEIGHT);
                let z = self.view.pick_ray(Ray { origin: above, dir: -Vec3::Z }).filter(|h| h.distance < 4.0).map_or(level, |h| h.point.z);
                let eye = Vec3::new(q.x, q.y, z + EYE_HEIGHT);
                if self.free_way(eye, Vec3::Z).is_finite() {
                    continue;
                }
                let (views, low): (Vec<f64>, Vec<f64>) =
                    (0..HEADINGS).map(|i| self.long_view(eye, EYE_HEIGHT - KNEE, azimuth + i as f64 * turn)).unzip();
                if views.iter().chain(&low).any(|v| *v < 1.0) {
                    continue;
                }
                let around = |i: usize| views.get(i % HEADINGS).copied().unwrap_or(0.0);
                let long = |i: usize| around(i).min(around(i + 1)).min(around(i + HEADINGS - 1));
                let worth = |i: usize| long(i) + (i as f64 * turn).cos() * 3.0;
                let i = if long(0) >= FLOOR_AHEAD { 0 } else { (0..HEADINGS).max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(0) };
                if best.is_none_or(|b| worth(i) > b.0) {
                    best = Some((worth(i), Spot { at: eye - Vec3::Z * EYE_HEIGHT, azimuth: azimuth + i as f64 * turn, indoors: false }));
                }
            }
            if best.is_some_and(|b| b.0 >= OPEN_VIEW) {
                break;
            }
        }
        best.map(|b| b.1)
    }

    /// Stand on the floor in front of what is shown, looking the same way.
    fn stand_in_front(&mut self, d: &Drawing) {
        let c = self.view.camera();
        let (eye, target) = (c.eye(), c.pose().target);
        let back = eye - target;
        // From far away or above, a few steps back from what the view looks at.
        let away = back.x.hypot(back.y);
        let at = if away > 1e-6 { target + Vec3::new(back.x, back.y, 0.0) * (away.min(12.0) / away) } else { target };
        let level = level(d).elevation * self.metres;
        if let Some(s) = self.outdoors(at, level, self.view.camera().pose().azimuth) {
            let pose = Pose3d { azimuth: s.azimuth, ..self.view.camera().pose() };
            self.view.camera_mut().set_pose(pose);
            return self.view.camera_mut().stand(s.at);
        }
        let above = Vec3::new(at.x, at.y, level + EYE_HEIGHT);
        let floor = self.view.pick_ray(Ray { origin: above, dir: -Vec3::Z }).filter(|h| h.distance < 4.0).map_or(level, |h| h.point.z);
        self.view.camera_mut().stand(Vec3::new(at.x, at.y, floor));
    }

    /// The first thing that stops a walker going in direction `dir` within `reach`.
    fn wall(&self, eye: Vec3, dir: Vec3, reach: f64) -> Option<Hit> {
        let doc = self.document()?;
        let stops = |h: &Hit| {
            use Category3d as C;
            let what = self.view.scene().nodes.get(h.node).map(|n| n.category);
            let solid = matches!(what, Some(C::Wall | C::Window | C::Railing | C::Structure | C::Roof));
            // A step, or the edge of a slab, is climbed.
            solid
                && h.normal.z.abs() < 0.7
                && !doc.entity(h.handle).is_some_and(|e| matches!(&e.kind, EntityKind::Model3d(m) if in_door(m, self.metres, h.point)))
        };
        let eyes = self.walk.eyes;
        [KNEE.min(eyes), (eyes - 0.2).max(0.1)]
            .into_iter()
            .flat_map(|z| self.view.pick_through(Ray { origin: Vec3::new(eye.x, eye.y, eye.z - eyes + z), dir }, 8))
            .filter(|h| h.distance < reach && stops(h))
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// How much of the level step `v` walls allow.
    fn allowed(&self, eye: Vec3, v: Vec3) -> Vec3 {
        let (whole, mut v) = (v, v);
        // Along a first wall, then along the second one of a corner.
        for _ in 0..3 {
            let l = v.len();
            if l < 1e-9 {
                return Vec3::ZERO;
            }
            let dir = v * (1.0 / l);
            let side = |a: f64| Vec3::new(dir.x * a.cos() - dir.y * a.sin(), dir.x * a.sin() + dir.y * a.cos(), 0.0);
            let hit = [0.0, 0.7, -0.7]
                .into_iter()
                .filter_map(|a| self.wall(eye, side(a), l + BODY))
                // Going away from it, or along it, is free.
                .find(|h| v.dot(h.normal) < -1e-6 * l);
            let Some(h) = hit else { return walk::worth(v.xy(), whole.xy()).to3(v.z) };
            let n = Vec3::new(h.normal.x, h.normal.y, 0.0).normalized();
            v = v - n * v.dot(n);
        }
        Vec3::ZERO
    }
}

#[cfg(test)]
#[path = "walk3d/tests.rs"]
mod tests;
