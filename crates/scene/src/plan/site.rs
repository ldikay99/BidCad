//! Stairs, columns, railings and everything outside the walls.

use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::FRAC_PI_2,
};

use bidcad_doc::{Category3d, Shape3d, StairKind};
use bidcad_geom::{Bounds2, Vec2, Vec3, point_in_polygon};

use super::{
    LayerRole, PlanOptions, RoomKind, Work,
    emit::{self, Made},
    flatten::{Mark, Sheet, Symbol},
    furnish::{Item, plain, segments},
    graph::Rooms,
    poly,
    walls::Wall,
    words,
};

/// Ground, terraces and paving below the finished floor.
pub(super) const GROUND: f64 = -0.15;
const TERRACE: f64 = -0.02;
const PAVING: f64 = -0.12;
/// How far a surface goes into the ground.
const ROOTED: f64 = 0.06;

/// A surface outside the walls.
#[derive(Clone, Debug)]
pub(super) struct Region {
    pub kind: RoomKind,
    pub poly: Vec<Vec2>,
    pub name: String,
    pub src: u32,
    overhead: bool,
    /// On a layer for the site: paving, when nothing says what it is.
    site: bool,
    /// A step before an outside door, or a slab of the path that leads to it.
    step: Option<&'static str>,
}

impl Region {
    /// What a view of the garden is made for.
    pub fn shown_from_outside(&self) -> bool {
        !self.overhead && matches!(self.kind, RoomKind::Pool | RoomKind::Terrace)
    }
}

/// Closed outlines outside the walls that are labelled or drawn on a site layer.
pub(super) fn regions(s: &Sheet, rooms: &Rooms, inside: &dyn Fn(Vec2) -> bool, work: &mut Work) -> Vec<Region> {
    let mut list: Vec<(f64, Vec<Vec2>, u32, LayerRole)> = Vec::new();
    for l in s.loops.iter().filter(|l| !l.fill) {
        let role = s.role(l.tag);
        if !matches!(role, LayerRole::Site | LayerRole::Pool | LayerRole::Overhead | LayerRole::Unknown | LayerRole::Pattern) || !work.take(1) {
            continue;
        }
        let p = l.points();
        let a = poly::area(&p);
        let c = Bounds2::from_points(p.iter().copied()).center();
        if a > 0.24 && a < 5_000.0 && inside(c) && list.len() < 5_000 {
            list.push((a, p, l.tag.src, role));
        }
    }
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Region> = list
        .into_iter()
        .map(|(_, poly, src, role)| Region {
            kind: if role == LayerRole::Pool { RoomKind::Pool } else { RoomKind::Other },
            poly,
            name: String::new(),
            src,
            overhead: role == LayerRole::Overhead,
            site: role == LayerRole::Site,
            step: None,
        })
        .collect();
    // A label names the smallest outline around it.
    for t in &s.texts {
        let kinds = words::room_kinds(&t.value);
        let Some(kind) = kinds.into_iter().find(|k| k.outdoors()) else { continue };
        if !work.take(out.len() as u64) || rooms.at(t.p).is_some() {
            continue;
        }
        let fits = |r: &Region| (r.kind == RoomKind::Other || r.kind == kind) && swims(kind, &r.poly);
        if let Some(r) = out.iter_mut().find(|r| fits(r) && point_in_polygon(&r.poly, t.p)) {
            r.kind = kind;
            r.name = t.value.lines().next().unwrap_or("").trim().to_string();
        }
    }
    let unlabelled_site = |r: &Region| s.sources.get(r.src as usize).is_some();
    out.retain(|r| {
        let c = poly::inside_point(&r.poly, &[]).unwrap_or_default();
        unlabelled_site(r) && swims(r.kind, &r.poly) && !(rooms.indoors(c) && r.kind == RoomKind::Other)
    });
    out
}

/// Steps: a box before an outside door that nothing says what it is, and boxes of its size that go
/// on from it, the slabs of a path. `taken` are the outlines that something else is made of.
pub(super) fn steps(regions: &mut [Region], doors: &[Mouth], taken: &BTreeSet<u32>, work: &mut Work) {
    /// Most slabs of one path.
    const PATH: usize = 100;
    let boxes: Vec<(usize, Vec2, Vec2, Vec2)> = regions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RoomKind::Other && !r.site && !r.overhead && !taken.contains(&r.src))
        .filter_map(|(i, r)| poly::as_rect(&r.poly, 0.02).map(|(c, h, u)| (i, c, h, u)))
        .collect();
    let mut found: BTreeMap<usize, &'static str> = BTreeMap::new();
    for m in doors.iter().take(200) {
        if !work.take(boxes.len() as u64) {
            break;
        }
        // Half its size along the wall and away from it, for a box that lies square to the wall.
        let sized = |h: Vec2, u: Vec2| match u.dot(m.out).abs() {
            v if v < 0.02 => Some(h),
            v if v > 0.9998 => Some(Vec2::new(h.y, h.x)),
            _ => None,
        };
        let first = boxes.iter().filter_map(|(i, c, h, u)| {
            let h = sized(*h, *u)?;
            let q = Vec2::new((*c - m.at).dot(m.out.perp()), (*c - m.at).dot(m.out));
            let gap = q.y - h.y;
            let fits = q.x.abs() < h.x && (0.3 * m.w..2.0).contains(&h.x) && (0.125..0.8).contains(&h.y) && (-0.06..0.45).contains(&gap);
            fits.then_some((gap, *i, *c, h))
        });
        let Some((_, i, mut at, h)) = first.min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
        found.insert(i, "Entrance step");
        for _ in 0..PATH {
            if !work.take(boxes.len() as u64) {
                break;
            }
            let next = boxes.iter().filter_map(|(i, c, g, u)| {
                let g = sized(*g, *u)?;
                let v = *c - at;
                let (x, y) = (v.dot(m.out.perp()), v.dot(m.out));
                let on = g.dist(h) < 0.02 && x.abs() < 0.6 * h.x && y > 1.9 * h.y && y < 2.0 * h.y + 0.8;
                on.then_some((y, *i, *c))
            });
            let Some((_, i, c)) = next.min_by(|a, b| a.0.total_cmp(&b.0)) else { break };
            found.entry(i).or_insert("Path");
            at = c;
        }
    }
    for (i, name) in found {
        if let Some(r) = regions.get_mut(i) {
            r.step = Some(name);
        }
    }
}

/// Whether an outline can be what it is called, for a pool: a small box on its layer is a pump, a
/// filter or a tank.
fn swims(kind: RoomKind, outline: &[Vec2]) -> bool {
    kind != RoomKind::Pool || poly::area(outline) > 2.5
}

/// What the outdoor part of a plan becomes.
pub(super) struct Outside {
    pub made: Vec<Made>,
    pub items: Vec<Item>,
    /// Paving that was added under carports and between drive lines.
    pub paved: Vec<Vec<Vec2>>,
}

/// An opening to the outside: its middle on the outer face, the way out and its width.
pub(super) struct Mouth {
    pub at: Vec2,
    pub out: Vec2,
    pub w: f64,
}

/// Drives: the ground between two lines that lead away from a carport or a garage.
fn drives(s: &Sheet, mouths: &[Mouth]) -> Vec<(Vec<Vec2>, [u32; 2])> {
    let lines: Vec<_> =
        s.lines.iter().filter(|l| matches!(s.role(l.tag), LayerRole::Site | LayerRole::Unknown) && l.a.dist(l.b) > 2.5).take(5_000).collect();
    let mut out = Vec::new();
    for m in mouths.iter().take(50) {
        // The nearest line on either side: how far to the side, from where to where, and which.
        let mut sides: [Option<(f64, f64, f64, u32)>; 2] = [None, None];
        for l in &lines {
            let (a, b) = (l.a - m.at, l.b - m.at);
            let (x, y0, y1) = (a.dot(m.out.perp()), a.dot(m.out).min(b.dot(m.out)), a.dot(m.out).max(b.dot(m.out)));
            let beside = x.abs() > 0.3 * m.w && x.abs() < 0.5 * m.w + 1.5 && (x - b.dot(m.out.perp())).abs() < 0.02;
            if !beside || y0.abs() > 1.2 || y1 < 2.5 {
                continue;
            }
            let side = &mut sides[usize::from(x > 0.0)];
            if side.is_none_or(|q| x.abs() < q.0.abs()) {
                *side = Some((x, y0, y1, l.tag.src));
            }
        }
        if let [Some(a), Some(b)] = sides
            && (a.2 - b.2).abs() < 2.0
        {
            let p = |x: f64, y: f64| m.at + m.out.perp() * x + m.out * y;
            // It begins where the paving of the carport or the threshold ends.
            out.push((vec![p(a.0, 0.0), p(b.0, 0.0), p(b.0, b.2), p(a.0, a.2)], [a.3, b.3]));
        }
    }
    out
}

/// Fences drawn as lines with small crosses or evenly spaced slanted strokes on them, and the
/// gates beside them.
fn crossed_fences(s: &Sheet) -> Vec<Item> {
    let ours = |t| matches!(s.role(t), LayerRole::Site | LayerRole::Fence | LayerRole::Pool | LayerRole::Unknown);
    let mut strokes: std::collections::BTreeMap<(i64, i64), Vec<(Vec2, Vec2)>> = Default::default();
    for l in s.lines.iter().filter(|l| (0.04..0.45).contains(&l.a.dist(l.b)) && ours(l.tag)).take(20_000) {
        let c = l.a.mid(l.b);
        strokes.entry(((c.x * 50.0).round() as i64, (c.y * 50.0).round() as i64)).or_default().push((c, (l.b - l.a).normalized()));
    }
    // Where they are, and whether two of them make a cross.
    let marks: Vec<(Vec2, Vec2, bool)> =
        strokes.into_values().filter_map(|v| v.first().map(|f| (f.0, f.1, v.iter().any(|x| x.1.dot(f.1).abs() < 0.5)))).take(5_000).collect();
    let marked: Vec<(&super::flatten::LineP, bool)> = s
        .lines
        .iter()
        .filter(|l| l.a.dist(l.b) >= 0.45 && ours(l.tag) && s.role(l.tag) != LayerRole::Fence)
        .take(2_000)
        .filter_map(|l| {
            let (len, d) = (l.a.dist(l.b), (l.b - l.a).normalized());
            // Each stroke at about half a right angle to the line.
            let mut on: Vec<(f64, bool)> = marks
                .iter()
                .map(|(c, u, cross)| ((*c - l.a).dot(d), d.cross(*c - l.a), u.dot(d).abs(), *cross))
                .filter(|(x, y, slant, _)| y.abs() < 0.03 && *x > 0.05 && *x < len - 0.05 && (0.35..0.94).contains(slant))
                .map(|(x, _, _, cross)| (x, cross))
                .collect();
            on.sort_by(|a, b| a.0.total_cmp(&b.0));
            let steps: Vec<f64> = on.windows(2).filter_map(|w| Some(w.last()?.0 - w.first()?.0)).collect();
            let usual = steps.iter().sum::<f64>() / steps.len().max(1) as f64;
            // (Single strokes of uneven spacing are the ends of dimensions.)
            let even = steps.len() >= 2 && steps.iter().all(|x| (x - usual).abs() < 0.1 * usual) && s.role(l.tag) != LayerRole::Unknown;
            (!on.is_empty()).then_some((l, even || on.iter().any(|x| x.1)))
        })
        .collect();
    let sure: Vec<&super::flatten::LineP> = marked.iter().filter(|m| m.1).map(|m| m.0).collect();
    let mut out: Vec<Item> = Vec::new();
    let mut ends: Vec<(Vec2, Vec2)> = Vec::new();
    for (l, known) in marked {
        let (len, d) = (l.a.dist(l.b), (l.b - l.a).normalized());
        // A short piece beyond a gate has too few strokes to tell.
        let goes_on = |k: &&super::flatten::LineP| {
            let gap = [l.a, l.b].iter().flat_map(|p| [p.dist(k.a), p.dist(k.b)]).fold(f64::INFINITY, f64::min);
            gap < 2.5 && [k.a, k.b].iter().all(|p| d.cross(*p - l.a).abs() < 0.03)
        };
        if !known && !sure.iter().any(goes_on) {
            continue;
        }
        let mut i = plain("fence", l.a.mid(l.b), d.perp(), l.tag.src);
        // "FENCE 1.20 m", "FENCE 4'-0\"" beside it.
        let near = |t: &&super::flatten::TextP| {
            let x = (t.p - l.a).dot(d);
            d.cross(t.p - l.a).abs() < 1.5 && x > -1.0 && x < len + 1.0
        };
        let high = s.texts.iter().filter(near).find_map(|t| t.value.split_whitespace().filter_map(words::length).find(|h| (0.6..=3.0).contains(h)));
        i.w = len;
        i.h = high.unwrap_or(0.0);
        ends.extend([(l.a, -d), (l.b, d)]);
        out.push(i);
    }
    // A gate: the leaf turns about an end of the fence and closes the gap in it.
    for a in s.arcs.iter().filter(|a| ours(a.tag) && (0.6..=2.0).contains(&a.r)).take(500) {
        let Some((from, d)) = ends.iter().find(|e| e.0.dist(a.c) < 0.08) else { continue };
        let closed = *from + *d * a.r;
        if [a.start, a.start + a.sweep].iter().any(|t| (a.c + Vec2::from_angle(*t) * a.r).dist(closed) < 0.1) {
            let mut i = plain("fence", from.mid(closed), d.perp(), a.tag.src);
            i.w = a.r - 0.02;
            i.name = "Gate".into();
            out.push(i);
        }
    }
    // One note serves all the pieces.
    let high = out.iter().map(|i| i.h).fold(0.0, f64::max);
    for i in out.iter_mut().filter(|i| i.h <= 0.0) {
        i.h = if high > 0.0 { high } else { 1.2 };
    }
    out
}

pub(super) fn outside(
    s: &Sheet,
    rooms: &Rooms,
    regions: &[Region],
    others: &[(&'static str, Symbol)],
    garages: Vec<Mouth>,
    o: &PlanOptions,
    inside: &dyn Fn(Vec2) -> bool,
) -> Outside {
    let mut paved = Vec::new();
    let mut mouths = garages;
    let mut made = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    let floor = |k: RoomKind| o.materials.floors.get(&k).cloned().unwrap_or_default();
    let role_of = |src: u32| s.loops.iter().find(|l| l.tag.src == src).map(|l| s.role(l.tag));
    let terraces: Vec<&Region> = regions.iter().filter(|r| r.kind == RoomKind::Terrace && !r.overhead).collect();
    for r in regions {
        let rect = poly::as_rect(&r.poly, 0.03);
        let name = |or: &str| if r.name.is_empty() { or.to_string() } else { r.name.clone() };
        if r.overhead {
            let Some((c, h, u)) = rect else { continue };
            let (front, w, d) = if h.y >= h.x { (u.perp(), h.x * 2.0, h.y * 2.0) } else { (u, h.y * 2.0, h.x * 2.0) };
            let shades = terraces.iter().any(|t| point_in_polygon(&t.poly, c));
            if r.kind == RoomKind::Carport || shades {
                let mut i = plain(if r.kind == RoomKind::Carport { "carport" } else { "pergola" }, c - front * (d / 2.0), front, r.src);
                // A pergola is wider than deep, a carport deeper than wide.
                if i.id == "pergola" {
                    i.front = -front.perp();
                    i.at = c - i.front * (w / 2.0);
                    (i.w, i.d) = (d, w);
                } else {
                    (i.w, i.d) = (w, d);
                    mouths.extend([1.0, -1.0].map(|k| Mouth { at: c + front * (k * d / 2.0), out: front * k, w }));
                    // Cars stand on something.
                    let floor = |q: &&Region| !q.overhead && matches!(q.kind, RoomKind::Driveway | RoomKind::Carport) && point_in_polygon(&q.poly, c);
                    if !regions.iter().any(|q| floor(&q)) {
                        paved.push((r.poly.clone(), vec![r.src], "Carport paving"));
                    }
                }
                i.z = if shades { TERRACE } else { PAVING };
                items.push(i);
            } else if rooms.outlines.iter().any(|q| poly::closest(q, c).is_some_and(|p| p.dist(c) < h.x.max(h.y) + 0.3))
                && h.x * h.y * 4.0 > 0.8
                && w > 0.5
            {
                made.extend(
                    emit::plate("Canopy", Category3d::Roof, &r.poly, &[], 2.7, 0.12, "canopies")
                        .map(|m| m.of(&o.materials.slab).from(&[r.src]).doubt(0.7, "an outline drawn above the cut plane beside the wall")),
                );
            }
            continue;
        }
        match r.kind {
            RoomKind::Pool => {
                if let Some((c, h, u)) = rect {
                    let (front, w, d) = if h.x >= h.y { (u.perp(), h.x * 2.0, h.y * 2.0) } else { (u, h.y * 2.0, h.x * 2.0) };
                    let mut i = plain("pool", c - front * (d / 2.0), front, r.src);
                    (i.w, i.d, i.z) = (w, d, PAVING);
                    items.push(i);
                } else {
                    made.extend(
                        emit::plate("Pool", Category3d::Site, &r.poly, &[], PAVING - 0.05, 1.4, "outdoor surfaces")
                            .map(|m| m.of("water").from(&[r.src])),
                    );
                }
            }
            RoomKind::Terrace => {
                made.extend(
                    emit::plate(&name("Terrace"), Category3d::Site, &r.poly, &[], TERRACE, TERRACE - GROUND + ROOTED, "outdoor surfaces")
                        .map(|m| m.of(&floor(r.kind)).from(&[r.src])),
                );
            }
            RoomKind::Driveway | RoomKind::Carport => {
                made.extend(
                    emit::plate(&name("Driveway"), Category3d::Site, &r.poly, &[], PAVING, 0.1, "outdoor surfaces")
                        .map(|m| m.of(&floor(r.kind)).from(&[r.src])),
                );
            }
            RoomKind::Garden => {}
            _ if r.step.is_some() => made.extend(
                emit::plate(r.step.unwrap_or_default(), Category3d::Site, &r.poly, &[], PAVING, PAVING - GROUND + ROOTED, "outdoor surfaces").map(
                    |m| {
                        let m = m.of(&floor(RoomKind::Driveway)).from(&[r.src]);
                        m.doubt(0.75, "an outline before an outside door was taken for a step")
                    },
                ),
            ),
            _ if role_of(r.src) == Some(LayerRole::Site) => {
                let Some((_, h, u)) = rect else { continue };
                let (long, thin) = (h.x.max(h.y) * 2.0, h.x.min(h.y) * 2.0);
                let c = Bounds2::from_points(r.poly.iter().copied()).center();
                if thin <= 0.45 && long > 2.0 {
                    let d = if h.x >= h.y { u } else { u.perp() };
                    let path = vec![bidcad_geom::PolyVertex::new(Vec2::ZERO), bidcad_geom::PolyVertex::new(d * long)];
                    let shape = Shape3d::Wall { path, closed: false, thickness: thin, height: 1.8, side: Default::default(), openings: Vec::new() };
                    made.push(
                        Made::new("Garden wall", Category3d::Site, shape, (c - d * (long / 2.0)).to3(GROUND), "garden walls")
                            .of(&o.materials.wall)
                            .from(&[r.src]),
                    );
                } else if long * thin < 400.0 {
                    // Paving: around a pool it leaves the pool open.
                    let holes: Vec<Vec<Vec2>> = regions
                        .iter()
                        .filter(|q| q.src != r.src && !q.overhead && q.poly.iter().all(|p| point_in_polygon(&r.poly, *p)))
                        .map(|q| q.poly.clone())
                        .collect();
                    made.extend(
                        emit::plate("Paving", Category3d::Site, &r.poly, &holes, PAVING, 0.1, "outdoor surfaces")
                            .map(|m| m.of(&floor(RoomKind::Driveway)).from(&[r.src])),
                    );
                }
            }
            _ => {}
        }
    }
    for (outline, from) in drives(s, &mouths) {
        let c = Bounds2::from_points(outline.iter().copied()).center();
        if inside(c) && !rooms.indoors(c) && !regions.iter().any(|q| !q.overhead && q.kind == RoomKind::Driveway && point_in_polygon(&q.poly, c)) {
            paved.push((outline, from.to_vec(), "Driveway"));
        }
    }
    for (outline, from, name) in &paved {
        made.extend(
            emit::plate(name, Category3d::Site, outline, &[], PAVING, PAVING - GROUND + ROOTED, "outdoor surfaces")
                .map(|m| m.of(&floor(RoomKind::Driveway)).from(from).doubt(0.7, "the ground for cars is not drawn as an area")),
        );
    }
    items.extend(crossed_fences(s).into_iter().filter(|i| inside(i.at)));
    plants(s, rooms, inside, &mut items);
    for l in s.lines.iter().filter(|l| s.role(l.tag) == LayerRole::Fence && l.a.dist(l.b) > 0.4 && inside(l.a.mid(l.b))) {
        let d = (l.b - l.a).normalized();
        let mut i = plain("fence", l.a.mid(l.b), d.perp(), l.tag.src);
        i.w = l.a.dist(l.b);
        items.push(i);
    }
    for (id, y) in others {
        let size = y.size();
        let id = match *id {
            "pergola" | "carport" | "pool" | "fence" => components_id(id),
            _ => continue,
        };
        let (front, w, d) = if (size.x >= size.y) == (id != "carport") { (Vec2::Y, size.x, size.y) } else { (Vec2::X, size.y, size.x) };
        let f = y.place.apply_vec(front).normalized();
        let mut i = plain(id, y.center() - f * (d / 2.0), f, y.tag.src);
        (i.w, i.d) = (w, d);
        i.name = y.name.clone();
        items.push(i);
    }
    Outside { made, items, paved: paved.into_iter().map(|p| p.0).collect() }
}

fn components_id(id: &str) -> &'static str {
    crate::components::find(id).map_or("fence", |c| c.id)
}

/// Height of the ground, a terrace or paving under a place outside.
pub(super) fn ground(regions: &[Region], paved: &[Vec<Vec2>], p: Vec2) -> f64 {
    let under = if paved.iter().any(|q| point_in_polygon(q, p)) { PAVING } else { GROUND };
    regions
        .iter()
        .filter(|r| !r.overhead && point_in_polygon(&r.poly, p))
        .map(|r| match r.kind {
            RoomKind::Terrace => TERRACE,
            RoomKind::Pool | RoomKind::Driveway | RoomKind::Carport => PAVING,
            _ if (r.site || r.step.is_some()) && r.kind != RoomKind::Garden => PAVING,
            // (Nothing is made of it: an outline of a bench is no paving under it.)
            _ => GROUND,
        })
        .fold(under, f64::max)
}

/// Trees and shrubs drawn as circles or clouds on a planting layer.
fn plants(s: &Sheet, rooms: &Rooms, inside: &dyn Fn(Vec2) -> bool, items: &mut Vec<Item>) {
    let mut list: Vec<(f64, Vec2, u32)> = s.circles.iter().filter(|c| s.role(c.2) == LayerRole::Plant).map(|(c, r, t)| (*r, *c, t.src)).collect();
    for l in s.loops.iter().filter(|l| s.role(l.tag) == LayerRole::Plant && !l.fill) {
        let p = l.points();
        let b = Bounds2::from_points(p.iter().copied());
        let (long, thin) = (b.width().max(b.height()), b.width().min(b.height()));
        if !(0.25..=20.0).contains(&long) {
            continue;
        }
        if long < 1.35 * thin {
            list.push(((long + thin) / 4.0, b.center(), l.tag.src));
        } else if let Some((c, h, u)) = poly::as_rect(&p, 0.05).filter(|_| (0.25..=1.6).contains(&thin) && inside(b.center())) {
            let (f, w, d) = if h.x >= h.y { (u.perp(), h.x * 2.0, h.y * 2.0) } else { (u, h.y * 2.0, h.x * 2.0) };
            let mut i = plain("hedge", c - f * (d / 2.0), f, l.tag.src);
            (i.w, i.d) = (w, d);
            items.push(i);
        }
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.x.total_cmp(&b.1.x)).then(a.1.y.total_cmp(&b.1.y)));
    let mut done: Vec<(f64, Vec2)> = Vec::new();
    for (r, c, src) in list.into_iter().take(5_000) {
        // A trunk, or the second line of the same crown.
        if !(0.12..=10.0).contains(&r) || !inside(c) || done.iter().any(|(q, p)| p.dist(c) < 0.6 * q) {
            continue;
        }
        done.push((r, c));
        let id = if rooms.at(c).is_some() {
            "plant.indoor"
        } else if r >= 0.8 {
            "tree"
        } else {
            "shrub"
        };
        let mut i = plain(id, c - Vec2::Y * r, Vec2::Y, src);
        (i.w, i.d) = (2.0 * r, 2.0 * r);
        if id == "tree" {
            i.h = (1.2 + 2.4 * r).clamp(3.0, 12.0);
        }
        if id != "plant.indoor" {
            i.extra.push(("seed", ((c.x * 7.0 + c.y * 13.0).round().abs() % 97.0) + 1.0));
        }
        items.push(i);
    }
}

/// Columns as solids from the floor to the ceiling, `high` at their place.
pub(super) fn columns(
    s: &Sheet,
    others: &[(&'static str, Symbol)],
    walls: &[Wall],
    high: &dyn Fn(Vec2) -> f64,
    material: &str,
    inside: &dyn Fn(Vec2) -> bool,
) -> Vec<Made> {
    let mut out: Vec<Made> = Vec::new();
    let mut done: Vec<Vec2> = Vec::new();
    let mut add = |c: Vec2, m: Made| {
        // An outline and its hatch are one column.
        if inside(c) && done.len() < 5_000 && !done.iter().any(|d| d.dist(c) < 0.05) {
            done.push(c);
            out.push(m.of(material));
        }
    };
    let round = |c: Vec2, r: f64, src: u32| {
        Made::new("Column", Category3d::Structure, Shape3d::Cylinder { radius: r, top_radius: r, height: high(c) }, c.to3(0.0), "columns")
            .from(&[src])
    };
    // One that was found by its shape and is buried in a wall is not seen; one that is flush with
    // the wall it stands in is a trace thinner, or both faces would show through each other.
    let buried = |c: Vec2, h: Vec2, u: Vec2| {
        let mut flush = false;
        for w in walls.iter().filter(|w| w.c.side(c).abs() < w.t / 2.0) {
            let at = w.c.param(c);
            let d = w.c.tangent(at);
            let (along, across) = if d.dot(u).abs() > 0.7 { (h.x, h.y) } else { (h.y, h.x) };
            let (off, within) = (w.c.side(c).abs() + across - w.t / 2.0, at - along > w.lo - 0.01 && at + along < w.hi + 0.01);
            if within && off < 0.005 && !w.opens.iter().any(|x| x.s0 < at + along && x.s1 > at - along) {
                return None;
            }
            flush |= off.abs() < 0.005;
        }
        Some(if flush { 0.002 } else { 0.0 })
    };
    let square = |p: &[Vec2], src: u32, found: bool| -> Option<Made> {
        let (c, h, u) = poly::as_rect(p, 0.01)?;
        let less = if found { buried(c, h, u).unwrap_or_default() } else { 0.0 };
        let h = h - Vec2::new(less, less);
        let corner = c - u * h.x - u.perp() * h.y;
        let m =
            Made::new("Column", Category3d::Structure, Shape3d::Box { size: Vec3::new(h.x * 2.0, h.y * 2.0, high(c)) }, corner.to3(0.0), "columns");
        Some(m.facing(u.perp()).from(&[src]))
    };
    let fits = |v: f64| (0.06..=1.5).contains(&v);
    let mut shape = |p: &[Vec2], src: u32, found: bool| {
        let b = Bounds2::from_points(p.iter().copied());
        if !fits(b.width()) || !fits(b.height()) {
            return;
        }
        if found && poly::as_rect(p, 0.01).is_some_and(|(c, h, u)| buried(c, h, u).is_none()) {
            return;
        }
        let made = square(p, src, found).or_else(|| {
            let (profile, at) = emit::profile(p, &[])?;
            Some(
                Made::new(
                    "Column",
                    Category3d::Structure,
                    Shape3d::Extrude { profile, height: high(b.center()), taper: 0.0 },
                    at.to3(0.0),
                    "columns",
                )
                .from(&[src]),
            )
        });
        if let Some(m) = made {
            add(b.center(), m);
        }
    };
    for l in s.loops.iter().filter(|l| s.role(l.tag) == LayerRole::Column) {
        shape(&l.points(), l.tag.src, s.layer_name(l.tag) == super::columns::LAYER);
    }
    let mut rounds: Vec<(Vec2, f64, u32)> = s.circles.iter().filter(|c| s.role(c.2) == LayerRole::Column).map(|(c, r, t)| (*c, *r, t.src)).collect();
    for (_, y) in others.iter().filter(|(id, _)| *id == "@column") {
        let ring =
            y.marks.iter().filter_map(|m| if let Mark::Loop(p) = m { Some(p) } else { None }).max_by(|a, b| poly::area(a).total_cmp(&poly::area(b)));
        let circle = y.marks.iter().filter_map(|m| if let Mark::Circle(c, r) = m { Some((*c, *r)) } else { None }).max_by(|a, b| a.1.total_cmp(&b.1));
        match (ring, circle) {
            (Some(p), _) => shape(&p.iter().map(|q| y.place.apply(*q)).collect::<Vec<_>>(), y.tag.src, false),
            (None, Some((c, r))) => rounds.push((y.place.apply(c), r, y.tag.src)),
            _ => {}
        }
    }
    for (c, r, src) in rounds {
        if fits(2.0 * r) {
            add(c, round(c, r, src));
        }
    }
    out
}

/// Railings along the lines of their layer.
pub(super) fn railings(s: &Sheet, inside: &dyn Fn(Vec2) -> bool) -> Vec<Made> {
    let mut kept: Vec<(Vec2, Vec2)> = Vec::new();
    let mut out = Vec::new();
    let mut lines: Vec<_> = s.lines.iter().filter(|l| s.role(l.tag) == LayerRole::Railing && l.a.dist(l.b) > 0.3 && inside(l.a.mid(l.b))).collect();
    lines.sort_by(|a, b| b.a.dist(b.b).total_cmp(&a.a.dist(a.b)));
    for l in lines.into_iter().take(3_000) {
        // The second line of a handrail.
        if kept.iter().any(|(a, b)| poly::seg_dist(l.a, *a, *b) < 0.12 && poly::seg_dist(l.b, *a, *b) < 0.12) {
            continue;
        }
        kept.push((l.a, l.b));
        let path = vec![Vec3::ZERO, (l.b - l.a).to3(0.0)];
        out.push(
            Made::new("Railing", Category3d::Railing, Shape3d::Railing { path, height: 1.0, glass: false }, l.a.to3(0.0), "railings")
                .of("metal.black")
                .from(&[l.tag.src]),
        );
    }
    out
}

/// A straight run of steps: `a` the middle of the first line, climbing or descending to `b`.
#[derive(Clone, Debug)]
struct Flight {
    a: Vec2,
    b: Vec2,
    width: f64,
    lines: usize,
    src: Vec<u32>,
}

/// A stair of the plan.
#[derive(Clone, Debug)]
pub(super) struct Stair {
    pub made: Vec<Made>,
    /// What it takes out of the floor above.
    pub hole: Vec<Vec2>,
    pub at: Vec2,
    /// The plan only says that it goes down.
    pub down: bool,
    /// It joins two floor levels of one storey.
    pub within: bool,
    /// Where it starts and ends over the storey's floor.
    pub from: f64,
    pub top: f64,
}

/// From a point before the first step, one behind the last, the number of steps and whether it is
/// known which end is up: where the
/// stair starts over the storey's floor, how high it climbs, and whether it stays in the storey.
pub(super) type Climb<'a> = dyn Fn(Vec2, Vec2, usize, bool) -> (f64, f64, bool) + 'a;

/// Stairs from equal parallel lines a tread apart.
pub(super) fn stairs(s: &Sheet, others: &[(&'static str, Symbol)], how: &Climb, inside: &dyn Fn(Vec2) -> bool, work: &mut Work) -> Vec<Stair> {
    let mut segs: Vec<(Vec2, Vec2, u32)> =
        s.lines.iter().filter(|l| s.role(l.tag) == LayerRole::Stair && inside(l.a.mid(l.b))).map(|l| (l.a, l.b, l.tag.src)).collect();
    for (_, y) in others.iter().filter(|(id, _)| *id == "@stair") {
        segs.extend(segments(y).into_iter().map(|(a, b)| (a, b, y.tag.src)));
    }
    let told = !segs.is_empty();
    if !told {
        segs = s.lines.iter().filter(|l| s.role(l.tag) == LayerRole::Unknown && inside(l.a.mid(l.b))).map(|l| (l.a, l.b, l.tag.src)).collect();
    }
    let mut flights = flights(&segs, work);
    // Words and arrow heads that say which end is up.
    let mut signs: Vec<(Vec2, bool)> = Vec::new();
    let texts = s.texts.iter().map(|t| (t.p, t.value.as_str()));
    let own: Vec<(Vec2, String)> = others
        .iter()
        .flat_map(|(_, y)| y.marks.iter().filter_map(|m| if let Mark::Text(p, t) = m { Some((y.place.apply(*p), t.clone())) } else { None }))
        .collect();
    for (p, t) in texts.chain(own.iter().map(|(p, t)| (*p, t.as_str()))) {
        let w = words::words(t);
        let any = |k: &[&str]| w.iter().any(|x| k.contains(&x.as_str()));
        if any(&["up", "sube", "arriba", "monte", "auf", "sobe", "sale"]) {
            signs.push((p, true));
        } else if any(&["dn", "down", "baja", "abajo", "descend", "ab", "desce", "scende"]) {
            signs.push((p, false));
        }
    }
    let heads: Vec<Vec2> = arrow_heads(&segs);
    if !told {
        // Lines on a layer that says nothing are steps when a word or an arrow says which way is up.
        flights.retain(|f| {
            let by = |p: &Vec2| poly::seg_dist(*p, f.a, f.b) < f.width / 2.0 + 0.6;
            signs.iter().any(|(p, _)| by(p)) || heads.iter().any(by)
        });
    }
    let mut used = vec![false; flights.len()];
    let mut out = Vec::new();
    for i in 0..flights.len() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        let Some(f) = flights.get(i) else { continue };
        if let Some(u) = used.get_mut(i) {
            *u = true;
        }
        // A second flight close by continues it round a landing.
        let mate = flights.iter().enumerate().find(|(k, g)| {
            let near = [f.a, f.b].iter().flat_map(|p| [g.a, g.b].map(|q| p.dist(q))).fold(f64::INFINITY, f64::min);
            !used.get(*k).copied().unwrap_or(true) && (g.width - f.width).abs() < 0.3 && near < f.width + 0.6
        });
        let mut list = vec![f.clone()];
        if let Some((k, g)) = mate {
            if let Some(u) = used.get_mut(k) {
                *u = true;
            }
            list.push(g.clone());
        }
        out.extend(climb(list, &signs, &heads, how));
    }
    out
}

fn flights(segs: &[(Vec2, Vec2, u32)], work: &mut Work) -> Vec<Flight> {
    let mut list: Vec<(Vec2, Vec2, u32)> = segs.iter().copied().filter(|(a, b, _)| (0.55..=3.6).contains(&a.dist(*b))).take(20_000).collect();
    // The same direction for all.
    for l in &mut list {
        let d = l.1 - l.0;
        if d.x < -1e-6 || (d.x.abs() <= 1e-6 && d.y < 0.0) {
            std::mem::swap(&mut l.0, &mut l.1);
        }
    }
    let key = |d: Vec2| (d.angle() / 0.02).round() as i64;
    list.sort_by(|a, b| {
        let (da, db) = (a.1 - a.0, b.1 - b.0);
        let n = |d: Vec2, p: Vec2| d.normalized().perp().dot(p);
        key(da).cmp(&key(db)).then(n(da, a.0).total_cmp(&n(db, b.0))).then(a.0.x.total_cmp(&b.0.x))
    });
    let mut used = vec![false; list.len()];
    let mut out: Vec<Flight> = Vec::new();
    for i in 0..list.len() {
        let mut best: Vec<usize> = Vec::new();
        let Some(first) = list.get(i).filter(|_| !used.get(i).copied().unwrap_or(true)) else { continue };
        let d = (first.1 - first.0).normalized();
        let len = first.0.dist(first.1);
        // The spacing is set by the next line; try each in turn.
        for j in i + 1..list.len() {
            let Some(l) = list.get(j) else { break };
            let v = l.0 - first.0;
            let step = d.perp().dot(v);
            if key(l.1 - l.0) != key(first.1 - first.0) || step > 0.37 || !work.take(1) {
                break;
            }
            let same = |a: &(Vec2, Vec2, u32), off: f64| {
                let v = a.0 - first.0;
                (d.perp().dot(v) - off).abs() < 0.012 && d.dot(v).abs() < 0.05 && (a.0.dist(a.1) - len).abs() < 0.05
            };
            if step < 0.2 || !same(l, step) {
                continue;
            }
            let mut chain = vec![i, j];
            let mut at = j + 1;
            while let Some(m) = list.get(at).filter(|_| chain.len() < 60) {
                if !work.take(1) {
                    break;
                }
                let next = step * chain.len() as f64;
                let off = d.perp().dot(m.0 - first.0);
                if off > next + 0.02 || key(m.1 - m.0) != key(first.1 - first.0) {
                    break;
                }
                if same(m, next) && !used.get(at).copied().unwrap_or(true) {
                    chain.push(at);
                }
                at += 1;
            }
            if chain.len() > best.len() {
                best = chain;
            }
        }
        if best.len() < 4 {
            continue;
        }
        for k in &best {
            if let Some(u) = used.get_mut(*k) {
                *u = true;
            }
        }
        let (Some(p), Some(q)) = (best.first().and_then(|k| list.get(*k)), best.last().and_then(|k| list.get(*k))) else { continue };
        out.push(Flight {
            a: p.0.mid(p.1),
            b: q.0.mid(q.1),
            width: len,
            lines: best.len(),
            src: best.iter().filter_map(|k| list.get(*k)).map(|l| l.2).collect(),
        });
    }
    out
}

/// Points where two short lines meet at a sharp angle.
fn arrow_heads(segs: &[(Vec2, Vec2, u32)]) -> Vec<Vec2> {
    let short: Vec<(Vec2, Vec2)> = segs.iter().filter(|(a, b, _)| (0.05..=0.35).contains(&a.dist(*b))).map(|(a, b, _)| (*a, *b)).take(400).collect();
    let mut out = Vec::new();
    for (i, (a, b)) in short.iter().enumerate() {
        for (c, d) in short.iter().skip(i + 1) {
            for (p, q, r, s) in [(a, b, c, d), (a, b, d, c), (b, a, c, d), (b, a, d, c)] {
                if p.dist(*r) < 0.01 && (*q - *p).normalized().dot((*s - *r).normalized()) > 0.35 {
                    out.push(*p);
                }
            }
        }
    }
    out
}

/// Turn the flights of one stair into solids, from the bottom up.
fn climb(mut list: Vec<Flight>, signs: &[(Vec2, bool)], heads: &[Vec2], how: &Climb) -> Option<Stair> {
    let far = |p: Vec2, f: &Flight| p.dist(f.a.mid(f.b)) > f.a.dist(f.b) / 2.0 + f.width;
    let ends: Vec<Vec2> = list.iter().flat_map(|f| [f.a, f.b]).collect();
    // The end that is the bottom, with how it is known. Where one starts to descend says the top.
    let mut bottom: Option<Vec2> = None;
    let mut top: Option<Vec2> = None;
    let mut doubt = "";
    let nearest = |p: Vec2| ends.iter().copied().min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)));
    let mut down = false;
    if let Some((p, up)) = signs.iter().filter(|(p, _)| list.iter().any(|f| !far(*p, f))).min_by_key(|(_, up)| !*up) {
        // "UP" stands where one starts to climb, "DN" where one starts to descend.
        down = !*up;
        if *up {
            bottom = nearest(*p);
        } else {
            top = nearest(*p);
            bottom = top.and_then(|t| ends.iter().copied().max_by(|a, b| a.dist(t).total_cmp(&b.dist(t))));
        }
    }
    if bottom.is_none()
        && let Some(h) = heads.iter().find(|h| list.iter().any(|f| !far(**h, f)))
    {
        bottom = nearest(*h).and_then(|t| ends.iter().copied().max_by(|a, b| a.dist(t).total_cmp(&b.dist(t))));
    }
    if list.len() == 2 {
        // The two ends at the landing are close; the bottom and the top are the others.
        let (f, g) = (list.first()?.clone(), list.get(1)?.clone());
        let pairs = [(f.b, f.a, g.a, g.b), (f.b, f.a, g.b, g.a), (f.a, f.b, g.a, g.b), (f.a, f.b, g.b, g.a)];
        let known = top.or(bottom);
        let apart = |x: &(Vec2, Vec2, Vec2, Vec2)| {
            let landing = known.is_some_and(|p| p.dist(x.0).min(p.dist(x.2)) < p.dist(x.1).min(p.dist(x.3)));
            x.0.dist(x.2) + if landing { f.width } else { 0.0 }
        };
        let (fl, fo, gl, go) = pairs.into_iter().min_by(|a, b| apart(a).total_cmp(&apart(b)))?;
        let g_first = match top {
            Some(t) => t.dist(fo) < t.dist(go),
            None => bottom.is_some_and(|p| p.dist(go) < p.dist(fo)),
        };
        if bottom.is_none() {
            doubt = "nothing on the plan says which end is the bottom";
        }
        let (f, g) = (Flight { a: fo, b: fl, ..f }, Flight { a: gl, b: go, ..g });
        list = if g_first { vec![Flight { a: g.b, b: g.a, ..g }, Flight { a: f.b, b: f.a, ..f }] } else { vec![f, g] };
    } else if let Some(f) = list.first_mut() {
        match bottom {
            Some(p) if p.dist(f.b) < p.dist(f.a) => std::mem::swap(&mut f.a, &mut f.b),
            Some(_) => {}
            None => doubt = "nothing on the plan says which end is the bottom",
        }
    }
    let risers: usize = list.iter().map(|f| f.lines).sum();
    let beyond = |a: Vec2, b: Vec2| b + (b - a).normalized() * 0.4;
    let ends = |l: &[Flight]| Some((l.first().map(|f| beyond(f.b, f.a))?, l.last().map(|f| beyond(f.a, f.b))?));
    let (foot, head) = ends(&list)?;
    let (mut from, mut rise, within) = how(foot, head, risers, doubt.is_empty());
    if rise < 0.0 {
        // Between two floors of one storey it is known which end is up.
        list = list.into_iter().rev().map(|f| Flight { a: f.b, b: f.a, ..f }).collect();
        (from, rise) = (from + rise, -rise);
        doubt = "";
    }
    let mut made = Vec::new();
    let mut z = from;
    let mut hole = Bounds2::EMPTY;
    let mut around: Vec<Vec2> = Vec::new();
    for (k, f) in list.iter().enumerate() {
        let u = (f.b - f.a).normalized();
        let x = -u.perp();
        let h = rise * f.lines as f64 / risers.max(1) as f64;
        // The last riser of a flight is the edge of the landing or of the floor above.
        let run = f.a.dist(f.b);
        let steps = u32::try_from(f.lines).unwrap_or(4).clamp(2, 60);
        let shape = Shape3d::Stair { kind: StairKind::Straight, width: f.width, height: h, run, steps, railing: true };
        let corner = f.a - x * (f.width / 2.0);
        let mut m = Made::new("Stair", Category3d::Stair, shape, corner.to3(z), "stairs").of("wood.oak").facing(u).from(&f.src);
        if !doubt.is_empty() {
            m = m.doubt(0.5, doubt);
        }
        made.push(m);
        for p in [f.a, f.b] {
            around.push(p + x * (f.width / 2.0));
            around.push(p - x * (f.width / 2.0));
        }
        z += h;
        if k == 0
            && let Some(g) = list.get(1)
        {
            // The landing: the box of the two flight ends, a width deep.
            let gu = (g.b - g.a).normalized();
            let gx = -gu.perp();
            let mut c = vec![f.b + x * (f.width / 2.0), f.b - x * (f.width / 2.0), g.a + gx * (g.width / 2.0), g.a - gx * (g.width / 2.0)];
            if u.dot(gu) < -0.7 {
                c.extend([f.b + u * f.width + x * (f.width / 2.0), f.b + u * f.width - x * (f.width / 2.0)]);
            }
            // In the stair's own directions.
            let to = |p: Vec2| Vec2::new((p - f.b).dot(x), (p - f.b).dot(u));
            let b = Bounds2::from_points(c.into_iter().map(to));
            let ring: Vec<Vec2> = b.corners().iter().map(|p| f.b + x * p.x + u * p.y).collect();
            around.extend(ring.iter().copied());
            if b.width() > 0.3 && b.height() > 0.3 {
                made.extend(emit::plate("Landing", Category3d::Stair, &ring, &[], z, 0.15, "stairs").map(|m| m.of("wood.oak").from(&f.src)));
            }
        }
    }
    let u = list.first().map(|f| (f.b - f.a).normalized())?;
    let o = *around.first()?;
    let x = -u.perp();
    for p in &around {
        hole.add(Vec2::new((*p - o).dot(x), (*p - o).dot(u)));
    }
    let ring = hole.corners().iter().map(|p| o + x * p.x + u * p.y).collect();
    Some(Stair { made, hole: ring, at: list.first()?.a.mid(list.first()?.b), down, within, from, top: from + rise })
}

/// Direction of north from a north arrow, counter-clockwise from +X.
pub(super) fn north(others: &[(&'static str, Symbol)]) -> Option<f64> {
    let (_, y) = others.iter().find(|(id, _)| *id == "@north")?;
    let c = y.bounds.center();
    let letter = y.marks.iter().find_map(|m| if let Mark::Text(p, t) = m { t.trim().eq_ignore_ascii_case("n").then_some(*p) } else { None });
    let d = letter.map(|p| p - c).filter(|v| v.len() > 0.15 * y.size().x.max(y.size().y)).map_or(Vec2::Y, |v| {
        // The letter stands on the arrow's axis: along one of the block's own directions.
        if v.x.abs() < 0.2 * v.y.abs() {
            Vec2::new(0.0, v.y.signum())
        } else if v.y.abs() < 0.2 * v.x.abs() {
            Vec2::new(v.x.signum(), 0.0)
        } else {
            v.normalized()
        }
    });
    let a = y.place.apply_vec(d).angle();
    Some(if (a - FRAC_PI_2).abs() < 1e-9 { FRAC_PI_2 } else { a })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn treads(n: usize, x: f64, w: f64, y0: f64) -> Vec<(Vec2, Vec2, u32)> {
        (0..n).map(|i| (Vec2::new(x, y0 + 0.28 * i as f64), Vec2::new(x + w, y0 + 0.28 * i as f64), i as u32)).collect()
    }

    #[test]
    fn a_flight_climbs_from_where_up_is_written() {
        let f = flights(&treads(12, 0.0, 1.0, 0.0), &mut Work::new());
        assert_eq!((f.len(), f[0].lines), (1, 12));
        let s = climb(f.clone(), &[(Vec2::new(0.5, 3.2), true)], &[], &|_, _, _, _| (0.0, 2.95, false)).unwrap();
        let emit::Place::Stand { at, front } = s.made[0].place else { panic!() };
        assert!(front.near(Vec2::new(0.0, -1.0), 1e-9) && at.xy().near(Vec2::new(1.0, 3.08), 1e-9), "{at:?}");
        assert!(s.made[0].info.is_empty());
        assert!(climb(f, &[], &[], &|_, _, _, _| (0.0, 2.95, false)).unwrap().made[0].info.contains_key("doubt"));
    }

    #[test]
    fn two_flights_and_their_landing() {
        let mut t = treads(8, 0.0, 1.0, 0.0);
        t.extend(treads(8, 1.1, 1.0, 0.0));
        let f = flights(&t, &mut Work::new());
        assert_eq!(f.len(), 2);
        let s = climb(f, &[(Vec2::new(0.5, -0.2), true)], &[], &|_, _, _, _| (0.0, 3.0, false)).unwrap();
        assert_eq!(s.made.len(), 3);
        assert!((poly::area(&s.hole) - 2.1 * (1.96 + 1.0)).abs() < 1e-6, "{:?}", s.hole);
    }
}
