//! Where a person can walk: the floors of the model, its stairs and the ground, as a grid.
//!
//! Every triangle is sorted into the columns of a grid as a piece of its height. On top of a
//! piece one can stand when there is headroom above it; standing places of neighbouring columns
//! are joined when the step between them is one a person takes. That finds floors, stairs of any
//! kind and terraces alike, and keeps out of walls and furniture without knowing what they are.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use bidcad_geom::{Vec2, Vec3, work};

use super::solid::{Solids, triangles};
use crate::Scene;

mod tread;

pub use tread::worth;

/// Side of a column, metres.
const CELL: f64 = 0.1;
/// Headroom a person needs, metres.
const HEADROOM: f32 = 1.78;
/// Highest step a person takes, metres.
const CLIMB: f32 = 0.27;
/// Most columns of a grid; larger models get wider ones.
const MAX_COLUMNS: usize = 1_500_000;
/// The narrowest way anybody takes, metres from its middle to its side.
const NARROWEST: f32 = 0.12;
/// Free ground around the model, metres.
const AROUND: f64 = 4.0;
/// Farther from walls than this nothing is gained, metres.
const EASY: f32 = 0.7;
const NONE: u32 = u32::MAX;

/// A place to stand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    column: u32,
    z: f32,
    /// Free height above it.
    top: f32,
    /// To the nearest wall, piece of furniture or edge, metres.
    clear: f32,
}

impl Place {
    /// Somebody can stay here without being in a doorway or on an edge.
    pub fn roomy(&self) -> bool {
        self.clear >= 0.3
    }
}

/// The places of a model where a person can stand and how they are joined.
#[derive(Clone, Debug)]
pub(crate) struct Nav {
    lo: Vec2,
    cell: f64,
    wide: usize,
    deep: usize,
    /// First place of each column, and one more at the end.
    first: Vec<u32>,
    places: Vec<Place>,
    /// Places with the same number are joined by ways.
    parts: Vec<u32>,
}

#[derive(PartialEq)]
struct Next {
    cost: f32,
    at: u32,
}
impl Eq for Next {}
impl Ord for Next {
    fn cmp(&self, o: &Next) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.at.cmp(&self.at))
    }
}
impl PartialOrd for Next {
    fn partial_cmp(&self, o: &Next) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// A polygon cut to `keep(value) >= 0`, where `value` is linear.
fn clip(p: &[Vec3], value: impl Fn(Vec3) -> f64, out: &mut Vec<Vec3>) {
    out.clear();
    for (i, b) in p.iter().enumerate() {
        let Some(a) = p.get(if i == 0 { p.len() - 1 } else { i - 1 }) else { continue };
        let (va, vb) = (value(*a), value(*b));
        if (va < 0.0) != (vb < 0.0) {
            out.push(*a + (*b - *a) * (va / (va - vb)));
        }
        if vb >= 0.0 {
            out.push(*b);
        }
    }
}

const SIDES: [(i32, i32, f32); 8] = [
    (1, 0, 1.0),
    (0, 1, 1.0),
    (-1, 0, 1.0),
    (0, -1, 1.0),
    (1, 1, std::f32::consts::SQRT_2),
    (-1, 1, std::f32::consts::SQRT_2),
    (-1, -1, std::f32::consts::SQRT_2),
    (1, -1, std::f32::consts::SQRT_2),
];

/// What a way costs per metre so close to a wall.
fn weight(clear: f32) -> f32 {
    let tight = (1.0 - clear / EASY).max(0.0);
    1.0 + 6.0 * tight * tight
}

/// The triangles of a node that stand in the way.
pub(crate) type Solid<'a> = Box<dyn Fn(&crate::Node, &crate::SceneMesh) -> Vec<[u32; 3]> + 'a>;

/// Rows of columns whose pieces are put in order together.
const BAND: usize = 8;
/// Triangles, columns or places looked at in one step.
const BITE: usize = 6000;

/// What a survey does next.
#[derive(Clone, Copy, Debug)]
enum Stage {
    /// Triangles of a node, from that one on.
    Node(usize, usize),
    Band(usize),
    Edges(usize),
    Spread,
    Parts(usize),
    Done,
}

/// Finds the places of a scene bit by bit, so that a thread can answer in between.
pub(crate) struct Survey<'a> {
    solid: Solid<'a>,
    nav: Nav,
    ground: Option<f64>,
    open: Vec<Vec<Vec2>>,
    stage: Stage,
    /// Triangles and points (x and y in columns) of the node that is looked at.
    node: (Vec<[u32; 3]>, Vec<Vec3>),
    /// Pieces by band, and how many each had when it was last put in order.
    bands: Vec<(Vec<Piece>, usize)>,
    /// Boxes of the meshes.
    boxes: std::collections::HashMap<u32, Option<(Vec3, Vec3)>>,
    clear: Vec<f32>,
    heap: BinaryHeap<Next>,
    /// Farther from an edge than this is all the same, columns.
    enough: f32,
    /// Only what is between these heights is looked at.
    heights: (f64, f64),
    todo: Vec<u32>,
}

/// A column and from where to where something fills it.
type Piece = (u32, f32, f32);

/// Puts pieces in order and joins those nobody fits between: that changes no place to stand, and
/// a tree of a hundred thousand leaves is a few pieces in the end.
fn join(list: &mut Vec<Piece>) {
    list.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut out: usize = 0;
    for i in 0..list.len() {
        let Some(p) = list.get(i).copied() else { break };
        if let Some(l) = out.checked_sub(1).and_then(|j| list.get_mut(j))
            && l.0 == p.0
            && p.1 - l.2 < HEADROOM
        {
            l.2 = l.2.max(p.2);
        } else if let Some(l) = list.get_mut(out) {
            *l = p;
            out += 1;
        }
    }
    list.truncate(out);
}

impl<'a> Survey<'a> {
    /// Of all of the scene, or of a part of it (lowest and highest corner in the plan). `None`
    /// when there is nothing to stand on.
    pub fn new(scene: &Scene, solids: &Solids, region: Option<(Vec2, Vec2)>, solid: Solid<'a>) -> Option<Survey<'a>> {
        let (lo, hi) = solids.bounds.filter(|(a, b)| a.is_finite() && b.is_finite())?;
        let around = Vec2::new(AROUND, AROUND);
        let (mut a, mut b) = (lo.xy() - around, hi.xy() + around);
        if let Some((from, to)) = region.filter(|(p, q)| p.is_finite() && q.is_finite()) {
            (a, b) = (Vec2::new(a.x.max(from.x), a.y.max(from.y)), Vec2::new(b.x.min(to.x), b.y.min(to.y)));
        }
        let size = b - a;
        if !(size.x > 0.0 && size.y > 0.0) || scene.nodes.is_empty() {
            return None;
        }
        let cell = CELL.max((size.x * size.y / MAX_COLUMNS as f64).sqrt()).max(size.x.max(size.y) / 30_000.0);
        let (wide, deep) = ((size.x / cell).ceil() as usize + 1, (size.y / cell).ceil() as usize + 1);
        Some(Survey {
            solid,
            nav: Nav { lo: a, cell, wide, deep, first: vec![0; wide * deep + 1], places: Vec::new(), parts: Vec::new() },
            ground: solids.ground(),
            open: solids.open_grounds().to_vec(),
            stage: Stage::Node(0, 0),
            node: (Vec::new(), Vec::new()),
            bands: vec![(Vec::new(), 0); deep.div_ceil(BAND)],
            boxes: std::collections::HashMap::new(),
            clear: Vec::new(),
            heap: BinaryHeap::new(),
            enough: f32::INFINITY,
            heights: (f64::NEG_INFINITY, f64::INFINITY),
            todo: Vec::new(),
        })
    }

    /// How far a place is from an edge is only told up to so many metres.
    pub fn enough(mut self, metres: f64) -> Survey<'a> {
        self.enough = (metres / self.nav.cell) as f32;
        self
    }

    /// Look only between two heights: a tower is tall, and nobody walks on its front.
    pub fn between(mut self, low: f64, high: f64) -> Survey<'a> {
        self.heights = (low, high);
        self
    }

    /// Whether the node comes into the region.
    fn meets(&mut self, n: &crate::Node, mesh: &crate::SceneMesh) -> bool {
        let of = |mesh: &crate::SceneMesh| {
            mesh.positions.iter().map(|p| p.map(f64::from)).filter(|p| p.iter().all(|v| v.is_finite())).fold(
                None,
                |b: Option<(Vec3, Vec3)>, [x, y, z]| {
                    let (a, c) = b.unwrap_or((Vec3::new(x, y, z), Vec3::new(x, y, z)));
                    Some((Vec3::new(a.x.min(x), a.y.min(y), a.z.min(z)), Vec3::new(c.x.max(x), c.y.max(y), c.z.max(z))))
                },
            )
        };
        let Some((lo, hi)) = *self.boxes.entry(n.mesh).or_insert_with(|| of(mesh)) else { return false };
        let nav = &self.nav;
        let (mut a, mut b) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..8 {
            let pick = |bit: usize, a: f64, b: f64| if i & bit == 0 { a } else { b };
            let p = n.transform.apply(Vec3::new(pick(1, lo.x, hi.x), pick(2, lo.y, hi.y), pick(4, lo.z, hi.z)));
            (low, high) = (low.min(p.z), high.max(p.z));
            let p = p.xy();
            (a, b) = (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y)));
        }
        let end = nav.lo + Vec2::new(nav.wide as f64, nav.deep as f64) * nav.cell;
        a.x <= end.x && a.y <= end.y && b.x >= nav.lo.x && b.y >= nav.lo.y && low <= self.heights.1 && high >= self.heights.0
    }

    /// A bit more. True once all is done.
    pub fn step(&mut self, scene: &Scene) -> bool {
        match self.stage {
            Stage::Node(i, from) => self.node(scene, i, from),
            Stage::Band(i) => self.band(i),
            Stage::Edges(from) => {
                let nav = &self.nav;
                let end = (from + BITE).min(nav.places.len());
                for i in from..end {
                    let Some(p) = nav.places.get(i) else { break };
                    if SIDES.iter().any(|(x, y, _)| nav.next(p, *x, *y) == NONE)
                        && let Some(c) = self.clear.get_mut(i)
                    {
                        *c = 0.5;
                        self.heap.push(Next { cost: 0.5, at: i as u32 });
                    }
                }
                self.stage = if end < nav.places.len() { Stage::Edges(end) } else { Stage::Spread };
            }
            Stage::Spread => self.spread(),
            Stage::Parts(from) => self.part(from),
            Stage::Done => {}
        }
        matches!(self.stage, Stage::Done)
    }

    fn node(&mut self, scene: &Scene, i: usize, from: usize) {
        let Some(n) = scene.nodes.get(i) else {
            self.stage = Stage::Band(0);
            return;
        };
        self.stage = Stage::Node(i + 1, 0);
        let Some(mesh) = scene.meshes.get(n.mesh as usize) else { return };
        if from == 0 {
            if !self.meets(n, mesh) {
                return;
            }
            let (lo, cell) = (self.nav.lo, self.nav.cell);
            let points = mesh.positions.iter().map(|[x, y, z]| {
                let p = n.transform.apply(Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z)));
                Vec3::new((p.x - lo.x) / cell, (p.y - lo.y) / cell, p.z)
            });
            self.node = ((self.solid)(n, mesh), points.collect());
        }
        let (tris, points) = &self.node;
        for t in tris.iter().skip(from).take(BITE) {
            let [Some(a), Some(b), Some(c)] = t.map(|i| points.get(i as usize).copied()) else { continue };
            let seen = a.z.min(b.z).min(c.z) <= self.heights.1 && a.z.max(b.z).max(c.z) >= self.heights.0;
            if seen && a.is_finite() && b.is_finite() && c.is_finite() {
                sort_in(&[a, b, c], self.nav.wide, self.nav.deep, &mut self.bands);
            }
        }
        for (list, had) in self.bands.iter_mut().filter(|(l, had)| l.len() > had * 2 + 4096) {
            join(list);
            *had = list.len();
        }
        if from + BITE < tris.len() {
            self.stage = Stage::Node(i, from + BITE);
        }
    }

    fn band(&mut self, i: usize) {
        let Some((mut list, _)) = self.bands.get_mut(i).map(std::mem::take) else {
            self.bands = Vec::new();
            let nav = &mut self.nav;
            for p in &nav.places {
                if let Some(n) = nav.first.get_mut(p.column as usize + 1) {
                    *n += 1;
                }
            }
            let mut sum = 0;
            for n in &mut nav.first {
                sum += *n;
                *n = sum;
            }
            self.clear = vec![f32::INFINITY; nav.places.len()];
            nav.parts = vec![0; nav.places.len()];
            self.stage = Stage::Edges(0);
            return;
        };
        self.stage = Stage::Band(i + 1);
        let nav = &mut self.nav;
        if let Some(z) = self.ground {
            for y in i * BAND..((i + 1) * BAND).min(nav.deep) {
                for x in 0..nav.wide {
                    let p = nav.lo + Vec2::new(x as f64 + 0.5, y as f64 + 0.5) * nav.cell;
                    if !self.open.iter().any(|o| bidcad_geom::point_in_polygon(o, p)) {
                        list.push(((y * nav.wide + x) as u32, z as f32 - 0.05, z as f32));
                    }
                }
            }
        }
        join(&mut list);
        for (j, (column, _, high)) in list.iter().enumerate() {
            let top = list.get(j + 1).filter(|n| n.0 == *column).map_or(f32::INFINITY, |n| n.1);
            nav.places.push(Place { column: *column, z: *high, top, clear: 0.0 });
        }
    }

    /// How far each place is from the nearest edge, going out from the edges.
    fn spread(&mut self) {
        for _ in 0..BITE {
            let Some(Next { cost, at }) = self.heap.pop() else {
                let cell = self.nav.cell as f32;
                for (p, c) in self.nav.places.iter_mut().zip(&self.clear) {
                    p.clear = c.min(self.enough) * cell;
                }
                self.clear = Vec::new();
                self.stage = Stage::Parts(0);
                return;
            };
            let Some(p) = self.nav.place(at) else { continue };
            if self.clear.get(at as usize).is_none_or(|c| cost > *c) || cost > self.enough {
                continue;
            }
            for (x, y, long) in SIDES {
                let n = self.nav.next(p, x, y);
                if let Some(c) = self.clear.get_mut(n as usize)
                    && cost + long < *c
                {
                    *c = cost + long;
                    self.heap.push(Next { cost: cost + long, at: n });
                }
            }
        }
    }

    /// Numbers for the parts one can walk around in: from one to another there is no way.
    fn part(&mut self, from: usize) {
        let mut from = from;
        for _ in 0..BITE {
            let Some(at) = self.todo.pop() else {
                while self.nav.parts.get(from).is_some_and(|p| *p != 0) {
                    from += 1;
                }
                let Some(p) = self.nav.parts.get_mut(from) else {
                    self.stage = Stage::Done;
                    return;
                };
                *p = from as u32 + 1;
                self.todo.push(from as u32);
                continue;
            };
            let Some(p) = self.nav.place(at).copied() else { continue };
            let own = self.nav.parts.get(at as usize).copied().unwrap_or(0);
            for (x, y, _) in SIDES {
                let n = self.nav.next(&p, x, y);
                if self.nav.place(n).is_some_and(|q| q.clear >= NARROWEST)
                    && let Some(q) = self.nav.parts.get_mut(n as usize)
                    && *q == 0
                {
                    *q = own;
                    self.todo.push(n);
                }
            }
        }
        self.stage = Stage::Parts(from);
    }

    /// `None` when there is nothing to stand on, or it is not done.
    pub fn finish(self) -> Option<Nav> {
        (matches!(self.stage, Stage::Done) && !self.nav.places.is_empty()).then_some(self.nav)
    }
}

impl Nav {
    /// `None` when there is nothing to stand on.
    pub fn new(scene: &Scene, solids: &Solids) -> Option<Nav> {
        let mut s = Survey::new(scene, solids, None, Box::new(|n, m| triangles(n, m, &solids.doors).0))?;
        while !s.step(scene) {
            if work::stop(0.0) {
                return None;
            }
        }
        s.finish()
    }

    fn place(&self, i: u32) -> Option<&Place> {
        self.places.get(i as usize)
    }

    /// The place next to `p` in a direction, when one can step there.
    fn next(&self, p: &Place, dx: i32, dy: i32) -> u32 {
        let (x, y) = ((p.column as usize % self.wide) as i64 + i64::from(dx), (p.column as usize / self.wide) as i64 + i64::from(dy));
        if x < 0 || y < 0 || x >= self.wide as i64 || y >= self.deep as i64 {
            return NONE;
        }
        let c = y as usize * self.wide + x as usize;
        let (Some(a), Some(b)) = (self.first.get(c), self.first.get(c + 1)) else { return NONE };
        for i in *a..*b {
            if let Some(q) = self.place(i)
                && (q.z - p.z).abs() <= CLIMB
                && q.top.min(p.top) - q.z.max(p.z) >= HEADROOM
            {
                return i;
            }
        }
        NONE
    }

    fn column(&self, p: Vec2) -> Option<usize> {
        let q = (p - self.lo) * (1.0 / self.cell);
        let (x, y) = (q.x.floor(), q.y.floor());
        (x >= 0.0 && y >= 0.0 && x < self.wide as f64 && y < self.deep as f64).then(|| y as usize * self.wide + x as usize)
    }

    fn middle(&self, p: &Place) -> Vec3 {
        let (x, y) = (p.column as usize % self.wide, p.column as usize / self.wide);
        (self.lo + Vec2::new(x as f64 + 0.5, y as f64 + 0.5) * self.cell).to3(f64::from(p.z))
    }

    /// The place at `p` whose floor is closest to `p.z`, within `up` metres.
    fn stand(&self, p: Vec3, up: f64) -> Option<u32> {
        let c = self.column(p.xy())?;
        let (a, b) = (*self.first.get(c)?, *self.first.get(c + 1)?);
        let off = |i: u32| self.place(i).map_or(f64::INFINITY, |q| (f64::from(q.z) - p.z).abs());
        (a..b).min_by(|i, j| off(*i).total_cmp(&off(*j))).filter(|i| off(*i) <= up)
    }

    /// How much room there is around somebody standing at `p`.
    pub fn clear(&self, p: Vec3) -> f64 {
        self.stand(p, 0.4).and_then(|i| self.place(i)).map_or(0.0, |q| f64::from(q.clear))
    }

    /// The height of the floor at `p`.
    pub fn floor(&self, p: Vec3) -> Option<f64> {
        self.stand(p, 0.4).and_then(|i| self.place(i)).map(|q| f64::from(q.z))
    }

    /// The nearest place to stand with some room, on a floor at most `below` under `eye`.
    pub fn nearest(&self, eye: Vec3, reach: f64, below: f64) -> Option<u32> {
        self.near(eye, reach, below).into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    /// The same, but only a place `free` says yes to.
    pub fn nearest_free(&self, eye: Vec3, reach: f64, below: f64, free: impl Fn(Vec3) -> bool) -> Option<u32> {
        let mut all = self.near(eye, reach, below);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|b| b.1).find(|i| self.point(*i).is_some_and(&free))
    }

    /// Places to stand around `eye`, each with how far off it is.
    fn near(&self, eye: Vec3, reach: f64, below: f64) -> Vec<(f64, u32)> {
        let n = (reach / self.cell).ceil() as i64;
        let mut out = Vec::new();
        let Some(c) = self.column(eye.xy()) else { return out };
        let (x0, y0) = ((c % self.wide) as i64, (c / self.wide) as i64);
        for (dx, dy) in (-n..=n).flat_map(|y| (-n..=n).map(move |x| (x, y))) {
            let (x, y) = (x0 + dx, y0 + dy);
            if x < 0 || y < 0 || x >= self.wide as i64 || y >= self.deep as i64 {
                continue;
            }
            let c = y as usize * self.wide + x as usize;
            let (Some(a), Some(b)) = (self.first.get(c), self.first.get(c + 1)) else { continue };
            for i in *a..*b {
                let Some(p) = self.place(i) else { continue };
                let under = eye.z - f64::from(p.z);
                if !(-0.05..=below).contains(&under) || p.clear < 0.2 {
                    continue;
                }
                let off = (dx as f64).hypot(dy as f64) * self.cell + (under - super::EYE_HEIGHT).abs() * 0.3;
                if off <= reach + 2.0 {
                    out.push((off, i));
                }
            }
        }
        out
    }

    /// Places all over an area at a height, with the room around them.
    pub fn over(&self, inside: impl Fn(Vec2) -> bool, z: f64, lo: Vec2, hi: Vec2, every: f64) -> Vec<(u32, Vec3, f64)> {
        let n = |a: f64, b: f64| (((b - a) / every).ceil() as usize).clamp(1, 400);
        let (nx, ny) = (n(lo.x, hi.x), n(lo.y, hi.y));
        let mut out = Vec::new();
        for i in 0..nx * ny {
            let p = lo + Vec2::new(((i % nx) as f64 + 0.5) * (hi.x - lo.x) / nx as f64, ((i / nx) as f64 + 0.5) * (hi.y - lo.y) / ny as f64);
            if inside(p)
                && let Some(k) = self.stand(p.to3(z), 0.2)
                && let Some(q) = self.place(k)
            {
                out.push((k, self.middle(q), f64::from(q.clear)));
            }
        }
        out
    }

    pub fn point(&self, i: u32) -> Option<Vec3> {
        self.place(i).map(|p| self.middle(p))
    }

    /// Costs from a place to every other one within reach, and where each was come from.
    pub fn reach(&self, from: u32, narrow: f64, to: Option<u32>) -> (Vec<f32>, Vec<u32>) {
        let mut cost = vec![f32::INFINITY; self.places.len()];
        let mut back = vec![NONE; self.places.len()];
        let mut heap = BinaryHeap::new();
        if let Some(c) = cost.get_mut(from as usize) {
            *c = 0.0;
            heap.push(Next { cost: 0.0, at: from });
        }
        let narrow = narrow as f32;
        while let Some(Next { cost: so_far, at }) = heap.pop() {
            if to == Some(at) {
                break;
            }
            let Some(p) = self.place(at) else { continue };
            if cost.get(at as usize).is_none_or(|c| so_far > *c) {
                continue;
            }
            for (x, y, long) in SIDES {
                let n = self.next(p, x, y);
                let Some(q) = self.place(n).filter(|q| q.clear >= narrow) else { continue };
                // Steps are taken when there is no other way.
                let climb = (q.z - p.z).abs() * 2.0;
                let c = so_far + long * self.cell as f32 * weight(q.clear.min(p.clear)) + climb;
                if let Some(old) = cost.get_mut(n as usize)
                    && c < *old
                {
                    *old = c;
                    if let Some(b) = back.get_mut(n as usize) {
                        *b = at;
                    }
                    heap.push(Next { cost: c, at: n });
                }
            }
        }
        (cost, back)
    }

    /// The best way between two places, on the floor; through narrow places only when needed.
    pub fn way(&self, from: u32, to: u32) -> Option<Vec<Vec3>> {
        [0.3, 0.2, 0.12].iter().find_map(|narrow| {
            let (cost, back) = self.reach(from, *narrow, Some(to));
            cost.get(to as usize).filter(|c| c.is_finite())?;
            let mut out = Vec::new();
            let mut at = to;
            while at != NONE && out.len() <= self.places.len() {
                out.push(self.point(at)?);
                at = back.get(at as usize).copied().unwrap_or(NONE);
            }
            out.reverse();
            Some(out)
        })
    }
}

/// Put a triangle into the columns it lies over. x and y are in columns, z in metres.
fn sort_in(t: &[Vec3; 3], wide: usize, deep: usize, bands: &mut [(Vec<Piece>, usize)]) {
    let mut put = |y: usize, x: usize, (l, h): (f64, f64)| {
        if let Some(b) = bands.get_mut(y / BAND) {
            b.0.push(((y * wide + x) as u32, l as f32, h as f32));
        }
    };
    let [a, b, c] = t;
    let span = |f: &dyn Fn(&Vec3) -> f64, n: usize| {
        let (lo, hi) = (f(a).min(f(b)).min(f(c)), f(a).max(f(b)).max(f(c)));
        (lo.floor().max(0.0) as usize, (hi.floor().max(-1.0) + 1.0).min(n as f64) as usize)
    };
    let ((x0, x1), (y0, y1)) = (span(&|p| p.x, wide), span(&|p| p.y, deep));
    let heights = |p: &[Vec3]| p.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.z), h.max(q.z)));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    if x1 - x0 == 1 && y1 - y0 == 1 {
        put(y0, x0, heights(t));
        return;
    }
    let (mut row, mut half, mut cut) = (Vec::new(), Vec::new(), Vec::new());
    for y in y0..y1 {
        clip(t, |p| p.y - y as f64, &mut half);
        clip(&half, |p| (y + 1) as f64 - p.y, &mut row);
        if row.is_empty() {
            continue;
        }
        let (l, r) = row.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, r), p| (l.min(p.x), r.max(p.x)));
        let (from, to) = ((l.floor().max(0.0) as usize).max(x0), ((r.floor() + 1.0).max(0.0) as usize).min(x1));
        for x in from..to {
            clip(&row, |p| p.x - x as f64, &mut half);
            clip(&half, |p| (x + 1) as f64 - p.x, &mut cut);
            if !cut.is_empty() {
                put(y, x, heights(&cut));
            }
        }
    }
}
