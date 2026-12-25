//! The flight of a film that nobody told where to go: a room upstairs, and the whole building at the end.

use bidcad_geom::Vec3;
use bidcad_scene::tour::{self, FaultKind, Motion, Solids};
use bidcad_scene::{BuildOptions, Scene};
use serde_json::{Value, json};

use crate::model3d::{Rig, close};

const BUILD: &str = "model3d.tour.build";

/// Two storeys with a stair, a terrace and a few trees on a lawn, metres.
const HOUSE: &str = r#"{
    "furniture": [
      {"along": 5.6, "component": "sofa", "id": "sofa", "wall": "g-west"},
      {"center": [3, 5.6], "component": "table.dining", "depth": 2, "facing": "east", "id": "table", "width": 1},
      {"around": "table", "component": "chair.dining", "count": 6, "id": "chairs"},
      {"along": 2.4, "component": "cabinet.base", "id": "base", "wall": "g-north", "width": 1.8},
      {"along": 6, "component": "bed.double", "id": "bed", "level": "Upper floor", "wall": "u-west"},
      {"along": 2.6, "component": "wardrobe", "id": "wardrobe", "level": "Upper floor", "side": "right", "wall": "u-between"},
      {"along": 1.2, "component": "bed.single", "id": "small-bed", "level": "Upper floor", "wall": "u-west"},
      {"center": [-4, 13], "component": "tree", "id": "t1"},
      {"center": [2, 17], "component": "tree", "id": "t2"},
      {"center": [9, 15], "component": "tree", "id": "t3"},
      {"center": [1.0, 9.9], "component": "lounger", "facing": "north", "id": "l1"},
      {"center": [5.0, 9.9], "component": "lounger", "facing": "north", "id": "l2"}
    ],
    "levels": [
      {"elevation": 0, "height": 2.7, "name": "Ground floor"},
      {"elevation": 3, "height": 2.6, "name": "Upper floor"}
    ],
    "roof": {"angle": 28, "id": "roof", "kind": "gable", "level": "Upper floor", "overhang": 0.5},
    "rooms": [
      {"at": [2, 4], "id": "living", "name": "Living room"},
      {"at": [7, 2], "id": "hall", "name": "Hall"},
      {"at": [8, 7], "floor": "tile.grey", "id": "kitchen", "name": "Kitchen"},
      {"at": [2, 2], "id": "main", "level": "Upper floor", "name": "Main bedroom"},
      {"at": [2, 6], "id": "child", "level": "Upper floor", "name": "Child's room"},
      {"at": [7, 1], "floor": "tile.grey", "id": "bath", "level": "Upper floor", "name": "Bathroom"},
      {"at": [7, 6], "id": "landing", "level": "Upper floor", "name": "Landing"}
    ],
    "site": {"north": 90},
    "slabs": [
      {"above": 0, "id": "terrace", "material": "wood.cedar", "name": "Terrace", "outline": [[0.4, 8.1], [5.6, 8.1], [5.6, 11], [0.4, 11]]}
    ],
    "stairs": [
      {"at": [8.9, 0.4], "facing": "north", "id": "stair", "width": 0.95}
    ],
    "sun": {"altitude": 40, "azimuth": 200},
    "units": "m",
    "walls": [
      {"doors": [{"id": "entrance", "middle": 7.2, "width": 1}], "id": "g-south", "points": [[0, 0], [10, 0]], "thickness": 0.2, "windows": [{"height": 1.6, "id": "w-living", "middle": 3, "sill": 0.6, "width": 2.4}]},
      {"id": "g-east", "points": [[10, 0], [10, 8]], "thickness": 0.2},
      {"doors": [{"id": "terrace-door", "kind": "glassSlider", "middle": 7, "width": 2.4}], "id": "g-north", "points": [[10, 8], [0, 8]], "thickness": 0.2, "windows": [{"height": 1, "id": "w-kitchen", "middle": 2.4, "sill": 1.1, "width": 1.2}]},
      {"id": "g-west", "points": [[0, 8], [0, 0]], "thickness": 0.2, "windows": [{"id": "w-west", "middle": 1.8, "width": 1.6}]},
      {"id": "g-spine", "openings": [{"height": 2.2, "id": "to-living", "middle": 3.4, "width": 1.2}], "points": [[6, 0], [6, 8]]},
      {"doors": [{"id": "d-kitchen", "middle": 1, "swing": "left"}], "id": "g-kitchen", "points": [[6, 5.5], [10, 5.5]]},
      {"id": "u-south", "level": "Upper floor", "points": [[0, 0], [10, 0]], "thickness": 0.2, "windows": [{"id": "w-main", "middle": 3, "width": 1.8}, {"height": 0.6, "id": "w-bath", "kind": "awningWindow", "middle": 7.3, "sill": 1.6, "width": 0.8}]},
      {"id": "u-east", "level": "Upper floor", "points": [[10, 0], [10, 8]], "thickness": 0.2, "windows": [{"id": "w-stair", "middle": 6.8, "width": 1.2}]},
      {"id": "u-north", "level": "Upper floor", "points": [[10, 8], [0, 8]], "thickness": 0.2, "windows": [{"id": "w-child", "middle": 7, "width": 1.6}]},
      {"id": "u-west", "level": "Upper floor", "points": [[0, 8], [0, 0]], "thickness": 0.2},
      {"doors": [{"id": "d-main", "middle": 3.3, "swing": "left"}, {"id": "d-child", "middle": 5, "swing": "left"}], "id": "u-spine", "level": "Upper floor", "points": [[6, 0], [6, 8]]},
      {"id": "u-between", "level": "Upper floor", "points": [[0, 4], [6, 4]]},
      {"doors": [{"id": "d-bath", "middle": 0.7, "swing": "left", "width": 0.8}], "id": "u-bath-n", "level": "Upper floor", "points": [[6, 2.6], [8.6, 2.6]]},
      {"id": "u-bath-e", "level": "Upper floor", "points": [[8.6, 2.6], [8.6, 0]]}
    ]
  }"#;

fn two_storeys() -> Rig {
    let mut r = Rig::new();
    let doc: Value = serde_json::from_str(HOUSE).unwrap();
    r.run("model3d.apply", json!({ "document": doc }));
    r
}

/// The film, and what it goes through.
fn filmed(r: &Rig) -> (Scene, Solids, Motion) {
    let d = r.0.doc().unwrap();
    let scene = bidcad_scene::build(d, &BuildOptions::default());
    let solids = Solids::new(d, &scene, None);
    let m = scene.tours[0].motion().unwrap();
    (scene, solids, m)
}

/// Of the picture at a moment: the share of the building, and of what is closer than 1.2 m.
fn shares(m: &Motion, solids: &Solids, (lo, hi): (Vec3, Vec3), time: f64) -> (f64, f64) {
    let q = m.at(time);
    let (f, r) = (q.forward(), q.right());
    let (up, wide) = (r.cross(f), (q.fov / 2.0).tan());
    let (mut own, mut near) = (0, 0);
    for i in 0..24 {
        for j in 0..14 {
            let (x, y) = ((f64::from(i) + 0.5) / 12.0 - 1.0, (f64::from(j) + 0.5) / 7.0 - 1.0);
            let dir = (f + r * (x * wide) + up * (y * wide * 9.0 / 16.0)).normalized();
            let far = solids.free(q.eye, dir, 200.0);
            let p = q.eye + dir * far;
            let e = 0.3;
            own +=
                i32::from(far < 200.0 && p.x > lo.x - e && p.y > lo.y - e && p.z > lo.z + 0.05 && p.x < hi.x + e && p.y < hi.y + e && p.z < hi.z + e);
            near += i32::from(far < 1.2);
        }
    }
    (f64::from(own) / 336.0, f64::from(near) / 336.0)
}

/// Whether all corners of a box are in the picture.
fn holds(m: &Motion, (lo, hi): (Vec3, Vec3), time: f64) -> bool {
    let q = m.at(time);
    let (f, r) = (q.forward(), q.right());
    let (up, wide) = (r.cross(f), (q.fov / 2.0).tan());
    (0..8).all(|i| {
        let v = Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2 & 1]) - q.eye;
        let deep = v.dot(f);
        deep > 0.0 && v.dot(r).abs() < deep * wide && v.dot(up).abs() < deep * wide * 9.0 / 16.0
    })
}

#[test]
fn a_film_of_two_storeys_goes_upstairs_and_ends_with_all_of_the_building() {
    let mut r = two_storeys();
    let v = r.run(BUILD, json!({}));
    close(v["seconds"].as_f64().unwrap(), 30.0);
    assert!(v["shots"].as_u64().unwrap() > 1 && v["storeys"].as_u64() == Some(2), "{v:#}");
    let upstairs = ["Main bedroom", "Child's room", "Landing"];
    assert!(v["rooms"].as_array().unwrap().iter().any(|r| upstairs.contains(&r["room"].as_str().unwrap())), "{v:#}");
    let (scene, solids, m) = filmed(&r);
    close(m.duration(), 30.0);
    // The last picture: all of its walls up to the ridge, and not small.
    let around = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 8.0, tour::building(&scene).unwrap().1.z));
    assert!(holds(&m, around, 30.0) && shares(&m, &solids, around, 30.0).0 >= 0.2, "{:?}", m.at(30.0));
    // Nothing stands before the lens, and no picture is empty.
    let built = v["built"][1].as_f64().unwrap();
    let near: Vec<f64> = (0..).map(|i| built + f64::from(i) * 0.25).take_while(|t| *t < 30.0).map(|t| shares(&m, &solids, around, t).1).collect();
    assert!(near.len() > 50 && near.iter().all(|n| *n < 0.4), "{near:.2?}");
    let faults = tour::review(&m, &solids, &tour::rooms(r.0.doc().unwrap()));
    let bad = faults.iter().filter(|f| matches!(f.kind, FaultKind::FacesWall | FaultKind::TooClose | FaultKind::Nothing | FaultKind::Empty));
    assert_eq!(bad.collect::<Vec<_>>(), Vec::<&tour::Fault>::new());
    assert_eq!(tour::crossings(&m, &solids), []);
}

#[test]
fn a_film_that_is_told_where_to_go_is_one_take() {
    let mut r = two_storeys();
    let v = r.run(BUILD, json!({ "to": "Living room" }));
    assert_eq!((v["shots"].as_u64(), v["rooms"].as_array().unwrap().last().unwrap()["room"].as_str()), (Some(1), Some("Living room")), "{v:#}");
}

/// The ground floor alone, with a roof of its own, and trees and loungers around the terrace.
fn one_storey_with_a_garden() -> Rig {
    let mut doc: Value = serde_json::from_str(HOUSE).unwrap();
    for list in ["furniture", "walls", "rooms", "levels"] {
        doc[list].as_array_mut().unwrap().retain(|v| v["level"] != "Upper floor" && v["name"] != "Upper floor");
    }
    doc.as_object_mut().unwrap().remove("stairs");
    doc["roof"]["level"] = json!("Ground floor");
    for i in 0..12 {
        let (x, y) = (f64::from(i % 6) * 3.0 - 5.0, 13.0 + f64::from(i / 6) * 4.0);
        doc["furniture"].as_array_mut().unwrap().push(json!({ "component": "tree", "id": format!("row-{i}"), "center": [x, y] }));
    }
    let mut r = Rig::new();
    r.run("model3d.apply", json!({ "document": doc }));
    r
}

#[test]
fn a_garden_with_something_in_it_is_a_part_of_the_film() {
    let mut r = one_storey_with_a_garden();
    let v = r.run(BUILD, json!({}));
    let (_, solids, m) = filmed(&r);
    let (out, cut) = (v["indoors"][1].as_f64().unwrap(), m.jumps().first().copied().unwrap_or(30.0));
    assert!(cut > out + 2.0, "{v:#}");
    let around = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 8.0, 3.0));
    assert!(shares(&m, &solids, around, 30.0).0 >= 0.2 && tour::crossings(&m, &solids).is_empty(), "{v:#}");
}
