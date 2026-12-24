//! What is wrong with a building of several storeys, found by looking at the model that stands in
//! the drawing: walls in the air, stairs that end short, floors with a gap.
//!
//! Every finding has its place, its reason in plain words and, where one exists, the command that
//! corrects it. They are answers of commands and nothing else: none is ever put in the drawing as
//! an object or as a text. What the drawing keeps is which ones somebody looked at and dismissed,
//! by the name of the finding, what it came from and the reason given.
//!
//! They look at shapes, not at forces: they do not replace the structural calculation of an
//! engineer, and every answer says so.

mod cover;
mod doubts;
mod faces;
mod plan;
mod signs;
mod stairs;
mod stands;
mod swings;

use std::collections::BTreeMap;

use bidcad_doc::{Category3d, Dismissed3d, Drawing, EntityKind, Handle, MAX_DISMISSED, Model3d, Shape3d, Storeys3d};
use bidcad_geom::{Bounds2, Polyline, Vec2, Vec3, point_in_polygon};
use serde_json::{Map, Value, json};

use super::super::guide::{self, Guide, Q, guide};
use super::super::measure::closest;
use super::super::{follow, per_metre, plan as seen};
use super::{Read, metres, now};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::order::Arrange as _;
use crate::{Result, Session};

const CHECK: &str = "model3d.check";
const DISMISS: &str = "model3d.check.dismiss";
const RESTORE: &str = "model3d.check.restore";
/// Said with every list of findings.
pub(crate) const NOTE: &str = "These checks look at the shape of the model. They do not replace the structural calculation of an engineer.";
/// Most findings told at once.
const MOST: usize = 300;
/// What is looked for, by the kind of its findings.
const KINDS: [&str; 26] = [
    "outdated",
    "unsupported",
    "misaligned",
    "stair-short",
    "stair-nowhere",
    "stair-opening",
    "stair-headroom",
    "slab-missing",
    "roof-missing",
    "slab-overlap",
    "level-mark",
    "opening-height",
    "two-plans",
    "no-plan",
    "shaft",
    "riser",
    "sign-white",
    "door-blocked",
    "door-stair",
    "doors-meet",
    "door-way",
    "window-escape",
    "same-place",
    "maybe-wall",
    "unknown-shape",
    "room-area",
];

/// How much it matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Severity {
    /// It cannot be built or used like this.
    Error,
    /// Somebody has to look at it.
    Warning,
}

#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub kind: &'static str,
    /// Which sentence it is and what goes into it, for an interface in another language. Lengths
    /// are metres and areas square metres.
    code: &'static str,
    params: Value,
    severity: Severity,
    pub message: String,
    suggestion: String,
    /// The number of the storey.
    storey: Option<u32>,
    level: Option<usize>,
    at: Vec3,
    handles: Vec<Handle>,
    sources: Vec<Handle>,
    /// The command that corrects it.
    command: Option<(&'static str, Value)>,
    /// For what only somebody who knows the plan can say: the parameters of `model3d.plan.say` without
    /// its `is`, and the answers that are likely.
    answers: Option<(Value, Vec<&'static str>)>,
    /// What tells it from others of its kind, and what it comes from: a dismissed one is back
    /// when that is not the same any more.
    about: String,
    cause: String,
}

impl Finding {
    fn new(kind: &'static str, severity: Severity, at: Vec3, message: String, suggestion: impl Into<String>) -> Finding {
        Finding {
            kind,
            code: kind,
            params: Value::Null,
            severity,
            message,
            suggestion: suggestion.into(),
            storey: None,
            level: None,
            at,
            handles: Vec::new(),
            sources: Vec::new(),
            command: None,
            answers: None,
            about: String::new(),
            cause: String::new(),
        }
    }
    fn on(self, h: &House, level: Option<usize>) -> Finding {
        Finding { level, storey: level.and_then(|l| h.levels.get(l)).and_then(|l| l.storey), ..self }
    }
    fn of(self, things: &[&Thing]) -> Finding {
        let mut sources: Vec<Handle> = things.iter().flat_map(|t| t.sources.iter().copied()).collect();
        sources.sort_unstable();
        sources.dedup();
        sources.truncate(50);
        Finding { handles: things.iter().take(200).map(|t| t.h).collect(), sources, ..self }
    }
    fn fix(self, id: &'static str, params: Value) -> Finding {
        Finding { command: Some((id, params)), ..self }
    }
    fn answers(self, params: Value, likely: Vec<&'static str>) -> Finding {
        Finding { answers: Some((params, likely)), ..self }
    }
    fn says(self, code: &'static str, params: Value) -> Finding {
        Finding { code, params, ..self }
    }
    fn because(self, about: impl Into<String>, cause: impl Into<String>) -> Finding {
        Finding { about: about.into(), cause: cause.into(), ..self }
    }
    pub fn id(&self) -> String {
        if self.about.is_empty() { self.kind.to_string() } else { format!("{}:{}", self.kind, self.about) }
    }
}

/// What an object is for the checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Wall,
    Column,
    /// It carries: a floor or a flat roof.
    Slab,
    /// A finish, a ceiling: it is only in the way.
    Sheet,
    Roof,
    Stair,
    Landing,
    /// An upright pipe or duct.
    Riser,
}

struct Thing {
    h: Handle,
    m: Model3d,
    what: What,
    lo: f64,
    hi: f64,
    b: Bounds2,
    /// Its outlines from above.
    rings: Vec<Vec<Vec2>>,
    /// The level it was made for.
    level: Option<usize>,
    /// What it was made from on the plan.
    sources: Vec<Handle>,
}

impl Thing {
    fn covers(&self, p: Vec2) -> bool {
        self.b.contains(p) && self.rings.iter().filter(|q| point_in_polygon(q, p)).count() % 2 == 1
    }
    fn name(&self) -> &str {
        if self.m.name.is_empty() { self.m.shape.type_name() } else { &self.m.name }
    }
    fn middle(&self) -> Vec2 {
        self.b.center()
    }
    /// What it is known by from one model to the next: its lines on the plan stay the same when
    /// the model is made again.
    fn key(&self) -> String {
        self.sources.iter().min().unwrap_or(&self.h).hex()
    }
}

struct Level {
    name: String,
    storey: Option<u32>,
    floor: f64,
    height: f64,
    /// Outer faces of the buildings.
    prints: Vec<Vec<Vec2>>,
    /// Floor levels of its parts.
    parts: Vec<f64>,
}

/// The building as it stands in the drawing.
struct House<'a> {
    d: &'a Drawing,
    /// Drawing units in a metre.
    u: f64,
    r: &'a Read,
    levels: Vec<Level>,
    things: Vec<Thing>,
    /// The floor of the ground storey.
    ground: f64,
    /// It was made from the plan.
    built: bool,
    /// How many of its objects the plan would have otherwise now.
    behind: usize,
}

impl House<'_> {
    fn of(&self, what: What) -> impl Iterator<Item = &Thing> {
        self.things.iter().filter(move |t| t.what == what)
    }
    /// A length in metres, for the parameters of a sentence.
    fn m(&self, v: f64) -> f64 {
        (v / self.u * 1000.0).round() / 1000.0
    }
    /// A length for people.
    fn len(&self, v: f64) -> String {
        format!("{} m", metres(v / self.u))
    }
    fn level_name(&self, l: Option<usize>) -> &str {
        l.and_then(|l| self.levels.get(l)).map_or("the building", |l| l.name.as_str())
    }
    /// The level an object stands on: what it was made for, else the highest floor under it.
    fn level_of(&self, t: &Thing) -> Option<usize> {
        t.level.or_else(|| self.level_at(t.lo))
    }
    fn level_at(&self, z: f64) -> Option<usize> {
        self.levels.iter().rposition(|l| l.floor.min(l.parts.iter().copied().fold(l.floor, f64::min)) <= z + 0.3 * self.u)
    }
    /// Whether a point is inside of a level.
    fn inside(&self, level: usize, p: Vec2) -> bool {
        self.levels.get(level).is_some_and(|l| l.prints.iter().any(|q| point_in_polygon(q, p)))
    }
}

fn what_is(m: &Model3d, u: f64) -> Option<What> {
    let b = seen::box_of(m);
    let high = b.1.z - b.0.z;
    let size = b.1 - b.0;
    Some(match &m.shape {
        // (Parapets, copings and garden walls stand where they like.)
        Shape3d::Wall { height, .. } if matches!(m.category, Category3d::Wall | Category3d::Structure) && *height > u => What::Wall,
        Shape3d::Box { .. } | Shape3d::Cylinder { .. } | Shape3d::Extrude { .. }
            if m.category == Category3d::Structure && high > u && high > 1.2 * size.x.max(size.y) =>
        {
            What::Column
        }
        Shape3d::Slab { thickness, .. } => match m.category {
            Category3d::Stair => What::Landing,
            Category3d::Structure | Category3d::Roof | Category3d::Floor if *thickness >= 0.06 * u => What::Slab,
            Category3d::Structure | Category3d::Roof | Category3d::Floor | Category3d::Ceiling | Category3d::Generic => What::Sheet,
            _ => return None,
        },
        Shape3d::Roof { .. } => What::Roof,
        Shape3d::Extrude { .. } | Shape3d::Box { .. } if m.category == Category3d::Roof => What::Roof,
        Shape3d::Stair { .. } => What::Stair,
        Shape3d::Run { path, .. } => {
            let (a, b) = path.first().zip(path.last())?;
            ((a.xy().dist(b.xy()) < 0.05 * u) && (a.z - b.z).abs() > u).then_some(What::Riser)?
        }
        _ => return None,
    })
}

/// The outlines of an object from above, arcs as short lines.
fn rings(m: &Model3d) -> Vec<Vec<Vec2>> {
    let size = seen::bounds2(m);
    let tol = (size.width().max(size.height()) * 1e-3).max(1e-9);
    let closed = seen::outlines(m).into_iter().filter(|o| o.1);
    closed.map(|(vertices, closed)| Polyline { vertices, closed }.tessellate(tol)).collect()
}

fn house<'a>(s: &'a Session, r: &'a Read, behind: usize) -> Result<House<'a>> {
    let d = s.doc()?;
    let u = per_metre(s);
    let link = d.scene3d.from_plan.as_ref().filter(|l| !l.runs.is_empty());
    let first = link.and_then(|l| l.runs.first());
    let made: BTreeMap<Handle, (Option<usize>, &[Handle])> =
        first.iter().flat_map(|r| &r.made).map(|m| (m.handle, (m.level, m.sources.as_slice()))).collect();
    let things: Vec<Thing> = d
        .model
        .iter()
        .filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e.handle, &**m)) } else { None })
        .filter(|(_, m)| seen::upright(&m.placement))
        .filter_map(|(h, m)| {
            let what = what_is(m, u)?;
            let (lo, hi) = seen::box_of(m);
            let of = made.get(&h);
            let ok = [lo, hi].iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
            ok.then(|| Thing {
                h,
                m: m.clone(),
                what,
                lo: lo.z,
                hi: hi.z,
                b: seen::bounds2(m),
                rings: rings(m),
                level: of.and_then(|o| o.0),
                sources: of.map(|o| o.1.to_vec()).unwrap_or_default(),
            })
        })
        .collect();
    let from_plan = first.is_some() || things.is_empty();
    let levels: Vec<Level> = if from_plan {
        // Those the model stands on, which may be older than what the plan says now.
        let stands = first.map(|r| r.scene.levels.as_slice()).filter(|l| !l.is_empty()).unwrap_or(&r.found.levels);
        let now = |i: usize, l: &bidcad_doc::Level3d| {
            let same = stands.len() == r.found.levels.len();
            let near = || r.found.levels.iter().position(|x| (x.elevation - l.elevation).abs() < 0.3 * u);
            if same { Some(i) } else { near() }
        };
        let of = |(i, l): (usize, &bidcad_doc::Level3d)| {
            let j = now(i, l);
            let storey = j.and_then(|j| r.found.storey_of.get(j)).copied();
            let x = storey.and_then(|id| r.storeys.get(id));
            Level {
                name: l.name.clone(),
                storey,
                floor: l.elevation,
                height: l.height,
                prints: r.found.footprints.iter().filter(|f| Some(f.level) == j).map(|f| f.outline.clone()).collect(),
                parts: x.into_iter().flat_map(|x| x.parts.value.iter().map(|p| p.floor - x.floor.value + l.elevation)).collect(),
            }
        };
        stands.iter().enumerate().map(of).collect()
    } else {
        // Made by hand: the levels of the drawing.
        let of = |l: &bidcad_doc::Level3d| Level {
            name: l.name.clone(),
            storey: None,
            floor: l.elevation,
            height: l.height,
            prints: Vec::new(),
            parts: Vec::new(),
        };
        d.scene3d.levels.iter().map(of).collect()
    };
    let ground = r.found.storeys.iter().find(|x| x.used.value && x.order.value == 0).filter(|_| from_plan).map(|x| x.floor.value);
    let ground = ground.or_else(|| levels.iter().map(|l| l.floor).min_by(|a, b| a.abs().total_cmp(&b.abs()))).unwrap_or(0.0);
    Ok(House { d, u, r, levels, things, ground, built: first.is_some(), behind })
}

/// How far the model is behind its plan: nothing right after it was made or brought up to date.
fn behind(s: &Session) -> usize {
    let made = s.doc().is_ok_and(|d| d.scene3d.from_plan.as_ref().is_some_and(|l| !l.runs.is_empty()));
    if made { follow::behind(s) } else { 0 }
}

fn tidy(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Everything there is to say about the building, the worst first. `faces`: those in one place too, for
/// which every object is looked at as it is seen.
fn all(s: &Session, r: &Read, behind: usize, faces: bool) -> Result<Vec<Finding>> {
    let h = house(s, r, behind)?;
    let mut out = Vec::new();
    plan::outdated(&h, &mut out);
    stands::check(&h, &mut out);
    stairs::check(&h, &mut out);
    cover::check(&h, &mut out);
    plan::check(&h, &mut out);
    signs::check(&h, &mut out);
    swings::check(&h, &mut out);
    doubts::check(&h, &mut out);
    if faces {
        faces::check(&h, &mut out);
    }
    // Two alike are told apart by a number, so that each can be dismissed.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for f in &mut out {
        let n = seen.entry(f.id()).or_default();
        *n += 1;
        if *n > 1 {
            f.about += &format!("/{n}");
        }
    }
    out.arrange_by(|a, b| a.severity.cmp(&b.severity).then((a.kind != "outdated").cmp(&(b.kind != "outdated"))).then(a.level.cmp(&b.level)));
    Ok(out)
}

/// Findings nobody dismissed, and those somebody did with their reason.
fn parted<'a>(l: &'a [Finding], s: &'a Storeys3d) -> (Vec<&'a Finding>, Vec<(&'a Finding, &'a Dismissed3d)>) {
    let of: BTreeMap<&str, &Dismissed3d> = s.dismissed.iter().map(|d| (d.finding.as_str(), d)).collect();
    let (mut open, mut done) = (Vec::new(), Vec::new());
    for f in l {
        match of.get(f.id().as_str()).filter(|d| d.cause == f.cause) {
            Some(d) => done.push((f, *d)),
            None => open.push(f),
        }
    }
    (open, done)
}

fn finding(r: &Read, f: &Finding) -> Value {
    json!({
        "id": f.id(),
        "kind": f.kind,
        "code": f.code,
        "params": f.params,
        "severity": match f.severity { Severity::Error => "error", Severity::Warning => "warning" },
        "message": f.message,
        "suggestion": f.suggestion,
        "storey": f.storey,
        "level": f.level.and_then(|l| r.found.levels.get(l)).map(|l| l.name.as_str()),
        "at": [tidy(f.at.x), tidy(f.at.y), tidy(f.at.z)],
        "handles": f.handles.iter().map(|h| h.hex()).collect::<Vec<_>>(),
        "sources": f.sources.iter().map(|h| h.hex()).collect::<Vec<_>>(),
        "command": f.command.as_ref().map(|(id, p)| json!({ "id": id, "params": p })),
        "answers": f.answers.as_ref().map(|(p, likely)| json!({ "id": "model3d.plan.say", "params": p, "is": likely })),
    })
}

/// The findings for the answer of a command that built or changed the model.
pub(crate) fn put(s: &Session, r: &Read, into: &mut Map<String, Value>) -> Result<usize> {
    Ok(put_all(&all(s, r, 0, false)?, r, into))
}

fn put_all(l: &[Finding], r: &Read, into: &mut Map<String, Value>) -> usize {
    let (open, done) = parted(l, &r.storeys);
    let n = |k: Severity| open.iter().filter(|f| f.severity == k).count();
    into.insert("findings".into(), json!(open.iter().take(MOST).map(|f| finding(r, f)).collect::<Vec<_>>()));
    into.insert("findingsMore".into(), json!(open.len().saturating_sub(MOST)));
    into.insert("errors".into(), json!(n(Severity::Error)));
    into.insert("dismissed".into(), json!(done.len()));
    into.insert("note".into(), json!(NOTE));
    open.len()
}

/// " 2 findings to look at".
pub(crate) fn told(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => " One finding to look at: model3d.check tells it.".into(),
        n => format!(" {n} findings to look at: model3d.check lists them."),
    }
}

/// How many are open, for the line that is said after a change.
pub(crate) fn count(s: &Session, r: &Read) -> usize {
    all(s, r, 0, false).map(|l| parted(&l, &r.storeys).0.len()).unwrap_or(0)
}

fn answer(s: &Session, r: &Read) -> Result<Value> {
    let l = all(s, r, behind(s), true)?;
    let (open, done) = parted(&l, &r.storeys);
    let mut o = Map::new();
    let n = put_all(&l, r, &mut o);
    let shown = |f: &Finding, d: &Dismissed3d| {
        let mut v = finding(r, f);
        if let Some(o) = v.as_object_mut() {
            o.insert("reason".into(), json!(d.reason));
        }
        v
    };
    o.insert("dismissed".into(), json!(done.iter().take(MOST).map(|(f, d)| shown(f, d)).collect::<Vec<_>>()));
    o.insert("checked".into(), json!(KINDS));
    o.insert("clean".into(), json!(open.is_empty()));
    let mut t = match n {
        0 => "Nothing was found.".to_string(),
        n => {
            let first: Vec<&str> = open.iter().take(5).map(|f| f.message.as_str()).collect();
            let more = if n > first.len() { format!(" And {} more.", n - first.len()) } else { String::new() };
            format!("{n} {}: {}{more}", if n == 1 { "finding" } else { "findings" }, first.join(" "))
        }
    };
    if !done.is_empty() {
        t += &format!(" {} dismissed before.", done.len());
    }
    if !r.found.questions.is_empty() {
        t += " The storeys have open questions: model3d.storeys lists them.";
    }
    if s.doc()?.scene3d.from_plan.is_none() && !s.doc()?.model.iter().any(|e| matches!(e.kind, EntityKind::Model3d(_))) {
        t += " There is no 3D model yet: only the plans were looked at.";
    }
    o.insert("message".into(), json!(format!("{t} {NOTE}")));
    Ok(Value::Object(o))
}

fn check(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(k) = p.as_object().and_then(|o| o.keys().next()) {
        return Err(bad(CHECK, format!("There is no option `{k}`: it takes none.")));
    }
    let r = now(CHECK, s)?;
    answer(s, &r)
}

/// The finding somebody means, by its id.
fn meant(cmd: &str, p: &Value) -> Result<String> {
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !["finding", "reason"].contains(&k.as_str()))) {
        return Err(bad(cmd, format!("There is no option `{k}`. Use finding and reason.")));
    }
    let id = str_param(p, "finding").map(str::trim).filter(|t| !t.is_empty());
    id.map(str::to_string).ok_or_else(|| bad(cmd, "`finding` must be the `id` of a finding of model3d.check"))
}

/// Why it is no problem, in the words of whoever says so.
fn reason(p: &Value) -> Result<String> {
    let t = str_param(p, "reason").map(str::trim).filter(|t| t.chars().count() >= 3 && t.chars().count() <= 1000);
    t.map(|t| t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect())
        .ok_or_else(|| bad(DISMISS, "`reason` must say in 3 to 1000 characters why it is no problem: it is kept in the drawing"))
}

fn dismiss(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, why) = (meant(DISMISS, p)?, reason(p)?);
    let r = now(DISMISS, s)?;
    let l = all(s, &r, behind(s), true)?;
    let f = l.iter().find(|f| f.id() == id).ok_or_else(|| {
        let ids: Vec<String> = l.iter().map(Finding::id).collect();
        let near = closest(&id, ids.iter().map(String::as_str)).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
        refused(DISMISS, format!("There is no finding \"{id}\" now.{near} model3d.check lists them."))
    })?;
    let mut st = r.storeys.clone();
    st.dismissed.retain(|d| d.finding != id);
    if st.dismissed.len() >= MAX_DISMISSED {
        // Those whose finding is gone make room.
        let now: Vec<String> = l.iter().map(Finding::id).collect();
        st.dismissed.retain(|d| now.contains(&d.finding));
        st.dismissed.truncate(MAX_DISMISSED - 1);
    }
    st.dismissed.push(Dismissed3d { finding: id, cause: f.cause.clone(), reason: why });
    kept(s, r, st)
}

fn restore(s: &mut Session, p: &Value) -> Result<Value> {
    let id = meant(RESTORE, p)?;
    let r = now(RESTORE, s)?;
    let mut st = r.storeys.clone();
    let n = st.dismissed.len();
    st.dismissed.retain(|d| d.finding != id && !id.eq_ignore_ascii_case("all"));
    if st.dismissed.len() == n {
        return Err(refused(RESTORE, format!("No finding \"{id}\" was dismissed. model3d.check lists under `dismissed` those that were.")));
    }
    kept(s, r, st)
}

fn kept(s: &mut Session, r: Read, st: Storeys3d) -> Result<Value> {
    super::keep(s, st.clone())?;
    answer(s, &Read { storeys: st, ..r })
}

const DISMISS_GUIDE: Guide = guide(
    "model3d.check.dismiss",
    &[
        Q::Text { key: "finding", msg: "Enter the id of the finding", optional: false },
        Q::Text { key: "reason", msg: "Enter why it is no problem", optional: false },
    ],
);
const RESTORE_GUIDE: Guide =
    guide("model3d.check.restore", &[Q::Text { key: "finding", msg: "Enter the id of the finding, or All", optional: false }]);

macro_rules! with_findings {
    ($own:literal) => {
        concat!(
            $own,
            " \u{2192} {findings: [{id, kind, code, params (the sentence for another language), severity: error|warning, message, suggestion, storey, level, at: [x, y, z], handles (3D objects), sources (objects of the plan), command: {id, params} | null (corrects it), answers: {id: model3d.plan.say, params, is: [likely]} | null (somebody says what it is: run it with one `is`)}], findingsMore, errors, dismissed: [the same with reason], checked: [kind], clean, note, message}"
        )
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CHECK, "Check Building", check)
            .alias(&["check3d"])
            .params(with_findings!("{}: what is wrong with the building: walls and columns with nothing under them, storeys that do not line up, stairs that end short or have no opening or headroom, floors and roofs with gaps or in each other, floors that contradict the levels on the plan, openings above their wall, two plans in one storey, shafts and pipes that end, signs so bright that pictures show them white, faces of two objects in one place that look different, and what the plan leaves open: lines that may be a wall, outlines without a name, rooms whose written area is another one. It does not replace the structural calculation of an engineer"))
            .noundo(),
        CommandSpec::new(DISMISS, "Dismiss Finding", dismiss)
            .params(with_findings!("{finding: id, reason: text}: it is not told again until what it comes from changes; the reason is kept in the drawing"))
            .interactive(|_| guide::run(&DISMISS_GUIDE)),
        CommandSpec::new(RESTORE, "Restore Finding", restore)
            .params(with_findings!("{finding: id | \"all\"}: tell a dismissed one again"))
            .interactive(|_| guide::run(&RESTORE_GUIDE)),
    ]
}
