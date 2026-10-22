//! The command history shows each answered prompt with its answer, as the desktop convention
//! does ("LINE Specify first point: 0,0"): the engine writes it, hosts only show the log.

use bidcad_engine::geom::Vec2;
use bidcad_engine::{Input, Session};

/// Lines added to the log by `f`.
fn logged(s: &mut Session, f: impl FnOnce(&mut Session)) -> Vec<String> {
    let from = s.log.len();
    f(s);
    s.log[from..].to_vec()
}

#[test]
fn typed_answers_follow_their_prompt() {
    let mut s = Session::new();
    assert_eq!(logged(&mut s, |s| s.cmdline("line").unwrap()), vec!["Command: LINE"], "no echo at Command:");
    let first = s.prompt_text();
    assert_eq!(logged(&mut s, |s| s.cmdline("0,0").unwrap()), vec![format!("{first} 0,0")]);
    let next = s.prompt_text();
    let lines = logged(&mut s, |s| s.cmdline("10,0 10,10").unwrap());
    assert_eq!(lines.first(), Some(&format!("{next} 10,0")), "{lines:?}");
    assert_eq!(lines.len(), 2, "one line per answer: {lines:?}");
    // Enter: the prompt alone.
    let p = s.prompt_text();
    assert_eq!(logged(&mut s, |s| s.cmdline("").unwrap()), vec![p]);
    assert!(s.running.is_none());
}

#[test]
fn clicks_keywords_and_cancel() {
    let mut s = Session::new();
    s.cmdline("line").unwrap();
    let p = s.prompt_text();
    assert_eq!(logged(&mut s, |s| s.input(Input::Point(Vec2::new(1.0, 2.0))).unwrap()), vec![p], "a picked point shows the prompt alone");
    s.input(Input::Point(Vec2::new(5.0, 2.0))).unwrap();
    let p = s.prompt_text();
    let lines = logged(&mut s, |s| s.input(Input::Keyword("Undo".into())).unwrap());
    assert_eq!(lines.first(), Some(&format!("{p} Undo")), "{lines:?}");
    let lines = logged(&mut s, Session::cancel);
    assert_eq!(lines, vec!["*Cancel*"], "Esc is not an answer");
}

#[test]
fn transparent_commands_and_scripts_echo_once() {
    let mut s = Session::new();
    s.cmdline("line 0,0").unwrap();
    let p = s.prompt_text();
    let lines = logged(&mut s, |s| s.cmdline("'setvar").unwrap());
    assert_eq!(lines.first(), Some(&format!("{p} 'setvar")), "{lines:?}");
    assert_eq!(lines.get(1).map(String::as_str), Some(">>SETVAR"), "{lines:?}");
    s.cancel();
    // A script echoes its answers like typing does, each once.
    let lines = logged(&mut s, |s| s.script("circle 5,5 2\n").unwrap());
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "Command: CIRCLE");
    assert!(lines[1].ends_with(" 5,5") && lines[2].ends_with(" 2"), "{lines:?}");
}

#[test]
fn commands_run_by_lisp_are_not_echoed_as_answers() {
    let mut s = Session::new();
    let lines = logged(&mut s, |s| s.cmdline("(command \"circle\" \"0,0\" \"5\")").unwrap());
    assert!(!lines.iter().any(|l| l.contains("Specify")), "{lines:?}");
    assert_eq!(s.doc().unwrap().model.len(), 1);
}

#[test]
fn answers_to_lisp_prompts_are_echoed() {
    let mut s = Session::new();
    s.cmdline("(setq n (getint \"\\nHow many: \"))").unwrap();
    let p = s.prompt_text();
    let lines = logged(&mut s, |s| s.cmdline("4").unwrap());
    assert_eq!(lines.first(), Some(&format!("{p} 4")), "{lines:?}");
}
