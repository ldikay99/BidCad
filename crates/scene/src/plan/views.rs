//! Where to stand to show the plan: in each room the place from which most of what is in it is
//! seen, and outside the views of the entrance and of the garden.
//!
//! Places are compared by the plan's outlines and the heights of things alone: what is seen from
//! a place is what the lines of sight reach.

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
/// Heights tried besides that of the eyes in a room.
const LOWER: [f64; 3] = [-0.2, -0.1, 0.1];
/// Most things looked at in one room, and most outside.
const MAX_THINGS: usize = 60;
/// About how many comparisons one room may take.
const MAX_CHECKS: usize = 4_000_000;
/// Places tried along one side of a room.
const STEPS: usize = 16;

/// Something that can be seen, or be in the way.
struct Thing {
    outline: Vec<Vec2>,
    low: f64,
    high: f64,
    /// How much a view gains by it.
    weight: f64,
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
    /// Height of the outer walls and of the ceilings.
    pub height: f64,
    pub ceiling: f64,
    /// How far doors stand open, 0 to 1.
    pub door_open: f64,
    /// Towards the sun.
    pub sun: Vec2,
}

/// How much a view gains by an object.
fn worth(i: &Item) -> f64 {
    match i.id.split('.').next().unwrap_or_default() {
        "rug" | "switch" | "receptacle" | "smoke" | "diffuser" | "grille" | "fan" => 0.0,
        "bed" | "sofa" | "kitchen" | "bathtub" | "vanity" | "shower" | "desk" | "range" | "fireplace" | "piano" => 3.0,
        "table" if i.id != "table.side" => 2.5,
        "cabinet" if i.id == "cabinet.base" => 2.5,
        "toilet" | "basin" | "bidet" | "hood" | "tv" | "washer" | "cooktop" => 1.5,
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
    // The lamp or the mirror of what stands lower.
    let high = match i.id {
        "nightstand" => high + 0.4,
        "bed.double" | "bed.single" => high + 0.5,
        "vanity" => high + 1.1,
        "tv.unit" => high + 0.7,
        _ => high,
    };
    Thing { outline: i.outline().to_vec(), low, high, weight: worth(i) }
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
            out.push(Thing { outline: vec![h - side, end - side, end + side, h + side], low: 0.0, high: 2.1, weight: 0.0 });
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
    !things.iter().enumerate().any(|(k, t)| {
        k != own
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

/// How good a picture of the room `f` is.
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
            // (Some of everything rather than all of one thing.)
            let part = t.weight * f64::sqrt(seen / n);
            score += part;
            left += part * mid / seen;
            all += part;
        }
        // Whatever reaches up to the lens right before it fills the picture.
        if let Some(near) = poly::closest(&t.outline, p) {
            let v = near - p;
            let inside = v.normalized().dot(ahead) > (s.fov * 0.5).cos();
            let into = t.low < s.eye.z + 0.45 && t.high > s.eye.z - 0.45;
            if inside && into {
                score -= 4.0 * ((BEFORE_LENS - v.len()) / BEFORE_LENS).max(0.0);
                score -= 1.5 * ((close - v.len()) / close).max(0.0) * (t.high - t.low).min(1.0);
            }
        }
    }
    // Things on both sides of the middle.
    if all > 0.0 {
        score -= 1.2 * (left / all).abs() * all.min(4.0);
    }
    // Depth, and no wall that fills one side.
    let free = |a: f64| {
        let d = ahead.rotate(a);
        std::iter::once(&f.clear).chain(&f.holes).filter_map(|r| poly::ray(r, p, d)).fold(30.0, f64::min)
    };
    let half = s.fov / 2.0;
    score += 0.25 * free(0.0).min(8.0);
    score -= [-0.85, 0.85].iter().map(|k| (1.0 - free(k * half)).max(0.0) * 1.5).sum::<f64>();
    // Daylight and the view out.
    let windows = openings.iter().filter(|w| s.holds(w.to3(s.eye.z))).count();
    score + 0.8 * (windows as f64).min(2.0)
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

/// The best view of a room.
pub(super) fn interior(g: &Ground, room: usize, name: &str) -> Option<Made> {
    let f = g.rooms.faces.get(room)?;
    let mut things: Vec<Thing> = g.items.iter().filter(|i| f.contains(i.center()) || f.contains(i.at + i.front * 0.05)).map(thing).collect();
    things.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    things.truncate(MAX_THINGS);
    let solid = things.len();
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
    let ring = || std::iter::once(&f.clear).chain(&f.holes);
    let z = eye(g.kinds.get(room).copied().flatten(), g.ceiling);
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
    // An empty room is shown along its length.
    let middle = {
        let (mut sum, mut n) = (f.at * 0.01, 0.01);
        for t in things.iter().take(solid) {
            sum += Bounds2::from_points(t.outline.iter().copied()).center() * t.weight;
            n += t.weight;
        }
        sum / n
    };
    let mut good: Vec<(f64, Shot)> = Vec::new();
    let try_at = |eye: Vec3, dirs: &mut dyn Iterator<Item = Vec2>, good: &mut Vec<(f64, Shot)>| {
        let seen = visible(eye, &things);
        let shots = dirs.map(|dir| Shot { eye, dir, fov });
        good.extend(shots.map(|s| (rate(&s, f, &things, &seen, &windows), s)).max_by(|a, b| a.0.total_cmp(&b.0)));
    };
    // (Every mark is compared with every side of every outline: fewer places in very full rooms.)
    let every = places.len() * things.len() * things.len() * 36 / MAX_CHECKS + 1;
    for p in places.into_iter().step_by(every) {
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
    let best = good.into_iter().reduce(|a, b| if b.0 > a.0 + 1e-9 { b } else { a });
    let (_, s) = best?;
    Some(camera(format!("Camera {name}"), s.eye, s.dir.to3(0.0), s.fov))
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
    let Some(house) = g.rooms.outlines.first() else { return Vec::new() };
    let front = entrance(g).unwrap_or(Vec2::new(0.0, -1.0));
    let mut out = Vec::new();
    out.extend(outside(g, house, front, ground, false).map(|s| camera("Camera exterior".into(), s.0, s.1, s.2)));
    if let Some(back) = garden(g, house).filter(|b| b.dot(front) < 0.5) {
        out.extend(outside(g, house, back, ground, true).map(|s| camera("Camera garden".into(), s.0, s.1, s.2)));
    }
    out
}

/// A view of the whole house from about the side `front`, over whatever is in the way.
fn outside(g: &Ground, house: &[Vec2], front: Vec2, ground: f64, garden: bool) -> Option<(Vec3, Vec3, f64)> {
    let c = Bounds2::from_points(house.iter().copied()).center();
    let around: Vec<Thing> = g
        .items
        .iter()
        .filter(|i| !g.rooms.indoors(i.center()))
        .map(|i| {
            let mut t = thing(i);
            // The eye looks through under a crown, and under a roof on posts.
            t.low += match i.id.split('.').next() {
                Some("tree") => 0.3 * (t.high - t.low),
                Some("carport" | "pergola" | "umbrella") => 0.85 * (t.high - t.low),
                _ => 0.0,
            };
            t
        })
        .chain(g.fences.iter().map(|(p, h)| Thing { outline: p.clone(), low: ground - 0.1, high: *h, weight: 0.0 }))
        .take(400)
        .collect();
    // The points of the walls that show whether the house is seen.
    let mut face: Vec<(Vec2, Vec2)> = Vec::new();
    let turn = if bidcad_geom::shoelace(house) > 0.0 { -1.0 } else { 1.0 };
    for (a, b) in poly::edges(house) {
        let n = (b - a).normalized().perp() * turn;
        let k = ((a.dist(b) / 1.5).ceil() as usize).clamp(1, 40);
        if face.len() > 400 {
            break;
        }
        face.extend((0..k).map(|i| (a.lerp(b, (i as f64 + 0.5) / k as f64) + n * 0.02, n)));
    }
    // A garden is shown with its pool and terrace.
    let mut shown: Vec<Vec2> = house.to_vec();
    if garden {
        shown.extend(g.outdoors.iter().flatten().filter(|p| p.dist(c) < 40.0).copied());
    }
    let fov = if garden { 66f64 } else { 58f64 }.to_radians();
    let half = (fov / 2.0).tan();
    let mut best: Option<(f64, Vec3, Vec3)> = None;
    for step in -6..=6i32 {
        let d = front.rotate(f64::from(step) * 10f64.to_radians());
        // Far enough for all of it to be in the picture; the picture's middle is that of what is
        // shown, not that of the house.
        let far = |c: Vec2| shown.iter().map(|p| (*p - c).dot(d.perp()).abs() / (half * 0.94) + (*p - c).dot(d)).fold(0.0, f64::max);
        let b = Bounds2::from_points(shown.iter().map(|p| Vec2::new((*p - c).dot(d.perp()), (*p - c).dot(d))));
        let aim = c + d.perp() * ((b.min.x + b.max.x) / 2.0);
        let distance = far(aim);
        for (tall, near) in [(1.6, 1.0), (1.6, 0.8), (2.6, 1.0), (4.0, 1.0), (5.5, 1.0), (7.5, 1.05)] {
            let p = aim + d * (distance * near + 0.3);
            let eye = p.to3(ground + tall);
            if point_in_polygon(house, p)
                || around.iter().any(|t| {
                    t.low < eye.z + 0.3
                        && t.high > eye.z - 1.5
                        && (point_in_polygon(&t.outline, p) || poly::closest(&t.outline, p).is_some_and(|q| q.dist(p) < 0.6))
                })
            {
                continue;
            }
            // How much of the walls that look here is seen, and how much of it has the sun.
            let (mut seen, mut lit, mut all) = (0.0, 0.0, 0.0);
            for (q, n) in &face {
                let v = (p - *q).normalized();
                let facing = v.dot(*n);
                if facing <= 0.05 {
                    continue;
                }
                all += facing;
                let part = [0.4, 0.75].iter().filter(|k| sees(eye, q.to3(g.height * **k), &around, usize::MAX)).count() as f64 / 2.0;
                seen += facing * part;
                lit += facing * part * n.dot(g.sun).max(0.0);
            }
            if all <= 0.0 {
                continue;
            }
            let (mut open, mut n) = (0.0, 0.0f64);
            for q in g.outdoors.iter().flatten().filter(|_| garden) {
                n += 1.0;
                open += f64::from(u8::from(sees(eye, q.to3(ground + 0.1), &around, usize::MAX)));
            }
            // From the corner two sides are seen; the eyes of a person are better than a mast.
            let slant = 1.0 - ((f64::from(step.abs()) - 3.0).abs() / 3.0).min(1.0);
            let mut v = 3.0 * seen / all + 1.2 * lit / all + 0.7 * slant - 0.16 * (tall - 1.6) - 0.6 * (1.0 - near) - 0.06 * f64::from(step.abs());
            if garden {
                v += 1.5 * open / n.max(1.0) + 0.1 * (tall - 1.6);
            }
            if best.as_ref().is_none_or(|b| v > b.0 + 1e-9) {
                // Look at the middle of the walls; from higher up, at their foot.
                let to = aim - p;
                let at = if tall > 2.0 { g.height * 0.3 } else { g.height * 0.55 };
                let up = (at - eye.z) / (distance.max(1.0));
                let dir = to.normalized();
                best = Some((v, eye, Vec3::new(dir.x, dir.y, if up.abs() < 0.03 { 0.0 } else { up })));
            }
        }
    }
    best.map(|b| (b.1, b.2, fov))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_hides_what_is_low_behind_it() {
        let square = |x: f64, low: f64, high: f64| Thing {
            outline: vec![Vec2::new(x, -1.0), Vec2::new(x + 1.0, -1.0), Vec2::new(x + 1.0, 1.0), Vec2::new(x, 1.0)],
            low,
            high,
            weight: 1.0,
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
