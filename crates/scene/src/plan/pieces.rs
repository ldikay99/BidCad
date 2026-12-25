//! Furniture on a sheet that does not say where its furniture is.
//!
//! A plotted plan has layers for line weights and colours: floor boards, beds and basins lie on
//! the same one, and lines that touch may be half of a room. What stays together on paper is the
//! outline: a bed, a basin or a car is a closed outline of a known size with smaller ones in it,
//! and the smaller ones say which it is. A second look goes by what stands beside what: seats
//! around a table, a small box at the head of a bed, a low table before a sofa, cabinets in a row
//! with a sink.
//!
//! Only what leaves no other reading gets a name: a wrong piece is worse than none. The other
//! outlines of furniture's size are handed back with what they look like, and stay lines.

use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::TAU,
};

use bidcad_geom::{Bounds2, BoxTree, Mat3, Vec2, shoelace};

use super::{
    LayerRole, RoomKind, Work,
    bands::connected,
    flatten::{Mark, Sheet, Symbol, Tag},
    poly, symbols,
};

/// Most outlines and most pieces that are looked at.
const OUTLINES: usize = 40_000;
const PIECES: usize = 3_000;
/// Longest outline of something that is not a building, and widest.
const LONG: f64 = 7.0;
const WIDE: f64 = 2.8;
/// Longest thing somebody can say something about.
const FAR: f64 = 500.0;
/// How far a part may stand out of the outline it belongs to.
const LOOSE: f64 = 0.02;
/// Outlines without a name that are told.
const TOLD: usize = 200;
/// From here on a piece is made; what is less sure stays lines.
const SURE: f64 = 0.9;
/// Most parts of walls that are looked at for whether they are a cupboard at the wall.
const AT_WALLS: usize = 5_000;

/// Width and length of a rug, and how far its border is from its edge, in metres.
const RUG: ([f64; 2], [f64; 2], [f64; 2]) = ([1.25, 3.7], [1.4, 4.7], [0.03, 0.15]);

/// What was found.
#[derive(Default)]
pub(super) struct Found {
    /// Named pieces: the drawing of each and its component.
    pub list: Vec<(Symbol, &'static str)>,
    /// Outlines of furniture's size that stay lines, and what each may be.
    pub rest: Vec<(Symbol, Option<&'static str>)>,
}

/// A closed outline in its own directions.
#[derive(Clone, Debug)]
struct Outline {
    pts: Vec<Vec2>,
    round: bool,
    /// Middle of the smallest box around it, the direction of the long side and the lengths.
    c: Vec2,
    u: Vec2,
    l: f64,
    w: f64,
    /// How much of the box it fills.
    fill: f64,
}

impl Outline {
    /// Of something that is not a building.
    fn new(pts: Vec<Vec2>, round: bool) -> Option<Outline> {
        Outline::any(pts, round).filter(|o| o.l < LONG)
    }
    fn any(pts: Vec<Vec2>, round: bool) -> Option<Outline> {
        if pts.len() < 3 || pts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return None;
        }
        // The smallest box stands on one of the sides.
        let mut sides: Vec<Vec2> = pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| *b - *a).filter(|d| d.len() > 0.02).collect();
        sides.sort_by(|a, b| b.len().total_cmp(&a.len()));
        sides.truncate(24);
        sides.push(Vec2::X);
        let mut best: Option<(f64, Vec2, Vec2, f64, f64)> = None;
        for d in sides {
            let u = d.normalized();
            let v = u.perp();
            let mut b = Bounds2::EMPTY;
            for p in &pts {
                b.add(Vec2::new(p.dot(u), p.dot(v)));
            }
            let size = b.width() * b.height();
            if best.is_none_or(|x| size < x.0 - 1e-7) {
                let m = b.center();
                best = Some((size, u, u * m.x + v * m.y, b.width(), b.height()));
            }
        }
        let (size, u, c, l, w) = best?;
        let (u, l, w) = if l < w { (u.perp(), w, l) } else { (u, l, w) };
        let fill = shoelace(&pts).abs() / size.max(1e-9);
        (l > 0.02).then_some(Outline { pts, round, c, u, l, w, fill })
    }
    /// A place from the middle of the box, along its sides.
    fn at(&self, p: Vec2) -> Vec2 {
        let d = p - self.c;
        Vec2::new(d.dot(self.u), d.dot(self.u.perp()))
    }
    fn holds(&self, p: Vec2, by: f64) -> bool {
        let q = self.at(p);
        q.x.abs() <= self.l / 2.0 + by && q.y.abs() <= self.w / 2.0 + by
    }
    fn covers(&self, o: &Outline) -> bool {
        o.pts.iter().all(|p| self.holds(*p, LOOSE))
    }
    fn size(&self) -> f64 {
        self.l * self.w
    }
    fn bounds(&self) -> Bounds2 {
        Bounds2::from_points(self.pts.iter().copied())
    }
    fn is_box(&self) -> bool {
        !self.round && self.fill > 0.85
    }
    /// The box on the sheet.
    fn frame(&self) -> Frame {
        Frame { c: self.c, u: self.u, half: Vec2::new(self.l / 2.0, self.w / 2.0) }
    }
}

/// A turned box on the sheet.
#[derive(Clone, Copy, Debug)]
struct Frame {
    c: Vec2,
    u: Vec2,
    half: Vec2,
}

impl Frame {
    fn at(&self, p: Vec2) -> Vec2 {
        let d = p - self.c;
        Vec2::new(d.dot(self.u), d.dot(self.u.perp()))
    }
    fn holds(&self, p: Vec2) -> bool {
        let q = self.at(p);
        q.x.abs() <= self.half.x + LOOSE && q.y.abs() <= self.half.y + LOOSE
    }
    fn bounds(&self) -> Bounds2 {
        Bounds2::from_points(self.corners())
    }
    fn corners(&self) -> [Vec2; 4] {
        let (x, y) = (self.u * self.half.x, self.u.perp() * self.half.y);
        [self.c - x - y, self.c + x - y, self.c + x + y, self.c - x + y]
    }
    /// Whether a corner of one lies on the other, or no farther than `by` from it.
    fn touches(&self, o: &Frame, by: f64) -> bool {
        let on = |f: &Frame, q: Vec2| {
            let p = f.at(q);
            p.x.abs() < f.half.x + by && p.y.abs() < f.half.y + by
        };
        o.corners().iter().any(|q| on(self, *q)) || self.corners().iter().any(|q| on(o, *q))
    }
    /// The box around this one and the points.
    fn with<'a>(&self, pts: impl Iterator<Item = &'a Vec2>) -> Frame {
        let mut b = Bounds2 { min: -self.half, max: self.half };
        pts.for_each(|p| b.add(self.at(*p)));
        let m = b.center();
        Frame { c: self.c + self.u * m.x + self.u.perp() * m.y, u: self.u, half: Vec2::new(b.width() / 2.0, b.height() / 2.0) }
    }
}

/// An outline with what is drawn in it.
struct Piece<'a> {
    o: &'a Outline,
    kids: Vec<&'a Outline>,
    /// Lines in it, from its middle and along its sides.
    lines: Vec<(Vec2, Vec2)>,
}

fn within(v: f64, a: f64, b: f64) -> bool {
    (a..=b).contains(&v)
}

impl Piece<'_> {
    fn kid(&self, f: impl Fn(&Outline, Vec2) -> bool) -> usize {
        self.kids.iter().filter(|k| f(k, self.o.at(k.c))).count()
    }
    /// Outlines that lie in no other one of these.
    fn outer<'b>(of: &[&'b Outline]) -> Vec<&'b Outline> {
        of.iter().filter(|k| !of.iter().any(|o| o.size() > k.size() * 1.03 && o.covers(k))).copied().collect()
    }
    fn pillows(&self) -> usize {
        self.kid(|k, at| within(k.l, 0.4, 1.05) && within(k.w, 0.25, 0.6) && at.x.abs() > 0.28 * self.o.l && k.fill > 0.8)
    }
    /// Lines from corner to corner, both ways, or from the four corners to the middle.
    fn crossed(&self) -> bool {
        let (x, y) = (self.o.l / 2.0, self.o.w / 2.0);
        let near = 0.12 * self.o.w + 0.02;
        let corner = [Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)];
        let line = |p: Vec2, q: Vec2| self.lines.iter().any(|(a, b)| a.dist(p) < near && b.dist(q) < near || a.dist(q) < near && b.dist(p) < near);
        let half = |c: &Vec2| {
            self.lines.iter().any(|(a, b)| a.dist(*c) < near && b.len() < 0.25 * self.o.w || b.dist(*c) < near && a.len() < 0.25 * self.o.w)
        };
        line(corner[0], corner[2]) && line(corner[1], corner[3]) || corner.iter().all(half)
    }
    fn burners(&self) -> usize {
        let round: Vec<&Outline> = self.kids.iter().filter(|k| k.round).copied().collect();
        Self::outer(&round).iter().filter(|k| within(k.l, 0.12, 0.32)).count()
    }
    /// Bowls with a tap or a drain, and nothing else as large.
    fn bowls(&self) -> usize {
        let o = self.o;
        let bowl: Vec<&Outline> = self
            .kids
            .iter()
            .filter(|k| within(k.w, 0.2, 0.5) && within(k.l, 0.28, 0.75) && (k.round || k.pts.len() > 8) && k.size() < 0.75 * o.size())
            .copied()
            .collect();
        let bowl = Self::outer(&bowl).len();
        let other = Self::outer(&self.kids).iter().filter(|k| k.l > 0.28).count();
        if self.kid(|k, _| k.l < 0.08) > 0 && other == bowl && bowl <= 3 { bowl } else { 0 }
    }
    /// Lines that go across from one long side towards the other.
    fn across(&self, from: f64, to: f64) -> usize {
        self.lines.iter().filter(|(a, b)| within(a.dist(*b), from, to) && (a.x - b.x).abs() < 0.5 * a.dist(*b)).count()
    }

    /// What it is, by itself.
    fn name(&self, room: Option<RoomKind>) -> Option<(&'static str, f64)> {
        let o = self.o;
        let (l, w) = (o.l, o.w);
        let is_box = o.is_box();
        let pillows = self.pillows();
        let wet = room.is_some_and(RoomKind::wet);
        if within(l, 1.75, 2.35) && within(w, 0.75, 2.25) && is_box && pillows > 0 {
            return Some((if w >= 1.25 { "bed.double" } else { "bed.single" }, 1.0));
        }
        let garage = room.is_none_or(|r| r.outdoors() || r == RoomKind::Garage);
        if within(l, 3.4, 5.6) && within(w, 1.5, 2.3) && within(o.fill, 0.8, 0.998) && self.kids.len() > 1 && garage {
            return Some(("car", if self.kids.len() > 3 { 1.0 } else { 0.8 }));
        }
        let middle = |k: &Outline, at: Vec2| k.l < 0.35 && at.len() < 0.35 * w;
        if within(l, 0.7, 1.8) && within(w, 0.65, 1.2) && is_box && l < 2.3 * w && self.kid(middle) > 0 {
            if self.crossed() {
                return Some(("shower", 1.0));
            }
            if wet && self.kid(|k, _| k.l > 0.35 && k.l < 0.7 * l) == 0 {
                return Some(("shower", 0.8));
            }
        }
        if within(l, 1.35, 2.05) && within(w, 0.6, 1.0) && o.fill > 0.8 && pillows == 0 {
            let inner = self.kid(|k, _| k.l > 0.7 * l && k.w > 0.5 * w && k.fill < 0.985 && k.pts.len() > 8);
            if inner > 0 && !matches!(room, Some(RoomKind::Living | RoomKind::Bedroom | RoomKind::Dining)) {
                return Some(("bathtub", 1.0));
            }
        }
        if within(l, 0.5, 1.0) && within(w, 0.4, 0.65) && is_box && within(self.burners() as f64, 3.0, 6.0) {
            return Some(("cooktop.gas", 1.0));
        }
        let drum = self.kid(|k, at| k.round && within(k.l, 0.28, 0.56) && at.len() < 0.15);
        if within(l, 0.52, 0.75) && within(w, 0.5, 0.72) && is_box && drum > 0 && !self.crossed() {
            return Some(("washer", if wet || matches!(room, Some(RoomKind::Laundry | RoomKind::Kitchen | RoomKind::Plant)) { 1.0 } else { 0.8 }));
        }
        if within(w, 0.3, 0.68) && within(l, 0.36, 2.6) && is_box && pillows == 0 && self.bowls() > 0 {
            return Some(("@sink", 1.0));
        }
        if within(l, 0.55, 0.95) && within(w, 0.55, 0.85) && is_box && self.kids.is_empty() && self.crossed() && room == Some(RoomKind::Kitchen) {
            return Some(("refrigerator", 0.8));
        }
        if within(w, 0.45, 0.72) && within(l, 0.9, 4.0) && is_box && self.kids.is_empty() {
            let hangers = self.across(0.25, 0.66);
            if hangers >= 8 && hangers as f64 > 4.0 * l {
                return Some(("wardrobe", 1.0));
            }
        }
        if within(w, 0.22, 0.42) && within(l, 0.7, 4.0) && is_box && self.kids.is_empty() {
            let books = self.across(0.5 * w, 0.9 * w);
            if books >= 8 && books as f64 > 4.0 * l {
                return Some(("bookcase", 1.0));
            }
        }
        self.seat().filter(|_| !wet)
    }

    /// Sofas and armchairs: a seat between a back and two arms.
    fn seat(&self) -> Option<(&'static str, f64)> {
        let o = self.o;
        let (l, w) = (o.l, o.w);
        if within(w, 0.68, 1.9) && within(l, 1.3, 3.6) {
            let back = |k: &Outline| k.l > 0.7 * l && k.w < 0.3;
            let strip = self.kid(|k, at| back(k) && k.l > 0.9 * l && k.w < 0.36 * w && at.y.abs() > 0.3 * w);
            let arms = self.kid(|k, at| k.w < 0.27 && within(k.l, 0.5 * w, 1.01 * w) && at.x.abs() > 0.38 * l);
            if w < 1.2 && o.is_box() && strip > 0 && arms > 1 {
                return Some(("sofa", 1.0));
            }
            let cushions: Vec<&Outline> =
                self.kids.iter().filter(|k| within(k.l, 0.5, 1.0) && within(k.w, 0.45, 0.95) && k.fill > 0.85).copied().collect();
            let bench = self.kid(|k, _| k.l > 0.55 * l && within(k.w, 0.4, 0.9));
            if self.kid(|k, _| back(k)) > 0 && (Self::outer(&cushions).len() > 1 || bench > 0) {
                return Some((if o.fill < 0.85 { "sofa.corner" } else { "sofa" }, 1.0));
            }
        }
        if within(w, 0.66, 1.05) && within(l, 0.66, 1.15) && o.is_box() {
            let strip = self.kid(|k, at| k.l > 0.9 * w && k.w < 0.36 * w && at.len() > 0.28 * w);
            let arms = self.kid(|k, _| k.w < 0.27 && k.l > 0.5 * w);
            if strip > 0 && arms > 2 {
                return Some(("armchair", 1.0));
            }
            let seat = self.kid(|k, _| within(k.l, 0.45, 0.85) && within(k.w, 0.4, 0.8));
            let sides = self.kid(|k, _| k.l > 0.5 * l && k.w < 0.26);
            if seat > 0 && (sides > 1 || o.fill < 0.99 && o.pts.len() > 12 && !self.crossed()) {
                return Some(("armchair", 1.0));
            }
        }
        None
    }
}

/// Something that got a name.
struct Named {
    id: &'static str,
    sure: f64,
    frame: Frame,
    /// Outlines it is made of.
    of: Vec<usize>,
}

/// The pieces by index, with what is found out about them.
struct Table<'a> {
    list: &'a [Piece<'a>],
    tree: BoxTree,
    used: Vec<bool>,
    named: Vec<Named>,
}

impl Table<'_> {
    fn free(&self, i: usize) -> bool {
        !self.used.get(i).copied().unwrap_or(true)
    }
    /// Pieces whose box comes near a frame.
    fn near(&self, f: &Frame, by: f64, work: &mut Work) -> Vec<usize> {
        let b = f.bounds().expand(by);
        let mut hits = Vec::new();
        self.tree.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
        if !work.take(1 + hits.len() as u64) {
            return Vec::new();
        }
        let mut hits: Vec<usize> = hits.into_iter().map(|i| i as usize).collect();
        hits.sort_unstable();
        hits
    }
    /// Give a name, and take what lies in it from the others.
    fn take(&mut self, id: &'static str, sure: f64, frame: Frame, of: Vec<usize>, work: &mut Work) {
        for i in self.near(&frame, LOOSE, work) {
            let inside = self.list.get(i).is_some_and(|p| p.o.pts.iter().all(|q| frame.holds(*q)));
            if let Some(u) = self.used.get_mut(i).filter(|_| inside) {
                *u = true;
            }
        }
        self.named.push(Named { id, sure, frame, of });
    }
    fn frames(&self, ids: &[&str]) -> Vec<Frame> {
        self.named.iter().filter(|n| ids.contains(&n.id)).map(|n| n.frame).collect()
    }

    /// Boxes with one more box in them, all round at the same small distance from the edge: rugs. It
    /// is certain when something stands on it or across its edge, which nothing else on a floor
    /// has. Each with its border.
    fn rugs(&self, room: &dyn Fn(Vec2) -> Option<RoomKind>, in_wall: &dyn Fn(Vec2) -> bool, work: &mut Work) -> Vec<(usize, usize, bool)> {
        let mut out: Vec<(usize, usize, bool)> = Vec::new();
        for (i, p) in self.list.iter().enumerate() {
            let o = p.o;
            let size = within(o.w, RUG.0[0], RUG.0[1]) && within(o.l, RUG.1[0], RUG.1[1]);
            if !size || !self.free(i) || o.round || o.fill < 0.97 || p.crossed() || room(o.c).is_some_and(RoomKind::wet) {
                continue;
            }
            let border = |k: &Outline| {
                let (x, y) = ((o.l - k.l) / 2.0, (o.w - k.w) / 2.0);
                let level = o.u.dot(k.u).abs();
                (level > 0.999 || level < 0.03 && (k.l - k.w).abs() < 0.02)
                    && k.fill > 0.97
                    && within(x, RUG.2[0], RUG.2[1])
                    && (x - y).abs() < 0.015
                    && o.at(k.c).len() < 0.015
            };
            let f = o.frame();
            // The face of a room with a line round it is not a rug.
            let sides = [o.u * (f.half.x + 0.06), o.u * -(f.half.x + 0.06), o.u.perp() * (f.half.y + 0.06), o.u.perp() * -(f.half.y + 0.06)];
            if sides.iter().filter(|s| in_wall(o.c + **s)).count() > 2 || !work.take(1 + self.named.len() as u64) {
                continue;
            }
            let Some(k) = self.near(&f, 0.0, work).into_iter().find(|k| *k != i && self.list.get(*k).is_some_and(|k| border(k.o))) else { continue };
            let stood_on = self.named.iter().any(|n| f.touches(&n.frame, -0.05));
            out.push((i, k, stood_on));
        }
        out
    }

    /// What an outline that nothing tells for certain may be, from its room and what is beside it.
    fn guess(&self, p: &Piece, room: Option<RoomKind>, kitchen: &[Frame]) -> Option<&'static str> {
        use RoomKind as R;
        let (l, w) = (p.o.l, p.o.w);
        let boxed = p.o.is_box();
        let fan = p.kid(|k, at| k.round && within(k.l, 0.2, 0.6) && at.len() < 0.4 * l) > 0;
        let bordered = p.kid(|k, at| k.l > 0.8 * l && k.w > 0.6 * w && at.len() < 0.03) > 0;
        let near = |f: &Frame| f.touches(&p.o.frame(), 0.7);
        match room {
            _ if !boxed => None,
            Some(R::Plant) if within(l, 0.55, 1.1) && within(w, 0.55, 1.1) && fan => Some("furnace"),
            Some(R::Plant | R::Storage | R::Garage | R::Laundry) if within(w, 0.3, 0.65) && l >= 0.8 && p.kids.is_empty() => Some("shelf.steel"),
            _ if within(w, 0.55, 0.85) && within(l, 0.55, 0.95) && p.kids.is_empty() && kitchen.iter().any(near) => Some("refrigerator"),
            Some(R::Bedroom | R::Study) if within(w, 0.5, 0.85) && within(l, 1.0, 2.0) => Some("desk"),
            Some(R::Bedroom) if within(w, 0.38, 0.6) && within(l, 0.8, 2.0) && !p.kids.is_empty() && !bordered => Some("dresser"),
            Some(r) if !r.wet() && within(w, 0.3, 0.42) && within(l, 0.8, 1.7) && p.kids.is_empty() => Some("bench"),
            Some(R::Dining) if within(w, 0.35, 0.55) && within(l, 1.2, 2.6) => Some("sideboard"),
            Some(R::Living | R::Hall) if within(w, 0.28, 0.42) && within(l, 0.9, 1.8) => Some("console"),
            Some(R::Living | R::Hall) if within(w, 0.42, 0.55) && within(l, 1.4, 2.6) => Some("sideboard"),
            _ => None,
        }
    }

    /// What its own drawing says, the largest first; what lies in it is part of it.
    fn alone(&mut self, room: &dyn Fn(Vec2) -> Option<RoomKind>, work: &mut Work) {
        for (i, p) in self.list.iter().enumerate() {
            if !self.free(i) || p.o.l < 0.3 || p.o.w > WIDE {
                continue;
            }
            if let Some((id, sure)) = p.name(room(p.o.c)) {
                self.take(id, sure, p.o.frame(), vec![i], work);
            }
        }
    }

    /// Worktops and islands: long boxes with a hob or a sink in them, and the cabinets, the
    /// refrigerator and the oven that go on with the row.
    fn kitchens(&mut self, room: &dyn Fn(Vec2) -> Option<RoomKind>, work: &mut Work) {
        for (i, p) in self.list.iter().enumerate() {
            let o = p.o;
            if o.round || !within(o.l, 1.1, LONG) || !within(o.w, 0.5, WIDE) || room(o.c).is_some_and(RoomKind::wet) {
                continue;
            }
            // (Smaller than the box it stands in: a room's outline is not a worktop.)
            let area = o.size() * o.fill;
            let of = |id: &str, n: &Named| n.id == id && n.frame.half.x * n.frame.half.y * 4.0 < 0.6 * area && o.holds(n.frame.c, 0.0);
            let hob = p.burners() > 2 && p.burners() < 7 || self.named.iter().any(|n| of("cooktop.gas", n));
            let sink = self.named.iter().any(|n| of("@sink", n)) || o.is_box() && o.w < 0.75 && p.bowls() > 0;
            if !hob && !sink {
                continue;
            }
            let id = if o.is_box() && within(o.w, 0.5, 0.75) {
                "@kitchen"
            } else if o.is_box() && within(o.w, 0.75, 1.5) && within(o.l, 1.2, 4.0) {
                "kitchen.island"
            } else if within(area / o.l, 0.5, 1.3) && within(o.fill, 0.2, 0.85) {
                "@kitchen"
            } else {
                continue;
            };
            let mut frame = o.frame();
            if id == "kitchen.island" {
                let stools: Vec<usize> = self
                    .near(&frame, 0.5, work)
                    .into_iter()
                    .filter(|k| self.list.get(*k).is_some_and(|s| s.o.round && within(s.o.l, 0.26, 0.48) && !o.holds(s.o.c, 0.0)))
                    .collect();
                frame = frame.with(stools.iter().filter_map(|k| self.list.get(*k)).flat_map(|s| &s.o.pts));
            }
            self.named.retain(|n| !(matches!(n.id, "@sink" | "cooktop.gas") && o.holds(n.frame.c, 0.0)));
            self.take(id, 1.0, frame, vec![i], work);
        }
        // Along the row, from what is known.
        let mut at = 0;
        let mut row: Vec<Frame> = self.frames(&["@kitchen", "cooktop.gas", "refrigerator"]);
        row.extend(self.named.iter().filter(|n| n.id == "@sink" && room(n.frame.c) == Some(RoomKind::Kitchen)).map(|n| n.frame));
        while let Some(f) = row.get(at).copied().filter(|_| at < 200) {
            at += 1;
            for i in self.near(&f, 0.04, work) {
                let Some(p) = self.list.get(i).filter(|_| self.free(i)) else { continue };
                let o = p.o;
                if !o.is_box() || !within(o.w, 0.28, 0.75) || !within(o.l, 0.45, 3.0) || room(o.c).is_some_and(RoomKind::wet) {
                    continue;
                }
                let q = f.at(o.c);
                let turned = o.u.dot(f.u).abs() < 0.7;
                let (x, y) = if turned { (o.w / 2.0, o.l / 2.0) } else { (o.l / 2.0, o.w / 2.0) };
                let level = o.u.dot(f.u).abs();
                // Side by side, as deep as one another.
                let beside = |a: Vec2, h: Vec2| (a.x.abs() - f.half.x - h.x).abs() < 0.04 && a.y.abs() < 0.12 && (h.y - f.half.y).abs() < 0.1;
                let (x, y) = (Vec2::new(x, y), Vec2::new(y, x));
                // Round the corner of the room: its long side at the end of the row.
                let corner = level < 0.03
                    && within(o.w, 0.5, 0.75)
                    && within(f.half.y, 0.25, 0.4)
                    && f.half.x > 0.4
                    && (q.x.abs() - f.half.x - o.w / 2.0).abs() < 0.04
                    && q.y.abs() < o.l / 2.0 + f.half.y + 0.04;
                if corner && o.l > 0.9 {
                    row.push(o.frame());
                    self.tall(i, p, work);
                } else if !within(level, 0.03, 0.97) && (beside(q, x) || f.half.x < 0.5 && beside(Vec2::new(q.y, q.x), y)) {
                    let id = if p.crossed() && o.w > 0.5 && o.l < 1.0 { "refrigerator" } else { "cabinet.base" };
                    row.push(o.frame());
                    self.take(id, 0.9, o.frame(), vec![i], work);
                }
            }
        }
        // A crossed box alone may be a shaft; one that touches the cabinets is a refrigerator.
        let cabinets = self.frames(&["@kitchen", "cabinet.base", "cooktop.gas", "kitchen.island"]);
        for n in self.named.iter_mut().filter(|n| n.id == "refrigerator" && n.sure < SURE).take(200) {
            if cabinets.iter().take(200).any(|f| f.touches(&n.frame, 0.04)) {
                n.sure = SURE;
            }
        }
    }

    /// A row of cabinets with a refrigerator in it: the part between two lines across that is
    /// crossed from corner to corner.
    fn tall(&mut self, i: usize, p: &Piece, work: &mut Work) {
        let o = p.o;
        let (l, w) = (o.l / 2.0, o.w / 2.0);
        let mut at: Vec<f64> = p
            .lines
            .iter()
            .filter(|(a, b)| (a.x - b.x).abs() < 0.02 && a.dist(*b) > 0.93 * o.w)
            .map(|(a, b)| (a.x + b.x) / 2.0)
            .filter(|x| x.abs() < l - 0.1)
            .collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|b, a| *b - *a < 0.05);
        at.truncate(40);
        let ends: Vec<f64> = [-l].into_iter().chain(at).chain([l]).collect();
        let line = |p0: Vec2, p1: Vec2| p.lines.iter().any(|(a, b)| a.dist(p0) < 0.06 && b.dist(p1) < 0.06 || a.dist(p1) < 0.06 && b.dist(p0) < 0.06);
        let frame = |a: f64, b: f64| Frame { c: o.c + o.u * ((a + b) / 2.0), u: o.u, half: Vec2::new((b - a) / 2.0, w) };
        let mut from = -l;
        let mut parts: Vec<(&'static str, Frame)> = Vec::new();
        for (a, b) in ends.iter().zip(ends.iter().skip(1)) {
            let crossed = line(Vec2::new(*a, -w), Vec2::new(*b, w)) && line(Vec2::new(*a, w), Vec2::new(*b, -w));
            if crossed && within(b - a, 0.55, 1.05) {
                if a - from > 0.3 {
                    parts.push(("@kitchen", frame(from, *a)));
                }
                parts.push(("refrigerator", frame(*a, *b)));
                from = *b;
            }
        }
        if l - from > 0.3 {
            parts.push(("@kitchen", frame(from, l)));
        }
        for (id, f) in parts {
            self.take(id, 0.9, f, vec![i], work);
        }
        if let Some(u) = self.used.get_mut(i) {
            *u = true;
        }
    }

    /// A tank with a bowl before it.
    fn toilets(&mut self, work: &mut Work) {
        for (i, t) in self.list.iter().enumerate() {
            let tank = t.o;
            if !self.free(i) || !within(tank.l, 0.3, 0.56) || !within(tank.w, 0.1, 0.37) || tank.fill < 0.8 || tank.round {
                continue;
            }
            for k in self.near(&tank.frame(), 0.1, work) {
                let Some(b) = self.list.get(k).filter(|_| k != i && self.free(k)).map(|p| p.o) else { continue };
                let round = b.round || b.pts.len() > 8 && b.fill < 0.95;
                if !round || !within(b.l, 0.36, 0.62) || !within(b.w, 0.28, 0.46) {
                    continue;
                }
                let d = tank.at(b.c);
                let (gap, deep) = (d.y.abs() - (tank.w + b.l) / 2.0, d.y.abs() + (tank.w + b.l) / 2.0);
                if d.x.abs() < 0.05 && within(gap, -0.13, 0.06) && within(deep, 0.5, 0.88) {
                    let frame = tank.frame().with(b.pts.iter());
                    self.take("toilet", 1.0, frame, vec![i, k], work);
                    break;
                }
            }
        }
    }

    /// Tables and desks: a top with seats before its sides.
    fn tables(&mut self, room: &dyn Fn(Vec2) -> Option<RoomKind>, work: &mut Work) {
        let seat = |p: &Piece| within(p.o.l, 0.34, 0.62) && p.o.w > 0.75 * p.o.l && p.o.fill > 0.75;
        for (i, t) in self.list.iter().enumerate() {
            let top = t.o;
            let form = top.is_box() || top.fill > 0.75;
            if !self.free(i) || !within(top.w, 0.45, 1.7) || !within(top.l, 0.6, 4.5) || !form || room(top.c).is_some_and(RoomKind::wet) {
                continue;
            }
            // (place along the side, which side)
            let mut near: Vec<(usize, Vec2)> = Vec::new();
            for k in self.near(&top.frame(), 0.6, work) {
                let Some(c) = self.list.get(k).filter(|c| k != i && self.free(k) && seat(c)).map(|c| c.o) else { continue };
                let q = top.at(c.c);
                let (dx, dy) = (q.x.abs() - top.l / 2.0, q.y.abs() - top.w / 2.0);
                // A cabinet that goes on with the row is no seat.
                let flush = dx > dy && q.y.abs() < 0.06 && c.pts.iter().map(|p| top.at(*p).y.abs()).fold(0.0, f64::max) > 0.45 * top.w && c.is_box();
                let gap = if top.round { q.len() - top.l / 2.0 } else { dx.max(dy) };
                if within(gap, -0.05, 0.45) && (top.round || dx.min(dy) < 0.0) && !flush {
                    near.push((k, if dx > dy { Vec2::new(q.x.signum(), 0.0) } else { Vec2::new(0.0, q.y.signum()) }));
                }
            }
            near.truncate(24);
            let on = |s: Vec2| near.iter().filter(|n| n.1.dist(s) < 0.1).count();
            let sides = [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].map(on);
            let faced = sides[0] > 0 && sides[1] > 0 || sides[2] > 0 && sides[3] > 0;
            // Backs behind the seats: somebody sits here, whatever hides the other side.
            let backs = near.iter().filter(|(k, s)| self.backed(*k, top, *s, work)).count();
            // (A plain box beside a long one may be anything; a seat has round corners.)
            let rounded = near.first().and_then(|n| self.list.get(n.0)).is_some_and(|c| c.o.fill < 0.99 && c.o.pts.len() > 6);
            let id = match near.len() {
                0 => continue,
                1 if within(top.w, 0.45, 0.9) && within(top.l, 0.9, 2.6) && top.is_box() && sides[2] + sides[3] == 1 && (backs == 1 || rounded) => {
                    "desk"
                }
                1 => continue,
                2 if !faced && backs < 2 => continue,
                _ if !faced && backs < 2 && sides.iter().filter(|n| **n > 0).count() < 2 => continue,
                _ if top.w < 0.6 || top.round && top.l < 0.6 => continue,
                _ if top.round => "table.round",
                _ => "table.dining",
            };
            let seats: Vec<usize> = near.iter().map(|n| n.0).collect();
            let mut frame = top.frame().with(seats.iter().filter_map(|k| self.list.get(*k)).flat_map(|c| &c.o.pts));
            if backs > 0 {
                // The backs are a hand's breadth behind the seats.
                let more: Vec<usize> =
                    self.near(&frame, 0.12, work).into_iter().filter(|k| self.list.get(*k).is_some_and(|b| b.o.w < 0.12 && b.o.l < 0.7)).collect();
                frame = frame.with(more.iter().filter_map(|k| self.list.get(*k)).filter(|b| frame_near(&frame, b.o)).flat_map(|b| &b.o.pts));
            }
            // (Boxes on two sides that meet, without a back: a corner of cabinets is drawn so too.)
            let sure = if faced || backs > 1 || id == "desk" { 1.0 } else { 0.8 };
            self.take(id, sure, frame, [vec![i], seats].concat(), work);
        }
    }

    /// Whether a seat has a back on its side away from the table.
    fn backed(&self, seat: usize, top: &Outline, side: Vec2, work: &mut Work) -> bool {
        let Some(s) = self.list.get(seat) else { return false };
        let away = top.u * side.x + top.u.perp() * side.y;
        let thin = |o: &Outline| {
            o.w < 0.14 && within(o.l, 0.25, 0.7) && within((o.c - s.o.c).dot(away), 0.1, 0.4) && (o.c - s.o.c).dot(away.perp()).abs() < 0.08
        };
        s.kids.iter().any(|k| thin(k))
            || self.near(&s.o.frame(), 0.1, work).iter().filter_map(|k| self.list.get(*k)).any(|p| thin(p.o))
            || s.lines.iter().any(|(a, b)| {
                let v = s.o.u * (a.x + b.x) / 2.0 + s.o.u.perp() * ((a.y + b.y) / 2.0);
                a.dist(*b) > 0.6 * s.o.l && v.dot(away) > 0.1
            })
    }

    /// What its place tells: at the head of a bed, before a sofa, across from it, beside it.
    fn beside(&mut self, room: &dyn Fn(Vec2) -> Option<RoomKind>, work: &mut Work) {
        let mut found: Vec<(usize, &'static str, f64)> = Vec::new();
        let list = self.list;
        let beds: Vec<&Piece> = self.named.iter().filter(|n| n.id.starts_with("bed.")).filter_map(|n| list.get(*n.of.first()?)).collect();
        for bed in beds {
            let head: f64 = bed
                .kids
                .iter()
                .filter(|k| within(k.l, 0.4, 1.05) && within(k.w, 0.25, 0.6))
                .map(|k| bed.o.at(k.c).x)
                .filter(|x| x.abs() > 0.28 * bed.o.l)
                .sum();
            for i in self.near(&bed.o.frame(), 0.7, work) {
                let Some(o) = self.list.get(i).filter(|_| self.free(i)).map(|p| p.o) else { continue };
                let q = bed.o.at(o.c);
                let gap = q.y.abs() - (bed.o.w + o.l.min(o.w)) / 2.0;
                if within(o.l, 0.3, 0.7) && within(o.w, 0.28, 0.6) && o.is_box() && within(gap, -0.02, 0.3) && q.x * head.signum() > 0.2 * bed.o.l {
                    found.push((i, "nightstand", if self.list.get(i).is_some_and(|p| p.kids.is_empty()) { 0.7 } else { 1.0 }));
                }
            }
        }
        for sofa in self.frames(&["sofa", "sofa.corner", "armchair"]) {
            let long = sofa.half.x > 0.6;
            for i in self.near(&sofa, 5.0, work) {
                let Some(p) = self.list.get(i).filter(|_| self.free(i)) else { continue };
                let o = p.o;
                let q = sofa.at(o.c);
                let along = o.u.dot(sofa.u).abs();
                let gap = q.y.abs() - sofa.half.y - o.w / 2.0;
                if room(o.c).is_some_and(RoomKind::wet) {
                    continue;
                }
                if long
                    && q.x.abs() < 0.6 * sofa.half.x
                    && within(gap, 0.1, 0.95)
                    && within(o.l, 0.5, 1.7)
                    && within(o.w, 0.4, 1.1)
                    && o.fill > 0.7
                    && (along > 0.98 || o.l < 1.1 * o.w)
                {
                    found.push((i, "table.coffee", 0.95));
                } else if o.round
                    && within(o.l, 0.3, 0.6)
                    && p.lines.iter().filter(|(a, b)| a.mid(*b).len() < 0.02 && a.dist(*b) > 0.8 * o.l).count() > 1
                {
                    found.push((i, "lamp.floor", 0.9));
                } else if within(o.l, 0.3, 0.62)
                    && within(o.w, 0.3, 0.62)
                    && within(q.x.abs() - sofa.half.x - o.l / 2.0, -0.02, 0.25)
                    && q.y.abs() < sofa.half.y + 0.2
                    && !p.kids.is_empty()
                {
                    found.push((i, "table.side", 0.8));
                } else if long
                    && along > 0.98
                    && within(gap, 1.2, 5.0)
                    && q.x.abs() < sofa.half.x + 0.5
                    && within(o.w, 0.25, 0.6)
                    && within(o.l, 0.9, 3.6)
                    && o.is_box()
                    && p.kid(|k, _| k.w < 0.14 && k.l > 0.4 * o.l) > 0
                {
                    found.push((i, "tv.unit", 0.9));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(b.2.total_cmp(&a.2)));
        for (i, id, sure) in found {
            if let Some(o) = self.list.get(i).filter(|_| self.free(i)).map(|p| p.o) {
                self.take(id, sure, o.frame(), vec![i], work);
            }
        }
    }

    /// Plants: six leaves or more around one place.
    fn plants(&mut self, work: &mut Work) {
        let leaf = |o: &Outline| !o.round && within(o.l, 0.1, 0.7) && within(o.w, 0.02, 0.5 * o.l) && o.fill < 0.82;
        let leaves: Vec<usize> = self.list.iter().enumerate().filter(|(i, p)| self.free(*i) && leaf(p.o)).map(|(i, _)| i).collect();
        let place: BTreeMap<usize, usize> = leaves.iter().enumerate().map(|(k, i)| (*i, k)).collect();
        let mut pairs = Vec::new();
        for (k, i) in leaves.iter().enumerate() {
            let Some(o) = self.list.get(*i).map(|p| p.o) else { continue };
            pairs.extend(self.near(&o.frame(), 0.02, work).iter().filter_map(|j| place.get(j)).filter(|j| **j > k).map(|j| (k, *j)));
        }
        for g in connected(leaves.len(), &pairs) {
            let of: Vec<usize> = g.iter().filter_map(|k| leaves.get(*k)).copied().collect();
            let all: Vec<&Outline> = of.iter().filter_map(|i| self.list.get(*i)).map(|p| p.o).collect();
            let b = all.iter().fold(Bounds2::EMPTY, |b, o| b.union(&o.bounds()));
            let size = b.width().max(b.height());
            if all.len() < 6 || !within(size, 0.25, 2.0) || b.width().min(b.height()) < 0.7 * size {
                continue;
            }
            let c = all.iter().fold(Vec2::ZERO, |s, o| s + o.c) * (1.0 / all.len() as f64);
            let turned = all.iter().filter(|o| (c - o.c).dot(o.u.perp()).abs() < 0.2 * size).count();
            // They point to all sides.
            let mut to: Vec<usize> = all.iter().map(|o| (((o.c - c).angle() / TAU + 1.0).fract() * 4.0) as usize).collect();
            to.sort_unstable();
            to.dedup();
            if 4 * turned >= 3 * all.len() && to.len() > 2 {
                let frame = Frame { c: b.center(), u: Vec2::X, half: Vec2::new(b.width() / 2.0, b.height() / 2.0) };
                self.take("plant.indoor", 1.0, frame, of, work);
            }
        }
    }
}

fn frame_near(f: &Frame, o: &Outline) -> bool {
    o.pts.iter().all(|p| {
        let q = f.at(*p);
        q.x.abs() < f.half.x + 0.13 && q.y.abs() < f.half.y + 0.13
    })
}

fn tree(of: impl Iterator<Item = Bounds2>) -> BoxTree {
    BoxTree::bulk_load(of.enumerate().filter_map(|(i, b)| Some(([b.min.x, b.min.y], [b.max.x, b.max.y], u32::try_from(i).ok()?))).collect())
}

/// Everything drawn that may be part of a piece, with its bounds.
fn marks(s: &Sheet, longest: f64, pick: &dyn Fn(Tag) -> bool, inside: &dyn Fn(Vec2) -> bool) -> Vec<(Mark, Bounds2, Tag)> {
    let closed: BTreeSet<u32> = s.loops.iter().map(|l| l.tag.src).collect();
    let mut out: Vec<(Mark, Bounds2, Tag)> = Vec::new();
    let mut add = |m: Mark, t: Tag| {
        let b = m.bounds();
        if !b.is_empty() && b.is_finite() && b.width().max(b.height()) < longest && inside(b.center()) {
            out.push((m, b, t));
        }
    };
    s.loops.iter().filter(|l| pick(l.tag) && !l.fill).for_each(|l| add(Mark::Loop(l.points()), l.tag));
    s.circles.iter().filter(|c| pick(c.2)).for_each(|c| add(Mark::Circle(c.0, c.1), c.2));
    s.ellipses.iter().filter(|e| pick(e.1)).for_each(|e| add(Mark::Ellipse(e.0), e.1));
    s.lines.iter().filter(|l| pick(l.tag) && l.of_loop.is_none()).for_each(|l| add(Mark::Line(l.a, l.b), l.tag));
    s.arcs.iter().filter(|a| pick(a.tag) && !closed.contains(&a.tag.src)).for_each(|a| add(Mark::Arc(a.c, a.r, a.start, a.sweep), a.tag));
    out
}

/// The closed outlines among the marks, the largest first and none twice.
fn outlines(marks: &[(Mark, Bounds2, Tag)], work: &mut Work) -> Vec<Outline> {
    let mut all: Vec<Outline> = Vec::new();
    let mut parts: Vec<Vec<Vec2>> = Vec::new();
    for (m, ..) in marks {
        if !work.take(4) {
            break;
        }
        match m {
            Mark::Loop(p) => all.extend(Outline::new(p.clone(), p.len() > 10 && poly::as_circle(p).is_some())),
            Mark::Circle(c, r) if *r > 0.012 => {
                let p = (0..24).map(|i| Vec2::polar(*c, *r, f64::from(i) * TAU / 24.0)).collect();
                all.extend(Outline::new(p, true).map(|o| Outline { c: *c, l: 2.0 * r, w: 2.0 * r, ..o }));
            }
            Mark::Ellipse(e) => {
                let mut p = Vec::new();
                e.tessellate(0.004, &mut p);
                if e.is_full() {
                    p.pop();
                    all.extend(Outline::new(p, true));
                } else {
                    parts.push(p);
                }
            }
            Mark::Line(a, b) => parts.push(vec![*a, *b]),
            Mark::Arc(c, r, a, w) => {
                let n = (w / 0.3).ceil().clamp(1.0, 24.0) as usize;
                parts.push((0..=n).map(|i| Vec2::polar(*c, *r, a + w * i as f64 / n as f64)).collect());
            }
            _ => {}
        }
    }
    all.extend(symbols::chains(&parts).into_iter().filter_map(|p| Outline::new(p, false)));
    all.sort_by(|a, b| b.size().total_cmp(&a.size()));
    let mut seen: BTreeMap<(i64, i64), Vec<(Vec2, f64, f64)>> = BTreeMap::new();
    all.retain(|o| {
        let cell = |v: f64| (v / 0.02).round() as i64;
        let (x, y) = (cell(o.c.x), cell(o.c.y));
        let same = |v: &(Vec2, f64, f64)| v.0.dist(o.c) < 0.01 && (v.1 - o.l).abs() < 0.01 && (v.2 - o.w).abs() < 0.01;
        let twice = (-1..=1).any(|i| (-1..=1).any(|j| seen.get(&(x.saturating_add(i), y.saturating_add(j))).is_some_and(|v| v.iter().any(same))));
        if !twice {
            seen.entry((x, y)).or_default().push((o.c, o.l, o.w));
        }
        !twice
    });
    all.truncate(OUTLINES);
    all
}

/// Outlines of one size that lie side by side in both directions are tiles.
fn tiles(list: &[Outline], tree: &BoxTree, work: &mut Work) -> Vec<bool> {
    let mut hits = Vec::new();
    list.iter()
        .enumerate()
        .map(|(i, o)| {
            if o.round || o.fill < 0.97 {
                return false;
            }
            let b = o.bounds().expand(0.03);
            hits.clear();
            tree.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
            if !work.take(1 + hits.len() as u64) {
                return true;
            }
            let same = |k: &&u32| {
                **k as usize != i
                    && list.get(**k as usize).is_some_and(|p| (p.l - o.l).abs() < 0.01 && (p.w - o.w).abs() < 0.01 && p.c.dist(o.c) > 0.9 * o.w)
            };
            hits.iter().filter(same).count() >= 3
        })
        .collect()
}

/// Find the furniture that `inside` says belongs to the plan. `room` is the use of the room at a
/// place, as far as it is known.
pub(super) fn find(
    s: &Sheet,
    taken: &BTreeSet<u32>,
    inside: &dyn Fn(Vec2) -> bool,
    room: &dyn Fn(Vec2) -> Option<RoomKind>,
    indoors: &dyn Fn(Vec2) -> bool,
    in_wall: &dyn Fn(Vec2) -> bool,
    work: &mut Work,
) -> Found {
    let told = symbols::told(s);
    let own = |t: Tag| match s.role(t) {
        LayerRole::Furniture | LayerRole::Fixture => true,
        LayerRole::Unknown => !told,
        _ => false,
    };
    let mut marks = marks(s, LONG, &own, inside);
    // The back of a cupboard may lie on the face of the wall and is then one of the wall's lines,
    // but only an outline that lies in the wall altogether is a part of it.
    let mut at_walls = 0;
    marks.retain(|(m, _, t)| {
        !taken.contains(&t.src)
            || matches!(m, Mark::Loop(p) if {
                at_walls += 1;
                at_walls < AT_WALLS && !p.iter().all(|q| in_wall(*q))
            })
    });
    let list = outlines(&marks, work);
    let tree_of = tree(list.iter().map(Outline::bounds));
    let tile = tiles(&list, &tree_of, work);
    // Columns are filled, and a letter or a number in a small figure is a mark.
    let solid: Vec<Outline> = s.loops.iter().filter(|l| l.fill).filter_map(|l| Outline::new(l.points(), false)).filter(|o| o.l > 0.15).collect();
    let filled = tree(solid.iter().map(Outline::bounds));
    let short: Vec<Vec2> = s.texts.iter().filter(|t| t.value.trim().len() <= 4).map(|t| t.p).collect();
    let mut hits = Vec::new();
    let mut none = |o: &Outline, work: &mut Work| {
        let near = Bounds2::new(o.c, o.c).expand(0.02);
        hits.clear();
        filled.query_into([near.min.x, near.min.y], [near.max.x, near.max.y], 0, &mut hits);
        let same = |f: &Outline| f.c.dist(o.c) < 0.02 && (f.l - o.l).abs() < 0.03 && (f.w - o.w).abs() < 0.03;
        hits.iter().filter_map(|i| solid.get(*i as usize)).any(same)
            || o.l < 1.0 && (o.round || o.fill < 0.9) && work.take(short.len() as u64) && short.iter().any(|p| o.holds(*p, 0.0))
    };
    let list: Vec<Outline> = list.into_iter().zip(tile).filter(|(o, t)| !t && !none(o, work)).map(|(o, _)| o).collect();
    let tree_of = tree(list.iter().map(Outline::bounds));
    let drawn = tree(marks.iter().map(|m| m.1));
    let mut hits = Vec::new();
    let mut pieces: Vec<Piece> = Vec::with_capacity(list.len());
    for (i, o) in list.iter().enumerate() {
        let mut p = Piece { o, kids: Vec::new(), lines: Vec::new() };
        if o.l >= 0.3 && o.w <= RUG.0[1] {
            let b = o.frame().bounds();
            hits.clear();
            tree_of.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
            let near = hits.len();
            p.kids = hits
                .iter()
                .filter(|k| **k as usize != i)
                .filter_map(|k| list.get(*k as usize))
                .filter(|k| k.size() < 0.97 * o.size() && o.covers(k))
                .collect();
            hits.clear();
            drawn.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
            if !work.take(1 + (near + hits.len()) as u64) {
                break;
            }
            hits.sort_unstable();
            for m in hits.iter().filter_map(|k| marks.get(*k as usize)) {
                if let Mark::Line(a, b) = m.0
                    && o.holds(a, LOOSE)
                    && o.holds(b, LOOSE)
                {
                    p.lines.push((o.at(a), o.at(b)));
                }
            }
        }
        pieces.push(p);
    }
    let mut t = Table { used: vec![false; pieces.len()], list: &pieces, tree: tree_of, named: Vec::new() };
    t.alone(room, work);
    t.kitchens(room, work);
    t.toilets(work);
    t.tables(room, work);
    t.beside(room, work);
    t.plants(work);
    let rugs = t.rugs(room, in_wall, work);
    let kitchen = t.frames(&["@kitchen", "cabinet.base", "cooktop.gas", "kitchen.island"]);
    // The other outlines, those in no other one.
    let mut rest: Vec<(Frame, Option<&'static str>)> = Vec::new();
    for (i, p) in t.list.iter().enumerate() {
        let o = p.o;
        if rest.len() < TOLD
            && t.free(i)
            && !rugs.iter().any(|r| r.0 == i || r.1 == i)
            && within(o.l, 0.4, 4.0)
            && within(o.w, 0.25, 2.0)
            && o.fill > 0.7
            && indoors(o.c)
            && !rest.iter().any(|(f, _)| f.holds(o.c))
            && !t.named.iter().any(|n| n.frame.holds(o.c) || o.holds(n.frame.c, 0.0))
        {
            rest.push((o.frame(), t.guess(p, room(o.c), &kitchen)));
        }
    }
    // A narrow box with a fan in it outside is the unit of an air conditioner, or a tub with a plant.
    for (i, p) in t.list.iter().enumerate() {
        let o = p.o;
        let fan = |k: &Outline, at: Vec2| k.round && within(k.l, 0.55 * o.w, 0.95 * o.w) && at.y.abs() < 0.1 * o.w;
        if rest.len() < TOLD && t.free(i) && o.is_box() && within(o.l, 0.7, 1.1) && within(o.w, 0.26, 0.46) && !indoors(o.c) && p.kid(fan) > 0 {
            rest.push((o.frame(), Some("condenser")));
        }
    }
    let rugs: Vec<(Symbol, bool)> = rugs
        .iter()
        .filter_map(|(i, k, sure)| {
            let (o, k) = (t.list.get(*i)?.o, t.list.get(*k)?.o);
            Some((edges(s, &marks, &drawn, &[o, k], work)?, *sure))
        })
        .collect();
    let named = std::mem::take(&mut t.named);
    let mut symbol = |f: &Frame| symbol(s, &marks, &drawn, f, work);
    let mut out = Found::default();
    for n in named.iter().take(PIECES) {
        let Some(y) = symbol(&n.frame) else { continue };
        if n.sure < SURE {
            out.rest.push((y, Some(n.id).filter(|id| !id.starts_with('@'))));
        } else {
            out.list.push((y, n.id));
        }
    }
    out.rest.extend(rest.iter().filter_map(|(f, may)| Some((symbol(f)?, *may))));
    for (y, sure) in rugs {
        if sure {
            out.list.push((y, "rug"));
        } else {
            out.rest.push((y, Some("rug")));
        }
    }
    out
}

/// Only the outlines themselves, without what is drawn in them.
fn edges(s: &Sheet, marks: &[(Mark, Bounds2, Tag)], drawn: &BoxTree, of: &[&Outline], work: &mut Work) -> Option<Symbol> {
    let f = of.first()?.frame();
    let b = f.bounds().expand(LOOSE);
    let mut hits = Vec::new();
    drawn.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
    if !work.take(1 + 4 * hits.len() as u64) {
        return None;
    }
    hits.sort_unstable();
    let on = |o: &Outline, p: Vec2| {
        let q = o.at(p);
        (q.x.abs() - o.l / 2.0).max(q.y.abs() - o.w / 2.0).abs() < LOOSE
    };
    let holds = |m: &Mark| {
        of.iter().any(|o| match m {
            Mark::Line(a, b) => on(o, *a) && on(o, *b) && on(o, a.mid(*b)),
            Mark::Loop(p) => p.iter().all(|q| on(o, *q)),
            _ => false,
        })
    };
    let own: Vec<&(Mark, Bounds2, Tag)> = hits.iter().filter_map(|i| marks.get(*i as usize)).filter(|m| holds(&m.0)).take(200).collect();
    group(s, &own, &f)
}

/// What is drawn in a frame, around its middle and along its sides.
fn symbol(s: &Sheet, marks: &[(Mark, Bounds2, Tag)], drawn: &BoxTree, f: &Frame, work: &mut Work) -> Option<Symbol> {
    let b = f.bounds().expand(LOOSE);
    let mut hits = Vec::new();
    drawn.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
    if !work.take(1 + 4 * hits.len() as u64) {
        return None;
    }
    hits.sort_unstable();
    let holds = |m: &Mark| match m {
        Mark::Line(a, b) => f.holds(*a) && f.holds(*b),
        Mark::Arc(c, r, a, w) => [0.0, 0.5, 1.0].iter().all(|k| f.holds(Vec2::polar(*c, *r, a + w * k))),
        Mark::Loop(p) => p.iter().all(|q| f.holds(*q)),
        Mark::Circle(c, r) => [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].iter().all(|d| f.holds(*c + *d * *r)),
        Mark::Ellipse(e) => {
            let b = e.bounds();
            f.holds(b.min.mid(b.max)) && f.holds(b.min.lerp(b.max, 0.15)) && f.holds(b.min.lerp(b.max, 0.85))
        }
        Mark::Text(..) => false,
    };
    let own: Vec<&(Mark, Bounds2, Tag)> = hits.iter().filter_map(|i| marks.get(*i as usize)).filter(|m| holds(&m.0)).take(5_000).collect();
    group(s, &own, f)
}

/// Marks as one symbol, around the middle of a frame and along its sides.
fn group(s: &Sheet, own: &[&(Mark, Bounds2, Tag)], f: &Frame) -> Option<Symbol> {
    // Along the axes of the sheet where it nearly is.
    let quarter = TAU / 4.0;
    let turn = f.u.angle() - (f.u.angle() / quarter).round() * quarter;
    let turn = if turn.abs() < 0.004 { 0.0 } else { turn };
    let back = Mat3::rotate(-turn).then_before(Mat3::translate(-f.c));
    let tag = own.first()?.2;
    let mut sources: Vec<u32> = own.iter().map(|m| m.2.src).collect();
    sources.sort_unstable();
    sources.dedup();
    let mut local: Vec<Mark> = own.iter().map(|m| symbols::moved(m.0.clone(), &back, -turn)).collect();
    let texts = s.texts.iter().filter(|t| t.value.len() <= 6 && f.holds(t.p)).map(|t| symbols::moved(Mark::Text(t.p, t.value.clone()), &back, -turn));
    local.extend(texts.take(8));
    let bounds = local.iter().fold(Bounds2::EMPTY, |b, m| b.union(&m.bounds()));
    let place = Mat3::translate(f.c).then_before(Mat3::rotate(turn));
    (!bounds.is_empty()).then_some(Symbol { name: String::new(), tag, attribs: Vec::new(), marks: local, bounds, place, sources })
}

/// A stroke without its place: a point that turns with it, and its size.
fn stroke(m: &Mark) -> (Vec2, f64) {
    match m {
        Mark::Line(a, b) => (a.mid(*b), a.dist(*b)),
        Mark::Arc(c, r, ..) | Mark::Circle(c, r) => (*c, *r),
        Mark::Ellipse(e) => (e.center, e.major.len()),
        Mark::Loop(p) => {
            let c = p.iter().fold(Vec2::ZERO, |s, q| s + *q) * (1.0 / p.len().max(1) as f64);
            (c, shoelace(p).abs().sqrt())
        }
        Mark::Text(p, _) => (*p, 0.0),
    }
}

/// What these objects draw together as one symbol, and with `alike` what is drawn like it
/// elsewhere, also turned and mirrored; no more than `most`.
pub(super) fn drawn(s: &Sheet, src: &BTreeSet<u32>, alike: bool, most: usize, work: &mut Work) -> Vec<Symbol> {
    let mut out = Vec::new();
    // A block is one already.
    out.extend(s.symbols.iter().filter(|y| src.contains(&y.tag.src) || y.sources.iter().any(|x| src.contains(x))).take(most).cloned());
    if let Some(name) = out.first().map(|y| y.name.clone()).filter(|n| alike && !n.is_empty()) {
        out.extend(s.symbols.iter().filter(|y| y.name == name && !src.contains(&y.tag.src)).take(most).cloned());
    }
    let marks = marks(s, FAR, &|_| true, &|_| true);
    let own: Vec<usize> = marks.iter().enumerate().filter(|(_, m)| src.contains(&m.2.src)).map(|(i, _)| i).take(5_000).collect();
    let ends = |m: &Mark| match m {
        Mark::Line(a, b) => vec![*a, *b],
        Mark::Loop(p) => p.clone(),
        m => {
            let b = m.bounds();
            b.corners().to_vec()
        }
    };
    let pts: Vec<Vec2> = own.iter().filter_map(|i| marks.get(*i)).flat_map(|m| ends(&m.0)).collect();
    let of: Vec<(Mark, Bounds2, Tag)> = own.iter().filter_map(|i| marks.get(*i)).cloned().collect();
    let first = outlines(&of, work).into_iter().next();
    let frame = match &first {
        Some(o) => o.frame().with(pts.iter()),
        // A line alone, or lines that do not close.
        None => match (pts.as_slice(), Outline::any(pts.clone(), false)) {
            (_, Some(o)) => o.frame(),
            ([a, b], _) if a.dist(*b) > 1e-6 => Frame { c: a.mid(*b), u: (*b - *a).normalized(), half: Vec2::new(a.dist(*b) / 2.0, 0.0) },
            _ => return out,
        },
    };
    out.extend(group(s, &of.iter().collect::<Vec<_>>(), &frame));
    let Some(o) = first.filter(|_| alike) else { return out };
    // Its strokes from the middle of its outline, along the sides.
    let strokes: Vec<(Vec2, f64)> = of.iter().map(|m| stroke(&m.0)).map(|(p, r)| (o.at(p), r)).collect();
    let middle = o.at(frame.c);
    let tree = tree(marks.iter().map(|m| Bounds2::new(stroke(&m.0).0, stroke(&m.0).0)));
    let square = (o.l - o.w).abs() < 0.01;
    let mut hits = Vec::new();
    for x in outlines(&marks, work) {
        let same = |a: f64, b: f64| (a - b).abs() < 0.004 + 0.015 * b;
        if out.len() >= most || !same(x.l, o.l) || !same(x.w, o.w) || (x.fill - o.fill).abs() > 0.03 || x.c.dist(o.c) < 0.3 * o.w {
            continue;
        }
        let turns: &[Vec2] = if square { &[x.u, x.u.perp()] } else { &[x.u] };
        let mut best: Option<(Vec<usize>, Frame)> = None;
        for u in turns {
            for (sx, sy) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                let to = |q: Vec2| x.c + *u * (q.x * sx) + u.perp() * (q.y * sy);
                let mut got = Vec::new();
                for (p, r) in &strokes {
                    let q = to(*p);
                    hits.clear();
                    tree.query_into([q.x - 0.015, q.y - 0.015], [q.x + 0.015, q.y + 0.015], 0, &mut hits);
                    if !work.take(1 + hits.len() as u64) {
                        return out;
                    }
                    hits.sort_unstable();
                    got.extend(
                        hits.iter().map(|i| *i as usize).find(|i| marks.get(*i).is_some_and(|m| same(stroke(&m.0).1, *r) && !got.contains(i))),
                    );
                }
                if 10 * got.len() >= 9 * strokes.len() && best.as_ref().is_none_or(|b| got.len() > b.0.len()) {
                    best = Some((got, Frame { c: to(middle), u: *u, half: frame.half }));
                }
            }
        }
        out.extend(best.and_then(|(own, f)| group(s, &own.iter().filter_map(|i| marks.get(*i)).collect::<Vec<_>>(), &f)));
    }
    out
}
