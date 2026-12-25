//! One flight in one take, as a small drone films a house: down from outside to the way in, through
//! the middle of the doors and the largest rooms, out into the garden and a look back.
//!
//! The way is one smooth line with an even speed. The camera looks where it will be a moment
//! later, turns without haste and keeps the horizon level.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use bidcad_doc::{Handle, OpeningKind, TourStop3d};
use bidcad_geom::{Vec2, Vec3, work};

use super::ready::building;
use super::route::Ground;
use super::seen::Worth;
use super::solid::crossing;
use super::{EYE_HEIGHT, Motion, Pose, Room, Solids, fov_of, heading, lens_of, wrap};
use crate::Scene;
use crate::walk::ways_in;

/// The way through a door and a room, over the floor, metres.
const INDOORS: f64 = 1.5;
/// Where a flight begins and ends outside, over the floor of the way in, metres.
const HIGH: f64 = 4.6;
/// Steps of the way, metres.
const STEP: f64 = 0.2;
/// Steps in time, seconds.
const DT: f64 = 0.05;
/// Time between two keys, seconds, while they are not too many.
const KEY: f64 = 0.5;
const MOST_KEYS: usize = 240;
/// A drone goes so fast outside and in the rooms when nobody hurries it, metres a second.
const FASTEST: (f64, f64) = (4.0, 2.0);
/// The camera turns no faster when nobody hurries it, radians a second.
const TURN: f64 = 0.6;
/// How much of its turn it leans when it may.
const LEAN: f64 = 0.16;
/// Room kept from everything, metres.
const KEEP: f64 = 0.32;
/// It likes to have so much of it, metres.
const ROOM: f64 = 1.2;
const EAST: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
const NORTH: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
const LONG: &str = "The way is too long for the time.";
/// Most squares of a storey that are looked at.
const MOST_SQUARES: f64 = 60_000.0;

/// Where a flight begins, passes or ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Outside,
    Room(Handle),
    /// Metres.
    At(Vec3),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// From above and up again.
    #[default]
    Drone,
    /// At the height of the eyes of somebody walking, level.
    Walk,
}

/// What is asked for.
#[derive(Clone, Debug, Default)]
pub struct Flight {
    /// `None`: outside.
    pub from: Option<Place>,
    pub through: Vec<Place>,
    /// `None`: outside again when there is a way out, else the end of the largest room.
    pub to: Option<Place>,
    pub seconds: f64,
    /// How high it is outside (drone) or the eyes are (walk), metres over the floor.
    pub height: Option<f64>,
    /// Millimetres.
    pub lens: Option<f64>,
    /// How far it may lean into its turns, degrees; 0: the horizon stays level.
    pub lean: f64,
    pub style: Style,
}

/// A flight that was found.
#[derive(Clone, Debug, Default)]
pub struct Flown {
    pub stops: Vec<TourStop3d>,
    /// The rooms it sees from inside, in order.
    pub rooms: Vec<(String, Handle)>,
    /// From the first door to the last one, seconds.
    pub indoors: Option<(f64, f64)>,
    /// How long it takes when nobody hurries it, seconds.
    pub calm: f64,
    /// It ends outside.
    pub out: bool,
    /// When there is nearly nothing to see outside: from, to, seconds.
    pub bare: Vec<(f64, f64)>,
}

/// Where a storey is free to fly at one height.
struct Air {
    lo: Vec2,
    cell: f64,
    wide: usize,
    deep: usize,
    /// How far each square is from what stands there, metres.
    clear: Vec<f32>,
    /// Of the camera.
    z: f64,
}

const SIDES: [(i64, i64, f64); 8] = [
    (1, 0, 1.0),
    (-1, 0, 1.0),
    (0, 1, 1.0),
    (0, -1, 1.0),
    (1, 1, std::f64::consts::SQRT_2),
    (-1, 1, std::f64::consts::SQRT_2),
    (1, -1, std::f64::consts::SQRT_2),
    (-1, -1, std::f64::consts::SQRT_2),
];

impl Air {
    fn new(solids: &Solids, rooms: &[&Room], high: f64) -> Option<Air> {
        let floor = rooms.first()?.z;
        let (lo, hi) = rooms
            .iter()
            .flat_map(|r| &r.outline)
            .fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(a, b), p| {
                (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y)))
            });
        let (lo, hi) = (lo - Vec2::new(0.6, 0.6), hi + Vec2::new(0.6, 0.6));
        let size = hi - lo;
        if !(size.x.is_finite() && size.y.is_finite() && size.x > 0.0 && size.y > 0.0) {
            return None;
        }
        let cell = (size.x * size.y / MOST_SQUARES).sqrt().max(0.12);
        let (wide, deep) = ((size.x / cell).ceil().max(1.0) as usize, (size.y / cell).ceil().max(1.0) as usize);
        let mut air = Air { lo, cell, wide, deep, clear: vec![0.0; wide.checked_mul(deep)?], z: floor + high };
        // Floors, and the doors between them.
        let near = |p: Vec2| {
            const OFF: [(f64, f64); 5] = [(0.0, 0.0), (0.18, 0.0), (-0.18, 0.0), (0.0, 0.18), (0.0, -0.18)];
            OFF.iter().any(|(x, y)| rooms.iter().any(|r| r.holds(p + Vec2::new(*x, *y))))
                || solids.doors.iter().filter(|d| (d.at.z - floor).abs() < 0.6).any(|d| {
                    let v = p - d.at.xy();
                    v.dot(d.along).abs() < d.width / 2.0 && v.dot(d.along.perp()).abs() < d.thickness / 2.0 + 0.4
                })
        };
        let half = cell / 2.0 + 0.01;
        for i in 0..air.clear.len() {
            if i % wide == 0 && work::stop(0.0) {
                return None;
            }
            let p = air.middle(i);
            if !near(p) {
                continue;
            }
            let hit = |from: Vec3, dir: Vec3, far: f64| solids.sight(from, dir, far).is_some();
            // Most of the air of a room has nothing in it.
            let r = Vec3::new(half, half, 0.3);
            if solids.empty(p.to3(air.z) - r, p.to3(air.z) + r) {
                if let Some(c) = air.clear.get_mut(i) {
                    *c = 1e3;
                }
                continue;
            }
            let blocked = hit(p.to3(air.z - 0.3), Vec3::Z, 0.6)
                || [-0.26, 0.0, 0.26].iter().any(|dz| {
                    let q = p.to3(air.z + dz);
                    hit(q - EAST * half, EAST, half * 2.0) || hit(q - NORTH * half, NORTH, half * 2.0)
                });
            if !blocked && let Some(c) = air.clear.get_mut(i) {
                *c = 1e3;
            }
        }
        air.measure();
        Some(air)
    }

    /// How far every free square is from the next one that is not.
    fn measure(&mut self) {
        let (w, d) = (self.wide as i64, self.deep as i64);
        let cell = self.cell as f32;
        let mut pass = |order: &mut dyn Iterator<Item = (i64, i64)>, beside: [(i64, i64, f32); 4]| {
            for (x, y) in order {
                let mut best = self.clear.get((y * w + x) as usize).copied().unwrap_or(0.0);
                for (dx, dy, long) in beside {
                    let (a, b) = (x + dx, y + dy);
                    let there = if a < 0 || b < 0 || a >= w || b >= d { 0.0 } else { self.clear.get((b * w + a) as usize).copied().unwrap_or(0.0) };
                    best = best.min(there + long * cell);
                }
                if let Some(c) = self.clear.get_mut((y * w + x) as usize) {
                    *c = best;
                }
            }
        };
        const R: f32 = std::f32::consts::SQRT_2;
        pass(&mut (0..d).flat_map(|y| (0..w).map(move |x| (x, y))), [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, R), (1, -1, R)]);
        pass(&mut (0..d).rev().flat_map(|y| (0..w).rev().map(move |x| (x, y))), [(1, 0, 1.0), (0, 1, 1.0), (1, 1, R), (-1, 1, R)]);
    }

    fn middle(&self, i: usize) -> Vec2 {
        self.lo + Vec2::new((i % self.wide) as f64 + 0.5, (i / self.wide) as f64 + 0.5) * self.cell
    }

    fn index(&self, p: Vec2) -> Option<usize> {
        let q = (p - self.lo) * (1.0 / self.cell);
        (q.x >= 0.0 && q.y >= 0.0 && q.x < self.wide as f64 && q.y < self.deep as f64).then(|| q.y as usize * self.wide + q.x as usize)
    }

    fn room_at(&self, p: Vec2) -> f64 {
        self.index(p).and_then(|i| self.clear.get(i)).map_or(0.0, |c| f64::from(*c))
    }

    /// The free square nearest to `p`.
    fn free_near(&self, p: Vec2, narrow: f64) -> Option<usize> {
        let far = (1.2 / self.cell).ceil() as i64;
        let q = (p - self.lo) * (1.0 / self.cell);
        let (x, y) = (q.x.floor() as i64, q.y.floor() as i64);
        (-far..=far)
            .flat_map(|dy| (-far..=far).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| (0..self.wide as i64).contains(&(x + dx)) && (0..self.deep as i64).contains(&(y + dy)))
            .map(|(dx, dy)| (dx * dx + dy * dy, ((y + dy) * self.wide as i64 + x + dx) as usize))
            .filter(|(_, i)| self.clear.get(*i).is_some_and(|c| f64::from(*c) >= narrow))
            .min()
            .map(|b| b.1)
    }

    /// The best free square of a room by `score` of its middle and the room around it.
    fn best(&self, r: &Room, score: &dyn Fn(Vec2, f64) -> f64) -> Option<Vec2> {
        let mut best: Option<(f64, Vec2)> = None;
        for (i, c) in self.clear.iter().enumerate().filter(|(_, c)| **c >= 0.3) {
            let p = self.middle(i);
            let v = score(p, f64::from(*c));
            if best.is_none_or(|b| v > b.0) && r.holds(p) {
                best = Some((v, p));
            }
        }
        best.map(|b| b.1)
    }

    /// The straightest free way, away from walls where there is room.
    fn way(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec3>> {
        [0.36, 0.28, 0.2].into_iter().find_map(|narrow| self.way_over(from, to, narrow))
    }

    fn way_over(&self, from: Vec2, to: Vec2, narrow: f64) -> Option<Vec<Vec3>> {
        let (start, end) = (self.free_near(from, narrow)?, self.free_near(to, narrow)?);
        let mut cost = vec![u32::MAX; self.clear.len()];
        let mut back = vec![usize::MAX; self.clear.len()];
        let mut heap = BinaryHeap::new();
        *cost.get_mut(start)? = 0;
        heap.push(Reverse((0u32, start)));
        while let Some(Reverse((so_far, at))) = heap.pop() {
            if at == end {
                break;
            }
            if cost.get(at).is_none_or(|c| so_far > *c) {
                continue;
            }
            let (x, y) = ((at % self.wide) as i64, (at / self.wide) as i64);
            for (dx, dy, long) in SIDES {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= self.wide as i64 || b >= self.deep as i64 {
                    continue;
                }
                let n = b as usize * self.wide + a as usize;
                let Some(room) = self.clear.get(n).map(|c| f64::from(*c)).filter(|c| *c >= narrow) else { continue };
                // Millimetres; beside a wall they count three times: what is close fills the picture.
                let c = so_far.saturating_add((long * self.cell * 1000.0 * (1.0 + 2.0 * (1.0 - room / ROOM).max(0.0))) as u32);
                if let Some(old) = cost.get_mut(n)
                    && c < *old
                {
                    *old = c;
                    if let Some(b) = back.get_mut(n) {
                        *b = at;
                    }
                    heap.push(Reverse((c, n)));
                }
            }
        }
        cost.get(end).filter(|c| **c < u32::MAX)?;
        let mut line = Vec::new();
        let mut at = end;
        while at != usize::MAX && line.len() <= self.clear.len() {
            line.push(self.middle(at));
            at = back.get(at).copied().unwrap_or(usize::MAX);
        }
        line.reverse();
        Some(self.pulled(&line).into_iter().map(|p| p.to3(self.z)).collect())
    }

    /// The same way with its corners taken off where a straight line has as much room.
    fn pulled(&self, line: &[Vec2]) -> Vec<Vec2> {
        let room: Vec<f64> = line.iter().map(|p| self.room_at(*p)).collect();
        let mut out: Vec<Vec2> = line.first().copied().into_iter().collect();
        let mut i = 0;
        while i + 1 < line.len() {
            let Some(a) = line.get(i).copied() else { break };
            let mut next = i + 1;
            let mut least = f64::INFINITY;
            for j in i + 1..line.len() {
                let (Some(b), Some(r)) = (line.get(j).copied(), room.get(j)) else { break };
                least = least.min(*r);
                let n = ((b - a).len() / (self.cell * 0.7)).ceil().max(1.0) as usize;
                let want = least.min(0.8) - 0.02;
                if (0..=n).all(|k| self.room_at(a + (b - a) * (k as f64 / n as f64)) >= want) {
                    next = j;
                }
            }
            out.extend(line.get(next));
            i = next;
        }
        out
    }
}

/// A door that leads outside.
#[derive(Clone, Copy, Debug)]
struct Gate {
    door: usize,
    /// In the middle of the door on the floor inside, and the direction out of it.
    at: Vec3,
    outward: Vec2,
    width: f64,
}

fn smooth(s: f64) -> f64 {
    let s = s.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

fn bezier(p: [Vec3; 4]) -> Vec<Vec3> {
    let [a, b, c, d] = p;
    let n = (((b - a).len() + (c - b).len() + (d - c).len()) / STEP).ceil().clamp(4.0, 2000.0) as usize;
    (0..=n)
        .map(|i| {
            let (s, r) = (i as f64 / n as f64, 1.0 - i as f64 / n as f64);
            a * (r * r * r) + b * (3.0 * r * r * s) + c * (3.0 * r * s * s) + d * (s * s * s)
        })
        .collect()
}

/// The same line in equal steps.
fn evenly(line: &[Vec3]) -> Vec<Vec3> {
    let long: f64 = line.windows(2).map(|w| if let [a, b] = w { (*b - *a).len() } else { 0.0 }).sum();
    let n = (long / STEP).ceil().clamp(1.0, 20_000.0) as usize;
    let track = Track::new(line);
    (0..=n).map(|i| track.at(long * i as f64 / n as f64)).collect()
}

/// A line by how far along it is.
struct Track<'a> {
    line: &'a [Vec3],
    far: Vec<f64>,
}

impl<'a> Track<'a> {
    fn new(line: &'a [Vec3]) -> Track<'a> {
        let mut run = 0.0;
        let mut far = Vec::with_capacity(line.len());
        let mut last: Option<Vec3> = None;
        for p in line {
            run += last.map_or(0.0, |l| (*p - l).len());
            last = Some(*p);
            far.push(run);
        }
        Track { line, far }
    }

    fn long(&self) -> f64 {
        self.far.last().copied().unwrap_or(0.0)
    }

    fn at(&self, s: f64) -> Vec3 {
        let i = self.far.partition_point(|f| *f < s).clamp(1, self.line.len().max(2) - 1);
        let (Some(p), Some(q), Some(f), Some(g)) = (self.line.get(i - 1), self.line.get(i), self.far.get(i - 1), self.far.get(i)) else {
            return self.line.first().copied().unwrap_or(Vec3::ZERO);
        };
        *p + (*q - *p) * ((s - f) / (g - f).max(1e-9)).clamp(0.0, 1.0)
    }
}

/// Values at equal times made smooth over `sec` seconds; what goes on before the first and after
/// the last one is their mirror picture, so both stay where they are.
fn soften(v: &[f64], sec: f64) -> Vec<f64> {
    let (Some(first), Some(last), n) = (v.first().copied(), v.last().copied(), v.len() as i64) else { return Vec::new() };
    let r = (sec / DT * 2.5).ceil() as i64;
    let weights: Vec<f64> = (-r..=r).map(|k| (-0.5 * (k as f64 * DT / sec).powi(2)).exp()).collect();
    let all: f64 = weights.iter().sum();
    let get = |j: i64| v.get(j.clamp(0, n - 1) as usize).copied().unwrap_or(first);
    let value = |j: i64| {
        if j < 0 {
            2.0 * first - get(-j)
        } else if j >= n {
            2.0 * last - get(2 * (n - 1) - j)
        } else {
            get(j)
        }
    };
    (0..n).map(|i| weights.iter().zip(-r..=r).map(|(w, k)| w * value(i + k)).sum::<f64>() / all).collect()
}

fn lens_for(o: &Flight) -> f64 {
    o.lens.filter(|l| l.is_finite()).unwrap_or(if o.style == Style::Drone { 22.0 } else { 24.0 })
}

fn azimuth(d: Vec3) -> f64 {
    d.x.atan2(d.y)
}

pub(super) struct Pilot<'a> {
    scene: &'a Scene,
    solids: &'a Solids,
    rooms: &'a [Room],
    style: Style,
    /// Over the floor: through the rooms, and outside.
    low: f64,
    high: f64,
    /// Half as wide as a picture is one metre before the lens.
    wide: f64,
    pub(super) worth: Worth<'a>,
    airs: Vec<(f64, Option<Air>)>,
    /// Where one can walk.
    pub(super) ground: Ground<'a>,
}

impl<'a> Pilot<'a> {
    /// For flights that differ in where they go and how long they take, not in their height and lens.
    pub(super) fn new(scene: &'a Scene, solids: &'a Solids, rooms: &'a [Room], o: &Flight) -> Pilot<'a> {
        let eye = o.height.unwrap_or(EYE_HEIGHT).clamp(0.4, 2.4);
        let (low, high) = match o.style {
            Style::Drone => (INDOORS, o.height.unwrap_or(HIGH).clamp(0.5, 200.0)),
            Style::Walk => (eye, eye),
        };
        Pilot {
            scene,
            solids,
            rooms,
            style: o.style,
            low,
            high,
            wide: (fov_of(lens_for(o)) / 2.0).tan(),
            worth: Worth::new(solids, rooms),
            airs: Vec::new(),
            ground: Ground::new(scene, solids),
        }
    }

    fn room_of(&self, p: Vec3) -> Option<&Room> {
        self.rooms.iter().find(|r| (-0.1..3.2).contains(&(p.z - r.z)) && r.holds(p.xy()))
    }

    fn by_handle(&self, h: Handle) -> Option<&Room> {
        self.rooms.iter().find(|r| r.handle == h)
    }

    /// The free air of the storey with its floor at `z`.
    fn air(&mut self, z: f64) -> Option<&Air> {
        let i = match self.airs.iter().position(|a| (a.0 - z).abs() < 0.3) {
            Some(i) => i,
            None => {
                let mut level: Vec<&Room> = self.rooms.iter().filter(|r| (r.z - z).abs() < 0.6).collect();
                level.sort_by(|a, b| (a.z - z).abs().total_cmp(&(b.z - z).abs()));
                let air = Air::new(self.solids, &level, self.low);
                self.airs.push((z, air));
                self.airs.len() - 1
            }
        };
        self.airs.get(i)?.1.as_ref()
    }

    /// The doors that lead outside, the main one first.
    fn gates(&self) -> Vec<Gate> {
        ways_in(&self.solids.doors, self.rooms)
            .into_iter()
            .filter_map(|w| {
                let d = self.solids.doors.get(w.door)?;
                Some(Gate { door: w.door, at: d.at.xy().to3(w.at.z), outward: -heading(w.azimuth).xy(), width: d.width })
            })
            .collect()
    }

    fn clear_line(&self, line: &[Vec3], room: f64) -> bool {
        let ground = self.solids.ground();
        line.windows(2).all(|w| match w {
            [a, b] => self.solids.between(*a, *b).is_none(),
            _ => true,
        }) && line.iter().step_by(2).all(|p| !self.solids.touching(*p, room) && ground.is_none_or(|z| p.z > z + 0.3))
    }

    /// Down to the way in: from as far as there is a free way and a free look at the door.
    fn approach(&self, g: &Gate) -> Option<Vec<Vec3>> {
        let out = g.outward.to3(0.0);
        let door = g.at + Vec3::Z * self.low;
        let front = door + out * 2.6 + Vec3::Z * if self.style == Style::Drone { 0.12 } else { 0.0 };
        let side = g.outward.perp().to3(0.0);
        // More of the front is seen from the side where more of the building is.
        let more = building(self.scene).map_or(1.0, |(lo, hi)| if ((lo + hi) * 0.5 - g.at).dot(side) < 0.0 { -1.0 } else { 1.0 });
        let (far, wide, high): (&[f64], &[f64], &[f64]) = match self.style {
            Style::Drone => (&[15.0, 12.5, 10.0, 8.0, 6.0, 4.5], &[0.58, 0.35, 0.12], &[1.0, 0.75, 1.35, 0.5]),
            Style::Walk => (&[8.0, 6.0, 4.5, 3.5], &[0.2, 0.0], &[1.0]),
        };
        for d in far {
            for w in wide {
                for s in [more, -more] {
                    for h in high {
                        let from = g.at + out * *d + side * (s * w * d) + Vec3::Z * (self.high * h).max(self.low);
                        let line = bezier([from, from + (front - from) * 0.4, front + out * (d * 0.3), front]);
                        if self.clear_line(&line, 0.4) && self.solids.between(from, door + out * 0.3).is_none() {
                            return Some(line);
                        }
                    }
                }
            }
        }
        let near = vec![front, door + out * 0.8];
        self.clear_line(&near, 0.2).then_some(near)
    }

    /// Out of the door, up, and a look back at all of the building from where most of it is seen, over
    /// the side where there is more to see on the way.
    fn departure(&self, g: &Gate) -> Option<(Vec<Vec3>, End)> {
        let out = g.outward.to3(0.0);
        let begin = g.at + Vec3::Z * self.low + out * 0.7;
        let walks = self.style == Style::Walk;
        let back = self.back_of(g);
        let left = g.outward.perp().to3(0.0);
        let long = (back.to - back.from).clamp(8.0, 45.0);
        let mut ends: Vec<(f64, Vec3, f64, f64)> = Vec::new();
        let far = [3.0, 5.5, 8.0].into_iter().chain([0.45, 0.6, 0.7, 0.8, 0.95, 1.1].map(|k| k * long));
        // Who walks turns round after a few steps.
        for (i, d) in far.enumerate().filter(|(_, d)| !walks || *d <= 8.0) {
            for c in [-0.1, 0.1, 0.3, 0.5, 0.7, 0.9, 1.1] {
                if work::stop(i as f64 / 9.0 * 0.6) {
                    return None;
                }
                let (o, l) = (back.out + d, back.from + (back.to - back.from) * c);
                if l.abs() > o * 1.2 + 1.0 {
                    continue;
                }
                for h in [1.0, 1.35, 1.7, 0.75, 0.5].into_iter().filter(|h| !walks || *h == 1.0) {
                    let end = g.at + out * o + left * l + Vec3::Z * (self.high * h).max(self.low);
                    let (v, azimuth, tilt) = self.seen_from(end, &back);
                    if v > 0.3 {
                        ends.push((v - 0.03 * ((end - begin).len() - 10.0).max(0.0) - 0.05 * (h - 1.0).abs(), end, azimuth, tilt));
                    }
                }
            }
        }
        ends.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut best: Option<(f64, Vec<Vec3>, End)> = None;
        let mut tried = [0; 2];
        for (v, end, azimuth, tilt) in ends {
            if work::stop(0.6) {
                return None;
            }
            let l = (end - g.at).dot(left);
            let Some(tried) = tried.get_mut(usize::from(l < 0.0)).filter(|t| **t < 4) else { continue };
            let o = (end - g.at).dot(out);
            let line = [0.3, 0.45].into_iter().find_map(|late| {
                let line = bezier([begin, begin + out * (o * late), end - out * (o * 0.3) - left * (l * 0.25), end]);
                self.clear_line(&line, 0.35).then_some(line)
            });
            let Some(line) = line else { continue };
            *tried += 1;
            // A post right before the lens is no pleasure.
            let near = line.iter().skip(4).filter(|q| self.solids.touching(**q, 0.9)).count() as f64 / line.len() as f64;
            let v = v * 1.2 - near * 1.5;
            let least = best.as_ref().map_or(f64::NEG_INFINITY, |b| b.0 - v);
            if let Some((look, end)) = self.look_back(g, &line, azimuth, tilt, least)
                && best.as_ref().is_none_or(|b| v + look > b.0)
            {
                best = Some((v + look, line, end));
            }
        }
        if let Some((_, line, end)) = best {
            return Some((line, end));
        }
        // There is no place to look back from.
        if walks {
            return [2.5, 1.4].into_iter().find_map(|d| {
                let line = bezier([begin, begin + out * (d * 0.3), begin + out * (d * 0.6), begin + out * d]);
                self.clear_line(&line, 0.25).then_some((line, End::On))
            });
        }
        let line = vec![begin, begin + out * 1.2];
        self.clear_line(&line, 0.2).then_some((line, End::On))
    }

    /// The side of the building where the door leads out.
    fn back_of(&self, g: &Gate) -> Back {
        let left = g.outward.perp();
        let mut b = Back { corners: Vec::new(), out: 0.0, from: 0.0, to: 0.0 };
        let mut top = g.at.z + 2.6;
        for r in self.rooms {
            for p in &r.outline {
                let v = *p - g.at.xy();
                (b.out, b.from, b.to) = (b.out.max(v.dot(g.outward) + 0.2), b.from.min(v.dot(left) - 0.2), b.to.max(v.dot(left) + 0.2));
            }
            top = top.max(r.z + 2.9);
        }
        const N: usize = 8;
        for i in 0..=N {
            let p = g.at.xy() + g.outward * (b.out + 0.1) + left * (b.from + (b.to - b.from) * i as f64 / N as f64);
            b.corners.extend([p.to3(g.at.z + 0.2), p.to3(top)]);
        }
        b
    }

    /// How well the back of the building is seen from a place, and where to look for that: azimuth and
    /// elevation.
    fn seen_from(&self, eye: Vec3, back: &Back) -> (f64, f64, f64) {
        let (Some(first), Some(last)) = (back.corners.first(), back.corners.last()) else { return (0.0, 0.0, 0.0) };
        let (a, b) = (azimuth(*first - eye), azimuth(*last - eye));
        let look = a + wrap(b - a) / 2.0;
        let up = |p: &Vec3| (p.z - eye.z).atan2((*p - eye).xy().len());
        let (low, high) = back.corners.iter().map(up).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), e| (l.min(e), h.max(e)));
        // The building a little over the middle: there is more to see before it than over it.
        let tilt = ((low + high) / 2.0 - 0.05).clamp(-0.6, 0.1);
        let q = Pose { eye, azimuth: look, elevation: -tilt, distance: 5.0, ..Pose::default() };
        let (f, r) = (q.forward(), q.right());
        let u = r.cross(f);
        let (mut inside, mut free) = (0.0, 0.0);
        let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &back.corners {
            let v = *p - eye;
            let deep = v.dot(f);
            if deep < 0.5 {
                continue;
            }
            let (x, y) = (v.dot(r) / deep / self.wide, v.dot(u) / deep / self.wide * 16.0 / 9.0);
            (left, right) = (left.min(x), right.max(x));
            if x.abs() < 0.95 && y.abs() < 0.95 {
                inside += 1.0;
                let far = v.len();
                if self.solids.free(eye, v * (1.0 / far), far) > far - 0.6 {
                    free += 1.0;
                }
            }
        }
        let all = back.corners.len() as f64;
        let large = ((right.min(1.0) - left.max(-1.0)) / 2.0).clamp(0.0, 1.0);
        (inside / all + 0.6 * free / all + 0.5 * large - 0.5, look, tilt)
    }

    /// Which way to turn on the way out to look back at the end, and how much is seen meanwhile, if that can be more
    /// than `least`.
    fn look_back(&self, g: &Gate, line: &[Vec3], to: f64, tilt: f64, least: f64) -> Option<(f64, End)> {
        const EVERY: f64 = 0.5;
        let first = azimuth(g.outward.to3(0.0));
        let track = Track::new(line);
        let mut best: Option<(f64, End)> = None;
        for side in [1.0, -1.0] {
            let by = ((to - first) * side).rem_euclid(std::f64::consts::TAU);
            if by > 4.2 {
                continue;
            }
            let n = ((by * 1.2 / TURN + 0.6).max(track.long() / 3.2) / EVERY).ceil().clamp(4.0, 60.0);
            let places: Vec<Vec3> = (0..=n as usize).map(|i| track.at(track.long() * i as f64 / n)).collect();
            // A long turn is a slow end.
            let slow = n * EVERY * 0.03;
            let least = best.map_or(least, |b| b.0.max(least));
            if let Some(t) = self.worth.turning(&places, EVERY, (first, by * side), self.wide, TURN, least + slow)
                && best.is_none_or(|b| t.value - slow >= b.0)
            {
                best = Some((t.value - slow, End::Back { azimuth: to, tilt, side }));
            }
        }
        best
    }

    /// From one place inside to another.
    fn leg(&mut self, a: Vec3, b: Vec3) -> Option<Vec<Vec3>> {
        if work::stop(0.0) {
            return None;
        }
        let floor = |s: &Self, p: Vec3| s.room_of(p).map_or(p.z - s.low, |r| r.z);
        let (za, zb) = (floor(self, a), floor(self, b));
        if (za - zb).abs() < 0.3
            && let Some(l) = self.air(za).and_then(|air| air.way(a.xy(), b.xy()))
        {
            return Some(l);
        }
        // Up or down the stairs, or over a floor that is no room: on foot.
        let l = self.ground.walk(a, b)?;
        Some(l.into_iter().map(|p| p + Vec3::Z * (self.low - EYE_HEIGHT)).collect())
    }

    /// Where to be in a room, `from` where one comes from.
    fn place_in(&mut self, h: Handle, from: Option<Vec3>, end: bool) -> Option<Vec3> {
        let r = self.by_handle(h)?.clone();
        let n = r.outline.len().max(1) as f64;
        let middle = r.outline.iter().fold(Vec2::ZERO, |a, p| a + *p) * (1.0 / n);
        let air = self.air(r.z)?;
        let score = |p: Vec2, clear: f64| match from {
            Some(f) if end => clear.min(1.0) * 1.5 + (p - f.xy()).len().min(7.0) * 0.4,
            _ => clear.min(1.2) * 2.0 - (p - middle).len() * 0.4,
        };
        Some(air.best(&r, &score)?.to3(air.z))
    }

    /// The door of `gates` to leave by, and the way to it: a large glass one far from the way in.
    fn way_out(&mut self, from: Vec3, but: Option<usize>, asked: bool) -> Option<(Gate, Vec<Vec3>)> {
        let ground = self.solids.ground();
        let mut list: Vec<(f64, Gate)> = self
            .gates()
            .into_iter()
            .filter(|g| Some(g.door) != but && ground.is_none_or(|z| (g.at.z - z).abs() < 1.2))
            .filter_map(|g| {
                let d = self.solids.doors.get(g.door)?;
                let kind = match d.kind {
                    OpeningKind::GlassSlider => 0.0,
                    OpeningKind::DoubleDoor | OpeningKind::SlidingDoor | OpeningKind::Hole => 6.0,
                    OpeningKind::GarageDoor | OpeningKind::RollerDoor => 40.0,
                    _ => 12.0,
                };
                let room = self.rooms.iter().find(|r| r.holds(g.at.xy() - g.outward * (d.thickness / 2.0 + 0.5))).map_or(0.0, |r| r.area);
                let far = (g.at - from).len();
                Some((kind - far.min(10.0) - room.min(40.0) * 0.2 - g.width.min(4.0) * 1.5 + if far < 3.0 { 10.0 } else { 0.0 }, g))
            })
            .collect();
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A back door of a store room is no end for a film unless it is asked for.
        list.retain(|l| asked || l.0 < 6.0);
        for (_, g) in list.into_iter().take(4) {
            let inside = g.at - g.outward.to3(0.0) * 0.8 + Vec3::Z * self.low;
            if let Some(way) = self.leg(from, inside) {
                return Some((g, way));
            }
        }
        None
    }

    /// How far to look away from what is close on one side, radians: the leaf of a door that stands open would fill a
    /// third of the picture.
    fn aside(&self, eye: Vec3, look: f64) -> f64 {
        const NEAR: f64 = 1.4;
        const MOST: f64 = 0.3;
        let room = |by: f64| self.solids.free(eye, heading(look + by), NEAR).min(NEAR);
        let (left, right) = (room(-0.55).min(room(-0.9)), room(0.55).min(room(0.9)));
        (right - left) / NEAR * MOST
    }

    /// In a doorway the camera keeps to its middle.
    fn centred(&self, p: Vec3) -> Vec3 {
        let (mut p, z) = (p, p.z);
        for d in self.solids.doors.iter().filter(|d| (-0.2..d.height + 0.2).contains(&(z - d.at.z))) {
            let (v, across) = (p.xy() - d.at.xy(), d.along.perp());
            let (x, y) = (v.dot(d.along), v.dot(across));
            if x.abs() < d.width / 2.0 + 0.1 && y.abs() < d.thickness / 2.0 + 0.3 {
                let most = (d.width / 2.0 - 0.5).max(0.04);
                let q = d.at.xy() + across * y + d.along * x.clamp(-most, most);
                p = q.to3(z);
            }
        }
        p
    }

    /// One line without corners that keeps away from things as it did.
    fn rounded(&self, line: &[Vec3], passes: usize) -> Vec<Vec3> {
        let mut p: Vec<Vec3> = evenly(line).into_iter().map(|q| self.centred(q)).collect();
        let keep: Vec<f64> =
            p.iter().map(|q| [0.7, 0.5, KEEP, 0.24, 0.16, 0.1].into_iter().find(|r| !self.solids.touching(*q, *r)).unwrap_or(0.06)).collect();
        for _ in 0..passes {
            let old = p.clone();
            for (i, q) in p.iter_mut().enumerate().skip(1) {
                let (Some(a), Some(b), Some(room)) = (old.get(i - 1), old.get(i + 1), keep.get(i)) else { continue };
                let want = self.centred(*q * 0.5 + (*a + *b) * 0.25);
                if (want - *q).len() > 1e-5 && !self.solids.touching(want, *room) {
                    *q = want;
                }
            }
        }
        p
    }
}

/// How the look goes at the end.
#[derive(Clone, Copy, Debug)]
enum End {
    /// On, as it flies.
    On,
    /// To one direction.
    View(f64),
    /// Back at the building, turning over its right (1) or its left (-1).
    Back { azimuth: f64, tilt: f64, side: f64 },
}

/// One side of a building, seen from a door in it.
struct Back {
    /// Points along its foot and its top.
    corners: Vec<Vec3>,
    /// How far it is before the door, and from where to where it goes to the left of it.
    out: f64,
    from: f64,
    to: f64,
}

/// The line of a flight and what happens on it.
struct Plan {
    line: Vec<Vec3>,
    end: End,
    /// What it looks at while it comes near the way in.
    front: Option<Vec3>,
    entry: Option<usize>,
    exit: Option<usize>,
    /// The first of its points that are not before the building.
    begin: usize,
}

impl Plan {
    /// It takes longer than this in any case, seconds: its corners will be taken off, and it does not go so fast everywhere.
    fn least(&self) -> f64 {
        let (outside, inside) = self.line.split_at(self.begin.min(self.line.len()));
        let long = |l: &[Vec3]| Track::new(l).long();
        0.8 * (long(outside) / FASTEST.0 + if self.exit.is_none() { long(inside) / FASTEST.1 } else { 0.0 })
    }
}

/// A flight through the building.
pub fn flight(scene: &Scene, solids: &Solids, rooms: &[Room], o: &Flight) -> Result<Flown, String> {
    flown(&mut Pilot::new(scene, solids, rooms, o), o, f64::INFINITY)
}

/// The same with a pilot who knows the building; `most`: refused when it takes longer without a hurry, seconds.
pub(super) fn flown(p: &mut Pilot, o: &Flight, most: f64) -> Result<Flown, String> {
    if p.rooms.is_empty() {
        return Err("There are no rooms to fly through: a room is a floor with walls around it.".into());
    }
    let (plan, solids) = (work::part(0.0, 0.8, || planned(p, o))?, p.solids);
    if plan.least() > most {
        return Err(LONG.into());
    }
    let mut best: Option<(usize, Flown)> = None;
    // Less smooth where a smoother one would touch something.
    for (i, passes) in [160, 90, 40, 14, 4].into_iter().enumerate() {
        if work::stop(0.8 + 0.04 * i as f64) {
            break;
        }
        let line = p.rounded(&plan.line, passes);
        let flown = filmed(p, &plan, &line, o)?;
        if flown.calm > most {
            return Err(LONG.into());
        }
        let bad = Motion::new(&flown.stops, false).map_or(usize::MAX, |m| (0..m.stretches()).filter(|i| crossing(&m, *i, solids).is_some()).count());
        if best.as_ref().is_none_or(|b| bad < b.0) {
            best = Some((bad, flown));
        }
        if bad == 0 {
            break;
        }
    }
    let mut flown = best.map(|b| b.1).ok_or("There is no way for a camera here.")?;
    if let Some(m) = Motion::new(&flown.stops, false) {
        let (from, to) = flown.indoors.unwrap_or((f64::INFINITY, f64::INFINITY));
        flown.bare = p.worth.bare(&m).into_iter().filter(|b| b.1 < from || b.0 > to).collect();
    }
    Ok(flown)
}

fn planned(p: &mut Pilot, o: &Flight) -> Result<Plan, String> {
    let no_door = "No door leads from outside into a room: say where to begin (`from`: the name of a room or a point).";
    let mut plan = Plan { line: Vec::new(), end: End::On, front: None, entry: None, exit: None, begin: 0 };
    let gates = p.gates();
    let outside = |p: &Pilot, v: Vec3| p.room_of(v).is_none();
    // Where it begins, and the way in.
    let from = o.from.unwrap_or(Place::Outside);
    let first = o.through.first().or(o.to.as_ref()).copied();
    let mut here = match from {
        Place::Room(h) => {
            let at = p.place_in(h, None, false).ok_or("There is no free place in the room it begins in.")?;
            plan.line.push(at);
            at
        }
        Place::At(v) if !outside(p, v) => {
            plan.line.push(v);
            v
        }
        _ => {
            let g = *gates.first().ok_or(no_door)?;
            let out = g.outward.to3(0.0);
            let door = g.at + Vec3::Z * p.low;
            let line = match from {
                Place::At(v) => {
                    let front = door + out * 2.0;
                    let d = (v - front).len();
                    let own = bezier([v, v + (front - v) * 0.4, front + out * (d * 0.3), front]);
                    if p.clear_line(&own, 0.3) { own } else { p.ground.between(v, front).ok_or("There is no free way from there to the way in.")?.1 }
                }
                _ => p.approach(&g).ok_or("There is no free way to the way in from outside.")?,
            };
            plan.line.extend(line);
            plan.line.push(door);
            plan.begin = plan.line.len();
            plan.entry = Some(g.door);
            let middle = building(p.scene).map_or(g.at, |(lo, hi)| ((lo + hi) * 0.5).xy().to3(g.at.z));
            let side = g.outward.perp().to3(0.0);
            plan.front = Some(g.at + side * ((middle - g.at).dot(side) * 0.3).clamp(-3.0, 3.0) + Vec3::Z * 1.4);
            let inside = door - out * 0.8;
            plan.line.push(inside);
            inside
        }
    };
    if let Some(Place::Outside) = first
        && !o.through.is_empty()
    {
        return Err("A flight goes through rooms or points: outside is where it begins or ends.".into());
    }
    let named = |p: &Pilot, h: Handle| p.by_handle(h).map_or_else(String::new, |r| r.name.clone());
    for v in &o.through {
        let at = match *v {
            Place::Room(h) => p.place_in(h, Some(here), false).ok_or_else(|| format!("There is no free place in \"{}\".", named(p, h)))?,
            Place::At(v) => v,
            Place::Outside => continue,
        };
        let way = p.leg(here, at).ok_or_else(|| match *v {
            Place::Room(h) => format!("There is no way to \"{}\" through the doors.", named(p, h)),
            _ => "There is no way to one of the points of `through`.".into(),
        })?;
        plan.line.extend(way);
        here = at;
    }
    let to_garden = match o.to {
        None | Some(Place::Outside) => true,
        Some(Place::At(v)) => outside(p, v),
        Some(Place::Room(_)) => false,
    };
    if to_garden {
        let asked = o.to.is_some();
        if let Some((g, way)) = p.way_out(here, plan.entry, asked) {
            let way = if o.through.is_empty() { by_the_largest(p, here, &g, way) } else { way };
            plan.line.extend(way);
            let out = g.outward.to3(0.0);
            let door = g.at + Vec3::Z * p.low;
            let (line, end) = match o.to {
                Some(Place::At(v)) => {
                    let begin = door + out * 0.7;
                    let d = (v - begin).len();
                    let own = bezier([begin, begin + out * (d * 0.35), v - (v - begin) * 0.3, v]);
                    let line = if p.clear_line(&own, 0.3) {
                        own
                    } else {
                        p.ground.between(begin, v).ok_or("There is no free way from the way out to `to`.")?.1
                    };
                    let (seen, azimuth, tilt) = p.seen_from(v, &p.back_of(&g));
                    let end = if p.style == Style::Drone && seen > 0.0 { p.look_back(&g, &line, azimuth, tilt, f64::NEG_INFINITY) } else { None };
                    (line, end.map_or(End::On, |e| e.1))
                }
                _ => p.departure(&g).ok_or("There is no room outside the way out.")?,
            };
            plan.line.push(door);
            plan.line.extend(line);
            plan.exit = Some(g.door);
            plan.end = end;
            return Ok(plan);
        }
        if asked {
            return Err("No other door leads outside from there: leave out `to`, or name the room it ends in.".into());
        }
    }
    let end = match o.to {
        Some(Place::Room(h)) => p.place_in(h, Some(here), true).ok_or_else(|| format!("There is no free place in \"{}\".", named(p, h)))?,
        Some(Place::At(v)) => v,
        // The largest room of the storey that can be reached.
        _ => {
            let z = p.room_of(here).map_or(here.z - p.low, |r| r.z);
            let near: Vec<Handle> = p.rooms.iter().filter(|r| (r.z - z).abs() < 0.6).take(6).map(|r| r.handle).collect();
            near.into_iter()
                .find_map(|h| p.place_in(h, Some(here), true).filter(|e| p.leg(here, *e).is_some()))
                .ok_or("No room can be reached from there: check that they have doors.")?
        }
    };
    let way = p.leg(here, end).ok_or_else(|| match o.to {
        Some(Place::Room(h)) => format!("There is no way to \"{}\" through the doors.", named(p, h)),
        _ => "There is no way to the end through the doors.".into(),
    })?;
    plan.line.extend(way);
    plan.end = End::View(view_from(p, plan.line.as_slice()));
    if plan.line.len() < 2 {
        return Err("It would begin and end at the same place.".into());
    }
    Ok(plan)
}

/// A way out that goes by the largest room when it is no great detour.
fn by_the_largest(p: &mut Pilot, here: Vec3, g: &Gate, direct: Vec<Vec3>) -> Vec<Vec3> {
    let z = g.at.z;
    let Some(large) = p.rooms.iter().find(|r| (r.z - z).abs() < 0.6).cloned() else { return direct };
    let big = |r: &&Room| r.area >= large.area * 0.6 && (r.z - z).abs() < 0.6;
    if direct.iter().any(|q| p.rooms.iter().filter(big).any(|r| r.holds(q.xy()))) {
        return direct;
    }
    let inside = g.at - g.outward.to3(0.0) * 0.8 + Vec3::Z * p.low;
    let detour = p.place_in(large.handle, None, false).and_then(|at| {
        let mut a = p.leg(here, at)?;
        a.extend(p.leg(at, inside)?);
        Some(a)
    });
    let long = |l: &[Vec3]| Track::new(l).long();
    match detour {
        Some(d) if long(&d) < long(&direct) * 1.8 + 3.0 => d,
        _ => direct,
    }
}

/// The best look from the end of a line: a long one on something, without much of a turn.
fn view_from(p: &Pilot, line: &[Vec3]) -> f64 {
    let Some(eye) = line.last().copied() else { return 0.0 };
    let come = line.iter().rev().find(|q| (**q - eye).xy().len() > 0.8).map_or(0.0, |q| azimuth(eye - *q));
    const N: usize = 24;
    /// A picture full of furniture against one of walls counts as much as so many metres of free sight.
    const SHOWN: f64 = 14.0;
    let turn = std::f64::consts::TAU / N as f64;
    let free: Vec<f64> = (0..N).map(|i| p.solids.free(eye, heading(come + i as f64 * turn), 12.0)).collect();
    let score = |i: usize| {
        let wide = [0, 1, N - 1].iter().filter_map(|j| free.get((i + j) % N)).fold(f64::INFINITY, |a, b| a.min(*b));
        let q = Pose { eye, azimuth: come + i as f64 * turn, elevation: 0.06, fov: p.wide.atan() * 2.0, ..Pose::default() };
        // A bare wall far away is no view.
        wide - wrap(i as f64 * turn).abs() * 2.2 + p.worth.picture(&q) * SHOWN
    };
    let scores: Vec<f64> = (0..N).map(score).collect();
    let best = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |b| b.0);
    come + wrap(best as f64 * turn)
}

/// The turn back to the building, by steps of a film.
struct Turning {
    from: f64,
    by: f64,
    /// Steps between two of its places.
    every: f64,
    turned: super::seen::Turned,
}

impl Turning {
    /// From the step `i` of the film, whose steps take `dt` seconds.
    fn new(p: &Pilot, at: &[Vec3], i: usize, dt: f64, (from, by): (f64, f64)) -> Turning {
        let left = at.len().saturating_sub(i + 1);
        let n = ((left as f64 * dt / 0.4).round() as usize).clamp(1, 60);
        let every = left as f64 / n as f64;
        let places: Vec<Vec3> = (0..=n).filter_map(|k| at.get(i + (k as f64 * every).round() as usize)).copied().collect();
        let turned = p.worth.turning(&places, every * dt, (from, by), p.wide, TURN * 0.9, f64::NEG_INFINITY).unwrap_or_default();
        Turning { from, by, every, turned }
    }

    /// Azimuth and how far down, `i` steps after its begin.
    fn at(&self, i: usize) -> (f64, f64) {
        let x = i as f64 / self.every.max(1e-9);
        let k = x as usize;
        let get = |v: &[f64]| {
            let a = v.get(k).or(v.last()).copied().unwrap_or(0.0);
            let b = v.get(k + 1).copied().unwrap_or(a);
            a + (b - a) * (x - k as f64).clamp(0.0, 1.0)
        };
        (self.from + get(&self.turned.turn), -get(&self.turned.tilt))
    }
}

/// The camera on a line, by time.
fn filmed(p: &Pilot, plan: &Plan, line: &[Vec3], o: &Flight) -> Result<Flown, String> {
    let line = evenly(line);
    let track = Track::new(&line);
    let long = track.long();
    if long.is_nan() || long <= 0.5 {
        return Err("The way is too short for a flight: give it another end.".into());
    }
    // Where it goes through the first and the last door.
    let door = |n: Option<usize>, last: bool| {
        let d = p.solids.doors.get(n?)?;
        let mut all = line.windows(2).enumerate().filter(|(_, w)| if let [a, b] = w { d.passed(*a, *b) } else { false }).map(|(i, _)| i);
        let i = if last { all.next_back() } else { all.next() }?;
        track.far.get(i).copied()
    };
    let (enter, leave) = (door(plan.entry, false), door(plan.exit, true));
    let drone = p.style == Style::Drone;
    let (outside, inside) = if drone { FASTEST } else { (1.4, 1.1) };
    let after = leave.map_or(0.0, |s| long - s);
    // A look back takes its time.
    let turned = match plan.end {
        End::Back { azimuth: to, side, .. } => {
            let first = leave.map_or(0.0, |s| azimuth(track.at((s + 1.0).min(long)) - track.at(s - 0.5)));
            (to - first) * side
        }
        _ => 0.0,
    }
    .rem_euclid(std::f64::consts::TAU);
    let exit_speed =
        if turned > 0.0 { (after / (turned * 1.2 / TURN + 0.6)).clamp(if drone { 0.8 } else { 0.5 }, if drone { 3.2 } else { 1.4 }) } else { inside };
    let base: Vec<f64> = (0..line.len())
        .map(|i| {
            let s = track.far.get(i).copied().unwrap_or(0.0);
            if enter.is_some_and(|e| s < e - 1.6) {
                outside
            } else if leave.is_some_and(|l| s > l + 0.6) {
                exit_speed
            } else {
                inside
            }
        })
        .collect();
    // No step changes the speed by much; both ends are soft; turns take their time.
    let around = (2.0 / STEP) as usize;
    let speed: Vec<f64> = (0..base.len())
        .map(|i| {
            let near = base.get(i.saturating_sub(around)..(i + around + 1).min(base.len())).unwrap_or(&[]);
            let v = near.iter().sum::<f64>() / near.len().max(1) as f64;
            let s = track.far.get(i).copied().unwrap_or(0.0);
            let bend = {
                let (a, b, c) = (track.at((s - 0.8).max(0.0)), track.at(s), track.at((s + 0.8).min(long)));
                let (u, w) = (b - a, c - b);
                if u.xy().len() > 0.2 && w.xy().len() > 0.2 { wrap(azimuth(w) - azimuth(u)).abs() / 0.8 } else { 0.0 }
            };
            let soft = |s: f64, over: f64| ((s + 0.05) / over).clamp(0.0, 1.0).sqrt();
            v.min((TURN * 0.9 / bend.max(1e-6)).max(0.5)) * soft(s, 1.2) * soft(long - s, 2.4)
        })
        .collect();
    let mut when = vec![0.0];
    let mut now = 0.0;
    for i in 1..line.len() {
        let pick = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
        now += (pick(&track.far, i) - pick(&track.far, i - 1)) / ((pick(&speed, i) + pick(&speed, i - 1)) / 2.0).max(0.05);
        when.push(now);
    }
    let calm = now;
    let seconds = if o.seconds.is_finite() && o.seconds > 0.0 { o.seconds.clamp(2.0, 600.0) } else { calm };
    let k = seconds / calm.max(1e-6);
    when.iter_mut().for_each(|t| *t *= k);
    let time_at = |s: f64| {
        let i = track.far.partition_point(|f| *f < s).clamp(1, when.len().max(2) - 1);
        let (Some(a), Some(b), Some(f), Some(g)) = (when.get(i - 1), when.get(i), track.far.get(i - 1), track.far.get(i)) else { return 0.0 };
        a + (b - a) * ((s - f) / (g - f).max(1e-9)).clamp(0.0, 1.0)
    };
    let far_at = |t: f64| {
        let i = when.partition_point(|w| *w < t).clamp(1, when.len().max(2) - 1);
        let (Some(a), Some(b), Some(f), Some(g)) = (when.get(i - 1), when.get(i), track.far.get(i - 1), track.far.get(i)) else { return 0.0 };
        f + (g - f) * ((t - a) / (b - a).max(1e-9)).clamp(0.0, 1.0)
    };

    let n = (seconds / DT).round().max(4.0) as usize;
    let time = |i: usize| seconds * i as f64 / n as f64;
    let at: Vec<Vec3> = {
        let raw: Vec<Vec3> = (0..=n).map(|i| track.at(far_at(time(i)))).collect();
        let axis = |f: fn(&Vec3) -> f64| soften(&raw.iter().map(f).collect::<Vec<_>>(), 0.35);
        let (x, y, z) = (axis(|v| v.x), axis(|v| v.y), axis(|v| v.z));
        x.into_iter().zip(y).zip(z).map(|((x, y), z)| Vec3::new(x, y, z)).collect()
    };
    // The look: where it will be soon; the front of the house before that; back at it at the end.
    let (enters, leaves) = (enter.map(time_at), leave.map(time_at));
    let (mut turn, mut tilt) = (Vec::with_capacity(n + 1), Vec::with_capacity(n + 1));
    let mut last: Option<f64> = None;
    let mut back: Option<(usize, Turning)> = None;
    for (i, eye) in at.iter().enumerate() {
        let t = time(i);
        let s = far_at(t);
        let lead = (far_at(t + 0.8 * k.max(0.6)) - s).max(1.8);
        let d = track.at((s + lead).min(long)) - *eye;
        let mut look = if d.xy().len() > 0.5 { azimuth(d) } else { last.unwrap_or(0.0) };
        let mut down = if drone { 0.07 } else { 0.04 };
        if let (Some(e), Some(front)) = (enter, plan.front) {
            let own = 1.0 - smooth((s - (e - 9.0).max(0.0).min(e * 0.3)) / (e * 0.7).clamp(0.5, 7.0));
            let f = front - *eye;
            if f.xy().len() > 1.0 {
                look += wrap(azimuth(f) - look) * own;
                down += ((-f.z).atan2(f.xy().len()) - down) * own.max(if s < e - 3.0 { 0.6 } else { 0.0 });
            }
        }
        if enter.is_none_or(|e| s > e - 0.6) && leave.is_none_or(|l| s < l) {
            look += p.aside(*eye, look);
        }
        let steady = last.map_or(look, |l| l + wrap(look - l));
        let mut out = steady;
        match plan.end {
            End::Back { azimuth: to, tilt, side } => {
                // It begins to turn when it is out of the door.
                if back.is_none() && leaves.is_some_and(|l| t >= l + 0.2) {
                    let by = ((to - steady) * side).rem_euclid(std::f64::consts::TAU) * side;
                    back = Some((i, Turning::new(p, &at, i, seconds / n as f64, (steady, by))));
                }
                if let Some((from, b)) = &back {
                    let (o, d) = b.at(i - from);
                    out = o;
                    // Half way round it begins to look at the building as it will at the end.
                    let round = (o - b.from).abs() / b.by.abs().max(1e-6);
                    let share = smooth(1.0 - (seconds - t) / 1.6).max(smooth(round * 2.0 - 1.0));
                    down += (d - down) * smooth((i - from) as f64 * seconds / n as f64 / 1.0);
                    down += (-tilt - down) * share;
                }
            }
            End::View(a) => {
                let share = smooth(1.0 - (seconds - t) / (seconds * 0.3).clamp(1.0, 3.0));
                out += wrap(a - out) * share;
            }
            End::On => {}
        }
        last = Some(out);
        turn.push(out);
        tilt.push(down);
    }
    let rates = |v: &[f64]| -> Vec<f64> {
        let get = |i: usize| v.get(i.min(v.len() - 1)).copied().unwrap_or(0.0);
        (0..v.len())
            .map(|i| (get(i + 1) - get(i.saturating_sub(1))) / ((seconds / n as f64) * if i == 0 || i + 1 == v.len() { 1.0 } else { 2.0 }))
            .collect()
    };
    let mut calmer = soften(&turn, 0.5);
    for wide in [0.7, 0.9, 1.15, 1.4, 1.7] {
        if rates(&calmer).iter().all(|r| r.abs() <= TURN * 1.1) {
            break;
        }
        calmer = soften(&turn, wide);
    }
    let tilt = soften(&tilt, 0.7);
    let most = if o.lean.is_finite() { o.lean.clamp(0.0, 20.0).to_radians() } else { 0.0 };
    let lean: Vec<f64> = rates(&calmer).iter().map(|r| (r * LEAN).clamp(-most, most)).collect();
    let lean = soften(&lean, 0.6);

    let lens = lens_for(o);
    let keys = ((seconds / KEY).round() as usize).clamp(4, MOST_KEYS);
    let round = |v: f64, to: f64| (v / to).round() * to;
    let stops: Vec<TourStop3d> = (0..=keys)
        .filter_map(|j| {
            let i = (n * j + keys / 2) / keys;
            let next = (n * (j + 1).min(keys) + keys / 2) / keys;
            let (eye, a, e, l) = (at.get(i)?, calmer.get(i)?, tilt.get(i)?, lean.get(i)?);
            let q = Pose { eye: *eye, azimuth: *a, elevation: *e, distance: 5.0, fov: fov_of(lens), roll: *l, ..Pose::default() };
            Some(TourStop3d {
                position: q.eye,
                target: q.target(),
                lens: round(lens_of(q.fov), 0.1),
                seconds: if j == keys { 1.0 } else { time(next) - time(i) },
                roll: round(q.roll.to_degrees(), 0.01),
                ..TourStop3d::default()
            })
        })
        .collect();
    let mut seen: Vec<(String, Handle)> = Vec::new();
    for q in &at {
        if let Some(r) = p.room_of(*q)
            && !seen.iter().any(|s| s.1 == r.handle)
        {
            seen.push((r.name.clone(), r.handle));
        }
    }
    Ok(Flown {
        stops,
        rooms: seen,
        indoors: enters.or(leaves.map(|_| 0.0)).map(|a| (a, leaves.unwrap_or(seconds))),
        calm,
        out: plan.exit.is_some(),
        bare: Vec::new(),
    })
}
