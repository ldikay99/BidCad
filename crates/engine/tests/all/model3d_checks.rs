//! What is wrong with a building: each check with a drawing that provokes it and one that must
//! not, the commands that correct it, and what was dismissed.

use std::sync::Arc;

use bidcad_doc::{EntityKind, Model3d, Shape3d};
use serde_json::{Value, json};

use crate::houses::{self, Def, NEXT, Paper, StairDef, WallDef, v};
use crate::model3d::{Rig, text};
use crate::model3d_storeys::{FROM, doc, sheet, with};

const CHECK: &str = "model3d.check";
const K: f64 = 1000.0;

fn kinds(v: &Value) -> Vec<&str> {
    v["findings"].as_array().unwrap().iter().map(|f| f["kind"].as_str().unwrap()).collect()
}

/// Every finding is complete.
fn whole(v: &Value) {
    assert!(v["note"].as_str().unwrap().contains("do not replace the structural calculation of an engineer"), "{v:#}");
    for f in v["findings"].as_array().unwrap() {
        assert!(f["message"].as_str().unwrap().len() > 25 && f["suggestion"].as_str().unwrap().len() > 15, "{f:#}");
        assert!(
            ["error", "warning"].contains(&f["severity"].as_str().unwrap()) && f["id"].as_str().unwrap().starts_with(f["kind"].as_str().unwrap())
        );
        assert!(f["at"].as_array().unwrap().iter().all(|n| n.as_f64().unwrap().abs() < 1e6), "{f:#}");
        // What the sentence says is in the parameters too, for an interface in another language.
        assert!(f["code"].as_str().unwrap().len() > 4 && f["params"].is_object(), "{f:#}");
        for (k, v) in f["params"].as_object().unwrap() {
            let texts = ["thing", "level", "storey", "room", "to", "title"];
            assert!(!v.is_string() || !texts.contains(&k.as_str()) || f["message"].as_str().unwrap().contains(v.as_str().unwrap()), "{k} {f:#}");
        }
        assert!(f["command"].is_null() || f["command"]["id"].is_string() && f["command"]["params"].is_object(), "{f:#}");
    }
}

/// A model without any finding.
#[track_caller]
fn clean(r: &mut Rig) {
    let v = r.run(CHECK, json!({}));
    whole(&v);
    assert!(v["findings"].as_array().unwrap().is_empty() && v["clean"] == true, "{:#}", v["findings"]);
}

/// The findings of a kind, which must be there.
#[track_caller]
fn found(r: &mut Rig, kind: &str) -> Vec<Value> {
    let v = r.run(CHECK, json!({}));
    whole(&v);
    let l: Vec<Value> = v["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == kind).cloned().collect();
    assert!(!l.is_empty(), "no {kind}: {:#}", v["findings"]);
    l
}

/// Run the corrections until there is nothing left to correct, as an AI does.
#[track_caller]
fn correct(r: &mut Rig) {
    for _ in 0..12 {
        let v = r.run(CHECK, json!({}));
        let next = v["findings"].as_array().unwrap().iter().find(|f| !f["command"].is_null()).cloned();
        let Some(f) = next else {
            assert_eq!(v["findings"], json!([]), "without a command");
            return;
        };
        r.run(f["command"]["id"].as_str().unwrap(), f["command"]["params"].clone());
    }
    panic!("it does not end: {:#}", r.run(CHECK, json!({}))["findings"]);
}

fn built(plans: &[Def]) -> Rig {
    let mut r = sheet(plans);
    r.run(FROM, json!({ "cameras": false }));
    r
}

/// Change the 3D objects behind the back of the commands.
fn models(r: &mut Rig, mut f: impl FnMut(&str, &mut Model3d)) {
    let mut d = (*doc(r)).clone();
    for h in d.model.handles() {
        d.model.modify(h, |e| {
            if let EntityKind::Model3d(m) = &mut e.kind {
                f(&h.hex(), m);
            }
        });
    }
    r.0.state_mut().unwrap().doc = Arc::new(d);
}

fn named(r: &Rig, name: &str) -> Vec<String> {
    r.models().iter().filter(|(_, m)| m.name == name).map(|(h, _)| h.hex()).collect()
}

#[test]
fn the_proof_houses_have_nothing_wrong() {
    for (plans, storeys) in [(houses::two(), 2), (houses::typical(), 3), (houses::basement(), 3), (houses::split(), 2)] {
        for roof in ["flat", "gable", "hip"] {
            let mut r = sheet(&plans);
            let v = r.run(FROM, json!({ "roof": roof }));
            whole(&v);
            assert_eq!((kinds(&v), &v["errors"], v["levels"].as_array().unwrap().len()), (vec![], &json!(0), storeys), "{roof} {:#}", v["findings"]);
            clean(&mut r);
        }
    }
    // One storey, with and without a floor and a roof.
    let one = Def { stairs: vec![], ..houses::two().remove(0) };
    for o in [json!({}), json!({ "floors": false, "roof": "none", "ceilings": false })] {
        let mut r = sheet(std::slice::from_ref(&one));
        assert_eq!(kinds(&r.run(FROM, o)), Vec::<&str>::new());
        clean(&mut r);
    }
}

/// From a file to a model: what an AI or a person with a drawing does. With `BIDCAD_PROOF_DIR` the
/// plans are left in that folder.
#[test]
fn the_proof_houses_are_files_as_well() {
    let keep = std::env::var_os("BIDCAD_PROOF_DIR").map(std::path::PathBuf::from);
    for (name, plans, storeys) in [
        ("two-storeys", houses::two(), 2),
        ("three-storeys-typical", houses::typical(), 3),
        ("basement", houses::basement(), 3),
        ("split-levels", houses::split(), 2),
    ] {
        let bytes = bidcad_io::write(&doc(&sheet(&plans)), "plan.dxf").unwrap();
        if let Some(dir) = &keep {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.dxf")), &bytes).unwrap();
        }
        let mut r = Rig::new();
        r.0.state_mut().unwrap().doc = Arc::new(bidcad_io::read(&bytes, "plan.dxf").unwrap());
        let v = r.run(FROM, json!({}));
        assert_eq!((kinds(&v), v["levels"].as_array().unwrap().len()), (vec![], storeys), "{name} {:#}", v["findings"]);
        // The model is in the file too, and is right when it is opened again.
        let again = bidcad_io::write(&doc(&r), "model.dxf").unwrap();
        r.0.state_mut().unwrap().doc = Arc::new(bidcad_io::read(&again, "model.dxf").unwrap());
        clean(&mut r);
    }
}

#[test]
fn walls_and_columns_with_nothing_under_them() {
    // Drawn by hand, in the air.
    let mut r = Rig::new();
    r.run("new", json!({ "units": "metric" }));
    r.run("wall", json!({ "points": [[0, 0], [5000, 0]], "elevation": 3000, "height": 2700, "thickness": 200 }));
    let f = found(&mut r, "unsupported");
    assert_eq!((&f[0]["severity"], f[0]["handles"].as_array().unwrap().len()), (&json!("error"), 1));
    assert!(f[0]["message"].as_str().unwrap().contains("nothing under it"), "{f:#?}");
    // A wall below carries it.
    r.run("wall", json!({ "points": [[0, 0], [5000, 0]], "elevation": 0, "height": 2800, "thickness": 200 }));
    clean(&mut r);

    // A storey that was put somewhere else.
    let mut r = built(&houses::two());
    r.run("model3d.storeys.align", json!({ "storey": 2, "here": [NEXT * K, 0], "there": [6000, 0] }));
    r.run("model3d.update", json!({}));
    let f = found(&mut r, "unsupported");
    assert!(f[0]["message"].as_str().unwrap().contains("1.20 m out"), "{f:#?}");

    // A column on a floor, and one that goes down.
    let mut l = houses::two();
    l[1].columns.push((v(3.0, 4.5), 0.3));
    let f = found(&mut built(&l), "unsupported");
    assert!(f[0]["message"].as_str().unwrap().contains("column") && f[0]["severity"] == "warning", "{f:#?}");
    l[0].columns.push((v(3.0, 4.5), 0.3));
    clean(&mut built(&l));
}

#[test]
fn storeys_that_do_not_line_up() {
    let mut r = built(&houses::two());
    r.run("model3d.storeys.align", json!({ "storey": 2, "here": [NEXT * K, 0], "there": [600, 0] }));
    r.run("model3d.update", json!({}));
    let f = found(&mut r, "misaligned");
    assert_eq!((&f[0]["storey"], &f[0]["command"]["id"]), (&json!(2), &json!("model3d.storeys.align")));
    assert!(f[0]["message"].as_str().unwrap().contains("0.60 m to the left"), "{f:#?}");
    correct(&mut r);
    clean(&mut r);
}

/// A stair that is as high as the storey it stands in was.
#[test]
fn stairs_that_end_short_or_nowhere() {
    let mut r = built(&houses::two());
    let stair = named(&r, "Stair");
    r.run("model3d.set", json!({ "handles": stair, "patch": { "shape": { "height": 2500 } } }));
    let f = found(&mut r, "stair-short");
    assert!(f[0]["message"].as_str().unwrap().contains("ends 0.50 m below the floor of \"LEVEL 2\""), "{f:#?}");
    assert_eq!((f[0]["handles"][0].as_str(), &f[0]["command"]["params"]["patch"]["shape"]["height"]), (Some(stair[0].as_str()), &json!(3000.0)));
    correct(&mut r);
    clean(&mut r);
    // It leads to nothing: the storey over it is not there.
    let f = found(&mut built(&houses::two()[..1]), "stair-nowhere");
    assert!(f[0]["message"].as_str().unwrap().contains("leads to no storey"), "{f:#?}");
}

#[test]
fn stairs_need_an_opening_and_room_over_the_head() {
    let mut r = built(&houses::two());
    let slabs: Vec<(String, Value)> = r
        .models()
        .iter()
        .filter_map(|(h, m)| match &m.shape {
            Shape3d::Slab { profile, .. } if !profile.holes.is_empty() => Some((h.hex(), serde_json::to_value(&profile.holes).unwrap())),
            _ => None,
        })
        .collect();
    assert!(slabs.len() >= 2, "floor and ceiling: {slabs:?}");
    for (h, _) in &slabs {
        r.run("model3d.set", json!({ "handles": [h], "patch": { "shape": { "profile": { "holes": null } } } }));
    }
    let f = found(&mut r, "stair-opening");
    assert!(f[0]["message"].as_str().unwrap().contains("has no opening") && f[0]["severity"] == "error", "{f:#?}");
    // The commands cut one into each of them.
    correct(&mut r);
    clean(&mut r);
    // One that is too short.
    let all: Vec<String> = slabs.iter().map(|x| x.0.clone()).collect();
    let short = json!([[[3200, 6650], [5050, 6650], [5050, 7750], [3200, 7750]]]);
    let short: Vec<Value> = short[0].as_array().unwrap().iter().map(|p| json!({ "p": { "x": p[0], "y": p[1] }, "bulge": 0.0 })).collect();
    for h in &all {
        let o = r.model(h).origin();
        let hole: Vec<Value> = short
            .iter()
            .map(|p| json!({ "p": { "x": p["p"]["x"].as_f64().unwrap() - o.x, "y": p["p"]["y"].as_f64().unwrap() - o.y }, "bulge": 0.0 }))
            .collect();
        let _ = r.0.execute("model3d.set", &json!({ "handles": [h], "patch": { "shape": { "profile": { "holes": [hole] } } } }));
    }
    let f = found(&mut r, "stair-headroom");
    assert!(f[0]["message"].as_str().unwrap().contains("2.00 m are needed"), "{f:#?}");
}

#[test]
fn floors_and_roofs_with_gaps_and_in_each_other() {
    let mut r = built(&houses::two());
    let level = |r: &Rig, name: &str| -> Vec<String> {
        let up = |m: &Model3d| m.origin().z > 2500.0;
        r.models().iter().filter(|(_, m)| m.name.starts_with(name) && up(m)).map(|(h, _)| h.hex()).collect()
    };
    let floors = level(&r, "Floor");
    r.run("erase", json!({ "handles": floors }));
    let f = found(&mut r, "slab-missing");
    assert!(f[0]["message"].as_str().unwrap().contains("\"LEVEL 2\" has no floor on about") && f[0]["command"].is_null(), "{f:#?}");
    r.0.undo().unwrap();
    clean(&mut r);
    let roof = named(&r, "Roof slab");
    r.run("erase", json!({ "handles": roof }));
    let f = found(&mut r, "roof-missing");
    assert!(f[0]["message"].as_str().unwrap().contains("neither a storey nor a roof"), "{f:#?}");
    r.0.undo().unwrap();
    r.run("copy", json!({ "handles": roof, "delta": [1000, 1000] }));
    let f = found(&mut r, "slab-overlap");
    assert_eq!(f[0]["handles"].as_array().unwrap().len(), 2, "{f:#?}");
    // One over the other is no matter.
    r.0.undo().unwrap();
    r.run("copy", json!({ "handles": roof, "delta": [0, 0] }));
    let last = r.models().last().unwrap().0.hex();
    r.run("model3d.set", json!({ "handles": [last], "patch": { "elevation": 9000 } }));
    clean(&mut r);
}

#[test]
fn heights_that_contradict_the_levels_on_the_plan() {
    let mut r = built(&houses::two());
    r.run("model3d.storeys.set", json!({ "storey": 2, "floor": 3.3 }));
    r.run("model3d.update", json!({}));
    let f = found(&mut r, "level-mark");
    assert!(f[0]["message"].as_str().unwrap().contains("is at 3.30 m, and its plan says 3.00 m"), "{f:#?}");
    assert_eq!(f[0]["command"], json!({ "id": "model3d.storeys.set", "params": { "storey": 2, "floor": 3.0 } }));
    correct(&mut r);
    clean(&mut r);
    // One plan for several storeys has the level of each.
    let mut r = built(&houses::typical());
    r.run("model3d.storeys.set", json!({ "storey": 2, "height": 3.2 }));
    r.run("model3d.update", json!({}));
    let f = found(&mut r, "level-mark");
    assert!(f[0]["message"].as_str().unwrap().contains("6.80 m") && f[0]["command"]["params"]["height"] == 3.0, "{f:#?}");
    correct(&mut r);
    // A room with a floor of its own.
    let mut r = built(&houses::split());
    r.run("model3d.storeys.set", json!({ "storey": 1, "parts": [] }));
    r.run("model3d.update", json!({ "accept": true }));
    let f = found(&mut r, "level-mark");
    assert!(f[0]["message"].as_str().unwrap().contains("FAMILY ROOM"), "{f:#?}");
    correct(&mut r);
}

#[test]
fn the_model_is_older_than_its_storeys() {
    let mut r = built(&houses::basement());
    r.run("model3d.storeys.set", json!({ "storey": 3, "height": 2.6 }));
    let f = found(&mut r, "outdated");
    assert_eq!(f[0]["command"], json!({ "id": "model3d.update", "params": {} }));
    correct(&mut r);
    clean(&mut r);
}

#[test]
fn openings_higher_than_their_wall() {
    let mut r = built(&houses::two());
    let (wall, high) = r
        .models()
        .iter()
        .find_map(|(h, m)| match &m.shape {
            Shape3d::Wall { height, openings, .. } if openings.iter().any(|o| o.sill == 0.0) => Some((h.hex(), *height)),
            _ => None,
        })
        .unwrap();
    // Whatever changes the wall, the door in it stays as it is.
    models(&mut r, |h, m| {
        if let Shape3d::Wall { height, .. } = &mut m.shape
            && h == wall
        {
            *height = 1950.0;
        }
    });
    let f = found(&mut r, "opening-height");
    assert!(f[0]["message"].as_str().unwrap().contains("in a wall that is only 1.95 m high"), "{f:#?} {high}");
    assert_eq!(f[0]["command"]["id"], "model3d.set");
    let (id, p) = (f[0]["command"]["id"].as_str().unwrap().to_string(), f[0]["command"]["params"].clone());
    for f in f.iter() {
        r.run(f["command"]["id"].as_str().unwrap(), f["command"]["params"].clone());
    }
    let v = r.run(CHECK, json!({}));
    assert!(!kinds(&v).contains(&"opening-height"), "{id} {p} {v:#}");
}

#[test]
fn two_plans_in_one_storey_and_a_storey_without_one() {
    // An area with a second plan in it, which was drawn later.
    let mut r = built(&houses::two()[..1]);
    r.run("model3d.storeys.set", json!({ "storey": 1, "area": [[-1000, -3000], [NEXT * K + 11000.0, 9000]] }));
    let mut p = Paper::new();
    p.d = (*doc(&r)).clone();
    p.plan(v(NEXT, 0.0), &houses::two()[1]);
    r.0.state_mut().unwrap().doc = Arc::new(p.d);
    let f = found(&mut r, "two-plans");
    assert!(f[0]["message"].as_str().unwrap().contains("two plans in the area of \"GROUND FLOOR\""), "{f:#?}");
    correct(&mut r);
    assert_eq!(doc(&r).scene3d.levels.len(), 2);
    clean(&mut r);
    // Drawn so near that they are one plan with two titles.
    let mut p = Paper::new();
    p.plan(v(0.0, 0.0), &houses::two()[0]);
    p.plan(v(10.8, 0.0), &houses::two()[1]);
    let mut r = with(p.d);
    r.run(FROM, json!({ "accept": true }));
    let f = found(&mut r, "two-plans");
    assert!(f[0]["message"].as_str().unwrap().contains("second title"), "{f:#?}");
    // Air.
    let mut r = built(&houses::two());
    r.run("model3d.storeys.add", json!({ "name": "Attic", "height": 2.5 }));
    r.run("model3d.update", json!({}));
    let f = found(&mut r, "no-plan");
    assert!(f[0]["message"].as_str().unwrap().contains("no plan for \"Attic\""), "{f:#?}");
    correct(&mut r);
}

/// A room of 1.5 x 1.5 m in the upper right corner.
fn with_shaft(d: &mut Def, name: &str) {
    let wall = |a, b| WallDef { a, b, t: 0.1, opens: vec![] };
    d.walls.push(wall(v(8.3, 6.3), v(9.8, 6.3)));
    d.walls.push(wall(v(8.35, 6.35), v(8.35, 7.8)));
    d.texts.push((v(8.6, 7.0), name.into()));
    // (The window of that wall would be in it.)
    d.walls[1].opens.clear();
}

#[test]
fn shafts_and_pipes_that_end() {
    let mut l = houses::two();
    with_shaft(&mut l[0], "DUCT SHAFT");
    let f = found(&mut built(&l), "shaft");
    assert!(f[0]["message"].as_str().unwrap().contains("does not go on in \"LEVEL 2\"") && f[0]["severity"] == "warning", "{f:#?}");
    with_shaft(&mut l[1], "DUCT SHAFT");
    clean(&mut built(&l));

    let mut l = houses::two();
    l[1].circles.push(("P-SANR-PIPE".into(), v(8.5, 1.0), 0.055));
    let f = found(&mut built(&l), "riser");
    assert!(f[0]["message"].as_str().unwrap().contains("no pipe under it in \"GROUND FLOOR\""), "{f:#?}");
    l[0].circles.push(("P-SANR-PIPE".into(), v(8.5, 1.0), 0.055));
    // One that starts on the ground needs nothing over it.
    l[0].circles.push(("P-SANR-PIPE".into(), v(7.0, 1.0), 0.055));
    clean(&mut built(&l));
}

#[test]
fn a_finding_that_was_dismissed_is_back_when_its_cause_changes() {
    let mut l = houses::two();
    l[1].columns.push((v(3.0, 4.5), 0.3));
    let mut r = built(&l);
    let f = found(&mut r, "unsupported").remove(0);
    let id = f["id"].as_str().unwrap().to_string();
    let t = r.refused("model3d.check.dismiss", json!({ "finding": id }));
    assert!(t.contains("reason"), "{t}");
    r.run("model3d.check.dismiss", json!({ "finding": id, "reason": "The beam under it is calculated." }));
    let v = r.run(CHECK, json!({}));
    assert_eq!((&v["findings"], &v["clean"], &v["dismissed"][0]["id"]), (&json!([]), &json!(true), &json!(id)));
    assert_eq!(v["dismissed"][0]["reason"], "The beam under it is calculated.");
    // It stays so in the file and when the model is made again.
    let back = bidcad_io::read_dxf(bidcad_io::write_dxf(&doc(&r)).as_bytes()).unwrap();
    r.0.state_mut().unwrap().doc = Arc::new(back);
    let v = r.run(FROM, json!({}));
    assert_eq!((kinds(&v), &v["dismissed"]), (vec![], &json!(1)), "{:#}", v["findings"]);
    // The column is as it was, on another storey height: another thing to calculate.
    r.run("model3d.storeys.set", json!({ "storey": 1, "height": 3.4 }));
    let v = r.run("model3d.update", json!({}));
    assert!(kinds(&v).contains(&"unsupported"), "{:#}", v["findings"]);
    r.0.undo().unwrap();
    r.0.undo().unwrap();
    // And when it is asked for.
    r.answer("model3d.check.restore", &[text(&id)]);
    found(&mut r, "unsupported");
    r.answer("model3d.check.dismiss", &[text(&id), text("Seen by the engineer")]);
    clean(&mut r);
    r.0.undo().unwrap();
    found(&mut r, "unsupported");
}

#[test]
fn hostile_parameters_and_drawings() {
    let mut r = built(&houses::two());
    for (id, p) in [
        ("model3d.check", json!({ "all": true })),
        ("model3d.check.dismiss", json!({})),
        ("model3d.check.dismiss", json!({ "finding": "unsupported:1", "reason": "because" })),
        ("model3d.check.dismiss", json!({ "finding": 7, "reason": "because" })),
        ("model3d.check.dismiss", json!({ "finding": "x", "reason": "x".repeat(5000) })),
        ("model3d.check.restore", json!({ "finding": "unsupported:1" })),
        ("model3d.check.restore", json!({ "finding": "all" })),
        ("model3d.check.restore", json!({ "id": "all" })),
    ] {
        assert!(r.refused(id, p.clone()).len() > 20, "{p}");
    }
    // An empty drawing.
    let mut r = Rig::new();
    r.run("new", json!({ "units": "metric" }));
    clean(&mut r);
    // A model that is broken in every number.
    let mut r = built(&houses::typical());
    for bad in [f64::NAN, f64::INFINITY, -1e300, 0.0, 1e12] {
        models(&mut r, |_, m| match &mut m.shape {
            Shape3d::Stair { height, run, width, .. } => (*height, *run, *width) = (bad, bad, bad),
            Shape3d::Wall { height, thickness, openings, .. } => {
                (*height, *thickness) = (bad, bad);
                openings.iter_mut().for_each(|o| (o.offset, o.height) = (bad, bad));
            }
            Shape3d::Slab { thickness, profile } => {
                *thickness = bad;
                profile.outer.iter_mut().take(1).for_each(|p| p.p.x = bad);
            }
            _ => {}
        });
        if let Err(e) = r.0.execute(CHECK, &json!({})) {
            assert!(!matches!(e, bidcad_engine::EngineError::Internal(..)), "{bad}: {e}");
        }
        r = built(&houses::typical());
    }
}

/// A turned stair on the ground floor of a house whose storey over it has the opening too.
#[test]
fn a_stair_with_a_landing_is_one_stair() {
    let mut l = houses::two();
    for p in &mut l {
        let up = p.title.contains("GROUND");
        let lane = |y: f64, sign: &str| StairDef { foot: v(1.0, y), to: v(1.0 + 0.27 * 8.0, y), width: 1.0, lines: 9, sign: sign.into() };
        p.stairs = vec![lane(7.2, if up { "UP" } else { "" }), lane(6.1, if up { "" } else { "DN" })];
    }
    let mut r = built(&l);
    assert_eq!(r.models().iter().filter(|(_, m)| matches!(m.shape, Shape3d::Stair { .. })).count(), 2);
    clean(&mut r);
}

/// One room of 5 x 4 m around the origin, with these doors and windows in its south wall.
fn one_room(openings: Value) -> (Rig, String) {
    let mut r = Rig::new();
    let south = r.make("wall", json!({ "points": [[0, 0], [5000, 0]], "thickness": 150, "height": 2700, "side": "center" }));
    r.make("wall", json!({ "points": [[5000, 0], [5000, 4000], [0, 4000], [0, 0]], "thickness": 150, "height": 2700, "side": "center" }));
    for mut o in openings.as_array().unwrap().iter().cloned() {
        o["wall"] = json!(south);
        let id = if o["kind"].as_str().is_some_and(|k| k.contains("indow")) { "window" } else { "door" };
        r.run(id, o);
    }
    (r, south)
}

fn of_kind(r: &mut Rig, kind: &str) -> Vec<Value> {
    let v = r.run(CHECK, json!({}));
    whole(&v);
    v["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == kind).cloned().collect()
}

/// Do what a finding says, and look that it is gone.
fn corrected(r: &mut Rig, kind: &str) -> Value {
    let f = of_kind(r, kind)[0].clone();
    assert!(f["command"].is_object(), "{f:#}");
    r.run(f["command"]["id"].as_str().unwrap(), f["command"]["params"].clone());
    assert_eq!(of_kind(r, kind), Vec::<Value>::new());
    f
}

#[test]
fn a_door_that_hits_a_wardrobe_opens_the_other_way() {
    let door = |more: Value| {
        let mut d = json!({ "offset": 1000, "width": 900, "height": 2100 });
        d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!([d])
    };
    let (mut r, _) = one_room(door(json!({})));
    assert!(of_kind(&mut r, "door-blocked").is_empty(), "there is nothing in its way");
    // The leaf is 82 cm wide and stands at the face of the wall: it just clears a closet at 90 cm.
    let far = r.make("component", json!({ "id": "wardrobe", "at": [1450, 900], "width": 1200 }));
    assert!(of_kind(&mut r, "door-blocked").is_empty());
    r.run("erase", json!({ "handles": [far] }));
    r.make("component", json!({ "id": "wardrobe", "at": [1450, 600], "width": 1200 }));
    let f = of_kind(&mut r, "door-blocked")[0].clone();
    assert_eq!((f["severity"].as_str(), f["handles"].as_array().map(Vec::len)), (Some("error"), Some(2)), "{f:#}");
    let share = f["params"]["share"].as_f64().unwrap();
    assert!((5.0..60.0).contains(&share), "{share}");
    assert_eq!(f["params"]["way"], "other-side", "{f:#}");
    corrected(&mut r, "door-blocked");
    // A door that slides needs no room.
    let (mut r, _) = one_room(door(json!({ "kind": "slidingDoor" })));
    r.make("component", json!({ "id": "wardrobe", "at": [1450, 600], "width": 1200 }));
    assert!(of_kind(&mut r, "door-blocked").is_empty());
    // One that slides along the wall needs the wall beside it.
    let (mut r, wall) = one_room(door(json!({ "kind": "wallSlidingDoor", "hinge": "end" })));
    assert!(of_kind(&mut r, "door-blocked").is_empty());
    let closet = r.make("component", json!({ "id": "wardrobe", "at": [2600, 90], "width": 1200 }));
    let f = of_kind(&mut r, "door-blocked");
    assert_eq!((f.len(), &f[0]["handles"]), (1, &json!([wall, closet])), "{f:#?}");
    // Chairs and people make way.
    let (mut r, _) = one_room(door(json!({})));
    for id in ["chair.dining", "person", "rug"] {
        r.make("component", json!({ "id": id, "at": [1450, 500] }));
    }
    assert!(of_kind(&mut r, "door-blocked").is_empty());
}

#[test]
fn a_door_beside_the_next_wall_is_hung_on_the_other_side() {
    // Its hinge is at the far end, so that it swings against the wall on its left.
    let (mut r, _) = one_room(json!([{ "offset": 80, "width": 900, "height": 2100 }]));
    assert!(of_kind(&mut r, "door-blocked").is_empty(), "a leaf along the wall beside it");
    // A cupboard whose doors open into a wall has nothing one could turn: it is told what to do.
    r.make("component", json!({ "id": "wardrobe", "at": [2500, 3000], "width": 1200, "rotation": 0 }));
    let f = of_kind(&mut r, "door-blocked");
    assert!(f.iter().all(|f| f["command"].is_null() && f["severity"] == "warning"), "{f:#?}");
    assert_eq!(f.len(), 1, "once for the cupboard, not for each of its doors: {f:#?}");
}

#[test]
fn two_doors_that_meet_and_one_before_another() {
    let (mut r, _) = one_room(json!([
        { "offset": 1000, "width": 900, "height": 2100, "hinge": "end" },
        { "offset": 1950, "width": 900, "height": 2100 },
    ]));
    let n = of_kind(&mut r, "doors-meet").len();
    let mut s = Rig::new();
    let a = s.make("wall", json!({ "points": [[0, 0], [5000, 0]], "thickness": 150, "height": 2700, "side": "center" }));
    let b = s.make("wall", json!({ "points": [[0, 0], [0, 4000]], "thickness": 150, "height": 2700, "side": "center" }));
    s.run("door", json!({ "wall": a, "offset": 300, "width": 900, "height": 2100 }));
    s.run("door", json!({ "wall": b, "offset": 300, "width": 900, "height": 2100, "swing": "right" }));
    let m = of_kind(&mut s, "doors-meet").len() + of_kind(&mut s, "door-way").len();
    assert!(n + m > 0, "doors in a corner are in each other's way");
    for r in [&mut r, &mut s] {
        for _ in 0..4 {
            let v = r.run(CHECK, json!({}));
            let next = v["findings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| ["doors-meet", "door-way"].contains(&f["kind"].as_str().unwrap()) && f["command"].is_object())
                .cloned();
            let Some(f) = next else { break };
            r.run(f["command"]["id"].as_str().unwrap(), f["command"]["params"].clone());
        }
        assert!(of_kind(r, "doors-meet").is_empty() && of_kind(r, "door-way").is_empty());
    }
}

#[test]
fn a_door_over_the_steps_of_a_stair_opens_to_the_other_side() {
    let (mut r, _) = one_room(json!([{ "offset": 1000, "width": 900, "height": 2100 }]));
    r.make("stair", json!({ "at": [1000, 150], "width": 1000, "height": 2700 }));
    let f = corrected(&mut r, "door-stair");
    assert_eq!(f["severity"], "error");
    assert!(f["params"]["way"].is_string(), "{f:#}");
}

#[test]
fn a_bedroom_needs_a_window_one_gets_out_of() {
    let room = |name: &str, window: Value| {
        let (mut r, _) = one_room(json!([window]));
        r.run("floor", json!({ "outline": [[0, 0], [5000, 0], [5000, 4000], [0, 4000]], "thickness": 200, "name": name }));
        of_kind(&mut r, "window-escape")
    };
    let window = |kind: &str, width: f64, sill: f64| json!({ "kind": kind, "offset": 1500, "width": width, "height": 1200, "sill": sill });
    assert_eq!(room("Bedroom", window("window", 900.0, 900.0)), Vec::<Value>::new());
    assert_eq!(room("Kitchen", window("fixedWindow", 900.0, 900.0)), Vec::<Value>::new());
    for w in
        [window("fixedWindow", 1500.0, 900.0), window("awningWindow", 900.0, 900.0), window("window", 450.0, 900.0), window("window", 900.0, 1400.0)]
    {
        let f = room("Bedroom 1", w.clone());
        assert_eq!(f.len(), 1, "{w}");
        assert!(f[0]["code"].as_str().unwrap().starts_with("window-escape"), "{:#}", f[0]);
    }
}

/// Boxes of `[at, size, material]`, by name.
fn blocks(list: &[(&str, [f64; 3], [f64; 3], &str)]) -> Rig {
    let mut r = Rig::new();
    r.run("new", json!({ "units": "metric" }));
    for (name, at, size, material) in list {
        r.run("box", json!({ "at": at, "size": size }));
        let h = r.models().last().unwrap().0.hex();
        r.run("model3d.set", json!({ "handles": [h], "patch": { "name": name } }));
        r.run("material.assign", json!({ "handles": [h], "material": material }));
    }
    r
}

#[test]
fn faces_in_one_place_are_found_and_put_apart() {
    let floor = ("Floor", [0.0, 0.0, -200.0], [8000.0, 6000.0, 200.0], "wood.oak");
    let (rug, mat) =
        (("Rug", [1000.0, 1000.0, -10.0], [2000.0, 1500.0, 10.0], "brick"), ("Mat", [1500.0, 1200.0, -8.0], [600.0, 900.0, 8.0], "concrete"));
    let mut r = blocks(&[rug, floor]);
    let f = found(&mut r, "same-place");
    assert_eq!(
        (f.len(), &f[0]["code"], &f[0]["params"]["area"], &f[0]["severity"]),
        (1, &json!("same-place"), &json!(3.0), &json!("warning")),
        "{f:#?}"
    );
    assert!(f[0]["message"].as_str().unwrap().contains("\"Rug\" has a face in the same place as \"Floor\", on about 3.00 m2"), "{f:#?}");
    let (h, by) = (named(&r, "Rug"), json!([0.0, 0.0, 3.0]));
    assert_eq!(f[0]["command"], json!({ "id": "3dmove", "params": { "handles": h, "by": by } }));
    // Said to be right, and told again.
    let v = r.run("model3d.check.dismiss", json!({ "finding": f[0]["id"], "reason": "it is a print" }));
    assert_eq!((&v["clean"], v["dismissed"].as_array().unwrap().len()), (&json!(true), 1), "{v:#}");
    r.run("model3d.check.restore", json!({ "finding": "all" }));
    correct(&mut r);
    clean(&mut r);

    // Three on top of each other, and one of them twice.
    let mut r = blocks(&[floor, rug, mat, ("Mat", [2300.0, 1200.0, -8.0], [500.0, 900.0, 8.0], "concrete")]);
    correct(&mut r);
    clean(&mut r);
    assert_eq!(r.models().iter().map(|(_, m)| (m.origin().z * 1e6).round() / 1e6).collect::<Vec<_>>(), [-200.0, -7.0, -2.0, -2.0]);
}

#[test]
fn a_panel_as_thick_as_its_wall_is_cut_out_of_it() {
    let mut r =
        blocks(&[("Wall", [0.0, 0.0, 0.0], [5000.0, 200.0, 2800.0], "brick"), ("Panel", [1000.0, 0.0, 900.0], [1200.0, 200.0, 1100.0], "wood.oak")]);
    let f = found(&mut r, "same-place");
    assert_eq!((f.len(), &f[0]["command"]["id"], &f[0]["params"]["area"]), (1, &json!("model3d.set"), &json!(2.64)), "{f:#?}");
    correct(&mut r);
    clean(&mut r);
    assert_eq!(r.models().len(), 2);
}

#[test]
fn faces_that_nobody_can_tell_apart_are_no_finding() {
    let wall = ("Wall", [0.0, 0.0, 0.0], [5000.0, 200.0, 2800.0], "brick");
    let ground = ("Ground", [-1000.0, -1000.0, -200.0], [8000.0, 3000.0, 200.0], "concrete");
    // The same look.
    clean(&mut blocks(&[
        ("Wall", [0.0, 0.0, 0.0], [5000.0, 200.0, 2800.0], "paint.white"),
        ("Post", [1000.0, 0.0, 0.0], [300.0, 200.0, 2800.0], "paint.white"),
    ]));
    // On it; beside it; heads under a slab; one a little further out.
    for more in [
        vec![("Post", [1000.0, 200.0, 0.0], [300.0, 200.0, 2800.0], "wood.oak")],
        vec![("Post", [5000.0, 0.0, 0.0], [300.0, 200.0, 2800.0], "wood.oak")],
        vec![
            ("Post", [1000.0, 50.0, 0.0], [300.0, 100.0, 2800.0], "wood.oak"),
            ("Slab", [-500.0, -500.0, 2800.0], [6000.0, 1500.0, 200.0], "concrete"),
        ],
        vec![("Post", [1000.0, -2.0, 0.0], [300.0, 204.0, 2802.0], "wood.oak")],
    ] {
        let list: Vec<_> = [wall, ground].into_iter().chain(more).collect();
        clean(&mut blocks(&list));
    }
}
