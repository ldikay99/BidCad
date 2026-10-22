//! The spatial index survives every interleaving of edits and queries on a large drawing.
//!
//! Regression: the index used to bulk-load its R-tree and then patch it with incremental
//! inserts. A bulk-loaded tree has leaves at different depths, which the R* insertion's forced
//! reinsertion does not support, so a pick after an edit could panic inside the tree library.

use bidcad_engine::doc::{Circle, Common, EntityKind, Line, Space};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_engine::{Session, select};
use proptest::prelude::*;

fn v3(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

/// `n` lines and circles spread over a square, added straight to the drawing.
fn big_session(n: usize) -> Session {
    let mut s = Session::new();
    let d = s.doc_mut().unwrap();
    let side = (n as f64).sqrt().ceil().max(1.0);
    for i in 0..n {
        let (x, y) = ((i as f64 % side) * 3.0, (i as f64 / side).floor() * 3.0);
        let kind = if i % 2 == 0 {
            EntityKind::Line(Line { a: v3(x, y), b: v3(x + 1.0, y + 1.0) })
        } else {
            EntityKind::Circle(Circle { center: v3(x, y), radius: 0.5 })
        };
        d.add(&Space::Model, Common::default(), kind).unwrap();
    }
    s
}

fn pick(s: &Session, x: f64, y: f64) -> Option<bidcad_engine::doc::Handle> {
    select::pick(s.doc().unwrap(), &Space::Model, Vec2::new(x, y), 0.5)
}

#[test]
fn pick_after_command_on_a_large_drawing_does_not_panic() {
    let mut s = big_session(100_000);
    let _ = pick(&s, 10.0, 10.0);
    s.cmdline("circle 0,0 5").unwrap();
    assert!(pick(&s, 5.0, 0.0).is_some(), "the new circle is found");
    s.cmdline("circle -100,-100 5").unwrap();
    assert!(pick(&s, -95.0, -100.0).is_some());
    s.cmdline("erase -95,-100 ").unwrap();
    assert!(pick(&s, -95.0, -100.0).is_none(), "the erased circle is gone");
}

#[test]
fn many_small_edits_between_picks_do_not_panic() {
    let mut s = big_session(20_000);
    for k in 0..200 {
        let _ = pick(&s, f64::from(k), f64::from(k));
        let x = -50.0 - f64::from(k) * 3.0;
        s.cmdline(&format!("circle {x},0 1")).unwrap();
        assert!(pick(&s, x + 1.0, 0.0).is_some(), "step {k}");
    }
}

#[derive(Debug, Clone)]
enum Op {
    Add(f64, f64, f64),
    Move(usize, f64, f64),
    Erase(usize),
    Pick(f64, f64),
    Window(f64, f64, f64),
    Undo,
    NonFinite(usize),
}

fn op() -> impl Strategy<Value = Op> {
    let coord = -500.0..1000.0f64;
    prop_oneof![
        (coord.clone(), coord.clone(), 0.01..50.0f64).prop_map(|(x, y, r)| Op::Add(x, y, r)),
        (any::<usize>(), -300.0..300.0f64, -300.0..300.0f64).prop_map(|(i, dx, dy)| Op::Move(i, dx, dy)),
        any::<usize>().prop_map(Op::Erase),
        (coord.clone(), coord.clone()).prop_map(|(x, y)| Op::Pick(x, y)),
        (coord.clone(), coord, 0.1..400.0f64).prop_map(|(x, y, w)| Op::Window(x, y, w)),
        Just(Op::Undo),
        any::<usize>().prop_map(Op::NonFinite),
    ]
}

fn nth_handle(s: &Session, i: usize) -> Option<bidcad_engine::doc::Handle> {
    let hs = s.doc().ok()?.model.handles();
    hs.get(i % hs.len().max(1)).copied()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Adds, moves, erases, undos and degenerate geometry interleaved with picks and window
    /// selections and snaps on a drawing large enough to be indexed: nothing panics. (Parity of
    /// the incremental index with a full scan is checked by the unit tests in `spatial.rs`.)
    #[test]
    fn interleaved_edits_and_queries_never_panic(ops in proptest::collection::vec(op(), 1..80)) {
        let mut s = big_session(3_000);
        for o in ops {
            match o {
                Op::Add(x, y, r) => {
                    let _ = s.cmdline(&format!("circle {x},{y} {r}"));
                }
                Op::Move(i, dx, dy) => {
                    if let Some(h) = nth_handle(&s, i) {
                        let _ = s.execute("move", &serde_json::json!({"handles": [h.hex()], "delta": [dx, dy]}));
                    }
                }
                Op::Erase(i) => {
                    if let Some(h) = nth_handle(&s, i) {
                        let _ = s.execute("erase", &serde_json::json!({"handles": [h.hex()]}));
                    }
                }
                Op::Pick(x, y) => {
                    let d = s.doc().unwrap();
                    let top = select::pick(d, &Space::Model, Vec2::new(x, y), 2.0);
                    let all = select::pick_all(d, &Space::Model, Vec2::new(x, y), 2.0);
                    prop_assert_eq!(top.is_some(), !all.is_empty());
                    let _ = bidcad_engine::snap::osnap(d, &Space::Model, Vec2::new(x, y), 2.0, 0x3fff, None, false);
                }
                Op::Window(x, y, w) => {
                    let d = s.doc().unwrap();
                    let b = bidcad_engine::geom::Bounds2::new(Vec2::new(x, y), Vec2::new(x + w, y + w));
                    let crossing = select::select_window(d, &Space::Model, b, true);
                    let window = select::select_window(d, &Space::Model, b, false);
                    prop_assert!(window.iter().all(|h| crossing.contains(h)));
                }
                Op::Undo => {
                    let _ = s.undo();
                }
                Op::NonFinite(i) => {
                    // Geometry that bypasses the command layer's finite checks: the index must
                    // skip it rather than feed it to the tree.
                    if let Some(h) = nth_handle(&s, i) {
                        let _ = s.doc_mut().unwrap().modify_entity(h, |e| {
                            e.kind = EntityKind::Line(Line { a: v3(f64::NAN, 0.0), b: v3(f64::INFINITY, 1e308) });
                        });
                    }
                }
            }
        }
    }
}
