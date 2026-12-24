//! What a person or an AI says about shapes of the plan: it counts before the model is made and
//! after, is one step to undo, and what the plan leaves open is told as findings that take the
//! answer.

use bidcad_doc::Shape3d;
use serde_json::{Value, json};

use crate::model3d::Rig;
use crate::model3d_from_plan::{Pen, plan};

const SAY: &str = "model3d.plan.say";
const FROM: &str = "model3d.fromPlan";
const K: f64 = 1000.0;

/// The two rooms with an outline nobody knows in the large one; its handle.
fn rig() -> (Rig, String) {
    let mut r = plan("metric");
    let h = r.make("rectang", json!({ "p1": [2.2 * K, 3.4 * K], "p2": [3.8 * K, 3.9 * K] }));
    r.0.set_selection(Vec::new());
    (r, h)
}

fn count(r: &Rig, id: &str) -> usize {
    r.models().iter().filter(|(_, m)| matches!(&m.shape, Shape3d::Component { id: x, .. } if x == id)).count()
}

fn steps(r: &Rig) -> usize {
    r.0.state().unwrap().undo.len()
}

fn said(v: &Value) -> Vec<(&str, &str)> {
    v["said"].as_array().unwrap().iter().map(|x| (x["handles"][0].as_str().unwrap_or(""), x["is"].as_str().unwrap())).collect()
}

#[test]
fn it_is_said_before_the_model_is_made() {
    let (mut r, h) = rig();
    let n = steps(&r);
    let v = r.run(SAY, json!({ "handles": [h], "is": "Sideboard" }));
    assert_eq!(said(&v), [(h.as_str(), "sideboard")], "{v:#}");
    assert_eq!(steps(&r), n + 1);
    r.run(FROM, json!({ "cameras": false }));
    assert_eq!(count(&r, "sideboard"), 1, "{v:#}");
    // Said again it is the other thing, not both, and it can be forgotten.
    let v = r.run(SAY, json!({ "handles": [h], "is": "dresser" }));
    assert_eq!(said(&v), [(h.as_str(), "dresser")], "{v:#}");
    assert!(v["message"].as_str().unwrap().contains("model3d.update"), "{v:#}");
    r.run("model3d.update", json!({}));
    assert_eq!((count(&r, "sideboard"), count(&r, "dresser")), (0, 1));
    assert_eq!(said(&r.run(SAY, json!({}))).len(), 1);
    let v = r.run(SAY, json!({ "handles": [h], "forget": true }));
    assert!(said(&v).is_empty(), "{v:#}");
    r.run("model3d.update", json!({}));
    assert_eq!(count(&r, "dresser"), 0);
    // A second model of the same plan knows what was said.
    r.run(SAY, json!({ "handles": [h], "is": "sideboard" }));
    r.run(FROM, json!({ "cameras": false }));
    assert_eq!(count(&r, "sideboard"), 1);
    r.run(SAY, json!({ "forget": "all" }));
}

#[test]
fn a_model_that_follows_takes_it_in_the_same_step() {
    let (mut r, h) = rig();
    r.run(FROM, json!({ "cameras": false }));
    r.run("model3d.follow", json!({ "on": true }));
    let n = steps(&r);
    r.run(SAY, json!({ "handles": [h], "is": "sideboard" }));
    assert_eq!((count(&r, "sideboard"), steps(&r)), (1, n + 1));
    r.0.undo().unwrap();
    assert_eq!(count(&r, "sideboard"), 0);
    assert!(said(&r.run(SAY, json!({}))).is_empty());
}

#[test]
fn a_wall_is_said_by_its_place() {
    let (mut r, _) = rig();
    let rooms = |v: &Value| v["rooms"].as_array().unwrap().len();
    // A wall that parts the large room, 10 cm thick, and it is none again.
    let line = json!([[2.5 * K, 0.0], [2.5 * K, 4.0 * K]]);
    let v = r.run(SAY, json!({ "line": line, "thickness": 0.1, "is": "wall" }));
    assert_eq!(rooms(&v), 3, "{v:#}");
    let v = r.run(SAY, json!({ "line": [[2500, 4000], [2500, 0]], "is": "nothing" }));
    assert_eq!((rooms(&v), said(&v).len()), (2, 1), "{v:#}");
    let v = r.run(SAY, json!({ "line": line, "is": "wall", "thickness": "100mm" }));
    assert_eq!(rooms(&v), 3, "{v:#}");
    r.run(SAY, json!({ "forget": "all" }));
}

#[test]
fn it_is_asked_step_by_step() {
    let (mut r, h) = rig();
    let n = steps(&r);
    for l in ["plansay", "2200,3600", "", "Furniture", "sofa", "Yes"] {
        assert!(l == "plansay" || r.0.running.is_some(), "ended before {l}: {:?}", r.0.log);
        r.line(l);
    }
    assert!(r.0.running.is_none(), "{:?}", r.0.log);
    assert_eq!(steps(&r), n + 1);
    let v = r.run(SAY, json!({}));
    assert_eq!((said(&v), v["said"][0]["alike"].clone()), (vec![(h.as_str(), "sofa")], json!(true)), "{v:#}");
    for l in ["whatisit", "2200,3600", "", "Forget"] {
        r.line(l);
    }
    assert!(r.0.running.is_none() && said(&r.run(SAY, json!({}))).is_empty(), "{:?}", r.0.log);
}

#[test]
fn what_cannot_be_is_refused_in_plain_words() {
    let (mut r, h) = rig();
    for (p, words) in [
        (json!({ "handles": [h] }), "wall, door, window"),
        (json!({ "handles": [h], "is": "sideboart" }), "Did you mean \"sideboard\"?"),
        (json!({ "handles": [h], "is": "x".repeat(5000) }), "what it is"),
        (json!({ "handles": [h], "is": 7 }), "what it is"),
        (json!({ "handle": [h], "is": "sofa" }), "There is no option `handle`"),
        (json!({ "handles": [], "is": "sofa" }), "Select"),
        (json!({ "line": [[0, 0], [0, 0]], "is": "wall" }), "two ends"),
        (json!({ "line": [[0, 0]], "is": "wall" }), "two ends"),
        (json!({ "line": [[0, 0], [1000, 0]], "is": "sofa" }), "for walls"),
        (json!({ "line": [[0, 0], [1000, 0]], "is": "wall", "thickness": -1 }), "`thickness`"),
        (json!({ "line": [[0, 0], [1000, 0]], "is": "wall", "thickness": 1e300 }), "`thickness`"),
        (json!({ "line": [[0, 0], [1000, 0]], "is": "wall", "units": "elbow" }), "`units`"),
        (json!({ "handles": [h], "forget": true }), "Nothing was said"),
        (json!({ "forget": 5 }), "`forget`"),
    ] {
        let e = r.refused(SAY, p.clone());
        assert!(e.contains(words), "{p}: {e}");
    }
    // Objects of the model are not the plan.
    r.run(FROM, json!({ "cameras": false }));
    let wall = r.models()[0].0.hex();
    assert!(r.refused(SAY, json!({ "handles": [wall], "is": "sofa" })).contains("not the 3D model"));
}

/// What the plan leaves open is a finding with its place, and its own answers settle it.
#[test]
fn what_is_open_is_told_and_answered() {
    let mut r = Rig::new();
    let mut p = Pen { r: &mut r, k: K };
    // Lines of one layer that says nothing: a room of 5 by 4 with a door, and things in it.
    let ring = |p: &mut Pen, x0: f64, y0: f64, x1: f64, y1: f64| {
        for (a, b) in [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))] {
            p.line("0", a, b);
        }
    };
    ring(&mut p, -0.2, -0.2, 9.2, 4.2);
    ring(&mut p, 0.0, 0.0, 5.0, 4.0);
    ring(&mut p, 5.1, 0.0, 9.0, 4.0);
    ring(&mut p, 2.0, 1.0, 3.5, 1.55);
    p.text((2.0, 2.6), "LIVING");
    p.text((2.0, 2.2), "14.0 m2");
    p.text((6.0, 2.6), "BEDROOM");
    let v = r.run(FROM, json!({ "cameras": false }));
    assert_eq!(v["rooms"].as_array().unwrap().len(), 2, "{v:#}");
    let open = v["unsure"].as_array().unwrap();
    assert!(open.len() == 1 && open[0]["what"] == "thing" && (open[0]["length"].as_f64().unwrap() - 1.5).abs() < 0.01, "{v:#}");
    let find = |v: &Value, kind: &str| v["findings"].as_array().unwrap().iter().find(|f| f["kind"] == kind).cloned();
    let f = find(&v, "unknown-shape").unwrap_or_else(|| panic!("{v:#}"));
    assert_eq!((f["severity"].as_str(), f["answers"]["id"].as_str()), (Some("warning"), Some(SAY)), "{f:#}");
    assert!((f["at"][0].as_f64().unwrap() - 2750.0).abs() < 1.0 && f["params"]["length"] == 1.5, "{f:#}");
    let likely = f["answers"]["is"].as_array().unwrap();
    assert!(!likely.is_empty() && likely.len() <= 8 && f["sources"].as_array().unwrap().len() == 4, "{f:#}");
    let area = find(&v, "room-area").unwrap_or_else(|| panic!("{v:#}"));
    assert!(area["message"].as_str().unwrap().contains("14.0 m2") && area["params"]["area"] == 20.0, "{area:#}");
    // Answered as the finding says.
    let mut q = f["answers"]["params"].clone();
    q["is"] = json!("sideboard");
    r.run(SAY, q);
    r.run("model3d.update", json!({}));
    let v = r.run("model3d.check", json!({}));
    assert!(find(&v, "unknown-shape").is_none() && count(&r, "sideboard") == 1, "{v:#}");
    // Or dismissed with a reason, like every other.
    let v = r.run("model3d.check.dismiss", json!({ "finding": area["id"], "reason": "The plan counts without the niche." }));
    assert!(find(&v, "room-area").is_none(), "{v:#}");
}
