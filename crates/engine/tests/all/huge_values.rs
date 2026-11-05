//! Huge values (QA1-023): `circle 0,0 1e308` and `line 0,0 1e308,1e308` were accepted, after
//! which Zoom Extents never moved the view again. Objects beyond the safe coordinate range
//! (±1e12 drawing units) are refused with a clear message; the extents and every view stay
//! finite whatever the drawing holds.

use bidcad_engine::Session;
use bidcad_engine::doc::{Circle, Common, Entity, EntityKind, Line, Space};
use bidcad_engine::geom::{MAX_COORD, Vec3};
use proptest::prelude::*;
use serde_json::json;

fn view_ok(s: &Session) {
    let v = s.state().unwrap().view();
    assert!(v.center.is_finite() && v.height.is_finite() && v.height > 0.0, "{v:?}");
    assert!(v.height <= 8.0 * MAX_COORD && v.center.x.abs() <= MAX_COORD && v.center.y.abs() <= MAX_COORD, "{v:?}");
}

#[test]
fn the_qa_commands_are_refused_and_zoom_extents_keeps_working() {
    let mut s = Session::new();
    s.viewport_px = (1000.0, 600.0);
    s.cmdline("circle 0,0 5").unwrap();
    assert_eq!(s.doc().unwrap().entity_count(), 1);
    let from = s.log.len();
    s.cmdline("circle 0,0 1e308").unwrap();
    s.cancel();
    s.cmdline("line 0,0 1e308,1e308").unwrap();
    s.cancel();
    let said = s.log[from..].join("\n");
    assert!(said.contains("Coordinates must stay within ±1e12 drawing units"), "{said}");
    assert_eq!(s.doc().unwrap().entity_count(), 1, "nothing beyond the range was added: {said}");
    // The radius default is still the last circle's, not 1e308.
    s.cmdline("circle 0,0").unwrap();
    let p = s.prompt_text();
    assert!(!p.contains("1000000000000"), "{p}");
    s.cancel();
    s.cmdline("zoom e").unwrap();
    let v = s.state().unwrap().view();
    assert!(v.height > 5.0 && v.height < 50.0 && v.center.len() < 1.0, "the view fits the circle: {v:?}");
    // JSON forms too.
    for (cmd, p) in [
        ("circle", json!({ "center": [0, 0], "radius": 1e308 })),
        ("line", json!({ "points": [[0, 0], [1e308, 1e308]] })),
        ("line", json!({ "points": [[0, 0], [2e12, 0]] })),
        ("point", json!({ "at": [0, -5e12] })),
    ] {
        let e = s.execute(cmd, &p).unwrap_err().to_string();
        assert!(e.contains("±1e12"), "{cmd}: {e}");
    }
    assert_eq!(s.doc().unwrap().entity_count(), 1);
}

#[test]
fn a_far_object_already_in_the_drawing_is_shown_to_the_edge_of_the_range_with_a_note() {
    let mut s = Session::new();
    s.viewport_px = (1000.0, 600.0);
    s.execute("circle", &json!({ "center": [0, 0], "radius": 5 })).unwrap();
    // As an old drawing (or another program) could hold it: straight into the store.
    let d = s.doc_mut().unwrap();
    let h = d.new_handle();
    d.model.push(Entity { handle: h, common: Common::default(), kind: EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(1e300, 1e300, 0.0) }) });
    let r = s.execute("zoom.extents", &json!({})).unwrap();
    view_ok(&s);
    let msg = r["message"].as_str().unwrap_or_default();
    assert!(msg.starts_with("1 object reaches beyond ±1e12 drawing units"), "{r}");
    // Typed, the note reaches the history.
    let from = s.log.len();
    s.cmdline("zoom e").unwrap();
    assert!(s.log[from..].iter().any(|l| l.contains("beyond ±1e12")), "{:?}", &s.log[from..]);
    view_ok(&s);
    // Erasing it gives the drawing its own extents back.
    s.execute("erase", &json!({ "handles": [h.hex()] })).unwrap();
    let r = s.execute("zoom.extents", &json!({})).unwrap();
    assert!(r.is_null(), "{r}");
    assert!(s.state().unwrap().view().height < 50.0);
}

#[test]
fn view_commands_refuse_points_and_heights_beyond_the_range() {
    let mut s = Session::new();
    s.viewport_px = (1000.0, 600.0);
    let before = s.state().unwrap().view();
    for (cmd, p) in [
        ("zoom", json!({ "mode": "center", "center": [1e308, 0], "height": 10 })),
        ("zoom", json!({ "mode": "center", "center": [0, 0], "height": 1e300 })),
        ("zoom", json!({ "mode": "center", "center": [0, 0], "height": -5 })),
        ("zoom", json!({ "mode": "window", "p1": [0, 0], "p2": [1e300, 1e300] })),
        ("view.set", json!({ "center": [0, 2e12], "height": 10 })),
        ("view.set", json!({ "center": [0, 0], "height": 1e300 })),
        ("pan", json!({ "delta": [1e308, 0] })),
        ("pan", json!({ "from": [0, 0], "to": [5e12, 0] })),
    ] {
        let e = s.execute(cmd, &p);
        assert!(e.is_err(), "{cmd} {p}: {e:?}");
        assert_eq!(s.state().unwrap().view(), before, "{cmd} {p}: the view did not change");
    }
    // Relative zooms stop at the limits instead of overflowing.
    for _ in 0..200 {
        s.execute("zoom", &json!({ "mode": "out" })).unwrap();
    }
    view_ok(&s);
    s.execute("zoom", &json!({ "mode": "scale", "factor": 1e-300 })).unwrap();
    view_ok(&s);
    s.execute("zoom", &json!({ "mode": "realtime", "factor": 1e-300 })).unwrap();
    view_ok(&s);
    // A typed window corner beyond the range is refused and asked again.
    s.cmdline("zoom").unwrap();
    let from = s.log.len();
    s.cmdline("0,0").unwrap();
    s.cmdline("1e300,1e300").unwrap();
    assert!(s.log[from..].iter().any(|l| l.contains("within ±1e12")), "{:?}", &s.log[from..]);
    s.cancel();
    view_ok(&s);
}

/// Numbers chosen to be nasty, as JSON can carry them (no NaN: JSON has none).
fn hostile() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(1e308),
        Just(-1e308),
        Just(MAX_COORD),
        Just(MAX_COORD * 1.0001),
        Just(f64::MIN_POSITIVE),
        Just(0.0),
        -1.0e6..1.0e6f64,
        any::<f64>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    /// Whatever lines and circles are asked for, and whatever far objects a drawing already
    /// holds, the extents and the view after Zoom Extents stay finite and within the range.
    #[test]
    fn extents_and_zoom_stay_finite(xs in proptest::collection::vec((hostile(), hostile(), hostile()), 1..6), far in hostile()) {
        let mut s = Session::new();
        s.viewport_px = (800.0, 600.0);
        for (a, b, r) in &xs {
            let _ = s.execute("line", &json!({ "points": [[0, 0], [a, b]] }));
            let _ = s.execute("circle", &json!({ "center": [a, 0], "radius": r }));
        }
        // Everything the commands accepted is inside the range.
        let d = s.doc().unwrap();
        for e in d.model.iter() {
            prop_assert!(d.reach(e) <= MAX_COORD, "{:?}", e.kind);
        }
        let d = s.doc_mut().unwrap();
        let h = d.new_handle();
        if far.is_finite() {
            d.model.push(Entity { handle: h, common: Common::default(), kind: EntityKind::Circle(Circle { center: Vec3::new(far, 0.0, 0.0), radius: far.abs() }) });
        }
        let b = s.doc().unwrap().extents(&Space::Model);
        prop_assert!(b.is_empty() || (b.is_finite() && b.reach() <= MAX_COORD), "{b:?}");
        s.execute("zoom.extents", &json!({})).unwrap();
        let v = s.state().unwrap().view();
        prop_assert!(v.center.is_finite() && v.height.is_finite() && v.height > 0.0 && v.height <= 8.0 * MAX_COORD, "{v:?}");
    }
}
