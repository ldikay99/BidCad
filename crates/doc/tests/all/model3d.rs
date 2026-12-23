//! The 3D object definitions (ADR-0007).
#![allow(clippy::unwrap_used)]

use bidcad_doc::{Category3d, EntityKind, Model3d, Opening3d, Shape3d};
use bidcad_geom::{Bounds2, Mat3, Mat4, Vec2, Vec3};

fn box3() -> Model3d {
    Model3d::new("Cabinet", Category3d::Furniture, Shape3d::Box { size: Vec3::new(600.0, 400.0, 900.0) })
}

#[test]
fn a_definition_survives_json() {
    let k = EntityKind::Model3d(Box::new(box3()));
    let text = serde_json::to_string(&k).unwrap();
    assert_eq!(serde_json::from_str::<EntityKind>(&text).unwrap(), k);
}

#[test]
fn an_ai_can_write_a_wall_with_only_the_fields_it_needs() {
    let text = r#"{"name":"North wall","category":"wall","shape":{"type":"wall","path":[{"p":{"x":0,"y":0}},{"p":{"x":5000,"y":0}}],
        "thickness":200,"height":2800,"openings":[{"kind":"window","offset":900,"width":1700,"height":1500,"sill":900}]}}"#;
    let m: Model3d = serde_json::from_str(text).unwrap();
    let Shape3d::Wall { openings, thickness, closed, .. } = &m.shape else { panic!("not a wall") };
    assert_eq!((openings.len(), *thickness, *closed), (1, 200.0, false));
}

#[test]
fn moving_rotating_and_scaling_in_plan_keep_the_object_upright() {
    let mut m = box3();
    m.transform(&Mat3::rotate(std::f64::consts::FRAC_PI_2));
    m.transform(&Mat3::translate(Vec2::new(1000.0, 0.0)));
    m.transform(&Mat3::scale(2.0, 2.0));
    let p = m.placement.apply(Vec3::new(600.0, 0.0, 900.0));
    assert!((p.x - 2000.0).abs() < 1e-6 && (p.y - 1200.0).abs() < 1e-6 && (p.z - 1800.0).abs() < 1e-6, "{p:?}");
}

#[test]
fn the_plan_outline_follows_the_placement() {
    let mut m = box3();
    m.transform(&Mat3::translate(Vec2::new(100.0, 50.0)));
    let mut b = Bounds2::EMPTY;
    for p in EntityKind::Model3d(Box::new(m)).prims() {
        if let bidcad_doc::Prim::Seg(s) = p {
            b = b.union(&s.bounds());
        }
    }
    assert_eq!((b.min, b.max), (Vec2::new(100.0, 50.0), Vec2::new(700.0, 450.0)));
}

/// The rectangle an object covers.
fn covers(shape: serde_json::Value, place: impl Fn(&mut Model3d)) -> Bounds2 {
    let mut m = Model3d::new("", Category3d::Generic, serde_json::from_value(shape).unwrap());
    place(&mut m);
    let mut d = bidcad_doc::Drawing::new_metric();
    let h = d.add(&bidcad_doc::Space::Model, Default::default(), EntityKind::Model3d(Box::new(m))).unwrap();
    bidcad_doc::entity_bounds(&d, d.entity(h).unwrap(), 0)
}

#[test]
fn an_object_measures_by_all_it_covers() {
    let stay = |_: &mut Model3d| {};
    let p = |x: f64, y: f64| serde_json::json!({ "p": { "x": x, "y": y } });
    let v3 = |x: f64, y: f64, z: f64| serde_json::json!({ "x": x, "y": y, "z": z });
    let box3 = serde_json::json!({ "type": "box", "size": v3(2.0, 1.0, 3.0) });
    let far = Mat4::from_mat3(&Mat3::translate(Vec2::new(10.0, 0.0)));
    for (shape, want) in [
        (
            serde_json::json!({ "type": "wall", "path": [p(0.0, 0.0), p(5.0, 0.0), p(5.0, 4.0)], "thickness": 0.2, "height": 3.0 }),
            (0.0, -0.1, 5.1, 4.0),
        ),
        (
            serde_json::json!({ "type": "wall", "path": [p(0.0, 0.0), p(5.0, 0.0)], "thickness": 0.2, "height": 3.0, "side": "right" }),
            (0.0, 0.0, 5.0, 0.2),
        ),
        (serde_json::json!({ "type": "component", "id": "sofa", "params": { "w": 2.0, "d": 0.9, "h": 0.8 } }), (-1.0, 0.0, 1.0, 0.9)),
        (
            serde_json::json!({ "type": "run", "path": [v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 2.0)], "size": { "x": 0.5, "y": 0.3 } }),
            (0.0, -0.25, 4.0, 0.25),
        ),
        (
            serde_json::json!({ "type": "run", "path": [v3(1.0, 1.0, 0.0), v3(1.0, 1.0, 2.0)], "size": { "x": 0.5, "y": 0.0 } }),
            (0.75, 0.75, 1.25, 1.25),
        ),
        (
            serde_json::json!({ "type": "boolean", "op": "union", "base": { "shape": box3, "placement": Mat4::IDENTITY }, "tools": [{ "shape": box3, "placement": far }] }),
            (0.0, 0.0, 12.0, 1.0),
        ),
        (
            serde_json::json!({ "type": "boolean", "op": "subtract", "base": { "shape": box3, "placement": Mat4::IDENTITY }, "tools": [{ "shape": box3, "placement": far }] }),
            (0.0, 0.0, 2.0, 1.0),
        ),
        (
            serde_json::json!({ "type": "roof", "outline": [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 3.0), p(0.0, 3.0)], "kind": "hip", "angle": 0.5, "overhang": 0.5, "thickness": 0.2, "ridge": 0.0 }),
            (-0.5, -0.5, 4.5, 3.5),
        ),
        (serde_json::json!({ "type": "stair", "kind": "uShaped", "width": 1.0, "height": 3.0, "run": 4.0, "steps": 17 }), (0.0, 0.0, 2.0, 3.0)),
    ] {
        let b = covers(shape.clone(), stay);
        let got = [b.min.x, b.min.y, b.max.x, b.max.y];
        assert!(got.iter().zip([want.0, want.1, want.2, want.3]).all(|(a, b)| (a - b).abs() < 1e-9), "{shape}: {got:?}");
    }
    // Lying on its side a box covers its height.
    let b = covers(box3, |m| m.placement = Mat4 { m: [[0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]] });
    assert!((b.width() - 3.0).abs() < 1e-9 && (b.height() - 1.0).abs() < 1e-9, "{b:?}");
}

#[test]
fn a_door_of_an_older_file_is_the_same_and_is_written_the_same() {
    let old = r#"{"kind":"doubleDoor","offset":300.0,"width":1600.0,"height":2100.0,"sill":0.0,"hingeEnd":false,"swingRight":true,"open":0.25,"panels":0,"mark":"D1"}"#;
    let door: Opening3d = serde_json::from_str(old).unwrap();
    assert!(door.each.is_empty() && door.open == 0.25);
    assert_eq!(serde_json::to_string(&door).unwrap(), old);
    // How far each leaf is open is written only where they differ.
    let two = Opening3d { each: vec![1.0, 0.5], ..door };
    let text = serde_json::to_string(&two).unwrap();
    assert!(text.contains(r#""each":[1.0,0.5]"#), "{text}");
    assert_eq!(serde_json::from_str::<Opening3d>(&text).unwrap(), two);
}
