//! Text islands (QA1-030): a hatch leaves a gap around the text inside its area (TEXT, MTEXT,
//! attributes), with island detection Normal or Outer; Ignore hatches through. The island is the
//! text's box plus a margin, follows the text when the hatch is associative, and goes when the
//! text is erased or moved out.

use bidcad_engine::Session;
use bidcad_engine::doc::{EntityKind, Handle, Hatch, HatchLoop, entity_bounds};
use bidcad_engine::geom::{Bounds2, Polyline, Vec2, point_in_polygon, shoelace};
use serde_json::{Value, json};

fn handle(v: &Value) -> String {
    v["handle"].as_str().unwrap().to_string()
}

fn hatch(s: &Session, h: &str) -> Hatch {
    match &s.doc().unwrap().entity(Handle::parse_hex(h).unwrap()).unwrap().kind {
        EntityKind::Hatch(x) => x.clone(),
        k => panic!("not a hatch: {k:?}"),
    }
}

fn outline(l: &HatchLoop) -> Vec<Vec2> {
    Polyline { vertices: l.vertices.clone(), closed: true }.tessellate(1e-4)
}

/// Filled area: outer loops minus islands.
fn area(h: &Hatch) -> f64 {
    h.loops.iter().map(|l| shoelace(&outline(l)).abs() * if l.outer { 1.0 } else { -1.0 }).sum()
}

fn islands(h: &Hatch) -> Vec<&HatchLoop> {
    h.loops.iter().filter(|l| !l.outer).collect()
}

fn bounds_of(s: &Session, h: &str) -> Bounds2 {
    let d = s.doc().unwrap();
    entity_bounds(d, d.entity(Handle::parse_hex(h).unwrap()).unwrap(), 0)
}

/// A 100 x 60 room (one closed rectangle) with a 5-high label in the middle.
fn room(s: &mut Session) -> (String, String) {
    let r = handle(&s.execute("rectang", &json!({ "p1": [0, 0], "p2": [100, 60] })).unwrap());
    let t = handle(&s.execute("text", &json!({ "at": [40, 28], "text": "ROOM", "height": 5 })).unwrap());
    (r, t)
}

fn hatch_at(s: &mut Session, p: [f64; 2], extra: Value) -> String {
    let mut params = json!({ "points": [p] });
    if let (Some(o), Some(x)) = (params.as_object_mut(), extra.as_object()) {
        o.extend(x.clone());
    }
    handle(&s.execute("hatch", &params).unwrap())
}

#[test]
fn a_label_inside_a_room_leaves_a_gap_with_a_margin() {
    let mut s = Session::new();
    let (_, t) = room(&mut s);
    let h = hatch_at(&mut s, [10.0, 10.0], json!({}));
    let hh = hatch(&s, &h);
    let isl = islands(&hh);
    assert_eq!(isl.len(), 1, "{:?}", hh.loops);
    // The island holds the whole text, with room around it, and is still well inside the room.
    let ib = Bounds2::from_points(outline(isl[0]));
    let tb = bounds_of(&s, &t);
    assert!(ib.min.x < tb.min.x && ib.min.y < tb.min.y && ib.max.x > tb.max.x - 1.0, "{ib:?} vs {tb:?}");
    assert!(ib.min.x > 30.0 && ib.max.x < 70.0 && ib.min.y > 20.0 && ib.max.y < 40.0, "{ib:?}");
    // Margin: at least a fifth of the height beyond the glyphs on the left and below.
    assert!(tb.min.x - ib.min.x >= 0.99 && 28.0 - ib.min.y >= 0.99, "{ib:?}");
    // Associative: the island names the text.
    assert!(hh.associative);
    assert_eq!(isl[0].sources, vec![Handle::parse_hex(&t).unwrap()]);
    let a = area(&hh);
    assert!(a < 6000.0 - 20.0 && a > 6000.0 - 400.0, "filled area {a}");
    // The text's centre is not filled (odd parity: inside two loops).
    let c = tb.center();
    assert_eq!(hh.loops.iter().filter(|l| point_in_polygon(&outline(l), c)).count(), 2);
    // One undo step takes the hatch and its island back.
    s.execute("u", &json!({})).unwrap();
    assert!(s.doc().unwrap().entity(Handle::parse_hex(&h).unwrap()).is_none());
}

#[test]
fn ignore_style_hatches_through_text_and_outer_style_does_not() {
    let mut s = Session::new();
    room(&mut s);
    let h = hatch_at(&mut s, [10.0, 10.0], json!({ "style": "ignore" }));
    assert_eq!(islands(&hatch(&s, &h)).len(), 0);
    s.execute("erase", &json!({ "handles": [h] })).unwrap();
    let h = hatch_at(&mut s, [10.0, 10.0], json!({ "style": "outer" }));
    assert_eq!(islands(&hatch(&s, &h)).len(), 1);
    // HATCHEDIT turning detection back on gives an ignoring hatch its island.
    s.execute("erase", &json!({ "handles": [h] })).unwrap();
    let h = hatch_at(&mut s, [10.0, 10.0], json!({ "style": "ignore" }));
    s.execute("hatchedit", &json!({ "handles": [h.clone()], "style": "normal" })).unwrap();
    assert_eq!(islands(&hatch(&s, &h)).len(), 1);
}

#[test]
fn mtext_and_visible_attributes_are_islands_too() {
    let mut s = Session::new();
    s.execute("rectang", &json!({ "p1": [0, 0], "p2": [200, 100] })).unwrap();
    s.execute("mtext", &json!({ "at": [20, 80], "text": "LIVING\nROOM", "height": 4, "width": 40 })).unwrap();
    // A tag block with one visible and one invisible attribute.
    s.execute("attdef", &json!({ "tag": "NAME", "default": "KITCHEN", "at": [0, 0], "height": 3 })).unwrap();
    s.execute("attdef", &json!({ "tag": "CODE", "default": "K1", "at": [0, -10], "height": 3, "invisible": true })).unwrap();
    let hs: Vec<String> = s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::AttDef(_))).map(|e| e.handle.hex()).collect();
    s.execute("block", &json!({ "name": "TAG", "base": [0, 0], "handles": hs, "keep": "delete" })).unwrap();
    s.execute("insert", &json!({ "name": "TAG", "at": [120, 30] })).unwrap();
    let h = hatch_at(&mut s, [5.0, 5.0], json!({ "pattern": "SOLID" }));
    let hh = hatch(&s, &h);
    assert_eq!(islands(&hh).len(), 2, "the MTEXT and the visible attribute: {:?}", hh.loops);
}

#[test]
fn text_across_a_boundary_or_inside_an_unfilled_island_is_left_alone() {
    let mut s = Session::new();
    s.execute("rectang", &json!({ "p1": [0, 0], "p2": [100, 60] })).unwrap();
    // Across the right wall.
    s.execute("text", &json!({ "at": [95, 30], "text": "WALL", "height": 5 })).unwrap();
    // Inside a column (a circle island, not hatched).
    s.execute("circle", &json!({ "center": [30, 30], "radius": 12 })).unwrap();
    s.execute("text", &json!({ "at": [26, 28], "text": "C1", "height": 3 })).unwrap();
    let h = hatch_at(&mut s, [70.0, 10.0], json!({}));
    let hh = hatch(&s, &h);
    // Only the column itself is an island.
    assert_eq!(islands(&hh).len(), 1, "{:?}", hh.loops);
    assert!(islands(&hh)[0].sources.iter().all(|h| matches!(s.doc().unwrap().entity(*h).unwrap().kind, EntityKind::Circle(_))));
}

#[test]
fn overlapping_labels_make_one_island() {
    let mut s = Session::new();
    s.execute("rectang", &json!({ "p1": [0, 0], "p2": [100, 60] })).unwrap();
    // Two lines of a label, close enough that their margins overlap.
    let a = handle(&s.execute("text", &json!({ "at": [40, 30], "text": "MASTER", "height": 4 })).unwrap());
    let b = handle(&s.execute("text", &json!({ "at": [40, 24.5], "text": "BEDROOM", "height": 4 })).unwrap());
    let h = hatch_at(&mut s, [5.0, 5.0], json!({}));
    let hh = hatch(&s, &h);
    let isl = islands(&hh);
    assert_eq!(isl.len(), 1, "{:?}", hh.loops);
    let mut want = vec![Handle::parse_hex(&a).unwrap(), Handle::parse_hex(&b).unwrap()];
    want.sort_unstable();
    assert_eq!(isl[0].sources, want);
    // Neither text's centre is hatched.
    for t in [&a, &b] {
        let c = bounds_of(&s, t).center();
        assert_eq!(hh.loops.iter().filter(|l| point_in_polygon(&outline(l), c)).count() % 2, 0, "{t}");
    }
}

#[test]
fn the_island_follows_its_text_and_goes_with_it() {
    let mut s = Session::new();
    let (_, t) = room(&mut s);
    let h = hatch_at(&mut s, [10.0, 10.0], json!({}));
    let before = Bounds2::from_points(outline(islands(&hatch(&s, &h))[0]));
    s.execute("move", &json!({ "handles": [t.clone()], "delta": [-20, 10] })).unwrap();
    let hh = hatch(&s, &h);
    assert!(hh.associative);
    let after = Bounds2::from_points(outline(islands(&hh)[0]));
    assert!((after.min.x - (before.min.x - 20.0)).abs() < 1e-6 && (after.min.y - (before.min.y + 10.0)).abs() < 1e-6, "{before:?} -> {after:?}");
    // Moved out of the room: no island, the room fills.
    s.execute("move", &json!({ "handles": [t.clone()], "delta": [200, 0] })).unwrap();
    let hh = hatch(&s, &h);
    assert!(islands(&hh).is_empty(), "{:?}", hh.loops);
    assert!((area(&hh) - 6000.0).abs() < 1e-6);
    s.execute("u", &json!({})).unwrap();
    assert_eq!(islands(&hatch(&s, &h)).len(), 1);
    // Erased: the hatch fills the area and stays associative.
    s.execute("erase", &json!({ "handles": [t] })).unwrap();
    let hh = hatch(&s, &h);
    assert!(islands(&hh).is_empty());
    assert!(hh.associative);
}

#[test]
fn moving_the_room_with_its_label_keeps_the_island() {
    let mut s = Session::new();
    let (r, t) = room(&mut s);
    let h = hatch_at(&mut s, [10.0, 10.0], json!({}));
    s.execute("move", &json!({ "handles": [r, t, h.clone()], "delta": [500, 0] })).unwrap();
    let hh = hatch(&s, &h);
    assert_eq!(islands(&hh).len(), 1, "{:?}", hh.loops);
    let ib = Bounds2::from_points(outline(islands(&hh)[0]));
    assert!(ib.min.x > 530.0 && ib.max.x < 570.0, "{ib:?}");
}

#[test]
fn a_non_associative_hatch_keeps_a_fixed_island() {
    let mut s = Session::new();
    let (_, t) = room(&mut s);
    let h = hatch_at(&mut s, [10.0, 10.0], json!({ "associative": false }));
    let isl = islands(&hatch(&s, &h)).into_iter().cloned().collect::<Vec<_>>();
    assert_eq!(isl.len(), 1);
    assert!(isl[0].sources.is_empty());
    s.execute("move", &json!({ "handles": [t], "delta": [-20, 0] })).unwrap();
    assert_eq!(islands(&hatch(&s, &h)).into_iter().cloned().collect::<Vec<_>>(), isl);
}

#[test]
fn copying_a_room_with_its_label_does_not_double_the_island() {
    let mut s = Session::new();
    let (r, t) = room(&mut s);
    let h = hatch_at(&mut s, [10.0, 10.0], json!({}));
    s.execute("copy", &json!({ "handles": [r, t, h], "delta": [0, 100] })).unwrap();
    let hatches: Vec<Hatch> =
        s.doc().unwrap().model.iter().filter_map(|e| if let EntityKind::Hatch(x) = &e.kind { Some(x.clone()) } else { None }).collect();
    assert_eq!(hatches.len(), 2);
    for hh in &hatches {
        assert_eq!(islands(hh).len(), 1, "{:?}", hh.loops);
        assert!((area(hh) - area(&hatches[0])).abs() < 1e-6);
    }
}
