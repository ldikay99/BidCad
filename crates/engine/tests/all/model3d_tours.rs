//! Camera tours: the commands that make and change them, what they say about things in the way,
//! and that they live in the drawing like everything else.

use bidcad_doc::{EntityKind, Shape3d, TourStop3d};
use bidcad_engine::Input;
use bidcad_geom::Vec3;
use serde_json::{Value, json};

use crate::model3d::{Rig, close, near, text};

fn stops(r: &Rig, h: &str) -> Vec<TourStop3d> {
    let m = r.model(h);
    let Shape3d::Tour { stops, .. } = m.shape else { panic!("{:?}", m.shape) };
    bidcad_scene::tour::placed(&stops, &m.placement, 1.0)
}

/// Two rooms with a door between them that is drawn shut; millimetres.
fn house() -> Rig {
    let mut r = Rig::new();
    r.run("wall", json!({ "points": [[0, 0], [8000, 0], [8000, 4000], [0, 4000]], "close": true, "height": 2700, "thickness": 150 }));
    let w = r.make("wall", json!({ "points": [[4000, 0], [4000, 4000]], "height": 2700, "thickness": 150 }));
    r.run("door", json!({ "wall": w, "offset": 2600, "width": 900 }));
    for (name, x) in [("Hall", 0), ("Bedroom", 4000)] {
        let outline = json!([[x, 0], [x + 4000, 0], [x + 4000, 4000], [x, 4000]]);
        r.run("floor", json!({ "outline": outline, "thickness": 200, "name": name }));
    }
    r
}

#[test]
fn a_tour_is_made_stop_by_stop_and_every_step_can_be_undone() {
    let mut r = Rig::new();
    let v = r.run(
        "model3d.tour.new",
        json!({ "name": "Visit", "stops": [
            { "from": [0, 0, 1600], "to": [0, 3000, 1600], "seconds": 4, "pause": 1 },
            { "from": [2000, 0], "lens": 35, "flow": 0.5 },
        ] }),
    );
    let h = v["handle"].as_str().unwrap().to_string();
    assert_eq!((v["count"].as_u64(), v["closed"].as_bool(), v["seconds"].as_f64()), (Some(2), Some(false), Some(5.0)));
    // A point without a height is at eye height, and looks the way it looked before.
    near(stops(&r, &h)[1].position, (2000.0, 0.0, 1600.0));
    near(stops(&r, &h)[1].target, (2000.0, 3000.0, 1600.0));
    assert_eq!(r.0.doc().unwrap().model.last().unwrap().common.layer, "3D-Cameras");

    r.run("model3d.tour.addstop", json!({ "tour": "visit", "from": [4000, 1000, 1700], "to": [0, 0, 0] }));
    let v = r.run("model3d.tour.addstop", json!({ "after": 1, "from": [1000, 0, 1600] }));
    assert_eq!((v["stop"].as_u64(), v["count"].as_u64()), (Some(2), Some(4)));
    // The stretch that was cut in two still takes four seconds.
    close(stops(&r, &h)[0].seconds + stops(&r, &h)[1].seconds, 4.0);
    r.run("model3d.tour.addstop", json!({ "after": 0, "from": [-1000, 0, 1600], "seconds": 2 }));
    near(stops(&r, &h)[0].position, (-1000.0, 0.0, 1600.0));

    r.run("model3d.tour.editstop", json!({ "stop": 1, "seconds": 7, "lens": 50 }));
    let s = &stops(&r, &h)[0];
    assert_eq!((s.seconds, s.lens), (7.0, 50.0));
    near(s.position, (-1000.0, 0.0, 1600.0));
    r.run("model3d.tour.movestop", json!({ "stop": 1, "to": 5 }));
    near(stops(&r, &h)[4].position, (-1000.0, 0.0, 1600.0));
    r.run("model3d.tour.deletestop", json!({ "stop": 5 }));
    assert_eq!(stops(&r, &h).len(), 4);
    for _ in 0..2 {
        r.0.undo().unwrap();
    }
    near(stops(&r, &h)[0].position, (-1000.0, 0.0, 1600.0));
    r.0.redo().unwrap();
    near(stops(&r, &h)[4].position, (-1000.0, 0.0, 1600.0));

    let v = r.run("model3d.tour.edit", json!({ "name": "Long Visit", "closed": true, "seconds": 60 }));
    assert_eq!((v["name"].as_str(), v["closed"].as_bool()), (Some("Long Visit"), Some(true)));
    close(v["seconds"].as_f64().unwrap(), 60.0);
    r.run("model3d.tour.delete", json!({ "tour": "Long Visit" }));
    assert_eq!(r.run("model3d.tour.list", json!({}))["count"], json!(0));
    r.0.undo().unwrap();
    assert_eq!(r.run("model3d.tour.list", json!({}))["tours"][0]["name"], json!("Long Visit"));
}

#[test]
fn moving_and_copying_a_tour_takes_its_stops_along() {
    let mut r = Rig::new();
    let h = r.make("model3d.tour.new", json!({ "stops": [{ "from": [0, 0, 1600] }, { "from": [1000, 0, 1600] }] }));
    r.run("move", json!({ "handles": [h], "from": [0, 0], "to": [500, 200] }));
    near(stops(&r, &h)[1].position, (1500.0, 200.0, 1600.0));
    // A stop is changed where it is seen, not where it was drawn first.
    r.run("model3d.tour.editstop", json!({ "stop": 1, "from": [0, 0, 1600] }));
    near(stops(&r, &h)[0].position, (0.0, 0.0, 1600.0));
    near(stops(&r, &h)[1].position, (1500.0, 200.0, 1600.0));
    r.run("copy", json!({ "handles": [h], "from": [0, 0], "to": [0, 5000] }));
    let list = r.run("model3d.tour.list", json!({}));
    assert_eq!(list["count"], json!(2));
    close(list["tours"][1]["stops"][1]["from"][1].as_f64().unwrap(), 5200.0);
}

#[test]
fn tours_are_saved_in_the_drawing_and_damaged_ones_do_no_harm() {
    let mut r = Rig::new();
    let h = r.make(
        "model3d.tour.new",
        json!({ "name": "Visit", "closed": true, "stops": [{ "from": [0, 0, 1600], "pause": 2, "flow": 0.25, "lens": 18 }, { "from": [1000, 0, 1600], "seconds": 9 }] }),
    );
    let before = r.model(&h);
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "a.dxf").unwrap();
    let find = |bytes: &[u8]| {
        let d = bidcad_io::read(bytes, "a.dxf").unwrap();
        let one = d.model.iter().find_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((**m).clone()) } else { None });
        (d, one)
    };
    let (_, back) = find(&bytes);
    assert_eq!((back.as_ref().map(|m| &m.shape), back.as_ref().map(|m| &m.name)), (Some(&before.shape), Some(&before.name)));

    let t = String::from_utf8(bytes).unwrap();
    for (from, to) in [
        ("\"flow\":0.25", "\"flow\":null"),
        ("\"lens\":18.0", "\"lens\":-1e308"),
        ("\"seconds\":9.0", "\"seconds\":1e999"),
        ("\"stops\":[", "\"stops\":[7,"),
        ("\"closed\":true", "\"closed\":[]"),
    ] {
        let bad = t.replacen(from, to, 1);
        assert_ne!(bad, t, "{from}");
        let (d, _) = find(bad.as_bytes());
        let mut s = bidcad_engine::Session::new();
        s.execute("new", &json!({ "units": "metric" })).unwrap();
        *s.doc_mut().unwrap() = d;
        for (id, p) in [
            ("model3d.tour.list", json!({})),
            ("model3d.tour.check", json!({})),
            ("model3d.tour.path", json!({ "count": 5 })),
            ("model3d.check", json!({})),
        ] {
            if let Err(e) = s.execute(id, &p) {
                assert!(!matches!(e, bidcad_engine::EngineError::Internal(..)), "{id}: {e}");
            }
        }
    }
}

#[test]
fn what_is_wrong_is_said_in_plain_words_and_leaves_no_trace() {
    let mut r = Rig::new();
    assert!(r.refused("model3d.tour.edit", json!({ "name": "X" })).contains("no tours yet"));
    assert!(r.refused("model3d.tour.rooms", json!({})).contains("no rooms"));
    assert!(r.refused("model3d.tour.orbit", json!({})).contains("nothing to go round"));
    assert!(r.refused("model3d.tour.cameras", json!({})).contains("at least two"));
    let two = json!([{ "from": [0, 0, 1600] }, { "from": [1000, 0, 1600] }]);
    r.run("model3d.tour.new", json!({ "name": "A", "stops": two }));
    r.run("model3d.tour.new", json!({ "name": "A", "stops": two }));
    assert_eq!(r.run("model3d.tour.list", json!({}))["tours"][1]["name"], json!("A 2"));
    for (p, says) in [
        (json!({ "stop": 1 }), "several"),
        (json!({ "tour": "B", "stop": 1 }), "Tours: A, A 2."),
        (json!({ "tour": "A", "stop": 3 }), "2 stops"),
        (json!({ "tour": "A", "stop": 0 }), "stop"),
        (json!({ "tour": "A", "stop": 1, "lens": 5000 }), "lens"),
        (json!({ "tour": "A", "stop": 1, "seconds": 0 }), "seconds"),
        (json!({ "tour": "A", "stop": 1, "seconds": "fast" }), "seconds"),
        (json!({ "tour": "A", "stop": 1, "speed": 3 }), "no `speed`"),
        (json!({ "tour": "A", "stop": 1, "from": [1, 2, 3], "to": [1, 2, 3] }), "away from it"),
        (json!({ "tour": "A", "stop": 1, "from": [1e300, 2, 3] }), ""),
        (json!({ "tour": "A", "stop": 1, "camera": "None" }), "camera"),
    ] {
        let e = r.refused("model3d.tour.editstop", p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
    assert!(r.refused("model3d.tour.new", json!({ "stops": [] })).contains("at least one stop"));
    assert!(r.refused("model3d.tour.new", json!({ "stops": [{ "from": [0, 0, 1] }, { "seconds": 2 }] })).contains("stops[1]"));
    assert!(r.refused("model3d.tour.new", json!({ "stops": vec![json!({ "from": [0, 0, 1] }); 2001] })).contains("2000"));
    r.run("model3d.tour.edit", json!({ "tour": "A 2", "stops": [{ "from": [0, 0, 1600] }] }));
    assert!(r.refused("model3d.tour.deletestop", json!({ "tour": "A 2", "stop": 1 })).contains("only stop"));
    assert!(r.refused("model3d.tour.route", json!({ "tour": "A", "stop": 2 })).contains("last stop"));
}

#[test]
fn a_stretch_through_a_wall_is_found_and_its_command_corrects_it() {
    let mut r = house();
    let v = r.run(
        "model3d.tour.new",
        json!({ "stops": [{ "from": [2000, 1000, 1600], "to": [4000, 1000, 1600] }, { "from": [6000, 1000, 1600], "to": [8000, 1000, 1600] }] }),
    );
    assert_eq!(v["ok"], json!(false));
    let f = v["findings"][0].clone();
    assert_eq!((f["kind"].as_str(), &f["stretch"]), (Some("crosses"), &json!([1, 2])), "{v:#}");
    assert!((f["at"][0].as_f64().unwrap() - 4000.0).abs() < 200.0);
    // The stops of the person are as they were.
    assert_eq!(v["count"], json!(2));
    // Each finding brings the command that corrects it, until nothing is left.
    let mut v = v;
    for _ in 0..4 {
        let Some(f) = v["findings"].get(0).cloned() else { break };
        r.run(f["fix"]["command"].as_str().unwrap(), f["fix"]["params"].clone());
        v = r.run("model3d.tour.check", json!({}));
    }
    assert_eq!((v["ok"].as_bool(), &v["findings"]), (Some(true), &json!([])));
    let t = r.run("model3d.tour.list", json!({}))["tours"][0].clone();
    let n = t["count"].as_u64().unwrap() as usize;
    assert!(n > 2);
    assert_eq!((&t["stops"][0]["from"], &t["stops"][n - 1]["from"]), (&json!([2000.0, 1000.0, 1600.0]), &json!([6000.0, 1000.0, 1600.0])));
}

#[test]
fn the_tour_of_the_rooms_opens_the_doors_on_its_way_in_one_step() {
    let mut r = house();
    let open = |r: &Rig| {
        r.models()
            .iter()
            .find_map(|(_, m)| if let Shape3d::Wall { openings, .. } = &m.shape { openings.first().map(|o| o.open) } else { None })
            .unwrap()
    };
    assert_eq!(open(&r), 0.0);
    let v = r.run("model3d.tour.rooms", json!({ "doors": "keep" }));
    assert_eq!(v["findings"][0]["kind"], json!("shutDoor"), "{v:#}");
    r.0.undo().unwrap();
    let v = r.run("model3d.tour.rooms", json!({ "name": "Rooms", "rooms": ["Hall", "Bedroom"] }));
    assert_eq!((v["ok"].as_bool(), v["doorsOpened"].as_u64()), (Some(true), Some(1)), "{v:#}");
    let seen: Vec<&str> = v["visits"].as_array().unwrap().iter().map(|x| x["room"].as_str().unwrap()).collect();
    assert_eq!(seen, ["Hall", "Bedroom"]);
    assert_eq!(open(&r), 1.0);
    r.0.undo().unwrap();
    assert_eq!((open(&r), r.run("model3d.tour.list", json!({}))["count"].as_u64()), (0.0, Some(0)));
    // Made again in the same tour.
    r.run("model3d.tour.rooms", json!({}));
    r.run("model3d.tour.rooms", json!({ "tour": "Rooms", "seconds": 30 }));
    let l = r.run("model3d.tour.list", json!({}));
    assert_eq!(l["count"], json!(1));
    close(l["tours"][0]["seconds"].as_f64().unwrap(), 30.0);
    assert!(r.refused("model3d.tour.rooms", json!({ "rooms": ["Attic"] })).contains("Rooms: "));
}

#[test]
fn tours_around_the_building_and_from_cameras() {
    let mut r = house();
    let v = r.run("model3d.tour.orbit", json!({ "seconds": 20 }));
    assert_eq!((v["ok"].as_bool(), v["closed"].as_bool(), v["seconds"].as_f64()), (Some(true), Some(true), Some(20.0)), "{v:#}");
    for (name, from, to) in [("One", [1000, 1000, 1600], [3000, 1000, 1500]), ("Two", [7000, 1000, 1600], [5000, 3000, 1500])] {
        r.run("camera", json!({ "name": name, "from": from, "to": to }));
    }
    let v = r.run("model3d.tour.cameras", json!({ "cameras": ["Two", "One"] }));
    assert_eq!(v["ok"], json!(true), "{v:#}");
    let n = v["count"].as_u64().unwrap() as usize;
    for (i, at) in [(0, [7000.0, 1000.0, 1600.0]), (n - 1, [1000.0, 1000.0, 1600.0])] {
        for (k, at) in at.iter().enumerate() {
            assert!((v["stops"][i]["from"][k].as_f64().unwrap() - at).abs() < 2.0, "{v:#}");
        }
    }
}

#[test]
fn a_recorded_walk_becomes_a_tour_and_its_frames_are_exact() {
    let mut r = Rig::new();
    let samples: Vec<Value> = (0..=300).map(|i| f64::from(i) / 60.0).map(|t| json!([t, t, 0.0, 1.6, 90.0, 0.0, 74.0])).collect();
    let v = r.run("model3d.tour.record", json!({ "metres": true, "samples": samples }));
    assert!((2..=6).contains(&v["count"].as_u64().unwrap()), "{v:#}");
    close(v["seconds"].as_f64().unwrap(), 5.0);
    for (fps, frames) in [(24, 120), (30, 150), (60, 300)] {
        let p = r.run("model3d.tour.path", json!({ "fps": fps }));
        assert_eq!((p["frames"].as_u64(), p["poses"].as_array().map(Vec::len)), (Some(frames), Some(frames as usize)));
    }
    let p = r.run("model3d.tour.path", json!({ "fps": 30, "first": 148, "count": 10 }));
    assert_eq!(p["poses"].as_array().unwrap().len(), 2);
    for bad in [json!([]), json!([[0, 0, 0, 0, 0, 0, 74]]), json!([[0, 1], [1, 2]]), json!([[0, 1e300, 0, 0, 0, 0, 74], [1, 0, 0, 0, 0, 0, 74]])] {
        r.refused("model3d.tour.record", json!({ "samples": bad }));
    }
}

#[test]
fn tours_are_made_from_prompts_and_are_not_plotted_nor_in_the_model() {
    let mut r = house();
    r.answer("model3d.tour.orbit", &[text("12"), text("Outside")]);
    assert_eq!(r.last().name, "Outside");
    r.0.start("model3d.tour.list").unwrap();
    r.answer("model3d.tour.deletestop", &[text("Outside"), text("3")]);
    r.answer("model3d.tour.edit", &[Input::Enter, text("Round"), Input::Enter]);
    assert_eq!(r.last().name, "Round");
    let d = r.0.doc().unwrap();
    assert!(!d.layers.iter().find(|l| l.name == "3D-Cameras").unwrap().plot);
    let scene = bidcad_scene::build(d, &bidcad_scene::BuildOptions::default());
    assert_eq!((scene.tours.len(), scene.tours[0].stops.len()), (1, 11));
    assert!(scene.nodes.iter().all(|n| n.name != "Round"));
    assert!((scene.tours[0].stops[0].position - Vec3::new(4.0, 2.0, 1.0)).len() > 4.0);
}
