//! The 3D object definitions (ADR-0007).
#![allow(clippy::unwrap_used)]

use bidcad_doc::{Category3d, EntityKind, Model3d, Shape3d};
use bidcad_geom::{Bounds2, Mat3, Vec2, Vec3};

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
