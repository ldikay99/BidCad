//! Change tracking for hosts: committed records, the log cursor, the change tracker and the
//! byte-level open/save helpers (the pieces the browser worker facade builds its deltas from).

use bidcad_engine::cmd::file::{self, IoHooks, SaveAs};
use bidcad_engine::doc::Handle;
use bidcad_engine::geom::Vec2;
use bidcad_engine::snap::{Deferred, SnapCurve};
use bidcad_engine::{ChangeTracker, Committed, Input, Session};
use serde_json::json;

pub fn io() {
    file::set_io(IoHooks {
        read: |b, name| bidcad_io::read(b, name).map_err(|e| e.to_string().into()),
        write: |d, name| bidcad_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    file::set_write_as(|d, name, o| {
        bidcad_io::write_with(d, name, &bidcad_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
}

fn recording() -> Session {
    let mut s = Session::new();
    s.set_recording(true);
    s
}

fn count(s: &Session) -> usize {
    s.doc().unwrap().model.iter().count()
}

#[test]
fn recording_is_off_by_default() {
    let mut s = Session::new();
    s.execute("circle", &json!({"center": [0, 0], "radius": 1})).unwrap();
    assert!(s.take_committed().is_empty());
}

#[test]
fn json_commands_that_change_the_drawing_are_recorded_with_their_params() {
    let mut s = recording();
    s.execute("circle", &json!({"center": [0, 0], "radius": 5})).unwrap();
    // A query changes nothing: no record.
    s.execute("entities", &json!({})).unwrap();
    // A failed command that changed nothing: no record.
    assert!(s.execute("circle", &json!({"center": [0, 0], "radius": -1})).is_err());
    let c = s.take_committed();
    assert_eq!(
        c,
        vec![Committed::Execute { id: "circle".into(), params: json!({"center": [0, 0], "radius": 5}), pickfirst: vec![], snapshot: false }]
    );
    assert!(s.take_committed().is_empty(), "taking empties the queue");
}

#[test]
fn the_selection_a_json_command_used_is_recorded() {
    let mut s = recording();
    s.execute("circle", &json!({"center": [0, 0], "radius": 5})).unwrap();
    let h = s.doc().unwrap().model.iter().next().unwrap().handle;
    s.set_selection(vec![h]);
    s.take_committed();
    s.execute("move", &json!({"delta": [1, 0]})).unwrap();
    match s.take_committed().as_slice() {
        [Committed::Execute { id, pickfirst, .. }] => {
            assert_eq!(id, "move");
            assert_eq!(pickfirst, &vec![h]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn interactive_commands_are_recorded_with_resolved_inputs_and_replay_identically() {
    let mut s = recording();
    s.cmdline("line 0,0 10,0 10,10").unwrap();
    s.input(Input::Enter).unwrap();
    s.cmdline("circle 5,5 2").unwrap();
    let records = s.take_committed();
    assert_eq!(records.len(), 2, "{records:?}");
    match &records[0] {
        Committed::Interactive { name, inputs, .. } => {
            assert_eq!(name, "line");
            assert_eq!(inputs.first(), Some(&Input::Point(Vec2::new(0.0, 0.0))));
            assert!(inputs.contains(&Input::Point(Vec2::new(10.0, 10.0))));
        }
        other => panic!("{other:?}"),
    }
    // Replay on a fresh session reproduces the drawing, and records nothing itself.
    let mut r = recording();
    for c in &records {
        r.replay(c).unwrap();
    }
    assert!(r.take_committed().is_empty(), "a replay is not recorded again");
    let a: Vec<_> = s.doc().unwrap().model.iter().map(|e| e.kind.clone()).collect();
    let b: Vec<_> = r.doc().unwrap().model.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(a, b);
    assert!(r.running.is_none());
}

#[test]
fn records_survive_a_json_round_trip() {
    let mut s = recording();
    s.cmdline("line 0,0 3,4").unwrap();
    s.input(Input::Enter).unwrap();
    s.execute("layer.new", &json!({"name": "A"})).unwrap();
    for c in s.take_committed() {
        let text = serde_json::to_string(&c).unwrap();
        let back: Committed = serde_json::from_str(&text).unwrap();
        assert_eq!(back, c, "{text}");
    }
}

#[test]
fn a_cancelled_command_that_drew_segments_is_recorded() {
    let mut s = recording();
    s.cmdline("line 0,0 1,0 2,0").unwrap();
    s.cancel();
    let records = s.take_committed();
    assert_eq!(records.len(), 1, "{records:?}");
    let mut r = Session::new();
    r.replay(&records[0]).unwrap();
    assert_eq!(count(&r), count(&s));
}

#[test]
fn a_cancelled_command_that_changed_nothing_is_not_recorded() {
    let mut s = recording();
    s.cmdline("circle").unwrap();
    s.cancel();
    assert!(s.take_committed().is_empty());
}

#[test]
fn commands_run_inside_another_unit_are_recorded_once() {
    let mut s = recording();
    // `cmd {json}` at the command line is one JSON record.
    s.cmdline("circle {\"center\": [0, 0], \"radius\": 3}").unwrap();
    // A script runs commands at the top level: each is recorded.
    s.script("circle 1,1 1\n").unwrap();
    let records = s.take_committed();
    assert_eq!(records.iter().map(Committed::name).collect::<Vec<_>>(), vec!["circle", "circle"], "{records:?}");
    // A transparent zoom inside a command is part of that command, not a record of its own.
    s.cmdline("line 0,0").unwrap();
    s.cmdline("'zoom e").unwrap();
    s.cmdline("5,5").unwrap();
    s.input(Input::Enter).unwrap();
    let records = s.take_committed();
    assert_eq!(records.iter().map(Committed::name).collect::<Vec<_>>(), vec!["line"], "{records:?}");
}

#[test]
fn undo_and_redo_are_recorded_with_a_snapshot_hint() {
    let mut s = recording();
    s.execute("circle", &json!({"center": [0, 0], "radius": 5})).unwrap();
    s.execute("u", &json!({})).unwrap();
    let records = s.take_committed();
    assert_eq!(records.len(), 2);
    assert!(!records[0].wants_snapshot());
    assert!(records[1].wants_snapshot(), "UNDO depends on the history: {:?}", records[1]);
}

#[test]
fn settings_and_document_changes_are_recorded() {
    let mut s = recording();
    s.execute("setvar", &json!({"name": "ORTHOMODE", "value": 1})).unwrap();
    s.execute("new", &json!({})).unwrap();
    s.execute("document.switch", &json!({"index": 0})).unwrap();
    let names: Vec<String> = s.take_committed().iter().map(|c| c.name().to_string()).collect();
    assert_eq!(names, vec!["setvar", "new", "document.switch"]);
}

#[test]
fn the_pending_queue_is_capped() {
    let mut s = recording();
    for i in 0..(bidcad_engine::track::MAX_PENDING_COMMITTED + 5) {
        s.execute("point", &json!({"at": [i, 0]})).unwrap();
    }
    assert_eq!(s.take_committed().len(), bidcad_engine::track::MAX_PENDING_COMMITTED);
    assert_eq!(s.committed_dropped(), 5);
}

#[test]
fn the_log_cursor_is_monotonic_across_the_cap() {
    let mut s = Session::new();
    let start = s.log_seq();
    for i in 0..6000 {
        s.echo(format!("line {i}"));
    }
    assert_eq!(s.log_seq(), start + 6000);
    let (lines, cursor) = s.log_since(start + 5990);
    assert_eq!(lines.len(), 10);
    assert_eq!(lines.last().map(String::as_str), Some("line 5999"));
    assert_eq!(cursor, s.log_seq());
    // Older than what is kept: only what is kept.
    let (lines, _) = s.log_since(0);
    assert_eq!(lines.len(), s.log.len());
    // Nothing new.
    assert!(s.log_since(cursor).0.is_empty());
}

#[test]
fn the_tracker_reports_each_kind_of_change_once() {
    let mut s = recording();
    let mut t = ChangeTracker::new();
    let first = t.collect(&mut s);
    assert!(first.prompt.is_some() && first.docs.is_some() && first.selection.is_some() && first.settings);
    assert_eq!(first.active, Some(Some(0)));
    // Idle: nothing.
    assert!(t.collect(&mut s).is_empty());

    // A prompt and the running command.
    s.cmdline("line").unwrap();
    let c = t.collect(&mut s);
    let (prompt, text) = c.prompt.clone().unwrap();
    assert!(prompt.is_some() && text.starts_with("LINE"), "{text}");
    assert_eq!(c.running, Some(Some("line".into())));
    assert!(c.log.iter().any(|l| l.contains("LINE")), "{:?}", c.log);
    s.cancel();
    let c = t.collect(&mut s);
    assert_eq!(c.running, Some(None));
    assert_eq!(c.prompt.map(|p| p.0), Some(None));

    // A drawing change: revision, docs summary and a committed record, no table change.
    s.execute("circle", &json!({"center": [0, 0], "radius": 1})).unwrap();
    let c = t.collect(&mut s);
    assert!(c.drawing && c.docs.is_some() && !c.tables.any());
    assert_eq!(c.committed.len(), 1);
    assert!(c.docs.unwrap()[0].dirty);

    // A layer: the layers flag and its counter.
    s.execute("layer.new", &json!({"name": "Walls"})).unwrap();
    let c = t.collect(&mut s);
    assert!(c.tables.layers && !c.tables.blocks && !c.tables.layouts && !c.tables.styles);
    let uid = s.state().unwrap().uid;
    assert_eq!(t.table_revisions(uid).unwrap().layers, 1);

    // The selection.
    let h = s.doc().unwrap().model.iter().next().unwrap().handle;
    s.set_selection(vec![h]);
    let c = t.collect(&mut s);
    assert_eq!(c.selection, Some(vec![h]));
    assert!(!c.drawing);

    // Settings.
    s.settings.orthomode = !s.settings.orthomode;
    assert!(t.collect(&mut s).settings);

    // Another document: active, docs, every table flag.
    s.new_drawing(true);
    let c = t.collect(&mut s);
    assert_eq!(c.active, Some(Some(1)));
    assert_eq!(c.docs.map(|d| d.len()), Some(2));
    assert!(c.tables.layers && c.tables.styles && c.tables.blocks && c.tables.layouts);
}

#[test]
fn inputs_and_deferred_snaps_deserialize() {
    let inputs = vec![
        Input::Point(Vec2::new(1.0, 2.0)),
        Input::Deferred(Deferred { mode: 256, curve: SnapCurve::Circle { center: Vec2::new(0.0, 0.0), radius: 2.0 }, at: Vec2::new(2.0, 0.0) }),
        Input::Deferred(Deferred { mode: 128, curve: SnapCurve::Line { a: Vec2::new(0.0, 0.0), b: Vec2::new(1.0, 0.0) }, at: Vec2::new(0.5, 0.0) }),
        Input::Keyword("Close".into()),
        Input::Text("12".into()),
        Input::Pick(vec![Handle(0x2A)]),
        Input::Enter,
        Input::Cancel,
    ];
    for i in inputs {
        let v = serde_json::to_value(&i).unwrap();
        assert_eq!(serde_json::from_value::<Input>(v.clone()).unwrap(), i, "{v}");
    }
}

#[test]
fn bytes_open_save_and_snapshot_without_paths() {
    io();
    let mut s = Session::new();
    s.execute("circle", &json!({"center": [0, 0], "radius": 5})).unwrap();
    // A snapshot leaves the drawing dirty.
    let snap = file::drawing_bytes(&s, "Drawing1.dxf", &SaveAs::default()).unwrap();
    assert!(s.state().unwrap().is_dirty());
    // Saving to bytes makes it clean, named after the file, with no path.
    let saved = file::save_data(&mut s, "plan.dxf", &SaveAs { version: Some(file::Version::R2010), binary: false }).unwrap();
    let st = s.state().unwrap();
    assert!(!st.is_dirty());
    assert_eq!(st.title, "plan.dxf");
    assert!(st.path.is_none());
    assert!(file::save_data(&mut s, "plan.png", &SaveAs::default()).is_err(), "only drawing files are saved");
    // Both open again.
    for bytes in [snap, saved] {
        let f = file::read_data(&bytes, "copy.dxf").unwrap();
        s.finish_open(f).unwrap();
        assert_eq!(count(&s), 1);
    }
    assert!(file::read_data(b"not a drawing", "x.dxf").is_err());
}

#[test]
fn grip_edits_are_recorded_with_their_hot_grips_and_replay() {
    let mut s = recording();
    s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    let h = s.doc().unwrap().model.iter().next().unwrap().handle;
    let base = s.take_committed();
    s.set_selection(vec![h]);
    let i = s.grips_of(h).unwrap().iter().position(|g| g.near(Vec2::new(10.0, 0.0), 1e-9)).unwrap();
    s.start_grip_edit(&[(h, i)]).unwrap();
    s.cmdline("10,5").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    let records = s.take_committed();
    match records.as_slice() {
        [Committed::Interactive { name, origin: bidcad_engine::track::Origin::Grip { hot }, pickfirst, .. }] => {
            assert_eq!(name, "grip");
            assert_eq!(hot, &vec![(h, i)]);
            assert_eq!(pickfirst, &vec![h]);
        }
        other => panic!("{other:?}"),
    }
    let mut r = Session::new();
    for c in base.iter().chain(records.iter()) {
        r.replay(c).unwrap();
    }
    let kinds = |s: &Session| s.doc().unwrap().model.iter().map(|e| e.kind.clone()).collect::<Vec<_>>();
    assert_eq!(kinds(&r), kinds(&s));
}
