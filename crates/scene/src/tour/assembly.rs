//! A model that builds itself: where each object is when so much of it is built.
//!
//! [`Assembly::new`] looks at a scene once and gives every object its way and its time, storey by
//! storey: floors come out of the ground, walls and all that stands with them rise, furniture is let
//! down in a wave, plants grow, ceilings, the floors over them and roofs on posts close the storey,
//! and the roof comes last. [`Assembly::stand`] says from that where an object is at a [`Stage`]. It depends on
//! nothing but the scene, so every host shows the same.
//!
//! What rises is cut off at one height for the whole model ([`Stand::UpTo`]), as if it were built up
//! in layers: windows and doors keep their shape, and no wall is ahead of its neighbour. Everything
//! else is moved by a matrix, the lines of light of [`super::draw_plan`] too. No mesh is made for any
//! of it.

use std::collections::HashMap;

use bidcad_doc::{Category3d, Handle};
use bidcad_geom::{Mat4, Vec2, Vec3, point_in_polygon};

use super::lines;
use crate::{Scene, SceneMesh};

/// How much of a model is there, shares from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    /// Of the lines of its plan, drawn with light.
    pub plan: f64,
    /// Of the model itself.
    pub build: f64,
}

impl Stage {
    /// All of it stands, without lines.
    pub const BUILT: Stage = Stage { plan: 0.0, build: 1.0 };
}

/// Where an object is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    /// In its place.
    There,
    /// Nowhere yet.
    Gone,
    /// Moved by this, after its own place in the scene.
    At(Mat4),
    /// In its place, but only what is below this height, metres.
    UpTo(f64),
}

/// A floor this much over the one below begins a storey, metres.
const STOREY: f64 = 1.8;
/// Lower things do not carry a storey, metres.
const TALL: f64 = 1.5;
/// How far things come down, metres.
const DROP: f64 = 2.6;
/// How far plates and roofs come down: from over the edge of a picture of the whole model, by its size and at
/// least, metres. A roof comes from a little higher than the plates under it.
const DROP_PLATE: (f64, f64) = (0.65, 10.0);
const DROP_ROOF: f64 = 1.15;
/// The share of its way in which something that comes down takes its size: things, and plates and roofs, which
/// are out of the picture by then.
const UNFOLDS: f64 = 0.35;
const UNFOLDS_PLATE: f64 = 0.06;
/// The later the farther a plate is along its storey, as a share of the time they have.
const LATE: (f64, f64) = (0.2, 0.15);
/// What stands on posts leaves this much of its sides open and is over this much of its ground, from as high as
/// people are, metres; smaller ones rise.
const OPEN: f64 = 0.5;
const COVERS: f64 = 0.2;
const HEAD: f64 = 1.7;
const COVER: f64 = 3.0;
/// An object is never smaller: a matrix has to have an inverse.
const LEAST: f64 = 0.002;
/// Longest time of a storey, by what there is to do: the walls, the wave of things, that of plants.
const WALLS: f64 = 0.36;
const THINGS: (f64, f64) = (0.33, 0.72);
const PLANTS: (f64, f64) = (0.42, 0.80);
const CLOSES: f64 = 0.26;
/// The lines of an upper storey are drawn as long, and its walls wait for the first of them.
const DRAWN: f64 = 0.2;
const WAITS: f64 = 0.12;
/// How long a line takes at least and at most, and how much later the last one begins, shares of its wave.
const LINE: (f64, f64) = (0.12, 0.34);
/// Metres of a line in the time from the one to the other.
const LINE_LONG: f64 = 20.0;
/// How long one thing takes, as a share of its wave.
const ONE: f64 = 0.27;
/// Side of a cell of the map of things, metres.
const CELL: f64 = 2.0;
/// Things over more cells are asked every time.
const WIDE: usize = 64;

type Box3 = (Vec3, Vec3);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// It is part of the ground.
    Stays,
    /// It is as high as the model is.
    Rises { foot: f64, top: f64 },
    /// It comes from `by` metres over its place, or from below it, and takes its size about a point
    /// in the share `unfolds` of its way.
    Comes { by: f64, about: Vec3, unfolds: f64, from: f64, to: f64 },
    /// It grows from its foot.
    Grows { foot: Vec3, from: f64, to: f64 },
    /// A line of light: it is drawn from its beginning on while the plan is, or later while the model is
    /// built, and fades when what it stands for comes.
    Drawn { a: Vec2, along: Vec2, from: f64, to: f64, later: bool, fades: (f64, f64) },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ground,
    Rise,
    Plate,
    Roof,
    Thing,
    Plant,
    /// A line of the plan.
    Line,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    b: Box3,
    kind: Kind,
    category: Category3d,
    handle: Handle,
    /// A roof on posts: it closes what stands under it.
    cover: bool,
}

impl Item {
    fn mid(&self) -> Vec2 {
        (self.b.0.xy() + self.b.1.xy()) * 0.5
    }

    fn foot(&self) -> f64 {
        self.b.0.z
    }

    fn top(&self) -> f64 {
        self.b.1.z
    }

    fn over(&self, p: Vec2) -> bool {
        p.x >= self.b.0.x && p.y >= self.b.0.y && p.x <= self.b.1.x && p.y <= self.b.1.y
    }

    fn touches(&self, o: &Item) -> bool {
        const NEAR: f64 = 0.02;
        let ((a, b), (c, d)) = (self.b, o.b);
        [(a.x, b.x, c.x, d.x), (a.y, b.y, c.y, d.y), (a.z, b.z, c.z, d.z)].iter().all(|(a, b, c, d)| a - NEAR <= *d && c - NEAR <= *b)
    }
}

/// The way and the time of every object of a scene.
#[derive(Clone, Debug, Default)]
pub struct Assembly {
    ways: Vec<Way>,
    /// How high the model is by share of it, from the lowest foot on.
    front: Vec<(f64, f64)>,
    storeys: usize,
}

/// From 0 to 1 as something that lands softly.
fn lands(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

fn soft(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn join(a: Box3, b: Box3) -> Box3 {
    (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
}

fn corners(m: &SceneMesh) -> Option<Box3> {
    let all = m.positions.iter().map(|p| Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
    all.filter(|p| p.is_finite()).map(|p| (p, p)).reduce(join)
}

/// The box of every object of a scene, metres; `None` for one without a shape.
pub(super) fn boxes(scene: &Scene) -> Vec<Option<Box3>> {
    let own: Vec<Option<Box3>> = scene.meshes.iter().map(|m| corners(m)).collect();
    let of = |n: &crate::Node| {
        let (lo, hi) = own.get(n.mesh as usize).copied().flatten()?;
        let at = |i: usize| Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2 & 1]);
        let b = (0..8).map(|i| n.transform.apply(at(i))).map(|p| (p, p)).reduce(join)?;
        (b.0.is_finite() && b.1.is_finite()).then_some(b)
    };
    scene.nodes.iter().map(of).collect()
}

/// A carport, a pergola: open at its sides, and a roof over people's heads.
fn is_cover(c: Category3d, (lo, hi): Box3, m: &SceneMesh, at: &Mat4) -> bool {
    use Category3d as C;
    let size = hi - lo;
    let ground = size.x * size.y;
    if !matches!(c, C::Structure | C::Site | C::Generic) || size.z < HEAD + 0.2 || ground < COVER || !ground.is_finite() {
        return false;
    }
    let head = lo.z + HEAD;
    let place = |i: u32| m.positions.get(i as usize).map(|p| at.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))));
    let (mut over, mut sides) = (0.0, 0.0);
    for [a, b, c] in m.indices.as_chunks::<3>().0 {
        let (Some(a), Some(b), Some(c)) = (place(*a), place(*b), place(*c)) else { continue };
        let n = (b - a).cross(c - a) * 0.5;
        let mid = (a.z + b.z + c.z) / 3.0;
        // Half of what faces up and down is over the ground, half of the sides look out.
        if mid > head {
            over += n.z.abs() * 0.5;
        } else if a.z.max(b.z).max(c.z) > lo.z + 0.3 {
            sides += n.xy().len() * 0.5;
        }
    }
    over > COVERS * ground && sides < OPEN * 2.0 * (size.x + size.y) * HEAD
}

/// What an object is to somebody who builds.
fn kind(c: Category3d, (lo, hi): Box3, ground: f64) -> Kind {
    use Category3d as C;
    let size = hi - lo;
    // A pool, a pond: they lie in the ground.
    if hi.z <= ground + 0.15 && lo.z < ground - 0.3 && !matches!(c, C::Wall | C::Foundation | C::Structure | C::Stair | C::Floor) {
        return Kind::Ground;
    }
    let lies = size.z < 0.35 && hi.z < ground + 0.6;
    match c {
        C::Site if lies => Kind::Ground,
        C::Vegetation if lies && size.x * size.y > 8.0 => Kind::Ground,
        C::Vegetation => Kind::Plant,
        C::Floor | C::Ceiling => Kind::Plate,
        C::Roof => Kind::Roof,
        // A beam is wide, a column is high.
        C::Structure if size.z < 0.8 && size.x.max(size.y) > size.z * 1.5 => Kind::Plate,
        C::Generic if size.z < TALL => Kind::Thing,
        C::Furniture | C::Fixture | C::Appliance | C::Lighting | C::Vehicle | C::Decoration => Kind::Thing,
        _ => Kind::Rise,
    }
}

/// Which boxes may lie over a point, without asking all of them.
#[derive(Default)]
struct Map {
    cells: HashMap<(i64, i64), Vec<u32>>,
    wide: Vec<u32>,
}

impl Map {
    fn cell(v: f64) -> i64 {
        (v / CELL).floor().clamp(-1e12, 1e12) as i64
    }

    fn new(items: &[Item], which: impl Fn(&Item) -> bool) -> Map {
        let mut m = Map::default();
        for (i, t) in items.iter().enumerate().filter(|(_, t)| which(t)) {
            let i = i as u32;
            let (a, b) = ((Map::cell(t.b.0.x), Map::cell(t.b.0.y)), (Map::cell(t.b.1.x), Map::cell(t.b.1.y)));
            let many = ((b.0 - a.0 + 1) as f64) * ((b.1 - a.1 + 1) as f64);
            if many > WIDE as f64 {
                m.wide.push(i);
                continue;
            }
            for x in a.0..=b.0 {
                for y in a.1..=b.1 {
                    m.cells.entry((x, y)).or_default().push(i);
                }
            }
        }
        m
    }

    fn over<'a>(&'a self, items: &'a [Item], p: Vec2) -> impl Iterator<Item = usize> + 'a {
        let own = self.cells.get(&(Map::cell(p.x), Map::cell(p.y))).map_or(&[][..], Vec::as_slice);
        own.iter().chain(&self.wide).map(|i| *i as usize).filter(move |i| items.get(*i).is_some_and(|t| t.over(p)))
    }
}

/// Things that come as one.
struct Groups(Vec<u32>);

impl Groups {
    fn new(n: usize) -> Groups {
        Groups((0..n as u32).collect())
    }

    fn of(&self, i: usize) -> usize {
        let mut i = i as u32;
        while let Some(next) = self.0.get(i as usize).filter(|n| **n != i) {
            i = *next;
        }
        i as usize
    }

    fn unite(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        let (first, other) = (a.min(b), a.max(b));
        if let Some(v) = self.0.get_mut(other) {
            *v = first as u32;
        }
    }
}

/// When the parts of a storey are at work.
#[derive(Clone, Copy, Debug, Default)]
struct Phase {
    lines: (f64, f64),
    walls: (f64, f64),
    things: (f64, f64),
    plants: (f64, f64),
    closes: (f64, f64),
}

struct Planner<'a> {
    items: Vec<Item>,
    /// The feet of its storeys, the lowest first.
    storeys: Vec<f64>,
    /// Where the ground is left out.
    openings: &'a [Vec<Vec2>],
    ground: f64,
    /// The lines of light.
    lines: Vec<lines::Piece>,
}

impl Planner<'_> {
    /// The storey of something that stands at this height.
    fn storey(&self, foot: f64) -> usize {
        self.storeys.partition_point(|b| *b <= foot + 0.3).saturating_sub(1)
    }

    /// Something stands on a plate when its foot is about where that ends.
    fn stands_on(t: &Item, plate: &Item) -> bool {
        (plate.top() - 0.05..=plate.top() + 0.3).contains(&t.foot())
    }

    /// Finds the storeys: where walls begin over others, or things stand on a floor over the first one.
    fn find_storeys(&mut self) {
        let items = &self.items;
        let tall = |t: &&Item| t.kind == Kind::Rise && t.top() - t.foot() >= TALL && !matches!(t.category, Category3d::Door | Category3d::Window);
        let lowest = |list: &mut dyn Iterator<Item = &Item>| list.map(Item::foot).reduce(f64::min);
        let walls = lowest(&mut items.iter().filter(tall).filter(|t| t.category == Category3d::Wall));
        let Some(first) = walls.or_else(|| lowest(&mut items.iter().filter(|t| !matches!(t.kind, Kind::Ground | Kind::Line)))) else {
            self.storeys = vec![self.ground];
            return;
        };
        let plate = |t: &Item| !t.cover && (t.kind == Kind::Plate || t.kind == Kind::Roof && t.top() - t.foot() < 0.6);
        let plates = Map::new(items, plate);
        let carried = |t: &Item| {
            !plate(t)
                && !matches!(t.kind, Kind::Ground | Kind::Roof | Kind::Line)
                && !matches!(t.category, Category3d::Lighting | Category3d::Electrical)
                && plates.over(items, t.mid()).filter_map(|i| items.get(i)).any(|p| Planner::stands_on(t, p))
        };
        let mut feet: Vec<f64> = items.iter().filter(|t| t.foot() >= first + STOREY).filter(|t| tall(t) || carried(t)).map(Item::foot).collect();
        feet.sort_by(f64::total_cmp);
        self.storeys = vec![first];
        for f in feet {
            if self.storeys.last().is_some_and(|b| f >= b + STOREY) {
                self.storeys.push(f);
            }
        }
    }

    /// Plates and roofs by what they carry: a floor a step over the storey rises like a wall, a flat roof with
    /// something on it is a floor.
    fn settle(&mut self) {
        let items = std::mem::take(&mut self.items);
        let map = Map::new(&items, |t| t.kind == Kind::Roof);
        let mut carries = vec![false; items.len()];
        for t in items.iter().filter(|t| !matches!(t.kind, Kind::Roof | Kind::Ground | Kind::Line)) {
            for i in map.over(&items, t.mid()) {
                let flat = items.get(i).is_some_and(|r| r.top() - r.foot() < 0.6 && Planner::stands_on(t, r));
                if let Some(c) = carries.get_mut(i).filter(|_| flat) {
                    *c = true;
                }
            }
        }
        self.items = items
            .into_iter()
            .zip(carries)
            .map(|(mut t, carries)| {
                if t.kind == Kind::Roof && carries {
                    t.kind = Kind::Plate;
                }
                let over = t.foot() - self.storeys.get(self.storey(t.foot())).copied().unwrap_or(t.foot());
                if t.kind == Kind::Plate && !t.cover && over > 0.3 && over < STOREY {
                    t.kind = Kind::Rise;
                }
                let sunk = self.openings.iter().any(|o| point_in_polygon(o, t.mid()));
                if !matches!(t.kind, Kind::Rise | Kind::Plate | Kind::Line) && t.top() < self.ground + 0.05 && sunk {
                    t.kind = Kind::Ground;
                }
                t
            })
            .collect();
    }

    /// Things that come together: parts of one object, and what stands on something with it.
    fn groups(&self) -> Groups {
        let items = &self.items;
        let mut g = Groups::new(items.len());
        let loose = |t: &Item| matches!(t.kind, Kind::Thing | Kind::Plant);
        let mut same: Vec<usize> = (0..items.len()).filter(|i| items.get(*i).is_some_and(loose)).collect();
        let key = |i: &usize| items.get(*i).map_or((Handle(0), 0.0), |t| (t.handle, t.b.0.x));
        same.sort_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        for (k, i) in same.iter().enumerate() {
            let Some(a) = items.get(*i) else { continue };
            for j in same.iter().skip(k + 1).take(256) {
                let Some(b) = items.get(*j).filter(|b| b.handle == a.handle && b.b.0.x <= a.b.1.x + 0.02) else { break };
                if a.touches(b) && a.kind == b.kind {
                    g.unite(*i, *j);
                }
            }
        }
        let map = Map::new(items, |t| t.kind == Kind::Thing);
        for i in &same {
            let Some(t) = items.get(*i) else { continue };
            // A tree stands in its pot, but grows by itself.
            if t.kind == Kind::Plant && t.top() - t.foot() > 1.2 {
                continue;
            }
            if let Some(j) = self.carrier(&map, *i, t) {
                g.unite(*i, j);
            }
        }
        g
    }

    /// What a thing stands on or in, unless that is the floor.
    fn carrier(&self, map: &Map, i: usize, t: &Item) -> Option<usize> {
        let base = self.storeys.get(self.storey(t.foot())).copied().unwrap_or(self.ground);
        if t.foot() < base + 0.15 {
            return None;
        }
        let below = |j: &usize| self.items.get(*j).is_some_and(|b| *j != i && b.foot() < t.foot() - 0.05 && b.top() > t.foot() - 0.1);
        let size = |j: &usize| self.items.get(*j).map_or(f64::INFINITY, |b| (b.b.1 - b.b.0).len());
        map.over(&self.items, t.mid()).filter(below).min_by(|a, b| size(a).total_cmp(&size(b)))
    }

    /// The times of the storeys, and that of the roof, from 0 to 1.
    fn phases(&self) -> (Vec<Phase>, (f64, f64)) {
        let count = |k: usize, kind: Kind| self.items.iter().any(|t| t.kind == kind && self.storey(t.foot()) == k);
        let closes = |k: usize| self.items.iter().any(|t| t.kind == Kind::Plate && self.lands_with(t) == Some(k));
        let mut all: Vec<Phase> = Vec::new();
        let mut now = 0.0;
        let mut last = 0.0;
        for k in 0..self.storeys.len().max(1) {
            let lines = (now, now + DRAWN);
            if k > 0 && count(k, Kind::Line) {
                now += WAITS;
            }
            let mut p = Phase { lines, walls: (now, now + WALLS), ..Phase::default() };
            let mut end = p.walls.1;
            p.things = (now + THINGS.0, now + THINGS.1);
            p.plants = (now + PLANTS.0, now + PLANTS.1);
            if count(k, Kind::Thing) {
                end = p.things.1;
            }
            if count(k, Kind::Plant) {
                end = p.plants.1;
            }
            // The last ones land while it closes.
            let from = if end > p.walls.1 { end - 0.08 } else { end };
            p.closes = (from, from + CLOSES);
            last = if closes(k) { from + 0.06 } else { from };
            now = if closes(k) { p.closes.1 } else { end };
            all.push(p);
        }
        let mut roof = (last, last + CLOSES + 0.04);
        let whole = if self.items.iter().any(|t| t.kind == Kind::Roof) { now.max(roof.1) } else { now }.max(1e-6);
        let scale = |v: &mut (f64, f64)| *v = (v.0 / whole, v.1 / whole);
        for p in &mut all {
            [&mut p.lines, &mut p.walls, &mut p.things, &mut p.plants, &mut p.closes].into_iter().for_each(scale);
        }
        scale(&mut roof);
        (all, roof)
    }

    /// The storey a plate closes; `None` for a floor on the ground.
    fn lands_with(&self, t: &Item) -> Option<usize> {
        let k = self.storey(t.foot());
        if t.cover {
            return Some(k);
        }
        let over = t.foot() - self.storeys.get(k).copied().unwrap_or(t.foot());
        if over < STOREY { k.checked_sub(1) } else { Some(k) }
    }

    /// The box around everything that comes at the same time.
    fn around(&self, which: impl Fn(&Item) -> bool) -> Option<Box3> {
        self.items.iter().filter(|t| which(t)).map(|t| t.b).reduce(join)
    }

    fn plan(self) -> Assembly {
        let (phases, roof_time) = self.phases();
        let at = |k: usize| phases.get(k).copied().unwrap_or_default();
        let foot = |b: Box3| ((b.0 + b.1) * 0.5).xy().to3(b.0.z);
        // Plates of a storey and roofs keep together while they come.
        let plates: Vec<Option<Box3>> =
            (0..phases.len()).map(|k| self.around(|t| t.kind == Kind::Plate && !t.cover && self.lands_with(t) == Some(k))).collect();
        let roof = self.around(|t| t.kind == Kind::Roof).map(foot).unwrap_or_default();
        let whole = self.around(|t| !matches!(t.kind, Kind::Ground | Kind::Line | Kind::Plant) && t.category != Category3d::Site);
        let size = whole.map_or(0.0, |b| (b.1 - b.0).xy().len());
        let drop = (size * DROP_PLATE.0).clamp(DROP_PLATE.1, 1e6);
        let roof_way = Way::Comes { by: drop * DROP_ROOF, about: roof, unfolds: UNFOLDS_PLATE, from: roof_time.0, to: roof_time.1 };
        let plate_way = |t: &Item| match self.lands_with(t) {
            // Out of the ground.
            None => {
                let by = -(t.top() - self.ground.min(t.foot()) + 0.05);
                Way::Comes { by, about: foot(t.b), unfolds: 0.0, from: 0.0, to: at(0).walls.1 * 0.3 }
            }
            Some(k) => {
                let (from, to) = at(k).closes;
                let b = plates.get(k).copied().flatten().unwrap_or(t.b);
                // The lower one first, and in the direction of the wave of things. A roof on posts takes its size by itself.
                let (span, mid) = (b.1 - b.0, t.mid() - b.0.xy());
                let along = if span.x >= span.y { mid.x / span.x.max(1e-6) } else { mid.y / span.y.max(1e-6) };
                let up = if t.cover { 0.0 } else { (t.foot() - b.0.z) / span.z.max(0.3) };
                let late = (up.clamp(0.0, 1.0) * LATE.0 + along.clamp(0.0, 1.0) * LATE.1) * (to - from);
                let to = to - (to - from) * (LATE.0 + LATE.1) + late;
                Way::Comes { by: drop, about: foot(if t.cover { t.b } else { b }), unfolds: UNFOLDS_PLATE, from: from + late, to }
            }
        };
        let mut ways: Vec<Way> = self
            .items
            .iter()
            .map(|t| match t.kind {
                Kind::Rise => Way::Rises { foot: t.foot(), top: t.top() },
                Kind::Plate => plate_way(t),
                Kind::Roof => roof_way,
                Kind::Ground | Kind::Thing | Kind::Plant | Kind::Line => Way::Stays,
            })
            .collect();
        self.let_down(&mut ways, &phases, roof_way);
        self.draw(&mut ways, &phases);
        Assembly { ways, front: self.front(&phases, roof_time.0), storeys: self.storeys.len() }
    }

    /// Gives things and plants their way.
    fn let_down(&self, ways: &mut [Way], phases: &[Phase], roof_way: Way) {
        let items = &self.items;
        let over = Map::new(items, |t| matches!(t.kind, Kind::Plate | Kind::Roof));
        let walls = Map::new(items, |t| t.category == Category3d::Wall);
        // What hangs from a plate comes with it, and what is on a roof too.
        let with = |t: &Item| {
            let base = self.storeys.get(self.storey(t.foot())).copied().unwrap_or(self.ground);
            let under = |p: &Item| if p.cover { t.top() < p.top() + 0.35 } else { (t.top() - 0.15..=t.top() + 0.35).contains(&p.foot()) };
            let hangs = |p: &Item| under(p) && t.foot() > base + HEAD;
            let on = |p: &Item| p.kind == Kind::Roof && t.foot() >= p.foot() - 0.05;
            let of = over.over(items, t.mid()).filter(|i| items.get(*i).is_some_and(|p| hangs(p) || on(p)));
            of.min_by(|a, b| {
                let foot = |i: &usize| items.get(*i).map_or(f64::INFINITY, Item::foot);
                foot(a).total_cmp(&foot(b))
            })
        };
        // A skylight, a pipe through the roof; not the window of a gable.
        for (i, t) in items.iter().enumerate().filter(|(_, t)| t.kind == Kind::Rise && t.category != Category3d::Wall) {
            let on = over.over(items, t.mid()).filter_map(|j| items.get(j)).any(|p| p.kind == Kind::Roof && t.foot() >= p.foot() - 0.05);
            let inside = || walls.over(items, t.mid()).filter_map(|j| items.get(j)).any(|w| w.top() > t.foot() && w.foot() < t.top());
            if let Some(w) = ways.get_mut(i).filter(|_| on && !inside()) {
                *w = roof_way;
            }
        }
        let groups = self.groups();
        let mut all: HashMap<usize, Box3> = HashMap::new();
        for (i, t) in items.iter().enumerate().filter(|(_, t)| matches!(t.kind, Kind::Thing | Kind::Plant)) {
            all.entry(groups.of(i)).and_modify(|b| *b = join(*b, t.b)).or_insert(t.b);
        }
        // A wave along the longer side of what there is in the storey.
        let mut spans: Vec<Option<Box3>> = vec![None; phases.len()];
        for b in all.values() {
            if let Some(s) = spans.get_mut(self.storey(b.0.z)) {
                *s = Some(s.map_or(*b, |s| join(s, *b)));
            }
        }
        let time = |b: &Box3, plant: bool| {
            let k = self.storey(b.0.z);
            let p = phases.get(k).copied().unwrap_or_default();
            let (from, to) = if plant { p.plants } else { p.things };
            let span = spans.get(k).copied().flatten().unwrap_or(*b);
            let (size, mid) = (span.1 - span.0, (b.0 + b.1) * 0.5 - span.0);
            let share = if size.x >= size.y { mid.x / size.x.max(1e-6) } else { mid.y / size.y.max(1e-6) };
            let one = (to - from) * ONE;
            let start = from + share.clamp(0.0, 1.0) * (to - from - one);
            (start, start + one)
        };
        let map = Map::new(items, |t| t.kind == Kind::Thing);
        for (i, t) in items.iter().enumerate().filter(|(_, t)| matches!(t.kind, Kind::Thing | Kind::Plant)) {
            let root = groups.of(i);
            let (Some(b), Some(first)) = (all.get(&root), items.get(root)) else { continue };
            let mut way = match with(&Item { b: *b, ..*t }).and_then(|j| ways.get(j)) {
                Some(w) => *w,
                None if first.kind == Kind::Plant && t.kind == Kind::Plant => {
                    let (from, to) = time(b, true);
                    Way::Grows { foot: ((b.0 + b.1) * 0.5).xy().to3(b.0.z), from, to }
                }
                None => {
                    let (from, to) = time(b, false);
                    Way::Comes { by: DROP, about: (b.0 + b.1) * 0.5, unfolds: UNFOLDS, from, to }
                }
            };
            // A tree waits for its pot.
            if let Way::Grows { from, to, .. } = &mut way
                && let Some(pot) = self.carrier(&map, i, t).and_then(|j| all.get(&groups.of(j)))
            {
                let late = (time(pot, false).1 - *from).max(0.0);
                (*from, *to) = (*from + late, (*to + late).min(1.0));
            }
            if let Some(w) = ways.get_mut(i) {
                *w = way;
            }
        }
    }

    /// Gives the lines of light their time: a wave from the middle of the storey, and each one drawn from end to end.
    fn draw(&self, ways: &mut [Way], phases: &[Phase]) {
        // When the things of an object are in their place.
        let mut comes: HashMap<Handle, (f64, f64)> = HashMap::new();
        for (t, w) in self.items.iter().zip(ways.iter()).filter(|(t, _)| t.kind != Kind::Line) {
            let whole = if let Way::Comes { unfolds, .. } = w { *unfolds > 0.0 } else { true };
            if let Way::Comes { from, to, .. } | Way::Grows { from, to, .. } = w
                && whole
            {
                comes.entry(t.handle).and_modify(|v| *v = (v.0.max(*from), v.1.max(*to))).or_insert((*from, *to));
            }
        }
        let mut spans: Vec<Option<Box3>> = vec![None; phases.len()];
        for t in self.items.iter().filter(|t| t.kind == Kind::Line) {
            if let Some(s) = spans.get_mut(self.storey(t.foot())) {
                *s = Some(s.map_or(t.b, |s| join(s, t.b)));
            }
        }
        // The plan is drawn from its middle on. How far from there a line begins, and the first one of a storey does.
        let from_middle = |s: &lines::Piece, span: Box3| {
            let far = ((span.1 - span.0).xy().len() * 0.5).max(1e-6);
            s.from.dist(((span.0 + span.1) * 0.5).xy()) / far
        };
        let mut nearest = vec![f64::INFINITY; phases.len()];
        for s in &self.lines {
            let Some(k) = self.items.get(s.node).map(|t| self.storey(t.foot())) else { continue };
            if let (Some(n), Some(span)) = (nearest.get_mut(k), spans.get(k).copied().flatten()) {
                *n = n.min(from_middle(s, span));
            }
        }
        let mut i = 0;
        while let Some(first) = self.lines.get(i) {
            // The pieces of one line follow each other.
            let mut n = 1;
            while let (Some(a), Some(b)) = (self.lines.get(i + n - 1), self.lines.get(i + n)) {
                if b.node != a.node + 1 || a.to.dist(b.from) > a.wide * 1.01 {
                    break;
                }
                n += 1;
            }
            let pieces = self.lines.get(i..i + n).unwrap_or(&[]);
            i += n;
            let Some(t) = self.items.get(first.node) else { continue };
            let k = self.storey(t.foot());
            let (p, span) = (phases.get(k).copied().unwrap_or_default(), spans.get(k).copied().flatten().unwrap_or(t.b));
            let near = pieces.iter().map(|s| from_middle(s, span)).fold(f64::INFINITY, f64::min);
            let least = nearest.get(k).copied().filter(|n| n.is_finite()).unwrap_or(0.0);
            let near = ((near - least) / (1.0 - least).max(1e-3)).max(0.0);
            let long: f64 = pieces.iter().map(|s| s.from.dist(s.to)).sum();
            let takes = (LINE.0 + (LINE.1 - LINE.0) * long / LINE_LONG).min(LINE.1);
            // Neighbours do not all begin at once.
            let odd = (first.node as f64 * 0.618_034).fract() * 0.08;
            let begins = (near * 0.92 + odd).clamp(0.0, 1.0) * (1.0 - takes);
            let later = k > 0;
            let (wave, whole) = if later { (p.lines.0, p.lines.1 - p.lines.0) } else { (0.0, 1.0) };
            let w = p.walls.1 - p.walls.0;
            let fades = comes.get(&t.handle).map_or((p.walls.0 + w * 0.15, p.walls.0 + w * 0.7), |c| (c.0 + (c.1 - c.0) * 0.3, c.1));
            let mut done = 0.0;
            for s in pieces {
                let own = s.from.dist(s.to);
                let at = |far: f64| wave + (begins + takes * far / long.max(1e-9)) * whole;
                if let Some(v) = ways.get_mut(s.node) {
                    *v = Way::Drawn { a: s.from, along: (s.to - s.from).normalized(), from: at(done), to: at(done + own), later, fades };
                }
                done += own;
            }
        }
    }

    /// How high the model is by time: a storey at a time, and at the end what is higher than its walls.
    fn front(&self, phases: &[Phase], roof: f64) -> Vec<(f64, f64)> {
        let rises = || self.items.iter().filter(|t| t.kind == Kind::Rise);
        let Some(foot) = rises().map(Item::foot).reduce(f64::min) else { return Vec::new() };
        let highest = rises().map(Item::top).fold(foot, f64::max);
        let mut out = Vec::new();
        let mut now = foot - 0.01;
        for (k, p) in phases.iter().enumerate() {
            let own = || rises().filter(|t| self.storey(t.foot()) == k);
            let top = own().filter(|t| t.category == Category3d::Wall).map(Item::top).reduce(f64::max);
            let top = top.or_else(|| own().map(Item::top).reduce(f64::max)).unwrap_or(now);
            let top = self.storeys.get(k + 1).map_or(top, |next| top.min(*next)).max(now);
            out.extend([(p.walls.0, now), (p.walls.1, top)]);
            now = top;
        }
        let from = out.last().map_or(0.0, |l| l.0);
        out.push((roof.max(from + 0.02).min(1.0).max(from), highest.max(now)));
        out
    }
}

impl<'a> Planner<'a> {
    fn new(scene: &'a Scene) -> Planner<'a> {
        let ground = Some(scene.settings.ground_level).filter(|v| v.is_finite()).unwrap_or(0.0);
        let own = boxes(scene);
        let nowhere = (Vec3::ZERO, Vec3::ZERO);
        let mut lines = Vec::new();
        let mut items = Vec::with_capacity(own.len());
        for (i, (n, b)) in scene.nodes.iter().zip(&own).enumerate() {
            let line = lines::is_line(scene, n);
            if line && b.is_some() {
                lines.push(lines::Piece::new(i, n));
            }
            let mesh = || scene.meshes.get(n.mesh as usize);
            let cover = !line && b.zip(mesh()).is_some_and(|(b, m)| is_cover(n.category, b, m, &n.transform));
            let kind = b.map_or(Kind::Ground, |b| if line { Kind::Line } else { kind(n.category, b, ground) });
            let kind = if cover { Kind::Plate } else { kind };
            items.push(Item { b: b.unwrap_or(nowhere), kind, category: n.category, handle: n.handle, cover });
        }
        let mut p = Planner { items, storeys: Vec::new(), openings: &scene.ground_openings, ground, lines };
        p.find_storeys();
        p.settle();
        p
    }
}

/// The storeys of a scene: where each begins, and the top of its floor, metres.
pub(super) struct Floors(Vec<(f64, f64)>);

impl Floors {
    pub(super) fn new(scene: &Scene) -> Floors {
        let p = Planner::new(scene);
        let of = |(k, base): (usize, &f64)| {
            let on = p.items.iter().filter(|t| t.category == Category3d::Floor && t.top() < base + 0.35 && t.top() > *base);
            let least = if k == 0 { base.max(p.ground) } else { *base };
            (*base, on.map(Item::top).fold(least, f64::max))
        };
        Floors(p.storeys.iter().enumerate().map(of).collect())
    }

    /// Those under something that stands at this height.
    pub(super) fn under(&self, foot: f64) -> (f64, f64) {
        let i = self.0.partition_point(|b| b.0 <= foot + 0.3).saturating_sub(1);
        self.0.get(i).copied().unwrap_or((foot, foot))
    }
}

impl Assembly {
    pub fn new(scene: &Scene) -> Assembly {
        Planner::new(scene).plan()
    }

    /// How many storeys are built one after the other, at least 1.
    pub fn storeys(&self) -> usize {
        self.storeys.max(1)
    }

    /// How many objects it knows: those of the scene.
    pub fn len(&self) -> usize {
        self.ways.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ways.is_empty()
    }

    /// The objects that are not always where they stand, by their numbers.
    pub fn moving(&self) -> impl Iterator<Item = usize> + '_ {
        self.ways.iter().enumerate().filter(|(_, w)| **w != Way::Stays).map(|(i, _)| i)
    }

    /// How high the model is.
    fn height(&self, build: f64) -> f64 {
        let i = self.front.partition_point(|f| f.0 <= build);
        let Some(a) = i.checked_sub(1).and_then(|i| self.front.get(i)) else { return f64::NEG_INFINITY };
        let Some(b) = self.front.get(i) else { return a.1 };
        a.1 + (b.1 - a.1) * soft((build - a.0) / (b.0 - a.0).max(1e-9))
    }

    /// Where the object with this number in the scene is.
    pub fn stand(&self, node: usize, stage: Stage) -> Stand {
        let build = if stage.build.is_finite() { stage.build } else { 1.0 };
        let Some(way) = self.ways.get(node) else { return Stand::There };
        if let Way::Drawn { a, along, from, to, later, fades } = *way {
            let plan = Some(stage.plan).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
            let part = |now: f64, (from, to): (f64, f64)| ((now - from) / (to - from).max(1e-9)).clamp(0.0, 1.0);
            let (long, wide) = (part(if later { build } else { plan }, (from, to)), 1.0 - part(build, fades));
            return match (long, wide) {
                (l, w) if plan <= 0.0 || l <= 0.0 || w <= 0.0 => Stand::Gone,
                (1.0, 1.0) => Stand::There,
                _ => Stand::At(drawn_out(a, along, long.max(LEAST), wide.max(LEAST))),
            };
        }
        if build >= 1.0 {
            return Stand::There;
        }
        if build <= 0.0 && *way != Way::Stays {
            return Stand::Gone;
        }
        let share = |from: f64, to: f64| (build - from) / (to - from).max(1e-9);
        match *way {
            Way::Stays | Way::Drawn { .. } => Stand::There,
            Way::Rises { foot, top } => match self.height(build) {
                h if h <= foot => Stand::Gone,
                h if h >= top => Stand::There,
                h => Stand::UpTo(h),
            },
            Way::Comes { by, about, unfolds, from, to } => match share(from, to) {
                t if t <= 0.0 => Stand::Gone,
                t if t >= 1.0 => Stand::There,
                t => {
                    let size = if unfolds > 0.0 { soft(t / unfolds).max(LEAST) } else { 1.0 };
                    let up = Vec3::new(0.0, 0.0, by * (1.0 - lands(t)));
                    Stand::At(about_point(about, size, up))
                }
            },
            Way::Grows { foot, from, to } => match share(from, to) {
                t if t <= 0.0 => Stand::Gone,
                t if t >= 1.0 => Stand::There,
                t => Stand::At(about_point(foot, lands(t).max(LEAST), Vec3::ZERO)),
            },
        }
    }

    /// Where every object is, in the order of the scene.
    pub fn stands(&self, stage: Stage) -> Vec<Stand> {
        (0..self.ways.len()).map(|i| self.stand(i, stage)).collect()
    }
}

/// Smaller about a point, and moved.
fn about_point(p: Vec3, size: f64, by: Vec3) -> Mat4 {
    let t = p * (1.0 - size) + by;
    Mat4 { m: [[size, 0.0, 0.0, t.x], [0.0, size, 0.0, t.y], [0.0, 0.0, size, t.z], [0.0, 0.0, 0.0, 1.0]] }
}

/// Shorter along a direction from a point on, and narrower across it.
fn drawn_out(a: Vec2, d: Vec2, long: f64, wide: f64) -> Mat4 {
    let (l, w) = (long - 1.0, wide - 1.0);
    let xx = 1.0 + l * d.x * d.x + w * d.y * d.y;
    let xy = (l - w) * d.x * d.y;
    let yy = 1.0 + l * d.y * d.y + w * d.x * d.x;
    let (tx, ty) = (a.x - xx * a.x - xy * a.y, a.y - xy * a.x - yy * a.y);
    Mat4 { m: [[xx, xy, 0.0, tx], [xy, yy, 0.0, ty], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}

#[cfg(test)]
#[path = "assembly_tests.rs"]
mod tests;
