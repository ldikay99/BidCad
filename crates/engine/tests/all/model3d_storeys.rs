//! The storeys of a building: proposed, asked, decided, built, and never guessed again.

use std::sync::Arc;

use bidcad_doc::{Drawing, Model3d, Shape3d, StatedBy, Storeys3d};
use bidcad_engine::Input;
use bidcad_geom::Vec2;
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::houses::{self, Def, NEXT, Paper, v};
use crate::model3d::{Rig, at, close, text};

pub const FROM: &str = "model3d.fromPlan";
const LIST: &str = "model3d.storeys";

/// A session with these plans on its sheet, in millimetres.
pub fn sheet(plans: &[Def]) -> Rig {
    with(Paper::row(plans))
}

pub fn with(d: Drawing) -> Rig {
    let mut r = Rig::new();
    r.run("new", json!({ "units": "metric" }));
    r.0.state_mut().unwrap().doc = Arc::new(d);
    r
}

pub fn doc(r: &Rig) -> Arc<Drawing> {
    r.0.state().unwrap().doc.clone()
}

fn kept(r: &Rig) -> Storeys3d {
    (**doc(r).scene3d.storeys.as_ref().unwrap()).clone()
}

/// Two storeys that say nothing of themselves: no titles, no levels.
pub fn silent() -> Vec<Def> {
    let mut l = houses::two();
    for p in &mut l {
        p.title.clear();
        p.texts.retain(|t| !t.1.starts_with('+'));
        p.stairs.iter_mut().for_each(|s| s.sign.clear());
    }
    l
}

/// Floor and height of the storeys of the model, metres, from the bottom up.
fn stand(v: &Value) -> Vec<(f64, f64)> {
    let f = |x: &Value, k: &str| x[k].as_f64().unwrap();
    v["storeys"].as_array().unwrap().iter().filter(|x| x["used"] == true).map(|x| (f(x, "floor"), f(x, "height"))).collect()
}

fn ids(v: &Value) -> Vec<u64> {
    v["storeys"].as_array().unwrap().iter().filter(|x| x["used"] == true).map(|x| x["id"].as_u64().unwrap()).collect()
}

fn asked(v: &Value) -> Vec<&str> {
    v["questions"].as_array().unwrap().iter().map(|q| q["id"].as_str().unwrap()).collect()
}

fn levels(r: &Rig) -> Vec<(f64, f64)> {
    doc(r).scene3d.levels.iter().map(|l| (l.elevation / 1000.0, l.height / 1000.0)).collect()
}

/// Tops of the walls whose name starts with "Wall", metres, each once.
fn tops(r: &Rig) -> Vec<i64> {
    let top = |m: &Model3d| match &m.shape {
        Shape3d::Wall { height, .. } if m.name.starts_with("Wall") => Some((m.origin().z + height).round() as i64),
        _ => None,
    };
    let mut l: Vec<i64> = r.models().iter().filter_map(|(_, m)| top(m)).collect();
    l.sort_unstable();
    l.dedup();
    l
}

/// The model is what the plan and the storeys say, and saying it again leaves no trace.
#[track_caller]
fn quiet(r: &mut Rig) {
    let before = doc(r);
    let v = r.run("model3d.status", json!({}));
    assert_eq!((v["behind"].as_bool(), v["count"].as_u64()), (Some(false), Some(0)), "{v:#}");
    let v = r.run("model3d.update", json!({}));
    assert_eq!((&v["changes"], &v["questions"]), (&json!([]), &json!([])), "{v:#}");
    assert!(Arc::ptr_eq(&before, &doc(r)), "{v:#}");
}

#[test]
fn clear_plans_are_built_as_they_say_and_kept_in_the_drawing() {
    for (plans, want) in [
        (houses::two(), vec![(0.0, 3.0), (3.0, 3.0)]),
        (houses::typical(), vec![(0.0, 3.6), (3.6, 3.0)]),
        (houses::basement(), vec![(-2.8, 2.8), (0.0, 3.0), (3.0, 3.0)]),
        (houses::split(), vec![(0.0, 2.9), (2.9, 2.9)]),
    ] {
        let mut r = sheet(&plans);
        let was = doc(&r);
        let told = r.run(LIST, json!({}));
        assert!(Arc::ptr_eq(&was, &doc(&r)), "only looked at");
        assert_eq!((stand(&told), &told["saved"], asked(&told)), (want.clone(), &json!(false), vec![]), "{told:#}");
        let built = r.run(FROM, json!({ "roof": { "kind": "flat", "parapet": 0.4 } }));
        assert_eq!((stand(&built), &built["storeys"]), (want.clone(), &told["storeys"]));
        assert_eq!(kept(&r).used().count(), want.len());
        assert!(kept(&r).list.iter().all(|x| x.height.by == StatedBy::Plan && !x.height.why.is_empty()));
        quiet(&mut r);
        // The file has them, also those of a file that was read and written.
        let back = bidcad_io::read_dxf(bidcad_io::write_dxf(&doc(&r)).as_bytes()).unwrap();
        assert_eq!(back.scene3d, doc(&r).scene3d);
        r.0.state_mut().unwrap().doc = Arc::new(back);
        quiet(&mut r);
        // One step.
        let now = r.run(FROM, json!({}));
        assert_eq!(now["storeys"], built["storeys"]);
        r.0.undo().unwrap();
        r.0.redo().unwrap();
        quiet(&mut r);
    }
}

#[test]
fn nothing_is_built_while_a_question_is_open() {
    let mut r = sheet(&silent());
    let seen = r.run(FROM, json!({ "preview": true }));
    assert_eq!(asked(&seen), ["order", "height:1"], "{:#}", seen["questions"]);
    assert_eq!(seen["questions"], r.run(LIST, json!({}))["questions"]);
    assert!(seen["message"].as_str().unwrap().contains("2 questions about the storeys"), "{}", seen["message"]);
    let t = r.refused(FROM, json!({}));
    for part in ["[height:1]", "Proposed: 2.95 m", "Why it is asked", "answers", "accept: true", "nothing was built"] {
        assert!(t.contains(part), "{part}: {t}");
    }
    // Half an answer is none.
    let t = r.refused(FROM, json!({ "answers": { "height:1": 3.1 } }));
    assert!(t.contains("[order]") && !t.contains("[height:1]"), "{t}");
    let v = r.run(FROM, json!({ "answers": { "height:1": 3.1, "order": { "option": 0 } } }));
    assert_eq!(stand(&v)[1].0, 3.1);
    let x = &v["storeys"][0]["stated"];
    assert_eq!((&x["height"]["by"], &x["order"]["by"], &x["name"]["by"]), (&json!("decided"), &json!("decided"), &json!("plan")));
    quiet(&mut r);
    // Accepted: it is written down that nobody decided it.
    let mut r = sheet(&silent());
    let v = r.run(FROM, json!({ "accept": true }));
    assert_eq!((stand(&v)[0], asked(&v)), ((0.0, 2.95), vec![]));
    let l = kept(&r).list;
    assert_eq!((l[0].height.by, l[0].order.by, l[1].order.by), (StatedBy::Accepted, StatedBy::Accepted, StatedBy::Accepted));
    assert!(l[0].height.sure < 0.6 && l[0].height.why.contains("do not say it"), "{:?}", l[0].height);
    quiet(&mut r);
}

#[test]
fn every_option_of_a_question_is_a_command_and_an_answer() {
    let mut l = houses::typical();
    // Nothing says how many storeys it stands for, and the upper plan matches nothing below it.
    l[1].title = "TYPICAL FLOOR".into();
    l[1].texts.retain(|t| !t.1.starts_with('+'));
    let mut r = sheet(&l);
    let v = r.run(LIST, json!({}));
    assert!(asked(&v).contains(&"repeat:2"), "{:#}", v["questions"]);
    for q in v["questions"].as_array().unwrap() {
        let id = q["id"].as_str().unwrap();
        assert!(!q["why"].as_str().unwrap().is_empty() && q["sure"].as_f64().unwrap() < 0.6);
        assert_eq!(q["options"].as_array().unwrap().iter().filter(|o| o["proposed"] == true).count(), 1);
        for (k, o) in q["options"].as_array().unwrap().iter().enumerate() {
            let mut a = sheet(&l);
            let by_command = a.run(o["command"]["id"].as_str().unwrap(), o["command"]["params"].clone());
            assert!(!asked(&by_command).contains(&id), "{id} {k}");
            let mut b = sheet(&l);
            let by_answer = b.run("model3d.storeys.accept", json!({ "questions": [], "answers": { id: o["answer"] } }));
            assert_eq!(ids(&by_answer), ids(&by_command));
            assert_eq!(stand(&by_answer), stand(&by_command), "{id} {k}");
            let by_place = b.run(LIST, json!({}));
            assert_eq!(by_place["storeys"], by_answer["storeys"]);
        }
    }
}

#[test]
fn a_height_that_was_set_is_never_guessed_again() {
    for follow in [false, true] {
        let mut r = sheet(&houses::basement());
        r.run(FROM, json!({ "follow": follow, "cameras": false }));
        let steps = r.0.state().unwrap().undo.len();
        let v = r.run("model3d.storeys.set", json!({ "storey": "GROUND FLOOR", "height": "3.4 m" }));
        assert_eq!(stand(&v), [(-2.8, 2.8), (0.0, 3.4), (3.4, 3.0)], "{v:#}");
        assert_eq!(v["storeys"][1]["stated"]["height"]["by"], "decided");
        assert_eq!(v["message"].as_str().unwrap().contains("model3d.update"), !follow, "{}", v["message"]);
        if !follow {
            assert_eq!(r.run("model3d.status", json!({}))["behind"], true);
            r.run("model3d.update", json!({}));
        } else {
            assert_eq!(r.0.state().unwrap().undo.len(), steps + 1, "the model is part of the step");
        }
        assert_eq!(levels(&r), [(-2.8, 2.8), (0.0, 3.4), (3.4, 3.0)]);
        assert!(tops(&r).contains(&3150), "{:?}", tops(&r));
        quiet(&mut r);
        // The plan says something else now, and is not listened to where somebody decided.
        let level = doc(&r).model.iter().filter(|e| e.common.layer == "A-LEVEL").map(|e| e.handle.hex()).collect::<Vec<_>>();
        r.run("erase", json!({ "handles": level[6..] }));
        r.run("model3d.update", json!({}));
        assert_eq!(levels(&r)[1], (0.0, 3.4));
        let v = r.run(FROM, json!({ "wallHeight": 2.5 }));
        assert_eq!(stand(&v)[1], (0.0, 3.4), "also when the model is made again");
        // Given back to the plan.
        r.0.undo().unwrap();
        r.0.undo().unwrap();
        if !follow {
            r.0.undo().unwrap();
        }
        let v = r.run("model3d.storeys.set", json!({ "storey": 2, "reset": ["height"] }));
        assert_eq!(stand(&v)[1], (0.0, 3.0));
    }
}

#[test]
fn floors_that_were_set_go_along() {
    let mut r = sheet(&houses::basement());
    let v = r.run("model3d.storeys.set", json!({ "storey": 3, "floor": 3.3 }));
    assert_eq!(stand(&v), [(-2.8, 2.8), (0.0, 3.3), (3.3, 3.0)]);
    assert!(v["storeys"][1]["stated"]["height"]["why"].as_str().unwrap().contains("are set"), "{v:#}");
    let v = r.run("model3d.storeys.set", json!({ "storey": 2, "height": 3.0 }));
    assert_eq!(stand(&v), [(-2.8, 2.8), (0.0, 3.0), (3.0, 3.0)]);
    assert!(v["notes"][0].as_str().unwrap().contains("LEVEL 2"), "{v:#}");
    let v = r.run("model3d.storeys.set", json!({ "storey": 1, "height": 3.2, "units": "m" }));
    assert_eq!(stand(&v), [(-3.2, 3.2), (0.0, 3.0), (3.0, 3.0)]);
    let v = r.run("model3d.storeys.set", json!({ "storey": 1, "floor": -260, "units": "cm" }));
    assert_eq!((stand(&v)[0], &v["units"]), ((-260.0, 260.0), &json!("cm")));
    let v = r.run("model3d.storeys.set", json!({ "storey": 2, "floor": "0.15 m" }));
    assert_eq!(stand(&v), [(-2.6, 2.75), (0.15, 2.85), (3.0, 3.0)]);
    let t = r.refused("model3d.storeys.set", json!({ "storey": 2, "floor": 2.9 }));
    assert!(t.contains("LEVEL 2") && t.contains("from 1 to 30 m"), "{t}");
}

#[test]
fn storeys_are_put_in_order_added_and_removed() {
    let mut r = sheet(&houses::basement());
    let v = r.run("model3d.storeys.reorder", json!({ "storey": "LEVEL 2", "below": "GROUND FLOOR" }));
    assert_eq!(ids(&v), [1, 3, 2]);
    assert_eq!(v["storeys"].as_array().unwrap().iter().map(|x| x["order"].as_i64().unwrap()).collect::<Vec<_>>(), [-2, -1, 0]);
    let v = r.run("model3d.storeys.reorder", json!({ "storeys": [1, "GROUND FLOOR", 3] }));
    assert_eq!((ids(&v), v["storeys"][0]["order"].as_i64()), (vec![1, 2, 3], Some(-1)));
    let v = r.run("model3d.storeys.reorder", json!({ "ground": 1 }));
    assert_eq!((v["storeys"][0]["order"].as_i64(), stand(&v)[0].0), (Some(0), 0.0));
    // Its plan stays on the sheet, so it stays in the list.
    let v = r.run("model3d.storeys.remove", json!({ "storey": 1 }));
    assert_eq!((ids(&v), v["storeys"].as_array().unwrap().len()), (vec![2, 3], 3));
    assert!(v["notes"][0].as_str().unwrap().contains("not used"), "{v:#}");
    r.run(FROM, json!({}));
    assert_eq!(levels(&r).len(), 2);
    quiet(&mut r);
    // One without a plan, for a floor that is drawn later.
    let v = r.run("model3d.storeys.add", json!({ "name": "Attic", "height": 2.5 }));
    assert_eq!((ids(&v), stand(&v)[2].1), (vec![2, 3, 4], 2.5));
    assert!(v["notes"][0].as_str().unwrap().contains("no plan"), "{v:#}");
    let v = r.run("model3d.storeys.remove", json!({ "storey": "attic" }));
    assert_eq!(v["storeys"].as_array().unwrap().len(), 3);
    // The number of the one that is gone is not given again.
    let v = r.run("model3d.storeys.add", json!({ "name": "Mezzanine", "above": 2 }));
    assert_eq!(ids(&v), [2, 5, 3]);
    let t = r.refused("model3d.storeys.add", json!({ "area": [[19500, -500], [30500, 8500]] }));
    assert!(t.contains("GROUND FLOOR"), "{t}");
    r.refused("model3d.storeys.add", json!({ "name": "LEVEL 2" }));
}

#[test]
fn one_plan_stands_for_as_many_storeys_as_it_is_told() {
    let mut r = sheet(&houses::two());
    let v = r.run("model3d.storeys.repeat", json!({ "storey": 2, "times": 3 }));
    assert_eq!(v["storeys"][1]["levels"], json!(["LEVEL 2 (1)", "LEVEL 2 (2)", "LEVEL 2 (3)"]), "{v:#}");
    let v = r.run(FROM, json!({}));
    assert_eq!(v["levels"].as_array().unwrap().len(), 4);
    assert_eq!(levels(&r), [(0.0, 3.0), (3.0, 3.0), (6.0, 3.0), (9.0, 3.0)]);
    quiet(&mut r);
    // One storey less follows, and what is over it comes down.
    r.run("model3d.storeys.repeat", json!({ "storey": 2, "times": 2 }));
    let v = r.run("model3d.update", json!({}));
    assert!(v["removed"].as_u64().unwrap() > 6 && v["added"] == 0, "{:#}", v["message"]);
    assert_eq!(levels(&r).len(), 3);
    quiet(&mut r);
}

#[test]
fn a_storey_is_aligned_by_points_and_by_its_walls() {
    let mut r = sheet(&houses::basement());
    r.run(FROM, json!({}));
    let shift = |v: &Value, k: usize| {
        let a = &v["storeys"][k]["align"];
        let p = |k: &str| Vec2::new(a[k][0].as_f64().unwrap(), a[k][1].as_f64().unwrap());
        p("there") - p("here")
    };
    let n = NEXT * 1000.0;
    let v0 = r.run(LIST, json!({}));
    assert_eq!(shift(&v0, 2), v(-n, 0.0));
    let v1 = r.run("model3d.storeys.align", json!({ "storey": 3, "here": [2.0 * n, 0], "there": [n + 500.0, 0] }));
    assert_eq!(shift(&v1, 2), v(-n + 500.0, 0.0));
    // The point may be in the plan of any storey.
    let v2 = r.run("model3d.storeys.align", json!({ "storey": 3, "here": [2.0 * n, 0], "there": [700, 100] }));
    assert_eq!(shift(&v2, 2), v(-n + 700.0, 100.0));
    r.run("model3d.update", json!({}));
    let upper: Vec<f64> = r
        .models()
        .iter()
        .filter(|(_, m)| m.name == "Roof slab")
        .map(|(_, m)| {
            m.origin().x
                + if let Shape3d::Slab { profile, .. } = &m.shape { profile.outer.iter().map(|p| p.p.x).fold(f64::MAX, f64::min) } else { 0.0 }
        })
        .collect();
    assert_eq!(upper.len(), 1);
    assert!((upper[0] - 700.0).abs() < 260.0, "{upper:?}");
    quiet(&mut r);
    let v3 = r.run("model3d.storeys.align", json!({ "storey": 3, "match": true }));
    assert_eq!(shift(&v3, 2), v(-n, 0.0));
    assert!(v3["storeys"][2]["stated"]["align"]["why"].as_str().unwrap().contains("matched"), "{v3:#}");
    let t = r.refused("model3d.storeys.align", json!({ "storey": 1, "match": true }));
    assert!(t.contains("lowest"), "{t}");
}

#[test]
fn a_split_level_can_be_decided_by_the_names_of_its_rooms() {
    let mut l = houses::split();
    for p in &mut l {
        p.texts.retain(|t| !t.1.starts_with(['+', '-']));
    }
    let mut r = sheet(&l);
    r.run("model3d.storeys.accept", json!({ "answers": { "height:1": 2.9 } }));
    let v = r.run("model3d.storeys.set", json!({ "storey": 1, "parts": [{ "floor": -1.4, "rooms": ["family room"] }] }));
    assert_eq!(v["storeys"][0]["parts"][0]["names"], json!(["FAMILY ROOM"]), "{v:#}");
    let v = r.run("model3d.storeys.set", json!({ "storey": 2, "parts": [{ "floor": 1.5, "rooms": ["BEDROOM"] }] }));
    assert_eq!(v["storeys"][1]["parts"][0]["floor"], 1.5);
    r.run(FROM, json!({}));
    quiet(&mut r);
    let floor = |r: &Rig, name: &str| {
        let (_, m) = r.models().into_iter().find(|(_, m)| m.name.starts_with(&format!("Floor {name}"))).unwrap_or_else(|| {
            panic!("no floor {name}: {:?}", r.models().iter().map(|(_, m)| m.name.clone()).filter(|n| n.contains("loor")).collect::<Vec<_>>())
        });
        m.origin().z / 1000.0
    };
    close(floor(&r, "LIVING ROOM") - floor(&r, "FAMILY ROOM"), 1.4);
    close(floor(&r, "GALLERY") - floor(&r, "BEDROOM"), 1.4);
    let t = r.refused("model3d.storeys.set", json!({ "storey": 1, "parts": [{ "floor": -1.4, "rooms": ["Famly room"] }] }));
    assert!(t.contains("Did you mean \"FAMILY ROOM\""), "{t}");
}

#[test]
fn the_plans_that_were_picked_stay_the_ones() {
    let mut l = houses::two();
    l.push(Def { title: "LEVEL 3".into(), ..houses::two().remove(1) });
    l[2].texts.iter_mut().filter(|t| t.1 == "+3.00").for_each(|t| t.1 = "+6.00".into());
    let mut r = sheet(&l);
    let v = r.run(FROM, json!({ "plans": [0, 1] }));
    assert_eq!((ids(&v), v["storeys"].as_array().unwrap().len()), (vec![1, 2], 3));
    assert!(kept(&r).chosen);
    quiet(&mut r);
    // The third one after all.
    let v = r.run("model3d.storeys.set", json!({ "storey": "LEVEL 3", "used": true }));
    assert_eq!(ids(&v), [1, 2, 3]);
    let v = r.run("model3d.update", json!({ "plans": [0] }));
    assert_eq!(levels(&r).len(), 1, "{:#}", v["message"]);
    let v = r.run("model3d.update", json!({ "plans": "all" }));
    assert_eq!(levels(&r).len(), 3, "{:#}", v["message"]);
    assert!(!kept(&r).chosen);
    quiet(&mut r);
}

#[test]
fn how_the_plans_are_read_is_remembered_from_the_proposal_to_the_model() {
    let mut r = sheet(&silent());
    let v = r.run("model3d.storeys.propose", json!({ "wallHeight": 2.6, "accept": true }));
    assert_eq!((stand(&v), &v["saved"]), (vec![(0.0, 2.85), (2.85, 2.85)], &json!(true)));
    let v = r.run(FROM, json!({ "cameras": false }));
    assert_eq!(stand(&v)[0], (0.0, 2.85));
    assert!(kept(&r).options.is_none());
    quiet(&mut r);
    // All again from nothing.
    r.run("model3d.storeys.set", json!({ "storey": 1, "name": "Shop" }));
    let v = r.run("model3d.storeys.propose", json!({ "fresh": true }));
    assert_eq!((asked(&v), &v["storeys"][0]["name"]), (vec!["order", "height:1"], &json!("Ground floor")));
}

#[test]
fn the_storeys_go_with_their_plans() {
    let mut r = sheet(&houses::two());
    r.run(FROM, json!({ "follow": true, "cameras": false }));
    r.run("model3d.storeys.set", json!({ "storey": 2, "name": "Upstairs", "height": 2.8 }));
    let before = r.models();
    // The upper plan goes somewhere else on the sheet, with everything of it.
    let far: Vec<String> = doc(&r)
        .model
        .iter()
        .filter(|e| !matches!(e.kind, bidcad_doc::EntityKind::Model3d(_)) && bidcad_doc::entity_bounds(&doc(&r), e, 0).min.x > 15_000.0)
        .map(|e| e.handle.hex())
        .collect();
    r.run("move", json!({ "handles": far, "delta": [-20000, 30000] }));
    let v = r.run(LIST, json!({}));
    assert_eq!((v["storeys"][1]["name"].as_str(), stand(&v)), (Some("Upstairs"), vec![(0.0, 3.0), (3.0, 2.8)]));
    assert_eq!(v["storeys"][1]["align"]["there"], json!([0.0, 0.0]));
    let after = r.models();
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((a.0, &a.1.name), (b.0, &b.1.name));
        assert!((a.1.origin() - b.1.origin()).len() < 1e-3, "{}", a.1.name);
    }
    quiet(&mut r);
}

#[test]
fn a_model_made_before_the_drawing_had_storeys_takes_them_as_they_are() {
    let mut r = sheet(&silent());
    r.run(FROM, json!({ "accept": true }));
    let mut d = (*doc(&r)).clone();
    d.scene3d.storeys = None;
    r.0.state_mut().unwrap().doc = Arc::new(d);
    let v = r.run("model3d.status", json!({}));
    assert_eq!((&v["behind"], &v["problem"]), (&json!(false), &Value::Null), "{v:#}");
    let v = r.run("model3d.update", json!({}));
    assert_eq!(v["changes"], json!([]));
    assert_eq!(kept(&r).list[0].height.by, StatedBy::Accepted);
    quiet(&mut r);
}

#[test]
fn a_new_plan_that_is_not_clear_stops_the_update_until_it_is_answered() {
    let mut r = sheet(&houses::two());
    r.run(FROM, json!({ "follow": true, "cameras": false }));
    let was = r.models().len();
    let mut d = (*doc(&r)).clone();
    let mut p = Paper::new();
    std::mem::swap(&mut p.d, &mut d);
    p.plan(v(2.0 * NEXT, 0.0), &silent()[1]);
    r.0.state_mut().unwrap().doc = Arc::new(p.d);
    // Any change of the plan brings it up.
    r.run("line", json!({ "points": [[60000, 60000], [61000, 60000]] }));
    assert_eq!(r.models().len(), was);
    assert!(r.0.log.iter().any(|l| format!("{l:?}").contains("[order]")), "{:?}", r.0.log);
    let v = r.run("model3d.status", json!({}));
    assert!(v["behind"] == true && v["problem"].as_str().unwrap().contains("[order]"), "{v:#}");
    let v = r.run("model3d.update", json!({ "preview": true }));
    assert!(asked(&v).contains(&"order") && v["upToDate"] == false, "{v:#}");
    // The answer is a change of the storeys: the model follows.
    r.run("model3d.storeys.accept", json!({}));
    assert_eq!(levels(&r).len(), 3);
    quiet(&mut r);
}

#[test]
fn a_model_beside_another_one_does_not_change_the_storeys() {
    let mut r = sheet(&houses::two());
    r.run(FROM, json!({ "window": [[-1000, -3000], [15000, 9000]] }));
    let (first, one) = (kept(&r), levels(&r));
    assert_eq!((first.used().count(), one.len()), (1, 1));
    r.run(FROM, json!({ "keep": true, "window": [[19000, -3000], [35000, 9000]] }));
    assert_eq!(kept(&r), first);
    quiet(&mut r);
}

#[test]
fn hostile_parameters_are_refused_in_words() {
    let mut r = sheet(&houses::two());
    r.run(FROM, json!({}));
    for (id, p) in [
        ("", json!({ "units": "miles" })),
        ("", json!({ "storey": 1 })),
        (".propose", json!({ "wallHeight": -3 })),
        (".propose", json!({ "answers": [] })),
        (".propose", json!({ "answers": { "height:9": 3 } })),
        (".set", json!({})),
        (".set", json!({ "storey": 1 })),
        (".set", json!({ "storey": 9, "height": 3 })),
        (".set", json!({ "storey": "LEVL 2", "height": 3 })),
        (".set", json!({ "storey": 1, "height": 0 })),
        (".set", json!({ "storey": 1, "height": 1e300 })),
        (".set", json!({ "storey": 1, "height": "high" })),
        (".set", json!({ "storey": 1, "floor": 1e18 })),
        (".set", json!({ "storey": 2, "floor": -5 })),
        (".set", json!({ "storey": 1, "name": "" })),
        (".set", json!({ "storey": 1, "name": "x".repeat(300) })),
        (".set", json!({ "storey": 1, "name": "level 2" })),
        (".set", json!({ "storey": 1, "used": "yes" })),
        (".set", json!({ "storey": 1, "repeat": 0 })),
        (".set", json!({ "storey": 1, "repeat": 1e9 })),
        (".set", json!({ "storey": 1, "area": [[0, 0], [0, 5]] })),
        (".set", json!({ "storey": 1, "area": [[0, 0], [1e300, 5]] })),
        (".set", json!({ "storey": 2, "align": { "here": [0, 0] } })),
        (".set", json!({ "storey": 1, "parts": [{ "floor": -40, "rooms": [[0, 0]] }] })),
        (".set", json!({ "storey": 1, "parts": [{ "floor": -1, "rooms": [] }] })),
        (".set", json!({ "storey": 1, "reset": ["colour"] })),
        (".set", json!({ "storey": 1, "order": 3 })),
        (".set", json!({ "storey": 1, "hight": 3 })),
        (".add", json!({ "above": 1, "below": 2 })),
        (".add", json!({ "above": 7 })),
        (".remove", json!({ "storey": null })),
        (".reorder", json!({ "storeys": [1] })),
        (".reorder", json!({ "storeys": [1, 1, 2] })),
        (".reorder", json!({ "storeys": "up" })),
        (".reorder", json!({ "storey": 1, "above": 1 })),
        (".reorder", json!({})),
        (".repeat", json!({ "storey": 1 })),
        (".repeat", json!({ "storey": 1, "times": 2.5 })),
        (".align", json!({ "storey": 2 })),
        (".align", json!({ "storey": 2, "match": true, "here": [0, 0] })),
        (".align", json!({ "storey": 2, "here": [0, 0], "there": ["a", null] })),
        (".accept", json!({ "questions": "all" })),
        (".accept", json!({ "questions": ["height:1"] })),
    ] {
        let t = r.refused(&format!("model3d.storeys{id}"), p.clone());
        assert!(t.len() > 25 && !t.contains("Some(") && !t.contains("null pointer"), "{p}: {t}");
    }
    // The only one cannot go.
    r.run("model3d.storeys.remove", json!({ "storey": 2 }));
    r.refused("model3d.storeys.remove", json!({ "storey": 1 }));
    // Without a plan there is nothing to list, and nothing breaks.
    let mut r = Rig::new();
    r.run("new", json!({ "units": "metric" }));
    assert_eq!(r.run(LIST, json!({}))["storeys"], json!([]));
    r.refused("model3d.storeys.propose", json!({}));
    r.refused("model3d.storeys.set", json!({ "storey": 1, "height": 3 }));
}

#[test]
fn the_storeys_are_changed_step_by_step() {
    let mut r = sheet(&houses::two());
    r.answer("model3d.storeys.set", &[text("2"), text("Upstairs"), text("3.2"), text("2.8")]);
    let l = kept(&r).list;
    assert_eq!((l[1].name.value.as_str(), l[1].floor.value, l[1].height.value, l[0].height.value), ("Upstairs", 3200.0, 2800.0, 3200.0));
    assert!(r.0.log.iter().any(|l| format!("{l:?}").contains("1 GROUND FLOOR: floor at 0.00 m, 3.00 m high")), "{:?}", r.0.log);
    r.answer("model3d.storeys.repeat", &[text("Upstairs"), text("2")]);
    assert_eq!(kept(&r).list[1].repeat.value, 2);
    r.answer("model3d.storeys.align", &[text("2"), text("Points"), at(20_000.0, 0.0), at(100.0, 0.0)]);
    assert_eq!(kept(&r).list[1].align.value.unwrap()[1], v(100.0, 0.0));
    r.answer("model3d.storeys.align", &[text("2"), text("Match")]);
    assert_eq!(kept(&r).list[1].align.value.unwrap().map(|p| p.x), [20_000.0, 0.0]);
    r.answer("model3d.storeys.reorder", &[text("1"), text("2")]);
    assert_eq!(kept(&r).used().map(|x| x.id).collect::<Vec<_>>(), [2, 1]);
    r.answer("model3d.storeys.remove", &[text("1")]);
    assert_eq!(kept(&r).used().count(), 1);
    r.answer("model3d.storeys.accept", &[text("Yes")]);
    assert!(kept(&r).used().all(|x| x.area.is_settled() && x.name.is_settled()));
    // A refusal is told and the question asked again.
    r.0.start("model3d.storeys.remove").unwrap();
    r.0.input(text("9")).ok();
    let log = format!("{:?}", r.0.log);
    assert!(log.contains("there is no storey"), "{log}");
    r.0.input(Input::Cancel).ok();
    // One that was not found: an area around it.
    let mut r = sheet(&silent()[..1]);
    r.answer("model3d.storeys.add", &[at(50_000.0, 0.0), at(60_000.0, 9_000.0), text("Later")]);
    assert_eq!(kept(&r).list[1].name.value, "Later");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]
    #[test]
    fn damaged_storeys_never_break_a_command(
        nums in proptest::collection::vec(prop_oneof![Just(f64::NAN), Just(1e300), Just(-1e12), -9000.0..9000.0f64], 12),
        ids in proptest::collection::vec(0u32..5, 3),
        by in proptest::collection::vec(0usize..3, 8),
        repeat in 0u32..400,
    ) {
        let mut r = sheet(&houses::two());
        r.run(FROM, json!({ "cameras": false }));
        let mut d = (*doc(&r)).clone();
        let mut s = (**d.scene3d.storeys.as_ref().unwrap()).clone();
        let who = [StatedBy::Plan, StatedBy::Accepted, StatedBy::Decided];
        s.list.push(s.list[0].clone());
        for (i, x) in s.list.iter_mut().enumerate() {
            x.id = ids[i];
            (x.floor.value, x.height.value) = (nums[i], nums[i + 3]);
            x.repeat.value = repeat;
            x.align.value = Some([Vec2::new(nums[6], nums[7]), Vec2::new(nums[8], nums[9])]);
            x.area.value = Some([Vec2::new(nums[9], nums[10]), Vec2::new(nums[10], nums[11])]);
            x.order.value = i32::MAX - i as i32;
            (x.floor.by, x.height.by, x.repeat.by, x.align.by) = (who[by[0]], who[by[1]], who[by[2]], who[by[3]]);
            (x.area.by, x.order.by, x.used.by, x.name.by) = (who[by[4]], who[by[5]], who[by[6]], who[by[7]]);
        }
        d.scene3d.storeys = Some(Arc::new(s));
        r.0.state_mut().unwrap().doc = Arc::new(d);
        // Refused in words or done; never an internal error.
        for (id, p) in [
            (LIST, json!({})),
            ("model3d.status", json!({})),
            ("model3d.storeys.set", json!({ "storey": 1, "height": 3 })),
            ("model3d.storeys.reorder", json!({ "storey": 1, "above": 2 })),
            ("model3d.storeys.accept", json!({ "everything": true })),
            ("model3d.update", json!({ "accept": true })),
            ("model3d.storeys.propose", json!({ "fresh": true })),
            (FROM, json!({})),
        ] {
            if let Err(e) = r.0.execute(id, &p) {
                prop_assert!(!matches!(e, bidcad_engine::EngineError::Internal(..)), "{}: {}", id, e);
            }
        }
        prop_assert_eq!(levels(&r), [(0.0, 3.0), (3.0, 3.0)]);
    }
}
