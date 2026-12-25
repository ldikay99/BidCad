//! The building document: written, read back, changed, and hostile.

use bidcad_doc::Shape3d;
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

impl Rig {
    pub fn apply(&mut self, d: Value) -> Value {
        self.run("model3d.apply", json!({ "document": d }))
    }
    /// Applies a document that must have no problems.
    #[track_caller]
    pub fn good(&mut self, d: Value) -> Value {
        let v = self.apply(d);
        assert_eq!(v["problems"], json!([]), "{v:#}");
        assert_eq!(v["ok"], true);
        v
    }
    pub fn read_doc(&mut self) -> Value {
        self.run("model3d.read", json!({}))["document"].clone()
    }
    fn example(&mut self, name: &str) -> Value {
        self.run("model3d.help", json!({ "example": name }))["examples"][0]["document"].clone()
    }
    /// The only problem of a document.
    #[track_caller]
    pub fn problem(&mut self, d: Value) -> (String, String) {
        let v = self.apply(d);
        let p = v["problems"].as_array().unwrap();
        assert_eq!(p.len(), 1, "{v:#}");
        assert!(!p[0]["suggestion"].as_str().unwrap().is_empty(), "{v:#}");
        (p[0]["path"].as_str().unwrap().into(), p[0]["message"].as_str().unwrap().into())
    }
}

/// A room of 5 by 4 metres with a door to the west.
fn room() -> Value {
    json!({
        "units": "m",
        "levels": [{ "name": "Ground", "elevation": 0, "height": 2.7 }, { "name": "First", "elevation": 3, "height": 2.7 }],
        "walls": [
            { "id": "south", "points": [[0, 0], [5, 0]] }, { "id": "east", "points": [[5, 0], [5, 4]] },
            { "id": "north", "points": [[5, 4], [0, 4]] }, { "id": "west", "points": [[0, 4], [0, 0]], "doors": [{ "id": "D1", "middle": 2 }] },
        ],
        "rooms": [{ "id": "living", "name": "Living", "at": [2, 2] }],
    })
}

#[test]
fn every_example_works_without_problems_or_advice() {
    let mut r = Rig::new();
    let room = r.example("room");
    let v = r.good(room.clone());
    assert_eq!(v["advice"], json!([]), "{v:#}");
    // 4 walls, floor, ceiling, roof, sofa, table, 4 chairs, lamp, camera.
    assert_eq!(r.models().len(), 15);
    let change = r.example("change");
    let v = r.good(change);
    assert_eq!(v["advice"], json!([]), "{v:#}");
    assert_eq!((v["added"].as_u64(), v["removed"].as_u64()), (Some(1), Some(1)), "{v:#}");
    // The same again changes nothing but what the change took away or changed.
    let mut r = Rig::new();
    let house = r.example("house");
    let v = r.good(house.clone());
    assert_eq!(v["advice"], json!([]), "{v:#}");
    let before = r.0.state().unwrap().doc.clone();
    let v = r.good(house);
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
    drop(before);
}

#[test]
fn an_opening_that_clashes_names_the_one_that_was_there() {
    let mut r = Rig::new();
    r.good(room());
    let window = json!({ "id": "W9", "middle": 2.2, "sill": 0.9 });
    // In the wall, and in a list of its own: the path is the new window, the name the old door.
    for (d, path) in [
        (
            json!({ "units": "m", "walls": [{ "id": "west", "windows": [{ "id": "W1", "middle": 0.6, "width": 0.5 }, window] }] }),
            "walls[0].windows[1]",
        ),
        (json!({ "units": "m", "windows": [{ "id": "W9", "wall": "west", "middle": 2.2, "sill": 0.9 }] }), "windows[0]"),
    ] {
        let (at, message) = r.problem(d);
        assert_eq!(at, path, "{message}");
        assert!(message.contains("\"D1\"") && !message.contains("W9"), "{message}");
    }
    // Two new ones: the second is at fault, and meets the first.
    let (at, message) =
        r.problem(json!({ "units": "m", "walls": [{ "id": "east", "windows": [{ "id": "A", "middle": 2 }, { "id": "B", "middle": 2.1 }] }] }));
    assert_eq!(at, "walls[0].windows[1]");
    assert!(message.contains("\"A\""), "{message}");
}

#[test]
fn read_gives_back_what_was_written() {
    for units in ["metric", "imperial"] {
        for name in ["room", "house"] {
            let mut a = Rig::new();
            a.run("new", json!({ "units": units }));
            let d = a.example(name);
            a.good(d);
            let doc = a.read_doc();
            assert_eq!(doc["units"], if units == "metric" { "m" } else { "ft" });
            assert!(doc.get("objects").is_none(), "{:#}", doc["objects"]);
            // Into the same drawing: nothing to do.
            let v = a.good(doc.clone());
            assert_eq!((v["added"].as_u64(), v["updated"].as_u64(), v["removed"].as_u64()), (Some(0), Some(0), Some(0)), "{units} {name} {v:#}");
            // Into an empty one: the same building.
            let mut b = Rig::new();
            b.run("new", json!({ "units": units }));
            b.good(doc.clone());
            assert_eq!(b.models().len(), a.models().len());
            assert_eq!(b.read_doc(), doc, "{units} {name}");
            // And into a drawing in other units.
            let mut c = Rig::new();
            c.run("new", json!({ "units": if units == "metric" { "imperial" } else { "metric" } }));
            c.good(doc.clone());
            let metres = |r: &mut Rig, k: f64| {
                let hs: Vec<String> = r.models().iter().map(|(h, _)| h.hex()).collect();
                r.run("model3d.measure", json!({ "handles": hs }))["volume"].as_f64().unwrap() * k * k * k
            };
            let (k, l) = if units == "metric" { (0.001, 0.0254) } else { (0.0254, 0.001) };
            let (x, y) = (metres(&mut a, k), metres(&mut c, l));
            assert!((x - y).abs() < 2e-3 * x, "{x} {y}");
        }
    }
}

#[test]
fn one_undo_step_and_saved_with_the_drawing() {
    let mut r = Rig::new();
    r.good(room());
    let n = r.models().len();
    r.0.undo().unwrap();
    assert!(r.models().is_empty() && r.0.doc().unwrap().scene3d.levels.is_empty());
    r.0.redo().unwrap();
    assert_eq!(r.models().len(), n);
    let before = r.read_doc();
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "house.dxf").unwrap();
    let d = bidcad_io::read(&bytes, "house.dxf").unwrap();
    let mut back = Rig::new();
    back.0.state_mut().unwrap().doc = std::sync::Arc::new(d);
    assert_eq!(back.read_doc(), before);
    let v = back.good(before);
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
}

#[test]
fn an_id_changes_what_is_there_and_nothing_else() {
    let mut r = Rig::new();
    let made = r.good(room());
    let west = made["ids"]["west"].as_str().unwrap().to_string();
    let v = r.good(json!({ "units": "m", "walls": [{ "id": "west", "material": "paint.grey" }] }));
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(1)));
    assert_eq!(v["ids"]["west"], json!(west));
    let m = r.model(&west);
    assert_eq!(m.material, "paint.grey");
    let Shape3d::Wall { openings, .. } = &m.shape else { panic!() };
    assert_eq!(openings.len(), 1);
    // The door moves along its wall, by its id.
    r.good(json!({ "units": "m", "walls": [{ "id": "west", "doors": [{ "id": "D1", "middle": 1 }] }] }));
    let Shape3d::Wall { openings, .. } = &r.model(&west).shape else { panic!() };
    close(openings[0].offset + openings[0].width / 2.0, 1000.0);
    // To another wall, from the top of the document.
    let v = r.good(json!({ "units": "m", "doors": [{ "id": "D1", "wall": "east", "middle": 2 }] }));
    assert!(v["notes"].to_string().contains("moved"), "{v:#}");
    let Shape3d::Wall { openings, .. } = &r.model(&west).shape else { panic!() };
    assert!(openings.is_empty());
    // A null goes back to the default.
    r.good(json!({ "units": "m", "walls": [{ "id": "west", "material": null }] }));
    assert_eq!(r.model(&west).material, "plaster");
    // Gone, by id: the door, the room (floor and ceiling).
    let v = r.good(json!({ "units": "m", "remove": ["D1", "living"] }));
    assert_eq!(v["removed"], 3);
    assert_eq!(r.models().len(), 4);
    let (path, message) = r.problem(json!({ "units": "m", "remove": ["livin"] }));
    assert_eq!(path, "remove[0]");
    assert!(message.contains("livin"));
}

#[test]
fn entries_without_an_id_are_not_made_twice() {
    let mut r = Rig::new();
    let mut d = room();
    for list in ["walls", "rooms"] {
        for e in d[list].as_array_mut().unwrap() {
            e.as_object_mut().unwrap().remove("id");
        }
    }
    d["furniture"] = json!([{ "component": "sofa", "at": [2, 0.1] }, { "component": "table.round", "id": "t", "center": [2, 2.5] }, { "component": "chair.dining", "around": "t", "count": 3 }]);
    r.good(d.clone());
    let n = r.models().len();
    assert_eq!(n, 4 + 2 + 1 + 1 + 3);
    let v = r.good(d);
    assert_eq!(r.models().len(), n, "{v:#}");
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
}

#[test]
fn levels_carry_what_stands_on_them() {
    let mut r = Rig::new();
    r.good(room());
    r.good(json!({ "units": "m", "walls": [{ "id": "up", "level": "First", "points": [[0, 0], [5, 0]] }], "furniture": [{ "id": "bed", "level": "First", "component": "bed.double", "at": [2, 1], "facing": "north" }] }));
    r.good(json!({ "units": "m", "levels": [{ "name": "First", "elevation": 3.5, "rename": "Upper" }] }));
    let d = r.read_doc();
    assert_eq!(d["levels"][1], json!({ "name": "Upper", "elevation": 3.5, "height": 2.7 }));
    let up = d["walls"].as_array().unwrap().iter().find(|w| w["id"] == "up").unwrap();
    assert_eq!((&up["level"], &up["above"]), (&json!("Upper"), &Value::Null), "{up}");
    assert_eq!(d["furniture"][0]["level"], "Upper");
}

#[test]
fn chairs_follow_their_table() {
    let mut r = Rig::new();
    r.good(room());
    r.good(json!({ "units": "m", "furniture": [{ "id": "t", "component": "table.dining", "center": [2, 2] }, { "id": "c", "component": "chair.dining", "around": "t", "count": 4 }] }));
    let v = r.good(json!({ "units": "m", "furniture": [{ "id": "t", "center": [3, 2] }] }));
    assert_eq!(v["advice"], json!([]), "{v:#}");
    let c = r.read_doc()["furniture"].as_array().unwrap().iter().find(|f| f["id"] == "c").cloned().unwrap();
    assert_eq!((&c["around"], &c["count"]), (&json!("t"), &json!(4)), "{c}");
    // One of them on its own.
    r.good(json!({ "units": "m", "furniture": [{ "id": "c.1", "material": "fabric.blue" }] }));
    r.good(json!({ "units": "m", "furniture": [{ "id": "c", "count": 2 }] }));
    assert_eq!(r.models().len(), 4 + 2 + 1 + 2);
}

/// Position (metres), turn (degrees) and parameters of the object with this name in the document.
fn seat_of(r: &Rig, id: &str) -> ([f64; 3], f64, std::collections::BTreeMap<String, f64>) {
    let (_, m) = r.models().into_iter().find(|(_, m)| m.info.get("id").is_some_and(|i| i == id)).unwrap_or_else(|| panic!("no {id}"));
    let (o, x) = (m.origin(), m.placement.apply(bidcad_geom::Vec3::new(1.0, 0.0, 0.0)) - m.origin());
    let Shape3d::Component { params, .. } = &m.shape else { panic!("{id} is not a component") };
    let round = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
    let u = r.0.doc().unwrap();
    let k = bidcad_scene::metres_per_unit(u);
    ([round(o.x * k), round(o.y * k), round(o.z * k)], round(x.y.atan2(x.x).to_degrees()), params.clone())
}

#[test]
fn people_sit_down_on_seats_and_around_tables() {
    let mut r = Rig::new();
    r.good(room());
    let v = r.good(json!({ "units": "m", "furniture": [
        { "id": "chair", "component": "chair.dining", "at": [0.6, 0.6], "facing": "east" },
        { "id": "bench", "component": "bench.street", "at": [3, 0.5], "facing": "north" },
        { "id": "stool", "component": "stool.bar", "at": [4.5, 1], "facing": "north" },
        { "id": "a", "component": "person.sitting", "on": "chair" },
        { "id": "b", "component": "person.sitting", "on": "bench", "at": [3.4, 0.7] },
        { "id": "c", "component": "person.sitting", "on": "stool" },
        { "id": "t", "component": "table.dining", "center": [2.6, 2.6], "facing": "east" },
        { "id": "seats", "component": "chair.dining", "around": "t", "count": 4 },
        { "id": "guests", "component": "person.sitting", "around": "t", "count": 4, "params": { "bag": "handbag" } },
    ] }));
    assert_eq!(v["advice"], json!([]), "{v:#}");
    // On a chair the person has its place; on a bench where asked, with the knees at its edge.
    let (at, turn, _) = seat_of(&r, "a");
    assert_eq!((at, turn), ([0.6, 0.6, 0.0], -90.0));
    let (at, turn, _) = seat_of(&r, "b");
    assert_eq!((at, turn), ([3.4, 0.57, 0.0], 0.0));
    // A bar stool lifts them.
    let (at, ..) = seat_of(&r, "c");
    assert!(at[2] > 0.1 && at[2] < 0.5 && (at[0] - 4.5).abs() < 1e-3, "{at:?}");
    for i in 1..=4 {
        let (chair, guest) = (seat_of(&r, &format!("seats.{i}")), seat_of(&r, &format!("guests.{i}")));
        assert_eq!((chair.0, chair.1), (guest.0, guest.1));
        assert_eq!(guest.2["bag"], 2.0);
    }
    // On something that is not a seat: on its top, at the edge they face.
    r.good(json!({ "units": "m",
        "slabs": [{ "id": "step", "outline": [[1, 3], [2, 3], [2, 3.8], [1, 3.8]], "thickness": 0.5, "above": 0.5 }],
        "furniture": [{ "id": "d", "component": "person.sitting", "on": "step", "facing": "south" }] }));
    let (at, turn, _) = seat_of(&r, "d");
    assert_eq!((at, turn.abs()), ([1.5, 3.55, 0.05], 180.0));
    // The guests are one entry again, and the same document changes nothing.
    let d = r.read_doc();
    let guests = d["furniture"].as_array().unwrap().iter().find(|f| f["id"] == "guests").unwrap();
    assert_eq!((&guests["around"], &guests["count"]), (&json!("t"), &json!(4)), "{guests}");
    let v = r.good(d);
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
}

#[test]
fn options_of_components_take_words_and_say_which() {
    let mut r = Rig::new();
    r.good(json!({ "units": "m", "furniture": [
        { "id": "p", "component": "person.walking", "at": [0, 0], "facing": 90, "params": { "step": "Passing", "hair": "long", "coat": true, "bag": 1 } },
        { "id": "s", "component": "signal.traffic", "at": [5, 0], "facing": 90, "params": { "light": "amber" } },
    ] }));
    let p = seat_of(&r, "p").2;
    assert_eq!((p["step"], p["hair"], p["coat"], p["bag"], p["build"]), (1.0, 1.0, 1.0, 1.0, 0.0));
    assert_eq!(seat_of(&r, "s").2["light"], 2.0);
    // One option changes, the others stay.
    r.good(json!({ "units": "m", "furniture": [{ "id": "p", "params": { "hair": "cap" } }] }));
    let p = seat_of(&r, "p").2;
    assert_eq!((p["step"], p["hair"]), (1.0, 3.0));
    for (params, path, says) in [
        (json!({ "hair": "blue" }), "furniture[0].params.hair", "short, long, tied, cap"),
        (json!({ "hair": [] }), "furniture[0].params.hair", "number"),
        (json!({ "coat": "long" }), "furniture[0].params.coat", "no, yes"),
        (json!({ "hat": 1 }), "furniture[0].params.hat", "no number `hat`"),
        (json!({ "hair": "x".repeat(5000) }), "furniture[0].params.hair", "number"),
    ] {
        let (at, message) = r.problem(json!({ "furniture": [{ "component": "person", "at": [3, 3], "params": params }] }));
        assert!(at == path && message.contains(says), "{at}: {message}");
    }
    // The command takes them as well, and the library shows them.
    let h = r.make("component", json!({ "id": "signal.pedestrian", "at": [0, 0], "params": { "light": "walk" } }));
    assert!(matches!(r.model(&h).shape, Shape3d::Component { ref params, .. } if params["light"] == 2.0));
    assert!(r.0.execute("component", &json!({ "id": "person", "at": [0, 0], "params": { "hair": "none" } })).is_err());
    let v = r.run("model3d.components", json!({ "group": "street" }));
    let signal = v["components"].as_array().unwrap().iter().find(|c| c["id"] == "signal.traffic").unwrap();
    assert_eq!(signal["choices"]["light"], json!(["off", "red", "amber", "green"]), "{signal}");
    let v = r.run("model3d.help", json!({ "topic": "furniture" }));
    assert!(v["components"]["person"].as_str().unwrap().contains("hair 0 (0 short, 1 long, 2 tied, 3 cap)"), "{}", v["components"]["person"]);
}

#[test]
fn problems_name_the_place_and_the_rest_is_done() {
    let mut r = Rig::new();
    r.good(room());
    for (d, path, says) in [
        (json!({ "wals": [] }), "wals", "has no `wals`"),
        (json!({ "walls": 3 }), "walls", "must be a list"),
        (json!({ "walls": [{ "id": "w", "points": [[0, 0], [5]] }] }), "walls[0].points[1]", "must be"),
        (json!({ "walls": [{ "id": "w", "points": [[0, 0], [5, 0]], "thikness": 1 }] }), "walls[0].thikness", "no field"),
        (json!({ "walls": [{ "id": "w", "points": [[0, 0]] }] }), "walls[0].points", "at least 2"),
        (json!({ "walls": [{ "id": "w", "points": [[9, 0], [9, 3]], "height": -1 }] }), "walls[0].height", "greater than zero"),
        (json!({ "walls": [{ "id": "w", "points": [[9, 0], [9, 3]], "doors": [{ "middle": 9 }] }] }), "walls[0].doors[0]", "past the end"),
        (json!({ "walls": [{ "id": "w2", "points": [[9, 0], [9, 3]], "doors": [{ "width": "wide" }] }] }), "walls[0].doors[0].width", "length"),
        (json!({ "doors": [{ "wall": "nowhere", "middle": 1 }] }), "doors[0].wall", "no wall"),
        (json!({ "windows": [{ "at": [50, 50] }] }), "windows[0].at", "within a metre"),
        (json!({ "rooms": [{ "at": [50, 50] }] }), "rooms[0].at", "join all round"),
        (json!({ "rooms": [{ "id": "x", "at": [2, 2], "floor": "floor.oka" }] }), "rooms[0].floor", "no material"),
        (json!({ "furniture": [{ "component": "soffa", "at": [1, 1] }] }), "furniture[0].component", "no component"),
        (json!({ "furniture": [{ "component": "sofa" }] }), "furniture[0].at", "where"),
        (json!({ "furniture": [{ "component": "sofa", "wall": "north", "along": 50 }] }), "furniture[0].along", "past its end"),
        (json!({ "furniture": [{ "component": "chair.dining", "around": "south" }] }), "", ""),
        (json!({ "stairs": [{ "at": [1, 1], "level": "Attic" }] }), "stairs[0].level", "no level"),
        (json!({ "cameras": [{ "from": [1, 1], "to": [1, 1] }] }), "cameras[0]", "away"),
        (json!({ "lights": [{ "at": [1, 1], "component": "lamp.pendant", "angle": 3 }] }), "lights[0].angle", "no `angle`"),
        (json!({ "sun": { "date": "today" } }), "sun.date", "day"),
        (json!({ "render": { "camera": "nobody" } }), "render.camera", "no camera"),
        (json!({ "objects": [{ "shape": { "type": "box", "size": [1, "x", 1] } }] }), "objects[0].shape.size", "number"),
        (json!({ "furniture": [{ "id": "south", "component": "sofa", "at": [1, 1] }] }), "furniture[0].id", "already"),
    ] {
        if path.is_empty() {
            r.apply(d);
            continue;
        }
        let (mut d, n) = (d, r.models().len());
        d["units"] = json!("m");
        let bad = d.clone();
        let (p, m) = r.problem(d);
        assert_eq!(p, path, "{bad}: {m}");
        assert!(m.contains(says), "{bad}: {m}");
        assert!(r.models().len() <= n + 1, "{bad}");
    }
    // The good entries are done, unless all or nothing was asked for.
    let d = json!({ "units": "m", "walls": [{ "id": "good", "points": [[0, 9], [5, 9]] }, { "id": "bad", "points": [] }] });
    let n = r.models().len();
    let v = r.run("model3d.apply", json!({ "document": d, "allOrNone": true }));
    assert_eq!((v["ok"].as_bool(), v["added"].as_u64(), r.models().len()), (Some(false), Some(0), n));
    let v = r.run("model3d.apply", json!({ "document": d.to_string(), "dryRun": true }));
    assert_eq!((v["added"].as_u64(), r.models().len()), (Some(1), n));
    let v = r.apply(d);
    assert_eq!((v["added"].as_u64(), r.models().len()), (Some(1), n + 1));
}

#[test]
fn hostile_documents_are_refused_in_words() {
    let mut r = Rig::new();
    for (p, says) in [
        (json!({}), "empty"),
        (json!({ "document": 3 }), "JSON object"),
        (json!({ "document": "{\"walls\": [" }), "line 1"),
        (json!({ "document": { "units": "parsec", "walls": [] } }), "units"),
        (json!({ "document": { "units": "m", "walls": vec![json!({}); 20_001] } }), "at most"),
        (json!({ "document": { "units": "m" }, "advice": 3 }), "advice"),
        (json!({ "document": { "units": "m" }, "dryRun": "yes" }), "true or false"),
    ] {
        let m = r.refused("model3d.apply", p);
        assert!(m.contains(says), "{m}");
    }
    let mut deep = json!([1]);
    for _ in 0..100 {
        deep = json!([deep]);
    }
    let huge: Vec<Value> = (0..12_000).map(|i| json!([i, 0])).collect();
    for v in [
        json!(null),
        json!([]),
        json!({}),
        json!("x"),
        json!(-1),
        json!(1e300),
        json!("NaN"),
        json!("1e400"),
        json!([[1e308, 1e308]]),
        deep.clone(),
        json!(huge),
        json!({ "a": deep }),
    ] {
        for list in [
            "levels",
            "materials",
            "walls",
            "doors",
            "windows",
            "openings",
            "stairs",
            "rooms",
            "slabs",
            "roofs",
            "roof",
            "railings",
            "columns",
            "beams",
            "footings",
            "furniture",
            "services",
            "lights",
            "cameras",
            "sun",
            "site",
            "render",
            "objects",
            "remove",
        ] {
            let n = r.models().len();
            let a = r.apply(json!({ "units": "m", list: v }));
            let b = r.apply(json!({ "units": "m", list: [v] }));
            assert_eq!(r.models().len(), n, "{list} {v}");
            for v in [a, b] {
                for p in v["problems"].as_array().unwrap() {
                    assert!(p["path"].as_str().unwrap().starts_with(list), "{list}: {p}");
                }
            }
        }
        for (list, fields) in [
            ("walls", vec!["points", "thickness", "height", "above", "side", "close", "doors", "level", "id", "layer", "color", "info", "parts"]),
            ("rooms", vec!["at", "outline", "holes", "floor", "ceiling", "level"]),
            ("furniture", vec!["component", "at", "center", "wall", "around", "on", "facing", "width", "params", "count"]),
            ("stairs", vec!["at", "facing", "steps", "kind", "width"]),
            ("lights", vec!["at", "target", "kind", "power", "color"]),
            ("cameras", vec!["from", "to", "lens", "fov"]),
        ] {
            for f in fields {
                let a = r.apply(json!({ "units": "m", list: [{ f: v }] }));
                assert!(a["problems"].is_array());
            }
        }
    }
}

#[test]
fn two_entries_with_one_id_are_told() {
    let mut r = Rig::new();
    let said = |v: &Value| v["notes"].as_array().unwrap().iter().filter(|n| n["message"].as_str().unwrap().contains("another entry")).count();
    let slab = json!({ "id": "walk 1", "name": "Pavement", "at": [0, 0, 0], "shape": { "type": "box", "size": [4, 4, 0.15] } });
    let post = json!({ "id": "Walk 1", "component": "signal.pedestrian", "center": [1, 1], "above": 0.15 });
    let v = r.apply(json!({ "units": "m", "objects": [slab.clone()], "furniture": [post.clone()] }));
    assert_eq!((said(&v), &v["notes"][0]["path"]), (1, &json!("objects[0]")), "{v:#}");
    // Alone, or sent again, each of them is well.
    let mut r = Rig::new();
    for d in [json!({ "units": "m", "objects": [slab] }), json!({ "units": "m", "furniture": [post] })] {
        assert_eq!(said(&r.apply(d.clone())) + said(&r.apply(d)), 0);
    }
}

#[test]
fn a_post_with_an_arm_stands_where_its_foot_is() {
    // The pavement ends at y = 1 and x = 1; the arms reach out over the road, and a car is under them.
    let look = |above: f64, post: Value| {
        let mut r = Rig::new();
        let mut post = post;
        post["above"] = json!(above);
        let v = r.apply(json!({
            "units": "m",
            "objects": [{ "id": "kerb", "at": [-3, -3, 0], "shape": { "type": "box", "size": [4, 4, 0.15] } }],
            "furniture": [
                post,
                { "id": "under the lamp", "component": "car", "center": [0, 2.7], "facing": "east" },
                { "id": "under the signal", "component": "car", "center": [3, -1.2], "facing": "north" },
            ],
        }));
        assert_eq!(v["problems"], json!([]), "{v:#}");
        v["advice"].as_array().unwrap().iter().map(|a| a["message"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    for post in [
        json!({ "id": "p", "component": "lamp.street.tall", "center": [0, 1.8], "facing": "north" }),
        json!({ "id": "p", "component": "lamp.street", "center": [0, 1.2], "facing": "north" }),
        json!({ "id": "p", "component": "signal.traffic", "center": [3, 0], "facing": "south", "params": { "mirror": 1 } }),
        json!({ "id": "p", "component": "signal.traffic", "center": [3, 0], "facing": "north" }),
    ] {
        assert_eq!(look(0.15, post.clone()), Vec::<String>::new(), "{post}");
        assert!(look(1.0, post.clone()).iter().any(|t| t.contains("floats 0.85 m")), "{post}");
    }
}

#[test]
fn what_is_too_big_to_be_drawn_is_told() {
    let mut r = Rig::new();
    let mut told = |f: Value| {
        let v = r.apply(json!({ "units": "m", "furniture": [f] }));
        assert_eq!(v["problems"], json!([]), "{v:#}");
        v["advice"].as_array().unwrap().iter().map(|a| a["message"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    let board = |w: f64| json!({ "id": "Side", "component": "picture", "at": [0, 0], "width": w, "height": 60, "above": 0 });
    let t = told(board(101.0));
    assert_eq!(t, ["\"Side\" can't be drawn. Board for a picture: the width must be between 0.05 and 100 m, not 101."]);
    assert!(told(board(30.0)).iter().all(|t| !t.contains("can't be drawn")));
    // Only what this document gives.
    assert_eq!(told(json!({ "id": "c", "component": "car", "at": [200, 0] })), Vec::<String>::new());
}

#[test]
fn advice_a_careful_person_would_give() {
    let mut r = Rig::new();
    r.good(room());
    let mut told = |f: Value, says: &str| {
        let v = r.apply(json!({ "units": "m", "furniture": [f.clone()] }));
        assert_eq!(v["problems"], json!([]), "{v:#}");
        let t: Vec<&str> = v["advice"].as_array().unwrap().iter().map(|a| a["message"].as_str().unwrap()).collect();
        assert!(if says.is_empty() { t.is_empty() } else { t.iter().any(|t| t.contains(says)) }, "{f}: {t:?} does not say {says}");
        r.0.undo().unwrap();
    };
    told(json!({ "id": "a", "component": "sofa", "wall": "south", "along": 2.5 }), "");
    told(json!({ "id": "a", "component": "sofa", "at": [2.5, 0.2], "facing": "north" }), "away from the wall");
    told(json!({ "id": "a", "component": "sofa", "at": [2.5, -0.3], "facing": "north" }), "inside the wall");
    told(json!({ "id": "a", "component": "wardrobe", "at": [2.5, 0.8], "facing": "south" }), "faces the wall");
    told(json!({ "id": "a", "component": "sofa", "at": [0.9, 2], "facing": "east" }), "in the way of \"D1\"");
    told(json!({ "id": "a", "component": "bed.single", "at": [2.5, 1], "facing": "north", "above": 0.5 }), "floats 0.5 m");
    told(json!({ "id": "a", "component": "toilet", "at": [2.5, 2], "facing": "north" }), "needs a wall");
    let mut r = Rig::new();
    let mut d = room();
    d["walls"][3].as_object_mut().unwrap().remove("doors");
    d["furniture"] = json!([
        { "id": "t", "component": "table.dining", "center": [2.5, 2] },
        { "id": "c", "component": "chair.dining", "center": [3.5, 2], "facing": "east" },
        { "id": "s", "component": "sideboard", "center": [2.6, 2.2] },
    ]);
    let v = r.good(d);
    let t = v["advice"].to_string();
    for says in ["has no door", "does not face the table", "same place"] {
        assert!(t.contains(says), "{says}: {v:#}");
    }
    let stair = r.good(json!({ "units": "m", "stairs": [{ "id": "up", "at": [0.2, 0.3], "facing": "north", "height": 2.5, "run": 3 }] }));
    assert!(stair["advice"].to_string().contains("climbs 2.5 m"), "{stair:#}");
    r.0.undo().unwrap();
    assert_eq!(
        r.run("model3d.apply", json!({ "document": { "units": "m", "sun": { "altitude": 30 } }, "advice": "all" }))["advice"]
            .as_array()
            .unwrap()
            .len(),
        v["advice"].as_array().unwrap().len()
    );
}

#[test]
fn help_has_every_topic_and_its_samples_work() {
    let mut r = Rig::new();
    let h = r.run("model3d.help", json!({}));
    for t in h["topics"].as_array().unwrap() {
        let v = r.run("model3d.help", json!({ "topic": t, "schema": true }));
        assert!(!v["text"].as_array().unwrap().is_empty() && v["schema"].is_object(), "{t}");
    }
    assert!(r.refused("model3d.help", json!({ "topic": "wals" })).contains("\"walls\""));
    r.good(json!({ "units": "m", "walls": [{ "id": "w1", "points": [[0, 0], [5, 0], [5, 4], [0, 4]], "close": true }] }));
    for l in ["rooms", "roofs", "furniture", "stairs", "buildings", "texts", "services", "lights", "cameras"] {
        for k in r.run("model3d.help", json!({ "topic": l }))["lists"].as_array().unwrap().clone() {
            if k.get("example").is_some() {
                let v = r.apply(json!({ "units": "m", k["list"].as_str().unwrap(): [k["example"]] }));
                assert_eq!(v["problems"], json!([]), "{k:#} {v:#}");
            }
        }
    }
    // What the help shows for `objects` is what `objects` takes.
    let shapes = r.run("model3d.help", json!({ "topic": "document" }))["shapes"].clone();
    for (t, shape) in shapes.as_object().unwrap() {
        let v = r.apply(json!({ "units": "m", "objects": [{ "id": format!("o-{t}"), "shape": shape, "at": [0, 0, 0] }] }));
        assert_eq!(v["problems"], json!([]), "{t} {v:#}");
    }
    let d = r.read_doc();
    let v = r.good(d);
    assert_eq!((v["added"].as_u64(), v["updated"].as_u64()), (Some(0), Some(0)), "{v:#}");
}

#[test]
fn letters_stand_on_the_wall_that_is_named() {
    let mut r = Rig::new();
    r.good(room());
    // A front of its own: 10 m along X, a quarter of a circle of 6 m to the north, seen from outside.
    r.good(json!({ "units": "m", "walls": [{ "id": "front", "points": [[20, 0], [30, 0, 0.414213562373095], [36, 6]], "height": 5, "thickness": 0.3, "side": "left" }] }));
    let v = r.good(json!({ "units": "m", "texts": [
        { "id": "a", "text": "ON", "wall": "front", "along": 4, "above": 2.4 },
        { "id": "b", "text": "ROUND", "wall": "front", "along": 10.0 + 1.5 * std::f64::consts::PI, "above": 3 },
        { "id": "c", "text": "BACK", "wall": "front", "along": 10.0 + 1.5 * std::f64::consts::PI, "side": "left", "gap": 0.1 },
        { "id": "d", "text": "STREET", "wall": "south" },
        { "id": "e", "text": "HALL", "wall": "south", "room": "living" },
    ] }));
    assert_eq!((&v["advice"], &v["added"]), (&json!([]), &json!(5)), "{v:#}");
    let d = r.read_doc();
    let of = |d: &Value, id: &str| d["texts"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
    let near = |v: &Value, want: f64| (v.as_f64().unwrap_or(0.0) - want).abs() < 2e-3;
    let is = |id: &str, x: f64, y: f64, facing: f64, radius: f64| {
        let t = of(&d, id);
        let turn = (t["facing"].as_f64().unwrap() - facing).rem_euclid(360.0);
        assert!(near(&t["at"][0], x) && near(&t["at"][1], y) && turn.min(360.0 - turn) < 0.1 && near(&t["radius"], radius), "{t}");
    };
    // The wall lies to the right of its path: that is where its outside is.
    is("a", 24.0, -0.3, 270.0, 0.0);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    is("b", 30.0 + 6.3 * s, 6.0 - 6.3 * s, 315.0, 6.3);
    is("c", 30.0 + 5.9 * s, 6.0 - 5.9 * s, 135.0, -5.9);
    let (street, hall) = (of(&d, "d"), of(&d, "e"));
    assert!(near(&street["facing"], 270.0) && near(&hall["facing"], 90.0), "{street} {hall}");
    // Buried in the wall: said, with what to write.
    let v = r.good(json!({ "units": "m", "texts": [{ "id": "a", "at": [24, 0, 2.4] }] }));
    assert!(v["advice"][0]["suggestion"].as_str().unwrap().contains("\"wall\": \"front\""), "{v:#}");
    let v = r.good(json!({ "units": "m", "texts": [{ "id": "a", "wall": "front", "along": 2 }] }));
    assert_eq!(v["advice"], json!([]), "{v:#}");
    for (entry, path) in [
        (json!({ "text": "A", "along": 2 }), "texts[0].wall"),
        (json!({ "text": "A", "wall": "nowhere" }), "texts[0].wall"),
        (json!({ "text": "A", "wall": "front", "along": 99 }), "texts[0].along"),
    ] {
        let v = r.apply(json!({ "units": "m", "texts": [entry.clone()] }));
        assert_eq!(v["problems"][0]["path"], path, "{entry}: {v:#}");
    }
}

#[test]
fn letters_are_written_and_read_back() {
    let mut r = Rig::new();
    r.good(room());
    let v = r.good(json!({ "units": "m", "texts": [
        { "id": "sign", "text": "THE ROOM\nUPSTAIRS", "at": [2.5, -0.075, 2.2], "height": 0.4, "bold": true, "parts": { "front": "brass" } },
        { "id": "round", "text": "ROUND", "at": [9, 0], "facing": "east", "above": 3.5, "align": "left", "radius": 4, "spacing": 1.3, "font": "Liberation Serif" },
    ] }));
    assert_eq!((&v["advice"], &v["added"]), (&json!([]), &json!(2)), "{v:#}");
    let d = r.read_doc();
    let of = |d: &Value, id: &str| d["texts"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
    let sign = of(&d, "sign");
    assert_eq!((&sign["at"], &sign["above"], &sign["level"]), (&json!([2.5, -0.075]), &json!(2.2), &Value::Null), "{sign}");
    assert_eq!((&sign["facing"], &sign["depth"], &sign["font"]), (&json!(270.0), &json!(0.08), &Value::Null), "{sign}");
    let round = of(&d, "round");
    assert_eq!((&round["facing"], &round["level"], &round["above"]), (&json!(0.0), &json!("First"), &json!(0.5)), "{round}");
    assert_eq!((&round["radius"], &round["align"], &round["spacing"]), (&json!(4.0), &json!("left"), &json!(1.3)), "{round}");
    // The letters stand on the outside of the wall, readable from there.
    let (_, m) = r.models().into_iter().find(|(_, m)| m.info.get("id").is_some_and(|i| i == "sign")).unwrap();
    let (lo, hi) = bidcad_pick::outline::box_of(&m);
    let k = bidcad_scene::metres_per_unit(r.0.doc().unwrap());
    assert!((hi.y * k + 0.075).abs() < 1e-6 && (lo.y * k + 0.155).abs() < 1e-6, "{lo:?} {hi:?}");
    assert!(((lo.x + hi.x) * k / 2.0 - 2.5).abs() < 1e-3 && lo.z * k > 2.1 && hi.z * k < 3.3);
    // The same document changes nothing, and one field changes alone.
    let v = r.good(d);
    assert_eq!((&v["added"], &v["updated"]), (&json!(0), &json!(0)), "{v:#}");
    r.good(json!({ "units": "m", "texts": [{ "id": "sign", "text": "CLOSED" }] }));
    let now = of(&r.read_doc(), "sign");
    assert_eq!((&now["text"], &now["bold"], &now["above"]), (&json!("CLOSED"), &json!(true), &json!(2.2)), "{now}");
    r.good(json!({ "units": "m", "texts": [{ "id": "sign", "at": [2.5, -0.075, 1] }] }));
    assert_eq!(of(&r.read_doc(), "sign")["above"], 1.0);
    for (entry, path, says) in [
        (json!({ "at": [0, 0] }), "texts[0]", "text"),
        (json!({ "text": "A" }), "texts[0].at", "point"),
        (json!({ "text": "A", "at": [0, 0], "height": 0 }), "texts[0].height", ""),
        (json!({ "text": "A", "at": [0, 0], "spacing": 99 }), "texts[0]", "spacing"),
        (json!({ "text": "ALL THE WAY ROUND", "at": [0, 0], "radius": 0.5 }), "texts[0]", "circle"),
        (json!({ "text": "x".repeat(2000), "at": [0, 0] }), "texts[0].text", ""),
        (json!({ "text": ["A"], "at": [0, 0] }), "texts[0].text", ""),
    ] {
        let v = r.apply(json!({ "units": "m", "texts": [entry.clone()] }));
        let p = &v["problems"][0];
        assert!(p["path"].as_str().unwrap().starts_with(path) && p["message"].as_str().unwrap().contains(says), "{entry}: {v:#}");
    }
}

#[test]
fn buildings_by_rule_are_written_and_read_back() {
    let mut r = Rig::new();
    let v = r.good(json!({ "units": "m", "buildings": [
        { "id": "plain", "outline": [[0, 0], [24, 0], [24, 18], [0, 18]], "floors": 12, "lit": 0.3, "material": "brick" },
        { "id": "steps", "outline": [[40, 0], [60, 0, 0.414], [68, 8], [68, 30], [40, 30]], "front": "curtain", "bands": "none", "blind": [[40, 15]],
          "tiers": [{ "floors": 6 }, { "height": 68, "inset": 4, "front": "ribbon" }, { "floors": 2, "outline": [[46, 6], [56, 6], [56, 20], [46, 20]] }] },
    ] }));
    assert_eq!((&v["advice"], &v["added"]), (&json!([]), &json!(2)), "{v:#}");
    // One object each.
    assert_eq!(r.models().len(), 2);
    let d = r.read_doc();
    let of = |d: &Value, id: &str| d["buildings"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
    let plain = of(&d, "plain");
    assert_eq!(
        (&plain["floors"], &plain["lit"], &plain["ground"], &plain["tiers"]),
        (&json!(12), &json!(0.3), &json!("shops"), &Value::Null),
        "{plain}"
    );
    assert_eq!(plain["outline"], json!([[0.0, 0.0], [24.0, 0.0], [24.0, 18.0], [0.0, 18.0]]), "{plain}");
    let steps = of(&d, "steps");
    assert_eq!(
        (&steps["tiers"][1]["floors"], &steps["tiers"][1]["inset"], &steps["tiers"][1]["front"], &steps["blind"]),
        (&json!(20), &json!(4.0), &json!("ribbon"), &json!([[40.0, 15.0]])),
        "{steps}"
    );
    assert_eq!(steps["tiers"][2]["outline"][0], json!([46.0, 6.0]), "{steps}");
    let v = r.good(d);
    assert_eq!((&v["added"], &v["updated"]), (&json!(0), &json!(0)), "{v:#}");
    // A height counts the storeys and is met.
    r.good(json!({ "units": "m", "buildings": [{ "id": "plain", "height": 80 }] }));
    let now = of(&r.read_doc(), "plain");
    let (n, h) = (now["floors"].as_f64().unwrap(), now["floorHeight"].as_f64().unwrap());
    assert!(n == 23.0 && (4.5 + (n - 1.0) * h - 80.0).abs() < 0.03, "{now}");
    // New tiers take the place of the old ones, and the rest stays.
    r.good(json!({ "units": "m", "buildings": [{ "id": "steps", "tiers": [{ "floors": 3 }, { "floors": 4, "inset": 2 }] }] }));
    let now = of(&r.read_doc(), "steps");
    assert_eq!((now["tiers"].as_array().unwrap().len(), &now["front"]), (2, &json!("curtain")), "{now}");
    r.good(json!({ "units": "m", "buildings": [{ "id": "steps", "floors": 7 }] }));
    let now = of(&r.read_doc(), "steps");
    assert_eq!((&now["floors"], &now["tiers"]), (&json!(7), &Value::Null), "{now}");
    let (path, says) = r.problem(json!({ "units": "m", "buildings": [{ "outline": [[0, 0], [9, 0], [9, 9], [0, 9]], "tiers": [{ "floors": 2 }, { "floors": 2, "inset": 6 }] }] }));
    assert!(path.starts_with("buildings[0]") && says.contains("tier 2"), "{path}: {says}");
}
