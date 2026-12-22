//! The recognition from end to end: walls, rooms, contents, storeys and the report.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{Category3d, Drawing, Level3d, OpeningKind, Profile3d, RoofKind, Scene3d, Shape3d};
use bidcad_geom::{Bounds2, PolyVertex, Vec2, Vec3, point_in_polygon};

use super::{
    FoundPlan, FoundRoom, LayerRole, LeftOut, MAX_OBJECTS, PlanChoice, PlanObject, PlanOptions, PlanReport, PlanResult, RoofChoice, RoomKind, Work,
    bands::{self, Band, Face, Search, connected},
    carrier::Carrier,
    emit::{self, Made, Place},
    flatten::{self, Sheet, Tag},
    furnish::{self, Item, Setting},
    graph::{self, Rooms},
    lights,
    openings::{self, Around, LINTEL, Schedule},
    poly,
    rims::{self, Rim},
    services, site, symbols, views,
    walls::{self, End, GapId, Open, Piece, Run, Wall},
    words,
};

/// Finish laid on the structural floor.
const FINISH: f64 = 0.02;
const CEILING: f64 = 0.012;
/// Lower ones are left out.
const LEAST_PARAPET: f64 = 0.02;
/// What covers a parapet: how far it reaches over on each side, its height, its material.
const COPING: (f64, f64, &str) = (0.03, 0.04, "aluminium");
/// Widest gap that can be a garage door.
const GARAGE_GAP: f64 = 6.0;
/// Most objects listed as left out.
const MAX_LEFT: usize = 300;

/// A room's name and use, from the texts in it.
#[derive(Clone, Debug, Default)]
struct Label {
    name: String,
    kind: Option<RoomKind>,
    written: Option<f64>,
    /// The texts of the name.
    src: Vec<u32>,
}

/// Most lines around a room that stand for it when no text names it.
const MAX_SIGNS: usize = 12;

/// What tells a room from the others whatever else is drawn: the texts that name it, or some of
/// the lines around it.
fn signs(rooms: &Rooms, walls: &[Wall], labels: &[Label], room: usize) -> Vec<u32> {
    if let Some(l) = labels.get(room).filter(|l| !l.src.is_empty()) {
        return l.src.clone();
    }
    let mut src: Vec<u32> = rooms.walls_of(room).into_iter().filter_map(|w| walls.get(w)).flat_map(|w| w.src.iter().copied()).collect();
    src.sort_unstable();
    src.dedup();
    src.truncate(MAX_SIGNS);
    src
}

/// A plan on the sheet.
#[derive(Clone, Debug, Default)]
struct Plan {
    bounds: Bounds2,
    walls: Vec<usize>,
    title: String,
    storey: Option<(i32, bool)>,
    /// Titled as an elevation, a section or a roof plan.
    other: bool,
    area: f64,
    level: Option<usize>,
    moved: Vec2,
}

pub(super) fn run(d: &Drawing, o: &PlanOptions) -> PlanResult {
    let mut work = Work::new();
    let mut sheet = flatten::read(d, o, &mut work);
    let mut report = PlanReport { metres_per_unit: sheet.mpu, warnings: std::mem::take(&mut sheet.notes), ..PlanReport::default() };
    let found = wall_pieces(&mut sheet, o, &mut work, &mut report);
    let mut runs = walls::runs(found.bands, &mut work);
    let hints = openings::hints(&sheet, &runs, &mut work);
    let (mut opens, lost) = walls::place(&runs, &hints.list, &mut work);
    let lost = door_walls(&mut runs, &mut opens, &hints.list, lost);
    let (mut walls, rooms) = network(&sheet, &runs, &opens, o, &mut work);
    openings::marks(&sheet, &mut walls, &mut work);

    let mut plans = plans(&sheet, &walls, &rooms, &mut work);
    choose(&mut plans, &o.plans, &sheet, &mut report);
    stack(&mut plans, &walls, &mut work);
    let storey = if o.height_from_levels { storey_height(&sheet, &rooms, &plans, &mut report) } else { None };
    let o = &PlanOptions { wall_height: storey.map_or(o.wall_height, |h| h - o.slab_thickness), ..o.clone() };
    let reach: Vec<(Bounds2, f64)> = plans.iter().map(|p| (p.bounds, (0.9 * p.bounds.width().max(p.bounds.height())).clamp(6.0, 25.0))).collect();
    let plan_of = |p: Vec2| -> Option<usize> {
        reach
            .iter()
            .enumerate()
            .map(|(i, (b, r))| (outside_by(b, p), i, *r))
            .filter(|(away, _, r)| away <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i, _)| i)
    };
    let inside = |p: Vec2| plan_of(p).and_then(|i| plans.get(i)).is_some_and(|p| p.level.is_some());

    let labels = labels(&sheet, &rooms, &mut work);
    let mut taken: BTreeSet<u32> = walls.iter().flat_map(|w| w.src.iter().chain(w.opens.iter().flat_map(|o| &o.src))).copied().collect();
    taken.extend(hints.list.iter().flat_map(|h| &h.src));
    let set = Setting {
        sheet: &sheet,
        rooms: &rooms,
        walls: &walls,
        used: &hints.symbols,
        taken: &taken,
        inside: &inside,
        kinds: labels.iter().map(|l| l.kind).collect(),
    };
    let mut things =
        if o.furniture { furnish::furnish(&set, &mut work) } else { furnish::Furnished { kinds: set.kinds.clone(), ..Default::default() } };
    let kinds = things.kinds.clone();
    let regions = if o.site || walls.iter().any(|w| !w.opens.is_empty()) { site::regions(&sheet, &rooms, &inside, &mut work) } else { Vec::new() };
    let defaults = settle_openings(&sheet, &mut walls, &rooms, &kinds, &things.items, &regions, o);
    furnish::mirrors(&mut things.items, &walls);

    let mut made: Vec<Made> = Vec::new();
    let level_of = |p: Vec2| plan_of(p).and_then(|i| plans.get(i)).and_then(|p| p.level);
    let wall_level = |i: usize| plans.iter().find(|p| p.walls.contains(&i)).and_then(|p| p.level);
    let paths: Vec<(usize, walls::Path)> = walls::paths(&walls).into_iter().filter_map(|p| Some((wall_level(*p.walls.first()?)?, p))).collect();
    let slabs = slabs(&plans, &rooms, &walls, &paths, o);
    for (level, p) in &paths {
        let over = slabs.iter().filter(|s| s.under == Some(*level)).filter_map(|s| Some((s, s.rim.as_ref()?)));
        let pieces = over.map(|(s, r)| (s, r.pieces(p, &walls))).find(|(_, p)| p.iter().any(|p| p.1));
        let (rise, pieces) = pieces.map_or((0.0, vec![(p.clone(), false)]), |(s, p)| (s.rise, p));
        for (p, up) in pieces {
            made.extend(emit::wall(&p, &walls, if up { rise } else { 0.0 }, o).map(|m| m.on(Some(*level))));
        }
    }
    let count_levels = plans.iter().filter_map(|p| p.level).max().map_or(0, |l| l + 1);
    let rise = o.wall_height + o.slab_thickness;
    let stairs = site::stairs(&sheet, &things.others, rise, &inside, &mut work);
    let mut holes: BTreeMap<usize, Vec<Vec<Vec2>>> = BTreeMap::new();
    let placed: Vec<Option<(usize, Vec<Vec2>)>> = stairs
        .iter()
        .map(|s| {
            let level = level_of(s.at)?;
            let from = plans.iter().find(|p| p.level == Some(level)).map(|p| p.moved).unwrap_or_default();
            Some((level, s.hole.iter().map(|p| *p + from).collect()))
        })
        .collect();
    let covers = |hole: &[Vec2], p: Vec2| bidcad_geom::point_in_polygon(hole, p);
    for (s, at) in stairs.iter().zip(&placed) {
        let Some((level, hole)) = at else { continue };
        // The plan of the last storey shows the stairs that arrive there, not new ones.
        let middle = Bounds2::from_points(hole.iter().copied()).center();
        if *level > 0 && level + 1 == count_levels && placed.iter().flatten().any(|(l, below)| l + 1 == *level && covers(below, middle)) {
            continue;
        }
        holes.entry(*level).or_default().push(hole.clone());
        made.extend(s.made.iter().cloned().map(|m| m.on(Some(*level))));
    }
    if !stairs.is_empty() && count_levels < 2 {
        report.assumptions.push(format!("The stairs climb {rise:.2} m, one storey, although no plan of the storey above was found."));
    }
    let signs: Vec<Vec<u32>> = (0..rooms.faces.len()).map(|i| signs(&rooms, &walls, &labels, i)).collect();
    shell(&plans, &rooms, &kinds, &labels, &signs, &slabs, &holes, o, &mut made, &mut report);
    made.extend(site::columns(&sheet, &things.others, o, &inside).into_iter().map(|m| {
        let l = at_of(&m).and_then(level_of);
        m.on(l)
    }));
    made.extend(site::railings(&sheet, &inside).into_iter().map(|m| {
        let l = at_of(&m).and_then(level_of);
        m.on(l)
    }));
    let mut paved: Vec<Vec<Vec2>> = Vec::new();
    if o.site {
        let mut garages = Vec::new();
        for (i, w) in walls.iter().enumerate() {
            for q in w.opens.iter().filter(|q| q.kind == OpeningKind::GarageDoor) {
                let s = (q.s0 + q.s1) / 2.0;
                let out = match rooms.beside(i, s) {
                    (Some(_), None) => -w.c.tangent(s).perp(),
                    (None, Some(_)) => w.c.tangent(s).perp(),
                    _ => continue,
                };
                garages.push(site::Mouth { at: w.c.at(s) + out * (w.t / 2.0), out, w: (q.s1 - q.s0).abs() });
            }
        }
        let out = site::outside(&sheet, &rooms, &regions, &things.others, garages, o, &inside);
        paved = out.paved;
        made.extend(out.made.into_iter().map(|m| {
            let l = at_of(&m).and_then(level_of).filter(|l| *l > 0);
            m.on(l)
        }));
        things.items.extend(out.items);
    } else {
        things.items.retain(|i| rooms.at(i.center()).is_some());
    }
    if o.services {
        let (runs, note) = services::runs(&sheet, o, &inside, &mut work);
        made.extend(runs.into_iter().map(|m| {
            let l = at_of(&m).and_then(level_of);
            m.on(l)
        }));
        report.assumptions.extend(note);
    }
    lamps(&sheet, &rooms, &kinds, &signs, &mut things, &plans, &plan_of, o, &inside, &mut report);
    for i in &mut things.items {
        let c = i.center();
        if matches!(i.id, "diffuser.supply" | "grille.return" | "fan.exhaust" | "smoke.alarm") {
            i.z = o.wall_height - 0.05;
        }
        if i.z == 0.0 && !rooms.indoors(c) && level_of(c).is_none_or(|l| l == 0) {
            i.z = site::ground(&regions, &paved, c);
        }
        // Benches with a back are for the garden.
        if i.id == "bench.outdoor" && rooms.indoors(c) {
            i.id = "bench";
        }
        let level = level_of(c);
        made.extend(emit::item(i, symbols::plural(i.id)).map(|m| m.on(level)));
    }
    let mut camera = None;
    if o.cameras {
        let first = made.len();
        let sun = Scene3d::default().sun_azimuth;
        let north = site::north(&things.others).unwrap_or(std::f64::consts::FRAC_PI_2);
        let flat = |m: &Made| match (&m.shape, &m.place) {
            (Shape3d::Wall { path, thickness, height, .. }, Place::Stand { at, .. }) if m.name == "Garden wall" => {
                let (a, b) = (path.first()?.p + at.xy(), path.last()?.p + at.xy());
                let side = (b - a).normalized().perp() * (thickness / 2.0);
                Some((vec![a - side, b - side, b + side, a + side], at.z + height))
            }
            _ => None,
        };
        let ground = views::Ground {
            walls: &walls,
            rooms: &rooms,
            kinds: &kinds,
            items: &things.items,
            fences: made.iter().filter_map(flat).collect(),
            outdoors: regions.iter().filter(|r| r.shown_from_outside()).map(|r| r.poly.clone()).collect(),
            height: o.wall_height,
            ceiling: o.wall_height,
            door_open: o.door_open,
            sun: Vec2::from_angle(north - sun),
        };
        cameras(&plans, &ground, &labels, &signs, &mut made, &plan_of);
        camera = (made.len() > first).then_some(first);
    }

    // Out into the drawing's units.
    let floor = |l: usize| (l as f64 - ground_storey(&plans) as f64) * rise;
    let mut objects: Vec<PlanObject> = Vec::new();
    let mut active = None;
    for (k, m) in made.into_iter().enumerate() {
        if objects.len() >= MAX_OBJECTS {
            report.warnings.push(format!("More than {MAX_OBJECTS} objects were recognised; the rest was left out. Convert the plan in parts."));
            break;
        }
        let level = m.level;
        let moved = plans.iter().find(|p| p.level.is_some() && p.level == level).map(|p| p.moved).unwrap_or_default();
        count(&mut report, &m);
        if let Some(x) = emit::object(m, &sheet, level.map_or(0.0, floor), moved, level) {
            if Some(k) == camera {
                active = Some(objects.len());
            }
            objects.push(x);
        }
    }
    number(&mut objects);
    report.doubtful = objects.iter().filter(|x| x.model.info.contains_key("confidence")).count();
    let north = site::north(&things.others);
    let levels = levels(&plans, o, &sheet, count_levels, floor);
    say(
        &sheet,
        &plans,
        &walls,
        &rooms,
        &kinds,
        &labels,
        defaults,
        o,
        &found.faces,
        &hints.list,
        &lost,
        &things.left,
        &level_of,
        &work,
        storey,
        &mut report,
    );
    PlanResult {
        objects,
        levels,
        scene: super::PlanScene { north, ground_level: if o.site { site::GROUND } else { 0.0 }, sun: o.sun, camera: active },
        report,
    }
}

fn at_of(m: &Made) -> Option<Vec2> {
    match m.place {
        Place::Stand { at, .. } | Place::Look { at, .. } => Some(at.xy()),
    }
}

/// How far a point is outside a box.
fn outside_by(b: &Bounds2, p: Vec2) -> f64 {
    let x = (b.min.x - p.x).max(p.x - b.max.x).max(0.0);
    let y = (b.min.y - p.y).max(p.y - b.max.y).max(0.0);
    x.hypot(y)
}

/// Wall pieces from the wall layers, or, in a drawing without them, from the layer whose lines
/// pair up like walls.
fn wall_pieces(s: &mut Sheet, o: &PlanOptions, work: &mut Work, report: &mut PlanReport) -> bands::Found {
    let walls: Vec<u32> = (0..s.layers.len() as u32).filter(|i| s.role(Tag { layer: *i, src: 0 }) == LayerRole::Wall).collect();
    let used =
        |i: u32| s.lines.iter().any(|l| l.tag.layer == i) || s.wides.iter().any(|w| w.tag.layer == i) || s.arcs.iter().any(|a| a.tag.layer == i);
    if walls.iter().any(|i| used(*i)) {
        let pick = |t: Tag| walls.contains(&t.layer);
        let f = bands::search(s, &Search { pick: &pick, range: o.wall_thickness, single: Some(o.centre_line_thickness) }, work);
        if f.single.is_none() {
            return f;
        }
        // Single lines: each layer may name its own thickness.
        let mut all = bands::Found { single: f.single, total: f.total, ..bands::Found::default() };
        let mut said = Vec::new();
        for i in walls {
            let named = words::thickness_in_name(s.layer_name(Tag { layer: i, src: 0 }));
            let t = named.unwrap_or(o.centre_line_thickness);
            let pick = |t: Tag| t.layer == i;
            let g = bands::search(s, &Search { pick: &pick, range: o.wall_thickness, single: Some(t) }, work);
            if g.single.is_some() {
                said.push(format!("{} m on layer {}", (t * 1000.0).round() / 1000.0, s.layer_name(Tag { layer: i, src: 0 })));
            }
            all.bands.extend(g.bands);
            all.faces.extend(g.faces);
        }
        said.dedup();
        report.assumptions.push(format!("Walls are drawn as single lines; their thickness was taken as {}.", said.join(", ")));
        return all;
    }
    // No layer is called a wall: look for one that is drawn like walls.
    let unknown: Vec<u32> =
        (0..s.layers.len() as u32).filter(|i| s.role(Tag { layer: *i, src: 0 }) == LayerRole::Unknown && used(*i)).take(60).collect();
    let mut best: Vec<(f64, u32)> = Vec::new();
    for i in &unknown {
        let pick = |t: Tag| t.layer == *i;
        let f = bands::search(s, &Search { pick: &pick, range: o.wall_thickness, single: None }, work);
        let kept = strict(f.bands);
        let l: f64 = kept.iter().map(Band::len).sum();
        if l > 6.0 {
            best.push((l * (l * 2.0 / f.total.max(1.0)).min(1.0), *i));
        }
    }
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    let top = best.first().map_or(0.0, |b| b.0);
    let chosen: Vec<u32> = best.iter().filter(|b| b.0 > 0.3 * top).map(|b| b.1).collect();
    let names = |l: &[u32]| l.iter().map(|i| s.layer_name(Tag { layer: *i, src: 0 }).to_string()).collect::<Vec<_>>().join(", ");
    if !chosen.is_empty() {
        let pick = |t: Tag| chosen.contains(&t.layer);
        let mut f = bands::search(s, &Search { pick: &pick, range: o.wall_thickness, single: None }, work);
        f.bands = strict(f.bands);
        f.faces.clear();
        report.assumptions.push(format!(
            "No layer is named after walls, so the walls were found by their shape on layer {}. A layer rule makes this certain.",
            names(&chosen)
        ));
        return f;
    }
    // Single lines on a layer of their own.
    if let [one] = unknown.as_slice()
        && s.lines.iter().filter(|l| l.tag.layer == *one).count() < 2_000
    {
        let one = *one;
        let pick = |t: Tag| t.layer == one;
        let mut f = bands::search(s, &Search { pick: &pick, range: o.wall_thickness, single: Some(o.centre_line_thickness) }, work);
        if f.single.is_some() {
            f.bands = strict(f.bands);
            report.assumptions.push(format!(
                "Walls were taken from the single lines on layer {}, {} m thick.",
                names(&[one]),
                o.centre_line_thickness
            ));
            return f;
        }
    }
    bands::Found::default()
}

/// Of pieces found among lines of every sort, keep those of the building's usual thicknesses that
/// hang together.
fn strict(bands: Vec<Band>) -> Vec<Band> {
    let mut hist: BTreeMap<i64, f64> = BTreeMap::new();
    for b in &bands {
        *hist.entry((b.t / 0.01).round() as i64).or_default() += b.len();
    }
    let around = |t: f64| -> f64 {
        let k = (t / 0.01).round() as i64;
        hist.range(k - 1..=k + 1).map(|x| x.1).sum()
    };
    let top = bands.iter().map(|b| around(b.t)).fold(0.0, f64::max);
    let kept: Vec<Band> = bands.into_iter().filter(|b| around(b.t) >= 0.12 * top && b.t >= 0.06).take(3_000).collect();
    let mut pairs = Vec::new();
    let ends: Vec<[Vec2; 2]> = kept.iter().map(|b| [b.c.at(b.s0), b.c.at(b.s1)]).collect();
    for (i, a) in kept.iter().enumerate() {
        for (j, b) in kept.iter().enumerate().skip(i + 1) {
            let (Some(p), Some(q)) = (ends.get(i), ends.get(j)) else { continue };
            let touch = |x: &Band, e: &[Vec2; 2]| {
                e.iter().any(|p| {
                    let s = x.c.param(*p);
                    let side = x.c.side(*p).abs();
                    let line = side < 0.03 && s > x.s0 - 2.2 && s < x.s1 + 2.2;
                    line || side < 0.5 * (a.t + b.t) + 0.2 && s > x.s0 - 0.5 && s < x.s1 + 0.5
                })
            };
            if touch(a, q) || touch(b, p) {
                pairs.push((i, j));
            }
        }
    }
    let groups = connected(kept.len(), &pairs);
    let length = |g: &[usize]| g.iter().filter_map(|i| kept.get(*i)).map(Band::len).sum::<f64>();
    let most = groups.iter().map(|g| length(g)).fold(0.0, f64::max);
    let ok: BTreeSet<usize> = groups.iter().filter(|g| length(g) >= (0.3 * most).max(3.0)).flatten().copied().collect();
    kept.into_iter().enumerate().filter(|(i, _)| ok.contains(i)).map(|(_, b)| b).collect()
}

/// A door drawn between two walls that meet at its sides, without a piece of wall in line with
/// it: the door gets a short wall of its own. Returns the hints that still have no wall.
fn door_walls(runs: &mut Vec<Run>, opens: &mut Vec<Vec<Open>>, hints: &[openings::Hint], lost: Vec<usize>) -> Vec<usize> {
    let mut left = Vec::new();
    let base: Vec<Run> = runs.clone();
    for k in lost {
        let made = hints.get(k).filter(|h| h.firm && h.kind != OpeningKind::Window).and_then(|h| {
            h.spots.iter().find_map(|s| {
                let d = (s.b - s.a).normalized();
                let near = |p: Vec2| {
                    base.iter().find(|r| {
                        let v = r.c.param(p);
                        r.c.side(p).abs() < r.t / 2.0 + 0.3
                            && r.c.tangent(v).cross(d).abs() > 0.6
                            && r.pieces.iter().any(|q| v > q.s0 - 0.3 && v < q.s1 + 0.3)
                    })
                };
                let (a, b) = (near(s.a)?, near(s.b)?);
                // The leaf hangs at the face of the wall it swings from.
                let t = a.t.min(b.t);
                let shift = s.swing.map_or(Vec2::ZERO, |v| v * (-t / 2.0));
                let len = s.a.dist(s.b);
                let run = Run { c: Carrier::Line { o: s.a + shift, d }, t, pieces: vec![Piece { s0: 0.0, s1: len, src: h.src.clone() }] };
                let open = Open {
                    kind: h.kind,
                    s0: 0.0,
                    s1: len,
                    hinge: s.hinge,
                    swing: s.swing,
                    sill: h.sill,
                    head: h.head,
                    mark: h.mark.clone(),
                    src: h.src.clone(),
                    doubt: h.doubt,
                    gap: None,
                };
                Some((run, open))
            })
        });
        match made {
            Some((r, x)) => {
                runs.push(r);
                opens.push(vec![x]);
            }
            None => left.push(k),
        }
    }
    left
}

/// Walls and rooms, deciding which plain gaps are passages: a gap is one when it parts two
/// different rooms.
fn network(s: &Sheet, runs: &[Run], opens: &[Vec<Open>], o: &PlanOptions, work: &mut Work) -> (Vec<Wall>, Rooms) {
    let widest = o.max_gap.max(GARAGE_GAP);
    let (first, gaps) = walls::build(runs, opens, &BTreeSet::new(), &[], widest, work);
    let mut close: BTreeSet<GapId> = gaps.iter().map(|g| g.0).collect();
    let mut extend = extensions(&first, widest, work);
    let mut out = (Vec::new(), Rooms::default());
    for _ in 0..6 {
        let (walls, _) = walls::build(runs, opens, &close, &extend, widest, work);
        let rooms = graph::rooms(&walls, work);
        let labels = labels(s, &rooms, work);
        let mut drop: BTreeSet<GapId> = BTreeSet::new();
        for (i, w) in walls.iter().enumerate() {
            for x in &w.opens {
                let Some(id) = x.gap else { continue };
                if !passage(x.s1 - x.s0, id, rooms.beside(i, (x.s0 + x.s1) / 2.0), &rooms, &labels, &walls, o) {
                    drop.insert(id);
                }
            }
        }
        out = (walls, rooms);
        if drop.is_empty() {
            return out;
        }
        close.retain(|g| !drop.contains(g));
        extend.retain(|g| !drop.contains(&g.0));
    }
    out
}

/// Free wall ends that point at another wall across a gap.
fn extensions(walls: &[Wall], widest: f64, work: &mut Work) -> Vec<(GapId, f64)> {
    let mut out = Vec::new();
    for (i, w) in walls.iter().enumerate() {
        for e in 0..2 {
            if w.ends.get(e) != Some(&End::Free) || matches!(w.c, Carrier::Arc { .. }) {
                continue;
            }
            let (end, sign) = if e == 0 { (w.lo, -1.0) } else { (w.hi, 1.0) };
            let mut best: Option<f64> = None;
            for (j, q) in walls.iter().enumerate() {
                if i == j || !work.take(1) {
                    continue;
                }
                for (s, v) in w.c.cross(&q.c) {
                    let away = sign * (s - end) - q.t / 2.0;
                    if away > 0.4 && away < widest && v > q.lo - 0.1 && v < q.hi + 0.1 && best.is_none_or(|b| away < b) {
                        best = Some(away);
                    }
                }
            }
            // Two ends that look at each other are one gap, already known.
            if let Some(away) = best {
                let id = GapId { run: w.run, piece: if e == 0 { w.first_piece } else { w.last_piece }, at: if e == 0 { 0 } else { 1 } };
                out.push((id, end + sign * away));
            }
        }
    }
    out
}

fn passage(width: f64, id: GapId, sides: (Option<usize>, Option<usize>), rooms: &Rooms, labels: &[Label], walls: &[Wall], o: &PlanOptions) -> bool {
    let named = |i: usize| labels.get(i).filter(|l| !l.name.is_empty() || l.kind.is_some());
    let area = |i: usize| rooms.faces.get(i).map_or(0.0, |f| f.area);
    match sides {
        (Some(a), Some(b)) if a != b => {
            if width > o.max_gap {
                return false;
            }
            let both = named(a).zip(named(b));
            let extended = id.at != 2;
            both.is_some_and(|(p, q)| p.name != q.name || p.kind != q.kind)
                || (width <= LINTEL && area(a).min(area(b)) > if extended { 2.5 } else { 1.2 })
        }
        (Some(a), None) | (None, Some(a)) => {
            let garage = labels.get(a).is_some_and(|l| l.kind == Some(RoomKind::Garage));
            if width > if garage { GARAGE_GAP } else { o.max_gap } || id.at != 2 && named(a).is_none() {
                return false;
            }
            if let Some(l) = named(a) {
                return l.kind.is_none_or(|k| !k.outdoors());
            }
            // An unnamed pocket with a door of its own behind it is a porch.
            let porch = area(a) < 6.0
                && walls.iter().enumerate().any(|(i, w)| {
                    w.opens.iter().any(|x| {
                        let (l, r) = rooms.beside(i, (x.s0 + x.s1) / 2.0);
                        openings::is_door(x.kind) && (l == Some(a) || r == Some(a)) && l.is_some() && r.is_some()
                    })
                });
            width <= LINTEL && area(a) > 2.0 && !porch
        }
        _ => false,
    }
}

/// Names, uses and written areas of the rooms.
fn labels(s: &Sheet, rooms: &Rooms, work: &mut Work) -> Vec<Label> {
    let mut texts: Vec<Vec<&flatten::TextP>> = vec![Vec::new(); rooms.faces.len()];
    for t in &s.texts {
        if t.value.trim().is_empty() || t.value.len() > 120 || !work.take(rooms.faces.len() as u64) {
            continue;
        }
        if let Some(l) = rooms.at(t.p).and_then(|i| texts.get_mut(i)) {
            l.push(t);
        }
    }
    texts
        .into_iter()
        .map(|mut list| {
            list.sort_by(|a, b| b.p.y.total_cmp(&a.p.y).then(a.p.x.total_cmp(&b.p.x)));
            let mut l = Label { written: list.iter().find_map(|t| words::area_text(&t.value)), ..Label::default() };
            // An enclosed room is rarely a garden: a label for indoors comes first, then the
            // larger text.
            let known: Vec<(&flatten::TextP, RoomKind)> = list
                .iter()
                .filter(|t| !matches!(s.role(t.tag), LayerRole::Furniture | LayerRole::Fixture))
                .filter_map(|t| Some((*t, words::room_kind(&t.value)?)))
                .collect();
            let plain = |t: &flatten::TextP| {
                t.value.lines().map(str::trim).filter(|x| !x.is_empty() && words::area_text(x).is_none()).collect::<Vec<_>>().join(" ")
            };
            let best = known
                .iter()
                .rev()
                .max_by(|a, b| b.1.outdoors().cmp(&a.1.outdoors()).then((a.0.h * 100.0).round().total_cmp(&(b.0.h * 100.0).round())));
            if let Some((first, kind)) = best {
                let mut names: Vec<String> = Vec::new();
                for (t, k) in &known {
                    let n = plain(t);
                    let beside =
                        t.p.dist(first.p) < 6.0 * first.h.max(0.1) && (t.h - first.h).abs() < 0.3 * first.h && k.outdoors() == kind.outdoors();
                    // The same name again, on another layer.
                    if !names.contains(&n) && (beside || std::ptr::eq(*t, *first)) {
                        names.push(n);
                        l.src.push(t.tag.src);
                    }
                }
                l.name = names.join(" ");
                l.kind = Some(*kind);
                return l;
            }
            // A name in words that are not known: the largest text.
            let text = list
                .iter()
                .filter(|t| {
                    let v = t.value.trim();
                    v.chars().filter(|c| c.is_alphabetic()).count() >= 4
                        && !words::is_mark(v)
                        && words::area_text(v).is_none()
                        && words::elevation_text(v).is_none()
                        && matches!(s.role(t.tag), LayerRole::Unknown | LayerRole::Annotation)
                })
                .max_by(|a, b| a.h.total_cmp(&b.h));
            if let Some(t) = text {
                l.name = plain(t);
                l.src = vec![t.tag.src];
            }
            l
        })
        .collect()
}

/// The separate plans of the sheet.
fn plans(s: &Sheet, walls: &[Wall], rooms: &Rooms, work: &mut Work) -> Vec<Plan> {
    let boxes: Vec<Bounds2> = walls
        .iter()
        .map(|w| {
            let mut p = Vec::new();
            for side in [0.5, -0.5] {
                w.c.offset(side * w.t).trace(w.solid[0], w.solid[1], &mut p);
            }
            Bounds2::from_points(p)
        })
        .collect();
    let mut pairs = Vec::new();
    for (i, a) in boxes.iter().enumerate() {
        let e = a.expand(1.2);
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            if !work.take(1) {
                break;
            }
            if e.intersects(b) {
                pairs.push((i, j));
            }
        }
    }
    let mut list: Vec<Plan> = connected(walls.len(), &pairs)
        .into_iter()
        .map(|g| {
            let bounds = g.iter().filter_map(|i| boxes.get(*i)).fold(Bounds2::EMPTY, |b, x| b.union(x));
            let area = rooms.faces.iter().filter(|f| bounds.contains(f.at)).map(|f| f.area).sum();
            Plan { bounds, walls: g, area, ..Plan::default() }
        })
        .collect();
    // A group inside another one is part of it (a core, a courtyard's walls).
    list.sort_by(|a, b| b.area.total_cmp(&a.area).then(b.walls.len().cmp(&a.walls.len())));
    let mut out: Vec<Plan> = Vec::new();
    for p in list {
        match out.iter_mut().find(|q| q.bounds.expand(0.5).contains_box(&p.bounds)) {
            Some(q) => q.walls.extend(p.walls),
            None => out.push(p),
        }
    }
    // Titles.
    for t in &s.texts {
        let (storey, other) = (words::storey(&t.value), words::other_view(&t.value));
        if storey.is_none() && !other || rooms.indoors(t.p) {
            continue;
        }
        let near =
            out.iter_mut().filter(|p| p.area > 0.0 || p.walls.len() > 3).map(|p| (outside_by(&p.bounds, t.p), p)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((away, p)) = near
            && away < 8.0
            && p.title.is_empty()
        {
            p.title = t.value.lines().next().unwrap_or("").trim().to_string();
            p.storey = storey;
            p.other = other && storey.is_none();
        }
    }
    // An outbuilding belongs to the plan it stands beside; a second plan has a title of its own,
    // or is about as large as the first.
    let most = out.iter().map(|p| p.area).fold(0.0, f64::max);
    let mut main: Vec<Plan> = Vec::new();
    let mut small: Vec<Plan> = Vec::new();
    for p in out {
        if !p.title.is_empty() || p.area >= 0.35 * most && p.area > 0.0 || main.is_empty() && small.is_empty() && most == 0.0 {
            main.push(p);
        } else {
            small.push(p);
        }
    }
    for p in small {
        let c = p.bounds.center();
        if let Some(q) = main.iter_mut().min_by(|a, b| outside_by(&a.bounds, c).total_cmp(&outside_by(&b.bounds, c)))
            && outside_by(&q.bounds, c) < 25.0
        {
            q.walls.extend(p.walls);
            // (Its bounds stay those of the main building, so that titles and storeys line up.)
        }
    }
    // Reading order.
    main.sort_by(|a, b| {
        let (p, q) = (a.bounds.center(), b.bounds.center());
        let row = |p: Vec2| (-p.y / 8.0).round();
        row(p).total_cmp(&row(q)).then(p.x.total_cmp(&q.x))
    });
    main
}

/// Give the plans that are used their storey, from the bottom up.
fn choose(plans: &mut [Plan], choice: &PlanChoice, s: &Sheet, report: &mut PlanReport) {
    let order: Vec<usize> = match choice {
        PlanChoice::Pick(list) => {
            let mut seen = BTreeSet::new();
            list.iter().copied().filter(|i| *i < plans.len() && seen.insert(*i)).collect()
        }
        PlanChoice::Areas(list) => {
            let mut left: Vec<(usize, Bounds2)> =
                plans.iter().enumerate().map(|(i, p)| (i, Bounds2::from_points([s.out(p.bounds.min), s.out(p.bounds.max)]))).collect();
            let size = |b: &Bounds2| b.width().max(0.0) * b.height().max(0.0);
            let common = |a: &Bounds2, b: &Bounds2| {
                let (lo, hi) = (Vec2::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y)), Vec2::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y)));
                if hi.x > lo.x && hi.y > lo.y { (hi.x - lo.x) * (hi.y - lo.y) } else { 0.0 }
            };
            list.iter()
                .filter_map(|[a, b]| {
                    let area = Bounds2::from_points([*a, *b]);
                    let share = |p: &Bounds2| common(&area, p) / (size(&area) + size(p) - common(&area, p));
                    let best = left.iter().enumerate().map(|(k, (_, p))| (share(p), k)).filter(|x| x.0 > 0.0);
                    let (_, k) = best.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
                    Some(left.remove(k).0)
                })
                .collect()
        }
        PlanChoice::All => {
            let used: Vec<usize> = (0..plans.len()).filter(|i| plans.get(*i).is_some_and(|p| !p.other)).collect();
            let mut keyed: Vec<(i32, usize, usize)> = Vec::new();
            let mut next = 0;
            for (k, i) in used.iter().enumerate() {
                let n = plans.get(*i).and_then(|p| p.storey).map(|s| s.0);
                // A plan without a title comes after the one before it.
                next = n.unwrap_or(next);
                keyed.push((next, k, *i));
            }
            keyed.sort_unstable();
            if used.len() > 1 && used.iter().any(|i| plans.get(*i).is_some_and(|p| p.storey.is_none())) {
                report.warnings.push(
                    "The sheet has several plans and not all have a title that names their storey; they were stacked in reading order. Write titles such as \"Ground floor\" and \"Level 2\" beside them, or pick the plans to use.".into(),
                );
            }
            keyed.into_iter().map(|k| k.2).collect()
        }
    };
    for (level, i) in order.iter().enumerate() {
        if let Some(p) = plans.get_mut(*i) {
            p.level = Some(level);
        }
    }
    for p in plans.iter().filter(|p| p.level.is_none()) {
        if p.other {
            report.assumptions.push(format!("\"{}\" is not a floor plan and was left out.", p.title));
        }
    }
}

/// Position of the ground storey in the list: the first that is not a basement.
fn ground_storey(plans: &[Plan]) -> usize {
    plans.iter().filter(|p| p.level.is_some() && p.storey.is_some_and(|s| s.0 < 0)).count()
}

/// Move the storeys over the lowest one, so that their walls coincide.
fn stack(plans: &mut [Plan], walls: &[Wall], work: &mut Work) {
    let Some(base) = plans.iter().find(|p| p.level == Some(0)).cloned() else { return };
    let ends = |p: &Plan| -> Vec<(Vec2, Vec2)> {
        let mut v: Vec<(Vec2, Vec2)> = p.walls.iter().filter_map(|i| walls.get(*i)).map(|w| (w.c.at(w.solid[0]), w.c.at(w.solid[1]))).collect();
        v.sort_by(|a, b| b.0.dist(b.1).total_cmp(&a.0.dist(a.1)));
        v.truncate(60);
        v
    };
    let a = ends(&base);
    for p in plans.iter_mut().filter(|p| p.level.is_some_and(|l| l > 0)) {
        let b = ends(p);
        // Shifts that lay a wall of one plan over a parallel one of the other, by direction.
        let vote = |axis: Vec2| -> Vec<f64> {
            let mut bins: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
            for (p0, p1) in &a {
                for (q0, q1) in &b {
                    let (u, v) = (*p1 - *p0, *q1 - *q0);
                    if u.normalized().dot(axis).abs() < 0.02 && v.normalized().dot(axis).abs() < 0.02 {
                        let s = (p0.mid(*p1) - q0.mid(*q1)).dot(axis);
                        let e = bins.entry((s / 0.02).round() as i64).or_default();
                        let w = u.len().min(v.len());
                        *e = (e.0 + w, e.1 + w * s);
                    }
                }
            }
            let mut l: Vec<(f64, f64)> = bins.into_values().map(|(w, s)| (w, s / w.max(1e-9))).collect();
            l.sort_by(|a, b| b.0.total_cmp(&a.0));
            l.into_iter().take(10).map(|x| x.1).collect()
        };
        let (mut xs, mut ys) = (vote(Vec2::X), vote(Vec2::Y));
        let (m, n) = (base.bounds, p.bounds);
        xs.extend([m.min.x - n.min.x, m.max.x - n.max.x]);
        ys.extend([m.min.y - n.min.y, m.max.y - n.max.y]);
        let mut best = (f64::MIN, m.min - n.min);
        for x in &xs {
            for y in &ys {
                let t = Vec2::new(*x, *y);
                if !work.take((a.len() * b.len()) as u64 / 4 + 1) {
                    break;
                }
                let mut v = 0.0;
                for (q0, q1) in &b {
                    let (q0, q1) = (*q0 + t, *q1 + t);
                    let d = (q1 - q0).normalized();
                    let l = q0.dist(q1);
                    for (p0, p1) in &a {
                        if d.cross(*p0 - q0).abs() < 0.03 && d.cross(*p1 - q0).abs() < 0.03 {
                            let (s, e) = ((*p0 - q0).dot(d), (*p1 - q0).dot(d));
                            v += (s.max(e).min(l) - s.min(e).max(0.0)).max(0.0);
                        }
                    }
                }
                // With equal support, the nearer to lying over each other.
                let far = (n.center() + t).dist(m.center());
                let v = v - 0.2 * far;
                if v > best.0 + 1e-9 {
                    best = (v, t);
                }
            }
        }
        p.moved = best.1;
    }
}

/// Kinds and heights of the openings. Returns how many heights are defaults.
fn settle_openings(
    s: &Sheet,
    walls: &mut [Wall],
    rooms: &Rooms,
    kinds: &[Option<RoomKind>],
    items: &[Item],
    regions: &[site::Region],
    o: &PlanOptions,
) -> usize {
    let schedule = Schedule::read(s);
    let mut defaults = 0;
    for (i, w) in walls.iter_mut().enumerate() {
        let (c, t) = (w.c, w.t);
        for x in &mut w.opens {
            let m = (x.s0 + x.s1) / 2.0;
            let (l, r) = rooms.beside(i, m);
            let kind = |f: Option<usize>| f.and_then(|f| kinds.get(f).copied().flatten());
            let out = |f: Option<usize>| f.is_none() || kind(f).is_some_and(RoomKind::outdoors);
            let n = c.tangent(m).perp();
            let mut a = Around { rooms: (kind(l), kind(r)), outside: out(l) != out(r), terrace: false, blocked: false, worktop: false };
            if a.outside {
                let outward = if out(l) { n } else { -n };
                let (front, room) = (c.at(m) + outward * (t / 2.0 + 0.7), if out(l) { l } else { r });
                a.terrace =
                    kind(room) == Some(RoomKind::Terrace) || regions.iter().any(|g| g.kind == RoomKind::Terrace && point_in_polygon(&g.poly, front));
                let step = (x.s1 - x.s0) / 4.0;
                let under = |k: f64| c.at(m + k * step) - outward * (t / 2.0 + 0.25);
                let on = |p: Vec2, i: &Item| {
                    i.covers(p) && !matches!(i.id, "rug") && !i.id.starts_with("chair") && !i.id.starts_with("plant") && !i.id.starts_with("lamp")
                };
                a.worktop = items.iter().any(|i| i.id == "cabinet.base" && (on(under(0.0), i) || on(under(1.0), i) && on(under(-1.0), i)));
                a.blocked = a.worktop || [-1.0, 0.0, 1.0].iter().filter(|k| items.iter().any(|i| on(under(**k), i))).count() >= 2;
            }
            if openings::settle(x, &a, &o.openings, &schedule, o.wall_height) && x.kind != OpeningKind::Hole {
                defaults += 1;
            }
        }
    }
    defaults
}

/// A slab to make: the floor of a storey, or a flat roof.
struct Slab {
    level: usize,
    roof: bool,
    /// In the coordinates of its storey's plan.
    outer: Vec<Vec2>,
    moved: Vec2,
    /// The storey of the walls it lies on, and how far those that stand around it run up.
    under: Option<usize>,
    rise: f64,
    rim: Option<Rim>,
}

/// The slabs of all storeys, and which walls run up past them.
fn slabs(plans: &[Plan], rooms: &Rooms, walls: &[Wall], paths: &[(usize, walls::Path)], o: &PlanOptions) -> Vec<Slab> {
    let mut by_level: BTreeMap<usize, (Vec2, Vec<&Vec<Vec2>>)> = BTreeMap::new();
    for p in plans {
        let Some(l) = p.level else { continue };
        let mine = rooms.outlines.iter().filter(|q| plan_near(plans, q).is_some_and(|k| std::ptr::eq(k, p))).collect();
        by_level.insert(l, (p.moved, mine));
    }
    let rim = |level: usize, outline: &[Vec2]| {
        let mine: Vec<&walls::Path> = paths.iter().filter(|p| p.0 == level).map(|p| &p.1).collect();
        Rim::new(outline, walls, &mine).filter(|r| r.inset(outline, 1.0, 0.0).is_some())
    };
    let mut out = Vec::new();
    let last = by_level.keys().next_back().copied();
    for (l, (moved, outlines)) in &by_level {
        let below = l.checked_sub(1).and_then(|b| by_level.get(&b).map(|x| (b, x)));
        for q in outlines.iter().filter(|_| o.floors) {
            // The floor between two storeys covers the larger of them.
            let wide = below.and_then(|(_, (m, list))| Some((m, list.iter().max_by(|a, b| poly::area(a).total_cmp(&poly::area(b)))?)));
            let lower = wide.map(|(m, q)| q.iter().map(|p| *p + *m - *moved).collect::<Vec<_>>()).filter(|w| poly::area(w) > poly::area(q));
            let outer = lower.unwrap_or_else(|| (*q).clone());
            let rim = below.and_then(|(b, (m, _))| rim(b, &outer.iter().map(|p| *p + *moved - *m).collect::<Vec<_>>()));
            out.push(Slab { level: *l, roof: false, outer, moved: *moved, under: below.map(|b| b.0), rise: o.slab_thickness, rim });
        }
        if let RoofChoice::Flat { parapet } = o.roof
            && Some(*l) == last
        {
            for q in outlines {
                let rise = o.slab_thickness + if parapet > LEAST_PARAPET { parapet } else { 0.0 };
                out.push(Slab { level: *l, roof: true, outer: (*q).clone(), moved: *moved, under: Some(*l), rise, rim: rim(*l, q) });
            }
        }
    }
    out
}

/// Floors, ceilings and the roof.
#[allow(clippy::too_many_arguments)]
fn shell(
    plans: &[Plan],
    rooms: &Rooms,
    kinds: &[Option<RoomKind>],
    labels: &[Label],
    signs: &[Vec<u32>],
    slabs: &[Slab],
    holes: &BTreeMap<usize, Vec<Vec<Vec2>>>,
    o: &PlanOptions,
    made: &mut Vec<Made>,
    report: &mut PlanReport,
) {
    // Holes for stairs, in the coordinates of a plan, when they lie inside an outline.
    let cut = |level: Option<usize>, moved: Vec2, outer: &[Vec2]| -> Vec<Vec<Vec2>> {
        level
            .and_then(|l| holes.get(&l))
            .into_iter()
            .flatten()
            .map(|h| h.iter().map(|p| *p - moved).collect::<Vec<_>>())
            .filter(|h| h.iter().all(|p| point_in_polygon(outer, *p)))
            .collect()
    };
    for s in slabs {
        if s.roof {
            flat_roof(s, o, made);
            continue;
        }
        let inner = s.rim.as_ref().and_then(|r| r.inset(&s.outer, 1.0, 0.0));
        let outer = inner.as_deref().unwrap_or(&s.outer);
        let slab = emit::plate(
            "Floor slab",
            Category3d::Structure,
            outer,
            &cut(s.level.checked_sub(1), s.moved, outer),
            -FINISH,
            o.slab_thickness - FINISH.min(o.slab_thickness / 2.0),
            "floors",
        );
        made.extend(slab.map(|m| m.of(&o.materials.slab).on(Some(s.level))));
    }
    let last = plans.iter().filter_map(|p| p.level).max();
    if let Some(l) = last {
        for q in rooms.outlines.iter().filter(|q| plan_near(plans, q).is_some_and(|p| p.level == last)) {
            pitched_roof(q, l, o, made, report);
        }
    }
    for (i, f) in rooms.faces.iter().enumerate() {
        let Some(p) = plan_near(plans, &f.clear) else { continue };
        let Some(l) = p.level else { continue };
        let kind = kinds.get(i).copied().flatten().unwrap_or_default();
        let own = labels.get(i).map(|l| l.name.clone()).unwrap_or_default();
        let name = if own.is_empty() { format!("Room {}", i + 1) } else { own.clone() };
        let src = signs.get(i).map(Vec::as_slice).unwrap_or_default();
        let m = &o.materials;
        if o.floors {
            let finish = m.floors.get(&kind).or_else(|| m.floors.get(&RoomKind::Other)).cloned().unwrap_or_default();
            let floor =
                emit::plate(&format!("Floor {name}"), Category3d::Floor, &f.axis, &cut(l.checked_sub(1), p.moved, &f.axis), 0.0, FINISH, "floors");
            made.extend(floor.map(|m| {
                m.of(&finish)
                    .on(Some(l))
                    .note("room", name.clone())
                    .note("area", format!("{:.2} m2", f.area))
                    .from(src)
                    .called(format!("Floor {own}"))
            }));
        }
        if o.ceilings && !kind.outdoors() {
            let mut open = f.holes.clone();
            open.extend(cut(Some(l).filter(|l| Some(*l) != last), p.moved, &f.clear));
            let ceiling = emit::plate(&format!("Ceiling {name}"), Category3d::Ceiling, &f.clear, &open, o.wall_height, CEILING, "ceilings");
            made.extend(ceiling.map(|x| x.of(&m.ceiling).on(Some(l)).note("room", name.clone()).from(src).called(format!("Ceiling {own}"))));
        }
    }
}

/// The plan an outline belongs to.
fn plan_near<'a>(plans: &'a [Plan], q: &[Vec2]) -> Option<&'a Plan> {
    let c = Bounds2::from_points(q.iter().copied()).center();
    plans.iter().min_by(|a, b| outside_by(&a.bounds, c).total_cmp(&outside_by(&b.bounds, c)))
}

/// A slab between the outer walls, which run up around it, with a coping on them.
fn flat_roof(s: &Slab, o: &PlanOptions, made: &mut Vec<Made>) {
    let (h, t) = (o.wall_height, o.slab_thickness);
    let on = |m: Made, material: &str| m.of(material).on(Some(s.level));
    let slab = |q: &[Vec2]| emit::plate("Roof slab", Category3d::Roof, q, &[], h + t, t, "roof parts").map(|m| on(m, &o.materials.roof));
    let ring = |name: &str, line: &[Vec2], thickness: f64, from: f64, height: f64| {
        let first = line.first().copied().filter(|_| line.len() > 2)?;
        let path = line.iter().map(|p| PolyVertex::new(*p - first)).collect();
        let shape = Shape3d::Wall { path, closed: true, thickness, height, side: Default::default(), openings: Vec::new() };
        Some(Made::new(name, Category3d::Roof, shape, first.to3(from), "roof parts"))
    };
    let tall = s.rise > t;
    let mut coping = |line: &[Vec2], wide: f64| {
        if tall {
            made.extend(ring("Coping", line, wide + 2.0 * COPING.0, h + s.rise, COPING.1).map(|m| on(m, COPING.2)));
        }
    };
    if let Some((r, inner)) = s.rim.as_ref().and_then(|r| Some((r, r.inset(&s.outer, 1.0, 0.0)?))) {
        if let Some(line) = r.inset(&s.outer, 0.5, 0.0) {
            coping(&line, r.widest());
        }
        made.extend(slab(&inner));
        return;
    }
    // Walls that do not follow the outline: a band of their finish around the slab instead.
    let wide = 0.15;
    let moved = |by: f64| rims::inset(&s.outer, &vec![by; s.outer.len()]);
    match (moved(wide / 2.0), moved(wide)) {
        (Some(line), Some(inner)) if tall => {
            coping(&line, wide);
            made.extend(ring("Parapet", &line, wide, h, s.rise).map(|m| on(m, &o.materials.wall)));
            made.extend(slab(&inner));
        }
        _ => made.extend(slab(&s.outer)),
    }
}

fn pitched_roof(q: &[Vec2], level: usize, o: &PlanOptions, made: &mut Vec<Made>, report: &mut PlanReport) {
    let h = o.wall_height;
    let on = |m: Made| m.of(&o.materials.pitched_roof).on(Some(level));
    let (angle, overhang, kind) = match o.roof {
        RoofChoice::None | RoofChoice::Flat { .. } => return,
        RoofChoice::Gable { angle, overhang } => (angle, overhang, RoofKind::Gable),
        RoofChoice::Hip { angle, overhang } => (angle, overhang, RoofKind::Hip),
    };
    let Some(first) = q.first().copied() else { return };
    // The ridge follows the longer side.
    let long = poly::edges(q).max_by(|a, b| a.0.dist(a.1).total_cmp(&b.0.dist(b.1)));
    let rect = poly::as_rect(q, 0.02);
    let dir = match (rect, long) {
        (Some((_, h, u)), _) => {
            if h.x >= h.y {
                u
            } else {
                u.perp()
            }
        }
        (_, Some((a, b))) => (b - a).normalized(),
        _ => Vec2::X,
    };
    let thick = 0.2;
    let outline = q.iter().map(|p| PolyVertex::new(*p - first)).collect();
    // The outer face meets the walls' outer edge; the eaves hang lower by the overhang's fall.
    let z = h + thick / angle.cos() - overhang * angle.tan();
    let shape = Shape3d::Roof { outline, kind, angle, overhang, thickness: thick, ridge: dir.angle() };
    made.push(on(Made::new("Roof", Category3d::Roof, shape, first.to3(z), "roof parts")));
    if kind == RoofKind::Gable {
        match rect {
            Some((c, half, u)) => {
                let (l, w) = if half.x >= half.y { (half.x, half.y) } else { (half.y, half.x) };
                let along = if half.x >= half.y { u } else { u.perp() };
                let wall = 0.2f64.min(l);
                for s in [1.0, -1.0] {
                    // A triangle standing on the end wall, seen from inside.
                    let out = along * s;
                    let right = -out.perp() * -1.0;
                    let corner = c + out * l - right * w;
                    let v = |x: f64, y: f64| PolyVertex::new(Vec2::new(x, y));
                    let profile = Profile3d { outer: vec![v(0.0, 0.0), v(2.0 * w, 0.0), v(w, w * angle.tan())], holes: Vec::new() };
                    let mut m =
                        Made::new("Gable wall", Category3d::Wall, Shape3d::Extrude { profile, height: wall, taper: 0.0 }, Vec3::ZERO, "roof parts");
                    m.place = Place::Look { at: corner.to3(h), to: out.to3(0.0) };
                    let m = m.of(&o.materials.wall).on(Some(level));
                    made.push(m);
                }
            }
            None => {
                report.warnings.push("The building is not a rectangle, so the triangles between its walls and the gable roof were left open.".into())
            }
        }
    }
}

/// Lamps from the plan, or a layout for the rooms without any.
#[allow(clippy::too_many_arguments)]
fn lamps(
    s: &Sheet,
    rooms: &Rooms,
    kinds: &[Option<RoomKind>],
    signs: &[Vec<u32>],
    things: &mut furnish::Furnished,
    plans: &[Plan],
    plan_of: &dyn Fn(Vec2) -> Option<usize>,
    o: &PlanOptions,
    inside: &dyn Fn(Vec2) -> bool,
    report: &mut PlanReport,
) {
    if !o.lamps {
        return;
    }
    let drawn = lights::drawn(s, &things.lamps, o.wall_height - CEILING, inside);
    let mut dark = 0;
    let mut more = Vec::new();
    for (i, f) in rooms.faces.iter().enumerate() {
        let used = plan_of(f.at).and_then(|p| plans.get(p)).is_some_and(|p| p.level.is_some());
        let kind = kinds.get(i).copied().flatten();
        if !used || kind.is_some_and(RoomKind::outdoors) || drawn.iter().any(|l| f.contains(l.center())) || more.len() > 2_000 {
            continue;
        }
        dark += 1;
        let src = signs.get(i).cloned().unwrap_or_default();
        more.extend(lights::layout(f, kind, &things.items, o.wall_height - CEILING).into_iter().map(|l| Item { src: src.clone(), ..l }));
    }
    if dark > 0 {
        report
            .assumptions
            .push(format!("The plan shows no lamps in {}; an even layout of ceiling lamps was made there.", many(dark, "room", "rooms")));
    }
    things.items.extend(drawn);
    things.items.extend(more);
    lights::tune(rooms, kinds, &mut things.items);
}

/// The views of the outside and one of each main room.
fn cameras(plans: &[Plan], g: &views::Ground, labels: &[Label], signs: &[Vec<u32>], made: &mut Vec<Made>, plan_of: &dyn Fn(Vec2) -> Option<usize>) {
    let ground = ground_storey(plans);
    if plans.iter().any(|p| p.level == Some(ground)) {
        made.extend(views::exterior(g, site::GROUND));
    }
    let mut left = 60;
    for (i, f) in g.rooms.faces.iter().enumerate() {
        let Some(level) = plan_of(f.at).and_then(|p| plans.get(p)).and_then(|p| p.level) else { continue };
        let main = match g.kinds.get(i).copied().flatten() {
            Some(RoomKind::Living | RoomKind::Kitchen | RoomKind::Dining | RoomKind::Bedroom | RoomKind::Study) => f.area > 4.0,
            Some(RoomKind::Bathroom) => f.area > 3.0,
            None | Some(RoomKind::Other) => f.area > 8.0,
            _ => false,
        };
        if !main || left == 0 {
            continue;
        }
        left -= 1;
        let own = labels.get(i).map(|l| l.name.clone()).unwrap_or_default();
        let name = if own.is_empty() { format!("Room {}", i + 1) } else { own.clone() };
        let src = signs.get(i).map(Vec::as_slice).unwrap_or_default();
        made.extend(views::interior(g, i, &name).into_iter().map(|m| m.on(Some(level)).from(src).called(format!("Camera {own}"))));
    }
}

fn levels(plans: &[Plan], o: &PlanOptions, s: &Sheet, n: usize, floor: impl Fn(usize) -> f64) -> Vec<Level3d> {
    let ground = ground_storey(plans);
    (0..n)
        .map(|l| {
            let title = plans.iter().find(|p| p.level == Some(l)).map(|p| p.title.clone()).unwrap_or_default();
            let name = match title {
                t if !t.is_empty() => t,
                _ if l == ground => "Ground floor".into(),
                _ if l < ground => format!("Basement {}", ground - l),
                _ => format!("Level {}", l - ground + 1),
            };
            Level3d { name, elevation: s.length(floor(l)), height: s.length(o.wall_height + o.slab_thickness) }
        })
        .collect()
}

fn count(report: &mut PlanReport, m: &Made) {
    *report.counts.entry(m.count.to_string()).or_default() += 1;
    if let Shape3d::Wall { openings, .. } = &m.shape
        && m.count == "walls"
    {
        for o in openings {
            let k = match o.kind {
                OpeningKind::Door | OpeningKind::DoubleDoor => "doors",
                OpeningKind::SlidingDoor | OpeningKind::GlassSlider => "sliding doors",
                OpeningKind::GarageDoor => "garage doors",
                OpeningKind::Hole => "passages",
                _ => "windows",
            };
            *report.counts.entry(k.to_string()).or_default() += 1;
        }
    }
}

/// "Wall 1", "Wall 2"... for things that share a name.
fn number(objects: &mut [PlanObject]) {
    let mut total: BTreeMap<String, usize> = BTreeMap::new();
    for x in objects.iter() {
        *total.entry(x.model.name.clone()).or_default() += 1;
    }
    let mut at: BTreeMap<String, usize> = BTreeMap::new();
    for x in objects.iter_mut() {
        if total.get(&x.model.name).is_some_and(|n| *n > 1) {
            let n = at.entry(x.model.name.clone()).or_default();
            *n += 1;
            x.model.name = format!("{} {n}", x.model.name);
        }
    }
}

/// The report: rooms, assumptions, warnings and what was left out.
#[allow(clippy::too_many_arguments)]
fn say(
    s: &Sheet,
    plans: &[Plan],
    walls: &[Wall],
    rooms: &Rooms,
    kinds: &[Option<RoomKind>],
    labels: &[Label],
    defaults: usize,
    o: &PlanOptions,
    faces: &[Face],
    hints: &[openings::Hint],
    lost: &[usize],
    left: &[furnish::Left],
    level_of: &dyn Fn(Vec2) -> Option<usize>,
    work: &Work,
    storey: Option<f64>,
    report: &mut PlanReport,
) {
    for p in plans {
        let n = rooms.faces.iter().filter(|f| plan_near(plans, &f.clear).is_some_and(|k| std::ptr::eq(k, p))).count();
        let (a, b) = if p.bounds.is_empty() { (Vec2::ZERO, Vec2::ZERO) } else { (p.bounds.min, p.bounds.max) };
        report.plans.push(FoundPlan {
            title: p.title.clone(),
            min: s.out(a),
            max: s.out(b),
            level: p.level,
            moved: Vec2::new(s.length(p.moved.x), s.length(p.moved.y)),
            walls: p.walls.len(),
            rooms: n,
        });
    }
    for (i, f) in rooms.faces.iter().enumerate() {
        let Some(level) = level_of(f.at) else { continue };
        let l = labels.get(i).cloned().unwrap_or_default();
        let kind = kinds.get(i).copied().flatten();
        let r = FoundRoom { name: l.name.clone(), kind: kind.unwrap_or_default(), level, area: f.area, written_area: l.written, at: s.out(f.at) };
        let name = if r.name.is_empty() { format!("Room {}", i + 1) } else { r.name.clone() };
        if let Some(w) = l.written.filter(|w| (w - f.area).abs() > 0.08 * w.max(1.0)) {
            let text = format!("{name}: the plan says {w:.1} m2, but its walls enclose {:.1} m2. Check that its walls are closed.", f.area);
            if !report.warnings.contains(&text) {
                report.warnings.push(text);
            }
        }
        report.rooms.push(r);
    }
    let unnamed = report.rooms.iter().filter(|r| r.kind == RoomKind::Other).count();
    if unnamed > 0 {
        report
            .assumptions
            .push(format!("{} no name that tells the use; the general floor finish was used.", many(unnamed, "room has", "rooms have")));
    }
    if walls.is_empty() {
        report.warnings.push(if s.lines.is_empty() && s.wides.is_empty() && s.symbols.is_empty() {
            "There is nothing to read: the drawing, or the selection, has no visible lines in model space.".into()
        } else {
            "No walls were found. Put the walls on a layer named WALL, or give their layer the wall role.".into()
        });
    } else {
        let h = o.wall_height;
        report.assumptions.push(match storey {
            Some(r) => {
                format!("Walls are {h:.2} m high: the plans give {r:.2} m from floor to floor, and the slab is {:.2} m thick.", o.slab_thickness)
            }
            None => format!("Walls are {h:.2} m high; the plan does not give their height."),
        });
        if rooms.faces.is_empty() {
            report.warnings.push("The walls do not enclose any room: close the gaps between them that are not doors or windows.".into());
        }
    }
    if defaults > 0 {
        let z = &o.openings;
        report.assumptions.push(format!(
            "{} no height on the plan: doors are {:.2} m high, windows go from {:.2} to {:.2} m (from {:.2} m in wet rooms, from {:.2} m over worktops).",
            many(defaults, "door or window has", "doors and windows have"),
            z.door.head,
            z.window.sill, z.window.head, z.high_window.sill, z.kitchen_window.sill
        ));
    }
    if s.hidden > 0 {
        report.assumptions.push(format!("{} not read: hidden, or on a layer that is off or frozen.", many(s.hidden, "object was", "objects were")));
    }
    if work.short {
        report.warnings.push(
            "The drawing is too large to be read completely in one step, so parts of it may be missing. Select just the plan, or a window around it."
                .into(),
        );
    }
    elevations(s, rooms, labels, level_of, report);
    let mut out: Vec<LeftOut> = Vec::new();
    let mut add = |src: u32, what: String, reason: String, suggestion: String| {
        let handle = s.handle(src);
        if !out.iter().any(|l| l.handle == handle && l.reason == reason) {
            out.push(LeftOut { handle, what, reason, suggestion });
        }
    };
    for h in lost.iter().filter_map(|k| hints.get(*k)) {
        let (Some(spot), Some(src)) = (h.spots.first(), h.src.first()) else { continue };
        if !h.firm || level_of(spot.a).is_none() {
            continue;
        }
        let what = match h.kind {
            OpeningKind::Window => "Window",
            _ => "Door",
        };
        add(*src, what.into(), "no wall was found at its place".into(), "Draw the wall on both sides of it, or put it on its wall by hand.".into());
    }
    for f in faces.iter().filter(|f| f.len() > 0.6 && f.used_len() < 0.4 * f.len()) {
        let m = f.a.mid(f.b);
        // Lines inside a wall or an opening have been understood.
        let known = walls.iter().any(|w| {
            let v = w.c.param(m);
            w.c.side(m).abs() < w.t / 2.0 + 0.06 && v > w.lo - 0.05 && v < w.hi + 0.05
        });
        if known || level_of(m).is_none() {
            continue;
        }
        if let Some(src) = f.src.first() {
            add(
                *src,
                format!(
                    "Line on layer {}",
                    s.sources.get(*src as usize).and_then(|_| s.lines.iter().find(|l| l.tag.src == *src)).map_or("0", |l| s.layer_name(l.tag))
                ),
                format!("a wall face {:.2} m long without the other face of the wall beside it", f.len()),
                "Draw the other side of the wall, or move the line to another layer.".into(),
            );
        }
    }
    for l in left {
        add(l.src, l.what.clone(), l.reason.clone(), l.suggestion.clone());
    }
    out.sort_by_key(|l| l.handle);
    report.left_out_more = out.len().saturating_sub(MAX_LEFT);
    out.truncate(MAX_LEFT);
    report.left_out = out;
    for (what, n) in &s.skipped {
        report.warnings.push(format!("{n} {what} were not read: they say nothing about the plan."));
    }
    report.assumptions.dedup();
}

/// Levels written in the rooms of one storey that differ from each other.
fn elevations(s: &Sheet, rooms: &Rooms, labels: &[Label], level_of: &dyn Fn(Vec2) -> Option<usize>, report: &mut PlanReport) {
    let mut storeys: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
    for (r, v) in marked(s, rooms) {
        if let Some(l) = rooms.faces.get(r).and_then(|f| level_of(f.at)) {
            storeys.entry(l).or_default().push((r, v));
        }
    }
    for found in storeys.values() {
        let Some(usual) = most_common(found.iter().map(|x| x.1)) else { continue };
        let mut other: BTreeSet<String> = BTreeSet::new();
        for (r, v) in found.iter().filter(|(_, v)| (v - usual).abs() > 0.04) {
            let name = labels.get(*r).map(|l| l.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Room {}", r + 1));
            other.insert(format!("{name} at {v:+.2}"));
        }
        if !other.is_empty() {
            let list = other.into_iter().take(8).collect::<Vec<_>>().join(", ");
            report.warnings.push(format!("Most rooms are marked at level {usual:+.2}, but {list}: all floors of a storey were made at one height."));
        }
    }
}

/// A number with the words that go with it.
fn many(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// Finished levels written in rooms, metres; one per room.
fn marked(s: &Sheet, rooms: &Rooms) -> Vec<(usize, f64)> {
    let mut found: BTreeMap<usize, f64> = BTreeMap::new();
    // (Texts at pipes, ducts and footings give their own level.)
    let of_rooms = |t: Tag| matches!(s.role(t), LayerRole::Annotation | LayerRole::Unknown | LayerRole::Wall | LayerRole::Site | LayerRole::Pattern);
    for t in s.texts.iter().filter(|t| of_rooms(t.tag)) {
        if let (Some(v), Some(r)) = (words::elevation_text(&t.value), rooms.at(t.p)) {
            // Levels are written in metres in most countries, in the drawing's unit elsewhere.
            let v = if v.abs() >= 30.0 { v * s.mpu } else { v };
            if v.abs() < 200.0 {
                found.entry(r).or_insert(v);
            }
        }
    }
    found.into_iter().collect()
}

/// The value most of them have, to the centimetre; the lowest of several.
fn most_common(list: impl Iterator<Item = f64>) -> Option<f64> {
    let mut n: BTreeMap<i64, usize> = BTreeMap::new();
    for v in list {
        *n.entry((v * 100.0).round() as i64).or_default() += 1;
    }
    n.iter().rev().max_by_key(|(_, c)| **c).map(|(v, _)| *v as f64 / 100.0)
}

/// Height from floor to floor, from the levels written on the plans of two storeys or more.
fn storey_height(s: &Sheet, rooms: &Rooms, plans: &[Plan], report: &mut PlanReport) -> Option<f64> {
    let marked = marked(s, rooms);
    let mut floors: Vec<(usize, f64)> = Vec::new();
    for p in plans {
        let Some(level) = p.level else { continue };
        let own = marked.iter().filter(|(r, _)| rooms.faces.get(*r).is_some_and(|f| p.bounds.contains(f.at))).map(|x| x.1);
        floors.extend(most_common(own).map(|v| (level, v)));
    }
    floors.sort_by_key(|f| f.0);
    let rises: Vec<f64> = floors
        .windows(2)
        .filter_map(|w| if let [a, b] = w { Some((b.1 - a.1) / (b.0.checked_sub(a.0).filter(|n| *n > 0)? as f64)) } else { None })
        .collect();
    let rise = most_common(rises.iter().copied())?;
    if !(2.3..=8.0).contains(&rise) {
        return None;
    }
    if rises.iter().any(|r| (r - rise).abs() > 0.05) {
        report.warnings.push(format!("The levels on the plans give storeys of different heights; all were made {rise:.2} m from floor to floor."));
    }
    Some(rise)
}
