//! Where to stand to show the plan: in each room the place from which most of what is in it is
//! seen, and outside the views of the entrance and of the garden.
//!
//! Places are compared by the plan's outlines and the heights of things alone: what is seen from
//! a place is what the lines of sight reach.

use std::sync::{Mutex, PoisonError};

use bidcad_doc::{Category3d, OpeningKind, Shape3d};
use bidcad_geom::{Bounds2, Vec2, Vec3, point_in_polygon};

use super::{
    RoomKind,
    emit::{Made, Place},
    furnish::Item,
    graph::{Face, Rooms},
    poly,
    walls::Wall,
};

/// Least distance of a camera from a wall and from what stands in the room.
const EDGE: f64 = 0.25;
const ROOMY: f64 = 0.15;
/// Nothing that reaches up to the lens may be closer in the picture.
const BEFORE_LENS: f64 = 0.7;
/// Height of a picture as a share of its width.
const FORMAT: f64 = 9.0 / 16.0;
/// What is counted as seen lies within this share of the picture's half width.
const FRAME: f64 = 0.92;
/// What a view loses if something before the rest took its whole width, which share of it does no
/// harm, in how many columns that is measured, and how much further it must go on behind an edge.
const SCREENED: f64 = 15.0;
const SLIVER: f64 = 0.09;
const COLUMNS: usize = 24;
const BEHIND: f64 = 1.5;
/// Heights tried besides that of the eyes in a room.
const LOWER: [f64; 3] = [-0.2, -0.1, 0.1];
/// Most things looked at in one room, and most outside.
const MAX_THINGS: usize = 60;
/// About how many comparisons one room may take.
const MAX_CHECKS: usize = 4_000_000;
/// Most views of one room.
const MAX_VIEWS: usize = 3;
/// Places tried along one side of a room.
const STEPS: usize = 16;

/// Something that can be seen, or be in the way.
struct Thing {
    outline: Vec<Vec2>,
    around: Bounds2,
    low: f64,
    high: f64,
    /// Up to where it stands in the way itself, without what is on the wall over it.
    solid: f64,
    /// How much a view gains by it.
    weight: f64,
}

impl Thing {
    fn new(outline: Vec<Vec2>, low: f64, high: f64, weight: f64) -> Thing {
        Thing { around: Bounds2::from_points(outline.iter().copied()), outline, low, high, solid: high, weight }
    }
}

/// What the views are chosen from.
pub(super) struct Ground<'a> {
    pub walls: &'a [Wall],
    pub rooms: &'a Rooms,
    pub kinds: &'a [Option<RoomKind>],
    pub items: &'a [Item],
    /// Garden walls: outline and height of the top.
    pub fences: Vec<(Vec<Vec2>, f64)>,
    /// Pools and terraces.
    pub outdoors: Vec<Vec<Vec2>>,
    /// Outline of the building on the plan of the ground storey, and what else is on that plan.
    pub house: Option<&'a [Vec2]>,
    pub on_ground: &'a dyn Fn(Vec2) -> bool,
    /// Height of the building over the ground storey's floor, and of the rooms.
    pub height: f64,
    pub ceilings: Vec<f64>,
    /// How far doors stand open, 0 to 1.
    pub door_open: f64,
    /// Towards the sun.
    pub sun: Vec2,
}

/// How much a view gains by an object.
fn worth(i: &Item) -> f64 {
    match i.id.split('.').next().unwrap_or_default() {
        "rug" | "switch" | "receptacle" | "smoke" | "diffuser" | "grille" | "fan" => 0.0,
        "bed" => 10.0,
        "sofa" | "kitchen" | "bathtub" | "vanity" | "shower" | "desk" | "range" | "fireplace" | "piano" => 3.0,
        "table" if i.id != "table.side" => 2.5,
        "cabinet" if i.id == "cabinet.base" => 2.5,
        "toilet" | "basin" => 2.0,
        "bidet" | "hood" | "tv" | "washer" | "cooktop" => 1.5,
        "lamp" if i.id == "lamp.downlight" => 0.0,
        "wardrobe" | "cabinet" | "refrigerator" | "bookcase" | "armchair" | "dresser" | "sideboard" => 1.2,
        _ => 0.6,
    }
}

fn thing(i: &Item) -> Thing {
    // (What hangs from the ceiling has its top where it is placed.)
    let hangs = matches!(i.id, "lamp.pendant" | "lamp.chandelier" | "lamp.linear" | "lamp.ceiling" | "lamp.downlight");
    let tall = i.top_height() - i.z;
    let (low, high) = if hangs { (i.z - tall, i.z) } else { (i.z, i.z + tall) };
    // (The mirror of a vanity is on the wall. The glass of a shower counts: nothing is to be seen
    // through it.)
    let solid = high;
    // The lamp or the mirror of what stands lower.
    let high = match i.id {
        "nightstand" => high + 0.4,
        "bed.double" | "bed.single" => high + 0.5,
        "vanity" => high + 1.1,
        "tv.unit" => high + 0.7,
        _ => high,
    };
    Thing { solid, ..Thing::new(i.outline().to_vec(), low, high, worth(i)) }
}

/// The leaves of the doors as they stand, as thin outlines.
fn leaves(g: &Ground) -> Vec<Thing> {
    let mut out = Vec::new();
    for w in g.walls {
        for o in &w.opens {
            let (Some(h), Some(to)) = (o.hinge, o.swing) else { continue };
            if o.kind != OpeningKind::Door || g.door_open < 0.05 {
                continue;
            }
            let wide = (o.s1 - o.s0).abs();
            let far = w.c.at(if w.c.at(o.s0).dist(h) > w.c.at(o.s1).dist(h) { o.s0 } else { o.s1 });
            let (s, c) = (g.door_open * std::f64::consts::FRAC_PI_2).sin_cos();
            let end = h + ((far - h).normalized() * c + to.normalized() * s) * wide;
            let side = (end - h).normalized().perp() * 0.02;
            out.push(Thing::new(vec![h - side, end - side, end + side, h + side], 0.0, 2.1, 0.0));
        }
    }
    out
}

/// Whether the line of sight from `eye` to `to` is free of `things`, leaving out number `own`.
fn sees(eye: Vec3, to: Vec3, things: &[Thing], own: usize) -> bool {
    let (p, q) = (eye.xy(), to.xy());
    let far = p.dist(q);
    if far < 1e-6 {
        return false;
    }
    let way = Bounds2::new(p, q);
    !things.iter().enumerate().any(|(k, t)| {
        k != own
            && way.intersects(&t.around)
            && crossing(&t.outline, p, q).is_some_and(|(a, b)| {
                let z = |s: f64| eye.z + (to.z - eye.z) * s;
                (a * far < far - 0.02) && z(a).max(z(b)) > t.low && z(a).min(z(b)) < t.high
            })
    })
}

/// Which part of the way from `p` to `q` is over an outline, as shares of the way: from where it
/// first enters to where it last leaves.
fn crossing(outline: &[Vec2], p: Vec2, q: Vec2) -> Option<(f64, f64)> {
    let d = q - p;
    let mut span: Option<(f64, f64)> = None;
    let mut add = |s: f64| span = Some(span.map_or((s, s), |x| (x.0.min(s), x.1.max(s))));
    for (a, b) in poly::edges(outline) {
        let e = b - a;
        let k = d.cross(e);
        if k.abs() < 1e-12 {
            continue;
        }
        let (s, t) = ((a - p).cross(e) / k, (a - p).cross(d) / k);
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            add(s);
        }
    }
    if point_in_polygon(outline, p) {
        add(0.0);
    }
    if point_in_polygon(outline, q) {
        add(1.0);
    }
    span
}

/// One picture: from where, which way (level), and how wide.
#[derive(Clone, Copy)]
struct Shot {
    eye: Vec3,
    dir: Vec2,
    fov: f64,
}

impl Shot {
    /// Where a point is in the picture: -1 to 1 from left to right, and upwards in the same unit;
    /// `None` behind it.
    fn place(&self, p: Vec3) -> Option<(f64, f64)> {
        let v = p.xy() - self.eye.xy();
        let ahead = v.dot(self.dir);
        let half = (self.fov / 2.0).tan();
        (ahead > 0.05).then(|| (-v.dot(self.dir.perp()) / (ahead * half), (p.z - self.eye.z) / (ahead * half)))
    }
    fn holds(&self, p: Vec3) -> bool {
        self.place(p).is_some_and(|(x, y)| x.abs() < FRAME && y.abs() < FRAME * FORMAT)
    }
}

/// Points of a thing that tell how much of it is seen.
fn marks(t: &Thing) -> impl Iterator<Item = Vec3> + '_ {
    let c = Bounds2::from_points(t.outline.iter().copied()).center();
    let tall = t.high - t.low;
    t.outline.iter().flat_map(move |p| [0.3, 0.85].map(|k| p.lerp(c, 0.12).to3(t.low + k * tall))).chain([c.to3(t.high - 0.05 * tall)])
}

/// The marks of all things, and which of them nothing hides from a place.
fn visible(eye: Vec3, things: &[Thing]) -> Vec<Vec<(Vec3, bool)>> {
    let look = |(k, t): (usize, &Thing)| marks(t).map(|m| (m, t.weight > 0.0 && sees(eye, m, things, k))).collect();
    things.iter().enumerate().map(look).collect()
}

/// How good a picture of the room `f` is, in steps far above the last digits of a coordinate: which
/// of two equal places is taken must not depend on where on the sheet the plan is.
fn rate(s: &Shot, f: &Face, things: &[Thing], seen: &[Vec<(Vec3, bool)>], openings: &[Vec2]) -> f64 {
    let (p, ahead) = (s.eye.xy(), s.dir);
    let mut score = 0.0;
    let (mut left, mut all) = (0.0, 0.0);
    // In a small room everything is close.
    let close = (0.3 * f.area.max(0.0).sqrt()).clamp(0.5, 1.5);
    for (t, marks) in things.iter().zip(seen) {
        let (mut seen, mut mid) = (0.0, 0.0);
        for (m, _) in marks.iter().filter(|(m, free)| *free && s.holds(*m)) {
            seen += 1.0;
            mid += s.place(*m).map_or(0.0, |x| x.0);
        }
        let n = marks.len().max(1) as f64;
        if seen > 0.0 {
            // (Some of everything rather than all of one thing, but better whole than cut by the
            // picture's edge.)
            let cut = marks.iter().filter(|(m, free)| *free && !s.holds(*m)).count() as f64;
            let part = t.weight * (0.5 * (3.0 * seen / n).min(1.0) + 0.5 * seen / n - 0.25 * cut / n);
            score += part;
            left += part * mid / seen;
            all += part;
        }
        // Whatever reaches up to the lens right before it fills the picture.
        if let Some(near) = poly::closest(&t.outline, p) {
            let v = near - p;
            let inside = v.normalized().dot(ahead) > (s.fov * 0.5).cos();
            let into = t.low < s.eye.z + 0.45 && t.solid > s.eye.z - 0.45;
            if inside && into {
                score -= 4.0 * ((BEFORE_LENS - v.len()) / BEFORE_LENS).max(0.0);
                score -= 1.5 * ((close - v.len()) / close).max(0.0) * (t.solid - t.low).min(1.0);
            }
        }
    }
    // Things on both sides of the middle.
    if all > 0.0 {
        score -= 1.2 * (left / all).abs() * all.min(4.0);
    }
    // Depth, and nothing that fills one side: neither a wall nor a tall cupboard.
    let tall = || things.iter().filter(|t| t.low < s.eye.z && t.solid > s.eye.z + 0.15).map(|t| &t.outline);
    let free = |a: f64| {
        let d = ahead.rotate(a * s.fov);
        std::iter::once(&f.clear).chain(&f.holes).chain(tall()).filter_map(|r| poly::ray(r, p, d)).fold(30.0, f64::min)
    };
    score += 0.25 * free(0.0).min(8.0);
    score -= [-0.43, -0.3, -0.15, 0.0, 0.15, 0.3, 0.43].iter().map(|k| (1.2 - free(*k)).max(0.0) * 1.2).sum::<f64>();
    score -= SCREENED * (screened(s, free) - SLIVER).max(0.0);
    // Daylight and the view out.
    let windows = openings.iter().filter(|w| s.holds(w.to3(s.eye.z))).count();
    ((score + 0.6 * (windows as f64).min(2.0)) * 1e6).round() / 1e6
}

/// How much of the picture's width is taken by what comes in from its left or right edge and stands
/// before the rest: the end of a cupboard, an open door, the corner of a wall. `free` is how far
/// one sees at a share of the lens' angle.
fn screened(s: &Shot, free: impl Fn(f64) -> f64) -> f64 {
    // Depths at even steps across the picture.
    let half = (s.fov / 2.0).tan();
    let depths: Vec<f64> = (0..=COLUMNS)
        .map(|i| {
            let a = ((2.0 * i as f64 / COLUMNS as f64 - 1.0) * half).atan();
            free(a / s.fov) * a.cos()
        })
        .collect();
    // Up to the first edge behind which it goes on much further.
    let from = |row: &[f64]| row.windows(2).position(|w| matches!(w, [near, far] if *far > near * BEHIND)).map_or(0, |i| i + 1);
    let (mut left, mut right) = (depths.clone(), depths);
    right.reverse();
    left.truncate(COLUMNS / 2 + 1);
    right.truncate(COLUMNS / 2 + 1);
    (from(&left) + from(&right)) as f64 / COLUMNS as f64
}

/// Height of the eyes in a room.
fn eye(kind: Option<RoomKind>, ceiling: f64) -> f64 {
    let z: f64 = match kind {
        Some(RoomKind::Kitchen | RoomKind::Laundry | RoomKind::Hall) => 1.5,
        _ => 1.4,
    };
    z.min(ceiling * 0.6)
}

/// The width of the lens for a room.
fn lens(area: f64) -> f64 {
    (95.0 - (area.max(0.0).sqrt() - 2.2) * 6.0).clamp(68.0, 95.0).to_radians()
}

/// What the views of a room are chosen from.
struct Inside<'a> {
    f: &'a Face,
    /// The weightiest first, then the doors.
    things: Vec<Thing>,
    windows: Vec<Vec2>,
    ways: Vec<Vec2>,
    /// Height of the eyes.
    z: f64,
}

impl Inside<'_> {
    /// Everything the choice depends on, to the last bit.
    fn key(&self) -> Vec<u64> {
        let mut k = vec![self.z.to_bits(), self.f.area.to_bits(), self.f.holes.len() as u64];
        points_key(&mut k, &[self.f.at]);
        points_key(&mut k, &self.f.clear);
        self.f.holes.iter().for_each(|h| points_key(&mut k, h));
        points_key(&mut k, &self.windows);
        points_key(&mut k, &self.ways);
        things_key(&mut k, &self.things);
        k
    }
}

/// The views chosen last, by everything the choice depended on. Choosing them takes far longer than
/// everything else in a room, and most changes of a plan leave most of them as they were.
struct Known<T>(Mutex<Vec<(Vec<u64>, T)>>);

static ROOMS: Known<Vec<Shot>> = Known(Mutex::new(Vec::new()));
static OUTSIDE: Known<Option<View>> = Known(Mutex::new(Vec::new()));
const MAX_KNOWN: usize = 256;

impl<T: Clone> Known<T> {
    fn get(&self, key: Vec<u64>, choose: impl FnOnce() -> T) -> T {
        let known = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(v) = known().iter().find(|(k, _)| *k == key).map(|x| x.1.clone()) {
            return v;
        }
        let v = choose();
        let mut l = known();
        if l.len() >= MAX_KNOWN {
            l.drain(..MAX_KNOWN / 2);
        }
        l.push((key, v.clone()));
        v
    }
}

fn points_key(k: &mut Vec<u64>, l: &[Vec2]) {
    k.push(l.len() as u64);
    k.extend(l.iter().flat_map(|p| [p.x.to_bits(), p.y.to_bits()]));
}

fn things_key(k: &mut Vec<u64>, l: &[Thing]) {
    k.push(l.len() as u64);
    l.iter().for_each(|t| points_key(k, &t.outline));
    k.extend(l.iter().flat_map(|t| [t.low, t.high, t.solid, t.weight].map(f64::to_bits)));
}

/// The best view of a room; of a large one also the best views of what the first does not show.
pub(super) fn interior(g: &Ground, room: usize, name: &str) -> Vec<Made> {
    let Some(f) = g.rooms.faces.get(room) else { return Vec::new() };
    let mut things: Vec<Thing> = g.items.iter().filter(|i| f.contains(i.center()) || f.contains(i.at + i.front * 0.05)).map(thing).collect();
    things.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    things.truncate(MAX_THINGS);
    things.extend(leaves(g).into_iter().filter(|t| t.outline.iter().any(|p| f.contains(*p))).take(MAX_THINGS));
    // Windows, and the ways in with the direction into the room.
    let (mut windows, mut ways) = (Vec::new(), Vec::new());
    for (i, w) in g.walls.iter().enumerate() {
        for o in &w.opens {
            let s = (o.s0 + o.s1) / 2.0;
            let (l, r) = g.rooms.beside(i, s);
            if l != Some(room) && r != Some(room) {
                continue;
            }
            let into = if l == Some(room) { w.c.tangent(s).perp() } else { -w.c.tangent(s).perp() };
            let at = w.c.at(s) + into * (w.t / 2.0 + 0.1);
            match o.kind {
                OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::SlidingDoor | OpeningKind::Hole => ways.push(at),
                _ => windows.push(at),
            }
        }
    }
    let z = eye(g.kinds.get(room).copied().flatten(), g.ceilings.get(room).copied().unwrap_or(2.7));
    let inside = Inside { f, things, windows, ways, z };
    let shots = ROOMS.get(inside.key(), || best_views(inside));
    let named = |i: usize| if i == 0 { format!("Camera {name}") } else { format!("Camera {name} {}", i + 1) };
    shots.into_iter().enumerate().map(|(i, s)| camera(named(i), s.eye, s.dir.to3(0.0), s.fov)).collect()
}

fn best_views(i: Inside) -> Vec<Shot> {
    let Inside { f, mut things, windows, ways, z } = i;
    let ring = || std::iter::once(&f.clear).chain(&f.holes);
    // Room for a person with a camera: not in something that reaches up to it, nor in a door.
    let free = |p: Vec2, edge: f64| {
        f.contains(p)
            && ring().filter_map(|r| poly::closest(r, p)).all(|q| q.dist(p) >= edge)
            && !things.iter().any(|t| {
                t.high > 0.1
                    && t.low < z + 0.2
                    && (point_in_polygon(&t.outline, p) || poly::closest(&t.outline, p).is_some_and(|q| q.dist(p) < ROOMY.min(edge)))
            })
    };
    let b = Bounds2::from_points(f.clear.iter().copied());
    let (w, d) = (b.width() - 2.0 * EDGE - 0.02, b.height() - 2.0 * EDGE - 0.02);
    let steps = |l: f64| ((l / 0.2).ceil() as usize).clamp(1, STEPS);
    let (nx, ny) = (steps(w), steps(d));
    let mut places: Vec<Vec2> = Vec::new();
    for i in 0..=nx {
        for j in 0..=ny {
            let p = b.min + Vec2::new(EDGE + 0.01 + w.max(0.0) * i as f64 / nx as f64, EDGE + 0.01 + d.max(0.0) * j as f64 / ny as f64);
            if free(p, EDGE) {
                places.push(p);
            }
        }
    }
    places.extend(ways.into_iter().filter(|p| free(*p, 0.05)));
    let fov = lens(f.area);
    // (Every mark is compared with every side of every outline: fewer places in very full rooms.)
    let every = places.len() * things.len() * things.len() * 36 / MAX_CHECKS + 1;
    let all: f64 = things.iter().map(|t| t.weight).sum();
    let mut out: Vec<Shot> = Vec::new();
    while let Some(s) = best(f, &things, &windows, places.iter().copied().step_by(every), z, fov) {
        out.push(s);
        // What has been shown counts for little now.
        let seen = visible(s.eye, &things);
        for (t, marks) in things.iter_mut().zip(seen) {
            let part = marks.iter().filter(|(m, free)| *free && s.holds(*m)).count() as f64 / marks.len().max(1) as f64;
            t.weight *= 1.0 - 0.95 * (1.6 * part).min(1.0);
        }
        let left: f64 = things.iter().map(|t| t.weight).sum();
        if out.len() >= MAX_VIEWS || f.area < 25.0 * out.len() as f64 || left < 0.3 * all {
            break;
        }
    }
    out
}

/// The best view from one of `places`, with the eyes at `z`.
fn best(f: &Face, things: &[Thing], windows: &[Vec2], places: impl Iterator<Item = Vec2>, z: f64, fov: f64) -> Option<Shot> {
    // An empty room is shown along its length.
    let (mut sum, mut n) = (f.at * 0.01, 0.01);
    for t in things {
        sum += Bounds2::from_points(t.outline.iter().copied()).center() * t.weight;
        n += t.weight;
    }
    let middle = sum / n;
    let mut good: Vec<(f64, Shot)> = Vec::new();
    let try_at = |eye: Vec3, dirs: &mut dyn Iterator<Item = Vec2>, good: &mut Vec<(f64, Shot)>| {
        let seen = visible(eye, things);
        let shots = dirs.map(|dir| Shot { eye, dir, fov });
        good.extend(shots.map(|s| (rate(&s, f, things, &seen, windows), s)).max_by(|a, b| a.0.total_cmp(&b.0)));
    };
    for p in places {
        let to = (middle - p).normalized();
        let to = if to.len() > 0.5 { to } else { Vec2::X };
        try_at(p.to3(z), &mut (-5..=5).map(|turn| to.rotate(f64::from(turn) * 0.14)), &mut good);
    }
    // The best places again, a little lower and higher and turned a little.
    good.sort_by(|a, b| b.0.total_cmp(&a.0));
    good.truncate(12);
    for (_, s) in good.clone() {
        for h in LOWER {
            try_at(s.eye.xy().to3(z + h), &mut [-0.07, 0.0, 0.07].into_iter().map(|t| s.dir.rotate(t)), &mut good);
        }
    }
    good.into_iter().reduce(|a, b| if b.0 > a.0 + 1e-9 { b } else { a }).map(|b| b.1)
}

fn camera(name: String, at: Vec3, to: Vec3, fov: f64) -> Made {
    let mut m = Made::new(name, Category3d::Generic, Shape3d::Camera { fov, ortho: 0.0, exposure: 0.0 }, at, "cameras");
    m.place = Place::Look { at, to };
    m
}

/// Which way the entrance looks: an outer door, best into a hall or a living room.
fn entrance(g: &Ground) -> Option<Vec2> {
    let mut found: Option<(f64, Vec2)> = None;
    for (i, w) in g.walls.iter().enumerate() {
        for o in w.opens.iter().filter(|o| matches!(o.kind, OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::GarageDoor)) {
            let s = (o.s0 + o.s1) / 2.0;
            let (room, out) = match g.rooms.beside(i, s) {
                (Some(l), None) => (l, -w.c.tangent(s).perp()),
                (None, Some(r)) => (r, w.c.tangent(s).perp()),
                _ => continue,
            };
            if !(g.on_ground)(w.c.at(s)) {
                continue;
            }
            let kind = match g.kinds.get(room).copied().flatten() {
                Some(RoomKind::Hall) => 2.0,
                Some(RoomKind::Living) => 1.5,
                Some(RoomKind::Garage | RoomKind::Laundry | RoomKind::Plant | RoomKind::Storage) => 0.2,
                _ => 1.0,
            };
            let v = kind + (o.s1 - o.s0);
            if found.is_none_or(|e| v > e.0) {
                found = Some((v, out));
            }
        }
    }
    found.map(|e| e.1)
}

/// Which way the garden lies: where the pool and the terrace are, else where most of the glass
/// looks to.
fn garden(g: &Ground, house: &[Vec2]) -> Option<Vec2> {
    let c = Bounds2::from_points(house.iter().copied()).center();
    let mut sum = Vec2::ZERO;
    for p in &g.outdoors {
        let q = Bounds2::from_points(p.iter().copied()).center();
        sum += (q - c).normalized() * poly::area(p).sqrt() * 2.0;
    }
    if sum.len() < 1.0 {
        for (i, w) in g.walls.iter().enumerate() {
            for o in w
                .opens
                .iter()
                .filter(|o| !matches!(o.kind, OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::GarageDoor | OpeningKind::Hole))
            {
                let s = (o.s0 + o.s1) / 2.0;
                if !(g.on_ground)(w.c.at(s)) {
                    continue;
                }
                match g.rooms.beside(i, s) {
                    (Some(_), None) => sum += -w.c.tangent(s).perp() * (o.s1 - o.s0),
                    (None, Some(_)) => sum += w.c.tangent(s).perp() * (o.s1 - o.s0),
                    _ => {}
                }
            }
        }
    }
    (sum.len() > 0.5).then(|| sum.normalized())
}

/// The views from outside: of the entrance, and of the garden when it is on another side.
pub(super) fn exterior(g: &Ground, ground: f64) -> Vec<Made> {
    let Some(house) = g.house else { return Vec::new() };
    let front = entrance(g).unwrap_or(Vec2::new(0.0, -1.0));
    let mut out = Vec::new();
    out.extend(outside(g, house, front, ground, false).map(|s| camera("Camera exterior".into(), s.0, s.1, s.2)));
    if let Some(back) = garden(g, house).filter(|b| b.dot(front) < 0.5) {
        out.extend(outside(g, house, back, ground, true).map(|s| camera("Camera garden".into(), s.0, s.1, s.2)));
    }
    out
}

/// Where the eye is, where it looks and how wide.
type View = (Vec3, Vec3, f64);

/// A view of the whole house from about the side `front`, over whatever is in the way.
fn outside(g: &Ground, house: &[Vec2], front: Vec2, ground: f64, garden: bool) -> Option<View> {
    let c = Bounds2::from_points(house.iter().copied()).center();
    let mut near: Vec<&Item> = g.items.iter().filter(|i| !g.rooms.indoors(i.center()) && (g.on_ground)(i.center())).collect();
    near.sort_by(|a, b| a.center().dist(c).total_cmp(&b.center().dist(c)));
    let around: Vec<Thing> = near
        .into_iter()
        .take(2 * MAX_THINGS)
        .flat_map(|i| {
            let mut t = thing(i);
            // The eye looks through under a crown, and under a roof on posts.
            let (c, tall) = (i.center(), t.high - t.low);
            let mut trunk = None;
            t.low += match i.id.split('.').next() {
                Some("tree") => {
                    let r = (0.05 * i.w).max(0.1);
                    let outline = [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(x, y)| c + Vec2::new(x, y)).to_vec();
                    trunk = Some(Thing::new(outline, t.low, t.high, 0.0));
                    0.3 * tall
                }
                Some("carport" | "pergola" | "umbrella") => 0.85 * tall,
                _ => 0.0,
            };
            std::iter::once(t).chain(trunk)
        })
        .chain(g.fences.iter().map(|(p, h)| Thing::new(p.clone(), ground - 0.1, *h, 0.0)).take(MAX_THINGS))
        .collect();
    let mut key = vec![u64::from(garden), ground.to_bits(), g.height.to_bits(), g.fences.len() as u64];
    points_key(&mut key, &[front, g.sun]);
    points_key(&mut key, house);
    things_key(&mut key, &around);
    g.fences.iter().for_each(|(p, h)| {
        points_key(&mut key, p);
        key.push(h.to_bits());
    });
    g.outdoors.iter().for_each(|p| points_key(&mut key, p));
    OUTSIDE.get(key, || best_outside(g, house, front, ground, garden, &around))
}

fn best_outside(g: &Ground, house: &[Vec2], front: Vec2, ground: f64, garden: bool, around: &[Thing]) -> Option<View> {
    let c = Bounds2::from_points(house.iter().copied()).center();
    // The points of the walls that show whether the house is seen.
    let mut face: Vec<(Vec2, Vec2)> = Vec::new();
    let turn = if bidcad_geom::shoelace(house) > 0.0 { -1.0 } else { 1.0 };
    for (a, b) in poly::edges(house) {
        let n = (b - a).normalized().perp() * turn;
        let k = ((a.dist(b) / 1.5).ceil() as usize).clamp(1, 40);
        if face.len() > 150 {
            break;
        }
        face.extend((0..k).map(|i| (a.lerp(b, (i as f64 + 0.5) / k as f64) + n * 0.02, n)));
    }
    // A garden is shown with its pool and terrace.
    let mut shown: Vec<Vec2> = house.to_vec();
    if garden {
        shown.extend(g.outdoors.iter().flatten().filter(|p| p.dist(c) < 40.0).copied());
    }
    let widest = if garden { 84f64 } else { 74f64 }.to_radians();
    let middle = Bounds2::from_points(shown.iter().copied()).center();
    let mut best: Option<(f64, Vec3, Vec3, f64)> = None;
    for step in -7..=7i32 {
        let d = front.rotate(f64::from(step) * 9f64.to_radians());
        // Far enough for all of it to be in an ordinary picture, or as far as the garden goes.
        let far = shown.iter().map(|p| (*p - middle).dot(d.perp()).abs() / 0.53 + (*p - middle).dot(d)).fold(0.0, f64::max);
        let fence = g.fences.iter().filter_map(|f| poly::ray(&f.0, middle, d)).filter(|s| *s > 3.0).fold(f64::INFINITY, f64::min) - 0.7;
        let mut places = vec![(far, 1.6), (far * 0.8, 1.6), (far, 2.6), (far, 4.0), (far, 5.5), (far * 1.05, 7.5)];
        if fence < far {
            places.extend([(fence, 1.6), (fence, 2.2), (fence, 3.2)]);
        }
        for (distance, tall) in places {
            let p = middle + d * distance;
            let eye = p.to3(ground + tall);
            let beside = |t: &Thing| {
                let near = point_in_polygon(&t.outline, p) || poly::closest(&t.outline, p).is_some_and(|q| q.dist(p) < 0.5);
                near && t.low < eye.z + 0.3 && t.high > eye.z - 1.5
            };
            if point_in_polygon(house, p) || around.iter().any(beside) {
                continue;
            }
            // Aim at the middle of what is shown, as wide as it needs.
            let to = (middle - p).normalized();
            let turns = Bounds2::from_points(shown.iter().map(|q| Vec2::new(to.cross(*q - p).atan2(to.dot(*q - p)), 0.0)));
            let dir = to.rotate((turns.min.x + turns.max.x) / 2.0);
            let fov = (turns.width() + 6f64.to_radians()).clamp(50f64.to_radians(), widest);
            let shot = Shot { eye, dir, fov };
            // How much of the walls that look here is seen, and how much of it has the sun.
            let (mut seen, mut lit, mut all) = (0.0, 0.0, 0.0);
            for (q, n) in &face {
                let facing = (p - *q).normalized().dot(*n);
                if facing <= 0.05 {
                    continue;
                }
                all += facing;
                let part = [0.15, 0.4, 0.75].iter().filter(|k| sees(eye, q.to3(g.height * **k), around, usize::MAX)).count() as f64 / 3.0;
                seen += facing * part;
                lit += facing * part * n.dot(g.sun).max(0.0);
            }
            if all <= 0.0 {
                continue;
            }
            // From the corner two sides are seen; the eyes of a person are better than a mast.
            let slant = 1.0 - ((f64::from(step.abs()) - 3.0).abs() / 3.0).min(1.0);
            let mut v = 3.0 * seen / all + 1.2 * lit / all + 0.7 * slant - 0.16 * (tall - 1.6) - 0.05 * f64::from(step.abs());
            // An ordinary lens, all of it in the picture, and nothing large right in front.
            v -= (fov.to_degrees() - 60.0).max(0.0) * 0.02;
            v -= 3.0 * shown.iter().filter(|q| shot.place(q.to3(eye.z)).is_none_or(|x| x.0.abs() > 1.0)).count() as f64 / shown.len().max(1) as f64;
            let close = |t: &Thing| {
                let near = poly::closest(&t.outline, p)?;
                let seen = shot.place(near.to3(eye.z)).is_some_and(|x| x.0.abs() < 1.05);
                (seen && t.high > eye.z - 0.3).then(|| (1.0 - near.dist(p) / 7.0).max(0.0))
            };
            v -= 1.5 * around.iter().filter_map(close).fold(0.0, f64::max);
            // A garden wall may only cover the lowest part of the picture.
            let covered = [-0.8, -0.4, 0.0, 0.4, 0.8].iter().filter(|k| {
                let ray = dir.rotate(f64::atan(**k * (fov / 2.0).tan()));
                g.fences
                    .iter()
                    .any(|(f, high)| poly::ray(f, p, ray).is_some_and(|s| s < distance && (high - eye.z) / s > -0.75 * FORMAT * (fov / 2.0).tan()))
            });
            // (Behind the house there may be as many as there are.)
            v -= 0.6 * covered.count() as f64;
            if garden {
                let n = g.outdoors.iter().flatten().count().max(1) as f64;
                let open = g.outdoors.iter().flatten().filter(|q| sees(eye, q.to3(ground + 0.1), around, usize::MAX)).count() as f64;
                v += 1.5 * open / n + 0.12 * (tall - 1.6);
            }
            if best.as_ref().is_none_or(|b| v > b.0 + 1e-9) {
                // Look at the middle of the walls; from higher up, at their foot.
                let at = if tall > 2.0 { g.height * 0.3 } else { g.height * 0.55 };
                let up = (at - eye.z) / distance.max(1.0);
                best = Some((v, eye, dir.to3(if up.abs() < 0.03 { 0.0 } else { up }), fov));
            }
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_hides_what_is_low_behind_it() {
        let square = |x: f64, low: f64, high: f64| {
            Thing::new(vec![Vec2::new(x, -1.0), Vec2::new(x + 1.0, -1.0), Vec2::new(x + 1.0, 1.0), Vec2::new(x, 1.0)], low, high, 1.0)
        };
        let eye = Vec3::new(0.0, 0.0, 1.4);
        let list = [square(1.0, 0.0, 0.8), square(3.0, 0.0, 0.5)];
        assert!(!sees(eye, Vec3::new(3.0, 0.0, 0.1), &list, 1));
        assert!(sees(eye, Vec3::new(9.0, 0.0, 1.2), &list, 9));
        // Under a lamp that hangs higher.
        assert!(sees(eye, Vec3::new(9.0, 0.0, 1.4), &[square(1.0, 1.6, 2.7)], 9));
        let s = Shot { eye, dir: Vec2::X, fov: 1.5 };
        assert!(s.holds(Vec3::new(3.0, 1.0, 1.0)) && !s.holds(Vec3::new(-3.0, 0.0, 1.4)) && !s.holds(Vec3::new(1.0, 0.0, 0.0)));
        assert!(s.place(Vec3::new(3.0, -1.0, 1.4)).unwrap().0 > 0.0, "the right side is positive");
    }

    #[test]
    fn small_rooms_get_wide_lenses() {
        assert!((lens(4.0).to_degrees() - 95.0).abs() < 1e-9 && lens(16.0) < lens(8.0) && (lens(100.0).to_degrees() - 68.0).abs() < 1e-9);
    }
}
