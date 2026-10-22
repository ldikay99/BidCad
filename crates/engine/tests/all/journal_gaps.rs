//! Changes that used to bypass the committed records: entity-list edits made by LISP routines
//! (`entmake`, `entmod`, `entdel`, `setvar`) and settings or header variables changed by a
//! transparent command run inside another command. Each test replays the records on a fresh
//! session and compares the result with the recorded session.

use bidcad_engine::cmd::file::{EntityCodec, set_entity_codec};
use bidcad_engine::doc::{Entity, Space};
use bidcad_engine::{Committed, Input, Session};

fn codec() {
    set_entity_codec(EntityCodec { groups: bidcad_io::entity_groups, entity: bidcad_io::entity_from_groups });
}

fn recording() -> Session {
    codec();
    let mut s = Session::new();
    s.set_recording(true);
    s
}

fn entities(s: &Session, space: &Space) -> Vec<Entity> {
    s.doc().unwrap().space(space).map(|st| st.iter().map(|e| (**e).clone()).collect()).unwrap_or_default()
}

/// Replay `records` on a fresh session and check it ends where `s` is.
fn replays_identically(s: &Session, records: &[Committed]) -> Session {
    let mut r = Session::new();
    r.set_recording(true);
    for c in records {
        r.replay(c).unwrap();
    }
    assert!(r.take_committed().is_empty(), "a replay is not recorded again");
    assert_eq!(entities(&r, &Space::Model), entities(s, &Space::Model), "model space");
    let (a, b) = (s.doc().unwrap(), r.doc().unwrap());
    assert_eq!(a.layers, b.layers, "layers");
    assert_eq!(a.header.f64("LTSCALE", 1.0), b.header.f64("LTSCALE", 1.0), "header");
    assert_eq!(s.settings, r.settings, "settings");
    r
}

#[test]
fn lisp_entity_edits_at_the_command_line_are_recorded_and_replay() {
    let mut s = recording();
    s.cmdline("(entmake '((0 . \"LINE\") (10 0.0 0.0 0.0) (11 10.0 0.0 0.0)))").unwrap();
    s.cmdline("(entmake '((0 . \"CIRCLE\") (8 . \"MADE\") (10 5.0 5.0 0.0) (40 . 2.0)))").unwrap();
    s.cmdline("(setq e (entlast))").unwrap();
    s.cmdline("(entmod (subst (cons 40 3.0) (assoc 40 (entget e)) (entget e)))").unwrap();
    s.cmdline("(entdel (entnext))").unwrap();
    assert_eq!(entities(&s, &Space::Model).len(), 1, "{:?}", s.log);
    let records = s.take_committed();
    let names: Vec<&str> = records.iter().map(Committed::name).collect();
    assert_eq!(names, vec!["lisp.entmake", "lisp.entmake", "lisp.entmod", "lisp.entdel"], "{records:?}");
    let r = replays_identically(&s, &records);
    assert!(r.doc().unwrap().layer("MADE").is_some(), "entmake creates the layer it names");
}

#[test]
fn lisp_entdel_restore_and_setvar_are_recorded() {
    let mut s = recording();
    s.cmdline("(entmake '((0 . \"CIRCLE\") (10 1.0 1.0 0.0) (40 . 1.0)))").unwrap();
    s.cmdline("(progn (setq e (entlast)) (entdel e) (entdel e) (setvar \"ORTHOMODE\" 1) (setvar \"LTSCALE\" 2.5))").unwrap();
    assert_eq!(entities(&s, &Space::Model).len(), 1, "entdel twice brings the entity back: {:?}", s.log);
    assert!(s.settings.orthomode);
    let records = s.take_committed();
    let names: Vec<&str> = records.iter().map(Committed::name).collect();
    assert_eq!(names, vec!["lisp.entmake", "lisp.entdel", "lisp.entdel", "setvar", "setvar"], "{records:?}");
    replays_identically(&s, &records);
}

#[test]
fn a_lisp_routine_is_one_undo_step_with_its_entity_edits() {
    let mut s = recording();
    s.cmdline("(progn (entmake '((0 . \"LINE\") (10 0.0 0.0 0.0) (11 1.0 0.0 0.0))) (entmake '((0 . \"LINE\") (10 0.0 1.0 0.0) (11 1.0 1.0 0.0))))")
        .unwrap();
    assert_eq!(entities(&s, &Space::Model).len(), 2);
    s.undo().unwrap();
    assert!(entities(&s, &Space::Model).is_empty(), "one undo step for the routine");
}

#[test]
fn entity_edit_commands_refuse_hostile_params() {
    let mut s = recording();
    for (id, p) in [
        ("lisp.entmake", serde_json::json!({})),
        ("lisp.entmake", serde_json::json!({"entity": {"kind": "nonsense"}})),
        ("lisp.entmake", serde_json::json!({"entity": {"common": {}, "kind": {"Unknown": {}}}})),
        ("lisp.entmod", serde_json::json!({"handle": "zz"})),
        ("lisp.entmod", serde_json::json!({"handle": "FFFFFF", "entity": null})),
        ("lisp.entdel", serde_json::json!({"handle": 12345678})),
        ("lisp.entdel", serde_json::json!({"restore": {"entity": 5}})),
    ] {
        assert!(s.execute(id, &p).is_err(), "{id} {p}");
    }
    assert!(entities(&s, &Space::Model).is_empty());
    let records = s.take_committed();
    assert!(records.is_empty(), "failed commands change nothing: {records:?}");
}

#[test]
fn settings_changed_by_a_transparent_command_inside_another_are_recorded() {
    let mut s = recording();
    s.cmdline("line 0,0 10,0").unwrap();
    s.cmdline("'setvar orthomode 1").unwrap();
    assert!(s.settings.orthomode, "{:?}", s.log);
    s.cmdline("10,10").unwrap();
    s.input(Input::Enter).unwrap();
    // LTSCALE lives in the drawing header; a bare variable name typed transparently is SETVAR.
    s.cmdline("line 0,0").unwrap();
    s.cmdline("'setvar ltscale 3").unwrap();
    let grid = !s.settings.gridmode;
    s.cmdline(&format!("'gridmode {}", u8::from(grid))).unwrap();
    assert_eq!(s.settings.gridmode, grid, "{:?}", s.log);
    s.cmdline("5,5").unwrap();
    s.input(Input::Enter).unwrap();
    let records = s.take_committed();
    let names: Vec<&str> = records.iter().map(Committed::name).collect();
    assert_eq!(names, vec!["setvar", "line", "setvar", "setvar", "line"], "{records:?}");
    replays_identically(&s, &records);
}

#[test]
fn an_interrupted_command_that_changed_nothing_itself_is_not_recorded() {
    let mut s = recording();
    s.cmdline("circle").unwrap();
    s.cmdline("'setvar orthomode 1").unwrap();
    s.cancel();
    let records = s.take_committed();
    let names: Vec<&str> = records.iter().map(Committed::name).collect();
    assert_eq!(names, vec!["setvar"], "{records:?}");
    replays_identically(&s, &records);
}
