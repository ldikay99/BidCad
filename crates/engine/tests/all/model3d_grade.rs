//! The colour of finished pictures: `render.grade`, `render.look`, and the same in a document.

use bidcad_engine::Input;
use serde_json::{Value, json};

use crate::model3d::{Rig, text};

/// Two cameras and an animation.
fn studio() -> Rig {
    let mut r = Rig::new();
    r.good(json!({
        "units": "m",
        "cameras": [
            { "id": "door", "name": "From the door", "from": [0, 0, 1.6], "to": [3, 3, 1.2] },
            { "id": "sofa", "name": "Sofa", "from": [4, 0, 1.6], "to": [0, 3, 1.2] },
        ],
    }));
    r.run("model3d.tour.new", json!({ "name": "Visit", "stops": [{ "from": [0, 0, 1600], "to": [0, 3000, 1600] }, { "from": [2000, 0] }] }));
    r
}

fn grade(r: &mut Rig, target: &str) -> Value {
    r.run("render.grade", json!({ "target": target }))["grade"].clone()
}

#[test]
fn a_grade_is_kept_with_the_drawing_or_with_a_camera() {
    let mut r = studio();
    let doc = r.0.doc().unwrap().scene3d.clone();
    let v = r.run("render.grade", json!({}));
    assert_eq!(v, json!({ "target": "drawing", "grade": {}, "own": false, "withTheirOwn": [] }));
    assert_eq!(r.0.doc().unwrap().scene3d, doc);
    r.run("render.grade", json!({ "exposure": 0.5, "contrast": 12, "curve": [[0, 0.1], [1, 1]], "shadowsColor": "#203040", "shadowsAmount": 20 }));
    // What has none of its own takes that of the drawing.
    assert_eq!(grade(&mut r, "Visit")["contrast"], 12.0);
    let v = r.run("render.grade", json!({ "target": "sofa", "add": { "contrast": -2, "glow": 30 } }));
    assert_eq!((&v["target"]["name"], &v["target"]["kind"], &v["own"]), (&json!("Sofa"), &json!("camera"), &json!(true)));
    assert_eq!((&v["grade"]["contrast"], &v["grade"]["glow"], &v["grade"]["exposure"]), (&json!(10.0), &json!(30.0), &json!(0.5)));
    assert_eq!(grade(&mut r, "drawing").get("glow"), None);
    r.0.undo().unwrap();
    assert_eq!(grade(&mut r, "sofa")["contrast"], 12.0);
    r.0.undo().unwrap();
    assert_eq!(grade(&mut r, "sofa"), json!({}));
    r.0.redo().unwrap();
    r.0.redo().unwrap();
    assert_eq!(grade(&mut r, "sofa")["contrast"], 10.0);
    // Reset, a camera takes that of the drawing again; plain, it stays plain.
    let v = r.run("render.grade", json!({ "target": "sofa", "reset": true }));
    assert_eq!((&v["own"], &v["grade"]["contrast"]), (&json!(false), &json!(12.0)));
    let v = r.run("render.grade", json!({ "target": "sofa", "grade": {} }));
    assert_eq!((&v["own"], &v["grade"]), (&json!(true), &json!({})));
}

#[test]
fn looks_words_and_copies() {
    let mut r = studio();
    let v = r.run("render.look", json!({}));
    assert!(v["looks"].as_array().unwrap().len() >= 14 && v["looks"][0]["grade"].is_object(), "{v:#}");
    let v = r.run("render.look", json!({ "target": "Visit", "look": "Blue Hour", "amount": 60 }));
    assert_eq!(v["grade"], json!({ "look": "blue hour", "lookAmount": 60.0 }));
    let v = r.run("render.grade", json!({ "target": "visit", "words": "warmer, a little more contrast" }));
    assert_eq!(v["grade"], json!({ "look": "blue hour", "lookAmount": 60.0, "temperature": 16.0, "contrast": 7.0 }));
    assert!(v["message"].as_str().is_some_and(|m| m.contains("contrast")), "{v}");
    r.run("render.grade", json!({ "target": "Visit", "copyTo": ["door"] }));
    assert_eq!((grade(&mut r, "door"), grade(&mut r, "sofa")), (v["grade"].clone(), json!({})));
    let all = r.run("render.grade", json!({ "target": "Visit", "copyTo": "all" }));
    assert_eq!((&all["withTheirOwn"], &all["own"]), (&json!([]), &json!(false)));
    assert_eq!((grade(&mut r, "drawing"), grade(&mut r, "sofa")), (v["grade"].clone(), v["grade"].clone()));
    r.run("render.look", json!({ "look": "none" }));
    assert_eq!(grade(&mut r, "drawing"), json!({ "temperature": 16.0, "contrast": 7.0 }));
    r.answer("render.grade", &[text("cooler")]);
    assert_eq!(grade(&mut r, "drawing"), json!({ "contrast": 7.0 }));
    r.answer("render.look", &[text("magazine"), Input::Enter]);
    assert_eq!(grade(&mut r, "drawing")["look"], "magazine");
}

#[test]
fn hostile_grades_are_refused_in_words() {
    let mut r = studio();
    for (id, p, says) in [
        ("render.grade", json!({ "contrast": 1e9 }), "`contrast`"),
        ("render.grade", json!({ "contrast": "much" }), "`contrast`"),
        ("render.grade", json!({ "exposure": -6 }), "from -5 to 5"),
        ("render.grade", json!({ "brightness": 5 }), "exposure"),
        ("render.grade", json!({ "add": { "look": 5 } }), "`look`"),
        ("render.grade", json!({ "add": { "contrast": "x" } }), "`contrast`"),
        ("render.grade", json!({ "add": 5 }), "`add`"),
        ("render.grade", json!({ "curve": [[0, 2]] }), "`curve`"),
        ("render.grade", json!({ "curve": vec![[0.5, 0.5]; 17] }), "`curve`"),
        ("render.grade", json!({ "shadowsColor": "reddish" }), "`shadowsColor`"),
        ("render.grade", json!({ "words": "frobnicate" }), "warmer"),
        ("render.grade", json!({ "target": "nobody" }), "Sofa"),
        ("render.grade", json!({ "target": 5 }), "`target`"),
        ("render.grade", json!({ "contrast": 5, "copyTo": 5 }), "`copyTo`"),
        ("render.grade", json!({ "contrast": 5, "copyTo": ["nobody"] }), "nobody"),
        ("render.grade", json!({ "grade": [] }), "`grade`"),
        ("render.look", json!({ "look": "instant" }), "magazine"),
        ("render.look", json!({ "look": "winter", "amount": 101 }), "`amount`"),
        ("render.look", json!({ "look": "winter", "target": "nobody" }), "nobody"),
        ("scene.settings", json!({ "grade": { "contrast": 101 } }), "`contrast`"),
        ("scene.settings", json!({ "look": "nobody" }), "nobody"),
    ] {
        let m = r.refused(id, p.clone());
        assert!(m.contains(says), "{id} {p}: {m}");
    }
    let (at, _) = r.problem(json!({ "units": "m", "render": { "grade": { "contrast": 900 } } }));
    assert!(at.contains("grade"), "{at}");
    let (at, _) = r.problem(json!({ "units": "m", "cameras": [{ "id": "a", "from": [0, 0, 1], "to": [1, 1, 1], "look": "nobody" }] }));
    assert!(at.contains("look"), "{at}");
}

#[test]
fn a_document_carries_grades_and_files_keep_them() {
    let mut r = studio();
    r.good(json!({
        "units": "m",
        "render": { "grade": { "contrast": 10, "curve": [[0, 0.05], [1, 1]] }, "look": "natural" },
        "cameras": [{ "id": "sofa", "name": "Sofa", "from": [4, 0, 1.6], "to": [0, 3, 1.2], "look": "winter", "grade": { "glow": 5 } }],
    }));
    r.run("render.look", json!({ "target": "Visit", "look": "cinema" }));
    let visit = grade(&mut r, "Visit");
    assert_eq!((&visit["look"], &visit["contrast"]), (&json!("cinema"), &json!(10.0)));
    let doc = r.read_doc();
    assert_eq!(doc["render"]["grade"], json!({ "look": "natural", "contrast": 10.0, "curve": [[0.0, 0.05], [1.0, 1.0]] }));
    let sofa = doc["cameras"].as_array().unwrap().iter().find(|c| c["id"] == "sofa").unwrap();
    assert_eq!(sofa["grade"], json!({ "look": "winter", "glow": 5.0 }));
    // Nothing to do when it comes back. (An animation is told of, but not taken from a document.)
    let mut again = doc.clone();
    again.as_object_mut().unwrap().remove("objects");
    let v = r.good(again);
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "house.dxf").unwrap();
    let mut back = Rig::new();
    back.0.state_mut().unwrap().doc = std::sync::Arc::new(bidcad_io::read(&bytes, "house.dxf").unwrap());
    assert_eq!(back.read_doc(), doc);
    assert_eq!(grade(&mut back, "Visit"), visit);
    // Without the fields a camera keeps what it has.
    r.good(json!({ "units": "m", "cameras": [{ "id": "sofa", "from": [4, 0, 1.7], "to": [0, 3, 1.2] }] }));
    assert_eq!(grade(&mut r, "sofa"), json!({ "look": "winter", "glow": 5.0 }));
}
