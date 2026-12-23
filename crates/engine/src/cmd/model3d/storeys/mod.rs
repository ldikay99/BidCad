//! The storeys of the building: what the plan proposes, what somebody decided, and the questions
//! in between.
//!
//! The recognition ([`bidcad_scene::plan`]) reads the storeys around what is settled; the drawing
//! keeps them ([`bidcad_doc::Storeys3d`]). [`read`] puts both together for everything that builds
//! or shows them, answers the open questions it is given answers for, and [`unanswered`] is why
//! nothing is built while some are left. The commands are in [`commands`].
//!
//! Only the first model of a drawing has storeys of its own; one made beside it with `keep` is
//! read by itself.

pub(crate) mod checks;
mod commands;
mod show;

use std::collections::BTreeSet;
use std::sync::Arc;

use bidcad_doc::{Drawing, Handle, MAX_REPEAT, Stated3d, StatedBy, Storey3d, Storeys3d, Why3d};
use bidcad_geom::{Bounds2, Vec2};
use bidcad_scene::plan::{self, Asked, Decision, PlanChoice, PlanOptions, PlanResult, Question};
use serde_json::{Map, Value, json};

use super::from_plan;
use super::measure::{Unit, closest};
use crate::cmd::{bad, point_value, refused};
use crate::{EngineError, Result, Session};

pub use commands::specs;
pub(crate) use show::{metres, questions_json, storeys_json};

/// Lowest and highest a storey can be from floor to floor, metres.
pub(crate) const HIGH: [f64; 2] = [1.0, 30.0];
/// Answers can bring new questions; not for ever.
const ROUNDS: usize = 6;
/// Most questions told in one sentence.
const TOLD: usize = 5;

/// The plan as it is read with the storeys of the drawing.
#[derive(Clone, Debug)]
pub(crate) struct Read {
    pub options: PlanOptions,
    pub found: Arc<PlanResult>,
    /// What the drawing keeps of it.
    pub storeys: Storeys3d,
}

/// What is said about the open questions.
#[derive(Default)]
pub(crate) struct Said<'a> {
    pub answers: Option<&'a Map<String, Value>>,
    /// What is left is as it is proposed.
    pub accept: bool,
    /// Accept these questions only.
    pub only: Option<BTreeSet<String>>,
}

impl<'a> Said<'a> {
    /// From the parameters `answers` and `accept` of a command.
    pub fn of(cmd: &str, p: &'a Value) -> Result<Said<'a>> {
        let answers = match p.get("answers") {
            None | Some(Value::Null) => None,
            Some(Value::Object(o)) => Some(o),
            Some(_) => {
                return Err(bad(cmd, "`answers` must be an object with the question and its answer: {\"height:1\": 3.2, \"order\": [2, 1]}"));
            }
        };
        Ok(Said { answers, accept: super::flag(cmd, p, "accept", false)?, only: None })
    }
}

/// The storeys the drawing keeps, where their plans are now.
pub(crate) fn kept(d: &Drawing) -> Option<Storeys3d> {
    let mut s = (**d.scene3d.storeys.as_ref()?).clone();
    plan::moved_storeys(d, &mut s);
    Some(s)
}

/// Whether both have the same decided. What is only read from the plan is read again anyway.
pub(crate) fn same_settled(a: Option<&Storeys3d>, b: &Storeys3d) -> bool {
    fn only<T: Default + Clone>(v: &Stated3d<T>) -> Stated3d<T> {
        if v.is_settled() { v.clone() } else { Stated3d::default() }
    }
    let settled = |s: &Storeys3d| -> Vec<Storey3d> {
        let l = s.list.iter().map(|x| Storey3d {
            id: x.id,
            name: only(&x.name),
            order: only(&x.order),
            floor: only(&x.floor),
            height: only(&x.height),
            area: only(&x.area),
            align: only(&x.align),
            used: only(&x.used),
            repeat: only(&x.repeat),
            parts: only(&x.parts),
            marks: Vec::new(),
        });
        l.filter(|x| *x != Storey3d { id: x.id, ..Storey3d::default() }).collect()
    };
    let empty = Storeys3d::default();
    let a = a.unwrap_or(&empty);
    a.chosen == b.chosen && a.dismissed == b.dismissed && settled(a) == settled(b)
}

/// The storeys without the choice of plans made before, when all of them are asked for.
pub(crate) fn choose_again(s: Option<Storeys3d>, p: &Value) -> Option<Storeys3d> {
    let all = p.get("plans").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case("all"));
    s.map(|mut s| {
        if all {
            s.chosen = false;
            s.list.iter_mut().for_each(|x| x.used.by = StatedBy::Plan);
        }
        s
    })
}

/// The unit of the lengths in a command: metres unless it says so.
pub(crate) fn unit_of(cmd: &str, s: &Session, p: &Value) -> Result<Unit> {
    let u = super::per_metre(s);
    let unit = match p.get("units").filter(|v| !v.is_null()) {
        _ if super::flag(cmd, p, "drawingUnits", false)? => Unit::named("drawing", u),
        None => Unit::named("m", u),
        Some(v) => v.as_str().and_then(|t| Unit::named(t, u)),
    };
    unit.ok_or_else(|| bad(cmd, "`units` must be one of: m, cm, mm, ft, in, drawing"))
}

/// The settings the next reading of the plan was given by the proposal of its storeys.
pub(crate) fn pending(s: Option<&Storeys3d>) -> Option<PlanOptions> {
    serde_json::from_value(s?.options.clone()?).ok()
}

/// Whether two states of a drawing have the same storeys: what was looked at does not count.
pub(crate) fn same(a: &Drawing, b: &Drawing) -> bool {
    let (a, b) = (&a.scene3d.storeys, &b.scene3d.storeys);
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || (a.list == b.list && a.chosen == b.chosen && a.options == b.options),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// The part of the storeys a reading of the plan is about, and the rest: with a window or with
/// chosen objects the plans outside are not seen, and that decides nothing about them.
fn part(s: &Storeys3d, o: &PlanOptions) -> (Storeys3d, Vec<Storey3d>) {
    let window = o.window.map(Bounds2::from_points);
    let out = |x: &Storey3d| {
        let far = |w: &Bounds2| x.area.value.is_some_and(|a| !w.intersects(&Bounds2::from_points(a)));
        let other = |l: &BTreeSet<Handle>| !x.marks.is_empty() && x.marks.iter().all(|m| !l.contains(&m.handle));
        window.as_ref().is_some_and(far) || o.only.as_ref().is_some_and(other)
    };
    let (rest, own): (Vec<Storey3d>, Vec<Storey3d>) = s.list.iter().cloned().partition(out);
    (Storeys3d { list: own, last: s.last, chosen: s.chosen, ..Storeys3d::default() }, rest)
}

/// The options that read the plan with these storeys: what the recognition is known by when it is
/// asked again.
pub(crate) fn asking(o: PlanOptions, s: &Storeys3d) -> PlanOptions {
    let own = part(s, &o).0;
    let any = !own.list.is_empty() || own.chosen;
    PlanOptions { storeys: any.then(|| Arc::new(own)), ..o }
}

/// Read the plan with the storeys `stored`, those of the drawing as [`kept`] gives them.
pub(crate) fn read(cmd: &str, doc: &Arc<Drawing>, stored: Option<Storeys3d>, o: PlanOptions, said: &Said, keep: bool) -> Result<Read> {
    let stored = stored.unwrap_or_default();
    let rest = part(&stored, &o).1;
    let mut o = asking(o, &stored);
    let mut found = from_plan::recognised(doc, o.clone(), keep).0;
    let mut open: Vec<(&String, &Value)> = said.answers.into_iter().flatten().collect();
    let accepted = |q: &Question| Stated3d { value: (), by: StatedBy::Accepted, sure: q.sure, why: q.why.clone(), reasons: q.reasons.clone() };
    for _ in 0..ROUNDS {
        let mut list = found.storeys.clone();
        let mut chosen = own_choice(&o);
        // Answers first; what is asked because of them is asked with them in place.
        let (now, later): (Vec<_>, Vec<_>) = open.iter().partition(|(id, _)| found.questions.iter().any(|q| q.id == **id));
        for (id, v) in &now {
            let Some(q) = found.questions.iter().find(|q| q.id == **id) else { continue };
            let d = answer(cmd, q, v, doc)?;
            decide(&mut list, &d, StatedBy::Decided, &Stated3d::decided((), Why3d::new("answered", json!({}), "it was answered")), metres_in(&found));
        }
        if let (true, Some((id, _))) = (now.is_empty(), later.first()) {
            let ids: Vec<&str> = found.questions.iter().map(|q| q.id.as_str()).collect();
            let near = closest(id, ids.iter().copied()).map(|n| format!(" Did you mean `{n}`?")).unwrap_or_default();
            let there = if ids.is_empty() { "There is no open question.".to_string() } else { format!("Open are {}.", ids.join(", ")) };
            return Err(bad(
                cmd,
                format!("`answers.{id}`: that is not an open question.{near} {there} model3d.storeys.set changes what is decided."),
            ));
        }
        if now.is_empty() {
            let own: Vec<&Question> = found.questions.iter().filter(|q| said.only.as_ref().is_none_or(|l| l.contains(&q.id))).collect();
            if !said.accept || own.is_empty() {
                break;
            }
            for q in own {
                if let Some(d) = q.options.iter().find(|a| a.proposed).map(|a| &a.decision) {
                    decide(&mut list, d, StatedBy::Accepted, &accepted(q), metres_in(&found));
                }
            }
        }
        open = later;
        chosen |= matches!(o.plans, PlanChoice::Pick(_) | PlanChoice::Areas(_));
        let last = list.iter().map(|x| x.id).max().unwrap_or(0).max(stored.last);
        // What was picked is decided now, by the storey and not by its number on the sheet.
        o = PlanOptions { plans: PlanChoice::All, storeys: Some(Arc::new(Storeys3d { list, last, chosen, ..Storeys3d::default() })), ..o };
        found = from_plan::recognised(doc, o.clone(), keep).0;
    }
    let mut list = found.storeys.clone();
    let last = list.iter().chain(&rest).map(|x| x.id).max().unwrap_or(0).max(stored.last);
    let chosen = own_choice(&o) || matches!(o.plans, PlanChoice::Pick(_) | PlanChoice::Areas(_));
    list.extend(rest.into_iter().map(|x| Storey3d {
        used: Stated3d::read(false, 1.0, Why3d::new("used-outside", json!({}), "it is outside of what the model is made from")),
        ..x
    }));
    let storeys = Storeys3d { list, last, chosen, dismissed: stored.dismissed, options: stored.options };
    if keep {
        // What was read is read the same from what is kept of it.
        from_plan::still_seen(doc, asking(PlanOptions { plans: PlanChoice::All, ..o.clone() }, &storeys), found.clone());
    }
    Ok(Read { options: o, found, storeys })
}

fn own_choice(o: &PlanOptions) -> bool {
    o.storeys.as_ref().is_some_and(|s| s.chosen)
}

fn metres_in(r: &PlanResult) -> f64 {
    let m = r.report.metres_per_unit;
    if m > 0.0 && m.is_finite() { m } else { 0.001 }
}

/// Settle what an answer decides: `as_said` has who said it and why.
fn decide(list: &mut [Storey3d], d: &Decision, by: StatedBy, as_said: &Stated3d<()>, mpu: f64) {
    fn put<T>(slot: &mut Stated3d<T>, value: T, by: StatedBy, a: &Stated3d<()>) {
        *slot = a.with(value, by);
    }
    let at = |id: u32| list.iter().position(|x| x.id == id);
    match d {
        Decision::Used { storey, used } => {
            if let Some(x) = at(*storey).and_then(|i| list.get_mut(i)) {
                put(&mut x.used, *used, by, as_said);
            }
        }
        Decision::Repeat { storey, times } => {
            if let Some(i) = at(*storey) {
                set_repeat(list, i, (*times).clamp(1, MAX_REPEAT), by, as_said);
            }
        }
        Decision::Align { storey, here, there } => {
            if let Some(x) = at(*storey).and_then(|i| list.get_mut(i)) {
                put(&mut x.align, Some([*here, *there]), by, as_said);
            }
        }
        Decision::Height { storey, height } => {
            if let Some(i) = at(*storey) {
                set_height(list, i, height / mpu, by, as_said);
            }
        }
        Decision::Order { storeys } => {
            // The ground storey stays the one it is when the order did not change; otherwise it
            // is the lowest.
            let ground = list.iter().find(|x| x.used.value && x.order.value == 0).map(|x| x.id);
            let same = storeys.iter().copied().eq(list.iter().filter(|x| x.used.value).map(|x| x.id));
            let zero = if same { ground } else { None };
            let zero = zero.and_then(|g| storeys.iter().position(|x| *x == g)).unwrap_or(0);
            order(list, storeys, zero, by, as_said);
        }
    }
}

/// Put the storeys in this order, the one at `ground` on the ground.
fn order(list: &mut [Storey3d], ids: &[u32], ground: usize, by: StatedBy, as_said: &Stated3d<()>) {
    for (k, id) in ids.iter().enumerate() {
        if let Some(x) = list.iter_mut().find(|x| x.id == *id) {
            let n = i32::try_from(k as i64 - ground as i64).unwrap_or(0);
            x.order = as_said.with(n, by);
        }
    }
}

/// Give a storey another height, drawing units: what is over it goes up or down with it, and
/// under the ground it goes down itself. The names of storeys whose decided floor moved.
fn set_height(list: &mut [Storey3d], i: usize, height: f64, by: StatedBy, as_said: &Stated3d<()>) -> Vec<String> {
    let Some(x) = list.get_mut(i) else { return Vec::new() };
    let d = (height - x.height.value) * f64::from(x.repeat.value.max(1));
    x.height = as_said.with(height, by);
    shift(list, i, d)
}

/// Say how many storeys the plan of one stands for. A height that is settled stays, so what is
/// over it moves; otherwise the storeys share what there is between their floor and the next.
fn set_repeat(list: &mut [Storey3d], i: usize, times: u32, by: StatedBy, as_said: &Stated3d<()>) -> Vec<String> {
    let Some(x) = list.get_mut(i) else { return Vec::new() };
    let d = (f64::from(times) - f64::from(x.repeat.value.max(1))) * x.height.value;
    let fixed = x.height.is_settled();
    x.repeat = as_said.with(times, by);
    if fixed { shift(list, i, d) } else { Vec::new() }
}

/// Storey `i` got `d` higher: the settled floors that go with it, by the names of their storeys.
fn shift(list: &mut [Storey3d], i: usize, d: f64) -> Vec<String> {
    let order = list.get(i).map_or(0, |x| x.order.value);
    let mut moved = Vec::new();
    for (k, y) in list.iter_mut().enumerate().filter(|(_, y)| y.used.value && y.floor.is_settled()) {
        let step = if order >= 0 && y.order.value > order {
            d
        } else if order < 0 && (y.order.value < order || k == i) {
            -d
        } else {
            continue;
        };
        if step != 0.0 {
            // Without the noise of the sum.
            y.floor.value = ((y.floor.value + step) * 1e6).round() / 1e6;
            moved.push(y.name.value.clone());
        }
    }
    moved
}

/// What an answer to a question decides.
fn answer(cmd: &str, q: &Question, v: &Value, doc: &Drawing) -> Result<Decision> {
    let at = format!("answers.{}", q.id);
    // One of the options by its number.
    if let Some(n) = v.as_object().and_then(|o| o.get("option")) {
        let one = n.as_u64().and_then(|n| q.options.get(usize::try_from(n).ok()?));
        return one.map(|a| a.decision.clone()).ok_or_else(|| {
            bad(cmd, format!("`{at}.option` must be from 0 to {}, the place of an answer in `options`", q.options.len().saturating_sub(1)))
        });
    }
    let storey = q.storey.unwrap_or(0);
    let some = |d: Option<Decision>, form: &str| {
        d.ok_or_else(|| bad(cmd, format!("`{at}` must be {form}, or {{\"option\": 0}} for one of its `options`. The question: {}", q.text)))
    };
    match q.what {
        Asked::Used => some(v.as_bool().map(|used| Decision::Used { storey, used }), "true or false"),
        Asked::Repeat => {
            let n = v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| (1..=MAX_REPEAT).contains(n));
            some(n.map(|times| Decision::Repeat { storey, times }), &format!("how many storeys, from 1 to {MAX_REPEAT}"))
        }
        Asked::Height => {
            let u = 1.0 / bidcad_scene::metres_per_unit(doc).max(1e-12);
            let h = Unit::named("m", u).and_then(|m| Some(m.read(v)? / u)).filter(|h| (HIGH[0]..=HIGH[1]).contains(h));
            some(
                h.map(|height| Decision::Height { storey, height }),
                &format!("the height from floor to floor in metres, from {} to {}", HIGH[0], HIGH[1]),
            )
        }
        Asked::Align => {
            let p = |k: &str| v.get(k).and_then(point_value).filter(|p| bidcad_geom::in_range(p.x) && bidcad_geom::in_range(p.y));
            some(
                p("here").zip(p("there")).map(|(here, there)| Decision::Align { storey, here, there }),
                "{\"here\": [x, y], \"there\": [x, y]}: a point of its plan, and the point of the plan below it stands over",
            )
        }
        Asked::Order => {
            let ids: Option<Vec<u32>> = v.as_array().and_then(|a| a.iter().map(|n| u32::try_from(n.as_u64()?).ok()).collect());
            let all: BTreeSet<u32> = q
                .options
                .iter()
                .find_map(|a| if let Decision::Order { storeys } = &a.decision { Some(storeys.iter().copied().collect()) } else { None })
                .unwrap_or_default();
            let ids = ids.filter(|l| l.len() == all.len() && l.iter().copied().collect::<BTreeSet<u32>>() == all);
            let form = format!(
                "the numbers of all storeys from the bottom up, each once ({})",
                all.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
            );
            some(ids.map(|storeys| Decision::Order { storeys }), &form)
        }
    }
}

/// Why nothing is built: the questions, and how to answer them.
pub(crate) fn unanswered(r: &PlanResult) -> Option<String> {
    let n = r.questions.len();
    let first = r.questions.first()?;
    let list: Vec<String> = r
        .questions
        .iter()
        .take(TOLD)
        .map(|q| {
            let is = q.options.iter().find(|a| a.proposed).map(|a| format!(" Proposed: {}.", a.text)).unwrap_or_default();
            format!("[{}] {}{is} Why it is asked: {}.", q.id, q.text, q.why.trim_end_matches('.'))
        })
        .collect();
    let more = if n > TOLD { format!(" And {} more: model3d.storeys lists them.", n - TOLD) } else { String::new() };
    Some(format!(
        "The plan does not say everything about its storeys, so nothing was built yet. {}{more} Answer with `answers`, for example {{\"{}\": {{\"option\": 0}}}}, or with the model3d.storeys commands; or say `accept: true` to take what is proposed.",
        list.join(" "),
        first.id
    ))
}

/// The storeys of the drawing as they are read now, with the settings of its model or of the
/// proposal.
pub(crate) fn now(cmd: &str, s: &Session) -> Result<Read> {
    now_with(cmd, s, &Said::default())
}

pub(crate) fn now_with(cmd: &str, s: &Session, said: &Said) -> Result<Read> {
    let doc = s.state()?.doc.clone();
    let stored = kept(&doc);
    let o = pending(stored.as_ref()).or_else(|| super::follow::first_settings(&doc)).unwrap_or_default();
    read(cmd, &doc, stored, o, said, true)
}

/// Keep the storeys in the drawing; without a difference it is not touched.
pub(crate) fn keep(s: &mut Session, storeys: Storeys3d) -> Result<bool> {
    let new = storeys.sane();
    if s.doc()?.scene3d.storeys.as_deref() == Some(&new) {
        return Ok(false);
    }
    s.doc_mut()?.scene3d.storeys = Some(Arc::new(new));
    Ok(true)
}

/// The storey somebody means: its number, its name or the name of one of its levels.
pub(crate) fn find(cmd: &str, r: &Read, key: &str, v: Option<&Value>) -> Result<usize> {
    let list = &r.storeys.list;
    let known = || {
        let l: Vec<String> = list.iter().map(|x| format!("{} \"{}\"", x.id, x.name.value)).collect();
        if l.is_empty() { "no floor plan was found in the drawing".to_string() } else { format!("there are {}", l.join(", ")) }
    };
    let by_id = |n: u64| list.iter().position(|x| u64::from(x.id) == n);
    match v {
        Some(Value::Number(n)) => n.as_u64().and_then(by_id).ok_or_else(|| refused(cmd, format!("`{key}`: there is no storey {n}: {}.", known()))),
        Some(Value::String(t)) if !t.trim().is_empty() => {
            let t = t.trim();
            let level = || {
                let l = r.found.levels.iter().position(|l| l.name.eq_ignore_ascii_case(t))?;
                by_id(u64::from(*r.found.storey_of.get(l)?))
            };
            let hit = list.iter().position(|x| x.name.value.to_lowercase() == t.to_lowercase()).or_else(level);
            hit.or_else(|| t.parse().ok().and_then(by_id)).ok_or_else(|| {
                let near = closest(t, list.iter().map(|x| x.name.value.as_str())).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
                refused(cmd, format!("`{key}`: there is no storey \"{t}\".{near} In this drawing {}.", known()))
            })
        }
        _ => Err(bad(cmd, format!("`{key}` must be the number or the name of a storey: {}", known()))),
    }
}

/// Whether the storeys can stand over each other as they are now; else why not.
pub(crate) fn impossible(r: &Read) -> Option<String> {
    let mpu = metres_in(&r.found);
    let used: Vec<&Storey3d> = r.found.storeys.iter().filter(|x| x.used.value).collect();
    for (i, x) in used.iter().enumerate() {
        let (name, h) = (&x.name.value, x.height.value * mpu);
        if !(HIGH[0] - 1e-9..=HIGH[1] + 1e-9).contains(&h) {
            return Some(format!("\"{name}\" would be {} m high from floor to floor: that must be from {} to {} m.", metres(h), HIGH[0], HIGH[1]));
        }
        let Some(y) = used.get(i + 1) else { break };
        let (a, b) = (x.floor.value * mpu, y.floor.value * mpu);
        if (b - a - h * f64::from(x.repeat.value.max(1))).abs() > 0.002 {
            return Some(format!(
                "The floor of \"{}\" at {} m does not fit over \"{name}\", whose floor is at {} m: a storey must be from {} to {} m high.",
                y.name.value,
                metres(b),
                metres(a),
                HIGH[0],
                HIGH[1]
            ));
        }
    }
    None
}

/// An error under the name of another command.
pub(crate) fn renamed(e: EngineError, from: &str, to: &str) -> EngineError {
    match e {
        EngineError::BadParams { cmd, msg } if cmd == from => bad(to, msg),
        EngineError::Refused { cmd, msg } if cmd == from => refused(to, msg),
        e => e,
    }
}

/// Where each plan of the storeys stands in the building: a point of it goes this far, drawing
/// units.
pub(crate) fn moved(r: &PlanResult, id: u32) -> Option<Vec2> {
    r.report.plans.iter().find(|p| p.storey == Some(id) && p.level.is_some()).map(|p| p.moved)
}
