//! Which plan of the sheet is which storey, how high each one is, and what stands over what.
//!
//! Everything here is a proposal with a reason and with how sure it is. What was settled before
//! ([`Stated3d::is_settled`]) is taken as it is and everything else is worked out around it. What
//! is doubtful becomes a [`Question`] with its possible answers.
//!
//! Heights and floors depend on each other: the height of a storey is the distance from its floor
//! to the next one, shared by the storeys its plan stands for. The ground storey stays where it
//! is; what is above it is worked out upwards and what is below it downwards.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{Drawing, MAX_PLAN_MARKS, MAX_REPEAT, PlanMark3d, Stated3d, StatedBy, Storey3d, StoreyPart3d, Storeys3d, Why3d, Worded3d};
use bidcad_geom::{Bounds2, Vec2, point_in_polygon};
use serde_json::{Value, json};

use super::{
    Answer, Asked, Decision, LayerRole, PlanOptions, Question, Work,
    flatten::Sheet,
    graph::Rooms,
    layout::Plan,
    walls::Wall,
    words::{self, Several},
};

/// Less sure than this is a question.
const DOUBT: f64 = 0.6;
/// Heights from floor to floor that need no second look, metres.
const USUAL: std::ops::RangeInclusive<f64> = 2.3..=5.5;
/// Heights that can be one at all.
const POSSIBLE: std::ops::RangeInclusive<f64> = 2.0..=8.0;
/// A floor this far from the storey's own has a level of its own; less is a step in a wet room.
const PART: std::ops::RangeInclusive<f64> = 0.3..=2.0;
/// Most levels built.
const MAX_LEVELS: usize = 500;

/// A storey as it is built.
#[derive(Clone, Debug)]
pub(super) struct Level {
    /// Position in [`Building::storeys`].
    pub storey: usize,
    /// Position in the plans of the sheet; `None`: the storey has no plan.
    pub plan: Option<usize>,
    pub name: String,
    /// Finished floor and height from floor to floor, metres.
    pub floor: f64,
    pub rise: f64,
}

/// The storeys of the building.
#[derive(Clone, Debug, Default)]
pub(super) struct Building {
    pub storeys: Vec<Storey3d>,
    pub levels: Vec<Level>,
    /// For each plan of the sheet the levels it is built for.
    pub of_plan: Vec<Vec<usize>>,
    pub questions: Vec<Question>,
    /// Position of the ground storey in `levels`.
    pub ground: usize,
    /// For each room how far its floor is over the storey's, metres.
    pub lift: Vec<f64>,
    /// The level written on the ground floor: marks count from it.
    pub datum: f64,
    /// The plans say how high a storey is.
    pub marked: bool,
    /// The storey of each plan, also of those not used.
    plans: BTreeMap<usize, u32>,
    /// Plans that lie in the area of a storey of another plan: the storey's number, the plan.
    pub crowded: Vec<(u32, usize)>,
    pub fits: Vec<super::Fit>,
    pub marks: Vec<super::LevelMark>,
}

impl Building {
    /// The levels of a plan.
    pub fn levels_of(&self, plan: Option<usize>) -> &[usize] {
        plan.and_then(|p| self.of_plan.get(p)).map_or(&[], Vec::as_slice)
    }
    pub fn level(&self, l: usize) -> Option<&Level> {
        self.levels.get(l)
    }
    /// The number of the storey a plan is.
    pub fn of_storey(&self, plan: usize) -> Option<u32> {
        self.plans.get(&plan).copied()
    }
    /// Whether some room has a floor level of its own.
    pub fn split(&self) -> bool {
        self.lift.iter().any(|l| *l != 0.0)
    }
}

/// What a plan says of itself.
#[derive(Clone, Debug, Default)]
struct Facts {
    /// The number its title gives and whether it counts from a first floor.
    number: Option<(i32, bool)>,
    several: Several,
    /// Levels written in its rooms: the first of each, and all.
    marks: Vec<(usize, f64)>,
    all: Vec<(usize, Vec<f64>)>,
    /// The one most of them have, and how many.
    mark: Option<(f64, usize)>,
    /// Levels of several storeys written together: how many and how far apart.
    ladder: Option<(u32, f64)>,
    /// Its stairs say that they go up, and down.
    up: bool,
    down: bool,
}

fn unsure<T>(v: &Stated3d<T>) -> bool {
    !v.is_settled() && v.sure < DOUBT
}

/// "3.20", "+3.20" for a level.
fn metres(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    if ((v * 100.0).round() / 100.0 - v).abs() < 1e-9 { format!("{v:.2}") } else { format!("{v:.3}") }
}

fn level_text(v: f64) -> String {
    let t = metres(v.abs());
    if v < -0.0005 { format!("-{t}") } else { format!("+{t}") }
}

fn times(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// A number without the noise of a subtraction.
fn clean(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Every level written in each room.
pub(super) fn written(s: &Sheet, rooms: &Rooms) -> BTreeMap<usize, Vec<f64>> {
    let mut found: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    // (Texts at pipes, ducts and footings give their own level.)
    let of_rooms = |t| matches!(s.role(t), LayerRole::Annotation | LayerRole::Unknown | LayerRole::Wall | LayerRole::Site | LayerRole::Pattern);
    for t in s.texts.iter().filter(|t| of_rooms(t.tag)) {
        let one = words::elevation_text(&t.value);
        let list: Vec<f64> = match one {
            Some(v) => vec![v],
            None if t.value.contains('\n') && t.value.len() < 400 => t.value.lines().filter_map(words::elevation_text).take(200).collect(),
            None => continue,
        };
        let Some(r) = (if list.is_empty() { None } else { rooms.at(t.p) }) else { continue };
        for v in list {
            // Levels are written in metres in most countries, in the drawing's unit elsewhere.
            let v = if v.abs() >= 30.0 { v * s.mpu } else { v };
            if v.abs() < 200.0 {
                found.entry(r).or_default().push(v);
            }
        }
    }
    found
}

/// The value most of them have, to the centimetre, and how many; the lowest of several.
pub(super) fn most_common(list: impl Iterator<Item = f64>) -> Option<(f64, usize)> {
    let mut n: BTreeMap<i64, usize> = BTreeMap::new();
    for v in list {
        *n.entry((v * 100.0).round() as i64).or_default() += 1;
    }
    n.iter().rev().max_by_key(|(_, c)| **c).map(|(v, c)| (*v as f64 / 100.0, *c))
}

/// Levels of several storeys one above the other: how many, and the distance.
fn ladder(list: &[f64]) -> Option<(u32, f64)> {
    let mut l = list.to_vec();
    l.sort_by(f64::total_cmp);
    l.dedup_by(|a, b| (*a - *b).abs() < 0.005);
    let step = l.get(1)? - l.first()?;
    let even = l.windows(2).all(|w| w.last().zip(w.first()).is_some_and(|(b, a)| (b - a - step).abs() < 0.011));
    (even && USUAL.contains(&step)).then(|| (u32::try_from(l.len()).unwrap_or(1).min(MAX_REPEAT), clean(step)))
}

/// The level most rooms are marked with; of several the one nearest to zero.
fn usual_mark(marks: &[(usize, f64)]) -> Option<(f64, usize)> {
    let mut n: BTreeMap<i64, usize> = BTreeMap::new();
    for (_, v) in marks {
        *n.entry((v * 100.0).round() as i64).or_default() += 1;
    }
    n.into_iter().min_by_key(|(v, c)| (std::cmp::Reverse(*c), v.abs())).map(|(v, c)| (v as f64 / 100.0, c))
}

fn facts(s: &Sheet, rooms: &Rooms, plans: &[Plan]) -> Vec<Facts> {
    let written = written(s, rooms);
    let signs: Vec<(Vec2, bool)> = s
        .texts
        .iter()
        .filter_map(|t| {
            let w = words::words(&t.value);
            let has = |k: &[&str]| w.len() < 5 && w.iter().any(|x| k.contains(&x.as_str()));
            let (up, down) = (has(&["up", "sube", "monte", "sobe", "auf"]), has(&["dn", "down", "baja", "desce", "scende", "descend"]));
            (up != down).then_some((t.p, up))
        })
        .collect();
    plans
        .iter()
        .map(|p| {
            let own = || written.iter().filter(|(r, _)| rooms.faces.get(**r).is_some_and(|f| p.bounds.contains(f.at)));
            let marks: Vec<(usize, f64)> = own().filter_map(|(r, l)| Some((*r, *l.first()?))).collect();
            let sign = |up: bool| signs.iter().any(|(q, u)| *u == up && p.bounds.contains(*q));
            Facts {
                number: p.several.span.map(|x| (x.0, true)).or(p.storey),
                several: p.several,
                mark: usual_mark(&marks),
                ladder: own().filter_map(|(_, l)| ladder(l)).max_by_key(|l| l.0),
                all: own().map(|(r, l)| (*r, l.clone())).collect(),
                marks,
                up: sign(true),
                down: sign(false),
            }
        })
        .collect()
}

/// Which stored storey each plan is: the one whose area it shares most.
fn pair(plans: &[Plan], stored: &[Storey3d], s: &Sheet) -> Vec<Option<usize>> {
    let boxes: Vec<Bounds2> = plans.iter().map(|p| Bounds2::from_points([s.out(p.bounds.min), s.out(p.bounds.max)])).collect();
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for (k, area) in stored.iter().enumerate().filter_map(|(k, x)| Some((k, x.area.value?))) {
        let area = Bounds2::from_points(area);
        all.extend(boxes.iter().enumerate().map(|(i, b)| (share(&area, b), k, i)).filter(|x| x.0 > 0.02));
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut of = vec![None; plans.len()];
    let mut taken = BTreeSet::new();
    for (_, k, i) in all {
        if let Some(o @ None) = of.get_mut(i)
            && taken.insert(k)
        {
            *o = Some(k);
        }
    }
    of
}

fn common(a: &Bounds2, b: &Bounds2) -> f64 {
    let (lo, hi) = (Vec2::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y)), Vec2::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y)));
    if hi.x > lo.x && hi.y > lo.y { (hi.x - lo.x) * (hi.y - lo.y) } else { 0.0 }
}

fn size(b: &Bounds2) -> f64 {
    b.width().max(0.0) * b.height().max(0.0)
}

/// What two boxes have in common, as a part of both together.
pub(super) fn share(a: &Bounds2, b: &Bounds2) -> f64 {
    let c = common(a, b);
    if c > 0.0 { c / (size(a) + size(b) - c) } else { 0.0 }
}

/// A storey while it is worked out.
struct Draft {
    storey: Storey3d,
    plan: Option<usize>,
    /// What decides its place among the others until that is settled.
    facts: Facts,
}

/// Work out the storeys. `asked` are the plans somebody picked, from the lowest up.
#[allow(clippy::too_many_arguments)]
pub(super) fn read(
    d: &Drawing,
    s: &Sheet,
    rooms: &Rooms,
    walls: &[Wall],
    named: &dyn Fn(usize) -> String,
    outdoors: &dyn Fn(usize) -> bool,
    plans: &mut [Plan],
    asked: Option<Vec<usize>>,
    o: &PlanOptions,
    work: &mut Work,
) -> Building {
    let none = Storeys3d::default();
    let stored = o.storeys.as_deref().unwrap_or(&none);
    let facts = facts(s, rooms, plans);
    let of = pair(plans, &stored.list, s);
    let mut last = stored.last.max(stored.list.iter().map(|x| x.id).max().unwrap_or(0));
    let mut b = Building { of_plan: vec![Vec::new(); plans.len()], lift: vec![0.0; rooms.faces.len()], ..Building::default() };

    // One draft for each plan, and the storeys somebody made that have none.
    let mut drafts: Vec<Draft> = Vec::new();
    for (i, (p, f)) in plans.iter().zip(&facts).enumerate() {
        let mut storey = match of.get(i).copied().flatten().and_then(|k| stored.list.get(k)) {
            Some(x) => x.clone(),
            None => {
                last = last.saturating_add(1);
                Storey3d { id: last, ..Storey3d::default() }
            }
        };
        if !storey.name.is_settled() {
            storey.name = Stated3d { value: p.title.clone(), ..Stated3d::default() };
        }
        if !storey.area.is_settled() {
            let area = [s.out(p.bounds.min), s.out(p.bounds.max)];
            storey.area = Stated3d::read(
                Some(area),
                1.0,
                Why3d::new(
                    "area-walls",
                    json!({ "count": p.walls.len() }),
                    format!("{} that belong together", times(p.walls.len(), "wall", "walls")),
                ),
            );
        }
        storey.marks = marks(d, s, walls, p);
        drafts.push(Draft { storey, plan: Some(i), facts: f.clone() });
    }
    for (k, x) in stored.list.iter().enumerate() {
        let decided = [x.name.by, x.order.by, x.floor.by, x.height.by, x.area.by, x.align.by, x.used.by, x.repeat.by].contains(&StatedBy::Decided);
        if decided && !of.contains(&Some(k)) {
            drafts.push(Draft { storey: x.clone(), plan: None, facts: Facts::default() });
        }
    }
    crowd(&mut b, &drafts, plans, s, &of);
    using(&mut drafts, plans, asked.as_deref(), &stored.list, &b.crowded, o);
    let (mut used, unused): (Vec<Draft>, Vec<Draft>) = drafts.into_iter().partition(|x| x.storey.used.value);
    let ground = order(&mut used, asked.as_deref());
    names(&mut used, ground);
    let heights = Heights { usual: o.wall_height + o.slab_thickness, asked: !o.height_from_levels };
    repeats(&mut used, &heights);
    b.fits = line_up(s, walls, plans, &mut used, &stored.list, work);
    (b.datum, b.marked) = floors(s, rooms, plans, &mut used, ground, &heights);
    b.plans = used.iter().chain(&unused).filter_map(|x| Some((x.plan?, x.storey.id))).collect();
    parts(s, rooms, named, outdoors, &mut used, &mut b.lift, b.datum);
    // (Also when they were not asked for the height of the storeys.)
    let datum = used.get(ground).and_then(|x| x.facts.mark).map_or(b.datum, |m| m.0);
    for x in &used {
        b.marks.extend(x.facts.all.iter().filter_map(|(r, l)| {
            Some(super::LevelMark {
                storey: x.storey.id,
                room: named(*r),
                at: s.out(rooms.faces.get(*r)?.at),
                levels: l.iter().map(|v| s.length(clean(v - datum))).collect(),
                floor: x.storey.floor.value + s.length(b.lift.get(*r).copied().unwrap_or(0.0)),
                outdoors: outdoors(*r),
            })
        }));
    }

    // The levels that are built.
    for (k, x) in used.iter().enumerate() {
        let (floor, rise) = (x.storey.floor.value * s.mpu, x.storey.height.value * s.mpu);
        let n = x.storey.repeat.value.clamp(1, MAX_REPEAT) as usize;
        for nth in 0..n {
            if b.levels.len() >= MAX_LEVELS {
                break;
            }
            if k == ground && nth == 0 {
                b.ground = b.levels.len();
            }
            if let Some(l) = x.plan.and_then(|p| b.of_plan.get_mut(p)) {
                l.push(b.levels.len());
            }
            let name = if n == 1 {
                x.storey.name.value.clone()
            } else {
                // By the number of the title when it has one.
                let first = x.facts.several.span.map_or(1, |s| s.0.max(0) as usize);
                format!("{} ({})", x.storey.name.value, first + nth)
            };
            b.levels.push(Level { storey: k, plan: x.plan, name, floor: clean(floor + rise * nth as f64), rise });
        }
    }
    b.questions = questions(s, plans, walls, &used, &unused);
    // One that is left out stands over nothing.
    let unused = unused.into_iter().map(|x| Storey3d { align: Stated3d::default(), ..x.storey });
    b.storeys = used.into_iter().map(|x| x.storey).chain(unused).collect();
    b
}

/// Objects a plan is known by: the longest of its walls.
fn marks(d: &Drawing, s: &Sheet, walls: &[Wall], p: &Plan) -> Vec<PlanMark3d> {
    let mut long: Vec<&Wall> = p.walls.iter().filter_map(|i| walls.get(*i)).collect();
    long.sort_by(|a, b| super::poly::even(b.hi - b.lo).total_cmp(&super::poly::even(a.hi - a.lo)));
    let mut out: Vec<PlanMark3d> = Vec::new();
    for src in long.iter().flat_map(|w| &w.src) {
        let h = s.handle(*src);
        if out.len() >= MAX_PLAN_MARKS || out.iter().any(|m| m.handle == h) {
            continue;
        }
        if let Some(b) = d.model.get(h).map(|e| bidcad_doc::entity_bounds(d, e, 0)).filter(|b| !b.is_empty() && b.is_finite()) {
            out.push(PlanMark3d { handle: h, at: b.min });
        }
    }
    out
}

/// Plans in the area somebody drew around the plan of another storey.
fn crowd(b: &mut Building, drafts: &[Draft], plans: &[Plan], s: &Sheet, of: &[Option<usize>]) {
    for x in drafts.iter().filter(|x| x.storey.area.is_settled()) {
        let Some(area) = x.storey.area.value.map(Bounds2::from_points) else { continue };
        for (i, p) in plans.iter().enumerate().filter(|(i, _)| x.plan != Some(*i) && of.get(*i) == Some(&None)) {
            let own = Bounds2::from_points([s.out(p.bounds.min), s.out(p.bounds.max)]);
            if size(&own) > 0.0 && common(&area, &own) > 0.8 * size(&own) {
                b.crowded.push((x.storey.id, i));
            }
        }
    }
}

/// Decide which plans are storeys of the model.
fn using(drafts: &mut [Draft], plans: &[Plan], asked: Option<&[usize]>, stored: &[Storey3d], crowded: &[(u32, usize)], o: &PlanOptions) {
    let chosen = o.storeys.as_ref().is_some_and(|x| x.chosen);
    let mut seen: Vec<usize> = Vec::new();
    for k in 0..drafts.len() {
        let Some(x) = drafts.get(k) else { continue };
        let known = stored.iter().any(|y| y.id == x.storey.id);
        let plan = x.plan.and_then(|i| plans.get(i));
        let v = match (asked, x.plan) {
            (Some(list), Some(i)) if list.contains(&i) => {
                Stated3d::decided(true, Why3d::new("used-asked", json!({}), "it is one of the plans that were asked for"))
            }
            (Some(_), Some(_)) => Stated3d::decided(false, Why3d::new("used-not-asked", json!({}), "it is not one of the plans that were asked for")),
            _ if x.storey.used.is_settled() => {
                if x.storey.used.value {
                    seen.push(k);
                }
                continue;
            }
            _ if chosen && !known => {
                Stated3d::read(false, 1.0, Why3d::new("used-chosen-before", json!({}), "the plans to use were chosen before it was drawn"))
            }
            (_, Some(i)) if crowded.iter().any(|c| c.1 == i) => {
                Stated3d::read(false, 0.7, Why3d::new("used-crowded", json!({}), "it lies in the area of another storey"))
            }
            _ if plan.is_some_and(|p| p.other) => {
                let title = plan.map(|p| p.title.clone()).unwrap_or_default();
                Stated3d::read(
                    false,
                    0.95,
                    Why3d::new("used-no-floor-plan", json!({ "title": title }), format!("its title is \"{title}\": that is no floor plan")),
                )
            }
            _ => {
                // The same storey again: for the furniture, the pipes, the dimensions.
                let twin = x.facts.number.and_then(|n| {
                    seen.iter().filter_map(|j| Some((drafts.get(*j)?, plans.get(drafts.get(*j)?.plan?)?))).find(|(y, _)| y.facts.number == Some(n))
                });
                match (twin, plan) {
                    (Some((_, q)), Some(p)) => {
                        let alike = |a: f64, b: f64| (a - b).abs() < 0.03 * a.max(b);
                        let same = alike(p.bounds.width(), q.bounds.width()) && alike(p.bounds.height(), q.bounds.height());
                        let why = Why3d::new("used-twin", json!({ "title": q.title }), format!("the plan \"{}\" is of the same storey", q.title));
                        let why = if same { why.and("same-size", json!({}), ", and they have the same size") } else { why };
                        Stated3d::read(false, if same { 0.5 } else { 0.4 }, why)
                    }
                    (_, Some(p)) if !p.title.is_empty() => {
                        Stated3d::read(true, 1.0, Why3d::new("used-title", json!({ "title": p.title }), format!("its title is \"{}\"", p.title)))
                    }
                    _ => Stated3d::read(true, 0.9, Why3d::new("used-walls", json!({}), "it has walls and rooms like a floor plan")),
                }
            }
        };
        if v.value {
            seen.push(k);
        }
        if let Some(x) = drafts.get_mut(k) {
            x.storey.used = v;
        }
    }
}

/// Put the storeys in order from the bottom up; the answer is the position of the ground storey.
fn order(used: &mut Vec<Draft>, asked: Option<&[usize]>) -> usize {
    let below = |x: &Draft| x.facts.number.is_some_and(|n| n.0 < 0);
    let given: Vec<(u32, i32)> = used.iter().filter(|x| x.storey.order.is_settled()).map(|x| (x.storey.id, x.storey.order.value)).collect();
    let mut how: BTreeMap<u32, (f64, Why3d)> = BTreeMap::new();
    if let Some(list) = asked {
        let at = |x: &Draft| x.plan.and_then(|p| list.iter().position(|i| *i == p)).unwrap_or(usize::MAX);
        used.sort_by_key(at);
    } else if !given.is_empty() {
        // Around those whose place is settled.
        let (mut done, rest): (Vec<Draft>, Vec<Draft>) = std::mem::take(used).into_iter().partition(|x| x.storey.order.is_settled());
        done.sort_by_key(|x| (x.storey.order.value, x.storey.id));
        for x in rest {
            let floor = |y: &Draft| y.facts.mark.map(|m| m.0);
            let over = |y: &Draft| match (x.facts.number, y.facts.number) {
                (Some(a), Some(b)) if a.0 != b.0 => b.0 > a.0,
                _ => floor(&x).zip(floor(y)).is_some_and(|(a, b)| b > a + 0.5),
            };
            let sure = if x.facts.number.is_some() || x.facts.mark.is_some() { 0.9 } else { 0.4 };
            let why = if sure > DOUBT {
                Why3d::new("order-among", json!({}), "its title and its level say where it goes")
            } else {
                Why3d::new("order-unknown", json!({}), "nothing says where it goes, so it is the highest")
            };
            how.insert(x.storey.id, (sure, why));
            let at = done.iter().position(over).unwrap_or(done.len());
            done.insert(at, x);
        }
        *used = done;
    } else {
        let titled = used.iter().filter(|x| x.facts.number.is_some()).count();
        let marked = used.iter().all(|x| x.facts.mark.is_some());
        let mut levels: Vec<f64> = used.iter().filter_map(|x| x.facts.mark.map(|m| m.0)).collect();
        levels.sort_by(f64::total_cmp);
        let apart = marked && levels.windows(2).all(|w| w.last().zip(w.first()).is_some_and(|(b, a)| b - a > 1.5));
        let goes = |x: &Draft| i32::from(!x.facts.up) + i32::from(x.facts.down);
        let stairs = used.len() == 2 && used.first().map(goes) != used.get(1).map(goes);
        let alone = used.len() == 1;
        let several = used.len();
        if titled == 0 && apart {
            used.sort_by(|a, b| a.facts.mark.map_or(0.0, |m| m.0).total_cmp(&b.facts.mark.map_or(0.0, |m| m.0)));
        } else if titled == 0 && stairs {
            used.sort_by_key(goes);
        } else {
            // A plan called typical stands where the titles leave storeys out, or over all of them.
            let mut numbers: Vec<i32> = used.iter().filter_map(|x| x.facts.number).map(|n| n.0).filter(|n| *n < 50).collect();
            numbers.sort_unstable();
            let gap = numbers.windows(2).find_map(|w| w.first().zip(w.last()).filter(|(a, b)| **a >= 0 && **b - **a > 1).map(|p| *p.0));
            let typical = gap.or(numbers.last().copied()).unwrap_or(0).max(0);
            // A plan without a title comes after the one before it.
            let mut next = 0;
            let mut keyed: Vec<(i32, bool, usize, Draft)> = Vec::new();
            for (k, x) in std::mem::take(used).into_iter().enumerate() {
                let over = x.facts.number.is_none() && x.facts.several.typical;
                next = x.facts.number.map_or(next, |n| n.0);
                keyed.push((if over { typical } else { next }, over, k, x));
            }
            keyed.sort_by_key(|k| (k.0, k.1, k.2));
            used.extend(keyed.into_iter().map(|k| k.3));
        }
        let mut twice: BTreeMap<i32, usize> = BTreeMap::new();
        for n in used.iter().filter_map(|x| x.facts.number) {
            *twice.entry(n.0).or_default() += 1;
        }
        let mut under: Option<(f64, String)> = None;
        for (k, x) in used.iter().enumerate() {
            let title = &x.storey.name.value;
            let mark = x.facts.mark.map(|m| m.0);
            let mut v: (f64, Why3d) = match x.facts.number {
                _ if alone => (1.0, Why3d::new("order-only", json!({}), "it is the only floor plan")),
                Some(n) if twice.get(&n.0).is_some_and(|c| *c > 1) => {
                    let c = twice.get(&n.0).copied().unwrap_or(2);
                    (0.4, Why3d::new("order-twice", json!({ "count": c }), format!("{c} plans have a title of the same storey")))
                }
                Some(_) => (0.95, Why3d::new("order-title", json!({}), "its title says it")),
                None if x.facts.several.typical && titled > 0 => {
                    (0.8, Why3d::new("order-typical", json!({}), "it is called typical: it stands over the storeys with a title of their own"))
                }
                None if titled == 0 && apart => {
                    let m = mark.unwrap_or(0.0);
                    (0.85, Why3d::new("order-level", json!({ "level": m }), format!("{} is written on it", level_text(m))))
                }
                None if titled == 0 && stairs => {
                    let to = if goes(x) == 0 { "up" } else { "down" };
                    (0.7, Why3d::new("order-stairs", json!({ "direction": to }), format!("its stairs only go {to}")))
                }
                None => {
                    let text = format!("it has no title that names its storey, and it is number {} of {several} on the sheet", k + 1);
                    (0.4, Why3d::new("order-sheet", json!({ "number": k + 1, "count": several }), text))
                }
            };
            if let (Some(m), Some((b, name))) = (mark, &under)
                && m <= b + 0.5
                && !alone
            {
                let text = format!(
                    ", but its level {} is not over the {} of {}",
                    level_text(m),
                    level_text(*b),
                    if name.is_empty() { "the storey below".into() } else { format!("\"{name}\"") }
                );
                v = (v.0.min(0.4), v.1.and("but-level", json!({ "level": m, "below": b, "name": name }), &text));
            }
            if let Some(m) = mark {
                under = Some((m, title.clone()));
            }
            how.insert(x.storey.id, v);
        }
    }
    // Which one is the ground storey.
    let fixed = if asked.is_some() {
        None
    } else {
        used.iter().enumerate().find_map(|(i, x)| given.iter().find(|g| g.0 == x.storey.id).map(|g| i as i64 - i64::from(g.1)))
    };
    let ground = match fixed {
        Some(g) => usize::try_from(g.max(0)).unwrap_or(0),
        None if used.iter().any(|x| x.facts.number.is_some()) => used.iter().take_while(|x| below(x)).count(),
        None => {
            // The one whose level is nearest to zero.
            let near = |x: &Draft| x.facts.mark.map(|m| m.0.abs()).filter(|m| *m < 1.2);
            used.iter().enumerate().filter_map(|(i, x)| Some((near(x)?, i))).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1)
        }
    };
    let ground = ground.min(used.len().saturating_sub(1));
    for (i, x) in used.iter_mut().enumerate() {
        let value = i32::try_from(i as i64 - ground as i64).unwrap_or(0);
        if asked.is_some() {
            x.storey.order = Stated3d::decided(value, Why3d::new("order-asked", json!({}), "the plans were asked for in this order"));
        } else if x.storey.order.is_settled() {
            // (One drawn below the others moves them all up; their order stays.)
            x.storey.order.value = value;
        } else {
            let (sure, why) = how.remove(&x.storey.id).unwrap_or_default();
            x.storey.order = Stated3d::read(value, sure, why);
        }
    }
    ground
}

fn names(used: &mut [Draft], ground: usize) {
    let mut taken: BTreeSet<String> = used.iter().filter(|x| x.storey.name.is_settled()).map(|x| x.storey.name.value.to_lowercase()).collect();
    for (i, x) in used.iter_mut().enumerate() {
        if x.storey.name.is_settled() {
            continue;
        }
        let title = std::mem::take(&mut x.storey.name.value);
        let why = if title.is_empty() {
            Why3d::new("name-no-title", json!({}), "it has no title")
        } else {
            Why3d::new("name-title", json!({}), "its title")
        };
        let name = if !title.is_empty() {
            title
        } else if i == ground {
            "Ground floor".to_string()
        } else if i < ground {
            format!("Basement {}", ground - i)
        } else {
            format!("Level {}", i - ground + 1)
        };
        let free = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name} {n}"))).find(|n| !taken.contains(&n.to_lowercase()));
        let name = free.unwrap_or(name);
        taken.insert(name.to_lowercase());
        x.storey.name = Stated3d::read(name, 1.0, why);
    }
}

struct Heights {
    /// Floor to floor when nothing says it, metres.
    usual: f64,
    /// It was asked for: the levels on the plans do not count.
    asked: bool,
}

/// How many storeys each plan stands for.
fn repeats(used: &mut [Draft], h: &Heights) {
    let marks: Vec<Option<f64>> = used.iter().map(|x| x.facts.mark.map(|m| m.0)).collect();
    let numbers: Vec<Option<(i32, bool)>> = used.iter().map(|x| x.facts.number).collect();
    // With a ground floor and a first floor over it the numbers count from the ground floor;
    // otherwise the first floor is the one on the ground.
    let from_ground = numbers.iter().flatten().any(|n| *n == (0, false)) && numbers.iter().flatten().any(|n| *n == (1, true));
    let plain = most_common(
        marks
            .windows(2)
            .filter_map(|w| w.last().copied().flatten().zip(w.first().copied().flatten()))
            .map(|(b, a)| b - a)
            .filter(|r| USUAL.contains(r)),
    );
    let step = plain.map_or(h.usual, |p| p.0);
    for (i, x) in used.iter_mut().enumerate() {
        if x.storey.repeat.is_settled() {
            continue;
        }
        let rise = marks.get(i + 1).copied().flatten().zip(marks.get(i).copied().flatten()).map(|(b, a)| b - a);
        // How many storeys the titles leave from this plan to the next.
        let gap = match (numbers.get(i).copied().flatten(), numbers.get(i + 1).copied().flatten()) {
            (Some(a), Some(b)) if b.0 >= 50 && !b.1 || a.0 >= 50 && !a.1 => None,
            (Some(a), Some(b)) if a.1 == b.1 => Some(b.0 - a.0),
            (Some(a), Some(b)) if b.1 && a.0 <= 0 => Some(b.0 - a.0 - i32::from(!from_ground)),
            _ => None,
        };
        let fits = |n: i32| n > 1 && rise.is_none_or(|r| USUAL.contains(&(r / f64::from(n))));
        let to = |n: i32| u32::try_from(n).unwrap_or(1).clamp(1, MAX_REPEAT);
        let s = x.facts.several;
        x.storey.repeat = if let Some((a, b)) = s.span {
            Stated3d::read(
                to(b - a + 1),
                0.95,
                Why3d::new("repeat-title", json!({ "from": a, "to": b }), format!("its title names the storeys {a} to {b}")),
            )
        } else if let Some((n, by)) = x.facts.ladder {
            let text = format!("the levels of {n} storeys, {} m apart, are written on it", metres(by));
            Stated3d::read(n, 0.9, Why3d::new("repeat-levels", json!({ "count": n, "height": by }), text))
        } else if s.typical {
            let by_level = rise.map(|r| (r / step).round() as i32).filter(|n| *n > 0 && fits(*n) || *n == 1);
            match (gap.filter(|g| *g > 1), by_level) {
                (Some(g), _) if fits(g) => {
                    let text = "it is called typical, and the titles leave that many storeys to the next plan";
                    Stated3d::read(to(g), 0.85, Why3d::new("repeat-typical-titles", json!({}), text))
                }
                (_, Some(n)) => {
                    let text = "it is called typical, and the levels leave that many storeys to the next plan";
                    Stated3d::read(to(n), 0.75, Why3d::new("repeat-typical-levels", json!({}), text))
                }
                _ => {
                    let text = "it is called typical, but nothing says how many storeys it stands for";
                    Stated3d::read(2, 0.3, Why3d::new("repeat-typical", json!({}), text))
                }
            }
        } else {
            match gap {
                Some(g) if g > 1 && fits(g) => {
                    let n = usize::try_from(g - 1).unwrap_or(1);
                    let why = format!("the titles leave {} between it and the next plan", times(n, "storey", "storeys"));
                    let why = Why3d::new("repeat-gap", json!({ "count": n }), why);
                    Stated3d::read(to(g), if rise.is_some() { 0.55 } else { 0.45 }, why)
                }
                _ => Stated3d::read(1, 1.0, Why3d::new("repeat-one", json!({}), "one plan, one storey")),
            }
        };
    }
}

/// Wall axes of a plan, the longest first.
fn axes(walls: &[Wall], p: &Plan) -> Vec<(Vec2, Vec2)> {
    let mut v: Vec<(Vec2, Vec2)> = p.walls.iter().filter_map(|i| walls.get(*i)).map(|w| (w.c.at(w.solid[0]), w.c.at(w.solid[1]))).collect();
    v.sort_by(|a, b| b.0.dist(b.1).total_cmp(&a.0.dist(a.1)));
    v.truncate(60);
    v
}

/// How far one set of walls has to move to stand over another, with the part of its length that
/// then stands over walls: the likeliest first.
pub(super) fn shifts(below: &[(Vec2, Vec2)], above: &[(Vec2, Vec2)], m: &Bounds2, n: &Bounds2, work: &mut Work) -> Vec<(f64, Vec2)> {
    // Shifts that lay a wall of one plan over a parallel one of the other, by direction.
    let vote = |axis: Vec2| -> Vec<f64> {
        let mut bins: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
        for (p0, p1) in below {
            for (q0, q1) in above {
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
    xs.extend([m.min.x - n.min.x, m.max.x - n.max.x]);
    ys.extend([m.min.y - n.min.y, m.max.y - n.max.y]);
    let mut best: Vec<(f64, f64, Vec2)> = Vec::new();
    for x in &xs {
        for y in &ys {
            let t = Vec2::new(*x, *y);
            if !work.take((below.len() * above.len()) as u64 / 4 + 1) {
                break;
            }
            let part = over_walls(below, above, t);
            // With equal support, the nearer to lying over each other.
            let far = (n.center() + t).dist(m.center());
            best.push((part.0 - 0.2 * far, part.0 / part.1.max(1e-9), t));
        }
    }
    // (The first of equals, as they were tried.)
    best.sort_by(|a, b| if (a.0 - b.0).abs() <= 1e-9 { std::cmp::Ordering::Equal } else { b.0.total_cmp(&a.0) });
    let mut out: Vec<(f64, Vec2)> = Vec::new();
    for (_, part, t) in best {
        if out.len() < 6 && !out.iter().any(|x| x.1.dist(t) < 0.1) {
            out.push((part.min(1.0), t));
        }
    }
    if out.is_empty() {
        out.push((0.0, m.min - n.min));
    }
    out
}

/// The length of the walls `above`, moved by `t`, that stands over the walls `below`, and all of
/// it.
pub(super) fn over_walls(below: &[(Vec2, Vec2)], above: &[(Vec2, Vec2)], t: Vec2) -> (f64, f64) {
    let (mut v, mut all) = (0.0, 0.0);
    for (q0, q1) in above {
        let (q0, q1) = (*q0 + t, *q1 + t);
        let d = (q1 - q0).normalized();
        let l = q0.dist(q1);
        all += l;
        let mut own = 0.0;
        for (p0, p1) in below {
            if d.cross(*p0 - q0).abs() < 0.03 && d.cross(*p1 - q0).abs() < 0.03 {
                let (s, e) = ((*p0 - q0).dot(d), (*p1 - q0).dot(d));
                own += (s.max(e).min(l) - s.min(e).max(0.0)).max(0.0);
            }
        }
        v += own;
    }
    (v, all)
}

/// Marks of building axes around a plan: a short name in a circle.
fn axis_marks(s: &Sheet, p: &Plan) -> BTreeMap<String, Vec2> {
    let near = p.bounds.expand(6.0);
    let rings: Vec<(Vec2, f64)> = s
        .circles
        .iter()
        .filter(|c| (0.12..=1.2).contains(&c.1) && near.contains(c.0) && !p.bounds.contains(c.0))
        .map(|c| (c.0, c.1))
        .take(400)
        .collect();
    let mut out: BTreeMap<String, Vec2> = BTreeMap::new();
    let mut twice = BTreeSet::new();
    for t in s.texts.iter().filter(|t| (1..=3).contains(&t.value.trim().chars().count())) {
        if let Some((c, r)) = rings.iter().find(|(c, r)| c.dist(t.p) < 1.1 * r) {
            let name = t.value.trim().to_uppercase();
            // (The same axis has a mark at each of its ends: which one it is cannot be told.)
            if out
                .insert(
                    format!(
                        "{name}{}",
                        if (c.x - p.bounds.center().x).abs() * p.bounds.height() > (c.y - p.bounds.center().y).abs() * p.bounds.width() {
                            "-"
                        } else {
                            "|"
                        }
                    ),
                    *c,
                )
                .is_some_and(|o| o.dist(*c) > *r)
            {
                twice.insert(name);
            }
        }
    }
    out.retain(|k, _| !twice.contains(k.trim_end_matches(['-', '|'])));
    out
}

/// The shift that lays the axes of one plan over those of the other, with their names.
fn by_axes(a: &BTreeMap<String, Vec2>, b: &BTreeMap<String, Vec2>) -> Option<(Vec2, Vec<String>)> {
    let one = |upright: bool| {
        let end = if upright { '|' } else { '-' };
        let all: Vec<(f64, &String)> = b
            .iter()
            .filter(|(k, _)| k.ends_with(end))
            .filter_map(|(k, q)| a.get(k).map(|p| (if upright { p.x - q.x } else { p.y - q.y }, k)))
            .collect();
        let (first, _) = all.first()?;
        (all.len() > 1 && all.iter().all(|(v, _)| (v - first).abs() < 0.05))
            .then(|| (*first, all.iter().map(|x| x.1.trim_end_matches(end).to_string()).collect::<Vec<_>>()))
    };
    let (x, y) = (one(true)?, one(false)?);
    Some((Vec2::new(x.0, y.0), x.1.into_iter().chain(y.1).take(8).collect()))
}

/// The box of the stair lines of a plan.
fn stair_box(s: &Sheet, p: &Plan) -> Bounds2 {
    let own = s.lines.iter().filter(|l| s.role(l.tag) == LayerRole::Stair && p.bounds.contains(l.a.mid(l.b)));
    Bounds2::from_points(own.flat_map(|l| [l.a, l.b]).take(5_000))
}

/// How far the plan of each stored storey was moved over the first one: which storey is below
/// which can be another one now.
fn stood(stored: &[Storey3d], mpu: f64) -> BTreeMap<u32, Vec2> {
    let mut out = BTreeMap::new();
    let mut at = Vec2::ZERO;
    for x in stored.iter().filter(|x| x.area.value.is_some()) {
        match x.align.value {
            Some([here, there]) => at += (there - here) * mpu,
            None if out.is_empty() => {}
            None => continue,
        }
        out.insert(x.id, at);
    }
    out
}

/// Move the storeys over the lowest one, so that what stands over each other coincides.
fn line_up(s: &Sheet, walls: &[Wall], plans: &mut [Plan], used: &mut [Draft], stored: &[Storey3d], work: &mut Work) -> Vec<super::Fit> {
    let into = |p: Vec2| (p - s.origin) * s.mpu;
    let mut fits = Vec::new();
    let stood = stood(stored, s.mpu);
    let mut placed: Vec<(u32, Vec2)> = Vec::new();
    let mut first: Option<Plan> = None;
    let mut below: Option<Plan> = None;
    for x in used.iter_mut() {
        let Some(p) = x.plan.and_then(|i| plans.get_mut(i)) else { continue };
        let Some(low) = &below else {
            // The lowest stays where it is drawn.
            p.moved = Vec2::ZERO;
            x.storey.align = Stated3d::read(None, 1.0, Why3d::new("align-lowest", json!({}), "it is the lowest storey"));
            placed.push((x.storey.id, p.moved));
            (first, below) = (Some(p.clone()), Some(p.clone()));
            continue;
        };
        if let (true, Some([here, there])) = (x.storey.align.is_settled(), x.storey.align.value) {
            p.moved = low.moved + into(there) - into(here);
            // It stays where it was in the building when another storey is under it now.
            let was = stood.get(&x.storey.id).and_then(|own| placed.iter().rev().find_map(|(id, at)| Some(*at + *own - *stood.get(id)?)));
            if let Some(at) = was.filter(|at| at.dist(p.moved) > 1e-6) {
                p.moved = at;
                x.storey.align.value = Some([here, s.out(into(here) + at - low.moved)]);
            }
            let (under, own, now) = (axes(walls, low), axes(walls, p), p.moved - low.moved);
            let (over, all) = over_walls(&under, &own, now);
            if let Some((best, t)) = shifts(&under, &own, &low.bounds, &p.bounds, work).first().copied() {
                let corner = p.bounds.min;
                let part = over / all.max(1e-9);
                fits.push(super::Fit { storey: x.storey.id, part, best: best.max(part), here: s.out(corner), there: s.out(corner + t) });
            }
            placed.push((x.storey.id, p.moved));
            below = Some(p.clone());
            continue;
        }
        let own = axes(walls, p);
        let base = first.as_ref().unwrap_or(low);
        let mut found = shifts(&axes(walls, base), &own, &base.bounds, &p.bounds, work);
        for f in &mut found {
            f.1 += base.moved;
        }
        // A tower over a wide base has more in common with the storey below it.
        if found.first().is_none_or(|f| f.0 < 0.5) && !std::ptr::eq(base, low) {
            let mut more = shifts(&axes(walls, low), &own, &low.bounds, &p.bounds, work);
            for f in &mut more {
                f.1 += low.moved;
            }
            if more.first().zip(found.first()).is_some_and(|(a, b)| a.0 > b.0) {
                found = more;
            }
        }
        let (part, mut moved) = found.first().copied().unwrap_or_default();
        let grid = by_axes(&axis_marks(s, low), &axis_marks(s, p)).map(|(t, n)| (t + low.moved, n));
        let same = {
            let (a, b) = (low.bounds, p.bounds);
            let t = moved - low.moved;
            (a.min - (b.min + t)).len() < 0.1 && (a.max - (b.max + t)).len() < 0.1
        };
        let percent = (part * 100.0).round();
        let over = |code: &str, only: &str| {
            Why3d::new(code, json!({ "percent": percent }), format!("{only}{percent} % of its walls stand over walls of the storey below"))
        };
        let mut v: (f64, Why3d) = match &grid {
            Some((t, names)) => {
                moved = if t.dist(moved) < 0.06 { moved } else { *t };
                (
                    0.95,
                    Why3d::new("align-axes", json!({ "names": names }), format!("the axes {} of both plans lie over each other", names.join(", "))),
                )
            }
            None if part >= 0.5 => (0.95, over("align-walls", "")),
            None if same => (0.85, Why3d::new("align-outline", json!({}), "both plans have the same outline")),
            None if part >= 0.3 => (0.7, over("align-walls", "")),
            None => (0.4, over("align-few-walls", "only ")),
        };
        // Another place that is nearly as good.
        if let (None, false, Some(r)) = (&grid, same, found.get(1))
            && part > 0.0
            && r.0 > 0.93 * part
            && r.1.dist(moved) > 0.3
        {
            let away = r.1.dist(moved);
            let text = format!(", but it would stand as well {} m away", metres(away));
            v = (v.0.min(0.5), v.1.and("but-also", json!({ "distance": clean(away) }), &text));
        }
        let (a, b) = (stair_box(s, low), stair_box(s, p));
        if !a.is_empty()
            && !b.is_empty()
            && common(&Bounds2::new(a.min + low.moved, a.max + low.moved), &Bounds2::new(b.min + moved, b.max + moved)) > 0.3 * size(&b).min(size(&a))
        {
            v = (v.0.max(0.7), v.1.and("and-stairs", json!({}), ", and the stairs of both are in the same place"));
        }
        p.moved = moved;
        placed.push((x.storey.id, moved));
        let here = p.bounds.min;
        x.storey.align = Stated3d::read(Some([s.out(here), s.out(here + moved - low.moved)]), v.0, v.1);
        below = Some(p.clone());
    }
    fits
}

/// Floor levels and heights. The answer is the level written on the ground floor, and whether the
/// plans say how high a storey is.
fn floors(s: &Sheet, rooms: &Rooms, plans: &[Plan], used: &mut [Draft], ground: usize, h: &Heights) -> (f64, bool) {
    let n: Vec<f64> = used.iter().map(|x| f64::from(x.storey.repeat.value.max(1))).collect();
    let mut mark: Vec<Option<(f64, usize)>> = used.iter().map(|x| if h.asked { None } else { x.facts.mark }).collect();
    let at = |k: usize, r: usize| Some(rooms.faces.get(r)?.at + plans.get(used.get(k)?.plan?)?.moved);
    let face = |r: usize| rooms.faces.get(r);
    // Rooms with a level of their own can be most of a storey: compare what stands over each other.
    for k in 1..used.len() {
        let (Some((a, _)), Some(x), Some(y)) = (mark.get(k - 1).copied().flatten(), used.get(k - 1), used.get(k)) else { continue };
        if h.asked {
            break;
        }
        let moved = |x: &Draft| x.plan.and_then(|p| plans.get(p)).map(|p| p.moved).unwrap_or_default();
        let over = most_common(y.facts.marks.iter().filter_map(|(r, v)| {
            let p = at(k, *r)? - moved(x);
            x.facts.marks.iter().find(|(q, _)| face(*q).is_some_and(|f| point_in_polygon(&f.axis, p))).map(|m| v - m.1)
        }));
        if let Some((rise, _)) = over
            && let Some(c) = Some(y.facts.marks.iter().filter(|m| (m.1 - a - rise).abs() < 0.011).count()).filter(|c| *c > 0)
            && let Some(m) = mark.get_mut(k)
        {
            *m = Some((clean(a + rise), c));
        }
    }
    let datum = mark.get(ground).copied().flatten().map_or(0.0, |m| m.0);
    let total = |a: usize, b: usize| n.get(a..b).map_or(1.0, |l| l.iter().sum::<f64>()).max(1.0);
    // What the levels say of the height of each storey: between it and the next with a level.
    let said: Vec<Option<(f64, usize, usize)>> = (0..used.len())
        .map(|i| {
            let a = (0..=i).rev().find(|k| mark.get(*k).is_some_and(Option::is_some))?;
            let b = (i + 1..used.len()).find(|k| mark.get(*k).is_some_and(Option::is_some))?;
            let (lo, hi) = (mark.get(a).copied().flatten()?.0, mark.get(b).copied().flatten()?.0);
            Some((clean((hi - lo) / total(a, b)), a, b))
        })
        .collect();
    let usual = most_common(said.iter().flatten().map(|x| x.0).filter(|r| USUAL.contains(r)));
    let label = |used: &[Draft], k: usize| used.get(k).map(|x| x.storey.name.value.clone()).unwrap_or_default();
    // The height of a storey without what is settled.
    let height = |used: &[Draft], i: usize| -> (f64, f64, Why3d) {
        let last = i + 1 == used.len();
        if h.asked {
            return (h.usual, 1.0, Why3d::new("height-asked", json!({}), "the height that was asked for"));
        }
        if let Some((_, by)) = used.get(i).and_then(|x| x.facts.ladder) {
            let text = format!("the levels written on its plan are {} m apart", metres(by));
            return (by, 0.9, Why3d::new("height-levels", json!({ "height": by }), text));
        }
        if let Some((r, a, b)) = said.get(i).copied().flatten().filter(|x| POSSIBLE.contains(&x.0)) {
            let (lo, hi) = (mark.get(a).copied().flatten().unwrap_or_default(), mark.get(b).copied().flatten().unwrap_or_default());
            let text = format!(
                "{} is written in {} and {} in \"{}\"",
                level_text(lo.0),
                if a == i { "its rooms".to_string() } else { format!("\"{}\"", label(used, a)) },
                level_text(hi.0),
                label(used, b)
            );
            let params = json!({ "low": lo.0, "lowIn": if a == i { None } else { Some(label(used, a)) }, "high": hi.0, "highIn": label(used, b) });
            let why = Why3d::new("height-between", params, text);
            let sure = match (USUAL.contains(&r), b - a) {
                (false, _) => 0.5,
                (_, 1) => 0.95,
                _ => 0.8,
            };
            return (r, sure, if sure < DOUBT { why.and("unusual", json!({}), ": that is unusual for one storey") } else { why });
        }
        // As the one next to it; basements are not like what is over them.
        let like = |k: usize| said.get(k).copied().flatten().map(|x| x.0).filter(|r| USUAL.contains(r));
        let nearest = (0..used.len()).filter(|k| *k != i && like(*k).is_some()).min_by_key(|k| ((*k < ground) != (i < ground), k.abs_diff(i), *k));
        if let Some((k, r)) = nearest.and_then(|k| Some((k, like(k)?))) {
            let name = label(used, k);
            let text = format!("as \"{name}\": its own plan does not say it");
            return (r, 0.7, Why3d::new("height-like", json!({ "name": name }), text));
        }
        if said.get(i).copied().flatten().is_some() {
            return (h.usual, 0.4, Why3d::new("height-impossible", json!({}), "the levels on the plans leave no height a storey can have"));
        }
        // Nothing stands on the last one.
        let sure = if last { 0.65 } else { 0.4 };
        (h.usual, sure, Why3d::new("height-usual", json!({}), "a usual height: the plans do not say it"))
    };
    let k = s.mpu;
    // (A height that was set moves a storey away from the level written on it.)
    let floor_why = |i: usize, at: f64| {
        let (m, c) = mark.get(i).copied().flatten().filter(|m| (m.0 - datum - at).abs() < 0.011)?;
        Some(Why3d::new("floor-rooms", json!({ "level": m, "count": c }), format!("{} is written in {c} of its rooms", level_text(m))))
    };
    // The ground floor.
    let mut z: Vec<f64> = vec![0.0; used.len()];
    let start = used.get(ground).filter(|x| x.storey.floor.is_settled()).map_or(0.0, |x| x.storey.floor.value * k);
    if let Some(v) = z.get_mut(ground) {
        *v = start;
    }
    if let Some(x) = used.get_mut(ground).filter(|x| !x.storey.floor.is_settled()) {
        let why = match mark.get(ground).copied().flatten() {
            Some((m, _)) if m.abs() > 0.005 => {
                let text = format!("the heights of the model count from the ground floor; {} is written on its plan", level_text(m));
                Why3d::new("floor-ground-level", json!({ "level": m }), text)
            }
            _ => Why3d::new("floor-ground", json!({}), "the heights of the model count from the ground floor"),
        };
        x.storey.floor = Stated3d::read(s.length(start), 1.0, why);
    }
    // Up from it, and down from it.
    let count = used.len();
    let steps = (ground..count).map(|i| (i, true)).chain((0..ground).rev().map(|i| (i, false)));
    for (i, up) in steps {
        let times_n = n.get(i).copied().unwrap_or(1.0);
        let here = z.get(i).copied().unwrap_or(0.0);
        let read = height(used, i);
        let settled = used.get(i).filter(|x| x.storey.height.is_settled() && x.storey.height.value > 0.0).map(|x| x.storey.height.value * k);
        // The floor on the other side of it: that of the next storey, or its own when going down.
        let other = if up { i + 1 } else { i };
        let from = if up { here } else { z.get(i + 1).copied().unwrap_or(0.0) };
        let fixed = used.get(other).filter(|x| x.storey.floor.is_settled()).map(|x| x.storey.floor.value * k);
        let fixed = fixed.map(|f| if up { (f - from) / times_n } else { (from - f) / times_n }).filter(|r| *r > 0.5);
        let rise = clean(fixed.or(settled).unwrap_or(read.0));
        let to = clean(if up { from + rise * times_n } else { from - rise * times_n });
        if let Some(v) = z.get_mut(other) {
            *v = to;
        }
        let (name, next) = (label(used, i), label(used, i + 1));
        if let Some(x) = used.get_mut(i) {
            let out = s.length(rise);
            if x.storey.height.is_settled() {
                // (Both can only differ in a damaged file.)
                x.storey.height.value = out;
            } else if fixed.is_some() {
                let why = if up {
                    let text = format!("the floors of \"{name}\" and \"{next}\" are set");
                    Why3d::new("height-floors", json!({ "name": name, "next": next }), text)
                } else {
                    Why3d::new("height-floor", json!({ "name": name }), format!("the floor of \"{name}\" is set"))
                };
                x.storey.height = Stated3d::read(out, 0.95, why);
            } else {
                x.storey.height = Stated3d::read(out, read.1, read.2);
            }
        }
        let why = floor_why(other, to);
        let sure = used.get(i).map_or(0.0, |x| if x.storey.height.is_settled() { 1.0 } else { x.storey.height.sure });
        if let Some(x) = used.get_mut(other).filter(|x| !x.storey.floor.is_settled()) {
            let why = why.unwrap_or_else(|| {
                let (code, words, of) = if up { ("floor-over", "over the floor of", &name) } else { ("floor-under", "under the floor of", &next) };
                let by = clean(rise * times_n);
                Why3d::new(code, json!({ "height": by, "name": of }), format!("{} m {words} \"{of}\"", metres(by)))
            });
            x.storey.floor = Stated3d::read(s.length(to), sure.max(0.6), why);
        }
    }
    (datum, usual.is_some())
}

/// Rooms whose own level is far from that of their storey.
fn parts(
    s: &Sheet,
    rooms: &Rooms,
    named: &dyn Fn(usize) -> String,
    outdoors: &dyn Fn(usize) -> bool,
    used: &mut [Draft],
    lift: &mut [f64],
    datum: f64,
) {
    for x in used.iter_mut().filter(|x| x.plan.is_some()) {
        let floor = x.storey.floor.value * s.mpu;
        if !x.storey.parts.is_settled() {
            // What the storey's own rooms are marked with.
            let most = x
                .facts
                .marks
                .iter()
                .map(|m| m.1 - datum)
                .min_by(|a, b| (a - floor).abs().total_cmp(&(b - floor).abs()))
                .filter(|m| (m - floor).abs() < 0.3);
            let base = most.unwrap_or(floor);
            let mut of: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
            if most.is_some() && x.facts.ladder.is_none() {
                for (r, m) in x.facts.marks.iter().filter(|(r, _)| !outdoors(*r)) {
                    let by = m - datum - base;
                    if PART.contains(&by.abs()) {
                        of.entry((by * 100.0).round() as i64).or_default().push(*r);
                    }
                }
            }
            let mut why = Why3d::default();
            for (by, list) in &of {
                let names: Vec<String> = list.iter().take(6).map(|r| named(*r)).collect();
                let level = clean(base + datum + *by as f64 / 100.0);
                let text = format!("{}{} is written in {}", if why.text.is_empty() { "" } else { "; " }, level_text(level), names.join(", "));
                why = why.and("part-level", json!({ "level": level, "rooms": names }), &text);
            }
            let value = of
                .into_iter()
                .map(|(by, list)| StoreyPart3d {
                    floor: s.length(clean(floor + by as f64 / 100.0)),
                    rooms: list.iter().filter_map(|r| rooms.faces.get(*r)).map(|f| s.out(f.at)).collect(),
                })
                .collect::<Vec<_>>();
            x.storey.parts = Stated3d::read(value.clone(), if value.is_empty() { 1.0 } else { 0.9 }, why);
        }
        for p in &x.storey.parts.value {
            for r in p.rooms.iter().filter_map(|q| rooms.at((*q - s.origin) * s.mpu)) {
                if let Some(l) = lift.get_mut(r) {
                    *l = clean(p.floor * s.mpu - floor);
                }
            }
        }
    }
}

/// What has to be answered before the storeys can be built without guessing.
fn questions(s: &Sheet, plans: &[Plan], walls: &[Wall], used: &[Draft], unused: &[Draft]) -> Vec<Question> {
    let mut out: Vec<Question> = Vec::new();
    let ask = |what: Asked, x: &Storey3d, (sure, why): (f64, Why3d), params: Value, text: String, options: Vec<Answer>| Question {
        id: format!("{}:{}", what.word(), x.id),
        what,
        storey: Some(x.id),
        text,
        said: Worded3d::new(&format!("storey-{}", what.word()), params),
        why: why.text,
        reasons: why.codes,
        sure,
        area: x.area.value,
        options,
    };
    let answer = |code: &str, params: Value, text: String, proposed: bool, decision: Decision| Answer {
        text,
        said: Worded3d::new(code, params),
        proposed,
        decision,
    };
    for x in unused.iter().filter(|x| unsure(&x.storey.used)) {
        let title = x.plan.and_then(|p| plans.get(p)).map(|p| p.title.clone()).unwrap_or_default();
        let id = x.storey.id;
        out.push(ask(
            Asked::Used,
            &x.storey,
            (x.storey.used.sure, x.storey.used.reason()),
            json!({ "title": title }),
            format!("Is the plan \"{title}\" a storey of its own?"),
            vec![
                answer("used-no", json!({}), "No: leave it out".into(), true, Decision::Used { storey: id, used: false }),
                answer("used-yes", json!({}), "Yes: it is one more storey".into(), false, Decision::Used { storey: id, used: true }),
            ],
        ));
    }
    // One question for the order of all of them.
    if used.len() > 1
        && let Some(x) = used.iter().filter(|x| unsure(&x.storey.order)).min_by(|a, b| a.storey.order.sure.total_cmp(&b.storey.order.sure))
    {
        let ids: Vec<u32> = used.iter().map(|x| x.storey.id).collect();
        let list = |r: bool| {
            let mut l: Vec<String> = used.iter().map(|x| x.storey.name.value.clone()).collect();
            if r {
                l.reverse();
            }
            l
        };
        let both = |r: bool, d: Decision| answer("order", json!({ "names": list(r) }), list(r).join(", "), !r, d);
        let why = x.storey.order.reason();
        let mut q = ask(
            Asked::Order,
            &x.storey,
            (x.storey.order.sure, Why3d { text: format!("{}: {}", x.storey.name.value, why.text), ..why }),
            json!({ "name": x.storey.name.value }),
            "In which order do the plans stand over each other, from the bottom up?".into(),
            vec![both(false, Decision::Order { storeys: ids.clone() }), both(true, Decision::Order { storeys: ids.iter().rev().copied().collect() })],
        );
        (q.id, q.storey, q.area) = ("order".into(), None, None);
        out.push(q);
    }
    let mut under: Option<&Draft> = None;
    for (i, x) in used.iter().enumerate() {
        let (id, name) = (x.storey.id, &x.storey.name.value);
        if unsure(&x.storey.repeat) {
            let n = x.storey.repeat.value;
            let mut list: Vec<u32> = vec![n, 1, 2, 3, 4, 5];
            list.sort_unstable();
            list.dedup();
            let options = list
                .into_iter()
                .map(|k| {
                    let text = if k == 1 { "Only one".into() } else { format!("{k} equal storeys") };
                    answer("repeat", json!({ "times": k }), text, k == n, Decision::Repeat { storey: id, times: k })
                })
                .collect();
            out.push(ask(
                Asked::Repeat,
                &x.storey,
                (x.storey.repeat.sure, x.storey.repeat.reason()),
                json!({ "name": name }),
                format!("How many storeys does the plan of \"{name}\" stand for?"),
                options,
            ));
        }
        // The height above the last storey decides nothing but its walls.
        if unsure(&x.storey.height) && i + 1 < used.len() {
            let h = clean(x.storey.height.value * s.mpu);
            let mut list: Vec<f64> = vec![h];
            let half = clean(h / 2.0);
            if h > *USUAL.end() {
                // Two storeys with one plan between them.
                let set = Decision::Repeat { storey: id, times: x.storey.repeat.value.saturating_mul(2) };
                let options = vec![
                    answer(
                        "height-one",
                        json!({ "height": h }),
                        format!("{} m: it is one high storey", metres(h)),
                        true,
                        Decision::Height { storey: id, height: h },
                    ),
                    answer("height-two", json!({ "height": half }), format!("Two storeys of {} m with the same plan", metres(half)), false, set),
                ];
                out.push(ask(
                    Asked::Height,
                    &x.storey,
                    (x.storey.height.sure, x.storey.height.reason()),
                    json!({ "name": name }),
                    format!("How high is \"{name}\" from floor to floor?"),
                    options,
                ));
            } else {
                list.extend([2.7, 3.0, 3.2, 3.5].into_iter().filter(|v| (v - h).abs() > 0.02));
                let options = list
                    .iter()
                    .map(|v| {
                        answer("height", json!({ "height": v }), format!("{} m", metres(*v)), *v == h, Decision::Height { storey: id, height: *v })
                    })
                    .collect();
                out.push(ask(
                    Asked::Height,
                    &x.storey,
                    (x.storey.height.sure, x.storey.height.reason()),
                    json!({ "name": name }),
                    format!("How high is \"{name}\" from floor to floor?"),
                    options,
                ));
            }
        }
        if x.plan.is_some() {
            if let (true, Some(low), Some([here, now])) = (unsure(&x.storey.align), under, x.storey.align.value) {
                let mut options =
                    vec![answer("align-proposed", json!({}), "As it is proposed".into(), true, Decision::Align { storey: id, here, there: now })];
                let own = |d: &Draft| d.plan.and_then(|p| plans.get(p));
                if let (Some(p), Some(q)) = (own(x), own(low)) {
                    let (a, b) = (q.bounds, p.bounds);
                    let corner = |l: bool, d: bool| {
                        let at = |b: &Bounds2| Vec2::new(if l { b.min.x } else { b.max.x }, if d { b.min.y } else { b.max.y });
                        (at(&b), at(&a))
                    };
                    let moved = p.moved - q.moved;
                    let mut other = |code: &str, params: Value, text: String, h: Vec2, t: Vec2| {
                        if (t - h).dist(moved) > 0.1 && options.len() < 7 {
                            options.push(answer(code, params, text, false, Decision::Align { storey: id, here: s.out(h), there: s.out(t) }));
                        }
                    };
                    let mut work = Work::new();
                    for (part, t) in shifts(&axes(walls, q), &axes(walls, p), &a, &b, &mut work).into_iter().take(3) {
                        let percent = (part * 100.0).round();
                        let text = format!("With {percent} % of its walls over those below");
                        other("align-walls", json!({ "percent": percent }), text, b.min, b.min + t);
                    }
                    for (which, l, d) in
                        [("lower left", true, true), ("lower right", false, true), ("upper left", true, false), ("upper right", false, false)]
                    {
                        let (h, t) = corner(l, d);
                        other("align-corners", json!({ "corner": which }), format!("With the {which} corners over each other"), h, t);
                    }
                }
                let text = format!("Where does \"{name}\" stand over \"{}\"?", low.storey.name.value);
                let params = json!({ "name": name, "below": low.storey.name.value });
                out.push(ask(Asked::Align, &x.storey, (x.storey.align.sure, x.storey.align.reason()), params, text, options));
            }
            under = Some(x);
        }
    }
    out
}

/// Move the storeys on the sheet to where their plans are now: the objects each plan is known by
/// tell how far it went. Whether anything moved.
pub(super) fn follow(d: &Drawing, l: &mut Storeys3d) -> bool {
    let mut any = false;
    let mut below: Option<Vec2> = None;
    for x in &mut l.list {
        let by = went(d, &x.marks);
        if let Some(t) = by {
            any = true;
            for p in x.area.value.iter_mut().flatten() {
                *p += t;
            }
            for p in x.parts.value.iter_mut().flat_map(|p| &mut p.rooms) {
                *p += t;
            }
            for m in &mut x.marks {
                m.at += t;
            }
        }
        if let Some([here, there]) = &mut x.align.value {
            *here += by.unwrap_or_default();
            *there += below.unwrap_or_default();
            any |= below.is_some();
        }
        if x.used.value && x.area.value.is_some() {
            below = by;
        }
    }
    any
}

/// How far the objects went, when most of them went together.
fn went(d: &Drawing, marks: &[PlanMark3d]) -> Option<Vec2> {
    let now: Vec<Vec2> = marks
        .iter()
        .filter_map(|m| {
            let b = bidcad_doc::entity_bounds(d, d.model.get(m.handle)?, 0);
            (!b.is_empty() && b.is_finite()).then(|| b.min - m.at)
        })
        .collect();
    let same = |a: Vec2, b: Vec2| a.dist(b) <= 1e-9 * (1.0 + a.len()) + 1e-6;
    let best = now.iter().map(|a| (now.iter().filter(|b| same(*a, **b)).count(), *a)).max_by_key(|x| x.0)?;
    // Without the noise of a subtraction far from the origin.
    let clean = |v: f64| if v.abs() < 1e9 { (v * 1e6).round() / 1e6 } else { v };
    (best.0 * 2 > now.len() && best.1.len() > 1e-6).then(|| Vec2::new(clean(best.1.x), clean(best.1.y)))
}
