//! What the plan gives now against what it gave before, and what has to be done to the drawing
//! for its model to follow. Nothing here changes the drawing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bidcad_color::Color;
use bidcad_doc::{Drawing, Entity, EntityKind, FromPlan3d, Handle, Level3d, Model3d, PlanGave3d, PlanMade3d, PlanRun3d, Shape3d, Storeys3d};
use bidcad_geom::{Bounds2, Mat4, Vec2};
use bidcad_scene::plan::{self, PlanChoice, PlanObject, PlanOptions, PlanResult};
use serde_json::{Value, json};

use super::merge::{Merged, Prop, Sides, merge};
use super::pairs::{Storey, Thing, middle, pairs, same_place};
use super::shape::{as_before, same_growth};
use crate::cmd::model3d::storeys::{self, Read, Said};
use crate::cmd::model3d::{check, complete, document::Ids, from_plan, per_metre};
use crate::order::Arrange as _;
use crate::{Result, Session};

/// Most objects gone from the plan whose changes by hand are kept for their return.
const MAX_GONE: usize = 500;
/// What counts as the same place, metres: twice the last digit the recognition gives.
const SAME_PLACE: f64 = 2e-6;

/// Something to do to the drawing.
#[derive(Clone, Debug)]
pub enum Op {
    Set {
        handle: Handle,
        model: Box<Model3d>,
        layer: Option<String>,
    },
    Remove(Handle),
    /// A new object, for the entry `made` of the run `run`.
    Add {
        run: usize,
        made: usize,
        model: Box<Model3d>,
        layer: String,
    },
    /// The plan has it again: the object comes back as it was, with its handle.
    Back(Arc<Entity>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Changed,
    New,
    Gone,
    Back,
}

/// What happens to one object.
#[derive(Clone, Debug)]
pub struct Change {
    pub how: How,
    /// `None` for a new object that is not in the drawing yet.
    pub handle: Option<Handle>,
    pub name: String,
    pub what: Vec<Prop>,
    pub sources: Vec<Handle>,
}

/// Something people should look at.
#[derive(Clone, Debug)]
pub struct Note {
    pub handle: Option<Handle>,
    pub name: String,
    pub text: String,
    /// Which sentence it is and what goes into it, for an interface in another language.
    pub code: &'static str,
    pub params: Value,
    pub suggestion: &'static str,
    pub sources: Vec<Handle>,
}

/// Whether the plan does not say it and the recognition only chose it: how strong a lamp is, where
/// the lamps of a room without any drawn are, and how it is looked at. What a person made of it is
/// no contradiction to the plan, so there is nothing to ask.
fn own_choice(d: &Drawing, x: &PlanObject, what: &Prop) -> bool {
    match &x.model.shape {
        Shape3d::Camera { .. } => true,
        Shape3d::Component { id, .. } if id.starts_with("lamp.") => {
            // One that is drawn comes from its symbol, the others from the name of the room.
            let word = |h: &Handle| d.entity(*h).is_none_or(|e| matches!(e.kind, EntityKind::Text(_) | EntityKind::MText(_)));
            ["power", "white"].contains(&what.key.as_str()) || x.sources.iter().all(word)
        }
        _ => false,
    }
}

/// The parameters of a sentence about an object, with its name.
fn with_name(name: &str, more: Value) -> Value {
    let mut v = more;
    if let Some(o) = v.as_object_mut() {
        o.insert("name".into(), json!(name));
    }
    v
}

/// Everything an update does.
#[derive(Clone, Debug, Default)]
pub struct Update {
    pub link: FromPlan3d,
    pub ops: Vec<Op>,
    pub changes: Vec<Change>,
    pub notes: Vec<Note>,
    /// Objects erased from the model by hand that the plan still has.
    pub erased: usize,
    pub levels: Option<Vec<Level3d>>,
    pub north: Option<f64>,
    pub ground_level: Option<f64>,
    pub sun: Option<bool>,
    /// The camera to show when the active one goes: its run and entry.
    pub camera: Option<(usize, usize)>,
    /// What was read of the plan for each run, and with what.
    pub found: Vec<(PlanOptions, Arc<PlanResult>)>,
    /// The storeys as they are read now, and as the drawing has to keep them.
    pub read: Option<Read>,
    pub storeys: Option<Storeys3d>,
    /// Something that was decided about them is not kept yet.
    pub settled: bool,
    /// Why nothing can be done, in a sentence.
    pub refused: Option<String>,
}

impl Update {
    pub fn count(&self, how: How) -> usize {
        self.changes.iter().filter(|c| c.how == how).count()
    }
}

/// How the update is asked for.
#[derive(Default)]
pub struct Ask<'a> {
    /// Options of the recognition that replace the remembered ones.
    pub options: Option<&'a Value>,
    /// Bring back what was erased from the model by hand.
    pub restore: bool,
    /// What is said to the questions about the storeys.
    pub said: Said<'a>,
}

/// The model of an entity of model space.
pub fn model_of(d: &Drawing, h: Handle) -> Option<(&Arc<Entity>, &Model3d)> {
    let e = d.model.get(h)?;
    match &e.kind {
        EntityKind::Model3d(m) => Some((e, m)),
        _ => None,
    }
}

/// The remembered settings of a run for the drawing as it is now.
fn settings(d: &Drawing, run: &PlanRun3d) -> PlanOptions {
    let mut o: PlanOptions = serde_json::from_value(run.options.clone()).unwrap_or_default();
    o.unseen = o.unseen.as_ref().map(|u| plan::unseen(d, Some(u)));
    if let PlanChoice::Pick(_) = o.plans
        && let Some(areas) = areas(d, run)
    {
        o.plans = PlanChoice::Areas(areas);
    }
    if let (Some(only), Some(newer)) = (&mut o.only, run.newer) {
        let bounds = |e: &Entity| bidcad_doc::entity_bounds(d, e, 0);
        let around =
            only.iter().filter_map(|h| d.model.get(*h)).map(|e| bounds(e)).filter(|b| !b.is_empty()).fold(Bounds2::EMPTY, |a, b| a.union(&b));
        if !around.is_empty() {
            let around = around.expand((around.width().max(around.height()) * 0.05).max(1.0 / bidcad_scene::metres_per_unit(d).max(1e-9)));
            let later = d.model.iter().filter(|e| e.handle >= newer && !matches!(e.kind, EntityKind::Model3d(_)));
            only.extend(later.filter(|e| around.contains_box(&bounds(e))).map(|e| e.handle));
        }
    }
    o
}

/// The settings of the first model of the drawing, whose storeys are kept: they say which plans it
/// is made of.
pub fn first_settings(d: &Drawing) -> Option<PlanOptions> {
    let o = settings(d, d.scene3d.from_plan.as_ref()?.runs.first()?);
    Some(if d.scene3d.storeys.is_some() { PlanOptions { plans: PlanChoice::All, ..o } } else { o })
}

/// How its plan is read again.
pub fn first_reading(d: &Drawing) -> Option<PlanOptions> {
    let o = first_settings(d)?;
    Some(match storeys::kept(d) {
        Some(s) => storeys::asking(o, &s),
        None => o,
    })
}

/// Where the plan of each storey is now. The plans that were picked had a number that counted what
/// was on the sheet then; the walls made from them know better.
fn areas(d: &Drawing, run: &PlanRun3d) -> Option<Vec<[Vec2; 2]>> {
    let mut of = vec![Bounds2::EMPTY; run.scene.levels.len()];
    for m in &run.made {
        let wall = |b: &Arc<Model3d>| matches!(b.shape, Shape3d::Wall { .. });
        let Some(b) = m.level.and_then(|l| of.get_mut(l)).filter(|_| m.base.as_ref().is_none_or(wall)) else { continue };
        for e in m.sources.iter().filter_map(|h| d.model.get(*h)) {
            *b = b.union(&bidcad_doc::entity_bounds(d, e, 0));
        }
    }
    let whole = |b: &Bounds2| !b.is_empty() && b.min.is_finite() && b.max.is_finite();
    (!of.is_empty() && of.iter().all(whole)).then(|| of.iter().map(|b| [b.min, b.max]).collect())
}

/// The settings of a run as they are kept in the drawing.
pub fn keep_settings(d: &Drawing, o: &PlanOptions) -> (Value, Option<Handle>) {
    let mut o = o.clone();
    if !o.hidden_layers && o.unseen.is_none() {
        o.unseen = Some(plan::unseen(d, None));
    }
    let newer = o.only.is_some().then_some(Handle(d.handseed));
    (serde_json::to_value(&o).unwrap_or_default(), newer)
}

/// An object the plan gives, ready for the drawing.
pub fn prepared(s: &Session, x: &PlanObject) -> Model3d {
    let mut m = x.model.clone();
    m.info.insert(from_plan::FROM.into(), from_plan::PLAN.into());
    complete(s, &mut m);
    m
}

pub fn record(x: &PlanObject, handle: Handle, base: Arc<Model3d>) -> PlanMade3d {
    PlanMade3d {
        handle,
        sources: x.sources.clone(),
        openings: x.openings.clone(),
        level: x.level,
        called: x.called.clone(),
        layer: x.layer.clone(),
        base: Some(base),
        gone: None,
        same: None,
    }
}

/// What the plan gives for the drawing as a whole.
pub fn gave(r: &PlanResult) -> PlanGave3d {
    PlanGave3d { levels: r.levels.clone(), north: r.scene.north, ground_level: r.scene.ground_level, sun: r.scene.sun }
}

/// Models made before the drawing kept what they came from: a run with what there is.
fn adopted(d: &Drawing) -> Option<PlanRun3d> {
    let made: Vec<PlanMade3d> = from_plan::marked(d).map(|h| PlanMade3d { handle: h, ..PlanMade3d::default() }).collect();
    let options = keep_settings(d, &PlanOptions::default()).0;
    (!made.is_empty()).then(|| PlanRun3d { options, made, ..PlanRun3d::default() })
}

/// The name without the number that tells it from others of its kind.
fn unnumbered(name: &str) -> &str {
    let t = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if t.len() < name.len() { t.trim_end() } else { name }
}

/// Compare the plan of the drawing with its model.
pub fn compare(s: &Session, ask: &Ask) -> Result<Update> {
    let doc = s.state()?.doc.clone();
    let d: &Drawing = &doc;
    let mut u = Update::default();
    let mut adopting = false;
    match &d.scene3d.from_plan {
        Some(l) if !l.runs.is_empty() => u.link = (**l).clone(),
        l => {
            let Some(run) = adopted(d) else {
                return Err(from_plan::none_yet());
            };
            adopting = true;
            u.link = FromPlan3d { follow: l.as_ref().is_some_and(|l| l.follow), runs: vec![run] };
        }
    }
    if ask.options.is_some() && u.link.runs.len() > 1 {
        return Err(from_plan::several());
    }
    let own: BTreeSet<Handle> = u.link.made().map(|m| m.handle).collect();
    let runs = std::mem::take(&mut u.link.runs);
    let mut names = Names::of(d);
    let mut ids: Option<Ids> = None;
    for (i, run) in runs.into_iter().enumerate() {
        let kept: PlanOptions = serde_json::from_value(run.options.clone()).unwrap_or_default();
        let mut o = settings(d, &run);
        // The first model has the storeys of the drawing.
        let first = i == 0;
        let stored = if first { storeys::kept(d) } else { None };
        let pending = storeys::pending(stored.as_ref());
        if stored.is_some() {
            o.plans = PlanChoice::All;
        }
        if let Some(p) = &pending {
            o = p.clone();
        }
        if let Some(p) = ask.options {
            o = from_plan::options(s, p, o)?;
        }
        let (used, found) = if first {
            // One made before the drawing had storeys was made with what was read.
            let said = Said { answers: ask.said.answers, accept: ask.said.accept || stored.is_none(), only: None };
            let stored = storeys::choose_again(stored, ask.options.unwrap_or(&Value::Null));
            let read = storeys::read(from_plan::CMD, &doc, stored, o.clone(), &said, true)?;
            let r = (read.options.clone(), read.found.clone());
            u.refused = storeys::unanswered(&read.found).or_else(|| storeys::impossible(&read));
            u.read = Some(read);
            r
        } else {
            (o.clone(), from_plan::recognised(&doc, o.clone(), true).0)
        };
        if u.refused.is_some() {
            u.link.runs.push(run);
            continue;
        }
        let walls = |m: &Model3d| matches!(m.shape, Shape3d::Wall { .. });
        let had = run.made.iter().any(|m| m.base.as_deref().or_else(|| model_of(d, m.handle).map(|x| x.1)).is_some_and(walls));
        if had && !found.objects.iter().any(|x| walls(&x.model)) {
            u.refused = Some("The plan has no walls any more, so the 3D model was left as it is. Draw them again, show their layers, or make the model again with 3D from Plan.".into());
            u.link.runs.push(run);
            continue;
        }
        if let Some(r) = u.read.as_ref().filter(|_| first) {
            let next = Storeys3d { options: None, ..r.storeys.clone() }.sane();
            u.settled = !storeys::same_settled(d.scene3d.storeys.as_deref(), &next);
            u.storeys = (d.scene3d.storeys.as_deref() != Some(&next)).then_some(next);
        }
        // How the plans were found is not a setting.
        if ask.options.and_then(|p| p.get("plans")).is_none_or(Value::is_null) && pending.is_none() {
            o.plans = kept.plans.clone();
        }
        let one = One { s, d, i, ask, own: &own, adopting, metre: per_metre(s) };
        let (options, newer) = if o == kept { (run.options, run.newer) } else { keep_settings(d, &o) };
        let run = PlanRun3d { options, newer, ..run };
        let next = one.compare(run, &found, &mut u, &mut names, &mut ids);
        u.link.runs.push(next);
        u.found.push((used, found));
    }
    if adopting {
        u.notes.insert(
            0,
            Note {
                handle: None,
                name: String::new(),
                text:
                    "This model was made before the drawing kept what it comes from. What is in it stays as it is, and follows the plan from here on."
                        .into(),
                code: "taken-over",
                params: json!({}),
                suggestion: "To have all of it as the plan says, make it again with 3D from Plan.",
                sources: Vec::new(),
            },
        );
    }
    Ok(u)
}

/// Names that are taken.
struct Names(BTreeSet<String>);

impl Names {
    fn of(d: &Drawing) -> Names {
        Names(d.model.iter().filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some(m.name.clone()) } else { None }).collect())
    }
    /// `name`, else what it is called with the first number that is free.
    fn free(&mut self, name: &str, called: &str) -> String {
        if self.0.insert(name.to_string()) {
            return name.to_string();
        }
        let called = called.trim_end();
        (2..).map(|n| format!("{called} {n}")).find(|n| self.0.insert(n.clone())).unwrap_or_else(|| name.to_string())
    }
}

/// How the plan moved as a whole.
#[derive(Clone, Copy)]
struct Moved {
    by: Mat4,
    /// The model was moved with it.
    along: bool,
}

/// The same placement, apart from the noise of a calculation.
fn close(a: &Mat4, b: &Mat4, tol: f64) -> bool {
    a.m.iter().zip(&b.m).all(|(a, b)| a.iter().zip(b).enumerate().all(|(i, (x, y))| (x - y).abs() <= if i == 3 { tol } else { 1e-7 }))
}

/// Copies somebody made of objects of the plan, by where they are. When a part of the plan is
/// copied together with its model, the copy of the plan has its object already.
struct Copies<'a> {
    at: BTreeMap<(&'static str, i64, i64), Vec<(Handle, &'a Model3d)>>,
    metre: f64,
}

impl<'a> Copies<'a> {
    fn of(d: &'a Drawing, own: &BTreeSet<Handle>, metre: f64) -> Copies<'a> {
        let mut c = Copies { at: BTreeMap::new(), metre };
        for h in from_plan::marked(d).filter(|h| !own.contains(h)) {
            if let Some((_, m)) = model_of(d, h) {
                c.at.entry(c.cell(m, 0, 0)).or_default().push((h, m));
            }
        }
        c
    }
    fn cell(&self, m: &Model3d, dx: i64, dy: i64) -> (&'static str, i64, i64) {
        let p = middle(m) / self.metre;
        (m.shape.type_name(), (p.x.floor() as i64).saturating_add(dx), (p.y.floor() as i64).saturating_add(dy))
    }
    /// The copy that stands where `m` does.
    fn take(&mut self, m: &Model3d, tol: f64) -> Option<Handle> {
        if self.at.is_empty() {
            return None;
        }
        for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            let Some(l) = self.at.get_mut(&self.cell(m, dx, dy)) else { continue };
            if let Some(i) = l.iter().position(|(_, c)| same_place(c, m, tol)) {
                return Some(l.remove(i).0);
            }
        }
        None
    }
}

/// The comparison of one run.
struct One<'a> {
    s: &'a Session,
    d: &'a Drawing,
    i: usize,
    ask: &'a Ask<'a>,
    /// The objects of the plan of all runs.
    own: &'a BTreeSet<Handle>,
    /// Nothing is known about what the plan gave.
    adopting: bool,
    metre: f64,
}

impl One<'_> {
    fn compare(&self, run: PlanRun3d, found: &PlanResult, u: &mut Update, names: &mut Names, ids: &mut Option<Ids>) -> PlanRun3d {
        let d = self.d;
        let tol = SAME_PLACE * self.metre;
        let mut new: Vec<Model3d> = found.objects.iter().map(|x| prepared(self.s, x)).collect();
        // What an object of before is compared by; an entry with nothing to compare is of no use.
        let mut old: Vec<(PlanMade3d, Arc<Model3d>)> = Vec::with_capacity(run.made.len());
        for mut m in run.made {
            let now = || model_of(d, m.handle).map(|x| Arc::new(x.1.clone()));
            let gone = || m.gone.as_ref().and_then(|e| if let EntityKind::Model3d(m) = &e.kind { Some(Arc::new((**m).clone())) } else { None });
            let Some(by) = m.base.clone().or_else(now).or_else(gone) else { continue };
            if self.adopting {
                m.called = unnumbered(&by.name).to_string();
            }
            if model_of(d, m.handle).is_some() {
                m.gone = None;
            }
            old.push((m, by));
        }
        let to = storeys(&old, &run.scene.levels, found);
        let storey = |level: Option<usize>| level.map_or(Storey::Outside, Storey::On);
        let before: Vec<Thing> = old
            .iter()
            .map(|(m, by)| Thing {
                model: by,
                sources: &m.sources,
                called: &m.called,
                storey: match m.level {
                    _ if self.adopting => Storey::Unknown,
                    None => Storey::Outside,
                    Some(l) => to.get(l).copied().flatten().map_or(Storey::Unknown, Storey::On),
                },
                erased: m.gone.is_none() && model_of(d, m.handle).is_none(),
                unknown: self.adopting,
            })
            .collect();
        let now: Vec<Thing> = found
            .objects
            .iter()
            .zip(&new)
            .map(|(x, m)| Thing { model: m, sources: &x.sources, called: &x.called, storey: storey(x.level), erased: false, unknown: false })
            .collect();
        let paired = pairs(&before, &now, tol, self.metre);
        drop((before, now));
        let along = paired.moved.as_ref().is_some_and(|t| self.went_along(&old, t, tol));
        let moved = paired.moved.map(|by| Moved { by, along });
        self.rooms(&old, &paired.of, &found.objects, &mut new);

        let mut made: Vec<PlanMade3d> = Vec::with_capacity(new.len());
        let mut taken = vec![false; new.len()];
        let mut gone = 0;
        for ((m, by), j) in old.into_iter().zip(&paired.of) {
            let pair = j.and_then(|j| Some((found.objects.get(j)?, new.get(j)?.clone(), taken.get_mut(j)?)));
            match pair {
                Some((x, plan, t)) => {
                    *t = true;
                    made.push(self.pair(m, &by, x, plan, moved.as_ref(), tol, u, names, ids, made.len()));
                }
                None => made.extend(self.missing(m, &by, &mut gone, u)),
            }
        }
        let mut copies = Copies::of(d, self.own, self.metre);
        for ((x, m), t) in found.objects.iter().zip(new).zip(taken) {
            if !t {
                let at = made.len();
                match copies.take(&m, 10.0 * tol) {
                    Some(h) => made.push(record(x, h, Arc::new(m))),
                    None => made.extend(self.add(x, m, at, u, names, ids)),
                }
            }
        }
        if moved.is_some_and(|m| !m.along) {
            let hand = self.d.model.iter().filter(|e| matches!(e.kind, EntityKind::Model3d(_)) && !self.own.contains(&e.handle)).count();
            if hand > 0 && self.i == 0 {
                u.notes.push(Note {
                    handle: None,
                    name: String::new(),
                    text: format!("The whole plan moved and its model moved with it; {hand} 3D objects added by hand stayed where they were."),
                    code: "plan-moved",
                    params: json!({ "count": hand }),
                    suggestion: "Move them too if they belong to the building.",
                    sources: Vec::new(),
                });
            }
        }
        self.scene(&run.scene, found, &to, u);
        PlanRun3d { scene: gave(found), made, ..run }
    }

    /// Whether the model was moved together with the plan: most of what was not touched otherwise
    /// already is where the plan is now.
    fn went_along(&self, old: &[(PlanMade3d, Arc<Model3d>)], by: &Mat4, tol: f64) -> bool {
        let (mut there, mut here) = (0, 0);
        for (m, base) in old {
            let Some((_, now)) = model_of(self.d, m.handle) else { continue };
            here += usize::from(now.placement == base.placement);
            there += usize::from(close(&now.placement, &by.mul(&base.placement), tol));
        }
        there > here
    }

    /// Rooms without a name are numbered in the order they are found. They keep the number they
    /// had, and a new one gets a number that is free.
    fn rooms(&self, old: &[(PlanMade3d, Arc<Model3d>)], of: &[Option<usize>], list: &[PlanObject], new: &mut [Model3d]) {
        const ROOM: &str = "room";
        let nameless = |called: &str| called.ends_with(' ');
        let mut to: BTreeMap<String, String> = BTreeMap::new();
        for ((m, by), j) in old.iter().zip(of) {
            let Some((x, n)) = j.and_then(|j| list.get(j).zip(new.get(j))) else { continue };
            if let (true, true, Some(a), Some(b)) = (nameless(&m.called), nameless(&x.called), by.info.get(ROOM), n.info.get(ROOM)) {
                to.entry(b.clone()).or_insert_with(|| a.clone());
            }
        }
        let mut used: BTreeSet<String> = to.values().cloned().collect();
        for (x, n) in list.iter().zip(new.iter()) {
            if let (true, Some(b)) = (nameless(&x.called), n.info.get(ROOM))
                && !to.contains_key(b)
            {
                let free = std::iter::once(b.clone()).chain((1..).map(|n| format!("Room {n}"))).find(|n| !used.contains(n)).unwrap_or_default();
                used.insert(free.clone());
                to.insert(b.clone(), free);
            }
        }
        for (x, n) in list.iter().zip(new) {
            if !nameless(&x.called) {
                continue;
            }
            // "Floor Room 3": what comes after what it is called. A second view of it has one more
            // number.
            let rest = n.name.get(x.called.len()..).unwrap_or_default().to_string();
            let second = rest.rsplit_once(' ').and_then(|(r, n)| Some((to.get(r)?, n)));
            if let Some(t) = to.get(&rest) {
                n.name = format!("{}{t}", x.called);
            } else if let Some((t, more)) = second {
                n.name = format!("{}{t} {more}", x.called);
            }
            if let Some(r) = n.info.get_mut(ROOM)
                && let Some(t) = to.get(r)
            {
                r.clone_from(t);
            }
        }
    }

    /// An object the plan had before and has now.
    fn pair(
        &self,
        m: PlanMade3d,
        by: &Arc<Model3d>,
        x: &PlanObject,
        mut plan: Model3d,
        moved: Option<&Moved>,
        tol: f64,
        u: &mut Update,
        names: &mut Names,
        ids: &mut Option<Ids>,
        at: usize,
    ) -> PlanMade3d {
        let d = self.d;
        let carry = |m: &Model3d| match moved {
            Some(t) => Model3d { placement: t.by.mul(&m.placement), ..m.clone() },
            None => m.clone(),
        };
        let base = carry(by);
        // What was moved with the plan already is where it belongs.
        let carry_mine = |m: &Model3d| match moved {
            Some(t) if m.placement == by.placement || !(t.along || close(&m.placement, &base.placement, tol)) => carry(m),
            _ => m.clone(),
        };
        as_before(&mut plan, &base);
        // How a plant grows is nothing a person decides: it stays the plant it was.
        let grown = model_of(d, m.handle).map_or(&base, |x| x.1);
        same_growth(&mut plan, grown);
        if m.called == x.called {
            plan.name.clone_from(&base.name);
        } else if plan.name != base.name {
            plan.name = names.free(&plan.name, &x.called);
        }
        for k in ["id", "of"] {
            match base.info.get(k) {
                Some(v) => plan.info.insert(k.into(), v.clone()),
                None => plan.info.remove(k),
            };
        }
        let entity = model_of(d, m.handle);
        let mut next = record(x, m.handle, Arc::new(plan.clone()));
        let back = if d.entity(m.handle).is_none() { m.gone.clone() } else { None };
        let Some((e, mine)) =
            entity.or_else(|| back.as_ref().and_then(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e, &**m)) } else { None }))
        else {
            // Erased by hand.
            if self.ask.restore {
                return self.add(x, plan, at, u, names, ids).unwrap_or(next);
            }
            u.erased += 1;
            return next;
        };
        let name = if mine.name.is_empty() { mine.shape.type_name().to_string() } else { mine.name.clone() };
        let note = |code: &'static str, more: Value, text: String, suggestion: &'static str| Note {
            handle: Some(m.handle),
            name: name.clone(),
            text,
            code,
            params: with_name(&name, more),
            suggestion,
            sources: x.sources.clone(),
        };
        if m.base.is_none() {
            // Nobody knows who changed it: it stays, and follows the plan from here on.
            let mut same = merge(&Sides { base: mine, mine, plan: &plan, base_from: &[], plan_from: &x.openings, tol, metre: self.metre });
            same.changed.retain(|p| !own_choice(d, x, p));
            if !same.changed.is_empty() {
                u.notes.push(note(
                    "not-as-the-plan",
                    json!({ "properties": same.changed.iter().map(Prop::json).collect::<Vec<_>>() }),
                    format!(
                        "{name} is not as the plan says ({}); it is not known whether it was changed by hand, so it was left as it is.",
                        list(&same.changed)
                    ),
                    "Erase it and update with the erased objects restored to get the one of the plan.",
                ));
            }
            return next;
        }
        let sides =
            Sides { base: &base, mine: &carry_mine(mine), plan: &plan, base_from: &m.openings, plan_from: &x.openings, tol, metre: self.metre };
        let mut r: Merged = if sides.base == sides.plan { Merged { model: sides.mine.clone(), ..Merged::default() } } else { merge(&sides) };
        if r.changed.is_empty() && r.clash.is_empty() && moved.is_none() {
            // The same to the last digit that counts.
            next.base = Some(by.clone());
        }
        let layer = (m.layer != x.layer && e.common.layer.eq_ignore_ascii_case(&m.layer)).then(|| x.layer.clone());
        if layer.is_some() {
            r.changed.push(Prop::new("layer"));
        }
        let ready = r.model != *mine || layer.is_some();
        if ready && moved.is_some() {
            r.changed.insert(0, Prop::new("position"));
        }
        if ready && entity.is_some() && crate::cmd::curves::is_locked(self.s, m.handle) {
            u.notes.push(note(
                "locked",
                json!({ "layer": e.common.layer }),
                format!("{name} is on a locked layer and does not follow the plan."),
                "Unlock the layer and update again.",
            ));
            return PlanMade3d { gone: None, ..m };
        }
        complete(self.s, &mut r.model);
        if ready && let Err(e) = check::model(&r.model) {
            u.notes.push(note(
                "could-not-follow",
                json!({ "reason": e.message }),
                format!("{name} could not follow the plan with what was changed by hand: {} It was left as it is.", e.message),
                "Correct it by hand, or erase it and update with the erased objects restored.",
            ));
            return next;
        }
        for c in r.clash.iter().filter(|c| !own_choice(d, x, c)) {
            u.notes.push(note(
                "changed-on-both-sides",
                c.json(),
                format!("{name}: its {c} was changed by hand and in the plan; what was done by hand was kept."),
                "Set it again if the plan is right.",
            ));
        }
        for t in &r.notes {
            u.notes.push(note(t.code, t.params.clone(), format!("{name}: {}.", t.text), "Look at it in the 3D view."));
        }
        let change = |how: How, what: Vec<Prop>| Change { how, handle: Some(m.handle), name: name.clone(), what, sources: x.sources.clone() };
        if let Some(e) = back {
            let mut common = e.common.clone();
            if let Some(l) = layer {
                common.layer = l;
            }
            u.changes.push(change(How::Back, Vec::new()));
            u.ops.push(Op::Back(Arc::new(Entity { handle: m.handle, common, kind: EntityKind::Model3d(Box::new(r.model)) })));
        } else if ready {
            r.changed.dedup();
            u.changes.push(change(How::Changed, r.changed));
            u.ops.push(Op::Set { handle: m.handle, model: Box::new(r.model), layer });
        }
        next
    }

    /// An object the plan had before and has no more.
    fn missing(&self, m: PlanMade3d, by: &Model3d, gone: &mut usize, u: &mut Update) -> Option<PlanMade3d> {
        let d = self.d;
        let Some((e, mine)) = model_of(d, m.handle) else {
            // Erased by hand, or gone before: remembered while it may come back.
            let may = m.gone.is_some() || m.sources.is_empty() || m.sources.iter().any(|h| d.model.contains(*h));
            *gone += 1;
            return (may && *gone <= MAX_GONE).then_some(m);
        };
        if self.adopting {
            return None;
        }
        let name = if mine.name.is_empty() { mine.shape.type_name().to_string() } else { mine.name.clone() };
        let note = |code: &'static str, text: String, suggestion: &'static str| Note {
            handle: Some(m.handle),
            name: name.clone(),
            text,
            code,
            params: with_name(&name, json!({})),
            suggestion,
            sources: m.sources.clone(),
        };
        if crate::cmd::curves::is_locked(self.s, m.handle) {
            u.notes.push(note(
                "gone-but-locked",
                format!("{name} is gone from the plan but is on a locked layer: it was left."),
                "Unlock the layer and update again.",
            ));
            return Some(m);
        }
        let mut made = by.clone();
        same_growth(&mut made, mine);
        let by_hand = *mine != made || !e.common.layer.eq_ignore_ascii_case(&m.layer) || e.common.color != Color::ByLayer || !e.common.visible;
        u.changes.push(Change { how: How::Gone, handle: Some(m.handle), name: name.clone(), what: Vec::new(), sources: m.sources.clone() });
        u.ops.push(Op::Remove(m.handle));
        if !by_hand || m.base.is_none() {
            return None;
        }
        u.notes.push(note(
            "gone",
            format!("{name} is gone from the plan, so it was taken out of the model although it was changed by hand."),
            "It comes back with its changes when the plan has it again; undo brings it back now.",
        ));
        *gone += 1;
        Some(PlanMade3d { gone: Some(e.clone()), ..m })
    }

    /// An object the plan did not have before.
    fn add(&self, x: &PlanObject, mut m: Model3d, at: usize, u: &mut Update, names: &mut Names, ids: &mut Option<Ids>) -> Option<PlanMade3d> {
        m.info.remove("id");
        m.info.remove("of");
        m.name = names.free(&m.name, &x.called);
        ids.get_or_insert_with(|| Ids::of(self.s)).name(&mut m);
        if let Err(e) = check::model(&m) {
            u.notes.push(Note {
                handle: None,
                name: m.name.clone(),
                text: format!("{} could not be made: {}", m.name, e.message),
                code: "not-made",
                params: json!({ "name": m.name, "reason": e.message }),
                suggestion: "Look at its lines in the plan.",
                sources: x.sources.clone(),
            });
            return None;
        }
        if u.camera.is_none() && matches!(m.shape, Shape3d::Camera { .. }) {
            u.camera = Some((self.i, at));
        }
        u.changes.push(Change { how: How::New, handle: None, name: m.name.clone(), what: Vec::new(), sources: x.sources.clone() });
        let made = record(x, Handle(0), Arc::new(m.clone()));
        u.ops.push(Op::Add { run: self.i, made: at, model: Box::new(m), layer: x.layer.clone() });
        Some(made)
    }

    /// Storeys, north, ground and sun.
    fn scene(&self, base: &PlanGave3d, found: &PlanResult, to: &[Option<usize>], u: &mut Update) {
        let sc = &self.d.scene3d;
        let plan = gave(found);
        if self.adopting {
            return;
        }
        if plan.levels != base.levels {
            let levels = levels(u.levels.as_ref().unwrap_or(&sc.levels), &base.levels, &plan.levels, to);
            if levels != sc.levels {
                u.levels = Some(levels);
            }
        }
        if let Some(n) = plan.north.filter(|n| Some(*n) != base.north && base.north.is_none_or(|b| b == sc.north) && *n != sc.north) {
            u.north = Some(n);
        }
        if plan.ground_level != base.ground_level && base.ground_level == sc.ground_level {
            u.ground_level = Some(plan.ground_level);
        }
        if plan.sun != base.sun && base.sun == sc.sun {
            u.sun = Some(plan.sun);
        }
    }
}

/// For each storey of before, the one it is now: the one made of the same lines. Neither its number
/// nor its name says it, since a storey may be drawn below or get another title; they only decide
/// between storeys that come from the same plan.
fn storeys(old: &[(PlanMade3d, Arc<Model3d>)], base: &[Level3d], found: &PlanResult) -> Vec<Option<usize>> {
    let mut on: BTreeMap<Handle, BTreeSet<usize>> = BTreeMap::new();
    for x in &found.objects {
        if let Some(l) = x.level {
            x.sources.iter().for_each(|h| {
                on.entry(*h).or_default().insert(l);
            });
        }
    }
    let mut shared: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (m, _) in old {
        for (h, l) in m.level.into_iter().flat_map(|l| m.sources.iter().map(move |h| (h, l))) {
            for n in on.get(h).into_iter().flatten() {
                *shared.entry((l, *n)).or_default() += 1;
            }
        }
    }
    let mut all: Vec<(usize, bool, f64, usize, usize)> = Vec::new();
    for (i, a) in base.iter().enumerate() {
        for (j, b) in found.levels.iter().enumerate() {
            let named = a.name.eq_ignore_ascii_case(&b.name);
            let n = shared.get(&(i, j)).copied().unwrap_or(0);
            if n > 0 || named {
                all.push((n, named, (a.elevation - b.elevation).abs(), i, j));
            }
        }
    }
    all.arrange_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.total_cmp(&b.2)).then((a.3, a.4).cmp(&(b.3, b.4))));
    let mut to = vec![None; base.len()];
    let mut taken = BTreeSet::new();
    for (.., i, j) in all {
        if let Some(t @ None) = to.get_mut(i)
            && taken.insert(j)
        {
            *t = Some(j);
        }
    }
    to
}

/// The storeys of the drawing with what changed in the plan: `to` says which is which. Name, floor
/// level and height are decided one by one, so what was corrected by hand stays; storeys made by
/// hand stay as they are.
fn levels(mine: &[Level3d], base: &[Level3d], plan: &[Level3d], to: &[Option<usize>]) -> Vec<Level3d> {
    let named = |l: &[Level3d], n: &str| l.iter().position(|x| x.name.eq_ignore_ascii_case(n));
    let mut left: Vec<bool> = vec![true; plan.len()];
    let mut out: Vec<Level3d> = Vec::new();
    for l in mine {
        // Given another name by hand it is still where it was.
        let at = named(base, &l.name)
            .or_else(|| base.iter().position(|b| named(mine, &b.name).is_none() && b.elevation == l.elevation && b.height == l.height));
        let Some((b, now)) = at.and_then(|i| Some((base.get(i)?, to.get(i).copied().flatten()))) else {
            out.push(l.clone());
            continue;
        };
        let Some((p, t)) = now.and_then(|j| plan.get(j).zip(left.get_mut(j))) else {
            // The plan has it no more.
            if b != l {
                out.push(l.clone());
            }
            continue;
        };
        *t = false;
        out.push(Level3d {
            name: if l.name == b.name { p.name.clone() } else { l.name.clone() },
            elevation: if l.elevation == b.elevation { p.elevation } else { l.elevation },
            height: if l.height == b.height { p.height } else { l.height },
        });
    }
    for (j, (p, left)) in plan.iter().zip(left).enumerate() {
        // One that was taken out by hand stays out.
        if left && !to.contains(&Some(j)) && named(&out, &p.name).is_none() {
            out.push(p.clone());
        }
    }
    out.arrange_by(|a, b| a.elevation.total_cmp(&b.elevation));
    out
}

/// "path, height and material".
pub fn list(what: &[impl ToString]) -> String {
    let what: Vec<String> = what.iter().map(ToString::to_string).collect();
    match what.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}
