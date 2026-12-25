//! DIMANGULAR between two lines measures the angle its arc is placed in, always under 180°.

use bidcad_engine::Session;
use bidcad_engine::doc::{DimKind, Dimension, EntityKind};
use serde_json::json;

fn last_dim(s: &Session) -> Dimension {
    match &s.doc().unwrap().model.last().unwrap().kind {
        EntityKind::Dimension(d) => d.clone(),
        other => panic!("not a dimension: {other:?}"),
    }
}

fn value(s: &Session, d: &Dimension) -> String {
    bidcad_engine::render::dimension_in(s.doc().unwrap(), d).value
}

#[test]
fn a_corner_measured_from_outside_is_not_the_reflex_angle() {
    // Two lines that end in a corner, the arc in each of the four angles.
    for (at, want) in [("3,1", "40°"), ("-1,3", "140°"), ("-3,-1", "40°"), ("1,-3", "140°")] {
        let mut s = Session::new();
        s.script("line 0,0 10,0 \nline 0,0 @10<40 \n").unwrap();
        s.cmdline("dimangular").unwrap();
        s.cmdline("5,0").unwrap();
        s.cmdline("3.83022222,3.21393805").unwrap();
        let c: Vec<f64> = at.split(',').map(|x| x.parse().unwrap()).collect();
        let shown = s.preview(bidcad_engine::geom::Vec2::new(c[0], c[1]));
        assert!(shown.iter().any(|e| matches!(&e.kind, EntityKind::Dimension(d) if value(&s, d) == want)), "preview at {at}");
        s.cmdline(at).unwrap();
        let d = last_dim(&s);
        assert_eq!((d.kind, value(&s, &d).as_str()), (DimKind::Angular, want), "at {at}");
    }
}

#[test]
fn the_json_form_and_an_own_text_say_the_same() {
    let mut s = Session::new();
    s.script("line 0,0 10,0 \nline 0,0 0,10 \n").unwrap();
    let hs: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    let r = s.execute("dimangular", &json!({ "lines": hs, "at": [-3, -3] })).unwrap();
    assert_eq!(value(&s, &last_dim(&s)), "90°");
    s.execute("dimedit", &json!({ "handles": [r["handle"]], "mode": "new", "text": "A <> B" })).unwrap();
    let d = last_dim(&s);
    assert!(bidcad_engine::render::dimension_in(s.doc().unwrap(), &d).mtext.contains("A 90° B"));
    // The file says it too.
    let back = bidcad_io::read_dxf(bidcad_io::write_dxf(s.doc().unwrap()).as_bytes()).unwrap();
    let v = match &back.model.last().unwrap().kind {
        EntityKind::Dimension(d) => d.measurement,
        other => panic!("not a dimension: {other:?}"),
    };
    assert!((v - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{v}");
}

#[test]
fn the_grip_of_the_arc_moves_the_arc_and_not_the_line() {
    let mut s = Session::new();
    s.script("line -10,0 10,0 \nline 0,-10 10,10 \n").unwrap();
    let hs: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    s.execute("dimangular", &json!({ "lines": hs, "at": [8, 1] })).unwrap();
    let h = s.doc().unwrap().model.last().unwrap().handle;
    let old = last_dim(&s);
    assert_eq!(value(&s, &old), "63°");
    assert_eq!(s.grips_of(h).unwrap().get(2).copied(), Some(old.p16.xy()));
    s.grip_edit(h, 2, bidcad_engine::geom::Vec2::new(0.0, 6.0), bidcad_engine::grips::GripMode::Stretch).unwrap();
    let new = last_dim(&s);
    assert_eq!(value(&s, &new), "117°", "the arc went over to the angle beside");
    assert_eq!((new.p13, new.p14, new.defpt, new.p15), (old.p13, old.p14, old.defpt, old.p15));
}
