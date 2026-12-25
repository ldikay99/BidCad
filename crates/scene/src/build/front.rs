//! Buildings by rule: storeys round an outline, with their windows, shops, bands, parapets and
//! what stands on the roof. A building is one object of a dozen parts, however many windows it has.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::hash::BuildHasher as _;
use std::sync::Arc;

use bidcad_doc::{Bands3d, Building3d, Front3d, Ground3d, Profile3d};
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::{Cell, Outline, TriMesh, extrude, relief};

use super::body::{Body, Finish, Part, Uv, text};
use super::hash::Fast;
use super::shape::{Eval, outline};
use super::{Res, letters, path};

mod life;

/// Fronts end where the outline turns by more than this (cosine of 25 degrees).
const CORNER: f64 = 0.906;
/// Most windows of one building.
const MAX_WINDOWS: usize = 60_000;
/// Most storeys of one building.
const MAX_STOREYS: u64 = 400;
/// Curves are drawn at least this coarse, metres: every step costs a column of cells.
const TOLERANCE: f64 = 0.008;

const WALL: u16 = 0;
const GLASS: u16 = 1;
/// Lit windows: warm, cool and dim.
const LIT: u16 = 2;
const FRAMES: u16 = 5;
const SHOPS: u16 = 6;
const FASCIA: u16 = 7;
const SIGNS: u16 = 8;
const AWNINGS: u16 = 10;
const BANDS: u16 = 12;
const PARAPET: u16 = 13;
const ROOF: u16 = 14;
const PLANT: u16 = 15;
const TANKS: u16 = 16;
const LIT_SHOPS: u16 = 17;
const LETTERS: u16 = 18;
const COOLERS: u16 = 19;
const ESCAPES: u16 = 20;
const PARTS: [(&str, Finish); 21] = [
    ("wall", Finish::Object),
    ("glass", Finish::Named("window.dark")),
    ("lit", Finish::Named("window.lit")),
    ("lit.cool", Finish::Named("window.lit.cool")),
    ("lit.dim", Finish::Named("window.lit.dim")),
    ("frames", Finish::Named("metal.black")),
    ("shops", Finish::Named("window.dark")),
    ("fascia", Finish::Named("paint.dark")),
    ("signs", Finish::Named(SIGN[0])),
    ("signs.2", Finish::Named(SIGN[1])),
    ("awnings", Finish::Named(CLOTH[0])),
    ("awnings.2", Finish::Named(CLOTH[1])),
    ("bands", Finish::Object),
    ("parapet", Finish::Object),
    ("roof", Finish::Named("roof.membrane")),
    ("plant", Finish::Named("galvanized")),
    ("tanks", Finish::Named("wood.cedar")),
    ("lit.shops", Finish::Named("shop.lit")),
    ("letters", Finish::Named("sign.white")),
    ("coolers", Finish::Named("metal.white")),
    ("escapes", Finish::Named("metal.black")),
];
/// What the shops are called: words that say what they sell and are nobody's name.
const NAMES: [&str; 20] = [
    "CAFE", "BAR", "PIZZA", "BOOKS", "SHOES", "MUSIC", "FLOWERS", "BAKERY", "SUSHI", "OPTICS", "GIFTS", "TOYS", "TEA", "NOODLES", "PHOTO", "BIKES",
    "FASHION", "PHARMACY", "GAMES", "HATS",
];
/// The next of these words for a shop, from the `first` on: none that a shop of the building has,
/// here in `told` or by its own `names`, while there are others.
fn general_word(told: &mut Vec<usize>, names: &str, first: usize) -> &'static str {
    let own = |i: usize| NAMES.get(i).is_some_and(|w| names.split('|').any(|n| n.trim().eq_ignore_ascii_case(w)));
    let next = |told: &[usize]| (0..NAMES.len()).map(|i| (first % NAMES.len() + i) % NAMES.len()).find(|i| !told.contains(i) && !own(*i));
    let i = next(told).or_else(|| {
        told.clear();
        next(told)
    });
    told.extend(i);
    i.and_then(|i| NAMES.get(i)).copied().unwrap_or("BAR")
}

/// The colours of the shops of a building: two of these, by its seed.
const SIGN: [&str; 4] = ["sign.red", "sign.blue", "sign.amber", "sign.green"];
const CLOTH: [&str; 5] = ["fabric.rust", "fabric.green", "fabric.cream", "fabric.blue", "fabric.dark"];

/// The parts of a building with what they are made of when nobody says.
fn parts(b: &Building3d) -> Vec<Part> {
    let pick = |list: &[&'static str], n: u32, k: usize| {
        list.get(((share(b.seed, [7, n, 0, 0, 0]) * list.len() as f64) as usize + k) % list.len().max(1)).copied()
    };
    let mut out: Vec<Part> = PARTS.iter().map(|(n, f)| Part::new(n, *f)).collect();
    let mut set = |part: u16, name: Option<&'static str>| {
        if let Some((p, name)) = out.get_mut(usize::from(part)).zip(name) {
            p.finish = Finish::Named(name);
        }
    };
    for k in 0..2 {
        set(SIGNS + k, pick(&SIGN, 0, usize::from(k)));
        set(AWNINGS + k, pick(&CLOTH, 1, usize::from(k) * 2));
    }
    if b.front == Front3d::Curtain {
        set(FRAMES, Some("aluminium"));
    }
    out
}

/// A stretch of an outline from corner to corner.
#[derive(Clone)]
struct Front {
    points: Vec<Vec2>,
    /// Length from the first point to each.
    at: Vec<f64>,
}

impl Front {
    fn length(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.0)
    }

    /// The point `s` along it, and the direction there.
    fn point(&self, s: f64) -> (Vec2, Vec2) {
        let i = self.at.partition_point(|a| *a <= s).clamp(1, self.at.len().saturating_sub(1).max(1));
        let ends = self.points.get(i - 1).zip(self.points.get(i)).zip(self.at.get(i - 1).zip(self.at.get(i)));
        let Some(((a, b), (from, to))) = ends else { return (self.points.first().copied().unwrap_or_default(), Vec2::X) };
        (a.lerp(*b, ((s - from) / (to - from).max(1e-12)).clamp(0.0, 1.0)), (*b - *a).normalized())
    }

    /// The band along it from `inwards` behind it to `out` before it, and as far past its ends.
    fn strip(&self, inwards: f64, out: f64) -> Vec<Vec2> {
        let n = self.points.len();
        let at = |i: usize| self.points.get(i).copied().unwrap_or_default();
        let place = |i: usize, by: f64| {
            let (before, after) = (at(i.saturating_sub(1)), at((i + 1).min(n.saturating_sub(1))));
            let along = (after - before).normalized();
            let past = if i == 0 {
                -out
            } else if i + 1 == n {
                out
            } else {
                0.0
            };
            at(i) + along * past - along.perp() * by
        };
        (0..n).map(|i| place(i, -inwards)).chain((0..n).rev().map(|i| place(i, out))).collect()
    }

    /// How far `p` is from it, and the place along it that is nearest.
    fn nearest(&self, p: Vec2) -> (f64, f64) {
        let near = |(w, from): (&[Vec2], &f64)| match w {
            [a, b] => {
                let t = ((p - *a).dot(*b - *a) / (*b - *a).len2().max(1e-24)).clamp(0.0, 1.0);
                (p.dist(a.lerp(*b, t)), from + a.dist(*b) * t)
            }
            _ => (f64::INFINITY, 0.0),
        };
        self.points.windows(2).zip(&self.at).map(near).fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a })
    }
}

fn fronts(l: &[Vec2]) -> Vec<Front> {
    let n = l.len();
    let at = |i: usize| l.get(i % n).copied().unwrap_or_default();
    let dir = |i: usize| (at(i + 1) - at(i)).normalized();
    let mut corners: Vec<usize> = (0..n).filter(|i| dir(i + n - 1).dot(dir(*i)) < CORNER).collect();
    if corners.is_empty() {
        corners.push(0);
    }
    let first = corners.first().copied().unwrap_or(0);
    let ends = corners.iter().copied().skip(1).chain([first + n]);
    corners
        .iter()
        .zip(ends)
        .map(|(a, b)| {
            let points: Vec<Vec2> = (*a..=b).map(at).collect();
            let mut s = 0.0;
            let mut lengths = vec![0.0];
            lengths.extend(points.windows(2).map(|w| {
                s += w.first().zip(w.last()).map_or(0.0, |(a, b)| a.dist(*b));
                s
            }));
            Front { points, at: lengths }
        })
        .collect()
}

/// Every point of `blind` closes the front nearest to it: the loops and the numbers of those.
fn closed(sides: &[Vec<Front>], blind: &[Vec2]) -> Vec<(usize, usize)> {
    let nearest = |p: &Vec2| {
        let each = sides.iter().enumerate().flat_map(|(l, s)| s.iter().enumerate().map(move |(i, f)| (l, i, f.nearest(*p).0)));
        each.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(l, i, _)| (l, i))
    };
    blind.iter().filter_map(nearest).collect()
}

/// The fronts of an outline that are closed, which stand against a neighbour.
fn shut(o: &Outline, blind: &[Vec2]) -> Vec<Front> {
    let sides: Vec<Vec<Front>> = o.loops().map(fronts).collect();
    let mut list = closed(&sides, blind);
    list.sort_unstable();
    list.dedup();
    list.iter().filter_map(|(l, i)| sides.get(*l)?.get(*i).cloned()).collect()
}

/// How the windows of a storey are laid out along a front.
#[derive(Clone, Copy)]
struct Layout {
    /// From window to window, about.
    bay: f64,
    /// Width of the glass in a bay; more than the bay: from edge to edge.
    glass: f64,
    /// Wall at both ends of a front.
    margin: f64,
    /// Width of a door at one end of the glass, which goes down to the floor.
    door: f64,
    depth: f64,
}

/// The bays of one front: where they start, how wide they are and how many.
#[derive(Clone, Copy, Default)]
struct Bays {
    from: f64,
    width: f64,
    count: usize,
}

impl Layout {
    fn bays(&self, front: &Front, blind: bool) -> Bays {
        let room = front.length() - self.margin * 2.0;
        if blind || room < self.glass.min(self.bay).max(0.4) {
            return Bays::default();
        }
        let count = (room / self.bay + 0.3).floor().clamp(1.0, 1e6) as usize;
        Bays { from: self.margin, width: room / count as f64, count }
    }

    /// Where the glass of a bay starts and ends.
    fn pane(&self, b: &Bays, i: usize) -> (f64, f64) {
        let glass = self.glass.min(b.width);
        let from = b.from + b.width * i as f64 + (b.width - glass) / 2.0;
        (from, from + glass)
    }
}

/// What a column of cells is.
#[derive(Clone, Copy, Default)]
struct Column {
    front: u32,
    bay: u32,
    glass: bool,
    door: bool,
}

/// What a row of cells is.
#[derive(Clone, Copy, PartialEq)]
enum Row {
    Wall,
    /// Between the floor and the glass: open where a door is.
    Sill(u32),
    Glass(u32),
}

/// One loop of the outline cut into columns.
fn columns(l: &[Vec2], list: &[(Front, Bays)], layout: &Layout) -> (Vec<Vec2>, Vec<Column>) {
    let (mut points, mut cols) = (Vec::with_capacity(l.len()), Vec::with_capacity(l.len()));
    for (n, (front, bays)) in list.iter().enumerate() {
        let mut cuts: Vec<(f64, Vec2)> = front.at.iter().copied().zip(front.points.iter().copied()).collect();
        let own = cuts.len();
        for i in 0..bays.count {
            let (a, b) = layout.pane(bays, i);
            let door = (layout.door > 0.0).then_some(a + layout.door);
            for s in [Some(a), door, Some(b)].into_iter().flatten() {
                // A cut beside a point of the outline goes through it, and so do two cuts that are one.
                let near = |c: &(f64, Vec2)| (c.0 - s).abs() < 0.02;
                let i = front.at.partition_point(|v| *v < s - 0.02);
                let known =
                    cuts.get(i..own.min(i + 2)).unwrap_or_default().iter().any(near) || cuts.get(own..).and_then(<[_]>::last).is_some_and(near);
                if !known {
                    cuts.push((s, front.point(s).0));
                }
            }
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for w in cuts.windows(2) {
            let [a, b] = w else { continue };
            let mid = (a.0 + b.0) / 2.0;
            let bay = if bays.count == 0 { 0 } else { (((mid - bays.from) / bays.width).max(0.0) as usize).min(bays.count - 1) };
            let (from, to) = if bays.count == 0 { (1.0, 0.0) } else { layout.pane(bays, bay) };
            let glass = mid > from && mid < to;
            points.push(a.1);
            cols.push(Column { front: n as u32, bay: bay as u32, glass, door: glass && layout.door > 0.0 && mid < from + layout.door });
        }
    }
    (points, cols)
}

/// A number from 0 to 1 for a window, the same every time.
fn share(seed: f64, of: [u32; 5]) -> f64 {
    // One more turn: neighbours must not look alike.
    let mut x = Fast::default().hash_one((seed.to_bits(), of));
    x = (x ^ (x >> 31)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    ((x ^ (x >> 32)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Storeys in one piece: from `z`, with their heights.
struct Zone<'a> {
    z: f64,
    /// Height of each, and where its glass starts and ends over its floor.
    storeys: Vec<(f64, f64, f64)>,
    layout: Layout,
    part: u16,
    blind: &'a [Vec2],
    lit: f64,
    rooms: Rooms,
}

/// What rooms are used for, as the layer `room` of the materials takes it ([`bidcad_doc::ROOM`]).
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Offices,
    Flats,
    Hotel,
    Shops,
}

/// The rooms behind the windows of a tier.
#[derive(Clone, Copy)]
struct Rooms {
    seed: f64,
    tier: u32,
    used: Use,
}

impl Rooms {
    fn new(b: &Building3d, tier: u32, front: Front3d) -> Rooms {
        let used = match (front, share(b.seed, [6, 0, 0, 0, 0])) {
            (Front3d::Curtain | Front3d::Ribbon, _) => Use::Offices,
            (Front3d::Windows, t) if t < 0.65 => Use::Flats,
            (Front3d::Grid, t) if t < 0.4 => Use::Offices,
            _ => Use::Hotel,
        };
        Rooms { seed: b.seed, tier, used }
    }

    fn r(&self, n: u32, storey: u32, front: u32, of: u32) -> f64 {
        share(self.seed, [self.tier * 16 + n, storey, front, of, 0])
    }

    /// The room behind a window: its number along the front, how many windows it has and which of them this
    /// is. Three bays in a row are one room, two or three.
    fn behind(&self, storey: u32, front: u32, bay: u32) -> (u32, u32, u32) {
        if self.used == Use::Shops {
            return (bay, 1, 0);
        }
        let bay = bay.saturating_add((self.r(7, storey, front, 0) * 3.0) as u32);
        let (three, i) = (bay / 3 * 3, bay % 3);
        let t = self.r(1, storey, front, three) + if self.used == Use::Offices { 0.35 } else { 0.0 };
        match (t, i) {
            (1.0.., _) => (three, 3, i),
            (0.75..1.0, 0 | 1) => (three, 2, i),
            (0.5..0.75, 1 | 2) => (three + 1, 2, i - 1),
            _ => (three + i, 1, 0),
        }
    }

    /// The part of a window with light behind it, or nothing when it is dark. In offices whole storeys are
    /// lit and others are left; at home everybody has a lamp of their own.
    fn light(&self, lit: f64, storey: u32, front: u32, bay: u32) -> Option<u16> {
        if lit <= 0.0 {
            return None;
        }
        let (room, ..) = self.behind(storey, front, bay);
        let busy = self.r(2, storey, 0, 0);
        let part = match self.used {
            Use::Offices if lit < 1.0 => match busy {
                t if t < lit * 0.75 => 0.94,
                t if t < lit * 1.25 => 0.4,
                _ => 0.05,
            },
            _ if lit <= 0.5 => lit * (0.6 + 0.8 * busy),
            _ => 1.0 - (1.0 - lit) * (0.6 + 0.8 * busy),
        };
        (self.r(3, storey, front, room) < part).then(|| match self.used {
            Use::Shops => LIT_SHOPS,
            Use::Offices => LIT + 1,
            _ if self.r(4, storey, front, room) < 0.6 => LIT,
            _ => LIT + 2,
        })
    }

    /// The square of the texture that tells the layer `room` what is behind a window.
    fn square(&self, storey: u32, front: u32, bay: u32) -> Vec2 {
        let (room, n, i) = self.behind(storey, front, bay);
        let any = |n: u32, front: u32, of: u32, many: f64| (self.r(n, storey, front, of) * many) as i32;
        let bays = [0, 1, 3].get(n as usize - 1).copied().unwrap_or(0) + i as i32;
        let up = bidcad_doc::ROOM_CODED + any(5, front, room, 4.0) * 64 + any(6, 0, 0, 16.0) * 4 + self.used as i32;
        Vec2::new(f64::from(any(8, front, room, 32.0) * bidcad_doc::ROOM_BAYS + bays), f64::from(up))
    }
}

/// The windows of the storeys of one outline.
struct Panes {
    rooms: Rooms,
    /// Where the floor of each is, and the next.
    storeys: Vec<(f64, f64)>,
    fronts: Vec<(Front, Bays)>,
}

/// Every window has a room behind it: a square of the texture for each bay of a storey, as the layer
/// `room` of the materials takes them.
fn rooms(all: Vec<Panes>) -> Uv {
    Uv::Map(Arc::new(move |t: &[Vec3; 3], _| {
        let mid = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
        let mut best: Option<(f64, usize, &Panes, usize, &(Front, Bays), f64)> = None;
        for p in &all {
            let i = p.storeys.partition_point(|s| s.1 < mid.z);
            if p.storeys.get(i).is_none_or(|s| mid.z < s.0) {
                continue;
            }
            for (n, f) in p.fronts.iter().enumerate().filter(|(_, f)| f.1.count > 0) {
                let (d, s) = f.0.nearest(mid.xy());
                if best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, i, p, n, f, s));
                }
            }
        }
        let Some((_, storey, p, n, (front, bays), s)) = best else { return [Vec2::ZERO; 3] };
        let bay = (((s - bays.from) / bays.width).max(0.0) as usize).min(bays.count - 1);
        let from = bays.from + bays.width * bay as f64;
        let (low, high) = p.storeys.get(storey).copied().unwrap_or((0.0, 1.0));
        let square = p.rooms.square(storey as u32, n as u32, bay as u32);
        // Never quite at the edge, where the next square begins.
        let part = |x: f64, a: f64, long: f64| ((x - a) / long.max(1e-6)).clamp(1e-3, 1.0 - 1e-3);
        let at = |q: &Vec3| square + Vec2::new(part(front.nearest(q.xy()).1, from, bays.width), part(q.z, low, high - low));
        [at(&t[0]), at(&t[1]), at(&t[2])].map(|p| p * f64::from(bidcad_doc::ROOM))
    }))
}

struct Maker {
    body: Body,
    panes: Vec<Panes>,
    /// Bars, blocks under cornices, signs, awnings: many small ones in one piece for each part.
    small: BTreeMap<u16, TriMesh>,
    /// Words for signs that are made already.
    words: BTreeMap<String, (TriMesh, f64)>,
    /// Shops so far: they are named in turn.
    shops: usize,
    /// Which general words they have.
    told: Vec<usize>,
    /// All of them where they hang, with the parts of the building.
    letters: TriMesh,
    windows: usize,
}

impl Maker {
    /// The walls and windows of storeys, on one outline. Returns the fronts with their bays.
    fn walls(&mut self, o: &Outline, zone: &Zone) -> Res<Vec<(Front, Bays)>> {
        let mut rows = vec![zone.z];
        let mut kinds = Vec::new();
        let mut z = zone.z;
        for (i, (height, from, to)) in zone.storeys.iter().enumerate() {
            let below = if zone.layout.door > 0.0 { Row::Sill(i as u32) } else { Row::Wall };
            for (top, kind) in [(*from, below), (*to, Row::Glass(i as u32)), (*height, Row::Wall)] {
                let last = rows.last().copied().unwrap_or(z);
                if z + top > last + 1e-4 {
                    // Wall over a window and under the next is one cell.
                    if kind == Row::Wall && kinds.last() == Some(&Row::Wall) {
                        rows.pop();
                    } else {
                        kinds.push(kind);
                    }
                    rows.push(z + top);
                }
            }
            z += height;
        }
        let mut all = Vec::new();
        let (mut loops, mut cols) = (Vec::new(), Vec::new());
        let sides: Vec<Vec<Front>> = o.loops().map(fronts).collect();
        let nearest = closed(&sides, zone.blind);
        for (l, (points, side)) in o.loops().zip(sides).enumerate() {
            let list: Vec<(Front, Bays)> = side
                .into_iter()
                .enumerate()
                .map(|(i, f)| {
                    let bays = zone.layout.bays(&f, nearest.contains(&(l, i)));
                    (f, bays)
                })
                .collect();
            self.windows = list.iter().fold(self.windows, |n, (_, b)| n.saturating_add(b.count.saturating_mul(zone.storeys.len())));
            if self.windows > MAX_WINDOWS {
                return Err(format!("The building would have more than {MAX_WINDOWS} windows: make its bays wider or it with fewer storeys."));
            }
            let (p, c) = columns(points, &list, &zone.layout);
            loops.push(p);
            cols.push(c);
            all.extend(list);
        }
        // The fronts of all loops are counted in one row.
        let first: Vec<u32> = cols.iter().scan(0, |n, c| Some(std::mem::replace(n, *n + c.last().map_or(0, |c| c.front + 1)))).collect();
        let mesh = relief(&loops, &rows, [ROOF, ROOF], |l, side, row| {
            let none = Cell { depth: 0.0, part: WALL };
            let Some((c, kind)) = cols.get(l).and_then(|c| c.get(side)).zip(kinds.get(row)) else { return none };
            let storey = match kind {
                Row::Glass(i) if c.glass => *i,
                Row::Sill(i) if c.door => *i,
                _ => return none,
            };
            Cell {
                depth: zone.layout.depth,
                part: zone.rooms.light(zone.lit, storey, first.get(l).copied().unwrap_or(0) + c.front, c.bay).unwrap_or(zone.part),
            }
        })
        .map_err(text)?;
        self.body.solids.push(mesh);
        let mut z = zone.z;
        let floor = |(height, ..): &(f64, f64, f64)| {
            z += height;
            (z - height, z)
        };
        self.panes.push(Panes { rooms: zone.rooms, storeys: zone.storeys.iter().map(floor).collect(), fronts: all.clone() });
        Ok(all)
    }

    fn small(&mut self, part: u16) -> &mut TriMesh {
        self.small.entry(part).or_default()
    }

    /// A word whose middle is before the wall at `p`, read from the side `out`: letters `high` and `deep`,
    /// smaller when they would be wider than `room`. Their faces are `part`, their sides dark.
    fn word(&mut self, part: u16, name: &str, p: Vec3, out: Vec2, (high, deep, room): (f64, f64, f64)) {
        let (word, wide) = match self.words.entry(name.to_string()) {
            Entry::Occupied(e) => e.into_mut(),
            // A name whose letters no font has leaves the board empty.
            Entry::Vacant(e) => e.insert(letters::word(name, 0.02).unwrap_or_default()),
        };
        let size = high.min(room / wide.max(1e-6));
        // It grows about its middle, and from its back.
        let right = out.perp();
        let at = |q: &Vec3| p + (right * -(q.x * size) + out * (q.y * deep)).to3((q.z - 0.5) * size);
        let m = &mut self.letters;
        let n = m.points.len() as u32;
        m.points.extend(word.points.iter().map(at));
        m.tris.extend(word.tris.iter().map(|t| t.map(|i| i + n)));
        m.part.extend(word.part.iter().map(|face| if *face == 1 { part } else { FRAMES }));
    }

    /// An upright bar at `s` along a front, from `inwards` behind its face to `out` before it.
    fn bar(&mut self, part: u16, f: &Front, s: f64, width: f64, (inwards, out): (f64, f64), (low, high): (f64, f64)) {
        let (p, t) = f.point(s);
        let n = t.perp();
        // Counter-clockwise from above: the inside of the building is to the left.
        let ring = [
            p - t * (width / 2.0) - n * out,
            p + t * (width / 2.0) - n * out,
            p + t * (width / 2.0) + n * inwards,
            p - t * (width / 2.0) + n * inwards,
        ];
        block(self.small(part), ring, low, high);
    }

    /// The outline between `inwards` behind its line and `out` before it, from `low` up. The line is never crossed:
    /// where it closes, so does the ring. Nothing of it is on the fronts of `shut`: it would be inside the neighbour.
    fn ring(&mut self, o: &Outline, shut: &[Front], (inwards, out): (f64, f64), height: f64, lows: &[f64], part: u16) -> Res<()> {
        let all = |list: &[Outline]| -> Vec<Vec<Vec2>> { list.iter().flat_map(|o| o.loops().map(<[Vec2]>::to_vec).collect::<Vec<_>>()).collect() };
        let back = |list: Vec<Vec<Vec2>>| list.into_iter().map(|l| l.into_iter().rev().collect::<Vec<_>>());
        let mut loops = if out > 0.0 { all(&o.offset(out).map_err(text)?) } else { all(std::slice::from_ref(o)) };
        loops.extend(back(all(&o.offset(-inwards).map_err(text)?)));
        if !shut.is_empty() {
            // A loop that runs the other way round takes away only where there is something: the strips come first.
            let strips: Vec<Vec<Vec2>> = shut.iter().map(|f| f.strip(inwards + 0.01, out + 0.01)).collect();
            let gone = all(&Outline::regions(&strips).map_err(text)?);
            loops.extend(gone.iter().cloned());
            loops = all(&Outline::regions(&loops).map_err(text)?);
            loops.extend(back(gone));
        }
        for r in Outline::regions(&loops).map_err(text)? {
            let m = extrude(&r, height, 0.0).map_err(text)?;
            for z in lows {
                let mut m = m.clone();
                m.points.iter_mut().for_each(|p| p.z += z);
                self.body.add(m, part);
            }
        }
        Ok(())
    }
}

/// A closed solid between two equal rings of points, the second one `n` places after the first.
/// They run counter-clockwise for who stands at the second one; `caps` close them in quarters.
fn between(m: &mut TriMesh, points: impl IntoIterator<Item = Vec3>, sides: u32, caps: &[[u32; 4]]) {
    let n = m.points.len() as u32;
    m.points.extend(points);
    let mut face = |a: u32, b: u32, c: u32, d: u32| m.tris.extend([[n + a, n + b, n + c], [n + a, n + c, n + d]]);
    for [a, b, c, d] in caps.iter().copied() {
        face(d, c, b, a);
        face(a + sides, b + sides, c + sides, d + sides);
    }
    for i in 0..sides {
        let j = (i + 1) % sides;
        face(i, j, j + sides, i + sides);
    }
    m.part.resize(m.tris.len(), 0);
}

/// A box over a counter-clockwise rectangle.
fn block(m: &mut TriMesh, ring: [Vec2; 4], low: f64, high: f64) {
    between(m, [low, high].into_iter().flat_map(|z| ring.map(|p| p.to3(z))), 4, &[[0, 1, 2, 3]]);
}

/// A sloping cloth before a shop, from `a` to `b` along the front, its top at `z`.
fn awning(m: &mut TriMesh, a: Vec2, b: Vec2, z: f64) {
    let out = -(b - a).normalized().perp();
    // Its section, away from the wall and up: cloth and the strip that hangs from its edge.
    let section = [(0.0, 0.0), (0.0, -0.05), (1.26, -0.6), (1.26, -0.82), (1.3, -0.82), (1.3, -0.55)];
    let end = |p: Vec2| section.map(|(s, h)| (p + out * s).to3(z + h));
    between(m, [end(b), end(a)].into_iter().flatten(), 6, &[[0, 1, 2, 5], [2, 3, 4, 5]]);
}

/// A round wooden tank on four legs, as on the roofs of old towers.
fn tank(make: &mut Maker, c: Vec2, z: f64, turn: f64) {
    const SIDES: u32 = 12;
    let at = |r: f64, i: u32, n: u32| c + Vec2::from_angle(turn + std::f64::consts::TAU * f64::from(i) / f64::from(n)) * r;
    for i in 0..4 {
        let p = at(1.15, i, 4);
        let ring = [(-0.09, -0.09), (0.09, -0.09), (0.09, 0.09), (-0.09, 0.09)].map(|(x, y)| p + Vec2::new(x, y));
        block(make.small(PLANT), ring, z, z + 2.2);
    }
    // The barrel, and a cone that ends in a small lid.
    let quarters: Vec<[u32; 4]> = (1..SIDES - 2).step_by(2).map(|i| [0, i, i + 1, i + 2]).collect();
    let round = |r: f64, z: f64| (0..SIDES).map(move |i| at(r, i, SIDES).to3(z));
    between(make.small(TANKS), round(1.6, z + 2.2).chain(round(1.5, z + 5.4)), SIDES, &quarters);
    between(make.small(PLANT), round(1.75, z + 5.4).chain(round(0.12, z + 6.6)), SIDES, &quarters);
}

/// The layout of the storeys of a tier and where the glass of one starts and ends.
fn style(b: &Building3d, front: Front3d, k: f64) -> (Layout, impl Fn(f64) -> (f64, f64, f64)) {
    let given = |v: f64| (v > 0.0).then_some(v * k);
    // Width of a bay, of its glass, of the wall at the corners, depth of the glass; then the wall
    // under the glass and the glass itself as shares of a storey.
    let (bay, glass, margin, depth, sill, share): (f64, f64, f64, f64, f64, f64) = match front {
        Front3d::Windows => (2.7, 0.52, 0.6, 0.2, 0.26, 0.54),
        Front3d::Ribbon => (3.0, f64::INFINITY, 0.4, 0.12, 0.28, 0.5),
        Front3d::Curtain => (1.6, f64::INFINITY, 0.06, 0.0, 0.2, 1.0),
        Front3d::Grid => (3.2, 0.84, 0.3, 0.45, 0.2, 1.0),
    };
    let bay = given(b.bay).unwrap_or(bay);
    let layout = Layout {
        bay,
        glass: given(b.window_width).filter(|_| glass.is_finite()).unwrap_or((bay * glass).max(0.5)),
        margin: margin.min(bay * 0.2),
        door: 0.0,
        depth: if b.simple { 0.0 } else { depth },
    };
    let (own_sill, own_height) = (given(b.sill), given(b.window_height));
    (layout, move |h: f64| {
        let from = own_sill.unwrap_or(h * sill).min(h - 0.2).max(0.0);
        let to = own_height.map_or(h * share + from, |w| from + w);
        // Glass that nearly meets the next floor goes up to it.
        (h, from, if to > h - 0.05 { h } else { to })
    })
}

/// A building from its rule.
pub(crate) fn evaluate(b: &Building3d, e: &Eval) -> Res<Body> {
    let k = e.k;
    let tol = e.tol.max(TOLERANCE) * if b.simple { 6.0 } else { 1.0 };
    for (v, what) in [(b.floor_height, "height of a storey"), (b.ground_height, "height of the ground floor")] {
        path::length(v, k, what)?;
    }
    let (floor, ground) = (b.floor_height * k, b.ground_height * k);
    if floor < 1.5 || ground < 1.5 || !(b.bay == 0.0 || b.bay * k >= 0.4) {
        return Err("A storey is at least 1.5 m high and a bay 0.4 m wide.".into());
    }
    let blind: Vec<Vec2> = b.blind.iter().map(|p| *p * k).collect();
    let mut make = Maker {
        body: Body { parts: parts(b), ..Body::default() },
        panes: Vec::new(),
        small: BTreeMap::new(),
        words: BTreeMap::new(),
        shops: 0,
        told: Vec::new(),
        letters: TriMesh::default(),
        windows: 0,
    };
    let all = outlines(b, k, tol)?;
    let mut z = 0.0;
    for (n, (t, here)) in b.tiers.iter().zip(&all).enumerate() {
        let front = t.front.unwrap_or(b.front);
        let next = b.tiers.get(n + 1);
        let from = z;
        for o in here {
            z = tier(&mut make, b, o, &Tier { n: n as u32, z: from, floors: t.floors, front, blind: &blind, k })?;
            // A parapet round every roof one can stand on.
            let open = next.is_none_or(|t| t.outline.is_some() || t.inset * k > 0.6);
            if b.parapet > 0.0 && open {
                make.ring(o, &[], (0.25, 0.0), b.parapet * k, &[z], PARAPET)?;
                make.ring(o, &[], (0.3, 0.05), 0.08, &[z + b.parapet * k], BANDS)?;
            }
        }
    }
    if let Some(o) = all.last().and_then(|o| o.first()).filter(|_| b.plant) {
        plant(&mut make, b, o, z)?;
    }
    let Maker { mut body, small, letters, panes, .. } = make;
    if !panes.is_empty() {
        let uv = rooms(panes);
        for part in (GLASS..FRAMES).chain([SHOPS, LIT_SHOPS]) {
            if let Some(p) = body.parts.get_mut(usize::from(part)) {
                p.uv = uv.clone();
            }
        }
    }
    for (part, m) in small {
        body.add(m, part);
    }
    if !letters.is_empty() {
        body.solids.push(letters);
    }
    Ok(body)
}

struct Tier<'a> {
    n: u32,
    z: f64,
    floors: u32,
    front: Front3d,
    blind: &'a [Vec2],
    k: f64,
}

/// The shops of the ground floor, with what hangs over them. Returns where the storeys begin.
fn shops(make: &mut Maker, b: &Building3d, o: &Outline, t: &Tier) -> Res<f64> {
    let (k, z, seed) = (t.k, t.z, b.seed);
    let ground = b.ground_height * k;
    // A shop is as wide as two or three windows.
    let wide = if b.bay > 0.0 { (b.bay * k * 2.0).clamp(3.8, 7.5) } else { 5.6 };
    let mut shop = Layout { bay: wide, glass: wide - 0.6, margin: 0.4, door: 1.1, depth: 0.25 };
    if b.simple {
        (shop.door, shop.depth) = (0.0, 0.0);
    }
    if b.ground == Ground3d::Blind {
        shop.margin = f64::INFINITY;
    }
    // Of its height, from the pavement: a low wall, glass, and a board for the names.
    let (low, top) = (0.45f64.min(ground * 0.2), ground - (ground * 0.24).max(0.5));
    let lit = if b.lit.is_finite() { (b.lit * 2.0).clamp(0.0, 1.0) } else { 0.0 };
    let rooms = Rooms { seed, tier: t.n, used: Use::Shops };
    let zone = Zone { z, storeys: vec![(ground, low, top)], layout: shop, part: SHOPS, blind: t.blind, lit, rooms };
    let high = ground * 0.16;
    let shut = shut(o, t.blind);
    let board = z + top + (ground - top - high) * 0.4;
    for (n, (f, bays)) in make.walls(o, &zone)?.into_iter().enumerate().filter(|_| !b.simple) {
        for i in 0..bays.count {
            let (from, to) = shop.pane(&bays, i);
            let bar = (shop.depth, 0.07 - shop.depth);
            make.bar(FRAMES, &f, from + shop.door, 0.07, bar, (z, z + top));
            if to - from - shop.door > 2.6 {
                make.bar(FRAMES, &f, (from + shop.door + to) / 2.0, 0.07, bar, (z + low, z + top));
            }
            let r = |what: u32| share(seed, [8, n as u32, i as u32, what, 0]);
            let (a, c) = (f.point(from + 0.1).0, f.point(to - 0.1).0);
            let along = (c - a).normalized();
            let out = -along.perp();
            let any = |what: u32, of: usize| ((r(what) * of as f64) as usize).min(of - 1);
            // What the names of the building say, and one of ours after the last of them.
            let clean = |n: &str| n.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(40).collect::<String>();
            let own = b.names.split('|').nth(make.shops).filter(|_| !b.names.trim().is_empty()).map(clean);
            make.shops += 1;
            let sign = own.as_ref().map_or(r(0) < 0.85, |n| !n.is_empty());
            let ours = if sign && own.is_none() { general_word(&mut make.told, &b.names, any(4, NAMES.len())) } else { "" };
            let name = own.as_deref().unwrap_or(ours);
            let colour = SIGNS + u16::from(r(1) < 0.5);
            if sign {
                // Straight, and before the wall of a round front too.
                let mid = (a + c) / 2.0;
                let before = 0.12 + (f.point((from + to) / 2.0).0 - mid).dot(out).max(0.0);
                let (tall, long) = (high - 0.16, a.dist(c));
                let at = |near: f64| (mid + out * near).to3(board + high / 2.0);
                match any(5, 5) {
                    // A box of light with its name, as wide as the shop or only as the name needs it.
                    k @ (0 | 1) => {
                        let half = along * (if k == 0 { long } else { (tall * 0.75 * name.chars().count() as f64).clamp(tall, long) } / 2.0);
                        let ring = [mid - half + out * (before + 0.16), mid + half + out * (before + 0.16), mid + half, mid - half];
                        block(make.small(colour), ring, board + 0.08, board + high - 0.08);
                        make.word(LETTERS, name, at(before + 0.16), out, (tall * 0.6, 0.03, half.len() * 1.8));
                    }
                    // Letters of light that stand before the dark board.
                    4 => make.word(LETTERS, name, at(before), out, (tall * 0.8, 0.09, long * 0.9)),
                    _ => make.word(colour, name, at(before), out, (tall * 0.95, 0.09, long * 0.9)),
                }
            }
            if sign && r(6) < 0.3 {
                // A small box across the pavement, on the pier at the side of the shop, read from both ways.
                let (p, side) = (a - along * 0.38, along * 0.07);
                let (near, far, z) = (0.0, 0.85, z + (top - 0.75).max(2.3));
                block(make.small(colour), [p - side + out * near, p - side + out * far, p + side + out * far, p + side + out * near], z, z + 0.8);
                let first: String = name.chars().take(1).collect();
                for dir in [along, -along] {
                    make.word(LETTERS, &first, (p + out * near.midpoint(far) + dir * 0.07).to3(z + 0.4), dir, (0.5, 0.02, 0.6));
                }
            }
            if r(2) < b.awnings {
                awning(make.small(AWNINGS + u16::from(r(3) < 0.5)), a - along * 0.15, c + along * 0.15, board - 0.04);
            }
        }
    }
    if b.ground == Ground3d::Shops {
        make.ring(o, &shut, (0.02, 0.12), high, &[board], FASCIA)?;
    }
    if b.bands != Bands3d::None {
        make.ring(o, &shut, (0.02, 0.22), 0.16, &[z + ground - 0.08], BANDS)?;
    }
    Ok(z + ground)
}

/// The storeys of a tier on one of its outlines. Returns the height of its roof.
fn tier(make: &mut Maker, b: &Building3d, o: &Outline, t: &Tier) -> Res<f64> {
    let k = t.k;
    let (layout, glass) = style(b, t.front, k);
    let mut heights: Vec<f64> = (0..t.floors).map(|_| b.floor_height * k).collect();
    let mut z = t.z;
    if t.n == 0 {
        if b.ground == Ground3d::Same {
            heights.iter_mut().take(1).for_each(|h| *h = b.ground_height * k);
        } else {
            heights.pop();
            z = shops(make, b, o, t)?;
        }
    }
    if heights.is_empty() {
        return Ok(z);
    }
    let floors: Vec<f64> = heights
        .iter()
        .scan(z, |z, h| {
            let at = *z;
            *z += h;
            Some(at)
        })
        .collect();
    let top = z + heights.iter().sum::<f64>();
    let storeys: Vec<(f64, f64, f64)> = heights.iter().map(|h| glass(*h)).collect();
    let lit = if b.lit.is_finite() { b.lit.clamp(0.0, 1.0) } else { 0.0 };
    let zone = Zone { z, storeys: storeys.clone(), layout, part: GLASS, blind: t.blind, lit, rooms: Rooms::new(b, t.n, t.front) };
    let sides = make.walls(o, &zone)?;
    let shut = shut(o, t.blind);
    for (f, bays) in sides.iter().filter(|(_, b)| b.count > 0) {
        if b.simple {
            break;
        }
        for i in 0..=bays.count {
            let edge = bays.from + bays.width * i as f64;
            match t.front {
                Front3d::Curtain => make.bar(FRAMES, f, edge, 0.06, (0.02, 0.12), (z, top)),
                Front3d::Ribbon if i > 0 && i < bays.count => {
                    for (z, (_, from, to)) in floors.iter().zip(&storeys) {
                        make.bar(FRAMES, f, edge, 0.07, (layout.depth, 0.06 - layout.depth), (z + from, z + to));
                    }
                }
                // Wide windows have two leaves.
                Front3d::Windows | Front3d::Grid if i < bays.count && layout.glass.min(bays.width) > 1.3 => {
                    for (z, (_, from, to)) in floors.iter().zip(&storeys) {
                        make.bar(FRAMES, f, edge + bays.width / 2.0, 0.07, (layout.depth, 0.06 - layout.depth), (z + from, z + to));
                    }
                }
                _ => {}
            }
        }
    }
    if t.front == Front3d::Windows && !b.simple {
        let rows: Vec<(f64, f64, f64)> = floors.iter().zip(&storeys).map(|(z, (_, from, to))| (*z, *from, *to)).collect();
        life::add(make, b, t, zone.rooms.used, &layout, &sides, &rows);
    }
    if t.front == Front3d::Curtain && !b.simple {
        // Bars at every floor and over the band that hides it.
        let lows: Vec<f64> = floors.iter().zip(&storeys).flat_map(|(z, (_, from, _))| [*z, z + from]).collect();
        make.ring(o, &shut, (0.02, 0.08), 0.06, &lows, FRAMES)?;
    }
    if b.bands == Bands3d::Floors {
        make.ring(o, &shut, (0.02, 0.1), 0.22, floors.get(1..).unwrap_or_default(), BANDS)?;
    }
    if b.bands != Bands3d::None {
        if t.front == Front3d::Windows && !b.simple {
            // A cornice: steps that come forward, on blocks.
            for (out, high, low) in [(0.12, 0.42, 0.86), (0.4, 0.16, 0.28), (0.52, 0.12, 0.12)] {
                make.ring(o, &shut, (0.02, out), high, &[top - low], BANDS)?;
            }
            for (f, _) in sides.iter().filter(|(f, _)| !shut.iter().any(|s| s.points == f.points)) {
                let n = ((f.length() - 0.5) / 0.75).floor().clamp(0.0, 2000.0);
                for i in 0..n as u32 {
                    let s = f.length() / 2.0 + (f64::from(i) - (n - 1.0) / 2.0) * 0.75;
                    make.bar(BANDS, f, s, 0.26, (0.0, 0.34), (top - 0.6, top - 0.28));
                }
            }
        } else {
            make.ring(o, &shut, (0.02, 0.3), 0.35, &[top - 0.35], BANDS)?;
        }
    }
    Ok(top)
}

/// Machines, the head of the stair and a water tank on a roof, away from its edge.
fn plant(make: &mut Maker, b: &Building3d, roof: &Outline, z: f64) -> Res<()> {
    let Some(inner) = roof.offset(-1.8).map_err(text)?.into_iter().max_by(|a, b| a.area().total_cmp(&b.area())) else { return Ok(()) };
    let along = super::shape::long_side(inner.outer());
    let (x, y) = (Vec2::from_angle(along), Vec2::from_angle(along).perp());
    let (lo, hi) = inner.bounds();
    let mut taken: Vec<(Vec2, f64)> = Vec::new();
    let mut tanks = u32::from(b.front == Front3d::Windows && !b.simple && inner.area() > 60.0);
    let wanted = if b.simple { 1 } else { (inner.area() / 90.0).ceil().clamp(1.0 + f64::from(tanks), 14.0) as usize };
    for i in 0..wanted as u32 * 12 {
        if taken.len() >= wanted {
            break;
        }
        let r = |n: u32| share(b.seed, [9, i, n, 0, 0]);
        // First the head of the stair where there is room for it, then a tank and machines.
        let size = match (i, tanks) {
            (0..8, _) if taken.is_empty() => Vec3::new(5.2, 3.0, 2.9),
            (0..40, 1..) => Vec3::new(3.6, 3.6, 0.0),
            _ => Vec3::new(1.4 + r(2) * 2.6, 1.0 + r(3) * 1.2, 0.9 + r(4) * 1.5),
        };
        let c = Vec2::new(lo.x + (hi.x - lo.x) * r(0), lo.y + (hi.y - lo.y) * r(1));
        let half = size.xy().len() / 2.0;
        let ring = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(a, b)| c + x * (a * size.x) + y * (b * size.y));
        let free = taken.iter().all(|(p, h)| p.dist(c) >= h + half + 0.6);
        if !free || !inner.contains(c) || !ring.iter().all(|p| inner.contains(*p)) {
            continue;
        }
        if size.z > 0.0 {
            block(make.small(PLANT), ring, z, z + size.z);
        } else {
            tank(make, c, z, along);
            tanks = 0;
        }
        taken.push((c, half));
    }
    Ok(())
}

/// The outlines of every tier, the largest first. An inset can split one in several.
fn outlines(b: &Building3d, k: f64, tol: f64) -> Res<Vec<Vec<Outline>>> {
    let storeys: u64 = b.tiers.iter().map(|t| u64::from(t.floors)).sum();
    if storeys == 0 || storeys > MAX_STOREYS || b.tiers.iter().any(|t| t.floors == 0) {
        return Err(format!("A building has from 1 to {MAX_STOREYS} storeys, and every tier at least one."));
    }
    let mut here = vec![outline(&b.profile, k, tol)?];
    let mut out = Vec::with_capacity(b.tiers.len());
    for (n, t) in b.tiers.iter().enumerate() {
        if let Some(own) = &t.outline {
            here = vec![outline(&Profile3d { outer: own.clone(), holes: Vec::new() }, k, tol)?];
        }
        if t.inset > 0.0 {
            let mut inner = Vec::new();
            for o in &here {
                inner.extend(o.offset(-t.inset * k).map_err(text)?);
            }
            // A sliver is not a building.
            inner.retain(|o| o.area() > 4.0);
            inner.sort_by(|a, b| b.area().total_cmp(&a.area()));
            here = inner;
            if here.is_empty() {
                return Err(format!("Nothing is left for tier {} of the building: its inset is too large for the outline.", n + 1));
            }
        }
        out.push(here.clone());
    }
    Ok(out)
}

/// The outlines a building shows in the plan, that of the ground first, in units of the definition times `k`.
pub fn building_plan(b: &Building3d, k: f64) -> Result<Vec<Vec<Vec2>>, String> {
    let all = outlines(b, k, TOLERANCE)?;
    let new = |(n, t): &(usize, &bidcad_doc::Tier3d)| *n == 0 || t.outline.is_some() || t.inset > 0.0;
    let shown = b.tiers.iter().enumerate().filter(new).filter_map(|(n, _)| all.get(n)).flatten();
    Ok(shown.flat_map(|o| o.loops().map(<[Vec2]>::to_vec).collect::<Vec<_>>()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_words_come_once_while_there_are_others() {
        let row = |names: &str, first: usize, n: usize| {
            let mut told = Vec::new();
            (0..n).map(|i| general_word(&mut told, names, first + i / 3)).collect::<Vec<_>>()
        };
        let different = |words: &[&str]| words.iter().collect::<std::collections::BTreeSet<_>>().len();
        for first in [0, 7, 19, usize::MAX - 20] {
            assert_eq!(different(&row("", first, NAMES.len())), NAMES.len());
        }
        // Not that of a neighbour with a name of its own either, and from the beginning when all are told.
        let words = row("Moss | bakery|HATS ", 3, NAMES.len() * 3);
        assert!(!words.contains(&"BAKERY") && !words.contains(&"HATS"));
        assert_eq!(different(&words[..NAMES.len() - 2]), NAMES.len() - 2);
        assert_eq!(different(&words[NAMES.len() - 2..2 * (NAMES.len() - 2)]), NAMES.len() - 2);
        assert_eq!(words, row("Moss | bakery|HATS ", 3, NAMES.len() * 3), "the same each time");
        assert_eq!(row(&NAMES.join("|"), 2, 2), ["BAR"; 2], "none is left at all");
    }
}
