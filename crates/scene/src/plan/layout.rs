//! The recognition from end to end: walls, rooms, contents, storeys and the report.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{Category3d, Drawing, Level3d, OpeningKind, Profile3d, RoofKind, Scene3d, Shape3d};
use bidcad_geom::{Bounds2, PolyVertex, Vec2, Vec3, point_in_polygon};

use super::{
    Crowded, Footprint, FoundPlan, FoundRoom, LayerRole, LeftOut, MAX_OBJECTS, PlanChoice, PlanObject, PlanOptions, PlanReport, PlanResult,
    RoofChoice, RoomKind, Shaft, Unsure, Work,
    bands::{self, Band, Face, Search, connected},
    carrier::Carrier,
    columns,
    emit::{self, Made, Place, Upright},
    flatten::{self, LayerP, Sheet, Tag},
    furnish::{self, Item, Setting},
    graph::{self, Rooms},
    lights,
    openings::{self, Around, LINTEL, Schedule},
    poly,
    rims::{self, Rim},
    said, services, shapes, site, steps,
    steps::{Holes, Stack},
    storeys::{self, Building},
    symbols, views,
    walls::{self, End, GapId, OnPath, Open, Piece, Run, Wall},
    words,
};

/// Finish laid on the structural floor.
const FINISH: f64 = 0.02;
const CEILING: f64 = 0.012;
/// Room over the head on a stair.
const HEADROOM: f64 = 2.05;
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
pub(super) struct Plan {
    pub bounds: Bounds2,
    pub walls: Vec<usize>,
    pub title: String,
    pub storey: Option<(i32, bool)>,
    /// What the title says about several storeys with this plan.
    pub several: words::Several,
    /// Titled as an elevation, a section or a roof plan.
    pub other: bool,
    /// The title of another storey that lies as near.
    pub second: String,
    pub area: f64,
    /// The lowest level it is built for.
    pub level: Option<usize>,
    pub moved: Vec2,
}

pub(super) fn run(d: &Drawing, o: &PlanOptions, work: &mut Work) -> PlanResult {
    let mut sheet = flatten::read(d, o, work);
    let mut report = PlanReport { metres_per_unit: sheet.mpu, warnings: std::mem::take(&mut sheet.notes), ..PlanReport::default() };
    let mut told = said::read(&mut sheet, &o.said, o.centre_line_thickness, work);
    report.warnings.append(&mut told.notes);
    let mut found = wall_pieces(&mut sheet, o, work, &mut report);
    told.correct(&mut found.bands);
    found.maybe.retain(|m| !told.settles(m.a, m.b));
    report.unsure = found
        .maybe
        .iter()
        .map(|m| Unsure {
            what: "wall".into(),
            line: [sheet.out(m.a), sheet.out(m.b)],
            thickness: sheet.length(m.t),
            handles: sheet.handles(&m.src),
            reason: m.why.into(),
            likely: None,
        })
        .collect();
    let mut runs = walls::runs(found.bands, work);
    let mut hints = openings::hints(&sheet, &runs, work);
    hints.list.retain(|h| !told.opens_nothing(h));
    if !told.hints.is_empty() {
        // What was said about these lines counts, whatever else they look like.
        let own: BTreeSet<u32> = told.hints.iter().flat_map(|h| &h.src).copied().collect();
        hints.list.retain(|h| !h.src.iter().any(|x| own.contains(x)));
        hints.list.append(&mut told.hints);
    }
    let (mut opens, lost) = walls::place(&runs, &hints.list, work);
    let lost = door_walls(&mut runs, &mut opens, &hints.list, lost);
    let (mut walls, rooms) = network(&sheet, &runs, &opens, o, work);
    openings::marks(&sheet, &mut walls, work);
    for q in &rooms.open {
        let name = if q.name.is_empty() { format!("a room of {:.0} m2", q.area) } else { q.name.clone() };
        let at = sheet.out(q.at);
        report.warnings.push(format!(
            "The walls around {name} do not close: at ({:.0}, {:.0}) in the drawing there is a gap of {:.2} m without a door or a window that could be read. No floor was made for it.",
            at.x, at.y, q.gap
        ));
    }
    // A door or a window leads into a room: where neither side of it has one, walls are missing.
    let astray: Vec<Vec2> = walls
        .iter()
        .enumerate()
        .flat_map(|(i, w)| w.opens.iter().filter(|x| x.gap.is_none()).map(move |x| (i, w, (x.s0 + x.s1) / 2.0)))
        .filter(|(i, _, s)| rooms.beside(*i, *s) == (None, None))
        .map(|(_, w, s)| (w.c.at(s), w.c.tangent(s).perp() * (w.t + 0.3)))
        .filter(|(p, out)| !rooms.open.iter().any(|q| point_in_polygon(&q.poly, *p + *out) || point_in_polygon(&q.poly, *p - *out)))
        .map(|x| x.0)
        .collect();
    if let Some(at) = astray.first().map(|p| sheet.out(*p)) {
        report.warnings.push(format!(
            "{} no closed room on either side, the first at ({:.0}, {:.0}) in the drawing: a wall there may not have been read, or it may not close.",
            many(astray.len(), "door or window has", "doors and windows have"),
            at.x,
            at.y
        ));
    }

    // What somebody drew around a plan parts it from the one beside it.
    let areas: Vec<Bounds2> = o
        .storeys
        .iter()
        .flat_map(|s| &s.list)
        .filter(|x| x.area.is_settled())
        .filter_map(|x| x.area.value)
        .map(|a| Bounds2::from_points(a.map(|p| (p - sheet.origin) * sheet.mpu)))
        .collect();
    let mut plans = plans(&sheet, &walls, &rooms, &areas, work);
    let labels = labels(&sheet, &rooms, work);
    let asked = asked(&plans, &o.plans, &sheet);
    let named = |r: usize| room_name(&labels, r);
    let outdoors = |r: usize| labels.get(r).and_then(|l| l.kind).is_some_and(RoomKind::outdoors);
    let b = storeys::read(d, &sheet, &rooms, &walls, &named, &outdoors, &mut plans, asked, o, work);
    for (p, l) in plans.iter_mut().zip(&b.of_plan) {
        p.level = l.first().copied();
    }
    chosen(&plans, &b, o, &mut report);
    let of_room = steps::owners(&plans, &rooms);
    let parapet = if let RoofChoice::Flat { parapet } = o.roof { Some(if parapet > LEAST_PARAPET { parapet } else { 0.0 }) } else { None };
    let stack = Stack { b: &b, plans: &plans, rooms: &rooms, walls: &walls, of_room: &of_room, slab: o.slab_thickness, parapet };
    let first_level = |r: usize| of_room.get(r).copied().flatten().and_then(|p| plans.get(p)).and_then(|p| p.level);
    // Per room: how far its floor is over the storey's, and its height.
    let high: Vec<(f64, f64)> = (0..rooms.faces.len())
        .map(|r| {
            let lift = b.lift.get(r).copied().unwrap_or(0.0);
            (lift, first_level(r).map_or(o.wall_height, |l| (stack.ceiling(l, r) - lift).max(1.0)))
        })
        .collect();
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

    let clear_at = |p: Vec2| plan_of(p).and_then(|i| plans.get(i)).and_then(|p| p.level).map_or(o.wall_height, |l| stack.clear(l));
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
        told: &told.things,
    };
    let mut things = if o.furniture { furnish::furnish(&set, work) } else { furnish::Furnished { kinds: set.kinds.clone(), ..Default::default() } };
    let kinds = things.kinds.clone();
    let mut regions = if o.site || walls.iter().any(|w| !w.opens.is_empty()) { site::regions(&sheet, &rooms, &inside, work) } else { Vec::new() };
    let (settled, defaults) = settle_openings(&sheet, &walls, &rooms, &kinds, &things.items, &regions, &high, o);
    let walls = settled;
    let stack = Stack { walls: &walls, ..stack };
    furnish::mirrors(&mut things.items, &walls);
    if things.by_outline > 0 && !symbols::told(&sheet) {
        report.assumptions.push(format!(
            "No layer says what is furniture, so {} known by the shape of the outline and by what stands beside it.",
            many(things.by_outline, "piece was", "pieces were")
        ));
    }
    if !things.unnamed.is_empty() {
        report.assumptions.push(format!(
            "{} as large as a piece of furniture, but the drawing does not tell which. {}, and the checks ask what {}.",
            many(things.unnamed.len(), "outline is", "outlines are"),
            if things.unnamed.len() == 1 { "It stays lines" } else { "They stay lines" },
            if things.unnamed.len() == 1 { "it is" } else { "they are" },
        ));
    }
    if things.sliding > 0 {
        report.assumptions.push(format!(
            "{} sliding doors, because there is no room before them to swing.",
            many(things.sliding, "closet or shower was given", "closets and showers were given")
        ));
    }
    let added = |id: &str| things.items.iter().filter(|i| i.added && i.id == id).count();
    let over: Vec<String> = [(added("cabinet.wall"), "wall cabinet", "wall cabinets"), (added("hood"), "hood", "hoods")]
        .into_iter()
        .filter(|x| x.0 > 0)
        .map(|(n, one, more)| many(n, one, more))
        .collect();
    if !over.is_empty() {
        report.assumptions.push(format!(
            "The plan does not draw what hangs over the worktops: {} added where there is no window.",
            over.join(" and ") + if added("cabinet.wall") + added("hood") == 1 { " was" } else { " were" }
        ));
    }
    report.unsure.extend(things.unnamed.iter().map(|(y, likely)| {
        let size = y.size();
        let (half, wide, along) = if size.x >= size.y { (size.x / 2.0, size.y, Vec2::X) } else { (size.y / 2.0, size.x, Vec2::Y) };
        let d = y.place.apply_vec(along).normalized() * half;
        Unsure {
            what: "thing".into(),
            line: [sheet.out(y.center() - d), sheet.out(y.center() + d)],
            thickness: sheet.length(wide),
            handles: sheet.handles(&y.sources),
            reason: if likely.is_some() {
                "its size and place fit, but its drawing does not settle it"
            } else {
                "it has the size of a piece of furniture, but its drawing does not tell which"
            }
            .into(),
            likely: likely.map(Into::into),
        }
    }));

    let mut made: Vec<Made> = Vec::new();
    let level_of = |p: Vec2| plan_of(p).and_then(|i| plans.get(i)).and_then(|p| p.level);
    let wall_plan = |i: usize| plans.iter().position(|p| p.level.is_some() && p.walls.contains(&i));
    let paths: Vec<(usize, walls::Path)> = walls::paths(&walls).into_iter().filter_map(|p| Some((wall_plan(*p.walls.first()?)?, p))).collect();
    let slabs = slabs(&stack, &paths, o);
    let sills = |on: &OnPath, passage: bool| stack.sills(on, passage);
    for level in 0..b.levels.len() {
        let (Some(plan), h) = (stack.plan(level), stack.clear(level)) else { continue };
        let split = stack.stepped(level) || stack.stepped(level + 1);
        let over: Vec<(&Slab, &Rim)> = slabs.iter().filter(|s| s.under == Some(level)).filter_map(|s| Some((s, s.rim.as_ref()?))).collect();
        for (_, p) in paths.iter().filter(|p| p.0 == plan) {
            if split {
                let rim = over.first().map(|x| x.1);
                made.extend(
                    stack.walls(level, p, rim, work).into_iter().filter_map(|(p, up)| Some(emit::wall(&p, &walls, up, &sills, o)?.only(level))),
                );
                continue;
            }
            let pieces = over.iter().map(|(s, r)| (s, r.pieces(p, &walls))).find(|(_, p)| p.iter().any(|p| p.1));
            let (rise, pieces) = pieces.map_or((0.0, vec![(p.clone(), false)]), |(s, p)| (s.rise, p));
            for (p, up) in pieces {
                let up = Upright { base: 0.0, top: if up { h + rise } else { h }, ceiling: h };
                made.extend(emit::wall(&p, &walls, up, &sills, o).map(|m| m.only(level)));
            }
        }
    }
    let count_levels = b.levels.len();
    let climb = |foot: Vec2, head: Vec2, risers: usize, sure: bool| {
        level_of(foot).map_or((0.0, o.wall_height + o.slab_thickness, false), |l| stack.climb(l, foot, head, risers, sure))
    };
    let stairs = site::stairs(&sheet, &things.others, &climb, &inside, work);
    let mut holes = place_stairs(&stairs, &stack, &plan_of, &mut made);
    if !stairs.is_empty() && count_levels < 2 {
        let rise = b.levels.first().map_or(o.wall_height + o.slab_thickness, |l| l.rise);
        report.assumptions.push(format!("The stairs climb {rise:.2} m, one storey, although no plan of the storey above was found."));
    }
    let signs: Vec<Vec<u32>> = (0..rooms.faces.len()).map(|i| signs(&rooms, &walls, &labels, i)).collect();
    let (shafts, through) = shafts(&stack, &labels, &signs, &sheet, &mut holes);
    shell(&stack, &kinds, &labels, &signs, &slabs, &holes, &through, o, &mut made, &mut report);
    let room_of = |p: Vec2| if b.split() { rooms.faces.iter().position(|f| point_in_polygon(&f.axis, p)) } else { None };
    let raised = |p: Vec2| room_of(p).and_then(|r| high.get(r)).copied().unwrap_or_else(|| (0.0, clear_at(p)));
    let lifted = |m: Made| {
        let at = at_of(&m);
        let (l, z) = (at.and_then(level_of), at.map_or(0.0, |p| raised(p).0));
        m.on(l).moved(Vec2::ZERO, z)
    };
    made.extend(site::columns(&sheet, &things.others, &walls, &|p| raised(p).1, &o.materials.column, &inside).into_iter().map(lifted));
    made.extend(site::railings(&sheet, &inside).into_iter().map(lifted));
    let mut paved: Vec<Vec<Vec2>> = Vec::new();
    if o.site {
        let (mut garages, mut doors) = (Vec::new(), Vec::new());
        for (i, w) in walls.iter().enumerate() {
            for q in w.opens.iter().filter(|q| openings::is_door(q.kind)) {
                let s = (q.s0 + q.s1) / 2.0;
                let out = match rooms.beside(i, s) {
                    (Some(_), None) => -w.c.tangent(s).perp(),
                    (None, Some(_)) => w.c.tangent(s).perp(),
                    _ => continue,
                };
                let list = if q.kind == OpeningKind::GarageDoor { &mut garages } else { &mut doors };
                list.push(site::Mouth { at: w.c.at(s) + out * (w.t / 2.0), out, w: (q.s1 - q.s0).abs() });
            }
        }
        let used: BTreeSet<u32> = things.items.iter().flat_map(|i| &i.src).copied().collect();
        doors.retain(|m: &site::Mouth| level_of(m.at - m.out * 0.5).is_none_or(|l| l == b.ground));
        site::steps(&mut regions, &doors, &used, work);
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
        let (runs, note) = services::runs(&sheet, &|p| raised(p).1, &inside, work);
        made.extend(runs.into_iter().map(lifted));
        report.assumptions.extend(note);
    }
    lamps(&sheet, &rooms, &kinds, &signs, &mut things, &plans, &plan_of, &|p| raised(p).1, o, &inside, &mut report);
    for i in &mut things.items {
        let c = i.center();
        if matches!(i.id, "diffuser.supply" | "grille.return" | "fan.exhaust" | "smoke.alarm") {
            i.z = raised(c).1 - 0.05;
        }
        if i.z == 0.0 && !rooms.indoors(c) && level_of(c).is_none_or(|l| l == b.ground) {
            i.z = site::ground(&regions, &paved, c);
        }
        // Benches with a back are for the garden.
        if i.id == "bench.outdoor" && rooms.indoors(c) {
            i.id = "bench";
        }
        let level = level_of(c);
        let z = raised(c).0;
        made.extend(emit::item(i, symbols::plural(i.id)).map(|m| m.on(level).moved(Vec2::ZERO, z)));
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
        let ground_plan = stack.plan(b.ground);
        let on_ground = |p: Vec2| plans.len() < 2 || plan_of(p) == ground_plan;
        let house = rooms.outlines.iter().find(|q| plans.len() < 2 || plan_near(&plans, q) == ground_plan).cloned();
        let ground = views::Ground {
            walls: &walls,
            rooms: &rooms,
            kinds: &kinds,
            items: &things.items,
            fences: made.iter().filter_map(flat).collect(),
            outdoors: regions
                .iter()
                .filter(|r| r.shown_from_outside() && on_ground(r.poly.first().copied().unwrap_or_default()))
                .map(|r| r.poly.clone())
                .collect(),
            house: house.as_deref(),
            on_ground: &on_ground,
            height: b.levels.last().map_or(o.wall_height, |l| l.floor + l.rise - o.slab_thickness - b.levels.get(b.ground).map_or(0.0, |g| g.floor)),
            ceilings: high.iter().map(|h| h.1).collect(),
            door_open: o.door_open,
            sun: Vec2::from_angle(north - sun),
        };
        cameras(&plans, &b, &high, &ground, &labels, &signs, &mut made, &plan_of);
        camera = (made.len() > first).then_some(first);
    }

    // Out into the drawing's units.
    let floor = |l: usize| b.level(l).map_or(0.0, |l| l.floor);
    let mut objects: Vec<PlanObject> = Vec::new();
    let mut active = None;
    'all: for (k, m) in made.into_iter().enumerate() {
        // What is on a plan is on each storey the plan stands for.
        let each: Vec<Option<usize>> = match m.level.and_then(|l| b.level(l)).and_then(|l| l.plan) {
            Some(p) if !m.once => b.levels_of(Some(p)).iter().map(|l| Some(*l)).collect(),
            _ => vec![m.level],
        };
        for level in each {
            if objects.len() >= MAX_OBJECTS {
                report.warnings.push(format!("More than {MAX_OBJECTS} objects were recognised; the rest was left out. Convert the plan in parts."));
                break 'all;
            }
            let moved = level.and_then(|l| stack.plan(l)).and_then(|p| plans.get(p)).map(|p| p.moved).unwrap_or_default();
            count(&mut report, &m);
            if let Some(x) = emit::object(m.clone(), &sheet, level.map_or(0.0, floor), moved, level) {
                if Some(k) == camera && active.is_none() {
                    active = Some(objects.len());
                }
                objects.push(x);
            }
        }
    }
    number(&mut objects);
    report.doubtful = objects.iter().filter(|x| x.model.info.contains_key("confidence")).count();
    let north = site::north(&things.others);
    let levels: Vec<Level3d> =
        b.levels.iter().map(|l| Level3d { name: l.name.clone(), elevation: sheet.length(l.floor), height: sheet.length(l.rise) }).collect();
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
        work,
        &b,
        &mut report,
    );
    let mut crowded: Vec<Crowded> = b.crowded.iter().map(|(storey, plan)| Crowded { storey: *storey, plan: *plan, title: String::new() }).collect();
    let twice = plans.iter().enumerate().filter(|(_, p)| p.level.is_some() && !p.second.is_empty());
    crowded.extend(twice.filter_map(|(i, p)| Some(Crowded { storey: b.of_storey(i)?, plan: i, title: p.second.clone() })));
    let mut footprints: Vec<Footprint> = Vec::new();
    for q in &rooms.outlines {
        let Some(p) = plan_near(&plans, q) else { continue };
        let moved = plans.get(p).map(|p| p.moved).unwrap_or_default();
        let outline: Vec<Vec2> = q.iter().map(|v| sheet.out(*v + moved)).collect();
        footprints.extend(b.levels_of(Some(p)).iter().take(MAX_LEFT).map(|l| Footprint { level: *l, outline: outline.clone() }));
    }
    PlanResult {
        storey_of: b.levels.iter().map(|l| b.storeys.get(l.storey).map_or(0, |s| s.id)).collect(),
        storeys: b.storeys,
        questions: b.questions,
        fits: b.fits,
        marks: b.marks,
        shafts,
        crowded,
        footprints,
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
    // No layer is called a wall: look for what is drawn like walls.
    let named = |s: &Sheet, bands: &[Band]| -> String {
        let on: BTreeMap<u32, &str> = s.lines.iter().map(|l| l.tag).chain(s.wides.iter().map(|w| w.tag)).map(|t| (t.src, s.layer_name(t))).collect();
        let mut by: BTreeMap<&str, f64> = BTreeMap::new();
        for b in bands {
            let mut on: Vec<&str> = b.src.iter().filter_map(|x| on.get(x).copied()).collect();
            on.sort_unstable();
            on.dedup();
            for l in on {
                *by.entry(l).or_default() += b.len();
            }
        }
        let most = by.values().copied().fold(0.0, f64::max);
        let mut list: Vec<(&str, f64)> = by.into_iter().filter(|x| x.1 > 0.2 * most).collect();
        list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        list.into_iter().take(5).map(|x| x.0).collect::<Vec<_>>().join(", ")
    };
    if let Some(mut f) = shapes::walls(s, o.wall_thickness, work) {
        report.assumptions.push(format!(
            "No layer is named after walls, so the walls were found by their shape on layer {}. A layer rule makes this certain.",
            named(s, &f.bands)
        ));
        // An axis through a window is not its glass.
        let layer = s.layers.len() as u32;
        s.layers.push(LayerP { name: "axes".into(), role: LayerRole::Annotation });
        for l in s.lines.iter_mut().filter(|l| f.axes.contains(&l.tag.src) && l.of_loop.is_none()) {
            l.tag.layer = layer;
        }
        let posts = columns::find(s, &mut f.bands, work);
        if posts > 0 {
            report.assumptions.push(format!("{} and not a piece of a wall.", many(posts, "filled box is a column", "filled boxes are columns")));
        }
        return bands::Found { bands: f.bands, maybe: f.maybe, ..bands::Found::default() };
    }
    let unknown: Vec<u32> =
        (0..s.layers.len() as u32).filter(|i| s.role(Tag { layer: *i, src: 0 }) == LayerRole::Unknown && used(*i)).take(60).collect();
    // Single lines on a layer of their own.
    if let [one] = unknown.as_slice()
        && s.lines.iter().filter(|l| l.tag.layer == *one).count() < 2_000
        && !shapes::patterned(s, *one, work)
    {
        let one = *one;
        let pick = |t: Tag| t.layer == one;
        let mut f = bands::search(s, &Search { pick: &pick, range: o.wall_thickness, single: Some(o.centre_line_thickness) }, work);
        if f.single.is_some() {
            f.bands = strict(f.bands);
            report.assumptions.push(format!(
                "Walls were taken from the single lines on layer {}, {} m thick.",
                s.layer_name(Tag { layer: one, src: 0 }),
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
            break;
        }
        close.retain(|g| !drop.contains(g));
        extend.retain(|g| !drop.contains(&g.0));
    }
    out.1.open = unclosed(s, runs, opens, &out.1, (&close, &extend), work);
    out
}

/// Rooms that a gap in a wall leaves open. They are none, but they are no garden either: what
/// stands in them is indoors. A gap counts between two pieces of one wall when a piece just ends
/// there, without a corner: between two corners is the way into a yard.
fn unclosed(
    s: &Sheet,
    runs: &[Run],
    opens: &[Vec<Open>],
    rooms: &Rooms,
    now: (&BTreeSet<GapId>, &[(GapId, f64)]),
    work: &mut Work,
) -> Vec<graph::OpenRoom> {
    /// Widest gap, and the largest room without a name.
    const WIDE: f64 = 6.5;
    const LARGE: f64 = 60.0;
    let (first, gaps) = walls::build(runs, opens, &BTreeSet::new(), &[], WIDE, work);
    let free = |id: &GapId| {
        first.iter().filter(|w| w.run == id.run).any(|w| {
            w.last_piece == id.piece && w.ends.get(1) == Some(&End::Free) || w.first_piece == id.piece + 1 && w.ends.first() == Some(&End::Free)
        })
    };
    let more: BTreeSet<GapId> = gaps.iter().map(|g| g.0).filter(|g| !now.0.contains(g) && free(g)).collect();
    if more.is_empty() {
        return Vec::new();
    }
    let (walls, _) = walls::build(runs, opens, &now.0.union(&more).copied().collect(), now.1, WIDE, work);
    let shut = graph::rooms(&walls, work);
    let labels = labels(s, &shut, work);
    let mut out = Vec::new();
    for (i, f) in shut.faces.iter().enumerate().take(500) {
        let l = labels.get(i).cloned().unwrap_or_default();
        if rooms.at(f.at).is_some() || f.area < 3.0 || l.kind.is_some_and(RoomKind::outdoors) || l.name.is_empty() && f.area > LARGE {
            continue;
        }
        let gap = shut.walls_of(i).into_iter().filter_map(|w| walls.get(w).map(|q| (w, q))).find_map(|(w, q)| {
            let x = q.opens.iter().find(|x| {
                let (a, b) = shut.beside(w, (x.s0 + x.s1) / 2.0);
                x.gap.is_some_and(|g| more.contains(&g)) && (a == Some(i) || b == Some(i))
            })?;
            Some((q.c.at((x.s0 + x.s1) / 2.0), x.s1 - x.s0))
        });
        if let Some((at, gap)) = gap {
            out.push(graph::OpenRoom { poly: f.axis.clone(), name: l.name, area: f.area, at, gap });
        }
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
            // The next piece of the same wall ends the look.
            let mut next = widest;
            for q in walls.iter().filter(|q| q.run == w.run) {
                let to = if e == 0 { end - q.hi } else { q.lo - end };
                if to > 0.0 && work.take(1) {
                    next = next.min(to);
                }
            }
            for (j, q) in walls.iter().enumerate() {
                if i == j || !work.take(1) {
                    continue;
                }
                for (s, v) in w.c.cross(&q.c) {
                    let away = sign * (s - end) - q.t / 2.0;
                    if away > walls::NARROWEST && away < next && v > q.lo - 0.1 && v < q.hi + 0.1 && best.is_none_or(|b| away < b) {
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
fn plans(s: &Sheet, walls: &[Wall], rooms: &Rooms, areas: &[Bounds2], work: &mut Work) -> Vec<Plan> {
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
    let area = |b: &Bounds2| areas.iter().position(|a| a.contains(b.center()));
    let own: Vec<Option<usize>> = boxes.iter().map(area).collect();
    let mut pairs = Vec::new();
    for (i, a) in boxes.iter().enumerate() {
        let e = a.expand(1.2);
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            if !work.take(1) {
                break;
            }
            if e.intersects(b) && own.get(i) == own.get(j) {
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
        match out.iter_mut().find(|q| q.bounds.expand(0.5).contains_box(&p.bounds) && area(&q.bounds) == area(&p.bounds)) {
            Some(q) => q.walls.extend(p.walls),
            None => out.push(p),
        }
    }
    // Titles.
    for t in s.texts.iter().filter(|t| !words::beside_the_drawings(s.layer_name(t.tag)) && words::title_line(&t.value).is_some()) {
        let (storey, other) = (words::storey(&t.value), words::other_view(&t.value));
        let several = words::several(&t.value);
        let typical = several.span.is_some() || several.typical && words::names_a_storey(&t.value);
        if storey.is_none() && !other && !typical || rooms.indoors(t.p) {
            continue;
        }
        let near =
            out.iter_mut().filter(|p| p.area > 0.0 || p.walls.len() > 3).map(|p| (outside_by(&p.bounds, t.p), p)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((away, p)) = near.filter(|n| n.0 < 8.0) {
            if !p.title.is_empty() {
                // Two storeys with the plans so near that they look like one.
                let other = storey.zip(p.storey).is_some_and(|(a, b)| a != b);
                if other && away < 4.0 && p.second.is_empty() {
                    p.second = t.value.lines().next().unwrap_or("").trim().to_string();
                }
                continue;
            }
            p.title = t.value.lines().next().unwrap_or("").trim().to_string();
            p.storey = storey;
            p.several = if typical { several } else { words::Several::default() };
            p.other = other && storey.is_none() && !typical;
        }
    }
    // A title that names no storey still names the plan: "FURNISHED PLAN".
    for p in out.iter_mut().filter(|p| p.title.is_empty() && p.area > 0.0) {
        let near = s
            .texts
            .iter()
            .filter(|t| !words::beside_the_drawings(s.layer_name(t.tag)) && outside_by(&p.bounds, t.p) < 4.0 && !rooms.indoors(t.p))
            .filter_map(|t| Some((t, words::title_line(&t.value).filter(|l| words::plan_title(l))?)))
            .max_by(|a, b| a.0.h.total_cmp(&b.0.h).then(outside_by(&p.bounds, b.0.p).total_cmp(&outside_by(&p.bounds, a.0.p))));
        if let Some((_, l)) = near {
            p.title = l.to_string();
        }
    }
    // An outbuilding belongs to the plan it stands beside; a second plan has a title of its own,
    // or is about as large as the first.
    let most = out.iter().map(|p| p.area).fold(0.0, f64::max);
    let mut main: Vec<Plan> = Vec::new();
    let mut small: Vec<Plan> = Vec::new();
    for p in out {
        let first = main.is_empty() && small.is_empty() && most == 0.0;
        let drawn = area(&p.bounds).is_some() && !main.iter().any(|q| area(&q.bounds) == area(&p.bounds));
        if !p.title.is_empty() || p.area >= 0.35 * most && p.area > 0.0 || first || drawn {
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

/// The plans that were asked for, from the lowest up; `None`: all of them.
fn asked(plans: &[Plan], choice: &PlanChoice, s: &Sheet) -> Option<Vec<usize>> {
    match choice {
        PlanChoice::All => None,
        PlanChoice::Pick(list) => {
            let mut seen = BTreeSet::new();
            Some(list.iter().copied().filter(|i| *i < plans.len() && seen.insert(*i)).collect())
        }
        PlanChoice::Areas(list) => {
            let mut left: Vec<(usize, Bounds2)> =
                plans.iter().enumerate().map(|(i, p)| (i, Bounds2::from_points([s.out(p.bounds.min), s.out(p.bounds.max)]))).collect();
            let found = list.iter().filter_map(|[a, b]| {
                let area = Bounds2::from_points([*a, *b]);
                let best = left.iter().enumerate().map(|(k, (_, p))| (storeys::share(&area, p), k)).filter(|x| x.0 > 0.0);
                let (_, k) = best.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
                Some(left.remove(k).0)
            });
            Some(found.collect())
        }
    }
}

/// What the report says about the plans that are used.
fn chosen(plans: &[Plan], b: &Building, o: &PlanOptions, report: &mut PlanReport) {
    if o.plans == PlanChoice::All
        && b.questions.iter().any(|q| q.what == super::Asked::Order)
        && plans.iter().any(|p| p.level.is_some() && p.title.is_empty())
    {
        report.warnings.push(
            "The sheet has several plans and not all have a title that names their storey; they were stacked in reading order. Write titles such as \"Ground floor\" and \"Level 2\" beside them, or say which plan is which storey.".into(),
        );
    }
    for p in plans.iter().filter(|p| p.level.is_none() && p.other) {
        report.assumptions.push(format!("\"{}\" is not a floor plan and was left out.", p.title));
    }
}

fn room_name(labels: &[Label], r: usize) -> String {
    labels.get(r).map(|l| l.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Room {}", r + 1))
}

/// Put the stairs on their storeys and say what they leave open in the floors over them.
fn place_stairs(stairs: &[site::Stair], stack: &Stack, plan_of: &dyn Fn(Vec2) -> Option<usize>, made: &mut Vec<Made>) -> Holes {
    let (plans, b) = (stack.plans, stack.b);
    let mut holes = Holes::new();
    let mut all: Vec<(usize, usize, Vec<Vec2>)> = Vec::new();
    for (i, s) in stairs.iter().enumerate() {
        let Some((p, plan)) = plan_of(s.at).and_then(|p| Some((p, plans.get(p)?))) else { continue };
        let hole: Vec<Vec2> = s.hole.iter().map(|p| *p + plan.moved).collect();
        all.extend(b.levels_of(Some(p)).iter().map(|l| (i, *l, hole.clone())));
    }
    for (i, level, hole) in &all {
        let Some(s) = stairs.get(*i) else { continue };
        if s.within {
            // From one part up to another it goes through the floor of the higher one, and needs
            // room over the head under the storey above.
            let middle = Bounds2::from_points(hole.iter().copied()).center();
            if stack.floor_at(*level, middle).is_some_and(|z| z > s.from + 0.05) {
                holes.entry(level.checked_sub(1)).or_default().push(hole.clone());
            }
            let over = stack.floor_at(level + 1, middle).zip(b.level(*level)).map(|(z, l)| l.rise + z - stack.slab);
            if over.is_some_and(|z| z < s.top + HEADROOM) {
                holes.entry(Some(*level)).or_default().push(hole.clone());
            }
            made.extend(s.made.iter().cloned().map(|m| m.only(*level)));
            continue;
        }
        let last = level + 1 == b.levels.len();
        // The plan of the last storey shows the stairs that arrive there, not new ones; so does
        // any other one where they only go down.
        let middle = Bounds2::from_points(hole.iter().copied()).center();
        let below = |(k, l, h): &(usize, usize, Vec<Vec2>)| {
            l + 1 == *level && point_in_polygon(h, middle) && stairs.get(*k).is_some_and(|s| !s.within && !s.down)
        };
        let arrives = *level > 0 && (last || s.down) && all.iter().any(below);
        if arrives {
            continue;
        }
        let under = level
            .checked_sub(1)
            .filter(|u| s.down && b.level(*u).is_some_and(|l| l.plan.is_some() && l.plan != b.level(*level).and_then(|l| l.plan)));
        if let Some(u) = under {
            // Only the plan of the storey it arrives at shows it.
            let by = |l: usize| b.level(l).and_then(|l| plans.get(l.plan?)).map(|p| p.moved).unwrap_or_default();
            let v = by(*level) - by(u);
            holes.entry(Some(u)).or_default().push(hole.clone());
            made.extend(s.made.iter().cloned().map(|m| m.moved(v, 0.0).only(u)));
            continue;
        }
        holes.entry(Some(*level)).or_default().push(hole.clone());
        made.extend(s.made.iter().cloned().map(|m| m.only(*level)));
    }
    holes
}

/// The upright shafts, and which rooms are open to the storey over them and under them. What a
/// shaft takes out of a floor is added to `holes`.
fn shafts(stack: &Stack, labels: &[Label], signs: &[Vec<u32>], sheet: &Sheet, holes: &mut Holes) -> (Vec<Shaft>, BTreeSet<(usize, usize, bool)>) {
    let mut out: Vec<Shaft> = Vec::new();
    let mut through = BTreeSet::new();
    let mut all: Vec<(usize, usize, Vec<Vec2>)> = Vec::new();
    for (level, l) in stack.b.levels.iter().enumerate() {
        let Some((p, plan)) = l.plan.and_then(|p| Some((p, stack.plans.get(p)?))) else { continue };
        for r in stack.rooms_of(p).filter(|r| labels.get(*r).is_some_and(|l| words::is_shaft(&l.name))) {
            let Some(f) = stack.rooms.faces.get(r).filter(|f| f.area < 40.0 && all.len() < 2_000) else { continue };
            let own: Vec<Vec2> = f.clear.iter().map(|p| *p + plan.moved).collect();
            let b = Bounds2::from_points(own.iter().copied());
            out.push(Shaft {
                name: room_name(labels, r),
                level,
                min: sheet.out(b.min),
                max: sheet.out(b.max),
                sources: sheet.handles(signs.get(r).map(Vec::as_slice).unwrap_or_default()),
            });
            all.push((level, r, own));
        }
    }
    for (level, r, own) in &all {
        let middle = Bounds2::from_points(own.iter().copied()).center();
        let next = all.iter().find(|(l, _, q)| *l == level + 1 && point_in_polygon(q, middle));
        if let Some((_, over, q)) = next {
            through.insert((*level, *r, true));
            through.insert((level + 1, *over, false));
            // The narrower of the two is open.
            holes.entry(Some(*level)).or_default().push(if poly::area(own) <= poly::area(q) { own.clone() } else { q.clone() });
        }
    }
    (out, through)
}

/// Kinds and heights of the openings: the walls with them, and how many heights are defaults.
#[allow(clippy::too_many_arguments)]
fn settle_openings(
    s: &Sheet,
    walls: &[Wall],
    rooms: &Rooms,
    kinds: &[Option<RoomKind>],
    items: &[Item],
    regions: &[site::Region],
    high: &[(f64, f64)],
    o: &PlanOptions,
) -> (Vec<Wall>, usize) {
    let mut walls = walls.to_vec();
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
            let ceiling = [l, r].iter().flatten().filter_map(|r| high.get(*r)).map(|h| h.1).reduce(f64::max).unwrap_or(o.wall_height);
            if openings::settle(x, &a, &o.openings, &schedule, ceiling) && x.kind != OpeningKind::Hole {
                defaults += 1;
            }
        }
    }
    (walls, defaults)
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

/// The slabs of all storeys that are level, and which walls run up past them.
fn slabs(k: &Stack, paths: &[(usize, walls::Path)], o: &PlanOptions) -> Vec<Slab> {
    let (rooms, walls, n) = (k.rooms, k.walls, k.b.levels.len());
    let of = |level: usize| -> Option<(usize, Vec2, Vec<&Vec<Vec2>>)> {
        let plan = k.plan(level)?;
        let mine = rooms.outlines.iter().filter(|q| plan_near(k.plans, q) == Some(plan)).collect();
        Some((plan, k.plans.get(plan)?.moved, mine))
    };
    let rim = |plan: usize, outline: &[Vec2]| {
        let mine: Vec<&walls::Path> = paths.iter().filter(|p| p.0 == plan).map(|p| &p.1).collect();
        Rim::new(outline, walls, &mine).filter(|r| r.inset(outline, 1.0, 0.0).is_some())
    };
    let mut out = Vec::new();
    for l in 0..n {
        let Some((plan, moved, outlines)) = of(l) else { continue };
        if o.floors && !k.stepped(l) {
            let below = l.checked_sub(1).and_then(of);
            // The floor between two storeys covers both of them.
            let all: Vec<Vec<Vec2>> = match &below {
                Some((_, m, list)) => {
                    let lower = list.iter().map(|q| q.iter().map(|p| *p + *m - moved).collect::<Vec<_>>());
                    steps::joined(outlines.iter().map(|q| (*q).clone()).chain(lower).collect())
                }
                None => outlines.iter().map(|q| (*q).clone()).collect(),
            };
            for outer in all {
                let rim = below.as_ref().and_then(|(b, m, _)| rim(*b, &outer.iter().map(|p| *p + moved - *m).collect::<Vec<_>>()));
                out.push(Slab { level: l, roof: false, outer, moved, under: below.as_ref().map(|_| l - 1), rise: o.slab_thickness, rim });
            }
        }
        if let RoofChoice::Flat { parapet } = o.roof
            && l + 1 == n
            && !k.stepped(n)
        {
            for q in outlines {
                let rise = o.slab_thickness + if parapet > LEAST_PARAPET { parapet } else { 0.0 };
                out.push(Slab { level: l, roof: true, outer: q.clone(), moved, under: Some(l), rise, rim: rim(plan, q) });
            }
        }
    }
    out
}

/// Floors, ceilings and the roof.
#[allow(clippy::too_many_arguments)]
fn shell(
    k: &Stack,
    kinds: &[Option<RoomKind>],
    labels: &[Label],
    signs: &[Vec<u32>],
    slabs: &[Slab],
    holes: &Holes,
    through: &BTreeSet<(usize, usize, bool)>,
    o: &PlanOptions,
    made: &mut Vec<Made>,
    report: &mut PlanReport,
) {
    let (plans, rooms, n) = (k.plans, k.rooms, k.b.levels.len());
    // What is open over a level, in the coordinates of a plan.
    let open = |level: Option<usize>, moved: Vec2| -> Vec<Vec<Vec2>> {
        holes.get(&level).into_iter().flatten().map(|h| h.iter().map(|p| *p - moved).collect::<Vec<_>>()).collect()
    };
    let floor_slab = |level: usize, moved: Vec2, outer: &[Vec2], lift: f64| -> Vec<Made> {
        let t = o.slab_thickness - FINISH.min(o.slab_thickness / 2.0);
        steps::opened(outer, &open(level.checked_sub(1), moved))
            .into_iter()
            .filter_map(|(q, h)| emit::plate("Floor slab", Category3d::Structure, &q, &h, lift - FINISH, t, "floors"))
            .map(|m| m.of(&o.materials.slab).only(level))
            .collect()
    };
    for s in slabs {
        if s.roof {
            flat_roof(s, k.clear(s.level), o, made);
            continue;
        }
        let inner = s.rim.as_ref().and_then(|r| r.inset(&s.outer, 1.0, 0.0));
        made.extend(floor_slab(s.level, s.moved, inner.as_deref().unwrap_or(&s.outer), 0.0));
    }
    // Storeys with several floor levels.
    for j in (0..n).filter(|j| o.floors && k.stepped(*j)) {
        let moved = k.plan(j).and_then(|p| plans.get(p)).map(|p| p.moved).unwrap_or_default();
        for p in k.pieces(j) {
            made.extend(floor_slab(j, moved, &p.outline, p.lift));
        }
    }
    let Some(last) = n.checked_sub(1) else { return };
    if k.stepped(n) && k.parapet.is_some() {
        for p in k.pieces(n) {
            stepped_roof(&p, last, k.clear(last), o, made);
        }
    }
    let top = k.plan(last);
    let highest = top.into_iter().flat_map(|p| k.rooms_of(p)).filter_map(|r| k.b.lift.get(r)).fold(0.0, |a: f64, b| a.max(*b));
    for q in rooms.outlines.iter().filter(|q| top.is_some() && plan_near(plans, q) == top) {
        pitched_roof(q, last, k.clear(last) + highest, o, made, report);
    }
    for (i, f) in rooms.faces.iter().enumerate() {
        let Some(plan) = k.of_room.get(i).copied().flatten() else { continue };
        let Some(p) = plans.get(plan) else { continue };
        let kind = kinds.get(i).copied().flatten().unwrap_or_default();
        let own = labels.get(i).map(|l| l.name.clone()).unwrap_or_default();
        let name = room_name(labels, i);
        let src = signs.get(i).map(Vec::as_slice).unwrap_or_default();
        let lift = k.b.lift.get(i).copied().unwrap_or(0.0);
        let m = &o.materials;
        for l in k.b.levels_of(Some(plan)).iter().copied() {
            if o.floors && !through.contains(&(l, i, false)) {
                let finish = m.floors.get(&kind).or_else(|| m.floors.get(&RoomKind::Other)).cloned().unwrap_or_default();
                let inner = if k.stepped(l) { k.finish(i) } else { None };
                for (q, h) in steps::opened(inner.as_deref().unwrap_or(&f.axis), &open(l.checked_sub(1), p.moved)) {
                    let floor = emit::plate(&format!("Floor {name}"), Category3d::Floor, &q, &h, lift, FINISH, "floors");
                    made.extend(floor.map(|m| {
                        m.of(&finish)
                            .only(l)
                            .note("room", name.clone())
                            .note("area", format!("{:.2} m2", f.area))
                            .from(src)
                            .called(format!("Floor {own}"))
                    }));
                }
            }
            if o.ceilings && !kind.outdoors() && !through.contains(&(l, i, true)) {
                for (q, mut h) in steps::opened(&f.clear, &if l == last { Vec::new() } else { open(Some(l), p.moved) }) {
                    h.splice(0..0, f.holes.iter().filter(|x| x.iter().all(|v| point_in_polygon(&q, *v))).cloned());
                    let ceiling = emit::plate(&format!("Ceiling {name}"), Category3d::Ceiling, &q, &h, k.ceiling(l, i), CEILING, "ceilings");
                    made.extend(ceiling.map(|x| x.of(&m.ceiling).only(l).note("room", name.clone()).from(src).called(format!("Ceiling {own}"))));
                }
            }
        }
    }
}

/// The plan an outline belongs to.
pub(super) fn plan_near(plans: &[Plan], q: &[Vec2]) -> Option<usize> {
    let c = Bounds2::from_points(q.iter().copied()).center();
    plans.iter().enumerate().min_by(|a, b| outside_by(&a.1.bounds, c).total_cmp(&outside_by(&b.1.bounds, c))).map(|p| p.0)
}

/// A flat roof over rooms of one level where the storey has several: the slab between the walls,
/// and what covers those that stand over it.
fn stepped_roof(p: &steps::Piece, level: usize, clear: f64, o: &PlanOptions, made: &mut Vec<Made>) {
    let (h, t) = (p.lift + clear, o.slab_thickness);
    made.extend(emit::plate("Roof slab", Category3d::Roof, &p.outline, &[], h + t, t, "roof parts").map(|m| m.of(&o.materials.roof).only(level)));
    let RoofChoice::Flat { parapet } = o.roof else { return };
    if parapet <= LEAST_PARAPET {
        return;
    }
    for (a, b, wide) in p.open.iter().filter(|x| x.2 > 0.0 && x.0.dist(x.1) > 0.05) {
        // To the outer side of the wall across at both ends.
        let u = (*b - *a).normalized() * (wide / 2.0 + COPING.0);
        let (a, b) = (*a - u, *b + u);
        let path = vec![PolyVertex::new(Vec2::ZERO), PolyVertex::new(b - a)];
        let shape =
            Shape3d::Wall { path, closed: false, thickness: wide + 2.0 * COPING.0, height: COPING.1, side: Default::default(), openings: Vec::new() };
        made.push(Made::new("Coping", Category3d::Roof, shape, a.to3(h + t + parapet), "roof parts").of(COPING.2).only(level));
    }
}

/// A slab between the outer walls, which run up around it, with a coping on them.
fn flat_roof(s: &Slab, h: f64, o: &PlanOptions, made: &mut Vec<Made>) {
    let t = o.slab_thickness;
    let on = |m: Made, material: &str| m.of(material).only(s.level);
    let slab = |q: &[Vec2]| emit::plate("Roof slab", Category3d::Roof, q, &[], h + t, t, "roof parts").map(|m| on(m, &o.materials.roof));
    let ring = |name: &str, line: &[Vec2], thickness: f64, from: f64, height: f64| {
        // (A wall that ends free gives an outline that turns back on itself, with a point twice.)
        let mut line = line.to_vec();
        line.dedup_by(|b, a| a.dist(*b) < 1e-6);
        while line.len() > 1 && line.first().zip(line.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-6) {
            line.pop();
        }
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

fn pitched_roof(q: &[Vec2], level: usize, h: f64, o: &PlanOptions, made: &mut Vec<Made>, report: &mut PlanReport) {
    let on = |m: Made| m.of(&o.materials.pitched_roof).only(level);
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
                    let m = m.of(&o.materials.wall).only(level);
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
    high: &dyn Fn(Vec2) -> f64,
    o: &PlanOptions,
    inside: &dyn Fn(Vec2) -> bool,
    report: &mut PlanReport,
) {
    if !o.lamps {
        return;
    }
    let drawn = lights::drawn(s, &things.lamps, &|p| high(p) - CEILING, inside);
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
        more.extend(lights::layout(f, kind, &things.items, high(f.at) - CEILING).into_iter().map(|l| Item { src: src.clone(), ..l }));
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
#[allow(clippy::too_many_arguments)]
fn cameras(
    plans: &[Plan],
    b: &Building,
    high: &[(f64, f64)],
    g: &views::Ground,
    labels: &[Label],
    signs: &[Vec<u32>],
    made: &mut Vec<Made>,
    plan_of: &dyn Fn(Vec2) -> Option<usize>,
) {
    if let Some(ground) = b.level(b.ground).and_then(|l| plans.get(l.plan?)) {
        // (They stand outside, on no storey, but where that storey is in the building.)
        made.extend(views::exterior(g, site::GROUND).into_iter().map(|m| m.moved(ground.moved, 0.0)));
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
        let lift = high.get(i).map_or(0.0, |h| h.0);
        made.extend(
            views::interior(g, i, &name).into_iter().map(|m| m.only(level).moved(Vec2::ZERO, lift).from(src).called(format!("Camera {own}"))),
        );
    }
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
    b: &Building,
    report: &mut PlanReport,
) {
    for (i, p) in plans.iter().enumerate() {
        let n = rooms.faces.iter().filter(|f| plan_near(plans, &f.clear) == Some(i)).count();
        let (lo, hi) = if p.bounds.is_empty() { (Vec2::ZERO, Vec2::ZERO) } else { (p.bounds.min, p.bounds.max) };
        report.plans.push(FoundPlan {
            title: p.title.clone(),
            min: s.out(lo),
            max: s.out(hi),
            level: p.level,
            moved: Vec2::new(s.length(p.moved.x), s.length(p.moved.y)),
            walls: p.walls.len(),
            rooms: n,
            storey: b.of_storey(i),
        });
    }
    for (i, f) in rooms.faces.iter().enumerate() {
        let Some(level) = level_of(f.at) else { continue };
        let l = labels.get(i).cloned().unwrap_or_default();
        let kind = kinds.get(i).copied().flatten();
        let r = FoundRoom { name: l.name.clone(), kind: kind.unwrap_or_default(), level, area: f.area, written_area: l.written, at: s.out(f.at) };
        let name = if r.name.is_empty() { format!("Room {}", i + 1) } else { r.name.clone() };
        if let Some(w) = l.written.filter(|w| super::area_differs(f.area, *w)) {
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
        let t = o.slab_thickness;
        let first = b.levels.first().map_or(o.wall_height + t, |l| l.rise);
        let h = first - t;
        report.assumptions.push(if b.levels.iter().any(|l| (l.rise - first).abs() > 0.004) {
            let list: Vec<String> = b.levels.iter().take(12).map(|l| format!("{} {:.2} m", l.name, l.rise)).collect();
            format!("From floor to floor: {}. The walls are as high as the slab of {t:.2} m leaves.", list.join(", "))
        } else if b.marked {
            format!("Walls are {h:.2} m high: the plans give {first:.2} m from floor to floor, and the slab is {t:.2} m thick.")
        } else {
            format!("Walls are {h:.2} m high; the plan does not give their height.")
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
    elevations(s, rooms, labels, &b.lift, level_of, report);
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
fn elevations(s: &Sheet, rooms: &Rooms, labels: &[Label], lift: &[f64], level_of: &dyn Fn(Vec2) -> Option<usize>, report: &mut PlanReport) {
    let mut storeys: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
    for (r, v) in storeys::written(s, rooms).into_iter().filter_map(|(r, l)| Some((r, *l.first()?))) {
        if lift.get(r).is_some_and(|l| *l != 0.0) {
            continue;
        }
        if let Some(l) = rooms.faces.get(r).and_then(|f| level_of(f.at)) {
            storeys.entry(l).or_default().push((r, v));
        }
    }
    for found in storeys.values() {
        let Some((usual, _)) = storeys::most_common(found.iter().map(|x| x.1)) else { continue };
        let mut other: BTreeSet<String> = BTreeSet::new();
        for (r, v) in found.iter().filter(|(_, v)| (v - usual).abs() > 0.04) {
            let name = room_name(labels, *r);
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
