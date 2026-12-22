//! What is accepted and refused, and how problems are named.

use bidcad_doc::{MAX_SHAPE_DEPTH, Placed3d, Shape3d};
use bidcad_geom::Mat4;
use serde_json::{Value, json};

use super::read::{TYPES, example};
use super::*;

#[test]
fn every_example_reads_and_no_kind_is_missing() {
    for t in TYPES {
        let v = example(t).unwrap();
        let s: Shape3d = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{t}: {e}"));
        // The example has every field of the kind.
        let full = serde_json::to_value(&s).unwrap();
        for k in full.as_object().unwrap().keys() {
            assert!(v.get(k).is_some(), "{t}.{k} is not in the example");
        }
    }
}

#[test]
fn short_forms_read() {
    let m = read(
        &json!({"name": "W", "category": "wall", "shape": {"type": "wall", "path": [[0, 0], [5, 0], [5, 4, 0.2]], "thickness": 0.2, "height": 3,
        "openings": [{"kind": "door", "offset": 1, "width": 0.9, "height": 2.1}]}}),
        &[],
    );
    assert!(m.is_ok(), "{m:?}");
    let b = read(
        &json!({"shape": {"type": "boolean", "op": "subtract", "base": {"type": "box", "size": [2, 2, 2]},
        "tools": [{"shape": {"type": "cylinder", "radius": 0.5, "height": 3}}]}}),
        &[],
    );
    assert!(b.is_ok(), "{b:?}");
    assert!(read(&json!({"shape": {"type": "extrude", "profile": [[0, 0], [1, 0], [1, 1]], "height": 2}}), &[]).is_ok());
    assert!(read(&json!({"shape": {"type": "run", "path": [[0, 0, 3], [1, 0, 3]], "size": 0.1}}), &[]).is_ok());
}

fn problem(v: Value) -> (String, String) {
    let p = read(&v, &[]).unwrap_err().remove(0);
    (p.path, p.message)
}

#[test]
fn problems_name_the_field() {
    for (v, path, says) in [
        (json!({}), "shape", "required"),
        (json!({"shape": {"type": "cube"}}), "shape.type", "one of"),
        (json!({"shape": {"type": "box", "size": [1, "x", 1]}}), "shape.size", "number"),
        (json!({"shape": {"type": "box"}}), "shape.size", "required"),
        (json!({"shape": {"type": "box", "size": [1, 1, 1], "heigth": 2}}), "shape.heigth", "no field"),
        (json!({"shape": {"type": "box", "size": [1, 0, 1]}}), "shape.size.y", "greater than zero"),
        (json!({"colour": 1, "shape": {"type": "sphere", "radius": 1}}), "colour", "no field"),
        (json!({"category": "boat", "shape": {"type": "sphere", "radius": 1}}), "category", "no"),
        (
            json!({"shape": {"type": "wall", "path": [[0, 0], [5, 0]], "thickness": 0.2, "height": 3, "openings": [{"width": 1, "height": 1}, {"width": "x"}]}}),
            "shape.openings[1]",
            "number",
        ),
        (json!({"shape": {"type": "wall", "path": [[0, 0], [5]], "thickness": 0.2, "height": 3}}), "shape.path[1]", "point"),
        (
            json!({"shape": {"type": "boolean", "base": {"type": "box", "size": [1, 1, 1]}, "tools": [{"type": "sphere", "radius": -1}]}}),
            "shape.tools[0].shape.radius",
            "greater than zero",
        ),
        (json!({"shape": {"type": "slab", "profile": [[0, 0], [4, 4], [4, 0], [0, 2]], "thickness": 1}}), "shape.profile.outer", "crosses itself"),
    ] {
        let (p, m) = problem(v.clone());
        assert_eq!(p, path, "{v}: {m}");
        assert!(m.contains(says), "{v}: {m}");
        assert!(crate::is_sentence(&m) || m.starts_with('`'), "{m}");
    }
}

#[test]
fn openings_stay_in_their_wall_and_apart() {
    let wall = |o: Value| {
        read(&json!({"shape": {"type": "wall", "path": [[0, 0], [5, 0], [5, 5]], "thickness": 0.2, "height": 3, "openings": o}}), &[])
            .map_err(|p| p[0].clone())
    };
    let door = |x: f64| json!({"kind": "door", "offset": x, "width": 1, "height": 2});
    assert!(wall(json!([door(0.0), door(1.0), door(5.0)])).is_ok());
    assert!(wall(json!([door(-1.0)])).unwrap_err().message.contains("does not fit"));
    assert!(wall(json!([door(9.5)])).unwrap_err().message.contains("does not fit"));
    assert!(wall(json!([door(4.5)])).unwrap_err().message.contains("corner"));
    let e = wall(json!([door(2.0), door(1.5)])).unwrap_err();
    assert!(e.message.contains("overlaps") && e.path == "shape.openings[1].offset", "{e:?}");
    // A window above a door is fine.
    assert!(wall(json!([door(1.0), {"kind": "fixedWindow", "offset": 1, "width": 1, "height": 0.5, "sill": 2.2}])).is_ok());
    assert!(wall(json!([{"offset": 1, "width": 1, "height": 3.5}])).unwrap_err().message.contains("taller"));
}

#[test]
fn nesting_and_counts_are_capped() {
    let mut s = Shape3d::Sphere { radius: 1.0 };
    for _ in 0..MAX_SHAPE_DEPTH + 2 {
        s = Shape3d::Boolean {
            op: Default::default(),
            base: Box::new(Placed3d { shape: s, placement: Mat4::IDENTITY }),
            tools: vec![Placed3d { shape: Shape3d::Sphere { radius: 1.0 }, placement: Mat4::IDENTITY }],
        };
    }
    assert!(shape(&s).unwrap_err().message.contains("nested"));
    let mut deep = json!({"type": "sphere", "radius": 1});
    for _ in 0..200 {
        deep = json!({"type": "boolean", "base": deep, "tools": [{"type": "sphere", "radius": 1}]});
    }
    assert!(read(&json!({ "shape": deep }), &[]).is_err());
}
