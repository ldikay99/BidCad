//! Commands that take long are followed and stopped on the way.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use bidcad_doc::Drawing;
use bidcad_engine::geom::{Vec2, work};
use bidcad_engine::{EngineError, Input, command_specs};
use serde_json::{Value, json};

use crate::model3d::Rig;
use crate::model3d_tour_plans::house;

const BUILD: &str = "model3d.tour.build";

/// Runs `f` with somebody who stops the work at a share; what was told of it.
fn stopped_at<R>(at: f64, f: impl FnOnce() -> R) -> (R, Vec<f64>) {
    let told = Rc::new(RefCell::new(Vec::new()));
    let to = Rc::clone(&told);
    let tell = move |share: f64| {
        to.borrow_mut().push(share);
        share >= at
    };
    let r = work::watched(Rc::new(tell), f);
    let told = told.borrow().clone();
    (r, told)
}

/// All that must be as it was.
struct Was {
    doc: Arc<Drawing>,
    selection: Vec<bidcad_doc::Handle>,
    steps: (usize, usize),
    revision: u64,
}

impl Was {
    /// Something is selected, and there is something to undo and to redo.
    fn new(r: &mut Rig) -> Was {
        r.run("circle", json!({ "center": [0, 0], "radius": 5 }));
        r.run("circle", json!({ "center": [0, 0], "radius": 6 }));
        r.0.undo().unwrap();
        let first = r.models()[0].0;
        r.0.set_selection(vec![first]);
        r.0.set_recording(true);
        r.0.take_committed();
        let s = r.0.state().unwrap();
        Was { doc: s.doc.clone(), selection: s.selection.clone(), steps: (s.undo.len(), s.redo.len()), revision: s.revision }
    }

    #[track_caller]
    fn check(&self, r: &mut Rig) {
        let s = r.0.state().unwrap();
        assert!(Arc::ptr_eq(&self.doc, &s.doc), "the drawing");
        assert_eq!(s.selection, self.selection);
        assert!(!self.selection.is_empty());
        assert_eq!((s.undo.len(), s.redo.len()), self.steps, "steps to undo and to redo");
        assert_eq!(s.revision, self.revision, "nothing is to be drawn again");
        assert!(r.0.take_committed().is_empty(), "nothing is written down for the next start");
    }
}

fn cancelled<T: std::fmt::Debug>(r: Result<T, EngineError>, id: &str) -> String {
    match r {
        Err(e @ EngineError::Cancelled(_)) => e.to_string(),
        other => panic!("{id}: {other:?}"),
    }
}

#[test]
fn a_command_that_is_stopped_leaves_everything_as_it_was() {
    let mut r = house();
    let was = Was::new(&mut r);
    // At the end the doors on the way were opened and it is planned once more: that goes back too.
    for at in [0.0, 0.1, 0.25, 0.35, 0.5, 0.74, 0.9] {
        let (v, told) = stopped_at(at, || r.0.execute(BUILD, &json!({})));
        assert_eq!(cancelled(v, BUILD), "Film of the Model Being Built was cancelled. Nothing changed.");
        assert!(told.windows(2).all(|w| w[1] >= w[0]), "it never goes back: {told:?}");
        assert_eq!(told.iter().filter(|t| **t >= at).count(), 1, "nobody is asked again: {told:?}");
        was.check(&mut r);
    }
    // Nobody stops it: the same as where nobody watches.
    let (v, told) = stopped_at(2.0, || r.0.execute(BUILD, &json!({})));
    assert!(told.len() > 100 && told.last().unwrap() > &0.8, "{} {:?}", told.len(), told.last());
    let mut other = house();
    Was::new(&mut other);
    assert_eq!(v.unwrap(), other.run(BUILD, json!({})));
}

#[test]
fn whatever_takes_long_can_be_stopped_and_is_in_undo() {
    let long: Vec<_> = command_specs().iter().filter(|c| c.long).collect();
    assert!(long.iter().all(|c| c.undoable), "only what is in undo can be put back");
    let mut r = house();
    let was = Was::new(&mut r);
    for c in &long {
        let p = if c.id == "model3d.tour.shot" { json!({ "kind": "slide", "of": "building" }) } else { json!({}) };
        let (v, told) = stopped_at(0.0, || r.0.execute(c.id, &p));
        assert!(cancelled(v, c.id).ends_with("was cancelled. Nothing changed."));
        assert_eq!(told.len(), 1);
        was.check(&mut r);
        assert!(told[0] < 0.2, "{}: the beginning is at {}", c.id, told[0]);
    }
    assert!(long.iter().any(|c| c.id == BUILD) && long.len() >= 6);
}

#[test]
fn esc_during_the_work_ends_a_command_as_at_its_prompt() {
    let mut r = house();
    let was = Was::new(&mut r);
    let lines = r.0.log.len();
    r.0.start(BUILD).unwrap();
    let ((), told) = stopped_at(0.4, || {
        while r.0.running.is_some() {
            r.0.input(Input::Enter).unwrap();
        }
    });
    assert!(told.len() > 5);
    assert_eq!(r.0.log.last().map(String::as_str), Some("*Cancel*"), "{:?}", &r.0.log[lines..]);
    was.check(&mut r);
    // It can be asked for again.
    r.0.start(BUILD).unwrap();
    while r.0.running.is_some() {
        r.0.input(Input::Enter).unwrap();
    }
    assert_eq!(r.run("model3d.tour.list", json!({}))["count"], json!(1));
}

#[test]
fn a_script_and_a_routine_end_with_the_command_that_is_stopped() {
    let circles = |r: &Rig| r.0.doc().unwrap().model.iter().filter(|e| matches!(e.kind, bidcad_doc::EntityKind::Circle(_))).count();
    let mut r = house();
    let script = format!("circle 0,0 5\n{BUILD}\n\n\n\n\ncircle 0,0 7\n");
    let (v, _) = stopped_at(0.4, || r.0.script(&script));
    assert_eq!(cancelled(v, "script"), "Script was cancelled. What was done before stays.");
    assert_eq!((circles(&r), r.run("model3d.tour.list", json!({}))["count"].clone()), (1, json!(0)));
    assert!(r.0.running.is_none());

    let code = format!("(command \"circle\" '(0 0) 5) (command \"{BUILD}\" \"\" \"\" \"\" \"\") (command \"circle\" '(0 0) 7)");
    let (v, _) = stopped_at(0.4, || r.0.execute("lisp", &json!({ "code": code })));
    assert_eq!((circles(&r), r.run("model3d.tour.list", json!({}))["count"].clone()), (2, json!(0)), "{v:?}");
    assert!(r.0.log.iter().any(|l| l.contains("Function cancelled")) || format!("{v:?}").contains("Function cancelled"), "{v:?}");
    assert!(r.0.running.is_none() && !r.0.lisp_running());
}

#[test]
fn commands_that_do_not_take_long_are_never_asked() {
    let mut r = house();
    let (v, told) = stopped_at(0.0, || {
        r.run("circle", json!({ "center": [0, 0], "radius": 5 }));
        r.0.start("line").unwrap();
        for p in [Vec2::ZERO, Vec2::new(5.0, 5.0)] {
            r.0.input(Input::Point(p)).unwrap();
        }
        r.0.input(Input::Enter).unwrap();
        // It looks at the model as the long ones do, but changes nothing and is outside undo.
        r.run(
            "model3d.tour.new",
            json!({ "stops": [{ "from": [1000, 1000, 1600], "to": [3000, 1000, 1600] }, { "from": [2000, 1000, 1600], "to": [4000, 1000, 1600] }] }),
        );
        r.run("model3d.tour.check", json!({}))
    });
    assert!(told.is_empty(), "{told:?}");
    assert!(v.get("ok").is_some_and(Value::is_boolean), "{v}");
}
