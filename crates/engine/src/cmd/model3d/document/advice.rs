//! What a careful person would notice in a building: things in the way, back to front, in the air
//! or out of reach. Advice only: nothing here refuses anything.

use crate::order::Arrange as _;
use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Handle, Model3d, OpeningKind, Shape3d};
use bidcad_geom::{Bounds2, Polyline, Vec2, Vec3};
use serde_json::{Value, json};

use super::super::measure::Unit;
use super::super::wallpath::{WallPath, faces};
use super::super::{building, catalogue, per_metre, plan, visible, xf};
use super::build::inside;
use crate::Session;

/// Most pieces of advice at once.
const MOST: usize = 100;

/// Size in metres of the foot of a post with an arm.
const FOOT: f64 = 0.6;

/// Something with a footprint: a rectangle turned any way, from `lo` to `hi`.
struct Thing {
    h: Handle,
    id: String,
    kind: String,
    category: Category3d,
    middle: Vec2,
    /// Along its back, and to its front.
    x: Vec2,
    y: Vec2,
    half: Vec2,
    lo: f64,
    hi: f64,
    bounds: Bounds2,
    around: Option<String>,
}

impl Thing {
    fn new(h: Handle, id: String, m: &Model3d, u: f64) -> Option<Thing> {
        let Shape3d::Component { id: kind, params } = &m.shape else { return None };
        if !plan::upright(&m.placement) {
            return None;
        }
        let (mut a, mut b) = plan::local_box(&m.shape, 0)?;
        let mut foot = false;
        // A post with an arm stands where its foot is: there is room under the arm.
        match kind.as_str() {
            "lamp.street" | "lamp.street.tall" => (foot, b.y) = (true, b.y.min(a.y + FOOT * u)),
            "signal.traffic" | "flagpole" if params.get("mirror").is_some_and(|v| *v > 0.0) => (foot, a.x) = (true, a.x.max(b.x - FOOT * u)),
            "signal.traffic" | "flagpole" => (foot, b.x) = (true, b.x.min(a.x + FOOT * u)),
            _ => {}
        }
        let [x, y, _, _] = xf::axes(&m.placement);
        let (lx, ly) = (x.xy().len(), y.xy().len());
        if lx <= 0.0 || ly <= 0.0 {
            return None;
        }
        let (lo, hi) = plan::box_of(m);
        let c = (a + b) * 0.5;
        let bounds = if foot {
            Bounds2::from_points([(a.x, a.y), (b.x, a.y), (a.x, b.y), (b.x, b.y)].map(|(x, y)| m.placement.apply(Vec3::new(x, y, a.z)).xy()))
        } else {
            Bounds2::new(lo.xy(), hi.xy())
        };
        Some(Thing {
            h,
            id,
            kind: kind.clone(),
            category: m.category,
            middle: m.placement.apply(c).xy(),
            x: x.xy() * (1.0 / lx),
            y: y.xy() * (1.0 / ly),
            half: Vec2::new((b.x - a.x) * lx / 2.0, (b.y - a.y) * ly / 2.0),
            lo: lo.z,
            hi: hi.z,
            bounds,
            around: m.info.get(super::entry::AROUND).cloned(),
        })
    }
    fn back(&self) -> Vec2 {
        self.middle - self.y * self.half.y
    }
    fn local(&self, p: Vec2) -> Vec2 {
        let d = p - self.middle;
        Vec2::new(d.dot(self.x), d.dot(self.y))
    }
    /// The point of its footprint nearest to `p`.
    fn nearest(&self, p: Vec2) -> Vec2 {
        let q = self.local(p);
        self.middle + self.x * q.x.clamp(-self.half.x, self.half.x) + self.y * q.y.clamp(-self.half.y, self.half.y)
    }
    fn covers(&self, p: Vec2) -> bool {
        let q = self.local(p);
        q.x.abs() <= self.half.x && q.y.abs() <= self.half.y
    }
    fn is(&self, starts: &[&str]) -> bool {
        starts.iter().any(|s| self.kind == *s || self.kind.starts_with(&format!("{s}.")))
    }
}

/// A rectangle for overlap: middle, two directions, half sizes.
type Rect = (Vec2, Vec2, Vec2, Vec2);

/// How far two rectangles go into each other; zero or less when they are apart.
fn depth(a: &Rect, b: &Rect) -> f64 {
    let d = b.0 - a.0;
    let reach = |r: &Rect, n: Vec2| r.3.x * r.1.dot(n).abs() + r.3.y * r.2.dot(n).abs();
    [a.1, a.2, b.1, b.2].into_iter().map(|n| reach(a, n) + reach(b, n) - d.dot(n).abs()).fold(f64::INFINITY, f64::min)
}
fn rect(t: &Thing) -> Rect {
    (t.middle, t.x, t.y, t.half)
}

/// Whether the segment `a b` enters the box of half sizes `h` around zero.
fn enters(a: Vec2, b: Vec2, h: Vec2) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, v, h) in [(a.x, d.x, h.x), (a.y, d.y, h.y)] {
        if v.abs() < 1e-12 {
            if p.abs() >= h {
                return false;
            }
        } else {
            let (u, w) = ((-h - p) / v, (h - p) / v);
            t0 = t0.max(u.min(w));
            t1 = t1.min(u.max(w));
        }
    }
    t0 < t1
}

struct Wall {
    m: Model3d,
    rings: Vec<Vec<Vec2>>,
    bounds: Bounds2,
    lo: f64,
    hi: f64,
}

/// Pieces that belong with their back to a wall, and the ones that make no sense without one.
const BACKED: &[&str] = &[
    "bed",
    "wardrobe",
    "dresser",
    "bookcase",
    "tv.unit",
    "sideboard",
    "console",
    "sofa",
    "refrigerator",
    "range",
    "washer",
    "dryer",
    "dishwasher",
    "cabinet.base",
    "cabinet.tall",
    "vanity",
    "toilet",
    "bidet",
    "basin",
    "filing.cabinet",
    "fireplace",
    "sink.laundry",
];
const FIXED: &[&str] = &[
    "toilet",
    "bidet",
    "urinal",
    "basin",
    "vanity",
    "wardrobe",
    "refrigerator",
    "mirror",
    "painting",
    "picture",
    "towel.rail",
    "switch",
    "receptacle",
    "lamp.wall",
    "cabinet.wall",
    "panel.electrical",
    "water.heater",
];
/// Things that may share their place with others: flat, soft, built in, or thinner than their box.
const THROUGH: &[&str] = &[
    "rug",
    "curtain",
    "person",
    "kitchen.sink",
    "cooktop",
    "tableware",
    "books",
    "vase",
    "umbrella",
    "pool",
    "pergola",
    "carport",
    "fence",
    "basin",
];

struct Look<'a> {
    u: f64,
    unit: &'a Unit,
    out: Vec<Value>,
    touched: Option<&'a BTreeMap<Handle, String>>,
}

impl Look<'_> {
    fn asked(&self, h: Handle) -> bool {
        self.touched.is_none_or(|t| t.contains_key(&h))
    }
    fn say(&mut self, h: Handle, id: &str, message: String, suggestion: impl Into<String>) {
        if self.out.len() >= MOST {
            return;
        }
        let mut v = json!({ "id": id, "message": message, "suggestion": suggestion.into() });
        if let (Some(p), Some(o)) = (self.touched.and_then(|t| t.get(&h)), v.as_object_mut()) {
            o.insert("path".into(), json!(p));
        }
        self.out.push(v);
    }
    /// A length for people.
    fn len(&self, v: f64) -> String {
        let v = super::super::measure::round(v / self.unit.scale, (self.unit.decimals() - 3).max(0));
        if self.unit.name == "drawing" { format!("{v}") } else { format!("{v} {}", self.unit.name) }
    }
}

/// Advice about the objects of `touched`, or about everything.
pub fn about(s: &Session, unit: &Unit, touched: Option<&BTreeMap<Handle, String>>, shown: &dyn Fn(Handle) -> String) -> Vec<Value> {
    let u = per_metre(s);
    let mut l = Look { u, unit, out: Vec::new(), touched };
    if touched.is_some_and(BTreeMap::is_empty) {
        return l.out;
    }
    let list = visible(s);
    let mut things: Vec<Thing> = list.iter().filter_map(|(h, m)| Thing::new(*h, shown(*h), m, u)).collect();
    things.arrange_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x));
    let walls: Vec<(Handle, Wall)> = list
        .iter()
        .filter(|(_, m)| matches!(m.shape, Shape3d::Wall { .. }) && m.category != Category3d::Foundation && plan::upright(&m.placement))
        .map(|(h, m)| {
            let rings = plan::outlines(m).into_iter().map(|(vertices, closed)| Polyline { vertices, closed }.tessellate(0.01 * u)).collect();
            let (lo, hi) = plan::box_of(m);
            (*h, Wall { m: m.clone(), rings, bounds: plan::bounds2(m), lo: lo.z, hi: hi.z })
        })
        .collect();
    sizes(&mut l, &list, shown);
    against_walls(&mut l, &things, &walls, shown);
    letters(&mut l, &list, &walls, shown);
    together(&mut l, &things);
    standing(&mut l, s, &things, &list);
    chairs(&mut l, &things);
    doors(&mut l, &things, &walls, shown);
    rooms(&mut l, &list, &walls, shown);
    stairs(&mut l, s, &list, shown);
    l.out
}

/// Things out of the limits of the library, and lengths nobody would build: the units are wrong.
fn sizes(l: &mut Look, list: &[(Handle, Model3d)], shown: &dyn Fn(Handle) -> String) {
    let u = l.u;
    let (mut told, mut faults) = (0, 0);
    for (h, m) in list.iter().filter(|(h, _)| l.touched.is_none_or(|t| t.contains_key(h))).collect::<Vec<_>>() {
        // It is in the drawing, but no view shows it.
        if let Some(why) = catalogue::fault(m, u) {
            faults += 1;
            if faults <= 3 {
                l.say(
                    *h,
                    &shown(*h),
                    format!("\"{}\" can't be drawn. {why}", shown(*h)),
                    "Give it a size within the limits, or make it from a shape of `objects`.",
                );
            }
            continue;
        }
        let what = match &m.shape {
            Shape3d::Wall { thickness, height, .. } if *thickness > 1.5 * u || *height > 60.0 * u || *height < 0.05 * u => {
                format!("{} thick and {} high", l.len(*thickness), l.len(*height))
            }
            Shape3d::Component { id, params } => {
                let z = catalogue::component_size(id, params);
                if z.x.max(z.y).max(z.z) < 40.0 * u && z.x.max(z.y).max(z.z) > 0.01 * u {
                    continue;
                }
                format!("{} by {}, {} high", l.len(z.x), l.len(z.y), l.len(z.z))
            }
            _ => continue,
        };
        told += 1;
        if told <= 3 {
            l.say(*h, &shown(*h), format!("\"{}\" is {what}.", shown(*h)), "Check `units`: the lengths of the document may be in another unit.");
        }
    }
}

fn against_walls(l: &mut Look, things: &[Thing], walls: &[(Handle, Wall)], shown: &dyn Fn(Handle) -> String) {
    let u = l.u;
    let (edge, near) = (0.03 * u, 1.5 * u);
    for t in things {
        if !l.asked(t.h) || matches!(t.category, Category3d::Site | Category3d::Vegetation) {
            continue;
        }
        let half = Vec2::new(t.half.x - edge, t.half.y - edge);
        let level = |w: &Wall| w.lo < t.hi - edge && w.hi > t.lo + edge;
        let stuck = walls.iter().find(|(_, w)| {
            level(w)
                && w.bounds.intersects(&t.bounds)
                && half.x > 0.0
                && half.y > 0.0
                && !t.is(&["curtain", "switch", "receptacle"])
                && (inside(&w.m, t.middle)
                    || w.rings.iter().any(|r| {
                        (0..r.len()).filter_map(|i| Some((r.get(i)?, r.get((i + 1) % r.len())?))).any(|(a, b)| enters(t.local(*a), t.local(*b), half))
                    }))
        });
        if let Some((h, _)) = stuck {
            let wall = shown(*h);
            l.say(
                t.h,
                &t.id,
                format!("\"{}\" stands inside the wall \"{wall}\".", t.id),
                format!("Move it into the room, or place it with \"wall\": \"{wall}\"."),
            );
            continue;
        }
        if !t.is(BACKED) && !t.is(FIXED) {
            continue;
        }
        let reach = Bounds2::new(t.back(), t.back()).expand(near);
        let face = walls
            .iter()
            .filter(|(_, w)| level(w) && w.bounds.intersects(&reach))
            .filter_map(|(h, w)| building::against(&w.m, t.back()).map(|(_, turn, d)| (*h, turn + std::f64::consts::FRAC_PI_2, d)))
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let fixed = t.is(FIXED);
        match face {
            Some((h, out, gap)) => {
                let along = Vec2::from_angle(out).dot(t.y);
                let loose = if t.is(&["sofa"]) { 0.25 } else { 0.5 };
                let wall = shown(h);
                if along > 0.9 && gap > 0.06 * u && (fixed || gap < loose * u) {
                    let gap = l.len(gap);
                    l.say(
                        t.h,
                        &t.id,
                        format!("The back of \"{}\" is {gap} away from the wall \"{wall}\".", t.id),
                        format!("Place it with \"wall\": \"{wall}\", or leave it if it should stand free."),
                    );
                } else if along < -0.5 && gap < 0.3 * u + 2.0 * t.half.y {
                    l.say(t.h, &t.id, format!("\"{}\" faces the wall \"{wall}\".", t.id), "Turn it round with `facing`.");
                } else if fixed && along <= 0.9 {
                    l.say(t.h, &t.id, format!("The back of \"{}\" is not against a wall.", t.id), format!("Place it with \"wall\": \"{wall}\"."));
                }
            }
            None if fixed && !walls.is_empty() => {
                l.say(t.h, &t.id, format!("\"{}\" needs a wall behind it, and there is none near.", t.id), "Place it with `wall`.");
            }
            None => {}
        }
    }
}

/// Letters nobody can read: they are in a wall and not on it.
fn letters(l: &mut Look, list: &[(Handle, Model3d)], walls: &[(Handle, Wall)], shown: &dyn Fn(Handle) -> String) {
    for (h, m) in list.iter().filter(|(_, m)| plan::upright(&m.placement)) {
        let Shape3d::Text { height, depth, .. } = &m.shape else { continue };
        let p = m.placement.apply(Vec3::new(0.0, depth / 2.0, height / 2.0));
        let within = |w: &Wall| w.lo < p.z && w.hi > p.z && w.bounds.contains(p.xy()) && inside(&w.m, p.xy());
        if let Some((w, _)) = walls.iter().filter(|_| l.asked(*h)).find(|(_, w)| within(w)) {
            let (id, wall) = (shown(*h), shown(*w));
            l.say(*h, &id, format!("The letters \"{id}\" are inside the wall \"{wall}\"."), format!("Place them with \"wall\": \"{wall}\"."));
        }
    }
}

fn together(l: &mut Look, things: &[Thing]) {
    let u = l.u;
    let slack = 0.04 * u;
    let seat = |t: &Thing| t.is(&["chair", "stool", "armchair", "bench"]);
    let table = |t: &Thing| t.is(&["table", "desk", "kitchen.island", "vanity"]);
    // An appliance or a sink in a run of cabinets.
    let run =
        |t: &Thing| t.is(&["cabinet", "kitchen", "cooktop", "oven", "dishwasher", "range", "microwave", "hood", "washer", "dryer", "refrigerator"]);
    for (i, a) in things.iter().enumerate() {
        for b in things.iter().skip(i + 1).take_while(|b| b.bounds.min.x < a.bounds.max.x) {
            if !(l.asked(a.h) || l.asked(b.h)) || !a.bounds.intersects(&b.bounds) || a.lo >= b.hi - slack || b.lo >= a.hi - slack {
                continue;
            }
            if a.is(THROUGH) || b.is(THROUGH) || (seat(a) && table(b)) || (seat(b) && table(a)) || (run(a) && run(b)) {
                continue;
            }
            if matches!(a.category, Category3d::Vegetation) || matches!(b.category, Category3d::Vegetation) {
                continue;
            }
            if depth(&rect(a), &rect(b)) > slack {
                let (t, other) = if l.asked(b.h) { (b, a) } else { (a, b) };
                l.say(t.h, &t.id, format!("\"{}\" stands in the same place as \"{}\".", t.id, other.id), "Move one of them.");
            }
        }
    }
}

fn standing(l: &mut Look, s: &Session, things: &[Thing], list: &[(Handle, Model3d)]) {
    let u = l.u;
    let tol = 0.03 * u;
    let Ok(d) = s.doc() else { return };
    let sc = &d.scene3d;
    let ground = [Some(0.0), Some(sc.ground_level * u), sc.levels.first().map(|x| x.elevation)];
    let tops: Vec<(Bounds2, f64, &Model3d)> = list
        .iter()
        .filter(|(_, m)| {
            m.category != Category3d::Ceiling
                && matches!(
                    m.shape,
                    Shape3d::Slab { .. }
                        | Shape3d::Box { .. }
                        | Shape3d::Extrude { .. }
                        | Shape3d::Cylinder { .. }
                        | Shape3d::Boolean { .. }
                        | Shape3d::Mesh { .. }
                )
        })
        .map(|(_, m)| (plan::bounds2(m), plan::box_of(m).1.z, m))
        .collect();
    for t in things {
        if !l.asked(t.h) {
            continue;
        }
        // Built into cabinets at a height of the owner's choice, let into the ground, or sitting.
        if matches!(t.kind.as_str(), "oven" | "microwave" | "pool" | "person.sitting") {
            continue;
        }
        if catalogue::hangs(&t.kind) || building::usual_height(&t.kind).unwrap_or(0.0) > 0.0 {
            continue;
        }
        let slabs: Vec<f64> = tops
            .iter()
            .filter(|(b, _, m)| b.contains(t.middle) && (!matches!(m.shape, Shape3d::Slab { .. }) || inside(m, t.middle)))
            .map(|(_, z, _)| *z)
            .collect();
        let others = things.iter().filter(|o| o.h != t.h && o.covers(t.middle)).map(|o| o.hi);
        let every: Vec<f64> = slabs.iter().copied().chain(others).chain(ground.iter().flatten().copied()).collect();
        if every.iter().any(|z| (z - t.lo).abs() <= tol) {
            continue;
        }
        let below = every.iter().copied().filter(|z| *z < t.lo).max_by(f64::total_cmp);
        let above = every.iter().copied().filter(|z| *z > t.lo).min_by(f64::total_cmp);
        match (below, above) {
            (_, Some(z)) if z - t.lo < 0.3 * u => {
                let by = l.len(z - t.lo);
                l.say(
                    t.h,
                    &t.id,
                    format!("\"{}\" is sunk {by} into what it stands on.", t.id),
                    "Give `above` (its height over the floor), or leave it out to stand it on the floor.",
                );
            }
            (Some(z), _) => {
                let by = l.len(t.lo - z);
                l.say(
                    t.h,
                    &t.id,
                    format!("\"{}\" floats {by} over what is under it.", t.id),
                    "Leave out `above` to stand it on the floor, or put it `on` another piece.",
                );
            }
            _ => {}
        }
    }
}

fn chairs(l: &mut Look, things: &[Thing]) {
    let u = l.u;
    let tables: Vec<&Thing> = things.iter().filter(|t| t.is(&["table.dining", "table.round", "table.meeting", "desk", "kitchen.island"])).collect();
    for t in things.iter().filter(|t| t.is(&["chair.dining", "chair.office", "stool.bar"])) {
        if !l.asked(t.h) {
            continue;
        }
        let own = t.around.as_ref().and_then(|a| tables.iter().find(|x| x.id.eq_ignore_ascii_case(a)));
        let far = |x: &Thing| x.nearest(t.middle).dist(t.middle);
        let near = tables.iter().filter(|x| (x.lo - t.lo).abs() < 0.5 * u).min_by(|a, b| far(a).total_cmp(&far(b)));
        let Some(table) = own.or(near) else { continue };
        let gap = far(table);
        if gap > 1.2 * u {
            if own.is_some() {
                l.say(
                    t.h,
                    &t.id,
                    format!("\"{}\" is far from its table \"{}\".", t.id, table.id),
                    format!("Send its group again with \"around\": \"{}\".", table.id),
                );
            }
            continue;
        }
        let to = table.nearest(t.middle) - t.middle;
        let to = if to.len() > 0.02 * u { to } else { table.middle - t.middle };
        if to.len() > 1e-9 && to.normalized().dot(t.y) < 0.5 {
            l.say(
                t.h,
                &t.id,
                format!("\"{}\" does not face the table \"{}\".", t.id, table.id),
                format!("Turn it with `facing`, or place chairs with \"around\": \"{}\".", table.id),
            );
        }
    }
}

/// The free places on both sides of an opening people walk through: rectangles.
fn passage(w: &Model3d, o: &bidcad_doc::Opening3d, u: f64) -> Option<[Rect; 2]> {
    let Shape3d::Wall { path, closed, thickness, side, .. } = &w.shape else { return None };
    let (p, dir) = WallPath::new(path, *closed).at(o.offset + o.width / 2.0)?;
    let (l, r) = faces(*side, *thickness);
    let turn = |v: Vec2| w.placement.apply(v.to3(0.0)).xy();
    let (x, y) = (turn(dir) - turn(Vec2::ZERO), turn(dir.perp()) - turn(Vec2::ZERO));
    let leaf = match o.kind {
        OpeningKind::Door => o.width,
        OpeningKind::PivotDoor => o.width * 0.85,
        OpeningKind::DoubleDoor => o.width / 2.0,
        _ => 0.0,
    };
    let zone = |left: bool| {
        let deep = if leaf > 0.0 && o.swing_right != left { leaf.max(0.6 * u) } else { 0.6 * u };
        let at = if left { l + deep / 2.0 } else { r - deep / 2.0 };
        (turn(p + dir.perp() * at), x, y, Vec2::new(o.width / 2.0, deep / 2.0))
    };
    Some([zone(true), zone(false)])
}

fn walks(o: &bidcad_doc::Opening3d, u: f64) -> bool {
    match o.kind {
        OpeningKind::Hole => o.sill < 0.1 * u && o.height > 1.5 * u && o.width > 0.5 * u,
        k => k.is_door(),
    }
}

fn doors(l: &mut Look, things: &[Thing], walls: &[(Handle, Wall)], shown: &dyn Fn(Handle) -> String) {
    let u = l.u;
    let slack = 0.06 * u;
    for (h, w) in walls {
        let Shape3d::Wall { openings, .. } = &w.m.shape else { continue };
        for o in openings.iter().filter(|o| walks(o, u)) {
            let Some(zones) = passage(&w.m, o, u) else { continue };
            let (lo, hi) = (w.lo + o.sill, w.lo + o.sill + o.height);
            for t in things {
                if !(l.asked(*h) || l.asked(t.h)) || t.lo >= hi - slack || t.hi <= lo + slack || t.is(&["rug", "curtain", "person"]) {
                    continue;
                }
                if o.kind == OpeningKind::GarageDoor && t.category == Category3d::Vehicle {
                    continue;
                }
                let r = rect(t);
                if zones.iter().any(|z| depth(z, &r) > slack) {
                    let name = if o.mark.is_empty() {
                        format!("the {} of the wall \"{}\"", super::super::check::opening_name(o), shown(*h))
                    } else {
                        format!("\"{}\"", o.mark)
                    };
                    let who = if l.asked(t.h) { (t.h, t.id.clone()) } else { (*h, shown(*h)) };
                    l.say(
                        who.0,
                        &who.1,
                        format!("\"{}\" is in the way of {name}.", t.id),
                        "Move it, move the door along its wall, or change the side it opens to.",
                    );
                }
            }
        }
    }
}

fn rooms(l: &mut Look, list: &[(Handle, Model3d)], walls: &[(Handle, Wall)], shown: &dyn Fn(Handle) -> String) {
    let u = l.u;
    for (h, m) in list {
        if m.category != Category3d::Floor || !m.info.contains_key(super::entry::AREA) || !l.asked(*h) {
            continue;
        }
        let z = m.origin().z;
        let b = plan::bounds2(m).expand(0.3 * u);
        let door = walls.iter().filter(|(_, w)| w.bounds.intersects(&b) && w.lo < z + 0.3 * u && w.hi > z + u).any(|(_, w)| {
            let Shape3d::Wall { openings, .. } = &w.m.shape else { return false };
            openings.iter().filter(|o| walks(o, u)).filter_map(|o| passage(&w.m, o, u)).flatten().any(|zone| inside(m, zone.0))
        });
        // A stair may be the way in.
        let stair = || {
            list.iter().any(|(_, x)| {
                let (lo, hi) = plan::box_of(x);
                matches!(x.shape, Shape3d::Stair { .. })
                    && plan::bounds2(x).intersects(&b)
                    && ((lo.z - z).abs() < 0.3 * u || (hi.z - z).abs() < 1.5 * u)
            })
        };
        if !door && !stair() {
            let id = m.info.get(super::entry::OF).cloned().unwrap_or_else(|| shown(*h));
            let name = m.info.get("room").map(|n| format!(" ({n})")).unwrap_or_default();
            l.say(*h, &id, format!("The room \"{id}\"{name} has no door."), "Add a door to one of its walls.");
        }
    }
}

fn stairs(l: &mut Look, s: &Session, list: &[(Handle, Model3d)], shown: &dyn Fn(Handle) -> String) {
    let u = l.u;
    let Ok(d) = s.doc() else { return };
    let levels = &d.scene3d.levels;
    for (h, m) in list {
        let Shape3d::Stair { height, .. } = &m.shape else { continue };
        if !l.asked(*h) {
            continue;
        }
        let id = shown(*h);
        let (from, to) = (m.origin().z, m.origin().z + height);
        let tol = 0.02 * u;
        let lands = |z: f64| (z - to).abs() <= tol;
        let floors = || {
            let near = plan::bounds2(m).expand(u);
            list.iter().filter(move |(_, x)| {
                matches!(x.shape, Shape3d::Slab { .. }) && x.category != Category3d::Ceiling && plan::bounds2(x).intersects(&near)
            })
        };
        if !levels.iter().any(|x| lands(x.elevation)) && !floors().any(|(_, x)| lands(x.origin().z)) {
            match levels.iter().find(|x| x.elevation > from + 0.5 * u) {
                Some(n) => {
                    let (climbs, needs) = (l.len(*height), l.len(n.elevation - from));
                    l.say(
                        *h,
                        &id,
                        format!("The stair \"{id}\" climbs {climbs}, and \"{}\" is {needs} over its foot.", n.name),
                        "Leave out `height` to reach the next level.",
                    );
                }
                None => l.say(
                    *h,
                    &id,
                    format!("The stair \"{id}\" leads to no level."),
                    "Add the level above in `levels`, or give the stair another `height`.",
                ),
            }
        }
        // The upper half needs room over the head.
        let b = plan::bounds2(m);
        let middle = (b.min + b.max) * 0.5;
        if let Some((f, _)) = floors().find(|(_, x)| lands(x.origin().z) && inside(x, middle)) {
            l.say(
                *h,
                &id,
                format!("The floor \"{}\" has no hole where the stair \"{id}\" comes up.", shown(*f)),
                format!("Send that room again with \"holes\": [\"{id}\"]."),
            );
        }
    }
}
