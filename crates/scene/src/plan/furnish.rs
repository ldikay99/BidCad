//! Furniture, fixtures and equipment: from symbols to library components, each in its place and
//! facing the right way.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_geom::{Bounds2, Vec2, point_in_polygon};

use super::{
    LayerRole, RoomKind, Work,
    carrier::Carrier,
    flatten::{Mark, Sheet, Symbol},
    graph::Rooms,
    orient::{self, FRONTS, Facing, Scene},
    pieces, poly,
    symbols::{self, Ring, Shape},
    walls::Wall,
    words,
};
use crate::components;

/// Height of a kitchen worktop and of the underside of the wall cabinets.
pub(super) const WORKTOP: f64 = 0.9;
const WALL_CABINET: f64 = 1.45;

/// A component to place.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub id: &'static str,
    /// Middle of the back edge.
    pub at: Vec2,
    pub front: Vec2,
    /// 0: the component's own size.
    pub w: f64,
    pub d: f64,
    pub h: f64,
    /// Above the floor.
    pub z: f64,
    pub extra: Vec<(&'static str, f64)>,
    pub name: String,
    pub src: Vec<u32>,
    pub sure: f64,
    pub doubt: String,
    /// Made because it belongs there, although the plan does not draw it.
    pub added: bool,
}

impl Item {
    fn size(&self) -> (f64, f64) {
        let c = components::find(self.id);
        let or = |v: f64, k: &str| if v > 0.0 { v } else { c.and_then(|c| c.default(k)).unwrap_or(0.5) };
        (or(self.w, "w"), or(self.d, "d"))
    }
    pub fn center(&self) -> Vec2 {
        self.at + self.front * (self.size().1 / 2.0)
    }
    pub fn outline(&self) -> [Vec2; 4] {
        let (w, d) = self.size();
        let x = -self.front.perp() * (w / 2.0);
        let f = self.front * d;
        [self.at - x, self.at + x, self.at + x + f, self.at - x + f]
    }
    pub fn covers(&self, p: Vec2) -> bool {
        point_in_polygon(&self.outline(), p)
    }
    /// Height of its top.
    pub fn top_height(&self) -> f64 {
        self.z + if self.h > 0.0 { self.h } else { components::find(self.id).and_then(|c| c.default("h")).unwrap_or(0.0) }
    }
    fn is(&self, kind: &str) -> bool {
        self.id.split('.').next() == Some(kind)
    }
}

/// A lamp shown by a symbol.
#[derive(Clone, Debug)]
pub(super) struct LampMark {
    pub id: &'static str,
    pub at: Vec2,
    pub along: Vec2,
    pub size: f64,
    pub src: Vec<u32>,
}

/// Something of the plan nothing was made of.
#[derive(Clone, Debug)]
pub(super) struct Left {
    pub src: u32,
    pub what: String,
    pub reason: String,
    pub suggestion: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Furnished {
    pub items: Vec<Item>,
    pub lamps: Vec<LampMark>,
    pub left: Vec<Left>,
    /// How many pieces were told by their outline, and the outlines that stay lines with what each
    /// may be.
    pub by_outline: usize,
    /// How many closets and showers have sliding doors for want of room before them.
    pub sliding: usize,
    pub unnamed: Vec<(Symbol, Option<&'static str>)>,
    /// Symbols for the other parts of the recognition: stairs, columns, north arrows, canopies.
    pub others: Vec<(&'static str, Symbol)>,
    pub kinds: Vec<Option<RoomKind>>,
}

/// What furnishing looks at.
pub(super) struct Setting<'a> {
    pub sheet: &'a Sheet,
    pub rooms: &'a Rooms,
    pub walls: &'a [Wall],
    /// Symbols and pieces that are doors or windows already.
    pub used: &'a BTreeSet<usize>,
    pub taken: &'a BTreeSet<u32>,
    /// Whether a place belongs to this plan.
    pub inside: &'a dyn Fn(Vec2) -> bool,
    pub kinds: Vec<Option<RoomKind>>,
    /// What somebody said is a piece of furniture.
    pub told: &'a [(Symbol, &'static str)],
}

struct Known {
    symbol: Symbol,
    shape: Shape,
    id: Option<&'static str>,
    sure: f64,
    room: Option<usize>,
    /// Told by its outline and by what stands beside it, or by somebody.
    given: Option<&'static str>,
    /// Somebody said it.
    said: bool,
}

/// Recognise the furniture of a plan.
pub(super) fn furnish(set: &Setting, work: &mut Work) -> Furnished {
    let mut out = Furnished { kinds: set.kinds.clone(), ..Furnished::default() };
    let mut list: Vec<Known> = Vec::new();
    let room = |p: Vec2| set.rooms.at(p).and_then(|r| set.kinds.get(r).copied().flatten());
    let indoors = |p: Vec2| set.rooms.at(p).is_some() || set.rooms.open.iter().any(|o| point_in_polygon(&o.poly, p));
    let in_wall = |p: Vec2| {
        set.walls.iter().any(|w| {
            let s = w.c.param(p);
            w.c.side(p).abs() < w.t / 2.0 + 0.02 && s > w.lo.min(w.axis[0]) - 0.02 && s < w.hi.max(w.axis[1]) + 0.02
        })
    };
    let mut found = pieces::find(set.sheet, set.taken, set.inside, &room, &indoors, &in_wall, work);
    let loose = if symbols::told(set.sheet) {
        // The layers say what is furniture: what is left of it is looked at in groups.
        found.rest.clear();
        let mut taken = set.taken.clone();
        taken.extend(found.list.iter().flat_map(|(y, _)| &y.sources));
        symbols::loose(set.sheet, &taken, set.inside, work)
    } else {
        Vec::new()
    };
    let named = set.sheet.symbols.iter().enumerate().filter(|(i, y)| !set.used.contains(i) && (set.inside)(y.center())).map(|(_, y)| y.clone());
    out.by_outline = found.list.len();
    let told = set.told.iter().filter(|(y, _)| (set.inside)(y.center())).map(|(y, id)| (y.clone(), Some(*id), true));
    let found_pieces = found.list.into_iter().map(|(y, id)| (y, Some(id), false));
    for (symbol, given, said) in named.chain(loose).map(|y| (y, None, false)).chain(found_pieces).chain(told) {
        if !work.take(20 + symbol.marks.len() as u64) {
            break;
        }
        let shape = Shape::new(&symbol.marks);
        if shape.b.is_empty() {
            continue;
        }
        let room = set.rooms.at(symbol.center());
        list.push(Known { symbol, shape, id: None, sure: 1.0, room, given, said });
    }
    identify(set.sheet, set.rooms, &mut list, &out.kinds);
    if infer(&list, set.rooms, &mut out.kinds) {
        identify(set.sheet, set.rooms, &mut list, &out.kinds);
    }
    tables(&mut list);
    let targets = list.iter().filter(|k| matches!(k.id, Some("tv.unit" | "table.coffee" | "fireplace"))).map(|k| k.symbol.center()).collect();
    let stands = |k: &&Known| k.id.is_some_and(|id| !matches!(id, "rug" | "@column" | "@stair") && !id.starts_with("lamp."));
    let things = list.iter().filter(stands).map(|k| k.shape.b.corners().map(|p| k.symbol.place.apply(p))).take(5_000).collect();
    let scene = Scene { rooms: set.rooms, targets, things };
    for k in &list {
        let y = &k.symbol;
        let Some(id) = k.id else {
            unknown(set.sheet, k, &mut out.left);
            continue;
        };
        if id.starts_with('@') && !matches!(id, "@kitchen" | "@screen") || matches!(id, "pergola" | "carport" | "pool" | "fence") {
            out.others.push((id, y.clone()));
            continue;
        }
        if id.starts_with("lamp.") && !matches!(id, "lamp.floor" | "lamp.table") {
            let along = if y.size().x >= y.size().y { Vec2::X } else { Vec2::Y };
            out.lamps.push(LampMark {
                id,
                at: y.center(),
                along: y.place.apply_vec(along).normalized(),
                size: y.size().x.max(y.size().y),
                src: y.sources.clone(),
            });
            continue;
        }
        let kind = k.room.and_then(|r| out.kinds.get(r).copied().flatten());
        let mut made = make(id, k, &scene, set, kind);
        if k.sure < 1.0 {
            for m in &mut made {
                m.sure = m.sure.min(k.sure);
                if m.doubt.is_empty() {
                    m.doubt = "recognised by its shape and size, not by a name".into();
                }
            }
        }
        out.items.append(&mut made);
    }
    out.unnamed = found.rest;
    rugs(set, &mut out.items);
    sinks(&mut out.items);
    settle(&mut out.items);
    out.sliding = swing(&mut out.items, &scene, work);
    out
}

/// Doors that have no room before them to swing slide: those of closets and of showers. How many.
fn swing(items: &mut [Item], scene: &Scene, work: &mut Work) -> usize {
    let boxes: Vec<[Vec2; 4]> = items.iter().map(Item::outline).collect();
    let stands: Vec<bool> = items.iter().map(|i| i.id != "rug" && i.z < 2.0 && !i.id.starts_with("lamp.")).collect();
    let mut n = 0;
    for (k, i) in items.iter_mut().enumerate() {
        let (w, d) = i.size();
        // The part of the front that opens, from its left to its right end, and how wide a leaf is.
        let (from, to, leaf) = match i.id {
            "wardrobe" => (-w / 2.0, w / 2.0, w / (w / 0.55).round().max(1.0)),
            "shower" => (-0.16 * w, w / 2.0, 0.66 * w),
            _ => continue,
        };
        if i.extra.iter().any(|e| e.0 == "doors") || !work.take(boxes.len() as u64) {
            continue;
        }
        let (x, edge) = (-i.front.perp(), i.at + i.front * d);
        let way = [edge + x * from, edge + x * to, edge + x * to + i.front * leaf, edge + x * from + i.front * leaf];
        let wall = [0.1, 0.5, 0.9].iter().any(|t| {
            let p = edge + x * (from + (to - from) * t) + i.front * 0.02;
            scene.sight(p, i.front).is_some_and(|v| v + 0.02 < leaf)
        });
        if wall || boxes.iter().zip(&stands).enumerate().any(|(j, (b, s))| j != k && *s && poly::meet(&way, b)) {
            i.extra.push(("doors", 1.0));
            n += 1;
        }
    }
    n
}

/// Name every symbol.
fn identify(s: &Sheet, rooms: &Rooms, list: &mut [Known], kinds: &[Option<RoomKind>]) {
    for k in list {
        let y = &k.symbol;
        let role = s.role(y.tag);
        let room = k.room.and_then(|r| kinds.get(r).copied().flatten());
        let outdoors = k.room.is_none() && !rooms.indoors(y.center()) || room.is_some_and(RoomKind::outdoors);
        if let Some(id) = k.given {
            k.sure = 1.0;
            k.id = Some(symbols::refine(id, &k.shape, room, outdoors));
            continue;
        }
        k.sure = 1.0;
        k.id = match words::block_kind(&y.name) {
            Some("@ignore") => None,
            Some(id) => Some(symbols::refine(id, &k.shape, room, outdoors)),
            None => match role {
                LayerRole::Light => Some("lamp.ceiling"),
                LayerRole::Column => Some("@column"),
                LayerRole::Stair => Some("@stair"),
                LayerRole::Annotation | LayerRole::Pattern | LayerRole::Ignore | LayerRole::Railing => None,
                // A layer of its own for the sofas says as much as a block's name.
                _ if worktop(s, k, rooms, room) => Some("@kitchen"),
                _ => symbols::by_shape(&k.shape, role, room)
                    .or_else(|| {
                        let id = words::block_kind(s.layer_name(y.tag)).filter(|id| !id.starts_with('@'))?;
                        let long = components::find(id).and_then(|c| Some(c.default("w")?.max(c.default("d")?)))?;
                        (0.45..=2.2).contains(&(k.shape.long() / long)).then_some((id, 0.75))
                    })
                    .map(|(id, sure)| {
                        k.sure = sure;
                        symbols::refine(id, &k.shape, room, outdoors)
                    }),
            },
        };
    }
}

/// A plain outline that is a kitchen worktop: as deep as one, along a wall, and either in a
/// kitchen, on a layer named after cabinets or with a cooktop in it.
fn worktop(s: &Sheet, k: &Known, rooms: &Rooms, room: Option<RoomKind>) -> bool {
    let Some(r) = k.shape.rings.first().filter(|r| r.b.width() * r.b.height() > 0.9 * k.shape.b.width() * k.shape.b.height()) else { return false };
    let layer = words::block_kind(s.layer_name(k.symbol.tag)) == Some("@kitchen");
    if !(room == Some(RoomKind::Kitchen) || layer || symbols::burners(&k.shape) >= 3) || room.is_some_and(RoomKind::wet) || r.round {
        return false;
    }
    let scene = Scene { rooms, targets: Vec::new(), things: Vec::new() };
    if r.fill() < 0.85 {
        return arms(&r.pts, &k.symbol, &scene).len() > 1;
    }
    if !(0.5..=0.75).contains(&r.short()) || r.long() < 1.1 {
        return false;
    }
    let across = if r.b.width() >= r.b.height() { Vec2::Y } else { Vec2::X };
    let c = k.symbol.place.apply(r.b.center());
    [across, -across].iter().any(|f| scene.sight(c, k.symbol.place.apply_vec(*f).normalized()).is_some_and(|v| v < r.short() / 2.0 + 0.12))
}

/// Tables and the seats around them, drawn as separate things that neither a name nor their own
/// shape tells: it is their arrangement that does.
fn tables(list: &mut [Known]) {
    let ring = |k: &Known| -> Option<(Vec<Vec2>, f64, f64)> {
        let r = k.shape.rings.first().filter(|r| r.fill() > 0.7)?;
        Some((r.pts.iter().map(|p| k.symbol.place.apply(*p)).collect(), r.long(), r.short()))
    };
    let seat = |k: &Known| {
        k.given.is_none()
            && k.id.is_none_or(|id| id.starts_with("chair") || id == "table.side")
            && (0.3..=0.72).contains(&k.shape.long())
            && k.shape.short() > 0.3
    };
    let mut seats: Vec<(usize, Vec2)> = list.iter().enumerate().filter(|(_, k)| seat(k)).map(|(i, k)| (i, k.symbol.center())).take(5_000).collect();
    let tops: Vec<usize> = list
        .iter()
        .enumerate()
        .filter(|(_, k)| {
            matches!(k.id, None | Some("table.dining" | "table.round" | "desk"))
                && k.given.is_none()
                && k.shape.short() >= 0.45
                && k.shape.long() >= 0.7
                && k.shape.long() <= 6.5
        })
        .map(|(i, _)| i)
        .take(2_000)
        .collect();
    for t in tops {
        let Some((id, (pts, long, short), round)) = list.get(t).and_then(|k| Some((k.id, ring(k)?, k.shape.rings.first()?.round))) else { continue };
        let near: Vec<usize> = seats
            .iter()
            .filter(|(_, c)| !point_in_polygon(&pts, *c) && poly::closest(&pts, *c).is_some_and(|p| p.dist(*c) < 0.55))
            .map(|(i, _)| *i)
            .collect();
        let desk = near.len() == 1 && (0.9..=2.6).contains(&long) && (0.45..0.9).contains(&short);
        if near.is_empty() || near.len() == 1 && id.is_none() && !desk {
            continue;
        }
        if id.is_none()
            && let Some(k) = list.get_mut(t)
        {
            k.id = Some(if desk {
                "desk"
            } else if round {
                "table.round"
            } else {
                "table.dining"
            });
            k.sure = 0.8;
        }
        for i in &near {
            if let Some(k) = list.get_mut(*i).filter(|k| k.id.is_none_or(|id| id == "table.side")) {
                k.id = Some(if desk || id == Some("desk") { "chair.office" } else { "chair.dining" });
                k.sure = 0.8;
            }
        }
        seats.retain(|(i, _)| !near.contains(i));
    }
}

/// Tell what unnamed rooms are for from what stands in them. Whether anything changed.
fn infer(list: &[Known], rooms: &Rooms, kinds: &mut [Option<RoomKind>]) -> bool {
    let mut has: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for k in list {
        if let (Some(r), Some(id)) = (k.room, k.id) {
            has.entry(r).or_default().insert(id.split('.').next().unwrap_or(id));
        }
    }
    let mut changed = false;
    for (r, set) in has {
        let Some(slot) = kinds.get_mut(r).filter(|k| k.is_none()) else { continue };
        let any = |k: &[&str]| k.iter().any(|k| set.contains(k));
        let large = rooms.faces.get(r).is_some_and(|f| f.area > 22.0);
        *slot = if any(&["bathtub", "shower"]) {
            Some(RoomKind::Bathroom)
        } else if any(&["toilet"]) {
            Some(RoomKind::Wc)
        } else if any(&["bed", "crib"]) {
            Some(RoomKind::Bedroom)
        } else if any(&["sofa", "tv"]) && (large || !any(&["kitchen", "cooktop", "@kitchen"])) {
            Some(RoomKind::Living)
        } else if any(&["kitchen", "cooktop", "range", "@kitchen", "refrigerator"]) {
            Some(RoomKind::Kitchen)
        } else if any(&["washer", "dryer"]) {
            Some(RoomKind::Laundry)
        } else if any(&["car"]) {
            Some(RoomKind::Garage)
        } else if any(&["desk"]) {
            Some(RoomKind::Study)
        } else if any(&["furnace", "water", "@heater"]) {
            Some(RoomKind::Plant)
        } else if any(&["table"]) {
            Some(RoomKind::Dining)
        } else if any(&["@stair"]) {
            Some(RoomKind::Stairs)
        } else {
            None
        };
        changed |= slot.is_some();
    }
    changed
}

fn unknown(s: &Sheet, k: &Known, left: &mut Vec<Left>) {
    let y = &k.symbol;
    let role = s.role(y.tag);
    let furniture = matches!(role, LayerRole::Furniture | LayerRole::Fixture);
    if matches!(role, LayerRole::Annotation | LayerRole::Pattern | LayerRole::Ignore | LayerRole::Overhead | LayerRole::Soft | LayerRole::Railing)
        || k.shape.long() < 0.25
        || words::block_kind(&y.name) == Some("@ignore")
        || (y.name.is_empty() && !furniture)
    {
        return;
    }
    let what = if y.name.is_empty() { format!("Lines on layer {}", s.layer_name(y.tag)) } else { format!("Block {}", y.name) };
    let size = format!("{:.2} x {:.2} m", k.shape.b.width(), k.shape.b.height());
    left.push(Left {
        src: y.sources.first().copied().unwrap_or(y.tag.src),
        what,
        reason: format!("neither its name nor its shape ({size}) tells what it is"),
        suggestion: if y.name.is_empty() {
            "Replace the lines with a named block such as SOFA or DESK, or place the component by hand.".into()
        } else {
            "Rename the block after the object it shows, such as SOFA or DESK, or place the component by hand.".into()
        },
    });
}

fn item(id: &'static str, y: &Symbol, f: Facing, b: &Bounds2) -> Item {
    let (back, w, d) = orient::frame(b, f.front);
    let sure = if orient::faceless(id) { 1.0 } else { f.sure };
    Item {
        id,
        at: y.place.apply(back),
        front: y.place.apply_vec(f.front).normalized(),
        w,
        d,
        h: 0.0,
        z: mounting(id),
        extra: Vec::new(),
        name: y.name.clone(),
        src: y.sources.clone(),
        sure,
        doubt: if sure < 0.65 { "its front could not be told for certain".into() } else { String::new() },
        added: false,
    }
}

/// Usual height above the floor of things that hang on a wall or stand on something.
fn mounting(id: &str) -> f64 {
    match id {
        "cabinet.wall" => WALL_CABINET,
        "hood" => 1.55,
        "kitchen.sink" | "cooktop.gas" | "cooktop.electric" => WORKTOP,
        "water.heater" | "meter.gas" | "meter.electric" | "mirror" | "switch" => 1.1,
        "panel.electrical" => 1.2,
        "painting" => 1.3,
        "towel.rail" => 0.7,
        "urinal" => 0.4,
        "receptacle" => 0.35,
        "microwave" => 1.35,
        _ => 0.0,
    }
}

/// The components a symbol becomes.
fn make(id: &'static str, k: &Known, scene: &Scene, set: &Setting, room: Option<RoomKind>) -> Vec<Item> {
    let (y, s) = (&k.symbol, &k.shape);
    let outdoors = k.room.is_none() && !scene.rooms.indoors(y.center()) || room.is_some_and(RoomKind::outdoors);
    if matches!(id, "@kitchen" | "cabinet.base") {
        return kitchen(y, s, scene, set);
    }
    if id == "kitchen.island" {
        return island(y, s, scene);
    }
    if matches!(id, "table.dining" | "table.round" | "table.meeting" | "desk" | "table.coffee" | "table.side" | "set.dining" | "set.outdoor")
        && let Some((table, seats)) = symbols::table_with_seats(s)
    {
        return at_table(id, y, s, &table, &seats, outdoors);
    }
    if id == "@screen" {
        let f = orient::face("console", y, s, &s.b, scene);
        let mut i = item("divider", y, f, &s.b);
        i.sure = 1.0;
        i.doubt.clear();
        return vec![i];
    }
    let mut id = id;
    // Beds and cars are as wide as their body: the headboard and the mirrors stand out.
    let mut b = s.b;
    if matches!(id, "bed.double" | "bed.single" | "car")
        && let Some(r) = s.rings.first()
        && r.b.width() * r.b.height() > 0.7 * b.width() * b.height()
    {
        b = r.b;
    }
    if id == "sofa.corner" && s.rings.first().is_some_and(|r| r.fill() > 0.9) {
        id = "sofa";
    }
    let f = orient::face(id, y, s, &b, scene);
    let mut i = item(id, y, f, &b);
    match id {
        // Shut in at its back and at both ends it is built in, unless its own outline is round.
        "bathtub" if !k.said && s.rings.first().is_some_and(|r| r.fill() > 0.93) => {
            let (c, front) = (i.center(), i.front);
            let (w, d) = i.size();
            let end = |x: Vec2| scene.shut(c, x, d / 2.0, w / 2.0);
            let long = |x: Vec2| scene.shut(c, x, w / 2.0, d / 2.0);
            if end(front.perp()) && end(-front.perp()) && (long(-front) || long(front)) {
                i.id = "bathtub.builtin";
            }
        }
        "sofa" | "sofa.corner" => corner(&mut i, y, s, f),
        "vanity" => i.extra.push(("basins", symbols::bowls(s, &s.b).len().clamp(1, 2) as f64)),
        "table.dining" | "table.meeting" => {
            if i.w > i.d {
                turn(&mut i, y, &b, Vec2::new(-f.front.y, f.front.x));
            }
            // Without its seats an outdoor table is a table; a small one is a low one.
            i.id = if outdoors && i.d < 1.3 && i.w < 0.8 { "table.coffee" } else { "table.dining" };
            if i.id == "table.coffee" {
                turn(&mut i, y, &b, if b.height() > b.width() { Vec2::X } else { Vec2::Y });
            }
        }
        "tree" | "shrub" | "tree.conifer" | "tree.palm" => {
            let r = i.w.max(i.d);
            i.at = i.center() - i.front * (r / 2.0);
            (i.w, i.d) = (r, r);
            i.extra.push(("seed", seed(i.at)));
        }
        // Its long side is the depth.
        "rug" if i.w > i.d + 1e-6 => turn(&mut i, y, &b, Vec2::new(-f.front.y, f.front.x)),
        "grill" | "umbrella" => {}
        _ => {}
    }
    vec![i]
}

/// A number from a place, so that no two trees are alike and every run gives the same ones.
fn seed(p: Vec2) -> f64 {
    ((p.x * 7.0 + p.y * 13.0).round().abs() % 97.0) + 1.0
}

/// Face another side of the same box.
fn turn(i: &mut Item, y: &Symbol, b: &Bounds2, front: Vec2) {
    let (back, w, d) = orient::frame(b, front);
    i.at = y.place.apply(back);
    i.front = y.place.apply_vec(front).normalized();
    (i.w, i.d) = (w, d);
}

/// A sofa with one long seat: which side it is on and how far it reaches.
fn corner(i: &mut Item, y: &Symbol, s: &Shape, f: Facing) {
    let Some(r) = s.rings.first().filter(|r| r.fill() < 0.9) else { return };
    let (o, w, d) = orient::frame(&r.b, f.front);
    let x = -f.front.perp();
    let reach = |side: f64| -> f64 {
        let mut far = 0.0;
        for k in 1..=40 {
            let v = d * f64::from(k) / 40.0;
            if point_in_polygon(&r.pts, o + x * (side * (w / 2.0 - 0.3)) + f.front * (v - 0.01)) {
                far = v;
            }
        }
        far
    };
    let (left, right) = (reach(-1.0), reach(1.0));
    let (short, long) = (left.min(right), left.max(right));
    if long - short < 0.25 || short < 0.5 {
        return;
    }
    i.id = "sofa.corner";
    i.d = short;
    i.extra.push(("chaise", long));
    // The component has its long seat on local -X; `mirror` puts it on the other side.
    if (right > left) != y.place.is_mirroring() {
        i.extra.push(("mirror", 1.0));
    }
}

/// A table or desk drawn with its chairs: every chair on its own, facing the table.
fn at_table(id: &'static str, y: &Symbol, s: &Shape, table: &Ring, seats: &[Bounds2], outdoors: bool) -> Vec<Item> {
    let b = table.b;
    let desk = id == "desk" || (seats.len() == 1 && b.width().min(b.height()) < 0.85 && id != "table.round" && b.width().max(b.height()) > 0.9);
    // Unit vector from the nearest edge of the table out to a seat.
    let out = |c: Vec2| -> Vec2 {
        let v = c - b.center();
        if table.round {
            return v.normalized();
        }
        let (dx, dy) = (v.x.abs() - b.width() / 2.0, v.y.abs() - b.height() / 2.0);
        if dx > dy { Vec2::new(v.x.signum(), 0.0) } else { Vec2::new(0.0, v.y.signum()) }
    };
    let part = s.part(&b);
    let front = if desk {
        out(seats.first().map_or(b.center() + Vec2::Y, Bounds2::center))
    } else if b.height() >= b.width() {
        Vec2::Y
    } else {
        Vec2::X
    };
    let sure = Facing { front, sure: 1.0 };
    let kind = match id {
        _ if desk => "desk",
        // (The set has as many seats on one long side as on the other and none at its ends.)
        _ if outdoors && paired(&b, seats) => "set.outdoor",
        _ if table.round => "table.round",
        _ => "table.dining",
    };
    let mut t = item(kind, y, sure, &part.b);
    if kind == "set.outdoor" {
        t.extra.push(("seats", seats.len() as f64));
        return vec![t];
    }
    let mut all = vec![t];
    for c in seats {
        let o = out(c.center());
        let chair = if desk || id == "table.meeting" { "chair.office" } else { "chair.dining" };
        let square = o.x.abs() < 0.17 || o.y.abs() < 0.17;
        let mut i = if square {
            let side = FRONTS.iter().copied().min_by(|a, b| a.dist(-o).total_cmp(&b.dist(-o))).unwrap_or(Vec2::Y);
            item(chair, y, Facing { front: side, sure: 1.0 }, c)
        } else {
            // Around a round table the chairs stand at an angle.
            let mut i = item(chair, y, Facing { front: Vec2::Y, sure: 1.0 }, c);
            (i.w, i.d) = (0.0, 0.0);
            i.front = y.place.apply_vec(-o).normalized();
            let d = i.size().1;
            i.at = y.place.apply(c.center()) - i.front * (d / 2.0);
            i
        };
        // A chair's drawn box can include the space it is pushed back into.
        i.w = if i.w > 0.75 { 0.0 } else { i.w };
        all.push(i);
    }
    all
}

/// Whether seats stand in two like rows along the long sides of a table.
fn paired(table: &Bounds2, seats: &[Bounds2]) -> bool {
    let wide = table.width() > table.height();
    let side = |q: &Bounds2| {
        let v = q.center() - table.center();
        let (along, across) = if wide { (v.x, v.y) } else { (v.y, v.x) };
        (across.abs() - table.width().min(table.height()) / 2.0 > along.abs() - table.width().max(table.height()) / 2.0).then_some(across > 0.0)
    };
    let (one, all) = (seats.iter().filter(|q| side(q) == Some(true)).count(), seats.len());
    all > 0 && 2 * one == all && seats.iter().all(|q| side(q).is_some()) && one as f64 * 0.62 <= table.width().max(table.height())
}

/// The things let into a worktop: sinks and cooktops, in symbol coordinates.
fn inset(s: &Shape, b: &Bounds2, front: Vec2, y: &Symbol) -> Vec<Item> {
    let part = s.part(b);
    let mut out = Vec::new();
    let sure = Facing { front, sure: 1.0 };
    let mut burners = Bounds2::EMPTY;
    let mut n = 0usize;
    let mut seen: Vec<Vec2> = Vec::new();
    let sized: Vec<(Vec2, f64)> = part.circles.iter().filter(|(_, r)| (0.06..=0.15).contains(r)).copied().collect();
    for (c, r) in &sized {
        // Burners come in groups; a lone circle is a plate or a plant.
        let near = sized.iter().filter(|(q, _)| q.dist(*c) > 0.1 && q.dist(*c) < 0.62).count();
        if near >= 2 && !seen.iter().any(|q| q.dist(*c) < 0.05) {
            seen.push(*c);
            n += 1;
            burners = burners.union(&Bounds2::new(*c - Vec2::new(*r, *r), *c + Vec2::new(*r, *r)));
        }
    }
    if n >= 3 {
        let plate = part
            .rings
            .iter()
            .filter(|r| {
                r.b.expand(0.02).contains_box(&burners)
                    && r.long() < 1.15
                    && r.short() < 0.7
                    && r.b.width() * r.b.height() < 0.85 * b.width() * b.height()
            })
            .min_by(|a, b| a.area.total_cmp(&b.area))
            .map_or(burners.expand(0.04), |r| r.b);
        out.push(item("cooktop.gas", y, sure, &plate));
    }
    let taps: Vec<Vec2> = part.circles.iter().filter(|(_, r)| *r < 0.05).map(|c| c.0).collect();
    for r in symbols::bowls(&part, b) {
        let burner = out.iter().any(|i: &Item| i.id == "cooktop.gas") && r.intersects(&burners);
        let tap = taps.iter().any(|t| r.expand(0.12).contains(*t));
        if !burner && tap && r.width().max(r.height()) >= 0.3 {
            out.push(item("kitchen.sink", y, sure, &r));
        }
    }
    out
}

fn island(y: &Symbol, s: &Shape, scene: &Scene) -> Vec<Item> {
    let Some(top) = s.rings.iter().find(|r| r.fill() > 0.85 && r.short() > 0.45) else {
        let f = orient::face("kitchen.island", y, s, &s.b, scene);
        return vec![item("kitchen.island", y, f, &s.b)];
    };
    let seats = symbols::seats(s, top);
    let b = top.b;
    let long = if b.width() >= b.height() { Vec2::Y } else { Vec2::X };
    let front = match seats.first() {
        // People sit on one side and cook on the other.
        Some(q) => long * -(q.center() - b.center()).dot(long).signum(),
        None => {
            let c = y.place.apply(b.center());
            let see = |f: Vec2| scene.sight(c, y.place.apply_vec(f).normalized()).unwrap_or(f64::INFINITY);
            if see(long) <= see(-long) { long } else { -long }
        }
    };
    let sure = Facing { front, sure: 1.0 };
    let mut out = vec![item("kitchen.island", y, sure, &b)];
    out.extend(inset(s, &b, front, y));
    for q in &seats {
        let side = long * (q.center() - b.center()).dot(long).signum();
        out.push(item("stool.bar", y, Facing { front: -side, sure: 1.0 }, q));
    }
    out
}

/// Where the windows and doors of the walls along the line `a`-`b` lie on it.
fn open_along(walls: &[Wall], a: Vec2, b: Vec2) -> Vec<(f64, f64)> {
    behind(walls, a, b).into_iter().map(|(p, q, _)| (p, q)).collect()
}

/// The same with the height at which each begins, where that is known.
fn behind(walls: &[Wall], a: Vec2, b: Vec2) -> Vec<(f64, f64, Option<f64>)> {
    let d = (b - a).normalized();
    let mut out = Vec::new();
    for w in walls {
        let Carrier::Line { d: e, .. } = w.c else { continue };
        if e.cross(d).abs() > 0.05 || w.c.side(a).abs() > w.t / 2.0 + 0.2 || w.c.side(b).abs() > w.t / 2.0 + 0.2 {
            continue;
        }
        for o in &w.opens {
            let (p, q) = ((w.c.at(o.s0) - a).dot(d), (w.c.at(o.s1) - a).dot(d));
            out.push((p.min(q), p.max(q), o.sill));
        }
    }
    out
}

/// Mirrors over washstands end below the windows behind them. Call when the sills are settled.
pub(super) fn mirrors(items: &mut [Item], walls: &[Wall]) {
    for i in items.iter_mut().filter(|i| i.id == "vanity") {
        let [a, b, ..] = i.outline();
        let wide = a.dist(b);
        let sills = behind(walls, a, b).into_iter().filter(|(p, q, _)| *p < wide - 0.05 && *q > 0.05).filter_map(|o| o.2);
        let room = sills.fold(f64::INFINITY, f64::min) - i.top_height();
        // (From 12 cm above the top to 5 cm below the window.)
        if room < 1.2 {
            i.extra.push(("mirror_h", ((room - 0.17).clamp(0.0, 0.84) * 100.0).floor() / 100.0));
        }
    }
}

/// A kitchen worktop, with what is drawn in it, as cabinets and appliances. Works on a straight
/// block; an outline that turns a corner is taken apart first.
fn kitchen(y: &Symbol, s: &Shape, scene: &Scene, set: &Setting) -> Vec<Item> {
    // (An outline that is only a part of it is an oven or a sink.)
    let whole = |r: &&Ring| r.b.width() * r.b.height() > 0.6 * s.b.width() * s.b.height();
    let Some(outer) = s.rings.first().filter(whole) else {
        let f = orient::face("cabinet.base", y, s, &s.b, scene);
        return run(y, s, &s.b, f, set);
    };
    if outer.fill() > 0.85 && outer.short() < 1.0 {
        let f = orient::face("cabinet.base", y, s, &outer.b, scene);
        return run(y, s, &outer.b, f, set);
    }
    let mut out = Vec::new();
    for (b, f) in arms(&outer.pts, y, scene) {
        out.extend(run(y, s, &b, Facing { front: f, sure: 1.0 }, set));
    }
    if out.is_empty() && outer.fill() > 0.85 {
        return island(y, s, scene);
    }
    out
}

/// Take an L or U shaped worktop apart into straight runs: `(box, front)` in symbol coordinates.
fn arms(pts: &[Vec2], y: &Symbol, scene: &Scene) -> Vec<(Bounds2, Vec2)> {
    // (length, a, b, inward normal, depth)
    let ccw = bidcad_geom::shoelace(pts) > 0.0;
    let mut list: Vec<(f64, Vec2, Vec2, Vec2, f64)> = Vec::new();
    for (a, b) in poly::edges(pts) {
        let l = a.dist(b);
        let d = (b - a).normalized();
        let square = d.x.abs() < 0.02 || d.y.abs() < 0.02;
        if l < 0.7 || !square {
            continue;
        }
        let n = if ccw { d.perp() } else { -d.perp() };
        let n = FRONTS.iter().copied().min_by(|p, q| p.dist(n).total_cmp(&q.dist(n))).unwrap_or(n);
        // Its depth: the shortest way across, away from the corner.
        let depth = [0.15, 0.3, 0.5, 0.7, 0.85].iter().filter_map(|t| poly::ray(pts, a.lerp(b, *t) + n * 1e-4, n)).fold(f64::INFINITY, f64::min);
        if !(0.4..=0.85).contains(&depth) {
            continue;
        }
        let gap = scene.sight(y.place.apply(a.mid(b) + n * 0.1), y.place.apply_vec(-n).normalized()).unwrap_or(9.0) - 0.1;
        // The side at the wall is the back; of an island's two sides either will do.
        if gap < 0.2 {
            list.push((l, a, b, n, depth));
        }
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(Bounds2, Vec2)> = Vec::new();
    for (_, a, b, n, depth) in list {
        let mut r = Bounds2::new(a, b);
        r.add(a + n * depth);
        r.add(b + n * depth);
        for (q, _) in &out {
            let o = Bounds2 { min: r.min.max(q.min), max: r.max.min(q.max) };
            if o.max.x - o.min.x < 0.01 || o.max.y - o.min.y < 0.01 {
                continue;
            }
            // Cut the corner off: it belongs to the longer run.
            if n.x.abs() < 0.5 {
                if o.min.x - r.min.x < r.max.x - o.max.x { r.min.x = o.max.x } else { r.max.x = o.min.x }
            } else if o.min.y - r.min.y < r.max.y - o.max.y {
                r.min.y = o.max.y;
            } else {
                r.max.y = o.min.y;
            }
        }
        if r.width() > 0.25 && r.height() > 0.25 {
            out.push((r, n));
        }
    }
    out
}

fn run(y: &Symbol, s: &Shape, b: &Bounds2, f: Facing, set: &Setting) -> Vec<Item> {
    let front = f.front;
    let (o, w, d) = orient::frame(b, front);
    let x = -front.perp();
    let to = |p: Vec2| Vec2::new((p - o).dot(x), (p - o).dot(front));
    let back = |u: f64, v: f64| o + x * u + front * v;
    // Lines from back to front divide it into units.
    let mut cuts: Vec<f64> = vec![-w / 2.0, w / 2.0];
    let part = s.part(b);
    let sides = part.rings.iter().skip(1).filter(|r| r.fill() > 0.95).flat_map(|r| poly::edges(&r.pts).collect::<Vec<_>>());
    for (p, q) in part.lines.iter().copied().chain(sides) {
        let (p, q) = (to(p), to(q));
        if (p.x - q.x).abs() < 0.01 && (p.y - q.y).abs() > 0.85 * d && p.x.abs() < w / 2.0 - 0.2 {
            cuts.push((p.x + q.x) / 2.0);
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.03);
    let diagonal = |u0: f64, u1: f64| -> usize {
        part.lines
            .iter()
            .map(|(p, q)| (to(*p), to(*q)))
            .filter(|(p, q)| {
                let (a, b) = (p.x.min(q.x), p.x.max(q.x));
                (a - u0).abs() < 0.06 && (b - u1).abs() < 0.06 && (p.y - q.y).abs() > 0.7 * d
            })
            .count()
    };
    let label = |u0: f64, u1: f64| -> String {
        // Written on the unit or just in front of it.
        s.texts
            .iter()
            .filter(|(p, _)| {
                let q = to(*p);
                q.x > u0 && q.x < u1 && q.y > 0.0 && q.y < d + 0.3
            })
            .map(|(_, t)| words::fold(t))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let sure = Facing { front, sure: 1.0 };
    let mut out: Vec<Item> = Vec::new();
    // Stretches of low cabinets.
    let mut low: Vec<(f64, f64)> = Vec::new();
    for c in cuts.windows(2) {
        let [u0, u1] = c else { continue };
        let (u0, u1) = (*u0, *u1);
        let cell = Bounds2::new(back(u0, 0.0), back(u1, d));
        let text = label(u0, u1);
        let says = |k: &[&str]| text.split(' ').any(|t| k.contains(&t));
        let lines = diagonal(u0, u1);
        let id = if says(&["fr", "ref", "refr", "nev", "nevera", "fridge", "kuhl", "frigo", "geladeira"]) || lines >= 2 && u1 - u0 <= 1.3 {
            "refrigerator"
        } else if says(&["ov", "oven", "horno", "four", "forno", "wo"]) {
            "oven"
        } else if says(&["dw", "lv", "lvv", "gs"]) && u1 - u0 < 0.7 {
            "dishwasher"
        } else if lines == 1 && u1 - u0 <= 1.3 {
            "cabinet.tall"
        } else {
            match low.last_mut() {
                Some(l) if (l.1 - u0).abs() < 0.03 => l.1 = u1,
                _ => low.push((u0, u1)),
            }
            continue;
        };
        if id == "oven" {
            out.push(item("cabinet.tall", y, sure, &cell));
            let mut oven = item("oven", y, sure, &cell);
            oven.z = 0.85;
            oven.w = (oven.w - 0.04).min(0.6);
            oven.d = 0.0;
            // Its door is flush with the cabinet's.
            oven.at = y.place.apply(back((u0 + u1) / 2.0, d + 0.01)) - oven.front * oven.size().1;
            out.push(oven);
        } else {
            out.push(item(id, y, sure, &cell));
        }
    }
    let (a, e) = (y.place.apply(back(-w / 2.0, 0.0)), y.place.apply(back(w / 2.0, 0.0)));
    let open = open_along(set.walls, a, e);
    for (u0, u1) in low {
        if u1 - u0 < 0.12 {
            continue;
        }
        let cell = Bounds2::new(back(u0, 0.0), back(u1, d));
        let mut base = item("cabinet.base", y, f, &cell);
        base.sure = f.sure;
        out.push(base);
        let things = inset(s, &cell, front, y);
        // Wall cabinets where there is no window, no passage and no cooktop.
        let mut free = vec![(u0, u1)];
        let mut cut = |p: f64, q: f64| {
            free = free.iter().flat_map(|(a, b)| [(*a, b.min(p)), (a.max(q), *b)]).filter(|(a, b)| b - a > 0.29).collect();
        };
        for (p, q) in &open {
            cut(p - w / 2.0 - 0.05, q - w / 2.0 + 0.05);
        }
        for t in &things {
            if t.id.starts_with("cooktop") {
                let c = to(y.place.inverse().map_or(Vec2::ZERO, |m| m.apply(t.at))).x;
                cut(c - 0.46, c + 0.46);
                let mut hood = t.clone();
                hood.id = "hood";
                (hood.w, hood.d, hood.z) = (0.0, 0.0, mounting("hood"));
                hood.at = y.place.apply(back(c, 0.0));
                hood.added = true;
                out.push(hood);
            }
        }
        for (p, q) in free {
            let mut c = item("cabinet.wall", y, f, &Bounds2::new(back(p, 0.0), back(q, 0.35)));
            (c.sure, c.added) = (f.sure, true);
            out.push(c);
        }
        out.extend(things);
    }
    out
}

/// Rugs: outlines on the layer of soft furnishings.
fn rugs(set: &Setting, out: &mut Vec<Item>) {
    let mut list: Vec<(f64, Vec<Vec2>, u32, bool)> = Vec::new();
    for l in set.sheet.loops.iter().filter(|l| set.sheet.role(l.tag) == LayerRole::Soft && !l.fill) {
        let p = l.points();
        list.push((poly::area(&p), p, l.tag.src, false));
    }
    for (c, r, t) in set.sheet.circles.iter().filter(|c| set.sheet.role(c.2) == LayerRole::Soft) {
        list.push((
            std::f64::consts::PI * r * r,
            vec![*c - Vec2::new(*r, *r), *c + Vec2::new(*r, -*r), *c + Vec2::new(*r, *r), *c + Vec2::new(-*r, *r)],
            t.src,
            true,
        ));
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut done: Vec<Vec<Vec2>> = Vec::new();
    for (area, p, src, round) in list.into_iter().take(2000) {
        let c = Bounds2::from_points(p.iter().copied()).center();
        if !(0.4..=60.0).contains(&area) || !(set.inside)(c) || done.iter().any(|q| point_in_polygon(q, c)) {
            continue;
        }
        if let Some((c, h, u)) = poly::as_rect(&p, 0.03) {
            // The long side is the depth.
            let (front, w, d) = if h.y >= h.x { (u.perp(), h.x * 2.0, h.y * 2.0) } else { (u, h.y * 2.0, h.x * 2.0) };
            let mut i = plain("rug", c - front * (d / 2.0), front, src);
            (i.w, i.d) = (w, d);
            if round {
                i.doubt = "a round rug is made as a square one".into();
            }
            out.push(i);
        }
        done.push(p);
    }
}

pub(super) fn plain(id: &'static str, at: Vec2, front: Vec2, src: u32) -> Item {
    Item {
        id,
        at,
        front,
        w: 0.0,
        d: 0.0,
        h: 0.0,
        z: 0.0,
        extra: Vec::new(),
        name: String::new(),
        src: vec![src],
        sure: 1.0,
        doubt: String::new(),
        added: false,
    }
}

/// A sink drawn in a worktop is part of its cabinets, which leave room for the bowls. Cabinets
/// with several sinks are divided between them.
fn sinks(items: &mut Vec<Item>) {
    let (sinks, mut rest): (Vec<Item>, Vec<Item>) = std::mem::take(items).into_iter().partition(|i| i.id == "kitchen.sink");
    for s in sinks {
        let c = s.center();
        let Some(k) = rest.iter().position(|i| matches!(i.id, "cabinet.base" | "kitchen.island") && i.covers(c)) else {
            // Without cabinets under it nothing would hold it.
            let (w, d) = s.size();
            let mut base = plain("cabinet.base", s.at - s.front * 0.08, s.front, 0);
            (base.w, base.d) = ((w + 0.16).max(0.6), (d + 0.15).max(0.5));
            (base.src, base.name, base.sure, base.doubt) = (s.src, s.name, s.sure, s.doubt);
            base.extra = vec![("sink", 1.0), ("sink_x", 0.0)];
            rest.push(base);
            continue;
        };
        let Some(base) = rest.get_mut(k) else { continue };
        let x = -base.front.perp();
        let (w, off) = (base.size().0, (c - base.center()).dot(x));
        base.src.extend(s.src.iter().filter(|i| !base.src.contains(i)).copied().collect::<Vec<_>>());
        let Some(other) = base.extra.iter().find(|e| e.0 == "sink_x").map(|e| e.1) else {
            base.extra.extend([("sink", 1.0), ("sink_x", off)]);
            continue;
        };
        if base.id != "cabinet.base" || (off - other).abs() < 0.6 {
            continue;
        }
        // Two runs, each with its own sink in it.
        let cut = (off + other) / 2.0;
        let mut second = base.clone();
        let (left, right) = (cut + w / 2.0, w / 2.0 - cut);
        let at = base.at;
        let place = |i: &mut Item, from: f64, wide: f64, sink: f64| {
            let middle = from + wide / 2.0;
            (i.at, i.w) = (at + x * middle, wide);
            i.extra = vec![("sink", 1.0), ("sink_x", sink - middle)];
        };
        place(base, -w / 2.0, left, off.min(other));
        place(&mut second, cut, right, off.max(other));
        rest.push(second);
    }
    *items = rest;
}

/// Relations between the pieces: chairs at tables, nightstands at beds, things on tables.
fn settle(items: &mut [Item]) {
    let tables: Vec<(usize, Item)> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| {
            i.is("table") && !matches!(i.id, "table.coffee" | "table.side") || i.id == "desk" || matches!(i.id, "kitchen.island" | "set.outdoor")
        })
        .map(|(k, i)| (k, i.clone()))
        .collect();
    let beds: Vec<Item> = items.iter().filter(|i| i.is("bed")).cloned().collect();
    let mut desks: BTreeMap<usize, Vec2> = BTreeMap::new();
    for i in items.iter_mut() {
        let single = i.sure < 1.0 || !i.name.is_empty();
        if matches!(i.id, "chair.dining" | "chair.office" | "stool.bar") && single {
            let c = i.center();
            let near = tables
                .iter()
                .filter_map(|(k, t)| {
                    let o = t.outline();
                    let p = if t.covers(c) { t.center() } else { poly::closest(&o, c)? };
                    Some((p.dist(c), p, *k, t))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((away, p, k, t)) = near
                && away < 0.95
            {
                let to = if t.id == "table.round" { t.center() - c } else { p - c }.normalized();
                let (w, d) = i.size();
                // Turn it to the side of its own box that looks at the table.
                let old = i.front;
                let best = [old, old.perp(), -old, -old.perp()].into_iter().max_by(|a, b| a.dot(to).total_cmp(&b.dot(to))).unwrap_or(old);
                if best.dot(to) > 0.7 {
                    if best.dot(old) < 0.5 {
                        let turned = best.cross(old).abs() > 0.5;
                        let (nw, nd) = if turned { (d, w) } else { (w, d) };
                        i.front = best;
                        i.at = c - best * (nd / 2.0);
                        if i.w > 0.0 {
                            (i.w, i.d) = (nw, nd);
                        }
                    }
                    if i.doubt.starts_with("its front") {
                        i.sure = 1.0;
                        i.doubt.clear();
                    }
                }
                if t.id == "desk" {
                    desks.insert(k, -to);
                }
            }
        }
        if matches!(i.id, "nightstand" | "table.side")
            && let Some(b) = beds.iter().find(|b| {
                let v = i.center() - b.at;
                let (w, _) = b.size();
                v.dot(b.front) > -0.1 && v.dot(b.front) < 0.8 && v.cross(b.front).abs() > w / 2.0 - 0.1 && v.cross(b.front).abs() < w / 2.0 + 0.75
            })
        {
            let c = i.center();
            let (w, d) = i.size();
            let along = i.front.dot(b.front).abs() > 0.7;
            let (nw, nd) = if along { (w, d) } else { (d, w) };
            if i.front.dot(b.front) < 0.95 && (along || i.front.dot(b.front).abs() < 0.3) {
                i.front = b.front;
                i.at = c - b.front * (nd / 2.0);
                (i.w, i.d) = (nw, nd);
            }
            i.sure = 1.0;
            i.doubt.clear();
        }
    }
    // The free side of a desk is where its chair is.
    for (k, to) in desks {
        if let Some(i) = items.get_mut(k)
            && i.front.dot(to) < -0.7
        {
            let d = i.size().1;
            i.at += i.front * d;
            i.front = -i.front;
            i.sure = 1.0;
            i.doubt.clear();
        }
    }
    // Lamps, screens, books and vases stand on what is under them.
    let tops: Vec<Item> = items
        .iter()
        .filter(|i| {
            matches!(
                i.id.split('.').next(),
                Some("table" | "desk" | "nightstand" | "dresser" | "sideboard" | "console" | "cabinet" | "tv" | "kitchen")
            )
        })
        .cloned()
        .collect();
    for i in items.iter_mut().filter(|i| matches!(i.id, "lamp.table" | "vase" | "books" | "tableware" | "screen" | "microwave")) {
        let c = i.center();
        if let Some(t) = tops.iter().filter(|t| t.covers(c) && t.id != "cabinet.wall").map(Item::top_height).max_by(f64::total_cmp) {
            i.z = t;
        }
    }
}

/// Lines and arcs of a symbol as segments in the sheet, for stairs and columns.
pub(super) fn segments(y: &Symbol) -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    for m in &y.marks {
        match m {
            Mark::Line(a, b) => out.push((y.place.apply(*a), y.place.apply(*b))),
            Mark::Loop(p) => out.extend(poly::edges(p).map(|(a, b)| (y.place.apply(a), y.place.apply(b)))),
            _ => {}
        }
    }
    out
}
