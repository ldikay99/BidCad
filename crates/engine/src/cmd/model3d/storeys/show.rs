//! The storeys and their questions as JSON.

use bidcad_doc::{Stated3d, StatedBy, Storey3d, Worded3d};
use bidcad_scene::plan::{Decision, Question};
use serde_json::{Map, Value, json};

use super::super::measure::Unit;
use super::Read;

/// "3.20".
pub(crate) fn metres(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    let v = if v == 0.0 { 0.0 } else { v };
    if ((v * 100.0).round() / 100.0 - v).abs() < 1e-9 { format!("{v:.2}") } else { format!("{v:.3}") }
}

fn codes(l: &[Worded3d]) -> Vec<Value> {
    l.iter().map(|x| json!({ "code": x.code, "params": x.params })).collect()
}

fn stated<T>(v: &Stated3d<T>) -> Value {
    let by = match v.by {
        StatedBy::Plan => "plan",
        StatedBy::Accepted => "accepted",
        StatedBy::Decided => "decided",
    };
    json!({ "by": by, "sure": (v.sure * 100.0).round() / 100.0, "why": v.why, "reasons": codes(&v.reasons) })
}

fn storey(r: &Read, x: &Storey3d, unit: &Unit) -> Value {
    let plans = &r.found.report.plans;
    let plan = plans.iter().position(|p| p.storey == Some(x.id));
    let levels: Vec<&str> = r.found.levels.iter().zip(&r.found.storey_of).filter(|(_, id)| **id == x.id).map(|(l, _)| l.name.as_str()).collect();
    let rooms = &r.found.report.rooms;
    let named = |p: &bidcad_geom::Vec2| rooms.iter().find(|k| k.at.dist(*p) < 1e-6 * (1.0 + p.len())).map(|k| k.name.as_str());
    let parts: Vec<Value> = x
        .parts
        .value
        .iter()
        .map(|p| {
            let names: Vec<&str> = p.rooms.iter().filter_map(named).collect();
            json!({ "floor": unit.out(p.floor), "rooms": p.rooms.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(), "names": names })
        })
        .collect();
    json!({
        "id": x.id,
        "name": x.name.value,
        "used": x.used.value,
        "order": x.order.value,
        "floor": unit.out(x.floor.value),
        "height": unit.out(x.height.value),
        "repeat": x.repeat.value,
        "area": x.area.value.map(|a| a.map(|p| [p.x, p.y])),
        "align": x.align.value.map(|[a, b]| json!({ "here": [a.x, a.y], "there": [b.x, b.y] })),
        "parts": parts,
        "plan": plan,
        "levels": levels,
        "stated": {
            "name": stated(&x.name), "used": stated(&x.used), "order": stated(&x.order), "floor": stated(&x.floor), "height": stated(&x.height),
            "repeat": stated(&x.repeat), "area": stated(&x.area), "align": stated(&x.align), "parts": stated(&x.parts),
        },
    })
}

/// The command that decides it, ready to run.
fn command(d: &Decision) -> Value {
    let set = |params: Value| json!({ "id": "model3d.storeys.set", "params": params });
    match d {
        Decision::Used { storey, used } => set(json!({ "storey": storey, "used": used })),
        Decision::Height { storey, height } => set(json!({ "storey": storey, "height": height })),
        Decision::Repeat { storey, times } => json!({ "id": "model3d.storeys.repeat", "params": { "storey": storey, "times": times } }),
        Decision::Order { storeys } => json!({ "id": "model3d.storeys.reorder", "params": { "storeys": storeys } }),
        Decision::Align { storey, here, there } => json!({
            "id": "model3d.storeys.align",
            "params": { "storey": storey, "here": [here.x, here.y], "there": [there.x, there.y] },
        }),
    }
}

/// What to give for it in `answers`.
fn value(d: &Decision) -> Value {
    match d {
        Decision::Used { used, .. } => json!(used),
        Decision::Height { height, .. } => json!(height),
        Decision::Repeat { times, .. } => json!(times),
        Decision::Order { storeys } => json!(storeys),
        Decision::Align { here, there, .. } => json!({ "here": [here.x, here.y], "there": [there.x, there.y] }),
    }
}

fn question(r: &Read, q: &Question) -> Value {
    let name = q.storey.and_then(|id| r.storeys.get(id)).map(|x| x.name.value.as_str());
    let options: Vec<Value> = q
        .options
        .iter()
        .map(|a| {
            json!({
                "text": a.text, "code": a.said.code, "params": a.said.params,
                "proposed": a.proposed, "answer": value(&a.decision), "command": command(&a.decision),
            })
        })
        .collect();
    json!({
        "id": q.id,
        "about": q.what.word(),
        "storey": q.storey,
        "name": name,
        "text": q.text,
        "code": q.said.code,
        "params": q.said.params,
        "why": q.why,
        "reasons": codes(&q.reasons),
        "sure": (q.sure * 100.0).round() / 100.0,
        "area": q.area.map(|a| a.map(|p| [p.x, p.y])),
        "options": options,
    })
}

pub(crate) fn storeys_json(r: &Read, unit: &Unit) -> Vec<Value> {
    r.storeys.list.iter().map(|x| storey(r, x, unit)).collect()
}

pub(crate) fn questions_json(r: &Read) -> Vec<Value> {
    r.found.questions.iter().map(|q| question(r, q)).collect()
}

/// "2 storeys: GROUND FLOOR at 0.00 m, 3.00 m high; ...".
fn sentence(r: &Read) -> String {
    let u = r.found.report.metres_per_unit;
    let used: Vec<String> = r
        .found
        .storeys
        .iter()
        .filter(|x| x.used.value)
        .map(|x| {
            let times = if x.repeat.value > 1 { format!("{} times ", x.repeat.value) } else { String::new() };
            format!("\"{}\" at {} m, {times}{} m high", x.name.value, metres(x.floor.value * u), metres(x.height.value * u))
        })
        .collect();
    let left = r.storeys.list.len().saturating_sub(used.len());
    let mut t = match used.len() {
        0 => "No floor plan was found that is a storey.".to_string(),
        1 => format!("One storey: {}.", used.join("")),
        n => format!("{n} plans are storeys, from the bottom up: {}.", used.join("; ")),
    };
    if left > 0 {
        t += &format!(" {left} more {} not used.", if left == 1 { "is" } else { "are" });
    }
    match r.found.questions.as_slice() {
        [] => {}
        [q] => t += &format!(" One question is open: {}", q.text),
        l => t += &format!(" {} questions are open: {}", l.len(), l.iter().take(5).map(|q| q.text.as_str()).collect::<Vec<_>>().join(" ")),
    }
    t
}

/// The answer of every storey command. `saved`: the drawing keeps them.
pub(super) fn answer(r: &Read, unit: &Unit, saved: bool, notes: &[String]) -> Value {
    let mut o = Map::new();
    let mut put = |k: &str, v: Value| {
        o.insert(k.into(), v);
    };
    put("units", json!(unit.name));
    put("saved", json!(saved));
    put("chosen", json!(r.storeys.chosen));
    put("storeys", json!(storeys_json(r, unit)));
    put("questions", json!(questions_json(r)));
    put("notes", json!(notes));
    let mut t = sentence(r);
    for n in notes {
        t += &format!(" {n}");
    }
    put("message", json!(t));
    Value::Object(o)
}
