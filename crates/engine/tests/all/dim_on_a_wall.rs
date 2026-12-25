//! A dimension on a wall follows the lines it is attached to in the wall's plane, and its number with it.

use bidcad_engine::Session;
use bidcad_engine::doc::{AssocSnap, Common, DimAssoc, DimKind, Dimension, EntityKind, Handle, Line, Space};
use bidcad_engine::geom::{Plane, Vec3};
use serde_json::json;

const SOUTH: Vec3 = Vec3::new(0.0, -1.0, 0.0);

fn on_wall(p: Vec3) -> Vec3 {
    Plane::tilted(SOUTH).unwrap().own(p)
}

/// A line of 4 up the wall and one along the plan, an upright dimension attached to the first.
fn session() -> (Session, Handle, Handle) {
    let mut s = Session::new();
    let d = s.doc_mut().unwrap();
    let (a, b) = (Vec3::new(20.0, 3.0, 1.0), Vec3::new(20.0, 3.0, 5.0));
    let l = d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a, b })).unwrap();
    let at = |point: &str, snap| DimAssoc { point: point.into(), handle: l, snap };
    let dm = Dimension {
        kind: DimKind::Linear { rotation: std::f64::consts::FRAC_PI_2 },
        defpt: on_wall(Vec3::new(22.0, 3.0, 5.0)),
        text_mid: Vec3::ZERO,
        p13: on_wall(a),
        p14: on_wall(b),
        p15: Vec3::ZERO,
        p16: Vec3::ZERO,
        text: String::new(),
        style: "Standard".into(),
        // What the file said.
        measurement: 4.0,
        text_rotation: 0.0,
        user_text_pos: false,
        block: None,
        overrides: Default::default(),
        assoc: vec![at("p13", AssocSnap::Start), at("p14", AssocSnap::End)],
        marks: Default::default(),
    };
    let h = d.add(&Space::Model, Common { extrusion: SOUTH, ..Common::default() }, EntityKind::Dimension(dm)).unwrap();
    (s, l, h)
}

fn number(s: &Session, h: Handle) -> f64 {
    let d = s.doc().unwrap();
    match &d.entity(h).unwrap().kind {
        EntityKind::Dimension(dm) => bidcad_engine::render::measured_in(d, dm),
        other => panic!("{other:?}"),
    }
}

#[test]
fn it_follows_its_line_up_the_wall() {
    let (mut s, l, h) = session();
    assert!((number(&s, h) - 4.0).abs() < 1e-9);
    // Seen from above the line is a point, moved or not: only its height tells.
    s.execute("move", &json!({ "handles": [l.hex()], "from": [0, 0], "to": [6, 0] })).unwrap();
    assert!((number(&s, h) - 4.0).abs() < 1e-9, "{}", number(&s, h));
    let d = s.doc().unwrap();
    let EntityKind::Dimension(dm) = &d.entity(h).unwrap().kind else { panic!() };
    assert_eq!(dm.assoc.len(), 2, "still attached");
    assert!((dm.p13 - on_wall(Vec3::new(26.0, 3.0, 1.0))).len() < 1e-9, "{:?}", dm.p13);
}

#[test]
fn without_its_line_it_keeps_its_number() {
    let (mut s, l, h) = session();
    s.execute("erase", &json!({ "handles": [l.hex()] })).unwrap();
    assert!((number(&s, h) - 4.0).abs() < 1e-9, "{}", number(&s, h));
}

#[test]
fn the_properties_say_what_it_measures_and_not_what_the_file_said() {
    let (mut s, _, h) = session();
    s.doc_mut()
        .unwrap()
        .modify_entity(h, |e| {
            if let EntityKind::Dimension(dm) = &mut e.kind {
                dm.measurement = 99.0;
            }
        })
        .unwrap();
    let v = s.execute("properties", &json!({ "handles": [h.hex()] })).unwrap();
    let text = v.to_string();
    assert!(text.contains("\"measurement\":4.0") && !text.contains("99"), "{text}");
}
