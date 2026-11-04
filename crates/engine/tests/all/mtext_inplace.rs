//! QA1-009: the in-place MTEXT editor's engine side. After the two corners MTEXT reports the
//! text box to edit; the editor's text is kept as a draft, committed as the text (one undo step
//! with the command) or dismissed. The command-line path (typing the text) keeps working.

use bidcad_doc::EntityKind;
use bidcad_engine::{Input, Session};
use bidcad_geom::Vec2;

fn mtexts(s: &Session) -> Vec<String> {
    s.doc().unwrap().model.iter().filter_map(|e| if let EntityKind::MText(m) = &e.kind { Some(m.contents.clone()) } else { None }).collect()
}

fn undo_steps(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

fn start_box(s: &mut Session) {
    s.start("mtext").unwrap();
    assert!(s.mtext_edit().is_none(), "no editor before the box is known");
    s.input(Input::Point(Vec2::new(0.0, 10.0))).unwrap();
    assert!(s.mtext_edit().is_none());
    s.input(Input::Point(Vec2::new(40.0, 0.0))).unwrap();
}

#[test]
fn start_update_commit_makes_one_text_in_one_undo_step() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    start_box(&mut s);
    let edit = s.mtext_edit().expect("the editor opens after the two corners");
    assert!((edit.width - 40.0).abs() < 1e-9, "{}", edit.width);
    assert_eq!(edit.insert.xy(), Vec2::new(0.0, 10.0));
    assert!(edit.contents.is_empty());
    s.mtext_update("Hello\nWorld").unwrap();
    assert_eq!(s.mtext_edit().unwrap().contents, "Hello\\PWorld", "line breaks are paragraphs");
    assert!(mtexts(&s).is_empty(), "nothing is created while editing");
    s.mtext_commit(None).unwrap();
    assert!(s.running.is_none());
    assert!(s.mtext_edit().is_none());
    assert_eq!(mtexts(&s), vec!["Hello\\PWorld".to_string()]);
    assert_eq!(undo_steps(&s), steps + 1, "one undo step");
    s.undo().unwrap();
    assert!(mtexts(&s).is_empty());
}

#[test]
fn commit_with_contents_replaces_the_draft() {
    let mut s = Session::new();
    start_box(&mut s);
    s.mtext_update("draft").unwrap();
    s.mtext_commit(Some("Final\r\ntext")).unwrap();
    assert_eq!(mtexts(&s), vec!["Final\\Ptext".to_string()]);
}

#[test]
fn cancel_and_empty_commit_create_nothing() {
    let mut s = Session::new();
    let steps = undo_steps(&s);
    start_box(&mut s);
    s.mtext_update("gone").unwrap();
    s.mtext_cancel();
    assert!(s.running.is_none());
    assert!(mtexts(&s).is_empty());
    assert_eq!(undo_steps(&s), steps);
    start_box(&mut s);
    s.mtext_commit(Some("")).unwrap();
    assert!(s.running.is_none());
    assert!(mtexts(&s).is_empty());
    // A draft never leaks into the next MTEXT.
    start_box(&mut s);
    assert!(s.mtext_edit().unwrap().contents.is_empty());
}

#[test]
fn edits_without_an_editor_are_refused_and_hostile_text_is_capped() {
    let mut s = Session::new();
    assert!(s.mtext_update("x").is_err());
    assert!(s.mtext_commit(Some("x")).is_err());
    s.mtext_cancel();
    s.start("line").unwrap();
    assert!(s.mtext_commit(Some("x")).is_err(), "LINE collects no text");
    assert!(s.running.is_some(), "LINE keeps running");
    s.cancel();
    start_box(&mut s);
    let huge = "x".repeat(bidcad_engine::mtext_edit::MAX_CHARS + 1);
    assert!(s.mtext_update(&huge).is_err());
    assert!(s.mtext_commit(Some(&huge)).is_err());
    assert!(s.running.is_some(), "the editor stays open");
    s.mtext_commit(Some("ok")).unwrap();
    assert_eq!(mtexts(&s), vec!["ok".to_string()]);
}

#[test]
fn typing_the_text_at_the_command_line_still_works() {
    let mut s = Session::new();
    s.cmdline("mtext 0,0 40,10").unwrap();
    assert!(s.mtext_edit().is_some());
    s.cmdline("Line one").unwrap();
    s.cmdline("").unwrap();
    assert_eq!(mtexts(&s), vec!["Line one".to_string()]);
}
