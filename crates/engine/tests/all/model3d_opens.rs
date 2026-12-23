//! Opening and closing things: doors, windows and all their leaves, by JSON, prompts and typed.

use bidcad_doc::{Opening3d, OpeningKind, Shape3d};
use bidcad_engine::Input;
use serde_json::{Value, json};

use super::model3d::{Rig, at};

/// All kinds that open, with the number of parts that move.
const OPENS: [(&str, usize); 20] = [
    ("door", 1),
    ("doubleDoor", 2),
    ("swingDoor", 2),
    ("slidingDoor", 1),
    ("wallSlidingDoor", 1),
    ("bypassDoor", 2),
    ("foldingDoor", 1),
    ("accordionDoor", 1),
    ("pivotDoor", 1),
    ("glassSlider", 1),
    ("garageDoor", 1),
    ("rollerDoor", 1),
    ("gate", 1),
    ("window", 1),
    ("slidingWindow", 1),
    ("awningWindow", 1),
    ("tiltTurnWindow", 1),
    ("hopperWindow", 1),
    ("hungWindow", 2),
    ("louvreWindow", 1),
];

fn openings(r: &Rig, h: &str) -> Vec<Opening3d> {
    if let Shape3d::Wall { openings, .. } = r.model(h).shape { openings } else { panic!("no wall") }
}

/// How far each leaf of an opening is open.
fn shares(r: &mut Rig, h: &str, opening: usize) -> Vec<f64> {
    let v = r.run("model3d.parts", json!({ "object": h, "opening": opening }));
    v["objects"][0]["parts"].as_array().unwrap().iter().map(|p| p["share"].as_f64().unwrap()).collect()
}

fn wall(r: &mut Rig, y: f64, items: Value) -> String {
    let w = r.make("wall", json!({ "points": [[0, y], [9000, y]], "thickness": 150, "height": 2700, "side": "center" }));
    for (i, mut o) in items.as_array().unwrap().iter().cloned().enumerate() {
        let id = if o["kind"].as_str().is_some_and(|k| k.contains("indow")) { "window" } else { "door" };
        o["wall"] = json!(w);
        if o["offset"].is_null() {
            o["offset"] = json!(300 + 2900 * i);
        }
        r.run(id, o);
    }
    w
}

#[test]
fn every_kind_opens_closes_and_tells_what_moves() {
    let mut r = Rig::new();
    for (i, (kind, n)) in OPENS.iter().enumerate() {
        let w = wall(&mut r, i as f64 * 5000.0, json!([{ "kind": kind, "width": 1600, "height": 1200 }]));
        let kind_of: OpeningKind = serde_json::from_value(json!(kind)).unwrap();
        assert_eq!(openings(&r, &w)[0].kind, kind_of);
        let v = r.run("model3d.parts", json!({ "object": w }));
        let parts = v["objects"][0]["parts"].as_array().unwrap().clone();
        assert!(parts.len() >= *n, "{kind}: {v}");
        for p in &parts {
            assert_eq!((p["share"].as_f64(), p["next"].as_str()), (Some(0.0), Some("open")), "{kind}: {p}");
            assert!(p["moves"].as_array().is_some_and(|m| !m.is_empty()), "{kind}: how it moves: {p}");
            let far = |m: &Value| m["degrees"].as_f64().or(m["distance"].as_f64()).is_some_and(|v| v.abs() > 0.0);
            assert!(p["moves"].as_array().unwrap().iter().all(|m| m["way"] == "folds" || far(m)), "{kind}: {p}");
        }
        // Open, half, closed; the answer says what changed.
        let v = r.run("model3d.open", json!({ "object": w }));
        assert!(v["message"].as_str().unwrap().starts_with("Opened"), "{kind}: {v}");
        let open = shares(&mut r, &w, 0);
        assert!(open.contains(&1.0), "{kind}: {open:?}");
        r.run("model3d.open", json!({ "object": w, "share": 0.5 }));
        assert!(shares(&mut r, &w, 0).contains(&0.5), "{kind}");
        let v = r.run("model3d.open", json!({ "object": w }));
        assert!(v["message"].as_str().unwrap().starts_with("Closed"), "{kind}: {v}");
        assert!(shares(&mut r, &w, 0).iter().all(|s| *s == 0.0), "{kind}");
        r.0.undo().unwrap();
        assert!(shares(&mut r, &w, 0).contains(&0.5), "{kind}: one step back");
    }
    for kind in ["hole", "fixedWindow"] {
        let w = wall(&mut r, 200_000.0, json!([{ "kind": kind, "width": 900, "height": 1200 }]));
        assert_eq!(r.run("model3d.parts", json!({ "object": w }))["objects"][0]["fixed"], json!([0]), "{kind}");
        let e = r.refused("model3d.open", json!({ "object": w }));
        assert!(e.contains("fixed") || e.contains("no doors"), "{kind}: {e}");
    }
}

#[test]
fn leaves_follow_their_order() {
    let mut r = Rig::new();
    let w =
        wall(&mut r, 0.0, json!([{ "kind": "doubleDoor", "mark": "D1" }, { "kind": "bypassDoor", "mark": "C1" }, { "kind": "door", "mark": "D2" }]));
    // The second leaf of a double door opens after the first, which is opened for it.
    let v = r.run("model3d.open", json!({ "object": "D1", "part": 1 }));
    assert_eq!(shares(&mut r, &w, 0), [1.0, 1.0]);
    assert_eq!(v["parts"].as_array().map(Vec::len), Some(2), "the answer names both: {v}");
    // The first may close no further than the second lets it: that one closes first.
    r.run("model3d.open", json!({ "object": "D1", "part": 0, "share": 0.5 }));
    assert_eq!(shares(&mut r, &w, 0), [0.5, 1.0]);
    r.run("model3d.open", json!({ "object": "D1", "part": 0, "share": 0 }));
    assert_eq!(shares(&mut r, &w, 0), [0.0, 0.0]);
    r.run("model3d.open", json!({ "object": "D1", "part": 0, "all": true, "share": 1 }));
    assert_eq!(shares(&mut r, &w, 0), [1.0, 1.0]);
    // A bypass door shows one half at a time.
    r.run("model3d.open", json!({ "object": "C1", "part": 2 }));
    assert_eq!(shares(&mut r, &w, 1), [1.0, 0.0]);
    r.run("model3d.open", json!({ "object": "C1", "part": 3 }));
    assert_eq!(shares(&mut r, &w, 1), [0.0, 1.0]);
    // Only what was named moved.
    assert_eq!(shares(&mut r, &w, 2), [0.0]);
    assert_eq!(openings(&r, &w)[2].each, Vec::<f64>::new());
    // By its handle and the mark of the opening, and a leaf by its name.
    r.run("model3d.open", json!({ "object": w, "opening": "D1", "part": "second leaf", "share": 0 }));
    assert_eq!(shares(&mut r, &w, 0), [1.0, 0.0]);
}

#[test]
fn a_swing_door_opens_both_ways_and_a_window_tilts_or_turns() {
    let mut r = Rig::new();
    let w = wall(&mut r, 0.0, json!([{ "kind": "swingDoor", "width": 900 }, { "kind": "tiltTurnWindow" }, { "kind": "door" }]));
    for share in [-1.0, -0.4, 1.0] {
        r.run("model3d.open", json!({ "object": w, "opening": 0, "share": share }));
        r.run("model3d.open", json!({ "object": w, "opening": 1, "share": share }));
        assert_eq!((shares(&mut r, &w, 0)[0], shares(&mut r, &w, 1)[0]), (share, share));
    }
    // A plain door has one way: the other one is as closed as it gets.
    r.run("model3d.open", json!({ "object": w, "opening": 2, "share": 1 }));
    r.run("model3d.open", json!({ "object": w, "opening": 2, "share": -1 }));
    assert_eq!(shares(&mut r, &w, 2), [0.0]);
}

#[test]
fn a_room_a_storey_and_everything_at_once() {
    let mut r = Rig::new();
    r.run("level.new", json!({ "name": "Ground", "elevation": 0, "height": 2700 }));
    r.run("level.new", json!({ "name": "Upper", "elevation": 2700, "height": 2700 }));
    let mut house = |z: f64| {
        let w = r.make(
            "wall",
            json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "close": true, "thickness": 100, "height": 2600, "side": "center", "elevation": z }),
        );
        r.run("door", json!({ "wall": w, "offset": 1000 }));
        r.run("window", json!({ "wall": w, "offset": 5000, "width": 900, "height": 1200, "sill": 900 }));
        r.make("floor", json!({ "outline": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "thickness": 100, "elevation": z, "name": if z > 0.0 { "Attic" } else { "Kitchen" } }));
        w
    };
    let (low, high) = (house(0.0), house(2700.0));
    let state = |r: &mut Rig| [&low, &high].map(|w| [shares(r, w, 0)[0], shares(r, w, 1)[0]]);
    r.run("model3d.open", json!({ "level": "Upper" }));
    assert_eq!(state(&mut r), [[0.0, 0.0], [1.0, 1.0]]);
    r.run("model3d.open", json!({ "room": "kitchen", "what": "windows", "share": 1 }));
    assert_eq!(state(&mut r), [[0.0, 1.0], [1.0, 1.0]]);
    let v = r.run("model3d.open", json!({ "everywhere": true, "share": 0 }));
    assert_eq!((state(&mut r), v["handles"].as_array().map(Vec::len)), ([[0.0; 2]; 2], Some(2)));
    r.0.undo().unwrap();
    assert_eq!(state(&mut r), [[0.0, 1.0], [1.0, 1.0]], "one step for all of it");
    assert!(r.refused("model3d.open", json!({ "room": "Cellar" })).contains("Kitchen"));
    assert!(r.refused("model3d.open", json!({ "level": "Cellar" })).contains("Ground"));
    // Locked things stay as they are when many are asked for.
    r.0.doc_mut().unwrap().layers.iter_mut().for_each(|l| l.locked = true);
    let v = r.run("model3d.open", json!({ "everywhere": true, "share": 0 }));
    assert!(v["message"].as_str().unwrap().contains("locked") && v["handles"] == json!([]), "{v}");
    assert_eq!(state(&mut r), [[0.0, 1.0], [1.0, 1.0]]);
}

#[test]
fn picked_and_typed() {
    let mut r = Rig::new();
    let w = wall(&mut r, 0.0, json!([{ "kind": "door", "width": 900 }, { "kind": "door", "width": 900 }]));
    r.answer("model3d.open", &[at(700.0, 0.0)]);
    r.0.input(Input::Cancel).ok();
    assert_eq!((shares(&mut r, &w, 0), shares(&mut r, &w, 1)), (vec![1.0], vec![0.0]));
    // One after the other in one command, how far by an option.
    r.line("model3d.open share 0.5 3600,0");
    if r.0.running.is_some() {
        r.0.input(Input::Cancel).ok();
    }
    assert_eq!(shares(&mut r, &w, 1), [0.5]);
    // Beside every wall there is nothing to open, and it goes on asking.
    r.0.start("model3d.open").unwrap();
    assert!(r.0.input(at(700.0, 90_000.0)).is_err() || r.0.running.is_some());
    r.0.input(Input::Cancel).ok();
}

#[test]
fn a_door_is_made_and_changed_as_far_open_as_asked() {
    let mut r = Rig::new();
    let w = wall(&mut r, 0.0, json!([{ "kind": "doubleDoor", "open": [1, 0.25] }, { "kind": "door", "open": 0.3 }]));
    assert_eq!((shares(&mut r, &w, 0), shares(&mut r, &w, 1)), (vec![1.0, 0.25], vec![0.3]));
    // The same for all of them is one number again.
    r.run("opening.edit", json!({ "wall": w, "index": 0, "open": 0.5 }));
    let o = &openings(&r, &w)[0];
    assert!(o.open == 0.5 && o.each.is_empty(), "{o:?}");
    // The building document says and takes the same.
    r.run("model3d.open", json!({ "object": w, "opening": 0, "part": 0, "share": 1 }));
    let doc = r.run("model3d.read", json!({}));
    let text = doc.to_string();
    assert!(text.contains("[1.0,0.5]") || text.contains("[1,0.5]"), "{text}");
}

#[test]
fn hostile_values_are_refused_in_words() {
    let mut r = Rig::new();
    let w = wall(&mut r, 0.0, json!([{ "kind": "door" }]));
    for p in [
        json!({ "object": w, "share": 1.5 }),
        json!({ "object": w, "share": -2 }),
        json!({ "object": w, "share": "wide" }),
        json!({ "object": w, "share": [1] }),
        json!({ "object": w, "part": 7 }),
        json!({ "object": w, "part": -1 }),
        json!({ "object": w, "part": "wing" }),
        json!({ "object": w, "part": {} }),
        json!({ "object": w, "opening": 3 }),
        json!({ "object": w, "opening": "D9" }),
        json!({ "object": w, "opening": [0] }),
        json!({ "object": "no such thing" }),
        json!({ "object": "FFFFFF" }),
        json!({ "object": 12.5 }),
        json!({ "object": w, "what": "hats", "everywhere": true }),
        json!({ "everywhere": "maybe" }),
        json!({ "at": [1e300, "x"] }),
        json!({ "handles": [] }),
        json!({}),
    ] {
        let e = r.refused("model3d.open", p.clone());
        assert!(!e.is_empty() && !e.contains("null"), "{p}: {e}");
    }
    for p in [json!({ "object": w, "limit": -4 }), json!({ "object": "?" }), json!({ "handles": "x" })] {
        r.refused("model3d.parts", p);
    }
    for open in [json!(2), json!(-0.5), json!([1, 2]), json!(["a"]), json!("half"), json!(vec![0.5; 100])] {
        r.refused("opening.edit", json!({ "wall": w, "index": 0, "open": open }));
    }
    // Saying the same twice changes nothing.
    r.run("model3d.open", json!({ "object": w, "share": 0.4 }));
    let v = r.run("model3d.open", json!({ "object": w, "share": 0.4 }));
    assert_eq!(v["handles"], json!([]), "{v}");
    assert!(r.run("model3d.parts", json!({}))["count"].as_u64() == Some(1));
}

#[test]
fn a_tour_opens_doors_and_drawers_at_their_time() {
    let mut r = Rig::new();
    let w = wall(&mut r, 0.0, json!([{ "kind": "doubleDoor", "mark": "D1" }, { "kind": "door" }]));
    let c = r.make("component", json!({ "id": "dresser", "at": [2000, 3000], "name": "Dresser" }));
    let lamp = r.make("component", json!({ "id": "lamp.floor", "at": [4000, 3000] }));
    r.run(
        "model3d.tour.new",
        json!({ "name": "Film", "check": false, "stops": [
        { "time": 0, "from": [0, -3000, 1600], "to": [0, 5000, 1600] },
        { "time": 4, "from": [2000, -3000, 1600], "to": [2000, 5000, 1600] },
    ] }),
    );
    let change = |r: &mut Rig, track: Value| r.run("model3d.tour.change", json!({ "changes": [track] }));
    let keys = json!([{ "time": 1, "value": 0 }, { "time": 2, "value": 1 }]);
    // A door is given by its leaves, and each has its row.
    let v = change(&mut r, json!({ "do": "track", "channel": "open", "object": "D1", "keys": keys }));
    let rows = v["tracks"].as_array().unwrap().clone();
    assert_eq!(rows.iter().map(|t| t["channel"].as_str().unwrap()).collect::<Vec<_>>(), [format!("open:{w}/0"), format!("open:{w}/1")]);
    assert!(rows.iter().all(|t| t["object"] == json!(w) && t["name"].as_str().is_some_and(|n| n.contains("D1"))), "{rows:#?}");
    let v = change(&mut r, json!({ "do": "track", "channel": "open", "object": c, "keys": keys }));
    assert_eq!(v["tracks"][2]["channel"], json!(format!("open:{c}")));
    assert_eq!(v["tracks"][2]["name"], "Dresser");
    // The name of its channel changes it as well, as a timeline does.
    let v = change(&mut r, json!({ "do": "track", "channel": format!("open:{c}/1"), "keys": [{ "time": 3, "value": 0.5 }] }));
    assert_eq!((v["tracks"].as_array().unwrap().len(), &v["tracks"][3]["part"]), (4, &json!(1)));
    let v = change(&mut r, json!({ "do": "track", "channel": format!("open:{c}/1"), "keys": null }));
    assert_eq!(v["tracks"].as_array().unwrap().len(), 3);
    // Its curve, for programs.
    let v = r.run("model3d.tour.curves", json!({ "channels": [format!("open:{w}/0")], "count": 5 }));
    let curve = &v["channels"][0];
    assert_eq!((&curve["channel"], &curve["unit"]), (&json!(format!("open:{w}/0")), &json!("share")), "{v:#}");
    // Nothing of the drawing opens for it.
    assert!(shares(&mut r, &w, 0).iter().all(|s| *s == 0.0));
    // What has no keys says so.
    let refused = |r: &mut Rig, track: Value| r.refused("model3d.tour.change", json!({ "changes": [track] }));
    assert!(refused(&mut r, json!({ "do": "track", "channel": "open", "object": lamp, "keys": keys })).contains("Lamps"));
    assert!(refused(&mut r, json!({ "do": "track", "channel": "open", "keys": keys })).contains("object"));
    for (channel, keys) in [
        ("open:zz", keys.clone()),
        ("fog", keys.clone()),
        ("open", json!([{ "time": 1, "value": 4 }])),
        ("open", json!([{ "time": -1, "value": 1 }])),
    ] {
        refused(&mut r, json!({ "do": "track", "channel": channel, "object": "D1", "keys": keys }));
    }
    // One step back takes one change back.
    r.0.undo().unwrap();
    let v = r.run("model3d.tour.keys", json!({}));
    assert_eq!(v["tracks"].as_array().unwrap().len(), 4, "{:#}", v["tracks"]);
}
