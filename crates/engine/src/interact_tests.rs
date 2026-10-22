use bidcad_doc::{EntityKind, Handle};
use bidcad_geom::Vec2;
use serde_json::{Value, json};

use super::*;
use crate::{Session, View};

fn h(r: &Value) -> Handle {
    Handle::parse_hex(r["handle"].as_str().or_else(|| r["handles"][0].as_str()).unwrap()).unwrap()
}

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// A session showing (0,-4)..(12,4) at 0.01 drawing units per pixel.
fn session() -> Session {
    let mut s = Session::new();
    s.viewport_px = (1200.0, 800.0);
    assert!(s.state_mut().unwrap().set_view(View { center: v(6.0, 0.0), height: 8.0 }));
    assert!((s.pixel_size() - 0.01).abs() < 1e-12);
    s
}

fn line(s: &mut Session, a: [f64; 2], b: [f64; 2]) -> Handle {
    h(&s.execute("line", &json!({"points": [a, b]})).unwrap())
}

#[test]
fn the_grip_under_the_cursor_is_a_selected_objects_nearest_grip() {
    let mut s = session();
    let a = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
    // Nothing selected: no grips.
    assert_eq!(s.grip_at(v(10.0, 0.0)), None);
    s.set_selection(vec![a]);
    // Within GRIPSIZE (5) + 2 pixels = 0.07 units of the end grip (index 2: start, mid, end).
    assert!(matches!(s.grip_at(v(10.05, 0.03)), Some(GripHit::Object { handle, index: 2, .. }) if handle == a));
    assert!(matches!(s.grip_at(v(5.0, 0.0)), Some(GripHit::Object { index: 1, .. })));
    assert_eq!(s.grip_at(v(10.2, 0.0)), None);
    assert_eq!(s.grip_at(v(f64::NAN, 0.0)), None);
    // While a command runs the cursor answers the command, not the grips.
    s.start("line").unwrap();
    assert_eq!(s.grip_at(v(10.0, 0.0)), None);
    s.cancel();
}

#[test]
fn grips_of_locked_objects_and_with_grips_off_are_not_offered() {
    let mut s = session();
    let a = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
    s.set_selection(vec![a]);
    s.settings.grips = 0;
    assert_eq!(s.grip_at(v(10.0, 0.0)), None);
    s.settings.grips = 1;
    s.execute("layer.set", &json!({"name": "0", "locked": true})).unwrap();
    assert_eq!(s.grip_at(v(10.0, 0.0)), None);
}

#[test]
fn clicking_a_grip_makes_it_hot_and_a_point_stretches_it() {
    let mut s = session();
    let a = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
    s.set_selection(vec![a]);
    let hit = s.grip_at(v(10.0, 0.0)).unwrap();
    s.start_grip(hit).unwrap();
    assert!(s.prompt_text().contains("** STRETCH **"), "{}", s.prompt_text());
    // The line end grip offers Lengthen in its options.
    assert!(s.current_prompt().unwrap().keywords.iter().any(|k| k == "Lengthen"));
    s.input(Input::Point(v(20.0, 0.0))).unwrap();
    assert!(s.running.is_none());
    match &s.doc().unwrap().entity(a).unwrap().kind {
        EntityKind::Line(l) => assert!(l.b.xy().near(v(20.0, 0.0), 1e-9)),
        other => panic!("{other:?}"),
    }
    // One undo step.
    s.undo().unwrap();
    match &s.doc().unwrap().entity(a).unwrap().kind {
        EntityKind::Line(l) => assert!(l.b.xy().near(v(10.0, 0.0), 1e-9)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn transform_grip_modes_preview_as_a_drag_and_stretch_as_geometry() {
    let mut s = session();
    let a = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
    s.set_selection(vec![a]);
    let hit = s.grip_at(v(10.0, 0.0)).unwrap();
    s.start_grip(hit).unwrap();
    // STRETCH reshapes the object: a geometry preview, no drag.
    assert!(s.drag(v(12.0, 1.0)).is_none());
    assert!(!s.preview(v(12.0, 1.0)).is_empty());
    // Space: MOVE is one transform of the object, drawn by the renderer under a matrix.
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("** MOVE **"));
    let (d, extra) = s.drag(v(12.0, 1.0)).expect("MOVE drags");
    assert_eq!(d.handles, vec![a]);
    assert!(d.matrix.apply(v(10.0, 0.0)).near(v(12.0, 1.0), 1e-9));
    assert_eq!(extra.len(), 1, "the rubber band");
    assert!(s.preview(v(12.0, 1.0)).is_empty(), "no second preview of the same objects");
    // ROTATE and SCALE drag too; MIRROR stays a preview (text keeps reading left to right).
    s.input(Input::Enter).unwrap();
    assert!(s.drag(v(10.0, 5.0)).is_some());
    s.input(Input::Enter).unwrap();
    assert!(s.drag(v(15.0, 0.0)).is_some());
    s.input(Input::Enter).unwrap();
    assert!(s.prompt_text().contains("** MIRROR **"));
    assert!(s.drag(v(10.0, 5.0)).is_none());
    assert!(!s.preview(v(10.0, 5.0)).is_empty());
    s.cancel();
}

#[test]
fn the_grip_menu_lists_the_multifunctional_options() {
    let mut s = session();
    let a = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
    assert_eq!(s.grip_menu(a, 2), vec![GripAction::Lengthen]);
    assert!(s.grip_menu(a, 1).is_empty());
    let p = h(&s.execute("pline", &json!({"vertices": [[0, 1], [4, 1], [4, 3]]})).unwrap());
    // Vertices offer Add/Remove Vertex; segment midpoints Add Vertex and Convert to Arc.
    let all: Vec<Vec<GripAction>> = (0..5).map(|i| s.grip_menu(p, i)).collect();
    assert!(all.iter().any(|m| m.contains(&GripAction::RemoveVertex)), "{all:?}");
    assert!(all.iter().any(|m| m.contains(&GripAction::ToArc)), "{all:?}");
    assert!(s.grip_menu(Handle(0xFFFF), 0).is_empty());
}

#[test]
fn a_lasso_selects_what_it_encloses_or_crosses() {
    let mut s = session();
    let a = line(&mut s, [1.0, 1.0], [2.0, 1.0]);
    let b = line(&mut s, [1.0, 2.0], [9.0, 2.0]);
    let around_a = [v(0.0, 0.0), v(3.0, 0.0), v(3.0, 1.5), v(0.0, 1.5)];
    let through_both = [v(0.0, 0.0), v(3.0, 0.0), v(3.0, 3.0), v(0.0, 3.0)];
    s.lasso_select(&through_both, false, false).unwrap();
    // Window: only `a` lies entirely inside.
    assert_eq!(s.selection(), vec![a]);
    s.set_selection(Vec::new());
    s.lasso_select(&through_both, true, false).unwrap();
    let mut sel = s.selection();
    sel.sort();
    assert_eq!(sel, vec![a, b]);
    // Shift removes (PICKADD on).
    s.lasso_select(&around_a, false, true).unwrap();
    assert_eq!(s.selection(), vec![b]);
    // PICKADD off: a lasso replaces the selection.
    s.settings.pickadd = false;
    s.lasso_select(&around_a, false, false).unwrap();
    assert_eq!(s.selection(), vec![a]);
}

#[test]
fn a_lasso_feeds_a_command_asking_for_objects_and_ignores_degenerate_paths() {
    let mut s = session();
    let a = line(&mut s, [1.0, 1.0], [2.0, 1.0]);
    s.settings.pickfirst = false;
    s.start("erase").unwrap();
    // Two points (or NaN ones) are no polygon.
    s.lasso_select(&[v(0.0, 0.0), v(3.0, 3.0), v(f64::NAN, 1.0)], false, false).unwrap();
    assert!(s.running.is_some());
    s.lasso_select(&[v(0.0, 0.0), v(3.0, 0.0), v(3.0, 3.0), v(0.0, 3.0)], false, false).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    assert!(s.doc().unwrap().entity(a).is_none());
    // A command asking for a point does not take a lasso.
    let b = line(&mut s, [1.0, 1.0], [2.0, 1.0]);
    s.start("line").unwrap();
    s.lasso_select(&[v(0.0, 0.0), v(3.0, 0.0), v(3.0, 3.0), v(0.0, 3.0)], false, false).unwrap();
    assert!(s.selection().is_empty());
    s.cancel();
    assert!(s.doc().unwrap().entity(b).is_some());
}

#[test]
fn lengths_and_directions_are_shown_in_the_drawing_units() {
    let mut s = session();
    assert_eq!(s.format_length(3.5), "3.5000");
    assert_eq!(s.format_direction(std::f64::consts::FRAC_PI_4), "45°");
    s.doc_mut().unwrap().header.set_i64("LUPREC", 2);
    assert_eq!(s.format_length(3.5), "3.50");
}
