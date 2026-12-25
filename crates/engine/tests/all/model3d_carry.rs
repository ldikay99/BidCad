//! What goes along when things are moved in space: the corners of walls, what stands on a table, and
//! the symbols of the plan a model was made from.

use bidcad_doc::{EntityKind, Handle, Model3d, Shape3d};
use bidcad_geom::{Vec2, Vec3};
use serde_json::{Value, json};

use crate::model3d::{Rig, close, near};
use crate::model3d_from_plan::plan;

/// Where the middle line of a wall begins and ends.
fn ends(r: &Rig, h: &str) -> [(f64, f64); 2] {
    let m = r.model(h);
    let Shape3d::Wall { path, .. } = &m.shape else { panic!("no wall") };
    let at = |p: Vec2| {
        let q = m.placement.apply(p.to3(0.0));
        ((q.x * 1e6).round() / 1e6 + 0.0, (q.y * 1e6).round() / 1e6 + 0.0)
    };
    [at(path[0].p), at(path[path.len() - 1].p)]
}

fn wall(r: &mut Rig, a: (f64, f64), b: (f64, f64)) -> String {
    r.make("wall", json!({ "points": [[a.0, a.1], [b.0, b.1]], "thickness": 200, "height": 2700 }))
}

fn mv(r: &mut Rig, h: &str, by: [f64; 3]) -> Value {
    r.run("3dmove", json!({ "handles": [h], "by": by, "along": true }))
}

#[test]
fn a_wall_that_moves_keeps_its_corners() {
    let mut r = Rig::new();
    let south = wall(&mut r, (0.0, 0.0), (5000.0, 0.0));
    let east = wall(&mut r, (5000.0, 0.0), (5000.0, 4000.0));
    let north = wall(&mut r, (5000.0, 4000.0), (0.0, 4000.0));
    // It meets the east wall between its corners.
    let middle = wall(&mut r, (0.0, 2000.0), (5000.0, 2000.0));
    let far = wall(&mut r, (0.0, 9000.0), (5000.0, 9000.0));
    let door = r.run("door", json!({ "wall": south, "offset": 1000, "width": 900 }));
    assert_eq!(door["wall"], south.as_str());
    let v = mv(&mut r, &east, [700.0, 0.0, 0.0]);
    assert_eq!((v["handles"].clone(), v["along"].as_array().unwrap().len()), (json!([east]), 3));
    assert_eq!(ends(&r, &south), [(0.0, 0.0), (5700.0, 0.0)]);
    assert_eq!(ends(&r, &north), [(5700.0, 4000.0), (0.0, 4000.0)]);
    assert_eq!(ends(&r, &middle), [(0.0, 2000.0), (5700.0, 2000.0)]);
    assert_eq!(ends(&r, &far), [(0.0, 9000.0), (5000.0, 9000.0)]);
    let Shape3d::Wall { openings, .. } = r.model(&south).shape else { panic!() };
    close(openings[0].offset, 1000.0);
    // Along itself it takes the corners, and leaves what only meets it.
    mv(&mut r, &east, [0.0, 300.0, 0.0]);
    assert_eq!((ends(&r, &south)[1], ends(&r, &middle)[1]), ((5700.0, 300.0), (5700.0, 2000.0)));
    // One step each.
    r.0.undo().unwrap();
    r.0.undo().unwrap();
    assert_eq!((ends(&r, &east)[0], ends(&r, &south)[1]), ((5000.0, 0.0), (5000.0, 0.0)));
    // Without being asked, and for somebody who takes a copy, it goes alone.
    r.run("3dmove", json!({ "handles": [east], "by": [700, 0, 0] }));
    assert_eq!(ends(&r, &south)[1], (5000.0, 0.0));
    r.0.undo().unwrap();
    // A wall cannot become shorter than its door.
    let why = r.refused("3dmove", json!({ "handles": [east], "by": [-4300, 0, 0], "along": true }));
    assert!(why.contains("too short for its doors and windows"), "{why}");
}

#[test]
fn what_stands_on_a_table_goes_along() {
    let mut r = Rig::new();
    let table = r.make("box", json!({ "at": [0, 0], "to": [1600, 800], "height": 750 }));
    let vase = r.make("cylinder", json!({ "at": [800, 400, 750], "radius": 80, "height": 300 }));
    let flower = r.make("box", json!({ "at": [780, 380, 1050], "to": [820, 420], "height": 200 }));
    let beside = r.make("box", json!({ "at": [3000, 0], "to": [3400, 400], "height": 750 }));
    let was: Vec<_> = [&table, &vase, &flower, &beside].map(|h| r.box_of(h).0).to_vec();
    mv(&mut r, &table, [500.0, -200.0, 0.0]);
    for (h, w, by) in [(&table, was[0], 500.0), (&vase, was[1], 500.0), (&flower, was[2], 500.0), (&beside, was[3], 0.0)] {
        let now = r.box_of(h).0;
        assert!((now.x - w.x - by).abs() < 1e-6 && (now.z - w.z).abs() < 1e-6, "{h} {now:?} {w:?}");
    }
    // Turned about its middle, so does what is on it.
    r.run("3drotate", json!({ "handles": [table], "angle": 90, "along": true }));
    assert!((r.box_of(&table).0 - Vec3::new(900.0, -600.0, 0.0)).len() < 1.0, "{:?}", r.box_of(&table));
    // The vase alone goes alone.
    let t = r.box_of(&table).0;
    mv(&mut r, &vase, [0.0, 0.0, 100.0]);
    near(r.box_of(&table).0, (t.x, t.y, t.z));
}

fn drawn(r: &Rig, layer: &str) -> Vec<Handle> {
    r.0.doc().unwrap().model.iter().filter(|e| e.common.layer == layer).map(|e| e.handle).collect()
}

fn named(r: &Rig, name: &str) -> (String, Model3d) {
    r.models().into_iter().find(|(_, m)| m.name.starts_with(name)).map(|(h, m)| (h.hex(), m)).unwrap()
}

/// Nothing is left to do for the plan.
#[track_caller]
fn in_step(r: &mut Rig) {
    let v = r.run("model3d.status", json!({}));
    let w = r.run("model3d.update", json!({}));
    assert_eq!((v["behind"].as_bool(), v["count"].as_u64()), (Some(false), Some(0)), "{v:#} {w:#}");
    assert_eq!((&w["changes"], &w["conflicts"]), (&json!([]), &json!([])), "{w:#}");
}

#[test]
fn a_bed_moved_in_space_is_moved_in_the_plan() {
    for follow in [false, true] {
        let mut r = plan("metric");
        r.run("model3d.fromPlan", json!({ "cameras": false, "lamps": false }));
        r.run("model3d.follow", json!({ "on": follow }));
        let (bed, was) = named(&r, "Double bed");
        let symbol = drawn(&r, "A-FURN")[0];
        let at = |r: &Rig| match &r.0.doc().unwrap().entity(symbol).unwrap().kind {
            EntityKind::Insert(i) => (i.insert.xy(), i.rotation),
            _ => panic!(),
        };
        let (p, _) = at(&r);
        let steps = r.0.state().unwrap().undo.len();
        mv(&mut r, &bed, [-250.0, 100.0, 0.0]);
        assert_eq!(r.0.state().unwrap().undo.len(), steps + 1);
        assert!((at(&r).0 - p - Vec2::new(-250.0, 100.0)).len() < 1e-6);
        in_step(&mut r);
        // Turned as well, and up is not of the plan.
        r.run("3drotate", json!({ "handles": [bed], "angle": 90, "along": true }));
        assert!((at(&r).1 - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{:?}", at(&r));
        in_step(&mut r);
        mv(&mut r, &bed, [0.0, 0.0, 50.0]);
        in_step(&mut r);
        // Now the other way round: the bed goes with its symbol, and is as high as the hand put it.
        let before = r.model(&bed).placement.apply(Vec3::ZERO);
        r.run("move", json!({ "handles": [symbol.hex()], "delta": [100, 0] }));
        let v = r.run("model3d.update", json!({}));
        assert_eq!(v["conflicts"], json!([]), "{v:#}");
        near(r.model(&bed).placement.apply(Vec3::ZERO) - before, (100.0, 0.0, 0.0));
        for _ in 0..3 {
            r.0.undo().unwrap();
        }
        r.0.undo().unwrap();
        if !follow {
            r.0.undo().unwrap();
        }
        assert_eq!((r.model(&bed), at(&r).0), (was, p));
    }
}

#[test]
fn a_wall_moved_in_space_is_moved_in_the_plan() {
    for follow in [false, true] {
        wall_in_the_plan(follow);
    }
}

fn wall_in_the_plan(follow: bool) {
    let mut r = plan("metric");
    r.run("model3d.fromPlan", json!({ "cameras": false, "lamps": false }));
    r.run("model3d.follow", json!({ "on": follow }));
    // The wall between the rooms, with its door.
    let over = |m: &Model3d| {
        let Shape3d::Wall { path, .. } = &m.shape else { return false };
        path.len() == 2 && path.iter().all(|v| (m.placement.apply(v.p.to3(0.0)).x - 5075.0).abs() < 80.0)
    };
    let h = r.models().into_iter().find(|(_, m)| over(m)).unwrap().0.hex();
    let door = drawn(&r, "A-DOOR");
    let x = |r: &Rig, h: Handle| match &r.0.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Line(l) => l.a.x,
        EntityKind::Arc(a) => a.center.x,
        _ => panic!(),
    };
    let was: Vec<f64> = door.iter().map(|h| x(&r, *h)).collect();
    mv(&mut r, &h, [400.0, 0.0, 0.0]);
    let now: Vec<f64> = door.iter().zip(&was).map(|(h, w)| (x(&r, *h) - w).round()).collect();
    assert_eq!(now, [0.0, 0.0, 400.0, 400.0], "its door goes with it, the entrance stays");
    let there = ends(&r, &h);
    if !follow {
        // Only the rooms beside it have another shape now, and get it with the next update.
        let v = r.run("model3d.update", json!({}));
        let names: Vec<&str> = v["changes"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert!(names.len() == 4 && names.iter().all(|n| n.starts_with("Floor") || n.starts_with("Ceiling")), "{names:?}");
    }
    in_step(&mut r);
    assert_eq!(ends(&r, &h), there, "nothing puts it back");
    if !follow {
        r.0.undo().unwrap();
    }
    r.0.undo().unwrap();
    // The east wall takes the corners of the house along.
    let over = |m: &Model3d| {
        let Shape3d::Wall { path, .. } = &m.shape else { return false };
        path.len() == 2 && m.name != "Coping" && path.iter().all(|v| (m.placement.apply(v.p.to3(0.0)).x - 8225.0).abs() < 80.0)
    };
    if let Some((h, _)) = r.models().into_iter().find(|(_, m)| over(m)) {
        mv(&mut r, &h.hex(), [500.0, 0.0, 0.0]);
        let v = r.run("model3d.status", json!({}));
        let walls = v["changes"].as_array().into_iter().flatten().filter(|c| c["name"].as_str().is_some_and(|n| n.contains("all"))).count();
        assert_eq!(walls, 0, "{v:#}");
    }
}
