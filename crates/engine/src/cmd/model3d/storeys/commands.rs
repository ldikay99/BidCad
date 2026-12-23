//! The commands of the storeys. Each one takes a storey by its number or its name, settles what
//! it is told, reads the plan around that and answers with all storeys and the open questions.

use std::collections::BTreeSet;

use bidcad_doc::{MAX_PART_ROOMS, MAX_PARTS, MAX_REPEAT, MAX_STOREYS, Stated3d, StatedBy, Storey3d, StoreyPart3d, Storeys3d, Why3d};
use bidcad_geom::{Bounds2, Vec2, in_range};
use bidcad_scene::plan::PlanOptions;
use serde_json::{Map, Value, json};

use super::super::from_plan;
use super::super::guide::{self, Def, Guide, Q, guide, point};
use super::super::measure::{Unit, closest};
use super::show::answer;
use super::{HIGH, Read, Said, find, impossible, keep, kept, moved, now, now_with, order, pending, read, renamed, set_height, set_repeat, unit_of};
use crate::cmd::{CommandSpec, bad, point_value, refused};
use crate::{Result, Session};

const LIST: &str = "model3d.storeys";
const PROPOSE: &str = "model3d.storeys.propose";
const SET: &str = "model3d.storeys.set";
const ADD: &str = "model3d.storeys.add";
const REMOVE: &str = "model3d.storeys.remove";
const REORDER: &str = "model3d.storeys.reorder";
const REPEAT: &str = "model3d.storeys.repeat";
const ALIGN: &str = "model3d.storeys.align";
const ACCEPT: &str = "model3d.storeys.accept";

/// The values of a storey, as `reset` names them.
const VALUES: &[&str] = &["name", "used", "order", "floor", "height", "repeat", "area", "align", "parts"];
/// How far the floor of a part can be from the storey's, metres.
const PART: f64 = 5.0;

fn only(cmd: &str, p: &Value, known: &[&str]) -> Result<()> {
    let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !known.contains(&k.as_str()))) else { return Ok(()) };
    let near = closest(k, known.iter().copied()).map(|n| format!(" Did you mean `{n}`?")).unwrap_or_default();
    let all = if known.is_empty() { "It takes none.".to_string() } else { format!("Use {}.", known.join(", ")) };
    Err(bad(cmd, format!("There is no option `{k}`.{near} {all}")))
}

fn given<'a>(p: &'a Value, key: &str) -> Option<&'a Value> {
    p.get(key).filter(|v| !v.is_null())
}

fn decided<T>(value: T) -> Stated3d<T> {
    Stated3d::decided(value, Why3d::new("set", json!({}), "it was set"))
}

/// A length, also below zero, in drawing units.
fn length(cmd: &str, unit: &Unit, key: &str, v: &Value) -> Result<f64> {
    unit.read(v).ok_or_else(|| bad(cmd, format!("`{key}` must be a length: a number in {}, or a text like \"-1.4 m\"", unit.name)))
}

fn high(cmd: &str, unit: &Unit, v: &Value) -> Result<f64> {
    let h = length(cmd, unit, "height", v)?;
    let m = h / unit.per_metre;
    if (HIGH[0]..=HIGH[1]).contains(&m) {
        return Ok(h);
    }
    Err(bad(cmd, format!("`height` is from floor to floor and must be from {} to {} metres: it is {m:.3}", HIGH[0], HIGH[1])))
}

fn times(cmd: &str, key: &str, v: &Value) -> Result<u32> {
    let n = v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64));
    n.and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=MAX_REPEAT).contains(n))
        .ok_or_else(|| bad(cmd, format!("`{key}` must be how many equal storeys the plan stands for: from 1 to {MAX_REPEAT}")))
}

fn spot(cmd: &str, key: &str, v: Option<&Value>) -> Result<Vec2> {
    v.and_then(point_value)
        .filter(|p| in_range(p.x) && in_range(p.y))
        .ok_or_else(|| bad(cmd, format!("`{key}` must be a point of the sheet in drawing units: [x, y]")))
}

fn area(cmd: &str, v: &Value) -> Result<[Vec2; 2]> {
    let form = || bad(cmd, "`area` must be two opposite corners around the plan, in drawing units: [[x, y], [x, y]]");
    let [a, b] = v.as_array().map(Vec::as_slice).ok_or_else(form)? else { return Err(form()) };
    let (a, b) = (spot(cmd, "area", Some(a))?, spot(cmd, "area", Some(b))?);
    if (a.x - b.x).abs() <= 1e-9 || (a.y - b.y).abs() <= 1e-9 {
        return Err(bad(cmd, "The corners of `area` must be apart in both directions."));
    }
    let r = Bounds2::from_points([a, b]);
    Ok([r.min, r.max])
}

fn named(cmd: &str, st: &Storeys3d, own: Option<u32>, v: &Value) -> Result<String> {
    let t = v.as_str().map(str::trim).filter(|t| !t.is_empty() && t.chars().count() <= 255 && !t.chars().any(char::is_control));
    let t = t.ok_or_else(|| bad(cmd, "`name` must be a text of 1 to 255 characters"))?;
    if st.list.iter().any(|x| Some(x.id) != own && x.name.value.to_lowercase() == t.to_lowercase()) {
        return Err(refused(cmd, format!("There is already a storey called \"{t}\".")));
    }
    Ok(t.to_string())
}

/// The numbers of the storeys of the model from the bottom up, and which one is on the ground.
fn order_now(st: &Storeys3d) -> (Vec<u32>, usize) {
    let mut l: Vec<&Storey3d> = st.used().collect();
    l.sort_by_key(|x| x.order.value);
    let ground = l.iter().position(|x| x.order.value == 0).unwrap_or(0);
    (l.iter().map(|x| x.id).collect(), ground)
}

/// Floors that were set and no longer rise from storey to storey are read again.
fn loosen(st: &mut Storeys3d, notes: &mut Vec<String>) {
    let (ids, ground) = order_now(st);
    // The floor everything is counted from.
    let zero = ids.get(ground).and_then(|id| st.get(*id)).filter(|x| x.floor.is_settled()).map_or(0.0, |x| x.floor.value);
    let mut under = f64::NEG_INFINITY;
    for (k, id) in ids.iter().enumerate() {
        let Some(x) = st.list.iter_mut().find(|x| x.id == *id) else { continue };
        if !x.floor.is_settled() {
            continue;
        }
        let z = x.floor.value;
        let fits = z > under && (k == ground || (z > zero) == (k > ground));
        if !fits {
            x.floor.by = StatedBy::Plan;
            notes.push(format!("The floor of \"{}\" was given back to the plan: it no longer fits the order.", x.name.value));
            continue;
        }
        under = z;
    }
}

/// Change the storeys and keep them: `f` settles what it is told and says what else changed.
fn edit(cmd: &str, s: &mut Session, p: &Value, f: impl FnOnce(&mut Storeys3d, &Read, &Unit) -> Result<Vec<String>>) -> Result<Value> {
    let unit = unit_of(cmd, s, p)?;
    let before = now(cmd, s)?;
    let mut st = before.storeys.clone();
    let mut notes = f(&mut st, &before, &unit)?;
    if st.used().next().is_none() && before.storeys.used().next().is_some() {
        return Err(refused(cmd, "At least one storey has to stay in the model."));
    }
    let o = options(s);
    let next = read(cmd, &s.state()?.doc.clone(), Some(st.sane()), o, &Said::default(), true)?;
    if let Some(why) = impossible(&next) {
        return Err(refused(cmd, why));
    }
    done(s, &next, &unit, &mut notes)
}

/// The settings the plan is read with now.
fn options(s: &Session) -> PlanOptions {
    let Ok(d) = s.doc() else { return PlanOptions::default() };
    pending(d.scene3d.storeys.as_deref()).or_else(|| super::super::follow::first_settings(d)).unwrap_or_default()
}

/// Keep them and answer.
fn done(s: &mut Session, r: &Read, unit: &Unit, notes: &mut Vec<String>) -> Result<Value> {
    let changed = keep(s, r.storeys.clone())?;
    let link = s.doc()?.scene3d.from_plan.as_ref().filter(|l| !l.runs.is_empty());
    if changed && link.is_some_and(|l| !l.follow) {
        notes.push("The 3D model is as it was: model3d.update brings it up to date.".into());
    }
    Ok(answer(r, unit, true, notes))
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    only(LIST, p, &["units"])?;
    let unit = unit_of(LIST, s, p)?;
    let r = now(LIST, s)?;
    let saved = s.doc()?.scene3d.storeys.is_some();
    Ok(answer(&r, &unit, saved, &[]))
}

fn propose(s: &mut Session, p: &Value) -> Result<Value> {
    from_plan::known_only(p, &["fresh", "answers", "accept"]).map_err(|e| renamed(e, from_plan::CMD, PROPOSE))?;
    let unit = unit_of(PROPOSE, s, p)?;
    let fresh = super::super::flag(PROPOSE, p, "fresh", false)?;
    let said = Said::of(PROPOSE, p)?;
    let doc = s.state()?.doc.clone();
    let mut stored = if fresh { None } else { super::choose_again(kept(&doc), p) };
    let base = if fresh { PlanOptions::default() } else { options(s) };
    let o = from_plan::options(s, p, base).map_err(|e| renamed(e, from_plan::CMD, PROPOSE))?;
    if from_plan::has_options(p) {
        // Remembered for the model that is made of it; which plans are used is in the storeys.
        let own = PlanOptions { plans: Default::default(), storeys: None, ..o.clone() };
        let v = super::super::follow::keep_settings(&doc, &own).0;
        stored.get_or_insert_default().options = Some(v);
    }
    let mut r = read(PROPOSE, &doc, stored, o, &said, true)?;
    if let Some(why) = impossible(&r) {
        return Err(refused(PROPOSE, why));
    }
    if r.found.storeys.is_empty() {
        let why = r.found.report.warnings.first().cloned().unwrap_or_else(|| "No walls were found in the drawing.".into());
        return Err(refused(
            PROPOSE,
            format!("{why} Show the layers of the plans, or say which layer has the walls: {{\"layers\": {{\"A-WALL\": \"wall\"}}}}."),
        ));
    }
    r.storeys = r.storeys.sane();
    done(s, &r, &unit, &mut Vec::new())
}

/// `there` as a point of the plan of the storey below: the one given may lie in the plan of any
/// storey, since they stand over each other.
fn below(cmd: &str, st: &Storeys3d, r: &Read, i: usize, there: Vec2) -> Result<Vec2> {
    let ids = order_now(st).0;
    let own = st.list.get(i).map(|x| x.id).unwrap_or(0);
    let under = ids.iter().take_while(|id| **id != own).filter(|id| moved(&r.found, **id).is_some()).last();
    let name = |i: usize| st.list.get(i).map(|x| x.name.value.as_str()).unwrap_or_default();
    let Some(under) = under.filter(|_| ids.contains(&own)) else {
        return Err(refused(cmd, format!("\"{}\" is the lowest storey: there is nothing it stands over. Align the ones above it.", name(i))));
    };
    let plans = &r.found.report.plans;
    let on = plans.iter().find(|p| p.storey.is_some_and(|id| id != own && ids.contains(&id)) && Bounds2::new(p.min, p.max).contains(there));
    let by = on.map(|p| p.moved).or_else(|| moved(&r.found, *under)).unwrap_or_default();
    Ok(there + by - moved(&r.found, *under).unwrap_or_default())
}

fn parts(cmd: &str, r: &Read, x: &Storey3d, unit: &Unit, v: &Value) -> Result<Vec<StoreyPart3d>> {
    let form = "`parts` must be a list like [{\"floor\": -1.4, \"rooms\": [\"FAMILY ROOM\", [x, y]]}]: the floor level of the part, and its rooms by name or by a point in each";
    let list = v.as_array().filter(|a| a.len() <= MAX_PARTS).ok_or_else(|| bad(cmd, form))?;
    let rooms = &r.found.report.rooms;
    let own: BTreeSet<usize> = r.found.storey_of.iter().enumerate().filter(|(_, id)| **id == x.id).map(|(i, _)| i).collect();
    let mut out = Vec::new();
    for (k, part) in list.iter().enumerate() {
        let o = part.as_object().filter(|o| o.keys().all(|k| k == "floor" || k == "rooms" || k == "names")).ok_or_else(|| bad(cmd, form))?;
        let floor = length(cmd, unit, &format!("parts[{k}].floor"), o.get("floor").unwrap_or(&Value::Null))?;
        if (floor - x.floor.value).abs() > PART * unit.per_metre {
            return Err(bad(
                cmd,
                format!(
                    "`parts[{k}].floor` is more than {PART} m from the floor of the storey: a part is a room of the storey a few steps up or down"
                ),
            ));
        }
        let mut points = Vec::new();
        for v in o.get("rooms").and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= MAX_PART_ROOMS).ok_or_else(|| bad(cmd, form))? {
            // (A point can be written as a text too.)
            let name = v.as_str().map(str::trim);
            let hit: Vec<Vec2> = rooms
                .iter()
                .filter(|m| own.contains(&m.level) && name.is_some_and(|t| m.name.to_lowercase() == t.to_lowercase()))
                .map(|m| m.at)
                .collect();
            if let (true, Some(t)) = (hit.is_empty() && point_value(v).is_none(), name) {
                let all: Vec<&str> = rooms.iter().filter(|m| own.contains(&m.level)).map(|m| m.name.as_str()).collect();
                let near = closest(t, all.iter().copied()).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
                return Err(refused(cmd, format!("`parts[{k}].rooms`: \"{}\" has no room \"{t}\".{near} It has {}.", x.name.value, all.join(", "))));
            }
            if hit.is_empty() {
                points.push(spot(cmd, &format!("parts[{k}].rooms"), Some(v))?);
            }
            points.extend(hit);
        }
        points.dedup_by(|a, b| a.near(*b, 1e-9));
        out.push(StoreyPart3d { floor, rooms: points });
    }
    Ok(out)
}

fn reset(cmd: &str, st: &mut Storeys3d, i: usize, v: &Value) -> Result<()> {
    let names: Vec<&str> = match v {
        Value::String(t) if t.eq_ignore_ascii_case("all") => VALUES.to_vec(),
        Value::String(t) => vec![t.as_str()],
        Value::Array(a) => a.iter().map(|v| v.as_str().unwrap_or("")).collect(),
        _ => vec![""],
    };
    let Some(x) = st.list.get_mut(i) else { return Ok(()) };
    for n in names {
        let slot = match n {
            "name" => &mut x.name.by,
            "used" => &mut x.used.by,
            "order" => &mut x.order.by,
            "floor" => &mut x.floor.by,
            "height" => &mut x.height.by,
            "repeat" => &mut x.repeat.by,
            "area" => &mut x.area.by,
            "align" => &mut x.align.by,
            "parts" => &mut x.parts.by,
            _ => return Err(bad(cmd, format!("`reset` must be \"all\" or a list of what is read from the plan again: {}", VALUES.join(", ")))),
        };
        *slot = StatedBy::Plan;
    }
    Ok(())
}

fn said_moved(names: &[String], notes: &mut Vec<String>) {
    if !names.is_empty() {
        let l: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
        notes.push(format!("The floors that were set over or under it went along: {}.", l.join(", ")));
    }
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const OWN: &[&str] = &["storey", "name", "used", "floor", "height", "repeat", "area", "align", "parts", "reset", "units"];
    if given(p, "order").is_some() {
        return Err(bad(SET, "The order is set with model3d.storeys.reorder: {\"storey\": 2, \"above\": 1} or {\"storeys\": [1, 2]}."));
    }
    only(SET, p, OWN)?;
    if !OWN.iter().any(|k| !["storey", "units"].contains(k) && given(p, k).is_some()) {
        return Err(bad(
            SET,
            format!("Say what to set: {}.", OWN.iter().filter(|k| !["storey", "units"].contains(*k)).copied().collect::<Vec<_>>().join(", ")),
        ));
    }
    edit(SET, s, p, |st, r, unit| {
        let i = find(SET, r, "storey", p.get("storey"))?;
        let mut notes = Vec::new();
        if let Some(v) = given(p, "reset") {
            reset(SET, st, i, v)?;
        }
        let id = st.list.get(i).map(|x| x.id);
        if let Some(v) = given(p, "name") {
            let n = named(SET, st, id, v)?;
            st.list.get_mut(i).into_iter().for_each(|x| x.name = decided(n.clone()));
        }
        if let Some(v) = given(p, "used") {
            let used = v.as_bool().ok_or_else(|| bad(SET, "`used` must be true or false"))?;
            st.list.get_mut(i).into_iter().for_each(|x| x.used = decided(used));
        }
        if let Some(v) = given(p, "repeat") {
            let n = times(SET, "repeat", v)?;
            said_moved(&set_repeat(&mut st.list, i, n, StatedBy::Decided, &decided(())), &mut notes);
        }
        if let Some(v) = given(p, "area") {
            let a = area(SET, v)?;
            st.list.get_mut(i).into_iter().for_each(|x| x.area = decided(Some(a)));
        }
        if let Some(v) = given(p, "height") {
            let h = high(SET, unit, v)?;
            said_moved(&set_height(&mut st.list, i, h, StatedBy::Decided, &decided(())), &mut notes);
        }
        if let Some(v) = given(p, "floor") {
            let z = length(SET, unit, "floor", v)?;
            st.list.get_mut(i).into_iter().for_each(|x| x.floor = decided(z));
        }
        if let Some(v) = given(p, "align") {
            let here = spot(SET, "align.here", v.get("here"))?;
            let there = below(SET, st, r, i, spot(SET, "align.there", v.get("there"))?)?;
            st.list.get_mut(i).into_iter().for_each(|x| x.align = decided(Some([here, there])));
        }
        if let (Some(v), Some(x)) = (given(p, "parts"), st.list.get(i)) {
            let l = parts(SET, r, x, unit, v)?;
            st.list.get_mut(i).into_iter().for_each(|x| x.parts = decided(l.clone()));
        }
        Ok(notes)
    })
}

/// Take a storey out of the order and put it over or under another one.
fn beside(cmd: &str, st: &mut Storeys3d, r: &Read, id: u32, p: &Value) -> Result<bool> {
    let (above, under) = (given(p, "above"), given(p, "below"));
    let (key, v) = match (above, under) {
        (Some(_), Some(_)) => return Err(bad(cmd, "Say either `above` or `below`, not both.")),
        (Some(v), None) => ("above", v),
        (None, Some(v)) => ("below", v),
        (None, None) => return Ok(false),
    };
    let to = find(cmd, r, key, Some(v))?;
    let other = r.storeys.list.get(to).filter(|x| x.used.value && x.id != id);
    let other = other.ok_or_else(|| refused(cmd, format!("`{key}` must be another storey that is in the model.")))?.id;
    let (mut ids, ground) = order_now(st);
    let on_ground = ids.get(ground).copied();
    ids.retain(|x| *x != id);
    let at = ids.iter().position(|x| *x == other).unwrap_or(0) + usize::from(key == "above");
    ids.insert(at, id);
    let ground = on_ground.and_then(|g| ids.iter().position(|x| *x == g)).unwrap_or(0);
    order(&mut st.list, &ids, ground, StatedBy::Decided, &decided(()));
    Ok(true)
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    only(ADD, p, &["name", "area", "above", "below", "floor", "height", "repeat", "units"])?;
    edit(ADD, s, p, |st, r, unit| {
        if st.list.len() >= MAX_STOREYS {
            return Err(refused(ADD, format!("A drawing can have at most {MAX_STOREYS} storeys; one plan can stand for several of them.")));
        }
        let mut x = Storey3d {
            id: st.next_id(),
            used: decided(true),
            repeat: Stated3d::read(1, 1.0, Why3d::new("repeat-one", json!({}), "one plan, one storey")),
            ..Storey3d::default()
        };
        if let Some(v) = given(p, "name") {
            x.name = decided(named(ADD, st, None, v)?);
        }
        if let Some(v) = given(p, "area") {
            let a = area(ADD, v)?;
            let b = Bounds2::from_points(a);
            // The plan that is there may be a storey already.
            let whole = |q: &Bounds2| b.contains_box(q) || q.contains_box(&b);
            let there = r.found.report.plans.iter().find(|q| b.contains(Bounds2::new(q.min, q.max).center()) && whole(&Bounds2::new(q.min, q.max)));
            if let Some(y) = there.and_then(|q| r.storeys.get(q.storey?)) {
                let how = if y.used.value { "it is in the model" } else { "it is not used: model3d.storeys.set with `used` true uses it" };
                return Err(refused(ADD, format!("The plan in that area is the storey {} \"{}\" already; {how}.", y.id, y.name.value)));
            }
            x.area = decided(Some(a));
        }
        if let Some(v) = given(p, "repeat") {
            x.repeat = decided(times(ADD, "repeat", v)?);
        }
        if let Some(v) = given(p, "height") {
            x.height = decided(high(ADD, unit, v)?);
        }
        if let Some(v) = given(p, "floor") {
            x.floor = decided(length(ADD, unit, "floor", v)?);
        }
        let (id, plain) = (x.id, x.area.value.is_none());
        st.list.push(x);
        // Without a word it is the highest; with a plan, its title and its levels say more.
        let mut notes = Vec::new();
        if !beside(ADD, st, r, id, p)? && plain {
            let (mut ids, ground) = order_now(&Storeys3d { list: st.list.iter().filter(|x| x.id != id).cloned().collect(), ..Storeys3d::default() });
            ids.push(id);
            order(&mut st.list, &ids, ground, StatedBy::Decided, &decided(()));
        }
        loosen(st, &mut notes);
        if plain {
            notes.push("It has no plan: the model leaves its height free. Give it the area of its plan, or repeat the plan of another storey with model3d.storeys.repeat.".into());
        }
        Ok(notes)
    })
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    only(REMOVE, p, &["storey", "units"])?;
    edit(REMOVE, s, p, |st, r, _| {
        let i = find(REMOVE, r, "storey", p.get("storey"))?;
        let Some(x) = st.list.get(i) else { return Ok(Vec::new()) };
        let (id, name) = (x.id, x.name.value.clone());
        if r.found.report.plans.iter().any(|q| q.storey == Some(id)) {
            // Its plan is on the sheet and would be found again.
            st.list.get_mut(i).into_iter().for_each(|x| x.used = Stated3d::decided(false, Why3d::new("removed", json!({}), "it was removed")));
            return Ok(vec![format!("\"{name}\" is no longer in the model; its plan is still on the sheet, so it stays in the list as not used.")]);
        }
        st.list.remove(i);
        Ok(vec![format!("\"{name}\" was removed.")])
    })
}

fn reorder(s: &mut Session, p: &Value) -> Result<Value> {
    only(REORDER, p, &["storeys", "storey", "above", "below", "ground", "units"])?;
    edit(REORDER, s, p, |st, r, _| {
        let mut any = false;
        if let Some(v) = given(p, "storeys") {
            let l = v.as_array().filter(|a| !a.is_empty() && a.len() <= MAX_STOREYS);
            let l = l.ok_or_else(|| bad(REORDER, "`storeys` must be the storeys from the bottom up, by number or name: [1, 2, 3]"))?;
            let mut ids: Vec<u32> = Vec::new();
            for v in l {
                let i = find(REORDER, r, "storeys", Some(v))?;
                let id = st.list.get(i).map(|x| x.id).unwrap_or(0);
                if ids.contains(&id) {
                    return Err(bad(REORDER, format!("`storeys` has the storey {v} twice.")));
                }
                ids.push(id);
            }
            let (now, ground) = order_now(st);
            let left: Vec<String> = st.used().filter(|x| !ids.contains(&x.id)).map(|x| format!("{} \"{}\"", x.id, x.name.value)).collect();
            if !left.is_empty() {
                return Err(refused(
                    REORDER,
                    format!("`storeys` must have all storeys of the model: {} is missing. model3d.storeys.remove leaves one out.", left.join(", ")),
                ));
            }
            for x in st.list.iter_mut().filter(|x| ids.contains(&x.id) && !x.used.value) {
                x.used = decided(true);
            }
            let on_ground = now.get(ground).copied();
            let ground = on_ground.and_then(|g| ids.iter().position(|x| *x == g)).unwrap_or(0);
            order(&mut st.list, &ids, ground, StatedBy::Decided, &decided(()));
            any = true;
        }
        if given(p, "storey").is_some() {
            let i = find(REORDER, r, "storey", p.get("storey"))?;
            let id = st.list.get(i).map(|x| x.id).unwrap_or(0);
            if !st.list.get(i).is_some_and(|x| x.used.value) {
                st.list.get_mut(i).into_iter().for_each(|x| x.used = decided(true));
            }
            if !beside(REORDER, st, r, id, p)? {
                return Err(bad(REORDER, "Say where it goes: `above` or `below` another storey."));
            }
            any = true;
        }
        if let Some(v) = given(p, "ground") {
            let i = find(REORDER, r, "ground", Some(v))?;
            let id = st.list.get(i).map(|x| x.id).unwrap_or(0);
            let ids = order_now(st).0;
            let at = ids.iter().position(|x| *x == id).ok_or_else(|| refused(REORDER, "`ground` must be a storey of the model."))?;
            order(&mut st.list, &ids, at, StatedBy::Decided, &decided(()));
            // Heights count from the ground floor: those that were set counted from another one.
            for x in st.list.iter_mut().filter(|x| x.used.value) {
                x.floor.by = StatedBy::Plan;
            }
            any = true;
        }
        if !any {
            return Err(bad(
                REORDER,
                "Say the order: {\"storeys\": [1, 2, 3]} from the bottom up, {\"storey\": 3, \"above\": 1}, or {\"ground\": 2}.",
            ));
        }
        let mut notes = Vec::new();
        loosen(st, &mut notes);
        Ok(notes)
    })
}

fn repeat(s: &mut Session, p: &Value) -> Result<Value> {
    only(REPEAT, p, &["storey", "times", "units"])?;
    let n = times(REPEAT, "times", p.get("times").unwrap_or(&Value::Null))?;
    edit(REPEAT, s, p, |st, r, _| {
        let i = find(REPEAT, r, "storey", p.get("storey"))?;
        let mut notes = Vec::new();
        said_moved(&set_repeat(&mut st.list, i, n, StatedBy::Decided, &decided(())), &mut notes);
        Ok(notes)
    })
}

fn align(s: &mut Session, p: &Value) -> Result<Value> {
    only(ALIGN, p, &["storey", "here", "there", "match", "units"])?;
    let by_match = super::super::flag(ALIGN, p, "match", false)?;
    let (here, there) = (given(p, "here"), given(p, "there"));
    if by_match == (here.is_some() || there.is_some()) {
        return Err(bad(
            ALIGN,
            "Say either {\"here\": [x, y], \"there\": [x, y]}, a point of its plan and the point of the plan below it stands over, or {\"match\": true} to lay the walls of both plans over each other.",
        ));
    }
    let doc = s.state()?.doc.clone();
    let o = options(s);
    edit(ALIGN, s, p, |st, r, _| {
        let i = find(ALIGN, r, "storey", p.get("storey"))?;
        if !by_match {
            let here = spot(ALIGN, "here", here)?;
            let there = below(ALIGN, st, r, i, spot(ALIGN, "there", there)?)?;
            st.list.get_mut(i).into_iter().for_each(|x| x.align = decided(Some([here, there])));
            return Ok(Vec::new());
        }
        // (Refuses the lowest one.)
        below(ALIGN, st, r, i, Vec2::ZERO)?;
        let mut free = st.clone();
        free.list.get_mut(i).into_iter().for_each(|x| x.align = Stated3d::default());
        let id = st.list.get(i).map(|x| x.id).unwrap_or(0);
        let again = read(ALIGN, &doc, Some(free), o, &Said::default(), true)?;
        let best = again.storeys.get(id).map(|x| x.align.clone()).filter(|a| a.value.is_some() && a.sure >= 0.5);
        let best = best.ok_or_else(|| {
            refused(ALIGN, "The walls of the two plans have too little in common to match them: give a point of each, `here` and `there`.")
        })?;
        let mut why = Why3d::new("align-matched", json!({}), format!("the plans were matched: {}", best.why));
        why.codes.extend(best.reasons.iter().cloned());
        let t = why.text.clone();
        st.list.get_mut(i).into_iter().for_each(|x| x.align = Stated3d::decided(best.value, why.clone()));
        Ok(vec![format!("{}{}.", t.get(..1).unwrap_or_default().to_uppercase(), t.get(1..).unwrap_or_default())])
    })
}

fn accept(s: &mut Session, p: &Value) -> Result<Value> {
    only(ACCEPT, p, &["questions", "answers", "everything", "units"])?;
    let unit = unit_of(ACCEPT, s, p)?;
    let everything = super::super::flag(ACCEPT, p, "everything", false)?;
    let only: Option<BTreeSet<String>> = match given(p, "questions") {
        None => None,
        Some(v) => {
            let l: Option<BTreeSet<String>> = v.as_array().and_then(|a| a.iter().map(|v| v.as_str().map(str::to_string)).collect());
            Some(l.ok_or_else(|| bad(ACCEPT, "`questions` must be a list of their ids: [\"height:1\"]"))?)
        }
    };
    let open = now(ACCEPT, s)?.found.questions.iter().map(|q| q.id.clone()).collect::<BTreeSet<_>>();
    if let Some(x) = only.iter().flatten().find(|x| !open.contains(*x)) {
        let l: Vec<&str> = open.iter().map(String::as_str).collect();
        let there = if l.is_empty() { "there is none".to_string() } else { format!("open are {}", l.join(", ")) };
        return Err(refused(ACCEPT, format!("`questions`: \"{x}\" is not an open question; {there}.")));
    }
    let said = Said { answers: Said::of(ACCEPT, p)?.answers, accept: true, only };
    let mut r = now_with(ACCEPT, s, &said)?;
    if everything {
        let mut st = r.storeys.clone();
        for x in &mut st.list {
            let all = [&mut x.name.by, &mut x.used.by, &mut x.order.by, &mut x.floor.by, &mut x.height.by, &mut x.repeat.by, &mut x.area.by];
            for by in all.into_iter().chain([&mut x.align.by, &mut x.parts.by]).filter(|b| **b == StatedBy::Plan) {
                *by = StatedBy::Accepted;
            }
        }
        r = read(ACCEPT, &s.state()?.doc.clone(), Some(st), options(s), &Said::default(), true)?;
    }
    if let Some(why) = impossible(&r) {
        return Err(refused(ACCEPT, why));
    }
    done(s, &r, &unit, &mut Vec::new())
}

// ---------- step by step ----------

const WHICH: Q = Q::Text { key: "storey", msg: "Enter the number or the name of the storey", optional: false };

fn is(a: &Map<String, Value>, v: &str) -> bool {
    a.get("what").and_then(Value::as_str) == Some(v)
}

const SET_GUIDE: Guide = guide(
    "model3d.storeys.set",
    &[
        WHICH,
        Q::Text { key: "name", msg: "Enter a new name, or press Enter to keep it", optional: true },
        Q::Num { key: "floor", msg: "Specify the level of its floor in metres, or press Enter to keep it", def: Def::Skip },
        Q::Num { key: "height", msg: "Specify its height from floor to floor in metres, or press Enter to keep it", def: Def::Skip },
    ],
)
.options(&[
    ("Used", Q::YesNo { key: "used", msg: "Is it in the model?", default: true }),
    ("Repeat", Q::Num { key: "repeat", msg: "Specify how many equal storeys its plan stands for", def: Def::Num(1.0) }),
]);
const ADD_GUIDE: Guide = guide(
    "model3d.storeys.add",
    &[
        point("p1", "Specify first corner around its plan"),
        Q::Corner { key: "p2", msg: "Specify opposite corner", from: "p1" },
        Q::Text { key: "name", msg: "Enter its name, or press Enter for its title", optional: true },
    ],
);
const REMOVE_GUIDE: Guide = guide("model3d.storeys.remove", &[WHICH]);
const REORDER_GUIDE: Guide = guide(
    "model3d.storeys.reorder",
    &[WHICH, Q::Text { key: "above", msg: "Enter the number or the name of the storey it stands on", optional: false }],
);
const REPEAT_GUIDE: Guide =
    guide("model3d.storeys.repeat", &[WHICH, Q::Num { key: "times", msg: "Specify how many equal storeys its plan stands for", def: Def::Num(2.0) }]);
fn by_points(a: &Map<String, Value>) -> bool {
    is(a, "points")
}
const ALIGN_GUIDE: Guide = guide(
    "model3d.storeys.align",
    &[
        WHICH,
        Q::Choice { key: "what", msg: "Align it by", options: &[("Points", "points"), ("Match", "match")] },
        Q::If { when: by_points, ask: &point("here", "Specify a point of its plan") },
        Q::If { when: by_points, ask: &point("there", "Specify the same point in the plan of the storey below") },
    ],
);
const ACCEPT_GUIDE: Guide = guide(
    "model3d.storeys.accept",
    &[Q::YesNo { key: "everything", msg: "Keep all values as they are now, also those that were clear?", default: false }],
);

/// Shows the storeys before the questions.
struct Listed(Box<dyn crate::Interactive>);
impl crate::Interactive for Listed {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn prompt(&self, s: &Session) -> crate::Prompt {
        self.0.prompt(s)
    }
    fn begin(&mut self, s: &mut Session) -> Result<crate::Step> {
        for t in lines(&now(LIST, s)?) {
            s.echo(t);
        }
        self.0.begin(s)
    }
    fn input(&mut self, s: &mut Session, i: crate::Input) -> Result<crate::Step> {
        self.0.input(s, i)
    }
}

/// The storeys and the questions as people read them.
fn lines(r: &Read) -> Vec<String> {
    let k = r.found.report.metres_per_unit;
    let m = |v: f64| super::metres(v * k);
    let mut out: Vec<String> = r
        .storeys
        .list
        .iter()
        .take(50)
        .map(|x| match (x.used.value, x.repeat.value) {
            (false, _) => format!("{} {}: not used", x.id, x.name.value),
            (_, n) => {
                let n = if n > 1 { format!(", {n} times") } else { String::new() };
                format!("{} {}: floor at {} m, {} m high{n}", x.id, x.name.value, m(x.floor.value), m(x.height.value))
            }
        })
        .collect();
    out.extend(r.found.questions.iter().take(20).map(|q| {
        let is = q.options.iter().find(|a| a.proposed).map(|a| a.text.as_str()).unwrap_or_default();
        format!("Question {}: {} Proposed: {is}", q.id, q.text)
    }));
    out
}

fn listed(g: &'static Guide) -> Result<Box<dyn crate::Interactive>> {
    Ok(Box::new(Listed(guide::run(g)?)))
}

/// The step-by-step form gives points one by one and its choices by name.
fn plainly(p: &Value) -> Value {
    let mut p = p.clone();
    let Some(o) = p.as_object_mut() else { return p };
    if let (Some(a), Some(b)) = (o.remove("p1"), o.remove("p2")) {
        o.insert("area".into(), json!([a, b]));
    }
    if let Some(v) = o.remove("what").filter(|v| v == "match") {
        o.insert(v.as_str().unwrap_or("match").into(), json!(true));
    }
    p
}

fn add_or_guided(s: &mut Session, p: &Value) -> Result<Value> {
    add(s, &plainly(p))
}

fn align_or_guided(s: &mut Session, p: &Value) -> Result<Value> {
    align(s, &plainly(p))
}

/// The parameters of a command and what every one of them answers.
macro_rules! with_answer {
    ($own:literal) => {
        concat!(
            $own,
            " \u{2192} {units, saved, chosen, storeys: [{id, name, used, order (0: the ground storey), floor, height (floor to floor), repeat, area, align: {here, there}, parts: [{floor, rooms, names}], plan, levels, stated: {<value>: {by: plan|accepted|decided, sure, why}}}], questions: [{id, about, storey, name, text, why, sure, area, options: [{text, proposed, answer, command: {id, params}}]}], notes, message}"
        )
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(LIST, "Storeys", list)
            .alias(&["storeys"])
            .params(with_answer!("{units? (m|cm|mm|ft|in|drawing, for floors and heights; default m)}: the storeys the plans of the sheet are, who said each value, and what the plan does not say. Areas and points are drawing units"))
            .noundo(),
        CommandSpec::new(PROPOSE, "Propose Storeys", propose)
            .params(with_answer!("{fresh? (true: forget what was decided), answers?: {question: answer}, accept? (true: what is not answered is as proposed), units?; and any option of model3d.fromPlan about reading the plan (layers, wallHeight, plans, window), kept for the model that is made next}. Reads the plans and keeps their storeys in the drawing")),
        CommandSpec::new(SET, "Set Storey", set)
            .params(with_answer!("{storey: number or name, name?, floor? (level of its finished floor), height? (from floor to floor), used?, repeat? (equal storeys its plan stands for), area?: [[x, y], [x, y]], align?: {here: [x, y], there: [x, y]}, parts?: [{floor, rooms: [name or [x, y]]}] (rooms with a floor level of their own), reset?: \"all\" | [value] (read from the plan again), units?}. What is set is decided and never guessed again"))
            .interactive(|_| listed(&SET_GUIDE)),
        CommandSpec::new(ADD, "Add Storey", add_or_guided)
            .params(with_answer!("{area?: [[x, y], [x, y]] (around its plan on the sheet), name?, above? | below?: storey, floor?, height?, repeat?, units?}"))
            .interactive(|_| listed(&ADD_GUIDE)),
        CommandSpec::new(REMOVE, "Remove Storey", remove)
            .params(with_answer!("{storey}. One whose plan is on the sheet stays in the list as not used"))
            .interactive(|_| listed(&REMOVE_GUIDE)),
        CommandSpec::new(REORDER, "Order Storeys", reorder)
            .params(with_answer!("{storeys: [storey] (all of the model, from the bottom up)} | {storey, above | below: storey} | {ground: storey} (which one is on the ground)"))
            .interactive(|_| listed(&REORDER_GUIDE)),
        CommandSpec::new(REPEAT, "Repeat Storey", repeat)
            .params(with_answer!("{storey, times (1 to 200)}: its plan stands for so many equal storeys, one over the other"))
            .interactive(|_| listed(&REPEAT_GUIDE)),
        CommandSpec::new(ALIGN, "Align Storey", align_or_guided)
            .params(with_answer!("{storey, here: [x, y] (a point of its plan), there: [x, y] (the same point in the plan of the storey below or of any other)} | {storey, match: true} (lay the walls of both plans over each other)"))
            .interactive(|_| listed(&ALIGN_GUIDE)),
        CommandSpec::new(ACCEPT, "Accept Storeys", accept)
            .params(with_answer!("{questions?: [id] (default: all that are open), answers?: {question: answer}, everything? (true: all values stay as they are now, also those that were clear)}. Takes what is proposed; that is kept in the drawing"))
            .interactive(|_| listed(&ACCEPT_GUIDE)),
    ]
}
