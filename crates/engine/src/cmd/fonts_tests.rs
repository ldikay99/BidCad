use serde_json::json;

use super::*;
use crate::{EngineError, Session};

/// A tiny compiled shape font (regular kind) with one glyph, `A`, built from the documented
/// layout: header line, `first, last, count`, the index, then the definitions.
fn tiny_shape_font() -> Vec<u8> {
    let mut v = vec![0x41, 0x75, 0x74, 0x6F, 0x43, 0x41, 0x44, 0x2D, 0x38, 0x36, 0x20];
    v.extend_from_slice(b"shapes 1.0\r\n\x1a");
    let info: Vec<u8> = b"tiny\0\x06\x02\x00\x00".to_vec();
    let a: Vec<u8> = vec![0, 0x63, 0x6D, 0];
    for x in [0u16, 65, 2, 0, info.len() as u16, 65, a.len() as u16] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.extend_from_slice(&info);
    v.extend_from_slice(&a);
    v
}

fn find<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["drawing"].as_array().unwrap().iter().find(|u| u["name"] == name).unwrap_or_else(|| panic!("{name} not in {v}"))
}

#[test]
fn fonts_reports_missing_shape_fonts_and_what_draws_them() {
    let mut s = Session::new();
    s.execute("style", &json!({"name": "Notes", "font": "bidcad-engine-test.shx", "bigFont": "bidcad-engine-big.shx"})).unwrap();
    let v = s.execute("fonts", &json!({})).unwrap();
    let notes = find(&v, "bidcad-engine-test.shx");
    assert_eq!(notes["found"], false);
    assert_eq!(notes["use"], "font");
    assert_eq!(notes["drawnWith"], bidcad_fonts::BUILTIN_FONT);
    assert!(notes["styles"].as_array().unwrap().contains(&json!("Notes")));
    assert_eq!(find(&v, "bidcad-engine-big.shx")["use"], "bigFont");
    let missing: Vec<&str> = v["missing"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(missing.contains(&"bidcad-engine-test.shx") && missing.contains(&"bidcad-engine-big.shx"), "{missing:?}");
    assert!(v["message"].as_str().unwrap().contains("bidcad-engine-test.shx"));
    // The built-in font of the Standard style is never missing.
    assert!(!missing.iter().any(|m| m.eq_ignore_ascii_case(bidcad_fonts::BUILTIN_FONT)));

    // Registered by the host: available, drawn with itself.
    bidcad_fonts::ttf::register("bidcad-engine-test.shx", tiny_shape_font()).unwrap();
    let v = s.execute("fonts", &json!({})).unwrap();
    let notes = find(&v, "bidcad-engine-test.shx");
    assert_eq!((notes["found"].clone(), notes["kind"].clone()), (json!(true), json!("shape")));
    assert!(v["registered"].as_array().unwrap().contains(&json!({"name": "bidcad-engine-test.shx", "kind": "shape"})));

    // Removed again: every open drawing is redrawn, nothing goes on the undo stack.
    let rev = s.docs[s.active].revision;
    let steps = s.state().unwrap().undo.len();
    let r = s.execute("fonts.remove", &json!({"name": "BIDCAD-ENGINE-TEST.SHX"})).unwrap();
    assert_eq!(r["removed"], true);
    assert!(s.docs[s.active].revision > rev);
    assert_eq!(s.state().unwrap().undo.len(), steps);
    let v = s.execute("fonts", &json!({})).unwrap();
    assert_eq!(find(&v, "bidcad-engine-test.shx")["found"], false);
    // Removing what is not registered is not an error.
    assert_eq!(s.execute("fonts.remove", &json!({"name": "bidcad-engine-test.shx"})).unwrap()["removed"], false);
}

#[test]
fn fonts_remove_refuses_bad_names() {
    let mut s = Session::new();
    for p in [json!({}), json!(null), json!({"name": 3}), json!({"name": "  "}), json!({"name": "a".repeat(300)})] {
        assert!(matches!(s.execute("fonts.remove", &p), Err(EngineError::BadParams { .. })), "{p}");
    }
}

#[test]
fn fonts_without_a_drawing_lists_the_registry_only() {
    let mut s = Session::empty();
    let v = s.execute("fonts", &json!({})).unwrap();
    assert!(v["drawing"].as_array().unwrap().is_empty() && v["missing"].as_array().unwrap().is_empty());
    assert_eq!(v["stroke"], bidcad_fonts::BUILTIN_FONT);
}

#[test]
fn mtext_font_switches_are_found() {
    assert_eq!(mtext_font_names(r"\fArial|b1|i0;Hi \Fromans.shx;x \\f no"), vec!["Arial".to_string(), "romans.shx".to_string()]);
    assert!(mtext_font_names(r"\fUnclosed").is_empty());
    assert!(mtext_font_names(r"\f;x").is_empty());
}

#[test]
fn typed_fonts_remove_asks_for_the_name() {
    let mut s = Session::new();
    s.cmdline("fonts.remove").unwrap();
    assert!(s.running.is_some() && s.prompt_text().contains("name of the font"), "{}", s.prompt_text());
    s.cmdline("no-such-font.ttf").unwrap();
    assert!(s.running.is_none());
    assert!(!s.log.iter().any(|l| l.contains("invalid parameters")), "{:?}", s.log);
    // FONTS typed reports on the command line.
    s.cmdline("fonts").unwrap();
    assert!(s.log.iter().any(|l| l.starts_with("Fonts:")), "{:?}", s.log);
}
