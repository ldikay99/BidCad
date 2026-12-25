//! How much there is to see from a camera: furniture, trees, water and the building itself against
//! bare walls, lawn and sky.

use std::collections::HashMap;
use std::f64::consts::TAU;

use bidcad_doc::{Category3d, Handle};
use bidcad_geom::{Vec2, Vec3, work};

use super::shots::content;
use super::{Motion, Pose, Room, Solids, heading};

/// A picture with less than this to see is nearly empty.
const EMPTY: f64 = 0.15;
/// Worth this much a thing is one to look at: the building, furniture, a tree, water. A picture outside with less
/// than such a share of them shows only grass, the wall of the plot and sky.
const THING: f64 = 0.5;
const THINGS: f64 = 0.04;
/// With this much it is full enough.
const FULL: f64 = 0.4;
/// How far one looks, and from where on things are small, metres.
const FAR: f64 = 150.0;
const SMALL: f64 = 30.0;
/// What is closer only stands in the way, metres.
const NEAR: f64 = 1.3;
/// Height of a picture over its width.
const TALL: f64 = 9.0 / 16.0;
/// Between two looks around, across and up, radians.
const CELL: f64 = TAU / AROUND as f64;
const AROUND: usize = 60;
/// The lowest look around and how many there are above it.
const LOW: f64 = -45.0 / 360.0 * TAU;
const ROWS: usize = 12;
/// Steps of a turn, radians.
const FINE: f64 = CELL / 2.0;
/// How far down a camera that turns may look, radians.
const TILTS: [f64; 4] = [-0.07, -0.17, -0.27, -0.37];

/// What is worth to be seen.
pub(super) struct Worth<'a> {
    solids: &'a Solids,
    /// Of the rooms, with the walls around them, and their floors.
    rooms: Vec<(Vec2, Vec2, f64)>,
    /// Lowest and highest corner of what belongs to the ground around the building.
    site: HashMap<Handle, (Vec3, Vec3)>,
    ground: f64,
}

/// Turns that show as much as can be seen: when, where to and how far down.
#[derive(Clone, Debug, Default)]
pub(super) struct Turned {
    /// Radians from where it began, one for each place.
    pub turn: Vec<f64>,
    pub tilt: Vec<f64>,
    /// How good its pictures are, up to 1.
    pub value: f64,
}

fn good(seen: f64) -> f64 {
    (seen / FULL).min(1.0) - (1.0 - seen / EMPTY).max(0.0)
}

/// The mean of what `of` says of looks all over a picture.
fn mean(q: &Pose, of: impl Fn(Vec3) -> f64) -> f64 {
    const N: (usize, usize) = (13, 7);
    let (forward, right, wide) = (q.forward(), q.right(), (q.fov / 2.0).tan());
    let up = right.cross(forward);
    let place = |i: usize, n: usize| 2.0 * (i as f64 + 0.5) / n as f64 - 1.0;
    let looks = (0..N.0).flat_map(|i| (0..N.1).map(move |j| (i, j)));
    let sum: f64 = looks.map(|(i, j)| of((forward + right * (place(i, N.0) * wide) + up * (place(j, N.1) * wide * TALL)).normalized())).sum();
    sum / (N.0 * N.1) as f64
}

/// The times, from and to, at which the picture is one that `is` tells.
fn spans(m: &Motion, is: impl Fn(&Pose) -> bool) -> Vec<(f64, f64)> {
    let n = (m.duration() / 0.2).ceil().clamp(1.0, 3000.0) as usize;
    let time = |i: usize| m.duration() * i as f64 / n as f64;
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut open = false;
    for i in 0..=n {
        if work::stop(0.0) {
            break;
        }
        let now = is(&m.at(time(i)));
        match out.last_mut() {
            Some(l) if now && open => l.1 = time(i),
            _ if now => out.push((time(i), time(i))),
            _ => {}
        }
        open = now;
    }
    out
}

impl<'a> Worth<'a> {
    pub fn new(solids: &'a Solids, rooms: &[Room]) -> Worth<'a> {
        const WALL: Vec2 = Vec2 { x: 0.7, y: 0.7 };
        let boxes = rooms.iter().filter_map(|r| {
            let first = *r.outline.first()?;
            let (a, b) =
                r.outline.iter().fold((first, first), |(a, b), p| (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y))));
            Some((a - WALL, b + WALL, r.z))
        });
        Worth {
            solids,
            rooms: boxes.collect(),
            site: solids.things().filter(|t| t.2 == Category3d::Site).map(|(_, h, _, lo, hi)| (h, (lo, hi))).collect(),
            ground: solids.ground().or_else(|| rooms.iter().map(|r| r.z).reduce(f64::min)).unwrap_or(0.0),
        }
    }

    fn of_house(&self, p: Vec3) -> bool {
        self.rooms.iter().any(|(a, b, z)| p.x > a.x && p.y > a.y && p.x < b.x && p.y < b.y && (z - 0.5..z + 4.5).contains(&p.z))
    }

    /// From 0 to 1, and less for what is too close; `inside`: the camera is in the building, and its walls are only walls.
    fn of(&self, eye: Vec3, dir: Vec3, inside: bool) -> f64 {
        let Some((d, at, h, c)) = self.solids.sight(eye, dir, FAR) else { return 0.0 };
        if d < NEAR && !matches!(c, Category3d::Floor | Category3d::Site) {
            return -0.5;
        }
        self.worth(at, h, c, inside) * (SMALL / d.max(1e-6)).min(1.0)
    }

    /// What a thing that is seen at this place is worth, from 0 to 1.
    fn worth(&self, at: Vec3, h: Handle, c: Category3d, inside: bool) -> f64 {
        use Category3d as C;
        match c {
            C::Site => self.site.get(&h).map_or(0.3, |(lo, hi)| {
                let thin = (hi.x - lo.x).min(hi.y - lo.y) < 0.6;
                if lo.z < self.ground - 0.7 {
                    // Water.
                    0.9
                } else if hi.z - lo.z > 0.8 {
                    if thin { 0.05 } else { 0.5 }
                } else {
                    0.35
                }
            }),
            C::Structure | C::Roof if !inside => 0.7,
            _ if content(c) => 1.0,
            C::Window => 0.6,
            _ if !inside && self.of_house(at) => 0.7,
            // Without rooms nobody knows which walls are the building.
            C::Wall if !inside && self.rooms.is_empty() => 0.7,
            _ => 0.1,
        }
    }

    /// How much of a picture is worth to be seen.
    pub fn picture(&self, q: &Pose) -> f64 {
        let inside = self.of_house(q.eye);
        mean(q, |dir| self.of(q.eye, dir, inside))
    }

    /// Whether a picture from outside shows only grass, the wall of the plot and sky: a room is judged by its walls.
    fn only_ground(&self, q: &Pose) -> bool {
        let thing = |dir| self.solids.sight(q.eye, dir, FAR).is_some_and(|(_, at, h, c)| self.worth(at, h, c, false) >= THING);
        !self.of_house(q.eye) && mean(q, |dir| f64::from(u8::from(thing(dir)))) < THINGS
    }

    /// When the camera sees nearly nothing: from, to.
    pub fn bare(&self, m: &Motion) -> Vec<(f64, f64)> {
        spans(m, |q| self.picture(q) < EMPTY)
    }

    /// When a camera outside sees nothing but the ground, the wall of the plot and the sky: from, to.
    pub fn empty(&self, m: &Motion) -> Vec<(f64, f64)> {
        spans(m, |q| self.only_ground(q))
    }

    /// What there is around a place, for looks from `from` over `by` and as far as a picture reaches.
    fn around(&self, eye: Vec3, from: f64, by: f64) -> Vec<Option<[f64; ROWS]>> {
        let inside = self.of_house(eye);
        let mut out = vec![None; AROUND];
        let (first, last) = (from.min(from + by) - 0.9, from.max(from + by) + 0.9);
        let round = out.len().max(1) as i64;
        let rows: [(f64, f64); ROWS] = std::array::from_fn(|j| (LOW + j as f64 * CELL).sin_cos());
        for a in ((first / CELL).floor() as i64..=(last / CELL).ceil() as i64).take(out.len()) {
            if let Some(c) = out.get_mut(a.rem_euclid(round) as usize) {
                let level = heading(a as f64 * CELL);
                let mut row = [0.0; ROWS];
                for (v, (up, along)) in row.iter_mut().zip(rows) {
                    *v = self.of(eye, level * along + Vec3::Z * up, inside);
                }
                *c = Some(row);
            }
        }
        out
    }

    /// Turn by `by` radians while the camera passes these places, `dt` seconds apart, no faster than
    /// it has to nor than `fast` radians a second if that is enough, so that there is always as much
    /// to see as can be: it stays with what is worth it and goes on where there is nothing. `None` when its pictures
    /// cannot be better than `least`.
    pub fn turning(&self, places: &[Vec3], dt: f64, (from, by): (f64, f64), wide: f64, fast: f64, least: f64) -> Option<Turned> {
        let n = places.len();
        let steps = ((by.abs() / FINE).round() as usize).clamp(1, 240);
        let each = by / steps as f64;
        if n < 4 {
            let turn = (0..n).map(|i| by * i as f64 / n.saturating_sub(1).max(1) as f64).collect();
            return Some(Turned { turn, tilt: vec![TILTS[0]; n], value: 0.0 });
        }
        // It rests for the last step.
        let most = ((fast * dt / each.abs().max(1e-6)) as usize).max(steps.div_ceil(n - 3)).clamp(1, 24);
        let pictures: Vec<Vec<Column>> = (0..=steps).map(|j| columns(AROUND, from + each * j as f64, wide)).collect();
        // How good each look from each place is, and how far down.
        let mut looks: Vec<Vec<(f64, f64)>> = Vec::with_capacity(n);
        // As good as it can be with what is known: a picture is worth 1 at most.
        let mut can = n as f64;
        for (i, eye) in places.iter().enumerate() {
            let all = self.around(*eye, from, by);
            let look: Vec<(f64, f64)> = pictures.iter().map(|p| best_tilt(&all, p)).collect();
            // It can be turned only so far here, and has to be able to come to the end.
            let turned = steps.saturating_sub((n - 1 - i) * most)..=(i * most).min(steps);
            can += look.get(turned).unwrap_or_default().iter().map(|l| l.0).fold(f64::NEG_INFINITY, f64::max).min(1.0) - 1.0;
            if can < least * n as f64 - 1e-9 {
                return None;
            }
            looks.push(look);
        }
        let at = |i: usize, j: usize| looks.get(i).and_then(|l| l.get(j)).copied().unwrap_or((0.0, 0.0));
        // The best way to be turned by `j` after a step of `m`, and the step before it.
        let wide_row = most + 1;
        let row = (steps + 1) * wide_row;
        let mut best = vec![f64::NEG_INFINITY; row];
        if let Some(b) = best.first_mut() {
            *b = at(0, 0).0;
        }
        let mut came: Vec<Vec<usize>> = Vec::with_capacity(n);
        for i in 1..n {
            let mut next = vec![f64::NEG_INFINITY; row];
            let mut back = vec![0; row];
            let soft = if i + 1 >= n { 0 } else { most };
            for j in 0..=steps {
                for m in 0..=soft.min(j) {
                    let to = j * wide_row + m;
                    let before = (j - m) * wide_row;
                    let mut top = (f64::NEG_INFINITY, 0);
                    for (k, b) in best.iter().skip(before).take(wide_row).enumerate() {
                        let jerk = m.abs_diff(k) as f64 / most as f64;
                        let v = b - jerk * jerk * 0.5;
                        if v > top.0 {
                            top = (v, k);
                        }
                    }
                    if let (Some(v), Some(b)) = (next.get_mut(to), back.get_mut(to)) {
                        (*v, *b) = (top.0 + at(i, j).0, top.1);
                    }
                }
            }
            best = next;
            came.push(back);
        }
        let value = best.get(steps * wide_row).copied().unwrap_or(f64::NEG_INFINITY);
        let (mut j, mut m) = (steps, 0);
        let mut path = vec![j];
        for back in came.iter().rev() {
            let k = back.get(j * wide_row + m).copied().unwrap_or(0);
            j = j.saturating_sub(m);
            m = k;
            path.push(j);
        }
        path.reverse();
        Some(Turned {
            tilt: path.iter().enumerate().map(|(i, j)| at(i, *j).1).collect(),
            turn: path.iter().map(|j| each * *j as f64).collect(),
            value: if value.is_finite() { value / n as f64 } else { -1.0 },
        })
    }
}

/// One column of the looks around as a part of a picture.
struct Column {
    /// Its place among the looks.
    at: usize,
    /// How much of the picture it is: at the edges more than in the sky around.
    part: f64,
    /// Which of its rows are in the picture, for each of [`TILTS`].
    rows: [[bool; TILTS.len()]; ROWS],
}

/// The columns of `round` looks around that are in a picture in a direction: the same for every place.
fn columns(round: usize, azimuth: f64, wide: f64) -> Vec<Column> {
    let reach = (wide.atan() / CELL).ceil() as i64;
    let middle = (azimuth / CELL).round() as i64;
    let mut out = Vec::new();
    for x in -reach..=reach {
        let a = (middle + x) as f64 * CELL - azimuth;
        let c = a.cos();
        if c < 0.2 || a.tan().abs() > wide {
            continue;
        }
        let row = |j: usize| TILTS.map(|tilt| (LOW + j as f64 * CELL - tilt).tan().abs() / c <= wide * TALL);
        out.push(Column { at: (middle + x).rem_euclid(round.max(1) as i64) as usize, part: 1.0 / (c * c * c), rows: std::array::from_fn(row) });
    }
    out
}

/// How good the best picture of these columns is, and how far down it looks.
fn best_tilt(all: &[Option<[f64; ROWS]>], columns: &[Column]) -> (f64, f64) {
    let mut sums = [(0.0, 0.0); TILTS.len()];
    for k in columns {
        let Some(Some(column)) = all.get(k.at) else { continue };
        for (v, rows) in column.iter().zip(&k.rows) {
            for (s, seen) in sums.iter_mut().zip(rows) {
                if *seen {
                    *s = (s.0 + v * k.part, s.1 + k.part);
                }
            }
        }
    }
    let mut best = (f64::NEG_INFINITY, 0.0);
    for (i, ((sum, all), tilt)) in sums.into_iter().zip(TILTS).enumerate() {
        let v = good(sum / f64::max(all, 1e-9)) - i as f64 * 0.04;
        if v > best.0 {
            best = (v, tilt);
        }
    }
    best
}
