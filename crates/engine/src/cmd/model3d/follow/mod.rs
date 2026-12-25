//! The 3D model follows the plan it was made from.
//!
//! - `model3d.update` reads the plan again with the settings of the first time and changes only
//!   what is different. What was changed, added or erased by hand stays.
//! - `model3d.follow` makes that happen by itself after every command that changes the plan, in
//!   the undo step of that command ([`after_command`]).
//! - `model3d.status` tells whether the model is behind the plan.
//!
//! The drawing keeps what the plan gave ([`bidcad_doc::FromPlan3d`]); [`pairs`] finds which object
//! is which, [`merge`] decides each property and [`compare`] puts it together.

pub(crate) mod carry;
mod compare;
mod doors;
mod merge;
mod pairs;
mod shape;

use std::sync::Arc;

use bidcad_color::Color;
use bidcad_doc::{Common, Drawing, EntityKind, Handle, Space};
use bidcad_scene::plan;
use serde_json::{Value, json};

use super::guide::{self, Guide, Q, guide};
use super::storeys::{self, Said, checks};
use super::{flag, from_plan, layers3d};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{EngineError, Result, Session};
use compare::{Ask, Change, How, Note, Op, Update};
pub use compare::{first_reading, first_settings, gave, keep_settings, model_of, prepared, record};
use merge::Prop;

pub const UPDATE: &str = "model3d.update";
const FOLLOW: &str = "model3d.follow";
const STATUS: &str = "model3d.status";
/// Most objects of each list in an answer.
const LISTED: usize = 500;

// ---------- to the drawing ----------

/// Do what [`compare::compare`] found. Without anything to do the drawing is not touched.
fn apply(s: &mut Session, mut u: Update) -> Result<Update> {
    let same_link = s.doc()?.scene3d.from_plan.as_deref() == Some(&u.link);
    let scene = u.levels.is_some() || u.north.is_some() || u.ground_level.is_some() || u.sun.is_some();
    if u.ops.is_empty() && !scene && same_link && !u.settled {
        return Ok(u);
    }
    let mut new = u.changes.iter_mut().filter(|c| c.how == How::New);
    let mut removed = false;
    for op in std::mem::take(&mut u.ops) {
        match op {
            Op::Remove(h) => {
                s.doc_mut()?.remove_entity(h);
                removed = true;
            }
            Op::Set { handle, model, layer } => {
                if let Some(l) = &layer {
                    layers3d::ensure(s, l)?;
                }
                let d = s.doc_mut()?;
                let layer = layer.map(|l| spelled(d, &l));
                d.modify_entity(handle, |e| {
                    e.kind = EntityKind::Model3d(model);
                    if let Some(l) = layer {
                        e.common.layer = l;
                    }
                })?;
                if let Some(e) = d.entity(handle) {
                    d.check_range(e)?;
                }
            }
            Op::Add { run, made, model, layer } => {
                layers3d::ensure(s, &layer)?;
                let d = s.doc_mut()?;
                let common = Common { layer: spelled(d, &layer), color: Color::ByLayer, ..Common::default() };
                let h = d.add(&Space::Model, common, EntityKind::Model3d(model))?;
                if let Some(m) = u.link.runs.get_mut(run).and_then(|r| r.made.get_mut(made)) {
                    m.handle = h;
                }
                if let Some(c) = new.next() {
                    c.handle = Some(h);
                }
            }
            Op::Back(e) => {
                let d = s.doc_mut()?;
                d.ensure_layer(&e.common.layer);
                d.check_range(&e)?;
                d.model.push(Arc::unwrap_or_clone(e));
            }
        }
    }
    drop(new);
    let camera = u.camera.and_then(|(r, m)| u.link.runs.get(r)?.made.get(m)).map(|m| m.handle);
    let d = s.doc_mut()?;
    let active = Handle::parse_hex(&d.scene3d.camera);
    if removed && active.is_some_and(|h| d.entity(h).is_none()) {
        d.scene3d.camera = camera.map(Handle::hex).unwrap_or_default();
    }
    let sc = &mut d.scene3d;
    if let Some(l) = u.levels.take() {
        if !l.iter().any(|x| x.name.eq_ignore_ascii_case(&sc.current_level)) {
            sc.current_level.clear();
        }
        sc.levels = l;
    }
    for (to, v) in [(&mut sc.north, u.north), (&mut sc.ground_level, u.ground_level)] {
        if let Some(v) = v {
            *to = v;
        }
    }
    if let Some(v) = u.sun {
        sc.sun = v;
    }
    sc.from_plan = Some(Arc::new(u.link.clone()));
    if let Some(x) = u.storeys.take() {
        sc.storeys = Some(Arc::new(x));
    }
    if removed {
        let left: Vec<Handle> = {
            let d = s.doc()?;
            s.selection().iter().copied().filter(|h| d.entity(*h).is_some()).collect()
        };
        s.set_selection(left);
    }
    // The plan is the one that was read: the next question about it is answered at once.
    let doc = s.state()?.doc.clone();
    for (i, (o, found)) in u.found.iter().enumerate() {
        let o = if i == 0 { first_reading(&doc) } else { None }.unwrap_or_else(|| o.clone());
        from_plan::still_seen(&doc, o, found.clone());
    }
    Ok(u)
}

/// A layer as the drawing writes it.
fn spelled(d: &Drawing, layer: &str) -> String {
    d.layer(layer).map_or_else(|| layer.to_string(), |l| l.name.clone())
}

// ---------- answers ----------

fn many(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// "3 objects changed, 1 new and 2 taken out".
fn counts(u: &Update) -> String {
    let mut t = Vec::new();
    for (how, what) in [(How::Changed, "changed"), (How::New, "new"), (How::Gone, "taken out"), (How::Back, "back")] {
        let n = u.count(how);
        if n > 0 {
            t.push(if t.is_empty() { format!("{} {what}", many(n, "object", "objects")) } else { format!("{n} {what}") });
        }
    }
    compare::list(&t)
}

fn sentence(u: &Update, preview: bool) -> String {
    if let Some(why) = &u.refused {
        return why.clone();
    }
    let mut t = match (u.changes.is_empty(), preview) {
        (true, _) => "The 3D model is up to date with the plan.".to_string(),
        (false, true) => format!("The 3D model is behind the plan: {}.", counts(u)),
        (false, false) => format!("The 3D model was brought up to date with the plan: {}.", counts(u)),
    };
    if !u.notes.is_empty() {
        t += &format!(" {} to look at: see `conflicts`.", many(u.notes.len(), "thing", "things"));
    }
    if u.erased > 0 && !u.changes.is_empty() {
        t += &format!(" {} erased by hand stayed erased.", many(u.erased, "object", "objects"));
    }
    t
}

fn hexes(l: &[Handle]) -> Vec<String> {
    l.iter().take(20).map(|h| h.hex()).collect()
}

fn change_json(c: &Change) -> Value {
    let how = match c.how {
        How::Changed => "changed",
        How::New => "new",
        How::Gone => "gone",
        How::Back => "back",
    };
    json!({ "change": how, "handle": c.handle.map(Handle::hex), "name": c.name, "what": c.what.iter().map(ToString::to_string).collect::<Vec<_>>(), "properties": c.what.iter().map(Prop::json).collect::<Vec<_>>(), "sources": hexes(&c.sources) })
}

fn note_json(n: &Note) -> Value {
    json!({ "handle": n.handle.map(Handle::hex), "name": n.name, "code": n.code, "params": n.params, "message": n.text, "suggestion": n.suggestion, "sources": hexes(&n.sources) })
}

fn answer(u: &Update, preview: bool) -> Value {
    let read = u.read.as_ref();
    json!({
        "preview": preview,
        "questions": read.map(storeys::questions_json).unwrap_or_default(),
        "changed": u.count(How::Changed),
        "added": u.count(How::New),
        "removed": u.count(How::Gone),
        "restored": u.count(How::Back),
        "erased": u.erased,
        "follow": u.link.follow,
        "upToDate": u.refused.is_none() && (!preview || u.changes.is_empty()),
        "changes": u.changes.iter().take(LISTED).map(change_json).collect::<Vec<_>>(),
        "changesMore": u.changes.len().saturating_sub(LISTED),
        "conflicts": u.notes.iter().take(LISTED).map(note_json).collect::<Vec<_>>(),
        "conflictsMore": u.notes.len().saturating_sub(LISTED),
        "warnings": u.found.iter().flat_map(|f| f.1.report.warnings.iter()).collect::<Vec<_>>(),
        "message": sentence(u, preview),
    })
}

// ---------- commands ----------

/// An error of the options names the command that was given them.
fn mine(e: EngineError) -> EngineError {
    match e {
        EngineError::BadParams { cmd, msg } if cmd == from_plan::CMD => bad(UPDATE, msg),
        EngineError::Refused { cmd, msg } if cmd == from_plan::CMD => refused(UPDATE, msg),
        e => e,
    }
}

fn update(s: &mut Session, p: &Value) -> Result<Value> {
    from_plan::known_only(p, &["preview", "restore", "action", "answers", "accept"]).map_err(mine)?;
    let action = match p.get("action") {
        None | Some(Value::Null) => "update",
        Some(v) => v
            .as_str()
            .filter(|t| ["update", "preview", "restore"].contains(t))
            .ok_or_else(|| bad(UPDATE, "`action` must be update, preview or restore"))?,
    };
    let preview = flag(UPDATE, p, "preview", action == "preview")?;
    let ask = Ask {
        options: from_plan::has_options(p).then_some(p),
        restore: flag(UPDATE, p, "restore", action == "restore")?,
        said: Said::of(UPDATE, p)?,
    };
    let u = compare::compare(s, &ask).map_err(mine)?;
    if preview {
        return Ok(answer(&u, true));
    }
    if let Some(why) = &u.refused {
        return Err(refused(UPDATE, why.clone()));
    }
    let u = apply(s, u)?;
    checked(s, &u, answer(&u, false))
}

/// The answer with what is wrong with the building as it is now.
fn checked(s: &Session, u: &Update, mut a: Value) -> Result<Value> {
    if let (Some(o), Some(r)) = (a.as_object_mut(), &u.read) {
        let open = checks::put(s, r, o)?;
        let t = format!("{}{}", o.get("message").and_then(Value::as_str).unwrap_or_default(), checks::told(open));
        o.insert("message".into(), json!(t));
    }
    Ok(a)
}

/// How many objects of the model the plan would have otherwise now.
pub(crate) fn behind(s: &Session) -> usize {
    compare::compare(s, &Ask::default()).map_or(0, |u| u.changes.len())
}

fn follow(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| *k != "on")) {
        return Err(bad(FOLLOW, format!("There is no option `{k}`. Use on.")));
    }
    let on = match p.get("on").and_then(Value::as_str) {
        Some(t) => match t.trim().to_ascii_lowercase().as_str() {
            "on" | "yes" | "true" => true,
            "off" | "no" | "false" => false,
            _ => return Err(bad(FOLLOW, "`on` must be true or false")),
        },
        None => flag(FOLLOW, p, "on", true)?,
    };
    let now = s.doc()?.scene3d.from_plan.clone();
    if !on {
        if let Some(l) = now.filter(|l| l.follow) {
            let mut l = Arc::unwrap_or_clone(l);
            l.follow = false;
            s.doc_mut()?.scene3d.from_plan = Some(Arc::new(l));
        }
        return Ok(json!({ "follow": false, "message": "The 3D model stays as it is when the plan changes, until you update it." }));
    }
    let mut u = compare::compare(s, &Ask::default())?;
    if let Some(why) = &u.refused {
        return Err(refused(FOLLOW, why.clone()));
    }
    u.link.follow = true;
    let u = apply(s, u)?;
    let mut a = answer(&u, false);
    if let Some(o) = a.as_object_mut() {
        o.insert("message".into(), json!(format!("The 3D model follows the plan from here on. {}", sentence(&u, false))));
    }
    checked(s, &u, a)
}

fn status(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(k) = p.as_object().and_then(|o| o.keys().next()) {
        return Err(bad(STATUS, format!("There is no option `{k}`: it takes none.")));
    }
    let d = s.doc()?;
    let link = d.scene3d.from_plan.as_ref().filter(|l| !l.runs.is_empty());
    let Some(link) = link else {
        // Made before the drawing kept what it comes from: it can be updated, not compared.
        let old = from_plan::marked(d).count();
        return Ok(json!({
            "model": old > 0, "objects": old, "known": false, "follow": false, "behind": false, "count": 0,
            "changed": 0, "added": 0, "removed": 0, "restored": 0,
            "message": if old > 0 { "This model was made before the drawing kept what it comes from: update it once to follow the plan." } else { "There is no 3D model made from the plan." },
        }));
    };
    let (follow, objects) = (link.follow, link.made().filter(|m| model_of(d, m.handle).is_some()).count());
    let u = compare::compare(s, &Ask::default())?;
    Ok(json!({
        "model": true, "objects": objects, "known": true, "follow": follow,
        "behind": !u.changes.is_empty() || u.refused.is_some(),
        "count": u.changes.len(),
        "changed": u.count(How::Changed), "added": u.count(How::New), "removed": u.count(How::Gone), "restored": u.count(How::Back),
        "problem": u.refused,
        "message": sentence(&Update { notes: Vec::new(), erased: 0, ..u }, true),
    }))
}

// ---------- by itself ----------

/// Bring the model up to date after a command that changed the plan or its storeys, when the
/// drawing says so.
/// It is part of the command: one undo takes back both, and playing the commands again gives the
/// same. `before` is the drawing the command started from and `uid` the document it started in.
pub(crate) fn after_command(s: &mut Session, before: Option<&Arc<Drawing>>, uid: Option<u64>, ok: bool) {
    let Ok(st) = s.state() else { return };
    let Some(before) = before.filter(|b| ok && !Arc::ptr_eq(b, &st.doc)) else { return };
    let on = st.doc.scene3d.from_plan.as_ref().is_some_and(|l| l.follow);
    // Inside a routine or while a block is edited in its place the plan is half way: it is read
    // when that ends.
    let half_way = st.block_edit.is_some() || st.doc.refedit.is_some() || s.lisp_groups_undo();
    let as_it_was = || storeys::same(before, &st.doc) && plan::same_plan(before, &st.doc) && said(before) == said(&st.doc);
    if !on || half_way || uid.is_some_and(|u| u != st.uid) || as_it_was() {
        return;
    }
    let as_drawn = st.doc.clone();
    let done = compare::compare(s, &Ask::default()).and_then(|u| if u.refused.is_some() { Ok(u) } else { apply(s, u) });
    if done.is_err()
        && let Ok(st) = s.state_mut()
    {
        st.doc = as_drawn;
    }
    crate::cmd::groups::after_command(s, None);
    match done {
        Ok(u) => {
            if let Some(why) = &u.refused {
                s.echo(why.clone());
            } else if !u.changes.is_empty() {
                let open = u.read.as_ref().map_or(0, |r| checks::count(s, r));
                s.echo(format!("3D model: {}.{}", counts(&u), checks::told(open)));
            }
            for n in u.notes.iter().take(5) {
                s.echo(n.text.clone());
            }
            if u.notes.len() > 5 {
                s.echo(format!("And {} more.", u.notes.len() - 5));
            }
        }
        Err(e) => s.echo(format!("The 3D model could not follow the plan: {e}")),
    }
}

/// What somebody said about shapes of the plan of the model.
fn said(d: &Drawing) -> Option<&Value> {
    d.scene3d.from_plan.as_ref()?.runs.first()?.options.get("said")
}

/// The Block Editor closed: blocks of the plan may be others now. The step that saved the block is
/// the one that takes the model along.
pub(crate) fn after_block_editor(s: &mut Session) {
    let before = s.state().ok().and_then(|st| st.undo.last().map(|u| u.doc.clone()));
    let uid = s.state().ok().map(|st| st.uid);
    after_command(s, before.as_ref(), uid, true);
}

const UPDATE_GUIDE: Guide = guide(
    UPDATE,
    &[Q::Choice {
        key: "action",
        msg: "Carry the changes of the plan over to the 3D model?",
        options: &[("Update", "update"), ("Preview", "preview"), ("Restore what was erased too", "restore")],
    }],
);

const FOLLOW_GUIDE: Guide =
    guide(FOLLOW, &[Q::Choice { key: "on", msg: "Keep the 3D up to date with the plan?", options: &[("On", "on"), ("oFf", "off")] }]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(UPDATE, "Update 3D from Plan", update)
            .menu(&["3D", "Update 3D from Plan"])
            .alias(&["update3d", "3dupdate"])
            .params(
                "{preview? (true: only tell what would change), restore? (true: bring back what was erased from the model by hand), answers?, accept? (to the questions about the storeys, as for model3d.fromPlan); and any option of model3d.fromPlan to change the remembered ones} \u{2192} {changed, added, removed, restored, erased, upToDate, follow, changes: [{change: changed|new|gone|back, handle, name, what, properties: [{property, opening?, part?}], sources}], conflicts: [{handle, name, code, params (the message for another language), message, suggestion, sources}], questions, warnings, findings: [as model3d.check], findingsMore, errors, dismissed (how many), note, message}. Only what is different in the plan is changed; what was changed, added or erased by hand stays",
            )
            .interactive(|_| guide::run(&UPDATE_GUIDE)),
        CommandSpec::new(FOLLOW, "Keep 3D Up to Date", follow)
            .menu(&["3D", "Keep 3D Up to Date"])
            .alias(&["follow3d"])
            .params("{on? (default true)} \u{2192} {follow, message}. On: every command that changes the plan updates the 3D model made from it, in the same undo step. Kept in the drawing")
            .interactive(|_| guide::run(&FOLLOW_GUIDE)),
        CommandSpec::new(STATUS, "3D Status", status)
            .params("{} \u{2192} {model, known, objects, follow, behind, count, changed, added, removed, restored, problem, message}: whether the 3D model made from the plan is behind it, and by how many objects")
            .noundo(),
    ]
}
