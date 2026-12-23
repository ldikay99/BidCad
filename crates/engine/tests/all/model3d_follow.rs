//! The 3D model follows the plan it was made from: only what changed in the plan changes in it,
//! and what was done by hand stays.

use std::sync::Arc;

use bidcad_doc::{Drawing, EntityKind, Handle, Model3d, OpeningKind, Shape3d};
use bidcad_engine::{EngineError, Input};
use bidcad_geom::{Vec2, Vec3};
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::model3d::{Rig, at, close, near, text};
use crate::model3d_from_plan::{Pen, plan};

const M: f64 = 1000.0;

/// Without what depends on everything else in a room: its lamps and the views of it.
fn plain() -> Value {
    json!({ "cameras": false, "lamps": false })
}

/// The plan of two rooms with its model, in millimetres.
fn built() -> Rig {
    let mut r = plan("metric");
    r.run("model3d.fromPlan", plain());
    r
}

/// The same with everything the plan gives.
fn whole() -> Rig {
    let mut r = plan("metric");
    r.run("model3d.fromPlan", json!({}));
    r
}

fn doc(r: &Rig) -> Arc<Drawing> {
    r.0.state().unwrap().doc.clone()
}

/// The one object whose name starts so.
#[track_caller]
fn named(r: &Rig, name: &str) -> (String, Model3d) {
    let l: Vec<_> = r.models().into_iter().filter(|(_, m)| m.name.starts_with(name)).collect();
    assert_eq!(l.len(), 1, "{name}: {:?}", r.models().iter().map(|(h, m)| (h.hex(), m.name.clone())).collect::<Vec<_>>());
    let (h, m) = l.into_iter().next().unwrap();
    (h.hex(), m)
}

/// The objects of the plan on a layer.
fn drawn(r: &Rig, layer: &str) -> Vec<String> {
    doc(r).model.iter().filter(|e| e.common.layer == layer).map(|e| e.handle.hex()).collect()
}

/// The wall that passes over a point of the plan, metres.
#[track_caller]
fn wall_at(r: &Rig, x: f64, y: f64) -> (String, Model3d) {
    let p = Vec2::new(x * M, y * M);
    let over = |m: &Model3d| {
        let Shape3d::Wall { path, thickness, .. } = &m.shape else { return false };
        // The coping of the roof goes round over all of them.
        if m.name == "Coping" {
            return false;
        }
        let w: Vec<Vec2> = path.iter().map(|v| m.placement.apply(v.p.to3(0.0)).xy()).collect();
        w.windows(2).any(|s| {
            let (a, d) = (s[0], s[1] - s[0]);
            let t = ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0);
            (a + d * t).dist(p) < thickness * 0.6
        })
    };
    let l: Vec<_> = r.models().into_iter().filter(|(_, m)| over(m)).collect();
    assert_eq!(l.len(), 1, "wall at {x},{y}: {:?}", l.iter().map(|x| &x.1.name).collect::<Vec<_>>());
    let (h, m) = l.into_iter().next().unwrap();
    (h.hex(), m)
}

fn openings(m: &Model3d) -> Vec<bidcad_doc::Opening3d> {
    if let Shape3d::Wall { openings, .. } = &m.shape { openings.clone() } else { Vec::new() }
}

/// Nothing is left to do, and doing it leaves no trace.
#[track_caller]
fn quiet(r: &mut Rig) {
    let before = doc(r);
    let v = r.run("model3d.status", json!({}));
    assert_eq!((v["behind"].as_bool(), v["count"].as_u64()), (Some(false), Some(0)), "{v:#}");
    let steps = r.0.state().unwrap().undo.len();
    let v = r.run("model3d.update", json!({}));
    assert_eq!(v["changes"], json!([]), "{v:#}");
    assert!(Arc::ptr_eq(&before, &doc(r)), "{v:#}");
    assert_eq!(r.0.state().unwrap().undo.len(), steps);
}

/// Everything about the model that a new one made of the same plan has as well.
fn look(r: &mut Rig) -> Vec<String> {
    let all: Vec<String> = r.models().iter().map(|(h, _)| h.hex()).collect();
    let v = r.run("model3d.measure", json!({ "handles": all }));
    let round = |v: &Value| (v.as_f64().unwrap_or(0.0) * 100.0).round() as i64;
    let mut l: Vec<String> = v["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let m = r.model(o["handle"].as_str().unwrap());
            let p = |k: &str| o[k].as_array().unwrap().iter().map(round).collect::<Vec<_>>();
            format!("{} {:?} {:?} {:?} {:?}", m.shape.type_name(), m.category, p("min"), p("max"), m.material)
        })
        .collect();
    l.sort();
    l
}

/// The model is the one the plan gives when it is made again.
#[track_caller]
fn as_made_again(r: &mut Rig) {
    let have = look(r);
    let before = doc(r);
    let cameras = r.models().iter().any(|(_, m)| matches!(m.shape, Shape3d::Camera { .. }));
    r.run("model3d.fromPlan", if cameras { json!({}) } else { plain() });
    let again = look(r);
    assert!(!Arc::ptr_eq(&before, &doc(r)));
    r.0.undo().unwrap();
    assert_eq!(have, again);
}

/// STRETCH of the plan alone: its model lies over it, and is taken out of the selection.
fn stretch_plan(r: &mut Rig, a: Vec2, b: Vec2, by: Vec2) {
    let model: Vec<Handle> = r.models().iter().map(|x| x.0).collect();
    let p = Input::Point;
    r.answer("stretch", &[text("C"), p(a), p(b), text("R"), Input::Pick(model), Input::Enter, at(0.0, 0.0), p(by)]);
    assert!(r.0.running.is_none());
}

/// Everything of the plan right of the middle of the small room goes this much farther, metres.
fn longer(r: &mut Rig, by: f64) {
    stretch_plan(r, Vec2::new(7600.0, -1000.0), Vec2::new(13000.0, 5000.0), Vec2::new(by * M, 0.0));
}

#[test]
fn nothing_changes_when_nothing_changed() {
    for units in ["metric", "imperial"] {
        let mut r = plan(units);
        r.run("model3d.fromPlan", json!({ "roof": "gable", "wallHeight": "3 m" }));
        quiet(&mut r);
        // Something that has nothing to do with the plan.
        let h = r.make("box", json!({ "at": [100, 200], "size": [10, 50, 30], "name": "Crate" }));
        quiet(&mut r);
        r.run("model3d.set", json!({ "handles": [h], "patch": { "material": "steel" } }));
        quiet(&mut r);
        // The whole of it as a file: the link is in it.
        let bytes = bidcad_io::write_dxf(r.0.doc().unwrap());
        let back = bidcad_io::read_dxf(bytes.as_bytes()).unwrap();
        assert_eq!(back.scene3d, r.0.doc().unwrap().scene3d, "{units}");
        r.0.state_mut().unwrap().doc = Arc::new(back);
        quiet(&mut r);
    }
}

#[test]
fn a_wall_moves_and_keeps_what_was_done_to_it() {
    let mut r = built();
    let (h, before) = wall_at(&r, 8.22, 2.0);
    let (other, _) = wall_at(&r, 4.0, 4.07);
    r.run("model3d.set", json!({ "handles": [h], "patch": { "material": "brick" } }));
    longer(&mut r, 1.0);
    let v = r.run("model3d.status", json!({}));
    assert!(v["behind"] == true && v["count"].as_u64().unwrap() >= 3 && v["added"] == 0 && v["removed"] == 0, "{v:#}");
    // Only told first.
    let was = doc(&r);
    let told = r.run("model3d.update", json!({ "preview": true }));
    assert!(Arc::ptr_eq(&was, &doc(&r)) && told["preview"] == true, "{told:#}");
    assert_eq!(told["changed"], v["changed"]);
    let done = r.run("model3d.update", json!({}));
    assert_eq!(done["changes"], told["changes"]);
    assert_eq!(done["conflicts"], json!([]), "{done:#}");
    let of = |h: &str| done["changes"].as_array().unwrap().iter().find(|c| c["handle"] == h).unwrap_or_else(|| panic!("{h} in {done:#}")).clone();
    assert_eq!(of(&h)["change"], "changed");
    assert_eq!(of(&h)["what"], json!(["path"]));
    assert!(!of(&other)["sources"].as_array().unwrap().is_empty());
    let after = r.model(&h);
    assert_eq!(after.material, "brick");
    assert_ne!(before.material, "brick");
    close(after.placement.m[0][3] - before.placement.m[0][3], M);
    quiet(&mut r);
    // One step, both ways.
    r.0.undo().unwrap();
    assert!(Arc::ptr_eq(&was, &doc(&r)));
    r.0.redo().unwrap();
    assert_eq!(r.model(&h).material, "brick");
}

#[test]
fn without_changes_by_hand_it_is_the_model_made_again() {
    let mut r = built();
    longer(&mut r, 0.8);
    r.run("model3d.update", json!({}));
    as_made_again(&mut r);
    // Another window, a door less, another name and another bed.
    let mut p = Pen { r: &mut r, k: M };
    p.line("A-WALL", (2.5, 4.0), (2.5, 4.15));
    p.line("A-WALL", (4.0, 4.0), (4.0, 4.15));
    for y in [4.0, 4.075, 4.15] {
        p.line("A-GLAZ", (2.5, y), (4.0, y));
    }
    p.block("A-FURN", "BED SINGLE", 0.9, 1.9, (0.2, 1.5));
    let v = r.run("model3d.update", json!({}));
    assert!(v["added"].as_u64().unwrap() >= 1, "{v:#}");
    as_made_again(&mut r);
    let doors = drawn(&r, "A-DOOR");
    r.run("erase", json!({ "handles": doors }));
    r.run("model3d.update", json!({}));
    as_made_again(&mut r);
    quiet(&mut r);
}

#[test]
fn furniture_moved_by_hand_stays_and_the_rest_follows() {
    let mut r = built();
    let (bed, was) = named(&r, "Double bed");
    let symbol = drawn(&r, "A-FURN");
    // Moved by hand: a change elsewhere does not take it back.
    r.run("move", json!({ "handles": [bed], "delta": [-200, 100] }));
    longer(&mut r, 0.6);
    r.run("model3d.update", json!({}));
    near(r.model(&bed).placement.apply(Vec3::ZERO), {
        let p = was.placement.apply(Vec3::ZERO);
        (p.x - 200.0, p.y + 100.0, p.z)
    });
    // Moved in the plan as well: both are told, and the hand wins.
    r.run("move", json!({ "handles": symbol, "delta": [0, -300] }));
    let v = r.run("model3d.update", json!({}));
    let c = &v["conflicts"][0];
    assert!(c["handle"] == bed.as_str() && c["message"].as_str().unwrap().contains("position") && c["sources"][0] == symbol[0].as_str(), "{v:#}");
    near(r.model(&bed).placement.apply(Vec3::ZERO), {
        let p = was.placement.apply(Vec3::ZERO);
        (p.x - 200.0, p.y + 100.0, p.z)
    });
    // Said once.
    quiet(&mut r);
}

#[test]
fn a_moved_symbol_takes_its_piece_with_its_own_material() {
    let mut r = built();
    let (bed, was) = named(&r, "Double bed");
    r.run("model3d.set", json!({ "handles": [bed], "patch": { "material": "fabric.blue" } }));
    let symbol = drawn(&r, "A-FURN");
    r.run("move", json!({ "handles": symbol, "delta": [-300, -150] }));
    let v = r.run("model3d.update", json!({}));
    assert_eq!((v["changed"].as_u64(), v["added"].as_u64(), v["removed"].as_u64()), (Some(1), Some(0), Some(0)), "{v:#}");
    let now = r.model(&bed);
    assert_eq!(now.material, "fabric.blue");
    let (a, b) = (was.placement.apply(Vec3::ZERO), now.placement.apply(Vec3::ZERO));
    near(b - a, (-300.0, -150.0, 0.0));
}

#[test]
fn what_was_erased_by_hand_stays_erased_until_asked_for() {
    let mut r = built();
    let (bed, was) = named(&r, "Double bed");
    let n = r.models().len();
    r.run("erase", json!({ "handles": [bed] }));
    quiet(&mut r);
    longer(&mut r, 0.5);
    let v = r.run("model3d.update", json!({}));
    assert_eq!((v["erased"].as_u64(), v["added"].as_u64()), (Some(1), Some(0)), "{v:#}");
    assert_eq!(r.models().len(), n - 1);
    // Even when its symbol moves.
    let symbol = drawn(&r, "A-FURN");
    r.run("move", json!({ "handles": symbol, "delta": [-300, 0] }));
    r.run("model3d.update", json!({}));
    assert_eq!(r.models().len(), n - 1);
    let v = r.run("model3d.update", json!({ "restore": true }));
    assert_eq!((v["added"].as_u64(), v["erased"].as_u64()), (Some(1), Some(0)), "{v:#}");
    let (_, now) = named(&r, "Double bed");
    assert_eq!(now.shape, was.shape);
    quiet(&mut r);
}

#[test]
fn what_is_gone_from_the_plan_goes_and_comes_back_as_it_was() {
    let mut r = built();
    let (bed, _) = named(&r, "Double bed");
    let symbol = drawn(&r, "A-FURN");
    r.run("model3d.set", json!({ "handles": [bed], "patch": { "material": "fabric.blue" } }));
    let painted = r.model(&bed);
    let e = doc(&r).entity(Handle::parse_hex(&symbol[0]).unwrap()).unwrap().clone();
    r.0.set_selection(vec![Handle::parse_hex(&bed).unwrap()]);
    r.run("erase", json!({ "handles": symbol }));
    r.0.set_selection(vec![Handle::parse_hex(&bed).unwrap()]);
    let v = r.run("model3d.update", json!({}));
    assert_eq!(v["removed"], 1, "{v:#}");
    assert!(v["conflicts"][0]["message"].as_str().unwrap().contains("changed by hand"), "{v:#}");
    assert!(r.0.selection().is_empty(), "what is gone is not selected");
    assert!(!r.models().iter().any(|(h, _)| h.hex() == bed));
    quiet(&mut r);
    // Drawn again in the same place, with another handle.
    r.0.doc_mut().unwrap().add(&bidcad_doc::Space::Model, e.common.clone(), e.kind.clone()).unwrap();
    let v = r.run("model3d.update", json!({}));
    assert_eq!(v["restored"], 1, "{v:#}");
    assert_eq!(r.model(&bed), painted);
    quiet(&mut r);
}

#[test]
fn what_was_added_by_hand_is_never_touched() {
    let mut r = built();
    let (bed, _) = named(&r, "Double bed");
    let crate_ = r.make("box", json!({ "at": [600, 200], "size": [100, 500, 300], "name": "Crate" }));
    r.run("copy", json!({ "handles": [bed], "delta": [-4000, 0] }));
    let copy = r.models().last().unwrap().clone();
    let own = r.model(&crate_);
    longer(&mut r, 1.0);
    let symbol = drawn(&r, "A-FURN");
    r.run("erase", json!({ "handles": symbol }));
    r.run("model3d.update", json!({}));
    assert_eq!(r.model(&crate_), own);
    assert_eq!(r.model(&copy.0.hex()), copy.1, "a copy is an object by itself");
    assert!(!r.models().iter().any(|(h, _)| h.hex() == bed));
}

#[test]
fn a_part_copied_with_its_model_has_it_already() {
    let mut r = built();
    let (bed, _) = named(&r, "Double bed");
    let mut both = drawn(&r, "A-FURN");
    both.push(bed);
    r.run("copy", json!({ "handles": both, "delta": [-3500, 0] }));
    let n = r.models().len();
    let v = r.run("model3d.update", json!({}));
    assert_eq!((v["added"].as_u64(), v["changed"].as_u64()), (Some(0), Some(0)), "{v:#}");
    assert_eq!(r.models().len(), n);
    quiet(&mut r);
}

#[test]
fn doors_follow_one_by_one() {
    let mut r = built();
    let (inner, was) = wall_at(&r, 5.07, 3.0);
    let door = openings(&was);
    assert_eq!(door.len(), 1);
    // Another height by hand, and a hatch of one's own in the same wall.
    let mut list = serde_json::to_value(&door).unwrap();
    list[0]["height"] = json!(2300.0);
    list.as_array_mut().unwrap().push(json!({ "kind": "hole", "offset": 3000.0, "width": 400.0, "height": 500.0, "sill": 1200.0 }));
    r.run("model3d.set", json!({ "handles": [inner], "patch": { "shape": { "openings": list } } }));
    let by_hand = openings(&r.model(&inner));
    assert_eq!(by_hand.len(), 2);
    // The door goes half a metre up in the plan.
    r.run("stretch", json!({ "window": [[4000, 950], [5160, 2000]], "delta": [0, 500] }));
    let v = r.run("model3d.update", json!({}));
    assert_eq!(v["conflicts"], json!([]), "{v:#}");
    let now = openings(&r.model(&inner));
    assert_eq!(now.len(), 2, "{now:?}");
    let (d, hole) = (&now[0], &now[1]);
    close(d.height, 2300.0);
    let moved = (d.offset - by_hand[0].offset).abs();
    close(moved, 500.0);
    assert_eq!(hole, &by_hand[1]);
    // Taken out by hand, it stays out.
    r.run("model3d.set", json!({ "handles": [inner], "patch": { "shape": { "openings": [hole] } } }));
    longer(&mut r, 0.4);
    r.run("model3d.update", json!({}));
    assert_eq!(openings(&r.model(&inner)), vec![hole.clone()]);
    assert_eq!(hole.kind, OpeningKind::Hole);
    quiet(&mut r);
}

#[test]
fn the_plan_moved_as_a_whole_takes_its_model_along() {
    for with_model in [false, true] {
        let mut r = whole();
        let (h, _) = wall_at(&r, 8.22, 2.0);
        r.run("model3d.set", json!({ "handles": [h], "patch": { "material": "brick", "elevation": 100 } }));
        let own = r.make("box", json!({ "at": [600, 200], "size": [100, 500, 300], "name": "Crate" }));
        let was = r.models();
        let what: Vec<String> =
            doc(&r).model.iter().filter(|e| with_model || !matches!(e.kind, EntityKind::Model3d(_))).map(|e| e.handle.hex()).collect();
        r.run("move", json!({ "handles": what, "delta": [20000, -7000] }));
        let v = r.run("model3d.update", json!({}));
        assert_eq!((v["added"].as_u64(), v["removed"].as_u64()), (Some(0), Some(0)), "{v:#}");
        assert_eq!(v["conflicts"].as_array().unwrap().len(), usize::from(!with_model), "{v:#}");
        for (h, m) in was {
            let now = r.model(&h.hex());
            let by = now.placement.apply(Vec3::ZERO) - m.placement.apply(Vec3::ZERO);
            if h.hex() == own && !with_model {
                near(by, (0.0, 0.0, 0.0));
            } else {
                near(by, (20000.0, -7000.0, 0.0));
            }
            assert_eq!((now.shape, now.material, now.name), (m.shape, m.material, m.name));
        }
        quiet(&mut r);
    }
}

#[test]
fn a_plan_that_lost_its_walls_leaves_the_model() {
    let mut r = built();
    let walls = drawn(&r, "A-WALL");
    r.run("erase", json!({ "handles": walls }));
    let v = r.run("model3d.status", json!({}));
    assert!(v["behind"] == true && v["problem"].as_str().unwrap().contains("no walls"), "{v:#}");
    let v = r.run("model3d.update", json!({ "preview": true }));
    assert!(v["upToDate"] == false && v["message"].as_str().unwrap().contains("left as it is"), "{v:#}");
    let m = r.refused("model3d.update", json!({}));
    assert!(m.contains("no walls"), "{m}");
    // Following does not take it down either, and catches up when they are back.
    r.0.undo().unwrap();
    r.run("model3d.follow", json!({}));
    let was = r.models();
    r.0.log.clear();
    r.run("erase", json!({ "handles": walls }));
    assert!(r.models() == was);
    assert!(r.0.log.iter().any(|l| l.contains("no walls")), "{:?}", r.0.log);
    r.0.undo().unwrap();
    quiet(&mut r);
    longer(&mut r, 0.4);
    assert!(r.models() != was);
    as_made_again(&mut r);
}

#[test]
fn layers_turned_off_are_not_a_change() {
    let mut r = built();
    r.run("layer.set", json!({ "name": "A-FURN", "on": false }));
    r.run("layer.set", json!({ "name": "A-WALL", "frozen": true }));
    quiet(&mut r);
    longer(&mut r, 0.0001);
    r.run("layer.set", json!({ "name": "A-WALL", "frozen": false }));
    let v = r.run("model3d.update", json!({}));
    assert_eq!(v["removed"], 0, "{v:#}");
}

#[test]
fn a_locked_layer_is_left_and_said() {
    let mut r = built();
    let (h, was) = wall_at(&r, 8.22, 2.0);
    r.run("layer.set", json!({ "name": "3D-Walls", "locked": true }));
    longer(&mut r, 1.0);
    let v = r.run("model3d.update", json!({}));
    assert!(
        v["conflicts"].as_array().unwrap().iter().any(|c| c["handle"] == h.as_str() && c["message"].as_str().unwrap().contains("locked")),
        "{v:#}"
    );
    assert_eq!(r.model(&h), was);
    r.run("layer.set", json!({ "name": "3D-Walls", "locked": false }));
    let v = r.run("model3d.update", json!({}));
    assert!(v["changed"].as_u64().unwrap() > 0);
    assert_ne!(r.model(&h), was);
    as_made_again(&mut r);
}

#[test]
fn the_settings_of_the_first_time_are_used_and_can_be_changed() {
    let mut r = plan("metric");
    r.run("model3d.fromPlan", json!({ "wallHeight": 3.2, "roof": "gable", "roofAngle": 25, "furniture": false, "materials": { "wall": "brick" }, "lamps": false, "cameras": false }));
    let n = r.models().len();
    assert!(!r.models().iter().any(|(_, m)| m.name.starts_with("Double bed")));
    let (h, _) = wall_at(&r, 5.07, 3.0);
    r.run("model3d.set", json!({ "handles": [h], "patch": { "material": "concrete" } }));
    longer(&mut r, 1.0);
    r.run("model3d.update", json!({}));
    assert_eq!(r.models().len(), n);
    let height = |r: &Rig, h: &str| if let Shape3d::Wall { height, .. } = r.model(h).shape { height } else { 0.0 };
    close(height(&r, &h), 3200.0);
    // Other settings change what they say and are kept.
    let v = r.run("model3d.update", json!({ "wallHeight": 2.5, "furniture": true }));
    assert!(v["added"].as_u64().unwrap() >= 1, "{v:#}");
    close(height(&r, &h), 2500.0);
    assert_eq!(r.model(&h).material, "concrete");
    assert!(
        r.models().iter().any(
            |(_, m)| matches!(&m.shape, Shape3d::Roof { angle, .. } if (angle.to_degrees() - 25.0).abs() < 1e-6 || (*angle - 25.0).abs() < 1e-6)
        )
    );
    quiet(&mut r);
}

#[test]
fn stretched_with_the_plan_the_model_has_the_change_already() {
    for follow in [false, true] {
        let mut r = built();
        r.run("model3d.follow", json!({ "on": follow }));
        let (h, _) = wall_at(&r, 8.22, 2.0);
        r.run("stretch", json!({ "window": [[7600, -1000], [9000, 5000]], "delta": [700, 0] }));
        assert_eq!(wall_at(&r, 8.92, 2.0).0, h);
        let v = r.run("model3d.update", json!({}));
        assert_eq!((v["added"].as_u64(), v["removed"].as_u64(), &v["conflicts"]), (Some(0), Some(0), &json!([])), "{v:#}");
        quiet(&mut r);
        as_made_again(&mut r);
    }
}

#[test]
fn a_model_from_before_is_taken_over() {
    let mut r = whole();
    let (bed, _) = named(&r, "Double bed");
    let (wall, _) = wall_at(&r, 8.22, 2.0);
    r.run("model3d.set", json!({ "handles": [wall], "patch": { "material": "brick" } }));
    r.run("move", json!({ "handles": [bed], "delta": [-100, 0] }));
    r.0.doc_mut().unwrap().scene3d.from_plan = None;
    let v = r.run("model3d.status", json!({}));
    assert_eq!((v["model"].as_bool(), v["known"].as_bool()), (Some(true), Some(false)), "{v:#}");
    let was = r.models();
    let v = r.run("model3d.update", json!({}));
    assert_eq!((v["added"].as_u64(), v["changed"].as_u64(), v["removed"].as_u64()), (Some(0), Some(0), Some(0)), "{v:#}");
    let about = |h: &str| v["conflicts"].as_array().unwrap().iter().any(|c| c["handle"] == h);
    assert!(about(&bed) && about(&wall), "{v:#}");
    assert_eq!(r.models(), was);
    quiet(&mut r);
    // From here on it follows.
    longer(&mut r, 1.0);
    r.run("model3d.update", json!({}));
    let (_, now) = wall_at(&r, 9.22, 2.0);
    assert_eq!(now.material, "brick");
    // Without any model there is nothing to update.
    let mut none = plan("metric");
    assert!(none.refused("model3d.update", json!({})).contains("run 3D from Plan first"));
    assert!(none.refused("model3d.follow", json!({})).contains("run 3D from Plan first"));
    assert_eq!(none.run("model3d.status", json!({}))["model"], false);
}

/// How a plant grows follows from where it was drawn: nobody decides it, so nobody is asked.
#[test]
fn a_tree_that_moves_is_the_same_tree() {
    let grown = |m: &Model3d| if let Shape3d::Component { params, .. } = &m.shape { params["seed"] } else { panic!("{m:?}") };
    let sketch = || {
        let mut r = plan("metric");
        r.run("layer.new", json!({ "name": "L-PLNT-TREE", "current": true }));
        r.run("circle", json!({ "center": [14000, 2000], "radius": 1500 }));
        r.run("model3d.fromPlan", plain());
        r
    };
    let mut r = sketch();
    let ring = drawn(&r, "L-PLNT-TREE");
    let (h, was) = named(&r, "Broadleaf tree");
    r.run("move", json!({ "handles": ring, "delta": [-1700, 900] }));
    let v = r.run("model3d.update", json!({}));
    assert_eq!((&v["conflicts"], &v["changes"][0]["what"], v["changed"].as_u64()), (&json!([]), &json!(["position"]), Some(1)), "{v:#}");
    let now = r.model(&h);
    assert_eq!((grown(&now), &now.shape), (grown(&was), &was.shape));
    assert!((now.origin().x - was.origin().x + 1700.0).abs() < 1e-6, "{now:?}");
    quiet(&mut r);
    // Made taller by hand: that is kept without a word, and so is how it grows.
    let Shape3d::Component { mut params, .. } = now.shape else { panic!() };
    params.insert("h".into(), 6123.0);
    r.run("model3d.set", json!({ "handles": [h], "patch": { "shape": { "params": params } } }));
    r.run("move", json!({ "handles": ring, "delta": [1100, 0] }));
    let v = r.run("model3d.update", json!({}));
    assert_eq!((&v["conflicts"], v["changed"].as_u64()), (&json!([]), Some(1)), "{v:#}");
    let now = r.model(&h);
    let Shape3d::Component { params, .. } = &now.shape else { panic!() };
    assert_eq!((params["h"], grown(&now)), (6123.0, grown(&was)));
    quiet(&mut r);

    // One that grows in another way than the plan would have it, in a model of before the link and
    // in one of after it, and then goes from the plan.
    let other = |r: &mut Rig| {
        let mut d = (*doc(r)).clone();
        for x in d.model.handles() {
            d.model.modify(x, |e| {
                if let EntityKind::Model3d(m) = &mut e.kind
                    && let Shape3d::Component { params, .. } = &mut m.shape
                    && let Some(s) = params.get_mut("seed")
                {
                    *s = 777.0;
                }
            });
        }
        r.0.state_mut().unwrap().doc = Arc::new(d);
    };
    for before in [true, false] {
        let mut r = sketch();
        other(&mut r);
        if before {
            r.0.doc_mut().unwrap().scene3d.from_plan = None;
        }
        let v = r.run("model3d.update", json!({}));
        let about: Vec<_> = v["conflicts"].as_array().unwrap().iter().filter(|c| !c["handle"].is_null()).collect();
        assert!(about.is_empty(), "{v:#}");
        assert_eq!(grown(&named(&r, "Broadleaf tree").1), 777.0);
        quiet(&mut r);
        let ring = drawn(&r, "L-PLNT-TREE");
        r.run("erase", json!({ "handles": ring }));
        let v = r.run("model3d.update", json!({}));
        assert_eq!((&v["conflicts"], v["removed"].as_u64()), (&json!([]), Some(1)), "{v:#}");
    }
}

/// Lamps nobody drew, how strong they are, and the views of a room are chosen by the recognition:
/// what a person makes of them is no contradiction to the plan.
#[test]
fn what_the_plan_does_not_say_is_not_asked_about() {
    for before in [true, false] {
        let mut r = whole();
        let mut changed = 0;
        for (h, m) in r.models() {
            let patch = match &m.shape {
                Shape3d::Component { id, params } if id.starts_with("lamp.") => {
                    let mut params = params.clone();
                    params.insert("power".into(), 3.21);
                    json!({ "shape": { "params": params } })
                }
                Shape3d::Camera { .. } => json!({ "rotation": 33.0 }),
                _ => continue,
            };
            r.run("model3d.set", json!({ "handles": [h.hex()], "patch": patch }));
            changed += 1;
        }
        assert!(changed > 2);
        if before {
            r.0.doc_mut().unwrap().scene3d.from_plan = None;
        }
        // The room gets longer: other lamps and other views would be right for it.
        let about = |v: &Value| v["conflicts"].as_array().unwrap().iter().filter(|c| !c["handle"].is_null()).cloned().collect::<Vec<_>>();
        let v = r.run("model3d.update", json!({}));
        assert_eq!(about(&v), Vec::<Value>::new(), "{before}");
        longer(&mut r, 1.0);
        let v = r.run("model3d.update", json!({}));
        assert_eq!(about(&v), Vec::<Value>::new(), "{before}");
        let strong =
            r.models().iter().filter(|(_, m)| matches!(&m.shape, Shape3d::Component { params, .. } if params.get("power") == Some(&3.21))).count();
        assert!(strong > 0);
    }
}

/// What is said has a code and its values besides the sentence, for an interface in another
/// language.
#[test]
fn conflicts_and_changes_say_what_they_are_about() {
    let mut r = built();
    let (h, m) = wall_at(&r, 8.22, 2.0);
    r.run("model3d.set", json!({ "handles": [h], "patch": { "shape": { "height": 3111.0 } } }));
    let v = r.run("model3d.update", json!({ "wallHeight": 2.9 }));
    let c = v["conflicts"].as_array().unwrap().iter().find(|c| c["handle"] == *h).unwrap();
    assert_eq!((&c["code"], &c["params"]), (&json!("changed-on-both-sides"), &json!({ "name": m.name, "property": "height" })), "{c:#}");
    for x in v["changes"].as_array().unwrap() {
        let (what, props) = (x["what"].as_array().unwrap(), x["properties"].as_array().unwrap());
        assert_eq!(what.len(), props.len(), "{x:#}");
        assert!(props.iter().all(|p| p["property"].as_str().is_some_and(|k| !k.is_empty())), "{x:#}");
    }
    for c in v["conflicts"].as_array().unwrap() {
        assert!(!c["code"].as_str().unwrap().is_empty() && c["params"].is_object(), "{c:#}");
    }
}

#[test]
fn it_follows_by_itself_in_the_step_of_the_change() {
    let mut r = built();
    r.run("model3d.follow", json!({ "on": true }));
    let (h, _) = wall_at(&r, 8.22, 2.0);
    let before = doc(&r);
    let steps = r.0.state().unwrap().undo.len();
    longer(&mut r, 1.0);
    assert_eq!(r.0.state().unwrap().undo.len(), steps + 1);
    assert_eq!(wall_at(&r, 9.22, 2.0).0, h);
    assert_eq!(r.run("model3d.status", json!({}))["behind"], false);
    let after = doc(&r);
    r.0.undo().unwrap();
    assert!(Arc::ptr_eq(&before, &doc(&r)));
    assert_eq!(r.run("model3d.status", json!({}))["behind"], false);
    r.0.redo().unwrap();
    assert!(Arc::ptr_eq(&after, &doc(&r)));
    quiet(&mut r);
    // The interactive way.
    let symbol = Handle::parse_hex(&drawn(&r, "A-FURN")[0]).unwrap();
    let (bed, was) = named(&r, "Double bed");
    r.answer("move", &[Input::Pick(vec![symbol]), Input::Enter, at(0.0, 0.0), at(-250.0, 50.0)]);
    assert!(r.0.running.is_none());
    near(r.model(&bed).placement.apply(Vec3::ZERO) - was.placement.apply(Vec3::ZERO), (-250.0, 50.0, 0.0));
    r.0.undo().unwrap();
    assert_eq!(r.model(&bed), was);
    // A routine is one step, and the model follows at its end.
    let steps = r.0.state().unwrap().undo.len();
    r.line(&format!(
        "(progn (command \"MOVE\" (handent \"{}\") \"\" \"0,0\" \"-100,0\") (command \"MOVE\" (handent \"{}\") \"\" \"0,0\" \"0,70\"))",
        symbol.hex(),
        symbol.hex()
    ));
    assert_eq!(r.0.state().unwrap().undo.len(), steps + 1);
    near(r.model(&bed).placement.apply(Vec3::ZERO) - was.placement.apply(Vec3::ZERO), (-100.0, 70.0, 0.0));
    r.0.undo().unwrap();
    assert_eq!(r.model(&bed), was);
    // Off: the plan goes ahead by itself.
    r.run("model3d.follow", json!({ "on": false }));
    longer(&mut r, 1.0);
    assert_eq!(r.run("model3d.status", json!({}))["behind"], true);
}

#[test]
fn following_never_touches_what_is_not_of_the_plan() {
    let mut r = built();
    r.run("model3d.follow", json!({}));
    let (bed, _) = named(&r, "Double bed");
    // Work on the model by hand while it follows: nothing is taken back.
    r.run("move", json!({ "handles": [bed], "delta": [-100, 0] }));
    r.run("model3d.set", json!({ "handles": [bed], "patch": { "material": "fabric.blue" } }));
    let was = r.model(&bed);
    r.make("box", json!({ "at": [600, 200], "size": [100, 500, 300], "name": "Crate" }));
    longer(&mut r, 1.0);
    assert_eq!(r.model(&bed), was);
    r.run("erase", json!({ "handles": [bed] }));
    longer(&mut r, 1.0);
    assert!(!r.models().iter().any(|(h, _)| h.hex() == bed));
}

#[test]
fn a_block_changed_in_its_editor_changes_its_piece() {
    let mut r = built();
    r.run("model3d.follow", json!({}));
    let (bed, was) = named(&r, "Double bed");
    r.run("bedit", json!({ "name": "BED DOUBLE" }));
    let inside: Vec<String> = doc(&r).model.iter().map(|e| e.handle.hex()).collect();
    r.run("scale", json!({ "handles": inside, "base": [0, 0], "factor": 1.1 }));
    r.run("bclose", json!({ "save": true }));
    let now = r.model(&bed);
    assert_ne!(now.shape, was.shape);
    r.0.undo().unwrap();
    assert_eq!(r.model(&bed), was);
}

#[test]
fn prompts_of_the_update() {
    let mut r = built();
    let (h, _) = wall_at(&r, 8.22, 2.0);
    longer(&mut r, 1.0);
    let was = doc(&r);
    r.answer("model3d.update", &[text("Preview")]);
    assert!(r.0.running.is_none() && Arc::ptr_eq(&was, &doc(&r)));
    r.line("update3d Update");
    assert!(r.0.running.is_none(), "{}", r.0.prompt_text());
    assert_eq!(wall_at(&r, 9.22, 2.0).0, h);
    r.line("follow3d On");
    assert!(doc(&r).scene3d.from_plan.as_ref().unwrap().follow);
    r.line("follow3d oFf");
    assert!(!doc(&r).scene3d.from_plan.as_ref().unwrap().follow);
}

#[test]
fn wrong_requests_are_refused() {
    let mut r = built();
    for (id, p, says) in [
        ("model3d.update", json!({ "wallHigh": 3 }), "Did you mean `wallHeight`"),
        ("model3d.update", json!({ "roof": "dome" }), "one of"),
        ("model3d.update", json!({ "action": "destroy" }), "update, preview or restore"),
        ("model3d.update", json!({ "preview": 3 }), "preview"),
        ("model3d.follow", json!({ "on": "maybe" }), "true or false"),
        ("model3d.follow", json!({ "off": true }), "no option"),
        ("model3d.status", json!({ "deep": true }), "no option"),
    ] {
        let m = r.refused(id, p.clone());
        assert!(m.contains(says), "{id} {p}: {m}");
    }
    // A model of several plans is updated without settings.
    r.run("model3d.fromPlan", json!({ "keep": true, "roof": "none" }));
    assert!(r.refused("model3d.update", json!({ "roof": "hip" })).contains("several times"));
    quiet(&mut r);
    longer(&mut r, 1.0);
    let v = r.run("model3d.update", json!({}));
    assert!(v["changed"].as_u64().unwrap() > 6, "{v:#}");
    quiet(&mut r);
}

// ---- Storeys ----------------------------------------------------------------------------------

/// The plan of two rooms twice on the sheet, the upper storey 14 m to the right, with the floor
/// levels written on both. Everything added by the upper one has the higher handles.
fn two_storeys() -> Rig {
    let mut r = plan("metric");
    let all: Vec<String> = doc(&r).model.iter().map(|e| e.handle.hex()).collect();
    r.run("copy", json!({ "handles": all, "delta": [14000, 0] }));
    let mut p = Pen { r: &mut r, k: M };
    p.text((3.0, -1.5), "GROUND FLOOR");
    p.text((17.0, -1.5), "LEVEL 2");
    p.text((3.5, 0.6), "+0.00");
    p.text((17.5, 0.6), "+3.20");
    r
}

/// The objects of the storey that begins at about `z` metres, outside things with the lowest.
fn storey(r: &Rig, upper: bool) -> Vec<(Handle, Model3d)> {
    let link = doc(r).scene3d.from_plan.clone().unwrap();
    let on: std::collections::BTreeSet<Handle> = link.made().filter(|m| (m.level == Some(1)) == upper).map(|m| m.handle).collect();
    r.models().into_iter().filter(|(h, _)| on.contains(h)).collect()
}

/// The wall between the rooms of the upper plan goes `by` metres sideways.
fn upper_partition(r: &mut Rig, by: f64) {
    r.run("stretch", json!({ "window": [[18050, -50], [19300, 4050]], "delta": [by * M, 0] }));
}

#[test]
fn a_wall_moved_on_the_upper_plan_changes_only_the_upper_storey() {
    for follow in [false, true] {
        let mut r = two_storeys();
        let v = r.run("model3d.fromPlan", json!({ "follow": follow, "lamps": false }));
        assert_eq!(v["levels"].as_array().unwrap().len(), 2, "{v:#}");
        let (low, high) = (storey(&r, false), storey(&r, true));
        assert!(low.len() > 6 && high.len() > 6, "{} {}", low.len(), high.len());
        let is_partition = |m: &Model3d| matches!(m.shape, Shape3d::Wall { .. }) && (m.placement.apply(Vec3::ZERO).x - 5075.0).abs() < 1.0;
        let walls: Vec<Handle> = [&low, &high].map(|l| l.iter().find(|x| is_partition(&x.1)).unwrap().0).to_vec();
        for (h, m) in walls.iter().zip(["concrete", "brick"]) {
            r.run("model3d.set", json!({ "handles": [h.hex()], "patch": { "material": m } }));
        }
        let (low, link) = (storey(&r, false), doc(&r).scene3d.from_plan.clone().unwrap());
        upper_partition(&mut r, -0.5);
        if !follow {
            let v = r.run("model3d.update", json!({}));
            assert_eq!((v["added"].as_u64(), v["removed"].as_u64(), &v["conflicts"]), (Some(0), Some(0), &json!([])), "{v:#}");
            assert!(v["changed"].as_u64().unwrap() >= 3, "{v:#}");
        }
        assert_eq!(storey(&r, false), low, "the ground floor is as it was");
        // Nor did what is known of it change.
        let now = doc(&r).scene3d.from_plan.clone().unwrap();
        for (a, b) in link.made().zip(now.made()).filter(|x| x.0.level != Some(1)) {
            assert_eq!(a, b);
        }
        let wall = r.model(&walls[1].hex());
        assert_eq!(wall.material, "brick");
        near(wall.placement.apply(Vec3::ZERO) - high.iter().find(|x| x.0 == walls[1]).unwrap().1.placement.apply(Vec3::ZERO), (-500.0, 0.0, 0.0));
        quiet(&mut r);
    }
}

#[test]
fn storeys_have_their_own_level_and_height() {
    let mut r = two_storeys();
    r.run("model3d.fromPlan", json!({}));
    let (low, high) = (storey(&r, false), storey(&r, true));
    let levels = doc(&r).scene3d.levels.clone();
    assert_eq!((levels[1].elevation, levels[0].height), (3200.0, 3200.0));
    let (bed, was) = high.iter().find(|x| x.1.name.starts_with("Double bed")).unwrap().clone();
    r.run("model3d.set", json!({ "handles": [bed.hex()], "patch": { "material": "fabric.blue" } }));
    // Its name is corrected by hand; then the plan says another height.
    let mut l = levels.clone();
    l[1].name = "UPSTAIRS".into();
    r.0.doc_mut().unwrap().scene3d.levels = l;
    let level = *doc(&r).model.iter().find(|e| matches!(&e.kind, EntityKind::Text(t) if t.value == "+3.20")).map(|e| &e.handle).unwrap();
    r.0.doc_mut()
        .unwrap()
        .modify_entity(level, |e| {
            if let EntityKind::Text(t) = &mut e.kind {
                t.value = "+3.60".into();
            }
        })
        .unwrap();
    let v = r.run("model3d.update", json!({}));
    assert_eq!((v["added"].as_u64(), v["removed"].as_u64(), &v["conflicts"]), (Some(0), Some(0), &json!([])), "{v:#}");
    let now = doc(&r).scene3d.levels.clone();
    assert_eq!(now.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["GROUND FLOOR", "UPSTAIRS"]);
    assert_eq!((now[1].elevation, now[0].height), (3600.0, 3600.0));
    let m = r.model(&bed.hex());
    assert_eq!(m.material, "fabric.blue");
    near(m.placement.apply(Vec3::ZERO) - was.placement.apply(Vec3::ZERO), (0.0, 0.0, 400.0));
    // What stands on the ground stays there.
    for (h, was) in low.iter().filter(|x| matches!(x.1.shape, Shape3d::Component { .. }) && x.1.placement.apply(Vec3::ZERO).z < 1.0) {
        assert_eq!(r.model(&h.hex()).placement, was.placement);
    }
    quiet(&mut r);
}

#[test]
fn a_storey_drawn_below_does_not_mix_up_the_others() {
    let mut r = two_storeys();
    r.run("model3d.fromPlan", json!({}));
    let slab = storey(&r, true).into_iter().find(|x| x.1.name.starts_with("Floor slab")).unwrap().0;
    let (wall, _) = storey(&r, true).into_iter().find(|x| matches!(x.1.shape, Shape3d::Wall { .. })).unwrap();
    for h in [slab, wall] {
        r.run("model3d.set", json!({ "handles": [h.hex()], "patch": { "material": "brick" } }));
    }
    let was = r.models();
    // Drawn to the left of the others, so it is the first one that is found.
    let all: Vec<String> = doc(&r)
        .model
        .iter()
        .filter(|e| !matches!(e.kind, EntityKind::Model3d(_)) && bidcad_doc::entity_bounds(&doc(&r), e, 0).max.x < 9000.0)
        .filter(|e| !matches!(&e.kind, EntityKind::Text(t) if t.value.contains("FLOOR") || t.value.contains("+")))
        .map(|e| e.handle.hex())
        .collect();
    r.run("copy", json!({ "handles": all, "delta": [-14000, 0] }));
    let mut p = Pen { r: &mut r, k: M };
    p.text((-11.0, -1.5), "BASEMENT");
    p.text((-10.5, 0.6), "-3.20");
    let v = r.run("model3d.update", json!({}));
    assert_eq!((v["removed"].as_u64(), &v["conflicts"]), (Some(0), &json!([])), "{v:#}");
    assert_eq!(doc(&r).scene3d.levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["BASEMENT", "GROUND FLOOR", "LEVEL 2"]);
    // Every object is on the storey it was on.
    for (h, m) in was {
        let now = r.model(&h.hex());
        assert_eq!(now.material, m.material, "{}", m.name);
        let up = now.placement.apply(Vec3::ZERO).z - m.placement.apply(Vec3::ZERO).z;
        let by = up / 3200.0;
        assert!((by - by.round()).abs() < 1e-9 || up.abs() < 600.0, "{}: {up}", m.name);
        assert!(up.abs() < 600.0, "{} went {up} up", m.name);
    }
    let brick = |r: &Rig| r.models().iter().filter(|x| x.1.material == "brick").map(|x| x.0).collect::<Vec<_>>();
    let mut painted = vec![slab, wall];
    painted.sort_unstable();
    assert_eq!(brick(&r), painted);
    quiet(&mut r);
}

#[test]
fn a_picked_plan_is_the_same_one_when_others_are_drawn() {
    let mut r = two_storeys();
    let v = r.run("model3d.fromPlan", json!({ "plans": [1], "cameras": false }));
    assert_eq!(v["levels"].as_array().unwrap().len(), 1, "{v:#}");
    let was = r.models();
    quiet(&mut r);
    // Another one before it: what was the second is the third now.
    let all: Vec<String> = doc(&r)
        .model
        .iter()
        .filter(|e| !matches!(e.kind, EntityKind::Model3d(_)) && bidcad_doc::entity_bounds(&doc(&r), e, 0).max.x < 9000.0)
        .map(|e| e.handle.hex())
        .collect();
    r.run("copy", json!({ "handles": all, "delta": [-14000, 0] }));
    quiet(&mut r);
    assert_eq!(r.models(), was);
    // And it still follows its own plan.
    upper_partition(&mut r, 0.3);
    let v = r.run("model3d.update", json!({}));
    assert!(v["changed"].as_u64().unwrap() >= 3 && v["added"] == 0 && v["removed"] == 0, "{v:#}");
    quiet(&mut r);
}

#[test]
fn a_damaged_link_never_breaks_the_drawing() {
    let mut r = built();
    let good = r.0.doc().unwrap().scene3d.from_plan.clone().unwrap();
    let bad: Vec<Box<dyn Fn(&mut bidcad_doc::FromPlan3d)>> = vec![
        Box::new(|l| l.runs[0].options = json!("nothing")),
        Box::new(|l| l.runs[0].options = json!({ "wall_height": -1e300, "only": [1, 2, 3] })),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.handle = Handle(0))),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.handle = Handle(u64::MAX))),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.sources = vec![Handle(7); 3])),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.openings = vec![Vec::new(); 50])),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.level = Some(usize::MAX))),
        Box::new(|l| l.runs[0].scene.levels.clear()),
        Box::new(|l| l.runs[0].options = json!({ "plans": { "pick": [usize::MAX, 7] } })),
        Box::new(|l| l.runs[0].options = json!({ "plans": { "areas": [[{ "x": 1e308, "y": -1e308 }, { "x": 0, "y": 0 }]] } })),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.base = None)),
        Box::new(|l| l.runs[0].made.iter_mut().for_each(|m| m.base = Some(Arc::new(Model3d::default())))),
        Box::new(|l| l.runs[0].made.truncate(2)),
        Box::new(|l| {
            let twice = l.runs[0].made.clone();
            l.runs[0].made.extend(twice);
        }),
        Box::new(|l| l.runs = vec![l.runs[0].clone(); 3]),
        Box::new(|l| {
            for m in &mut l.runs[0].made {
                if let Some(b) = m.base.take() {
                    let mut b = (*b).clone();
                    b.placement.m[0][3] = f64::NAN;
                    m.base = Some(Arc::new(b));
                }
            }
        }),
    ];
    for (i, f) in bad.iter().enumerate() {
        let mut l = (*good).clone();
        f(&mut l);
        l.follow = i % 2 == 0;
        r.0.doc_mut().unwrap().scene3d.from_plan = Some(Arc::new(l));
        for (id, p) in [("model3d.status", json!({})), ("model3d.update", json!({ "preview": true })), ("model3d.update", json!({}))] {
            let v = r.0.execute(id, &p);
            assert!(!matches!(v, Err(EngineError::Internal(..))), "{i} {id}: {v:?}");
        }
        longer(&mut r, 0.1);
        let v = r.0.execute("model3d.update", &json!({}));
        assert!(!matches!(v, Err(EngineError::Internal(..))), "{i}: {v:?}");
        assert!(r.models().iter().all(|(_, m)| m.placement.m.iter().flatten().all(|v| v.is_finite())), "{i}");
        r.run("audit", json!({}));
        while r.0.undo().is_ok() && !r.0.state().unwrap().undo.is_empty() && r.0.doc().unwrap().scene3d.from_plan.as_ref() != Some(&good) {}
    }
}

/// One thing somebody does.
#[derive(Clone, Debug)]
enum Deed {
    /// In the plan: a part goes sideways.
    Longer(f64),
    MoveBed(f64, f64),
    MoveDoor(f64),
    NewBed(f64, f64),
    EraseBed,
    MoveAll(f64, f64),
    Name(f64),
    /// By hand in the model, the object by its place in the list.
    Paint(usize, usize),
    Shift(usize, f64, f64),
    Raise(usize, f64),
    Erase(usize),
    Rename(usize),
    Own(f64, f64),
    Update,
}

fn deeds() -> impl Strategy<Value = Vec<Deed>> {
    let d = || (-0.4..0.6f64).prop_map(|v| (v * 100.0).round() / 100.0);
    let one = prop_oneof![
        2 => d().prop_map(Deed::Longer),
        2 => (d(), d()).prop_map(|(x, y)| Deed::MoveBed(x, y)),
        1 => d().prop_map(Deed::MoveDoor),
        1 => (0.0..3.0f64, 0.0..2.0f64).prop_map(|(x, y)| Deed::NewBed(x, y)),
        1 => Just(Deed::EraseBed),
        1 => (d(), d()).prop_map(|(x, y)| Deed::MoveAll(x * 20.0, y * 20.0)),
        1 => (2.0..3.0f64).prop_map(Deed::Name),
        2 => (0..40usize, 0..4usize).prop_map(|(i, m)| Deed::Paint(i, m)),
        2 => (0..40usize, d(), d()).prop_map(|(i, x, y)| Deed::Shift(i, x, y)),
        1 => (0..40usize, 2.0..4.0f64).prop_map(|(i, h)| Deed::Raise(i, h)),
        1 => (0..40usize).prop_map(Deed::Erase),
        1 => (0..40usize).prop_map(Deed::Rename),
        1 => (d(), d()).prop_map(|(x, y)| Deed::Own(x * 5.0, y * 5.0)),
        2 => Just(Deed::Update),
    ];
    proptest::collection::vec(one, 1..9)
}

const PAINTS: [&str; 4] = ["brick", "concrete", "steel", "marble.white"];

/// What somebody did by hand to an object since it was made.
#[derive(Clone, Debug, Default)]
struct Hand {
    material: Option<&'static str>,
    name: Option<String>,
    height: Option<f64>,
    erased: bool,
    own: bool,
}

/// A command for what was drawn last, so that what follows the plan sees it.
fn nudge(r: &mut Rig) {
    let last = doc(r).model.last().unwrap().handle.hex();
    r.run("move", json!({ "handles": [last], "delta": [0, 1] }));
}

fn run_deeds(r: &mut Rig, list: &[Deed]) -> std::collections::BTreeMap<Handle, Hand> {
    let mut hands: std::collections::BTreeMap<Handle, Hand> = std::collections::BTreeMap::new();
    let nth = |r: &Rig, i: usize| {
        let l = r.models();
        l.get(i % l.len().max(1)).cloned()
    };
    let mut wide = 0.0;
    // Where the plan is now.
    let (mut ox, mut oy) = (0.0, 0.0);
    for (n, d) in list.iter().enumerate() {
        match d {
            Deed::Longer(by) => {
                wide += by;
                let edge = (8.0 + wide - by) * M - 400.0 + ox;
                stretch_plan(r, Vec2::new(edge, -9e5), Vec2::new(edge + 5000.0, 9e5), Vec2::new(by * M, 0.0));
            }
            Deed::MoveBed(x, y) => {
                let l = drawn(r, "A-FURN");
                if !l.is_empty() {
                    r.run("move", json!({ "handles": l, "delta": [x * M, y * M] }));
                }
            }
            Deed::MoveDoor(y) => {
                let _ = r.0.execute("stretch", &json!({ "window": [[4000.0 + ox, 950.0 + oy], [5160.0 + ox, 2000.0 + oy]], "delta": [0, y * M] }));
            }
            Deed::NewBed(x, y) => {
                Pen { r, k: M }.block("A-FURN", "BED DOUBLE", 1.6, 2.0, (*x + ox / M, *y + oy / M));
                nudge(r);
            }
            Deed::EraseBed => {
                if let Some(h) = drawn(r, "A-FURN").pop() {
                    r.run("erase", json!({ "handles": [h] }));
                }
            }
            Deed::MoveAll(x, y) => {
                let all: Vec<String> = doc(r).model.iter().filter(|e| !matches!(e.kind, EntityKind::Model3d(_))).map(|e| e.handle.hex()).collect();
                r.run("move", json!({ "handles": all, "delta": [x * M, y * M] }));
                (ox, oy) = (ox + x * M, oy + y * M);
            }
            Deed::Name(x) => {
                Pen { r, k: M }.text((*x + ox / M, 1.0 + oy / M), "DINING");
                nudge(r);
            }
            Deed::Paint(i, m) => {
                if let Some((h, _)) = nth(r, *i)
                    && r.0.execute("model3d.set", &json!({ "handles": [h.hex()], "patch": { "material": PAINTS[*m] } })).is_ok()
                {
                    hands.entry(h).or_default().material = Some(PAINTS[*m]);
                }
            }
            Deed::Shift(i, x, y) => {
                if let Some((h, _)) = nth(r, *i) {
                    r.run("move", json!({ "handles": [h.hex()], "delta": [x * M, y * M] }));
                    hands.entry(h).or_default();
                }
            }
            Deed::Raise(i, to) => {
                if let Some((h, m)) = nth(r, *i)
                    && matches!(m.shape, Shape3d::Wall { .. })
                    && r.0.execute("model3d.set", &json!({ "handles": [h.hex()], "patch": { "shape": { "height": to * M } } })).is_ok()
                {
                    hands.entry(h).or_default().height = Some(to * M);
                }
            }
            Deed::Erase(i) => {
                if let Some((h, _)) = nth(r, *i) {
                    r.run("erase", json!({ "handles": [h.hex()] }));
                    hands.entry(h).or_default().erased = true;
                }
            }
            Deed::Rename(i) => {
                if let Some((h, _)) = nth(r, *i) {
                    let name = format!("Mine {n}");
                    r.run("model3d.set", json!({ "handles": [h.hex()], "patch": { "name": name } }));
                    hands.entry(h).or_default().name = Some(name);
                }
            }
            Deed::Own(x, y) => {
                let h = r.make("box", json!({ "at": [x * M, y * M], "size": [300, 300, 300], "name": format!("Own {n}") }));
                hands.entry(Handle::parse_hex(&h).unwrap()).or_default().own = true;
            }
            Deed::Update => {
                r.run("model3d.update", json!({}));
            }
        }
    }
    hands
}

proptest! {
    #![proptest_config(ProptestConfig { cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(24), ..ProptestConfig::default() })]

    #[test]
    fn twice_changes_nothing_and_what_was_done_by_hand_survives(list in deeds(), follow in proptest::bool::ANY) {
        let mut r = whole();
        if follow {
            r.run("model3d.follow", json!({}));
        }
        let hands = run_deeds(&mut r, &list);
        let own: Vec<(Handle, Model3d)> = r.models().into_iter().filter(|(h, _)| hands.get(h).is_some_and(|x| x.own)).collect();
        let v = r.run("model3d.update", json!({}));
        if follow {
            prop_assert_eq!(&v["changes"], &json!([]), "following left something: {:#}", v);
        }
        let now: std::collections::BTreeMap<Handle, Model3d> = r.models().into_iter().collect();
        for (h, hand) in &hands {
            let Some(m) = now.get(h) else {
                // Erased by hand, or taken out of the plan.
                continue;
            };
            prop_assert!(!hand.erased, "{} came back", h.hex());
            if let Some(p) = hand.material {
                prop_assert_eq!(&m.material, p);
            }
            if let Some(n) = &hand.name {
                prop_assert_eq!(&m.name, n);
            }
            if let (Some(t), Shape3d::Wall { height, .. }) = (hand.height, &m.shape) {
                prop_assert!((height - t).abs() < 1e-6);
            }
        }
        for (h, m) in own {
            prop_assert_eq!(now.get(&h), Some(&m));
        }
        quiet(&mut r);
        // Saved and opened it is as quiet.
        let back = bidcad_io::read_dxf(bidcad_io::write_dxf(r.0.doc().unwrap()).as_bytes()).unwrap();
        r.0.state_mut().unwrap().doc = Arc::new(back);
        quiet(&mut r);
    }

    #[test]
    fn the_same_commands_give_the_same_model(list in deeds()) {
        let make = || {
            let mut r = whole();
            r.run("model3d.follow", json!({}));
            run_deeds(&mut r, &list);
            r
        };
        let (a, b) = (make(), make());
        prop_assert_eq!(a.models(), b.models());
        prop_assert_eq!(&a.0.doc().unwrap().scene3d, &b.0.doc().unwrap().scene3d);
    }

    #[test]
    fn a_plan_changed_alone_gives_the_model_made_again(list in deeds()) {
        let mut r = whole();
        let plan_only: Vec<Deed> = list
            .into_iter()
            .filter(|d| matches!(d, Deed::Longer(_) | Deed::MoveBed(..) | Deed::MoveDoor(_) | Deed::NewBed(..) | Deed::EraseBed | Deed::Name(_) | Deed::Update))
            .collect();
        run_deeds(&mut r, &plan_only);
        r.run("model3d.update", json!({}));
        as_made_again(&mut r);
    }
}
