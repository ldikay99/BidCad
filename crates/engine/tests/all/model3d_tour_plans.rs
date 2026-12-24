//! Tours made again with other seconds: a flight keeps where it goes, and a tour of the rooms never hurries.

use bidcad_doc::{EntityKind, Shape3d};
use bidcad_scene::tour::{self, FaultKind, Motion, Solids};
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

/// Six furnished rooms along a corridor, with a door from outside; millimetres.
fn house() -> Rig {
    let mut r = Rig::new();
    let outer =
        r.make("wall", json!({ "points": [[0, 0], [10000, 0], [10000, 10500], [0, 10500]], "close": true, "height": 2700, "thickness": 150 }));
    let mut wall = |points: Value| r.make("wall", json!({ "points": points, "height": 2700, "thickness": 150 }));
    let (south, north) = (wall(json!([[0, 5000], [10000, 5000]])), wall(json!([[0, 6500], [10000, 6500]])));
    for (x, y0, y1) in [(6000, 0, 5000), (5000, 6500, 10500), (7500, 6500, 10500)] {
        wall(json!([[x, y0], [x, y1]]));
    }
    for (w, offset) in [(&south, 2500), (&south, 7500), (&north, 2000), (&north, 6000), (&north, 8500)] {
        r.run("door", json!({ "wall": w, "offset": offset, "width": 900 }));
    }
    // The main door, at the end of the corridor.
    r.run("door", json!({ "wall": outer, "offset": 15300, "width": 950 }));
    // And one from the living room to the garden.
    r.run("door", json!({ "wall": outer, "offset": 3200, "width": 1400 }));
    for (name, [x0, y0, x1, y1]) in [
        ("Living", [0, 0, 6000, 5000]),
        ("Kitchen", [6000, 0, 10000, 5000]),
        ("Corridor", [0, 5000, 10000, 6500]),
        ("Bedroom", [0, 6500, 5000, 10500]),
        ("Bathroom", [5000, 6500, 7500, 10500]),
        ("Store", [7500, 6500, 10000, 10500]),
    ] {
        r.run("floor", json!({ "outline": [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], "thickness": 200, "name": name }));
    }
    for (name, a, b, h) in [
        ("Sofa", [500, 200], [2900, 1100], 800),
        ("Table", [1200, 1900], [2300, 2500], 400),
        ("Shelf", [4700, 300], [5800, 700], 1900),
        ("Counter", [6300, 100], [9900, 700], 900),
        ("Bed", [300, 8300], [2300, 10300], 500),
        ("Basin", [5200, 9900], [6200, 10400], 850),
    ] {
        r.run("box", json!({ "at": a, "to": b, "height": h, "name": name, "category": "furniture" }));
    }
    r
}

fn shape(r: &Rig) -> Shape3d {
    r.models().into_iter().map(|m| m.1.shape).find(|s| matches!(s, Shape3d::Tour { .. })).unwrap()
}

/// What is too fast in the only tour of the drawing.
fn hurry(r: &Rig) -> Vec<(FaultKind, f64, f64)> {
    let d = r.0.doc().unwrap();
    let scene = bidcad_scene::build(d, &bidcad_scene::BuildOptions::default());
    let m = Motion::new(&scene.tours[0].stops, false).unwrap();
    let faults = tour::review(&m, &Solids::new(d, &scene, None), &tour::rooms(d));
    faults.into_iter().filter(|f| matches!(f.kind, FaultKind::TooFast | FaultKind::TurnsFast)).map(|f| (f.kind, f.time, f.amount)).collect()
}

fn names(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|r| r["room"].as_str().unwrap()).collect()
}

/// Saved to a file and opened again.
fn reopened(r: &Rig, change: impl Fn(&mut Shape3d)) -> Rig {
    let bytes = bidcad_io::write(r.0.doc().unwrap(), "a.dxf").unwrap();
    let mut back = bidcad_io::read(&bytes, "a.dxf").unwrap();
    let h = back.model.iter().find(|e| matches!(&e.kind, EntityKind::Model3d(m) if matches!(m.shape, Shape3d::Tour { .. }))).unwrap().handle;
    back.modify_entity(h, |e| {
        if let EntityKind::Model3d(m) = &mut e.kind {
            change(&mut m.shape);
        }
    })
    .unwrap();
    let mut out = Rig::new();
    out.0.open_drawing(back, "a.dxf", None);
    out
}

#[test]
fn a_flight_planned_again_goes_where_it_went() {
    let mut r = house();
    let flight = "model3d.tour.flight";
    let first = r.run(flight, json!({ "through": ["living"], "to": "kitchen", "style": "walk", "seconds": 20 }));
    let rooms = |v: &Value| names(&v["rooms"]).into_iter().map(str::to_string).collect::<Vec<_>>();
    assert_eq!(rooms(&first).last().map(String::as_str), Some("Kitchen"), "{first:#}");
    // Slower, with nothing said again.
    let v = r.run(flight, json!({ "tour": "Flight", "seconds": 30 }));
    close(v["seconds"].as_f64().unwrap(), 30.0);
    assert_eq!((rooms(&v), v["kept"].clone()), (rooms(&first), json!(["through", "to", "style"])), "{}", v["message"]);
    let eyes = |v: &Value| v["stops"].as_array().unwrap().iter().map(|s| s["from"][2].as_f64().unwrap()).fold(0.0, f64::max);
    assert!(eyes(&v) < 2000.0, "it still walks: {}", eyes(&v));
    assert!(v["message"].as_str().unwrap().contains("through living, to kitchen, walk"), "{}", v["message"]);

    // The same in a file that was saved and opened; what is given again replaces the old, and stays from then on.
    let mut b = reopened(&r, |_| ());
    let v = b.run(flight, json!({ "tour": "Flight", "to": "bedroom" }));
    close(v["seconds"].as_f64().unwrap(), 30.0);
    assert!(rooms(&v).contains(&"Living".into()) && rooms(&v).last().map(String::as_str) == Some("Bedroom"), "{}", v["message"]);
    let v = b.run(flight, json!({ "tour": "Flight", "seconds": 24, "through": [], "style": "drone", "to": "outside" }));
    assert_eq!(v["kept"], json!([]));
    assert!(eyes(&v) > 3000.0, "a drone begins high up: {}", eyes(&v));
    let v = b.run(flight, json!({ "tour": "Flight", "seconds": 40 }));
    assert!(v["message"].as_str().unwrap().contains("out again"), "{}", v["message"]);

    // A file from before has no plan: it opens, and its flight is planned as one that is new.
    let mut c = reopened(&r, |s| {
        let mut v = serde_json::to_value(&*s).unwrap();
        v.as_object_mut().unwrap().remove("plan").expect("the plan is in the tour");
        *s = serde_json::from_value(v).unwrap();
    });
    let v = c.run(flight, json!({ "tour": "Flight", "seconds": 25 }));
    assert!(eyes(&v) > 3000.0 && v["message"].as_str().unwrap().contains("out again"), "{}", v["message"]);
}

#[test]
fn the_plan_of_a_flight_that_cannot_be_kept_is_harmless() {
    let mut r = house();
    let flight = "model3d.tour.flight";
    r.run(flight, json!({ "to": "kitchen", "through": [[3000, 2800]], "seconds": 20 }));
    // Its points move with it.
    let h = r.run("model3d.tour.list", json!({}))["tours"][0]["handle"].clone();
    r.run("move", json!({ "handles": [h], "delta": [-200, 100] }));
    r.run("model3d.tour.edit", json!({ "tour": "Flight", "seconds": 26 }));
    let v = r.run(flight, json!({ "tour": h, "lens": 24 }));
    assert_eq!(serde_json::to_value(shape(&r)).unwrap()["plan"], json!({ "through": [[2800.0, 2900.0]], "to": "kitchen", "lens": 24 }));
    close(v["seconds"].as_f64().unwrap(), 26.0);
    assert_eq!(v["kept"], json!(["through", "to"]));
    // A room that is gone is named, and what to do.
    let mut b = reopened(&r, |s| {
        let mut v = serde_json::to_value(&*s).unwrap();
        v["plan"]["to"] = json!("Cellar");
        *s = serde_json::from_value(v).unwrap();
    });
    let says = b.refused(flight, json!({ "tour": "Flight", "seconds": 30 }));
    assert!(says.contains("Cellar") && says.contains("give `to` again"), "{says}");
    b.run(flight, json!({ "tour": "Flight", "to": "bedroom" }));
    // What some other program wrote there.
    for plan in [
        json!(7),
        json!([1]),
        json!({ "to": 5 }),
        json!({ "through": { "a": 1 } }),
        json!({ "style": [], "lens": "x", "height": -1e300, "to": [1e300, 0] }),
    ] {
        let mut b = reopened(&r, |s| {
            let mut v = serde_json::to_value(&*s).unwrap();
            v["plan"] = plan.clone();
            *s = serde_json::from_value(v).unwrap();
        });
        let _ = b.0.execute(flight, &json!({ "tour": "Flight", "seconds": 30 }));
        b.run(
            flight,
            json!({ "tour": "Flight", "from": "outside", "through": [], "to": "kitchen", "style": "drone", "lens": 22, "height": 4600, "lean": 0 }),
        );
    }
    // Another kind of tour in its place forgets it.
    r.run("model3d.tour.orbit", json!({ "tour": "Flight" }));
    assert!(serde_json::to_value(shape(&r)).unwrap().get("plan").is_none());
}

#[test]
fn a_tour_of_the_rooms_in_a_hurry_leaves_out_the_least_interesting_ones() {
    let mut r = house();
    let rooms = "model3d.tour.rooms";
    let all = r.run(rooms, json!({}));
    let calm = all["seconds"].as_f64().unwrap().round();
    assert_eq!((names(&all["visits"]).len(), all["inTime"].as_str()), (6, Some("asked")), "{}", all["message"]);
    assert_eq!(hurry(&r), []);
    let half = (calm * 0.45).round();
    let v = r.run(rooms, json!({ "tour": "Rooms", "seconds": half }));
    assert_eq!(hurry(&r), [], "{}", v["message"]);
    close(v["seconds"].as_f64().unwrap(), half);
    let (seen, left) = (names(&v["visits"]), names(&v["leftOut"]));
    assert_eq!((seen.len() + left.len(), v["inTime"].as_str()), (6, Some("roomsLeftOut")), "{}", v["message"]);
    assert!(seen.contains(&"Living") && left.contains(&"Store") && !left.is_empty(), "{}", v["message"]);
    assert!(v["leftOut"][0]["why"].as_str().unwrap().contains("no time"), "{}", v["leftOut"]);
    let says = v["message"].as_str().unwrap();
    assert!(says.contains("Left out") && says.contains("Store") && says.contains("All of them need"), "{says}");
    // It gets to every room before it ends.
    assert!(v["visits"].as_array().unwrap().iter().all(|x| x["seconds"].as_f64().unwrap() <= half + 0.1), "{}", v["visits"]);
    // With time enough all of them are back.
    let v = r.run(rooms, json!({ "tour": "Rooms", "seconds": calm * 1.5 }));
    assert_eq!((names(&v["visits"]).len(), v["inTime"].as_str()), (6, Some("asked")), "{}", v["message"]);
    close(v["seconds"].as_f64().unwrap(), calm * 1.5);
}

#[test]
fn a_tour_of_the_rooms_that_were_named_takes_the_time_it_needs() {
    let mut r = house();
    let rooms = "model3d.tour.rooms";
    let v = r.run(rooms, json!({ "rooms": ["Store", "Bathroom", "Living"], "seconds": 6 }));
    assert_eq!(hurry(&r), [], "{}", v["message"]);
    let took = v["seconds"].as_f64().unwrap();
    assert_eq!((names(&v["visits"]), v["inTime"].as_str()), (vec!["Store", "Bathroom", "Living"], Some("longer")), "{}", v["message"]);
    let says = v["message"].as_str().unwrap();
    assert!(took > 8.0 && says.contains("6 s are too few"), "{took} {says}");
    // Not more than it needs: a little less is a hurry.
    r.run("model3d.tour.edit", json!({ "seconds": took * 0.85 }));
    assert_ne!(hurry(&r), []);
    // Not even one room can be seen in a second.
    let v = r.run(rooms, json!({ "tour": "Rooms", "seconds": 1 }));
    assert_eq!((hurry(&r), names(&v["visits"]).len(), v["inTime"].as_str()), (vec![], 1, Some("longer")), "{}", v["message"]);
}
