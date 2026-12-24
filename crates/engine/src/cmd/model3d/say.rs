//! `model3d.plan.say`: somebody tells what a shape of the plan is where the recognition was wrong
//! or left it open. It is kept with the settings the plan is read with, so it holds every time
//! the plan is read again, is undone like anything else and is saved with the drawing.

use std::sync::Arc;

use bidcad_doc::{Drawing, Handle, PlanRun3d, Storeys3d};
use bidcad_scene::plan::{self, PlanOptions, Said, SaidIs};
use serde_json::{Map, Value, json};

use super::from_plan;
use super::guide::{self, Guide, Q, guide, objects};
use super::measure::closest;
use super::{follow, in_model_space, storeys};
use crate::cmd::{CommandSpec, bad, points_param, refused, str_param, targets};
use crate::{Result, Session};

const SAY: &str = "model3d.plan.say";
/// Most things said about a plan.
const MOST: usize = 1_000;
/// Most objects one thing is said about.
const OBJECTS: usize = 2_000;
const FIELDS: &[&str] = &["handles", "is", "alike", "line", "thickness", "forget", "units"];

/// What was said about the plan of the drawing so far.
fn known(d: &Drawing) -> Vec<Said> {
    let first = follow::first_settings(d).map(|o| o.said);
    first.or_else(|| Some(storeys::pending(storeys::kept(d).as_ref())?.said)).unwrap_or_default()
}

/// Keep it where the settings of the plan are: with the model, or with the storeys while there is
/// none.
fn keep(s: &mut Session, said: Vec<Said>) -> Result<()> {
    let d = s.doc()?;
    let runs = d.scene3d.from_plan.as_ref().filter(|l| !l.runs.is_empty()).cloned();
    if let Some(link) = runs {
        let mut link = (*link).clone();
        if let Some(run) = link.runs.first_mut() {
            let o: PlanOptions = serde_json::from_value(run.options.clone()).unwrap_or_default();
            *run = PlanRun3d { options: serde_json::to_value(PlanOptions { said, ..o }).unwrap_or_default(), ..run.clone() };
        }
        s.doc_mut()?.scene3d.from_plan = Some(Arc::new(link));
        return Ok(());
    }
    let st = storeys::kept(d).unwrap_or_default();
    let o = PlanOptions { said, ..storeys::pending(Some(&st)).unwrap_or_default() };
    storeys::keep(s, Storeys3d { options: serde_json::to_value(o).ok(), ..st })?;
    Ok(())
}

/// The word for what something is.
fn meaning(v: &str) -> Result<SaidIs> {
    let is = SaidIs::from(v.to_string());
    if let SaidIs::Thing(word) = &is {
        let id = plan::component_named(word).ok_or_else(|| {
            let all = ["wall", "door", "window", "passage", "nothing"].into_iter().chain(bidcad_scene::components::catalogue().iter().map(|c| c.id));
            let near = closest(word, all).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
            bad(SAY, format!("There is nothing called \"{word}\" that a plan can show.{near} Use wall, door, window, passage, nothing, or a component of model3d.catalogue such as sofa or toilet."))
        })?;
        return Ok(SaidIs::Thing(id.into()));
    }
    Ok(is)
}

fn one(s: &Session, p: &Value) -> Result<Said> {
    let word = str_param(p, "is").map(str::trim).filter(|t| !t.is_empty() && t.len() <= 100);
    let is = meaning(word.ok_or_else(|| bad(SAY, "`is` must say what it is: wall, door, window, passage, nothing, or a component such as sofa"))?)?;
    let line = match p.get("line").filter(|v| !v.is_null()) {
        None => None,
        Some(_) => match points_param(p, "line").as_deref() {
            Some([a, b]) if a.dist(*b) > 1e-9 && a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite() => Some([*a, *b]),
            _ => return Err(bad(SAY, "`line` must be the two ends of the wall in drawing units: [[x, y], [x, y]]")),
        },
    };
    if line.is_some() && !matches!(is, SaidIs::Wall | SaidIs::Nothing) {
        return Err(bad(SAY, "`line` is for walls: with it, `is` must be wall or nothing. Say other things of `handles`."));
    }
    let given = p.get("handles").is_some_and(|v| !v.is_null());
    let mut handles: Vec<Handle> = if given || line.is_none() { targets(s, p)? } else { Vec::new() };
    let d = s.doc()?;
    handles.retain(|h| d.model.get(*h).is_some_and(|e| !matches!(e.kind, bidcad_doc::EntityKind::Model3d(_))));
    handles.sort_unstable();
    handles.dedup();
    if handles.is_empty() && line.is_none() {
        return Err(refused(SAY, "Select the lines of the plan it is about, not the 3D model."));
    }
    if handles.len() > OBJECTS {
        return Err(refused(SAY, format!("Select the objects of one shape: these are {}, and at most {OBJECTS} can be one.", handles.len())));
    }
    let thickness = match p.get("thickness").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => {
            let unit = storeys::unit_of(SAY, s, p)?;
            let t = unit.read(v).filter(|t| t.is_finite() && *t > 0.0 && *t / unit.per_metre <= 2.0);
            // (In drawing units, as the line is.)
            Some(t.ok_or_else(|| bad(SAY, "`thickness` must be a length up to 2 m"))?)
        }
    };
    Ok(Said { handles, is, alike: super::flag(SAY, p, "alike", false)?, line, thickness })
}

/// Whether two are about the same shape.
fn same(a: &Said, b: &Said) -> bool {
    match (a.line, b.line) {
        (Some(p), Some(q)) => {
            let near = 1e-6 * p[0].dist(p[1]).max(1.0);
            p[0].dist(q[0]) < near && p[1].dist(q[1]) < near || p[0].dist(q[1]) < near && p[1].dist(q[0]) < near
        }
        (None, None) => a.handles.iter().any(|h| b.handles.contains(h)),
        _ => false,
    }
}

fn shown(x: &Said) -> Value {
    json!({
        "handles": x.handles.iter().map(|h| h.hex()).collect::<Vec<_>>(),
        "is": String::from(x.is.clone()),
        "alike": x.alike,
        "line": x.line.map(|l| l.map(|p| [p.x, p.y])),
        "thickness": x.thickness,
    })
}

fn answer(s: &Session, list: &[Said], first: String) -> Result<Value> {
    let r = storeys::now(SAY, s)?;
    let mut o = from_plan::report(&r.found);
    o.insert("said".into(), json!(list.iter().map(shown).collect::<Vec<_>>()));
    let made = s.doc()?.scene3d.from_plan.as_ref().is_some_and(|l| !l.runs.is_empty());
    let next = if made && follow::behind(s) > 0 { " model3d.update brings the model up to date." } else { "" };
    o.insert("message".into(), json!(format!("{first}{next}")));
    Ok(Value::Object(o))
}

fn say(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(SAY, s)?;
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !FIELDS.contains(&k.as_str()))) {
        let near = closest(k, FIELDS.iter().copied()).map(|n| format!(" Did you mean `{n}`?")).unwrap_or_default();
        return Err(bad(SAY, format!("There is no option `{k}`.{near} Use {}.", FIELDS.join(", "))));
    }
    let mut list = known(s.doc()?);
    let has = |k: &str| p.get(k).is_some_and(|v| !v.is_null());
    match p.get("forget").filter(|v| !v.is_null()) {
        Some(Value::String(t)) if t.eq_ignore_ascii_case("all") => {
            let n = list.len();
            keep(s, Vec::new())?;
            return answer(s, &[], format!("{n} forgotten: the plan is read as it is drawn."));
        }
        Some(Value::Bool(true)) => {
            let about = one(s, &with_nothing(p))?;
            let n = list.len();
            list.retain(|x| !same(x, &about));
            if list.len() == n {
                return Err(refused(SAY, "Nothing was said about these objects."));
            }
            let n = n - list.len();
            keep(s, list.clone())?;
            return answer(s, &list, format!("{n} forgotten."));
        }
        None | Some(Value::Bool(false)) => {}
        Some(_) => return Err(bad(SAY, "`forget` must be true, with the objects it is about, or \"all\"")),
    }
    if !has("is") && !has("handles") && !has("line") {
        let n = list.len();
        return answer(s, &list, format!("{n} {} said about the plan.", if n == 1 { "thing was" } else { "things were" }));
    }
    let x = one(s, p)?;
    list.retain(|o| !same(o, &x));
    if list.len() >= MOST {
        return Err(refused(SAY, format!("At most {MOST} things can be said about a plan. Forget some first.")));
    }
    let word = String::from(x.is.clone());
    list.push(x);
    keep(s, list.clone())?;
    let text = if word == "nothing" { "It is nothing for the model from now on.".to_string() } else { format!("It is read as {word} from now on.") };
    answer(s, &list, text)
}

/// The same parameters about objects, whatever they were said to be.
fn with_nothing(p: &Value) -> Value {
    let mut o: Map<String, Value> = p.as_object().cloned().unwrap_or_default();
    o.insert("is".into(), json!("nothing"));
    Value::Object(o)
}

fn thing(a: &Map<String, Value>) -> bool {
    a.get("what").and_then(Value::as_str) == Some("thing")
}

fn shape(a: &Map<String, Value>) -> bool {
    a.get("what").and_then(Value::as_str) != Some("forget")
}

const SAY_GUIDE: Guide = guide(
    SAY,
    &[
        objects("Select the lines of one shape of the plan"),
        Q::Choice {
            key: "what",
            msg: "What is it?",
            options: &[
                ("Wall", "wall"),
                ("Door", "door"),
                ("wIndow", "window"),
                ("Passage", "passage"),
                ("Furniture", "thing"),
                ("Nothing", "nothing"),
                ("fOrget", "forget"),
            ],
        },
        Q::If { when: thing, ask: &Q::Text { key: "is", msg: "Enter what it is, such as sofa or toilet", optional: false } },
        Q::If { when: shape, ask: &Q::YesNo { key: "alike", msg: "Also where the same shape is drawn again?", default: false } },
    ],
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(SAY, "Say What It Is", say_or_ask)
            .menu(&["3D", "Say What It Is"])
            .alias(&["plansay", "whatisit"])
            .params(
                "{handles: [objects of one shape of the plan], is: wall|door|window|passage|nothing | a component (sofa, toilet, table.dining; model3d.catalogue lists them), alike? (true: also where the same shape is drawn again, turned or mirrored too), line?: [[x, y], [x, y]] with thickness? (a wall by its place instead, as `unsure` gives it), units?, forget?: true | \"all\"} (nothing: what was said so far) \u{2192} {said, unsure: [{what, line, thickness, handles, reason}], leftOut, rooms, counts, warnings, message}. It is kept with the plan and holds whenever it is read again",
            )
            .interactive(|_| guide::run(&SAY_GUIDE)),
    ]
}

/// The answers of the step-by-step form are the parameters: `what` is a kind, or what to do.
fn say_or_ask(s: &mut Session, p: &Value) -> Result<Value> {
    let Some(what) = str_param(p, "what").map(str::to_string) else { return say(s, p) };
    let mut o: Map<String, Value> = p.as_object().cloned().unwrap_or_default();
    o.remove("what");
    match what.as_str() {
        "thing" => {}
        "forget" => {
            o.remove("is");
            o.insert("forget".into(), json!(true));
        }
        k => {
            o.insert("is".into(), json!(k));
        }
    }
    say(s, &Value::Object(o))
}
