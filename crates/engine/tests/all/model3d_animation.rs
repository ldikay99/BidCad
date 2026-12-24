//! A tour as an animation: its keys on a line of time, every change of them, and its curves.

use bidcad_doc::{EntityKind, Shape3d};
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

/// Three keys in one shot, at 0, 2 and 5 seconds.
fn walk() -> Rig {
    let mut r = Rig::new();
    r.run(
        "model3d.tour.new",
        json!({ "name": "Film", "check": false, "stops": [
            { "time": 0, "from": [0, 0, 1600], "to": [0, 5000, 1600] },
            { "time": 2, "from": [2000, 0, 1600], "to": [2000, 5000, 1600], "lens": 35 },
            { "time": 5, "from": [5000, 0, 1600], "to": [5000, 5000, 1600] },
        ] }),
    );
    r
}

/// Two shots: 0 to 2 s and 2 to 6 s.
fn two_shots() -> Rig {
    let mut r = Rig::new();
    r.run(
        "model3d.tour.new",
        json!({ "name": "Film", "check": false, "stops": [
            { "time": 0, "from": [0, 0, 1600], "to": [0, 5000, 1600], "name": "Door" },
            { "time": 2, "from": [1000, 0, 1600], "to": [1000, 5000, 1600] },
            { "time": 2, "from": [9000, 0, 1600], "to": [9000, 5000, 1600], "cut": true, "name": "Garden" },
            { "time": 6, "from": [8000, 0, 1600], "to": [8000, 5000, 1600] },
        ] }),
    );
    r
}

fn change(r: &mut Rig, list: Value) -> Value {
    r.run("model3d.tour.change", json!({ "changes": list }))
}

fn times(v: &Value) -> Vec<f64> {
    v["keys"].as_array().unwrap().iter().map(|k| k["time"].as_f64().unwrap()).collect()
}
fn places(v: &Value) -> Vec<f64> {
    v["keys"].as_array().unwrap().iter().map(|k| k["position"][0].as_f64().unwrap().round()).collect()
}
fn shots(v: &Value) -> Vec<(u64, u64, f64, f64)> {
    let n = |s: &Value, k: &str| s[k].as_u64().unwrap();
    let f = |s: &Value, k: &str| s[k].as_f64().unwrap();
    v["shots"].as_array().unwrap().iter().map(|s| (n(s, "first"), n(s, "last"), f(s, "from"), f(s, "to"))).collect()
}
fn selected(v: &Value) -> Vec<u64> {
    v["selected"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect()
}

#[test]
fn keys_and_shots_are_told_with_their_times() {
    let mut r = two_shots();
    let v = r.run("model3d.tour.keys", json!({}));
    assert_eq!((times(&v), shots(&v)), (vec![0.0, 2.0, 2.0, 6.0], vec![(1, 2, 0.0, 2.0), (3, 4, 2.0, 6.0)]));
    assert_eq!((v["seconds"].as_f64(), v["shots"][0]["name"].as_str(), v["shots"][1]["name"].as_str()), (Some(6.0), Some("Door"), Some("Garden")));
    let k = &v["keys"][2];
    assert_eq!((k["key"].as_u64(), k["shot"].as_u64(), k["cut"].as_bool()), (Some(3), Some(2), Some(true)));
    assert_eq!((&k["ease"], k["blur"].as_f64(), k["flow"].as_f64()), (&Value::Null, Some(0.0), Some(1.0)));
}

#[test]
fn a_key_is_added_where_the_camera_is_then() {
    let mut r = walk();
    let before = r.run("model3d.tour.curves", json!({ "channels": ["x", "azimuth"], "count": 101 }));
    let v = change(&mut r, json!([{ "do": "add", "time": 3.5 }]));
    assert_eq!((times(&v), selected(&v)), (vec![0.0, 2.0, 3.5, 5.0], vec![3]));
    let after = r.run("model3d.tour.curves", json!({ "channels": ["x", "azimuth"], "count": 101 }));
    let far = |i: usize| {
        let x = |v: &Value| v["channels"][0]["values"][i].as_f64().unwrap();
        (x(&before) - x(&after)).abs()
    };
    assert!(far(70) < 1e-3 && (0..101).all(|i| far(i) < 150.0), "it goes on about as before");
    // One step back, and it was never there.
    r.0.undo().unwrap();
    assert_eq!(times(&r.run("model3d.tour.keys", json!({}))), [0.0, 2.0, 5.0]);
    // With fields of its own, after the end, and at the time of a key that is there.
    let v =
        change(&mut r, json!([{ "do": "add", "time": 8, "position": [0, 9000, 1000], "target": [0, 0, 0], "roll": 5, "cut": true, "blur": 2.8 }]));
    assert_eq!((times(&v), shots(&v)), (vec![0.0, 2.0, 5.0, 8.0], vec![(1, 3, 0.0, 8.0), (4, 4, 8.0, 8.0)]));
    let v = change(&mut r, json!([{ "do": "add", "time": 2.001, "lens": 80 }]));
    assert_eq!((times(&v).len(), v["keys"][1]["lens"].as_f64(), selected(&v)), (4, Some(80.0), vec![2]));
}

#[test]
fn a_key_added_to_an_eased_stretch_keeps_its_movement() {
    let mut r = walk();
    change(&mut r, json!([{ "do": "delete", "keys": [2] }, { "do": "set", "keys": [1], "ease": "inOut" }]));
    let x = |r: &mut Rig| {
        let v = r.run("model3d.tour.curves", json!({ "channels": ["x"], "count": 51 }));
        v["channels"][0]["values"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>()
    };
    let before = x(&mut r);
    let v = change(&mut r, json!([{ "do": "add", "time": 1.7 }]));
    assert!(v["keys"][0]["ease"].is_array() && v["keys"][1]["ease"].is_array());
    assert!(before.iter().zip(x(&mut r)).all(|(a, b)| (a - b).abs() < 2.0));
}

#[test]
fn keys_are_moved_alone_or_with_all_that_follows() {
    let mut r = walk();
    let v = change(&mut r, json!([{ "do": "move", "keys": [2], "by": 1 }]));
    assert_eq!((times(&v), places(&v)), (vec![0.0, 3.0, 5.0], vec![0.0, 2000.0, 5000.0]));
    // Past its neighbour.
    let v = change(&mut r, json!([{ "do": "move", "keys": [2], "by": 4 }]));
    assert_eq!((times(&v), places(&v), selected(&v)), (vec![0.0, 5.0, 7.0], vec![0.0, 5000.0, 2000.0], vec![3]));
    r.0.undo().unwrap();
    let v = change(&mut r, json!([{ "do": "move", "keys": [2], "by": 2, "ripple": true }]));
    assert_eq!((times(&v), selected(&v)), (vec![0.0, 5.0, 7.0], vec![2]));
    // Back, but not past the one before it.
    let v = change(&mut r, json!([{ "do": "move", "keys": [2], "by": -50, "ripple": true }]));
    assert_eq!(times(&v), [0.0, 0.05, 2.05]);
    // The first one waits instead: the others stay where they are.
    let v = change(&mut r, json!([{ "do": "move", "keys": [1], "by": 0.02 }]));
    assert_eq!((times(&v)[0], v["seconds"].as_f64()), (0.0, Some(2.05)));
}

#[test]
fn the_beginning_of_a_shot_stays_with_the_shot() {
    let mut r = two_shots();
    // The first key of the second shot goes past the other one, which begins it now.
    let v = change(&mut r, json!([{ "do": "move", "keys": [3], "by": 5 }]));
    assert_eq!((times(&v), shots(&v)), (vec![0.0, 2.0, 6.0, 7.0], vec![(1, 2, 0.0, 6.0), (3, 4, 6.0, 7.0)]));
    assert_eq!(
        (v["shots"][1]["name"].as_str(), v["keys"][2]["cut"].as_bool(), v["keys"][3]["cut"].as_bool()),
        (Some("Garden"), Some(true), Some(false))
    );
    r.0.undo().unwrap();
    // A longer first shot: the second one goes along, and the camera never waits.
    let v = change(&mut r, json!([{ "do": "move", "keys": [2], "by": 1, "ripple": true }]));
    assert_eq!((times(&v), v["keys"][1]["pause"].as_f64()), (vec![0.0, 3.0, 3.0, 7.0], Some(0.0)));
    // A key that ends earlier waits for the cut.
    let v = change(&mut r, json!([{ "do": "move", "keys": [2], "by": -1 }]));
    assert_eq!((times(&v), v["keys"][1]["pause"].as_f64()), (vec![0.0, 2.0, 3.0, 7.0], Some(1.0)));
    // Without its first key it is still a shot.
    let v = change(&mut r, json!([{ "do": "delete", "keys": [3] }]));
    assert_eq!((shots(&v), v["shots"][1]["name"].as_str()), (vec![(1, 2, 0.0, 7.0), (3, 3, 7.0, 7.0)], Some("Garden")));
}

#[test]
fn keys_are_stretched_copied_deleted_and_the_whole_is_brought_to_a_length() {
    let mut r = walk();
    let v = change(&mut r, json!([{ "do": "stretch", "keys": [2, 3], "from": 0, "factor": 2 }]));
    assert_eq!(times(&v), [0.0, 4.0, 10.0]);
    let v = change(&mut r, json!([{ "do": "copy", "keys": [2], "to": 12 }]));
    assert_eq!((times(&v), places(&v), selected(&v), shots(&v).len()), (vec![0.0, 4.0, 10.0, 12.0], vec![0.0, 2000.0, 5000.0, 2000.0], vec![4], 1));
    let v = change(&mut r, json!([{ "do": "delete", "keys": [2], "ripple": true }]));
    assert_eq!(times(&v), [0.0, 4.0, 6.0]);
    let v = change(&mut r, json!([{ "do": "track", "channel": "exposure", "keys": [{ "time": 6, "value": 1 }] }, { "do": "length", "seconds": 3 }]));
    assert_eq!((times(&v), v["tracks"][0]["keys"][0]["time"].as_f64()), (vec![0.0, 2.0, 3.0], Some(3.0)));
    for _ in 0..4 {
        r.0.undo().unwrap();
    }
    assert_eq!(times(&r.run("model3d.tour.keys", json!({}))), [0.0, 2.0, 5.0]);

    // A shot that is copied whole is a shot of its own; the one before it waits for it.
    let mut r = two_shots();
    let v = change(&mut r, json!([{ "do": "copy", "keys": [1, 2], "to": 7 }]));
    assert_eq!(shots(&v), [(1, 2, 0.0, 2.0), (3, 4, 2.0, 7.0), (5, 6, 7.0, 9.0)]);
    let v = change(&mut r, json!([{ "do": "delete", "keys": [3, 4], "ripple": true }]));
    assert_eq!((shots(&v), places(&v)), (vec![(1, 2, 0.0, 2.0), (3, 4, 2.0, 4.0)], vec![0.0, 1000.0, 0.0, 1000.0]));
}

#[test]
fn fields_are_set_and_a_longer_wait_moves_what_follows() {
    let mut r = walk();
    let v = change(&mut r, json!([{ "do": "set", "keys": [1, 2], "ease": [0.2, 0, 0.8, 1.2], "roll": -3, "focus": 900, "blur": 4 }]));
    assert_eq!((&v["keys"][1]["ease"], v["keys"][0]["focus"].as_f64(), times(&v)), (&json!([0.2, 0.0, 0.8, 1.2]), Some(900.0), vec![0.0, 2.0, 5.0]));
    let v = change(&mut r, json!([{ "do": "set", "keys": [2], "pause": 1.5, "ease": null }]));
    assert_eq!((times(&v), &v["keys"][1]["ease"]), (vec![0.0, 2.0, 6.5], &Value::Null));
    let v = change(&mut r, json!([{ "do": "set", "keys": [1], "seconds": 4 }]));
    assert_eq!(times(&v), [0.0, 4.0, 8.5]);
    // A cut, and no cut any more: the camera has to go there again.
    let v = change(&mut r, json!([{ "do": "set", "keys": [2], "cut": true, "name": "Two" }]));
    assert_eq!((times(&v), shots(&v)), (vec![0.0, 4.0, 8.5], vec![(1, 1, 0.0, 4.0), (2, 3, 4.0, 8.5)]));
    let v = change(&mut r, json!([{ "do": "set", "keys": [2], "cut": false }]));
    assert_eq!((times(&v), shots(&v).len(), v["keys"][0]["pause"].as_f64()), (vec![0.0, 4.0, 8.5], 1, Some(0.0)));
    let mut r = two_shots();
    let v = change(&mut r, json!([{ "do": "set", "keys": [3], "cut": false }]));
    assert!(times(&v)[2] > 3.4, "the way there takes its time: {v}");
}

#[test]
fn a_closed_animation_comes_back_at_its_own_time() {
    let mut r = walk();
    r.run("model3d.tour.edit", json!({ "closed": true, "check": false }));
    let v = r.run("model3d.tour.keys", json!({}));
    let all = v["seconds"].as_f64().unwrap();
    assert!(all > 6.0);
    let v = change(&mut r, json!([{ "do": "move", "keys": [3], "by": 0.5 }]));
    close(v["seconds"].as_f64().unwrap(), all);
    let v = change(&mut r, json!([{ "do": "add", "time": all - 0.4 }]));
    assert_eq!((times(&v).len(), v["seconds"].as_f64().unwrap()), (4, all));
    let v = change(&mut r, json!([{ "do": "length", "seconds": 20 }]));
    close(v["seconds"].as_f64().unwrap(), 20.0);
}

#[test]
fn all_changes_are_made_or_none() {
    let mut r = walk();
    let before = r.0.doc().unwrap().model.last().unwrap().clone();
    for (bad, why) in [
        (json!([{ "do": "move", "keys": [1], "by": 1 }, { "do": "move", "keys": [9], "by": 1 }]), "no key 9"),
        (json!([{ "do": "delete", "keys": [2] }, { "do": "set", "keys": [2], "lens": 20 }]), "was deleted"),
        (json!([{ "do": "delete", "keys": [1, 2, 3] }]), "needs a key"),
        (json!([{ "do": "jump" }]), "`do` must be"),
        (json!([{ "do": "add", "time": -1 }]), "from 0"),
        (json!([{ "do": "add" }]), "`time`"),
        (json!([{ "do": "add", "time": 1, "zoom": 3 }]), "no `zoom`"),
        (json!([{ "do": "set", "keys": [1], "ease": [2, 0, 1, 1] }]), "`ease`"),
        (json!([{ "do": "set", "keys": [1], "blur": 0.1 }]), "`blur`"),
        (json!([{ "do": "set", "keys": [], "lens": 20 }]), "`keys`"),
        (json!([{ "do": "stretch", "keys": [2], "from": 0, "factor": 0 }]), "`factor`"),
        (json!([{ "do": "move", "keys": [3], "by": 9000 }]), "at most"),
        (json!([{ "do": "track", "channel": "fog", "keys": [] }]), "no channel"),
        (json!([{ "do": "track", "channel": "sunAltitude", "keys": [{ "time": 0, "value": 100 }] }]), "`value`"),
        (json!({ "do": "move" }), "must be a list"),
        (Value::Null, "must be a list"),
    ] {
        let said = r.refused("model3d.tour.change", json!({ "changes": bad }));
        assert!(said.contains(why), "{bad}: {said}");
        assert_eq!(r.0.doc().unwrap().model.last().unwrap(), &before);
    }
    for hostile in
        [json!([{ "do": "move", "keys": [1, 2, 3], "by": -1e7 }]), json!([{ "do": "stretch", "keys": [1, 2, 3], "from": 1e7, "factor": 0.001 }])]
    {
        let _ = r.0.execute("model3d.tour.change", &json!({ "changes": hostile }));
    }
}

#[test]
fn curves_are_sampled_at_equal_times() {
    let mut r = walk();
    let v = r.run("model3d.tour.curves", json!({ "count": 11 }));
    let names: Vec<&str> = v["channels"].as_array().unwrap().iter().map(|c| c["channel"].as_str().unwrap()).collect();
    assert_eq!(names, ["x", "y", "z", "azimuth", "elevation", "roll", "lens", "focus", "blur", "speed", "distance"]);
    let x = &v["channels"][0];
    assert_eq!(
        (x["values"].as_array().unwrap().len(), x["min"].as_f64(), x["max"].as_f64(), x["values"][4].as_f64()),
        (11, Some(0.0), Some(5000.0), Some(2000.0))
    );
    let v = r.run("model3d.tour.curves", json!({ "channels": ["speed", "sunAltitude", "exposure"], "count": 3, "from": 1, "to": 4 }));
    assert!(v["channels"][0]["values"][0].as_f64().unwrap() > 0.8 && v["from"].as_f64() == Some(1.0));
    // What no track changes is as the scene has it.
    assert_eq!((v["channels"][1]["values"][1].as_f64(), v["channels"][2]["max"].as_f64()), (Some(42.0), Some(0.0)));
    change(
        &mut r,
        json!([{ "do": "track", "channel": "sunaltitude", "keys": [{ "time": 0, "value": 30, "ease": "linear" }, { "time": 5, "value": 0 }] }]),
    );
    let v = r.run("model3d.tour.curves", json!({ "channels": ["sunAltitude"], "count": 6 }));
    assert_eq!(v["channels"][0]["values"], json!([30.0, 24.0, 18.0, 12.0, 6.0, 0.0]));
    assert!(r.refused("model3d.tour.curves", json!({ "channels": ["mood"] })).contains("no channel"));
    // The track goes away.
    let v = change(&mut r, json!([{ "do": "track", "channel": "sunAltitude", "keys": null }]));
    assert_eq!(v["tracks"], json!([]));
}

#[test]
fn it_is_saved_in_the_drawing_with_what_a_newer_version_wrote() {
    let mut r = two_shots();
    change(
        &mut r,
        json!([
            { "do": "set", "keys": [1], "ease": "hold", "roll": 2, "focus": 700, "blur": 2 },
            { "do": "track", "channel": "exposure", "keys": [{ "time": 0, "value": -1 }, { "time": 3, "value": 1, "ease": "out" }] },
        ]),
    );
    let h = r.run("model3d.tour.keys", json!({}))["handle"].as_str().unwrap().to_string();
    let mut m = r.model(&h);
    if let Shape3d::Tour { stops, tracks, other, .. } = &mut m.shape {
        stops[1].other.insert("shake".into(), json!({ "by": 1 }));
        tracks.push(serde_json::from_value(json!({ "channel": "fog", "keys": [{ "time": 0, "value": "thick" }] })).unwrap());
        other.insert("mood".into(), json!(3));
    }
    r.0.doc_mut().unwrap().modify_entity(bidcad_doc::Handle::parse_hex(&h).unwrap(), |e| e.kind = EntityKind::Model3d(Box::new(m.clone()))).unwrap();
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "film.dxf").unwrap();
    let back = bidcad_io::read(&bytes, "film.dxf").unwrap();
    let kept = back.model.iter().find_map(|e| if let EntityKind::Model3d(x) = &e.kind { Some(x.shape.clone()) } else { None });
    assert_eq!(kept, Some(m.shape.clone()));
    // A change here leaves all that alone.
    change(&mut r, json!([{ "do": "move", "keys": [4], "by": 1 }]));
    let Shape3d::Tour { stops, tracks, other, .. } = r.model(&h).shape else { panic!() };
    assert_eq!((stops[1].other.len(), tracks.len(), other.len()), (1, 2, 1));
}

#[test]
fn old_commands_know_cuts() {
    let mut r = two_shots();
    assert!(r.refused("model3d.tour.route", json!({ "stop": 2 })).contains("cut"));
    let v = r.run("model3d.tour.edit", json!({ "seconds": 12, "check": false }));
    assert_eq!(v["arrivals"], json!([0.0, 4.0, 4.0, 12.0]));
    let v = r.run("model3d.tour.deletestop", json!({ "stop": 3, "check": false }));
    assert_eq!((v["stops"][2]["cut"].as_bool(), v["stops"][2]["name"].as_str()), (Some(true), Some("Garden")));
    let v = r.run("model3d.tour.editstop", json!({ "stop": 1, "ease": "linear", "roll": 4, "check": false }));
    assert_eq!((&v["stops"][0]["ease"], v["stops"][0]["roll"].as_f64()), (&json!([0.0, 0.0, 1.0, 1.0]), Some(4.0)));
    assert!(r.refused("model3d.tour.new", json!({ "stops": [{ "time": 0, "from": [0, 0] }, { "from": [1, 0] }] })).contains("time"));
    assert!(r.refused("model3d.tour.new", json!({ "stops": [{ "time": 3, "from": [0, 0] }, { "time": 1, "from": [1, 0] }] })).contains("after"));
}

// ---------- ready-made shots ----------

/// Two furnished rooms; millimetres.
fn rooms() -> (Rig, String) {
    let mut r = Rig::new();
    r.run("wall", json!({ "points": [[0, 0], [10000, 0], [10000, 5000], [0, 5000]], "close": true, "height": 2700, "thickness": 150 }));
    let w = r.make("wall", json!({ "points": [[6000, 0], [6000, 5000]], "height": 2700, "thickness": 150 }));
    r.run("door", json!({ "wall": w, "offset": 3600, "width": 900, "open": 1 }));
    for (name, x0, x1) in [("Living room", 0, 6000), ("Bedroom", 6000, 10000)] {
        let outline = json!([[x0, 0], [x1, 0], [x1, 5000], [x0, 5000]]);
        r.run("floor", json!({ "outline": outline, "thickness": 200, "name": name }));
    }
    let mut sofa = String::new();
    for (name, a, b, h) in
        [("Sofa", [2000, 3600], [4200, 4500], 800), ("Table", [2600, 2300], [3700, 2900], 400), ("Bed", [8100, 2500], [9700, 4600], 500)]
    {
        let m = r.make("box", json!({ "at": a, "to": b, "height": h, "name": name, "category": "furniture" }));
        if name == "Sofa" {
            sofa = m;
        }
    }
    (r, sofa)
}

#[test]
fn shots_are_added_one_after_another_and_undone_one_by_one() {
    let (mut r, sofa) = rooms();
    let v = r.run("model3d.tour.shot", json!({ "kind": "slide", "object": sofa }));
    assert_eq!((v["shots"].as_array().unwrap().len(), &v["made"]["kind"]), (1, &json!("slide")), "{v}");
    let name = v["name"].as_str().unwrap().to_string();
    let v = r.run("model3d.tour.shot", json!({ "kind": "pushIn", "room": "Bedroom", "seconds": 3, "name": "Sleep" }));
    assert_eq!(v["name"].as_str(), Some(name.as_str()), "it goes to the tour there is");
    let list = v["shots"].as_array().unwrap();
    assert_eq!(
        (list.len(), &list[1]["name"], v["keys"][list[1]["first"].as_u64().unwrap() as usize - 1]["cut"].as_bool()),
        (2, &json!("Sleep"), Some(true))
    );
    close(list[1]["to"].as_f64().unwrap() - list[1]["from"].as_f64().unwrap(), 3.0);
    // Between the two.
    let v = r.run("model3d.tour.shot", json!({ "kind": "still", "room": "Living room", "at": 1 }));
    let names: Vec<&str> = v["shots"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!((names.len(), names[1], names[2]), (3, "Living room", "Sleep"));
    r.run("undo", json!({}));
    let v = r.run("model3d.tour.keys", json!({}));
    assert_eq!(v["shots"].as_array().unwrap().len(), 2);
    // Another tour begins with a shot; a room may be named in part.
    let v = r.run("model3d.tour.shot", json!({ "new": "Second", "kind": "still", "room": "living" }));
    assert_eq!(
        (v["name"].as_str(), v["shots"].as_array().map(Vec::len), v["shots"][0]["name"].as_str()),
        (Some("Second"), Some(1), Some("Living room"))
    );
    r.refused("model3d.tour.shot", json!({ "new": "Third", "tour": "Second", "kind": "still", "room": "living" }));
    r.refused("model3d.tour.shot", json!({ "kind": "spin", "object": sofa }));
    r.refused("model3d.tour.shot", json!({ "kind": "slide", "room": "Cellar" }));
    r.refused("model3d.tour.shot", json!({ "kind": "slide", "object": sofa, "seconds": 0 }));
    r.refused("model3d.tour.shot", json!({ "kind": "slide", "of": "garden" }));
}

#[test]
fn a_flight_is_one_take_in_one_step() {
    let (mut r, _) = rooms();
    assert!(r.refused("model3d.tour.flight", json!({})).contains("No door leads from outside"));
    let outer = r.0.doc().unwrap().model.iter().next().unwrap().handle.hex();
    r.run("door", json!({ "wall": outer, "offset": 4400, "width": 950 }));
    let v = r.run("model3d.tour.flight", json!({}));
    close(v["seconds"].as_f64().unwrap(), 15.0);
    assert_eq!((v["name"].as_str(), v["shots"].is_null(), v["ok"].as_bool()), (Some("Flight"), true, Some(true)), "{v:#}");
    assert!(v["stops"].as_array().unwrap().iter().all(|s| s["cut"] == json!(false)));
    assert!(v["indoors"][0].as_f64() < v["indoors"][1].as_f64() && v["calm"].as_f64() > Some(4.0), "{v:#}");
    // Said in part and in small letters.
    let room = v["rooms"][0]["room"].as_str().unwrap().to_lowercase();
    let v = r.run("model3d.tour.flight", json!({ "to": &room[..4], "style": "walk", "seconds": 20, "name": "In" }));
    assert_eq!(v["rooms"].as_array().unwrap().last().unwrap()["room"].as_str().unwrap().to_lowercase(), room);
    r.0.undo().unwrap();
    r.0.undo().unwrap();
    assert_eq!(r.run("model3d.tour.list", json!({}))["count"], json!(0));
    assert!(r.refused("model3d.tour.flight", json!({ "to": "Cellar" })).contains("Rooms: "));
    r.refused("model3d.tour.flight", json!({ "style": "bird" }));
    r.refused("model3d.tour.flight", json!({ "seconds": 0 }));
    r.refused("model3d.tour.flight", json!({ "from": [1] }));
    r.refused("model3d.tour.flight", json!({ "through": [["a", 2]] }));
    Rig::new().refused("model3d.tour.flight", json!({}));
}

#[test]
fn a_film_is_one_step_and_a_drawing_like_any_other() {
    let (mut r, _) = rooms();
    let v = r.run("model3d.tour.film", json!({ "dusk": true }));
    let shots = v["shots"].as_array().unwrap().len();
    assert!(shots >= 2 && v["made"].as_array().unwrap().len() == shots, "{v}");
    assert_eq!(v["tracks"][0]["channel"], json!("sunAltitude"));
    let h = v["handle"].as_str().unwrap().to_string();
    assert!(matches!(r.model(&h).shape, Shape3d::Tour { .. }));
    let check = r.run("model3d.tour.check", json!({ "tour": h }));
    assert_eq!(check["ok"], json!(true), "{check}");
    r.run("undo", json!({}));
    assert!(!r.0.doc().unwrap().model.iter().any(|e| matches!(&e.kind, EntityKind::Model3d(m) if matches!(m.shape, Shape3d::Tour { .. }))));
    let v = r.run("model3d.tour.film", json!({ "name": "Paseo", "outside": " Fuera " }));
    assert_eq!(v["name"], json!("Paseo"), "{v}");
    let names: Vec<&str> = v["shots"].as_array().unwrap().iter().filter_map(|s| s["name"].as_str()).collect();
    assert!(names.contains(&"Fuera") && !names.contains(&"Outside"), "{names:?}");
    let mut empty = Rig::new();
    empty.refused("model3d.tour.film", json!({}));
}
