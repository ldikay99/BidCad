//! What a block reference or a group of loose lines is: by name, by shape and by size.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_geom::{Bounds2, Mat3, Vec2, shoelace};

use super::{
    LayerRole, RoomKind, Work,
    bands::connected,
    flatten::{Mark, Sheet, Symbol, Tag},
    poly, words,
};

/// Drawn ends this close are joined.
const TOUCH: f64 = 0.004;

/// A closed outline of a symbol.
#[derive(Clone, Debug)]
pub(super) struct Ring {
    pub b: Bounds2,
    pub area: f64,
    pub pts: Vec<Vec2>,
    /// A circle or a full ellipse.
    pub round: bool,
}

impl Ring {
    fn new(pts: Vec<Vec2>, round: bool) -> Ring {
        Ring { b: Bounds2::from_points(pts.iter().copied()), area: shoelace(&pts).abs(), pts, round }
    }
    /// How much of its box it fills: 1 a rectangle, 0.785 a circle.
    pub fn fill(&self) -> f64 {
        self.area / (self.b.width() * self.b.height()).max(1e-12)
    }
    pub fn long(&self) -> f64 {
        self.b.width().max(self.b.height())
    }
    pub fn short(&self) -> f64 {
        self.b.width().min(self.b.height())
    }
}

/// A symbol's drawing sorted by form, in its local metres.
#[derive(Clone, Debug, Default)]
pub(super) struct Shape {
    pub b: Bounds2,
    /// Largest first. Circles of at least 12 cm radius are here too.
    pub rings: Vec<Ring>,
    pub circles: Vec<(Vec2, f64)>,
    pub arcs: Vec<(Vec2, f64, f64, f64)>,
    pub lines: Vec<(Vec2, Vec2)>,
    pub texts: Vec<(Vec2, String)>,
}

impl Shape {
    pub fn new(marks: &[Mark]) -> Shape {
        let mut s = Shape::default();
        let mut b = Bounds2::EMPTY;
        for m in marks {
            b = b.union(&m.bounds());
            match m {
                Mark::Line(p, q) => s.lines.push((*p, *q)),
                Mark::Arc(c, r, a, w) => s.arcs.push((*c, *r, *a, *w)),
                Mark::Circle(c, r) => {
                    s.circles.push((*c, *r));
                    if *r >= 0.12 {
                        s.rings.push(Ring::new((0..24).map(|i| Vec2::polar(*c, *r, f64::from(i) * std::f64::consts::TAU / 24.0)).collect(), true));
                    }
                }
                Mark::Ellipse(e) => {
                    let mut p = Vec::new();
                    e.tessellate(0.01, &mut p);
                    if e.is_full() {
                        p.pop();
                        s.rings.push(Ring::new(p, true));
                    } else {
                        s.lines.extend(p.windows(2).filter_map(|w| Some((*w.first()?, *w.get(1)?))));
                    }
                }
                Mark::Loop(p) => {
                    // (The circles of a PDF come as outlines of many short strokes.)
                    let circle = poly::as_circle(p);
                    s.circles.extend(circle);
                    s.rings.push(Ring::new(p.clone(), circle.is_some() && p.len() > 10));
                }
                Mark::Text(p, t) => s.texts.push((*p, t.clone())),
            }
        }
        s.b = b;
        s.close();
        s.rings.retain(|r| r.area.is_finite() && !r.b.is_empty());
        s.rings.sort_by(|a, b| b.area.total_cmp(&a.area));
        s
    }

    /// Outlines drawn line by line.
    fn close(&mut self) {
        let mut parts: Vec<Vec<Vec2>> = self.lines.iter().map(|(a, b)| vec![*a, *b]).collect();
        for (c, r, a, w) in &self.arcs {
            let n = (w / 0.3).ceil().clamp(1.0, 24.0) as usize;
            parts.push((0..=n).map(|i| Vec2::polar(*c, *r, a + w * i as f64 / n as f64)).collect());
        }
        if parts.len() < 3 || parts.len() > 2000 {
            return;
        }
        self.rings.extend(chains(&parts).into_iter().map(|p| Ring::new(p, false)));
    }
    pub fn long(&self) -> f64 {
        self.b.width().max(self.b.height())
    }
    pub fn short(&self) -> f64 {
        self.b.width().min(self.b.height())
    }
    pub fn has_text(&self, any: &[&str]) -> bool {
        self.texts.iter().any(|(_, t)| any.contains(&t.trim().to_lowercase().as_str()))
    }
    /// The part of the symbol inside `b`, for a symbol that holds several things.
    pub fn part(&self, b: &Bounds2) -> Shape {
        let e = b.expand(0.012);
        let inside = |c: Bounds2| !c.is_empty() && e.contains_box(&c);
        let mut s = Shape {
            b: Bounds2::EMPTY,
            rings: self.rings.iter().filter(|r| inside(r.b)).cloned().collect(),
            circles: self.circles.iter().filter(|(c, r)| inside(Bounds2::new(*c - Vec2::new(*r, *r), *c + Vec2::new(*r, *r)))).copied().collect(),
            arcs: self.arcs.iter().filter(|(c, r, a, w)| inside(Mark::Arc(*c, *r, *a, *w).bounds())).copied().collect(),
            lines: self.lines.iter().filter(|(p, q)| inside(Bounds2::new(*p, *q))).copied().collect(),
            texts: self.texts.iter().filter(|(p, _)| e.contains(*p)).cloned().collect(),
        };
        s.b = *b;
        s
    }
}

/// The closed outlines that lines and arcs drawn one by one make: ends that meet, no more than
/// two in a place.
pub(super) fn chains(parts: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    let mut ends: Vec<(Vec2, usize)> = Vec::new();
    let mut node = Vec::new();
    let mut cells: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    for p in parts {
        let mut pair = [0usize; 2];
        for (slot, q) in pair.iter_mut().zip([p.first(), p.last()].into_iter().flatten()) {
            let c = ((q.x / TOUCH).round() as i64, (q.y / TOUCH).round() as i64);
            let hit =
                (-1..=1).flat_map(|i| (-1..=1).map(move |j| (c.0.saturating_add(i), c.1.saturating_add(j)))).find_map(|k| cells.get(&k)).copied();
            *slot = hit.unwrap_or_else(|| {
                ends.push((*q, 0));
                cells.insert(c, ends.len() - 1);
                ends.len() - 1
            });
            if let Some(e) = ends.get_mut(*slot) {
                e.1 += 1;
            }
        }
        node.push(pair);
    }
    let groups = connected(ends.len(), &node.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>());
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); ends.len()];
    for (i, p) in node.iter().enumerate() {
        for e in p {
            if let Some(v) = of.get_mut(*e) {
                v.push(i);
            }
        }
    }
    for g in groups {
        if g.len() < 2 || g.iter().any(|n| ends.get(*n).is_none_or(|e| e.1 != 2)) {
            continue;
        }
        let Some(start) = g.first().copied() else { continue };
        let mut at = start;
        let mut last = usize::MAX;
        let mut ring: Vec<Vec2> = Vec::new();
        for _ in 0..=g.len() {
            let Some(i) = of.get(at).and_then(|v| v.iter().find(|i| **i != last)).copied() else { break };
            let (Some(p), Some(n)) = (parts.get(i), node.get(i)) else { break };
            if n[0] == at {
                ring.extend(p.iter().take(p.len().saturating_sub(1)));
                at = n[1];
            } else {
                ring.extend(p.iter().rev().take(p.len().saturating_sub(1)));
                at = n[0];
            }
            last = i;
            if at == start {
                break;
            }
        }
        if ring.len() > 2 {
            out.push(ring);
        }
    }
    out
}

/// Seats of about a chair's size: `(bounds, round)`.
pub(super) fn seats(s: &Shape, table: &Ring) -> Vec<Bounds2> {
    let mut out: Vec<Bounds2> = Vec::new();
    for r in &s.rings {
        // The seat itself is outside the table, though its front may be under it.
        if !(0.26..=0.72).contains(&r.long()) || r.short() < 0.26 || r.long() > 1.6 * r.short() || r.area >= 0.5 * table.area {
            continue;
        }
        if bidcad_geom::point_in_polygon(&table.pts, r.b.center()) {
            continue;
        }
        if out.iter().any(|o| o.expand(0.01).contains(r.b.center())) {
            continue;
        }
        out.push(r.b);
    }
    // Backrests drawn beside the seat belong to it.
    for r in &s.rings {
        if r.long() < 0.8
            && r.short() < 0.2
            && !bidcad_geom::point_in_polygon(&table.pts, r.b.center())
            && let Some(o) = out.iter_mut().filter(|o| o.expand(0.03).intersects(&r.b)).min_by(|a, b| {
                let c = r.b.center();
                a.center().dist(c).total_cmp(&b.center().dist(c))
            })
        {
            *o = o.union(&r.b);
        }
    }
    for (c, r, a, w) in &s.arcs {
        let b = Mark::Arc(*c, *r, *a, *w).bounds();
        if b.width().max(b.height()) < 0.8
            && !b.is_empty()
            && !bidcad_geom::point_in_polygon(&table.pts, b.center())
            && let Some(o) = out.iter_mut().find(|o| o.expand(0.06).intersects(&b) && o.expand(0.2).contains_box(&b))
        {
            *o = o.union(&b);
        }
    }
    out
}

/// A table with seats around it: the table's outline and the seats.
pub(super) fn table_with_seats(s: &Shape) -> Option<(Ring, Vec<Bounds2>)> {
    let table = s.rings.iter().find(|r| r.short() >= 0.45 && r.long() <= 6.5 && r.fill() > 0.7)?;
    // Nothing else as large beside it.
    let seats = seats(s, table);
    (!seats.is_empty()).then(|| (table.clone(), seats))
}

pub(super) fn burners(s: &Shape) -> usize {
    let mut c: Vec<Vec2> = Vec::new();
    for (p, r) in s.circles.iter().filter(|(_, r)| (0.05..=0.16).contains(r)) {
        if !c.iter().any(|q| q.dist(*p) < *r) {
            c.push(*p);
        }
    }
    c.len()
}

/// Basins or bowls inside a cabinet: outlines of a sink's size, the outer one of each.
pub(super) fn bowls(s: &Shape, within: &Bounds2) -> Vec<Bounds2> {
    let mut out: Vec<Bounds2> = Vec::new();
    for r in &s.rings {
        if r.short() >= 0.2
            && r.short() <= 0.55
            && r.long() <= 1.2
            && within.expand(0.01).contains_box(&r.b)
            && r.b.width() * r.b.height() < 0.75 * within.width() * within.height()
            && !out.iter().any(|o| o.expand(0.01).contains_box(&r.b))
        {
            out.push(r.b);
        }
    }
    out
}

/// What the shape and size alone say, with a confidence. Only forms that are drawn alike
/// everywhere are told: everything else is left to the name.
pub(super) fn by_shape(s: &Shape, role: LayerRole, room: Option<RoomKind>) -> Option<(&'static str, f64)> {
    let (l, w) = (s.long(), s.short());
    let outer = s.rings.first()?;
    let within = |v: f64, a: f64, b: f64| (a..=b).contains(&v);
    let small = s.circles.iter().filter(|(_, r)| *r < 0.05).count();
    let fixture = role == LayerRole::Fixture;
    let wet = room.is_some_and(RoomKind::wet);
    let crossed = |b: &Bounds2| {
        let [p, q, r, t] = b.corners();
        let on = |a: Vec2, c: Vec2| s.lines.iter().any(|(x, y)| (x.dist(a) < 0.06 && y.dist(c) < 0.06) || (x.dist(c) < 0.06 && y.dist(a) < 0.06));
        on(p, r) && on(q, t)
    };
    if role == LayerRole::Plant {
        return Some(if l >= 1.6 { ("tree", 0.9) } else { ("shrub", 0.9) });
    }
    // Car: the size, and glass drawn inside.
    if within(l, 3.4, 5.6) && within(w, 1.5, 2.3) && s.rings.len() + s.lines.len() > 3 && !within(l, 0.0, 3.4) {
        return Some(("car", 0.8));
    }
    // Bed: two metres long with pillows at one end.
    if within(l, 1.75, 2.45) && within(w, 0.75, 2.25) {
        let pillows = s
            .rings
            .iter()
            .filter(|r| within(r.long(), 0.35, 1.0) && within(r.short(), 0.2, 0.65))
            .filter(|r| {
                let along =
                    if s.b.height() >= s.b.width() { (r.b.center().y - s.b.center().y).abs() } else { (r.b.center().x - s.b.center().x).abs() };
                along > 0.25 * l
            })
            .count();
        if pillows > 0 && !fixture {
            return Some((if w >= 1.25 { "bed.double" } else { "bed.single" }, 0.9));
        }
    }
    let bowl =
        |a: f64, b: f64, c: f64, d: f64| s.rings.iter().find(|r| (r.round || r.fill() < 0.9) && within(r.long(), a, b) && within(r.short(), c, d));
    let tank = s.rings.iter().any(|r| within(r.long(), 0.3, 0.56) && within(r.short(), 0.1, 0.27) && r.fill() > 0.85);
    if within(l, 0.5, 0.86) && within(w, 0.3, 0.56) && bowl(0.32, 0.62, 0.24, 0.46).is_some() {
        if tank {
            return Some(("toilet", 0.9));
        }
        if (fixture || wet) && l > 1.25 * w && small <= 2 {
            return Some((if l > 0.6 { "toilet" } else { "bidet" }, 0.65));
        }
    }
    if within(l, 1.3, 2.05) && within(w, 0.62, 1.0) && (fixture || wet) {
        let inner = s.rings.iter().skip(1).any(|r| r.long() > 0.7 * l && r.short() > 0.55 * w);
        if inner {
            return Some(("bathtub", 0.85));
        }
    }
    if within(w, 0.65, 1.7) && within(l, 0.65, 2.0) && (fixture || wet) && outer.fill() > 0.7 {
        let drain = s.circles.iter().any(|(c, r)| *r < 0.16 && c.dist(s.b.center()) < 0.35 * w);
        if crossed(&outer.b) || drain {
            return Some(("shower", 0.8));
        }
    }
    let rings = burners(s);
    if within(l, 0.5, 1.0) && within(w, 0.42, 0.72) && (3..=6).contains(&rings) {
        return Some((if w > 0.57 { "range" } else { "cooktop.gas" }, 0.85));
    }
    // A bowl drawn alone.
    if wet && s.rings.len() == 1 && outer.round && within(l, 0.35, 0.66) && within(w, 0.28, 0.56) && s.lines.is_empty() {
        return Some(("basin", 0.6));
    }
    if within(l, 0.5, 0.75)
        && within(w, 0.5, 0.72)
        && outer.fill() > 0.85
        && s.circles.iter().any(|(_, r)| within(*r, 0.15, 0.28))
        && (fixture || role == LayerRole::Furniture || wet)
    {
        return Some(("washer", 0.7));
    }
    if within(l, 0.55, 1.05)
        && within(w, 0.5, 0.85)
        && (crossed(&outer.b) || s.has_text(&["ref", "ref.", "fr", "frig", "nev", "nevera", "fridge"]))
        && room != Some(RoomKind::Bathroom)
    {
        return Some(("refrigerator", 0.7));
    }
    let bowls = bowls(s, &outer.b);
    let basin = !bowls.is_empty() && small > 0;
    if (basin && fixture || basin && wet || bowls.len() == 1 && fixture) && within(w, 0.3, 0.68) && within(l, 0.33, 2.6) {
        return Some(match room {
            Some(RoomKind::Kitchen) => ("kitchen.sink", 0.8),
            Some(RoomKind::Laundry) => ("sink.laundry", 0.8),
            _ if l > 0.7 => ("vanity", 0.8),
            _ => ("basin", 0.8),
        });
    }
    if role == LayerRole::Fixture {
        return None;
    }
    if let Some((table, seats)) = table_with_seats(s)
        && seats.len() >= 2
    {
        return Some((if table.round { "table.round" } else { "table.dining" }, 0.85));
    }
    // Seats: one outline with a strip along its back.
    let strip = |min: f64| {
        s.rings.iter().skip(1).any(|r| r.short() < 0.38 * w && r.long() > min * outer.long().min(l) && (edge(&r.b, &s.b) || r.short() < 0.3 * w))
            || s.lines.iter().any(|(a, b)| a.dist(*b) > min * l && poly::seg_dist(s.b.center(), *a, *b) > 0.2 * w)
    };
    if within(w, 0.68, 1.15) && within(l, 1.35, 3.6) {
        if s.rings.len() >= 3 && strip(0.7) {
            return Some(("sofa", 0.75));
        }
        // The seat drawn inside the frame, nearer to the front than to the back or the other way.
        let seat = |r: &Ring| r.long() > 0.75 * l && within(r.short(), 0.3 * w, 0.75 * w) && r.b.center().dist(s.b.center()) > 0.05 * w;
        if s.rings.len() == 2 && s.rings.iter().skip(1).any(seat) && matches!(room, Some(RoomKind::Living | RoomKind::Other) | None) {
            return Some(("sofa", 0.6));
        }
    }
    if within(w, 0.66, 1.05) && within(l, 0.66, 1.1) && s.rings.len() >= 3 && strip(0.55) {
        return Some(("armchair", 0.7));
    }
    let arc = s.arcs.iter().any(|(_, r, _, w)| *r > 0.12 && *w > 1.2);
    if within(w, 0.36, 0.66) && within(l, 0.36, 0.7) && s.rings.len() + s.arcs.len() >= 2 && (arc || strip(0.6)) && small == 0 {
        return Some(("chair.dining", 0.7));
    }
    if within(w, 0.48, 0.72) && (0.9..=6.0).contains(&l) && matches!(room, Some(RoomKind::Bedroom | RoomKind::Closet)) {
        // Hangers: many short lines across.
        let n = s.lines.iter().filter(|(a, b)| within(a.dist(*b), 0.25, 0.65)).count();
        if n >= 6 {
            return Some(("wardrobe", 0.75));
        }
    }
    None
}

fn edge(a: &Bounds2, of: &Bounds2) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < 0.03;
    near(a.min.x, of.min.x) || near(a.max.x, of.max.x) || near(a.min.y, of.min.y) || near(a.max.y, of.max.y)
}

/// Whether the drawing says on which layers its furniture is.
pub(super) fn told(s: &Sheet) -> bool {
    let own = |t: Tag| matches!(s.role(t), LayerRole::Furniture | LayerRole::Fixture);
    s.symbols.iter().any(|y| own(y.tag)) || s.lines.iter().any(|l| own(l.tag)) || s.loops.iter().any(|l| own(l.tag))
}

/// Put loose lines, arcs and outlines on furniture layers together into symbols.
pub(super) fn loose(s: &Sheet, taken: &BTreeSet<u32>, inside: &dyn Fn(Vec2) -> bool, work: &mut Work) -> Vec<Symbol> {
    let pick = |t: Tag| matches!(s.role(t), LayerRole::Furniture | LayerRole::Fixture) && !taken.contains(&t.src);
    // One entry per drawn object: its marks and bounds.
    let mut of: BTreeMap<u32, (Vec<Mark>, Bounds2, Tag)> = BTreeMap::new();
    let mut add = |t: Tag, m: Mark| {
        let b = m.bounds();
        if b.is_empty() || !b.is_finite() {
            return;
        }
        let e = of.entry(t.src).or_insert_with(|| (Vec::new(), Bounds2::EMPTY, t));
        e.1 = e.1.union(&b);
        e.0.push(m);
    };
    for l in s.lines.iter().filter(|l| pick(l.tag) && l.of_loop.is_none()) {
        add(l.tag, Mark::Line(l.a, l.b));
    }
    // The arcs of closed outlines come with the outline.
    let closed: BTreeSet<u32> = s.loops.iter().map(|l| l.tag.src).collect();
    for a in s.arcs.iter().filter(|a| pick(a.tag) && !closed.contains(&a.tag.src)) {
        add(a.tag, Mark::Arc(a.c, a.r, a.start, a.sweep));
    }
    for c in s.circles.iter().filter(|c| pick(c.2)) {
        add(c.2, Mark::Circle(c.0, c.1));
    }
    for e in s.ellipses.iter().filter(|e| pick(e.1)) {
        add(e.1, Mark::Ellipse(e.0));
    }
    for l in s.loops.iter().filter(|l| pick(l.tag) && !l.fill) {
        add(l.tag, Mark::Loop(l.points()));
    }
    let mut list: Vec<(Vec<Mark>, Bounds2, Tag)> = of.into_values().filter(|e| e.1.width().max(e.1.height()) < 7.0 && inside(e.1.center())).collect();
    list.truncate(20_000);
    // Things that overlap or lie one in the other are one symbol; things that only touch are not,
    // except for thin parts such as backrests.
    let tree = bidcad_geom::BoxTree::bulk_load(
        list.iter().enumerate().map(|(i, e)| ([e.1.min.x, e.1.min.y], [e.1.max.x, e.1.max.y], u32::try_from(i).unwrap_or(u32::MAX))).collect(),
    );
    let mut pairs = Vec::new();
    let mut hits = Vec::new();
    for (i, a) in list.iter().enumerate() {
        hits.clear();
        let b = a.1.expand(0.004);
        tree.query_into([b.min.x, b.min.y], [b.max.x, b.max.y], 0, &mut hits);
        if !work.take(1 + hits.len() as u64) {
            break;
        }
        for j in hits.iter().map(|j| *j as usize).filter(|j| *j > i) {
            let Some(c) = list.get(j) else { continue };
            let o = Bounds2 { min: a.1.min.max(c.1.min), max: a.1.max.min(c.1.max) };
            let (ow, oh) = (o.max.x - o.min.x, o.max.y - o.min.y);
            let thin = |b: &Bounds2| b.width().min(b.height()) < 0.02;
            let area = |b: &Bounds2| (b.width() * b.height()).max(1e-9);
            let least = area(&a.1).min(area(&c.1));
            let line = |e: &(Vec<Mark>, Bounds2, Tag)| e.0.iter().all(|m| matches!(m, Mark::Line(..) | Mark::Arc(..)));
            // The bowl of a toilet runs a little into its tank.
            let oval = |e: &(Vec<Mark>, Bounds2, Tag)| e.0.iter().all(|m| matches!(m, Mark::Ellipse(_)));
            if (line(a) && line(c))
                || thin(&a.1)
                || thin(&c.1)
                || (ow > 0.0 && oh > 0.0 && ow * oh > 0.15 * least)
                || (oval(a) || oval(c)) && ow > 0.005 && oh > 0.005
            {
                pairs.push((i, j));
            }
        }
    }
    let mut out = Vec::new();
    for g in connected(list.len(), &pairs) {
        let mut marks = Vec::new();
        let mut b = Bounds2::EMPTY;
        let mut sources = Vec::new();
        let mut tag = None;
        for i in &g {
            if let Some(e) = list.get(*i) {
                marks.extend(e.0.iter().cloned());
                b = b.union(&e.1);
                sources.push(e.2.src);
                tag = tag.or(Some(e.2));
            }
        }
        let Some(tag) = tag else { continue };
        if b.width().max(b.height()) < 0.2 || marks.len() > 5000 {
            continue;
        }
        let texts = s.texts.iter().filter(|t| t.value.len() <= 6 && b.contains(t.p)).map(|t| Mark::Text(t.p, t.value.clone()));
        marks.extend(texts.take(8));
        // Local coordinates around its middle and along its longest side keep the form of block
        // symbols.
        let c = b.center();
        let turn = slant(&marks);
        let back = Mat3::rotate(-turn).then_before(Mat3::translate(-c));
        let marks: Vec<Mark> = marks.into_iter().map(|m| moved(m, &back, -turn)).collect();
        let mut bounds = marks.iter().fold(Bounds2::EMPTY, |b, m| b.union(&m.bounds()));
        if bounds.is_empty() {
            bounds = Bounds2 { min: b.min - c, max: b.max - c };
        }
        let place = Mat3::translate(c).then_before(Mat3::rotate(turn));
        out.push(Symbol { name: String::new(), tag, attribs: Vec::new(), marks, bounds, place, sources });
    }
    out
}

/// Angle of the longest straight side to the nearest axis, -45 to 45 degrees; 0 when it is along
/// one.
fn slant(marks: &[Mark]) -> f64 {
    let mut best = (0.0, Vec2::X);
    let mut see = |a: Vec2, b: Vec2| {
        let d = a.dist(b);
        if d > best.0 * 1.001 {
            best = (d, b - a);
        }
    };
    for m in marks {
        match m {
            Mark::Line(a, b) => see(*a, *b),
            Mark::Loop(p) if p.len() < 24 => poly::edges(p).for_each(|(a, b)| see(a, b)),
            _ => {}
        }
    }
    let q = std::f64::consts::FRAC_PI_2;
    let a = best.1.angle();
    let a = a - (a / q).round() * q;
    if a.abs() < 0.004 { 0.0 } else { a }
}

/// A mark moved by a rotation about the origin of `turn` and a translation.
pub(super) fn moved(m: Mark, t: &Mat3, turn: f64) -> Mark {
    let p = |v: Vec2| t.apply(v);
    match m {
        Mark::Line(a, b) => Mark::Line(p(a), p(b)),
        Mark::Arc(c, r, a, w) => Mark::Arc(p(c), r, a + turn, w),
        Mark::Circle(c, r) => Mark::Circle(p(c), r),
        Mark::Ellipse(mut e) => {
            e.center = p(e.center);
            e.major = e.major.rotate(turn);
            Mark::Ellipse(e)
        }
        Mark::Loop(v) => Mark::Loop(v.into_iter().map(p).collect()),
        Mark::Text(a, s) => Mark::Text(p(a), s),
    }
}

/// The component for a name's word once its size, its room and its drawing are known.
pub(super) fn refine(id: &'static str, s: &Shape, room: Option<RoomKind>, outdoors: bool) -> &'static str {
    let (l, w) = (s.long(), s.short());
    let round = s.rings.first().is_some_and(|r| r.round || r.fill() < 0.82 && l < 1.1 * w);
    match id {
        "bed.double" if w < 1.2 => "bed.single",
        "table.dining" | "table.round" if l < 0.72 => "table.side",
        "table.dining" if !outdoors && matches!(room, Some(RoomKind::Living)) && (0.7..=1.6).contains(&l) && w <= 0.75 && s.rings.len() < 6 => {
            "table.coffee"
        }
        "table.dining" if round => "table.round",
        "table.coffee" if outdoors && s.rings.len() < 2 => "table.coffee",
        "@sink" => match room {
            Some(RoomKind::Kitchen | RoomKind::Living | RoomKind::Dining) => "kitchen.sink",
            Some(RoomKind::Laundry) => "sink.laundry",
            _ if l > 0.7 => "vanity",
            _ => "basin",
        },
        "basin" if l > 0.7 && w > 0.35 => "vanity",
        "@heater" => {
            if w >= 0.42 {
                "water.heater.tank"
            } else {
                "water.heater"
            }
        }
        "@shelf" => match room {
            Some(RoomKind::Plant | RoomKind::Storage | RoomKind::Garage | RoomKind::Laundry) => "shelf.steel",
            _ => "bookcase",
        },
        "@screen" if w < 0.15 => "@screen",
        "@screen" => "screen",
        "sofa" if outdoors => "sofa.outdoor",
        "tree" if !outdoors && l < 1.6 => "plant.indoor",
        "plant.indoor" if outdoors && l >= 1.8 => "tree",
        "plant.indoor" if outdoors && l >= 0.45 => "shrub",
        "tree" if l < 1.2 => "shrub",
        "range" if w < 0.56 => "cooktop.gas",
        "cooktop.gas" if w > 0.57 && s.b.height().min(s.b.width()) > 0.57 && l < 0.95 => "range",
        "chair.dining" if w > 0.7 => "armchair",
        "oven" if w > 0.57 && burners(s) >= 3 => "range",
        x => x,
    }
}

/// Words for a component id in the report's counts.
pub(super) fn plural(id: &str) -> &'static str {
    let key = words::fold(id);
    let k = key.split(' ').next().unwrap_or("");
    match k {
        "bed" | "crib" => "beds",
        "sofa" => "sofas",
        "armchair" | "chair" | "stool" | "bench" | "lounger" => "seats",
        "table" | "desk" | "console" | "nightstand" => "tables and desks",
        "wardrobe" | "dresser" | "bookcase" | "sideboard" | "tv" | "filing" | "shelf" => "storage furniture",
        "cabinet" | "kitchen" | "hood" | "oven" | "range" | "cooktop" | "refrigerator" | "dishwasher" | "microwave" => "kitchen units",
        "toilet" | "bidet" | "urinal" | "vanity" | "basin" | "shower" | "bathtub" | "towel" | "mirror" => "bathroom fixtures",
        "washer" | "dryer" | "sink" => "laundry units",
        "water" | "furnace" | "condenser" | "panel" | "meter" | "receptacle" | "switch" | "smoke" | "diffuser" | "grille" | "fan" => {
            "service equipment"
        }
        "lamp" => "lamps",
        "tree" | "shrub" | "hedge" | "plant" | "grass" => "plants",
        "car" | "bicycle" => "vehicles",
        _ => "other objects",
    }
}
