use serde_json::json;

use super::*;
use crate::Session;

#[test]
fn about_names_the_product_and_version_only() {
    let mut s = Session::empty();
    let v = s.execute("help.about", &json!({})).unwrap();
    assert_eq!(v["product"], "BidCad");
    assert_eq!(v["version"], VERSION);
    let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 3, "product, version and the message: nothing else (no credits) {keys:?}");
    // Typed, it reports on the command line; nothing changes.
    let mut s = Session::new();
    s.cmdline("help.about").unwrap();
    assert!(s.log.iter().any(|l| l.contains("BidCad")), "{:?}", s.log);
}

#[test]
fn commands_list_the_registry_and_filter_it() {
    let mut s = Session::new();
    let all = s.execute("help.commands", &json!({})).unwrap();
    assert_eq!(all["count"].as_u64().unwrap() as usize, command_specs().len());
    let line = all["commands"].as_array().unwrap().iter().find(|c| c["id"] == "line").unwrap().clone();
    assert_eq!(line["interactive"], true);
    assert!(line["aliases"].as_array().unwrap().contains(&json!("l")));
    let circles = s.execute("help.commands", &json!({"filter": "Draw circle"})).unwrap();
    let ids: Vec<&str> = circles["commands"].as_array().unwrap().iter().filter_map(|c| c["id"].as_str()).collect();
    assert!(ids.contains(&"circle") && !ids.contains(&"line"), "{ids:?}");
    let one = s.execute("help.commands", &json!({"limit": 1})).unwrap();
    assert_eq!(one["commands"].as_array().unwrap().len(), 1);
    for bad in [json!({"filter": 5}), json!({"limit": 0}), json!({"limit": -3}), json!({"limit": "x"}), json!({"filter": "x".repeat(300)})] {
        assert!(s.execute("help.commands", &bad).is_err(), "{bad}");
    }
}

#[test]
fn shortcuts_list_function_keys_file_keys_and_registry_shortcuts() {
    let mut s = Session::new();
    let v = s.execute("help.shortcuts", &json!({})).unwrap();
    let list = v["shortcuts"].as_array().unwrap();
    let find = |k: &str| list.iter().find(|x| x["keys"] == k).cloned();
    assert_eq!(find("F8").unwrap()["target"], "ORTHO");
    assert_eq!(find("Ctrl+S").unwrap()["target"], "save");
    for c in command_specs().iter().filter(|c| c.shortcut.is_some()) {
        let k = c.shortcut.unwrap_or_default();
        assert!(list.iter().any(|x| x["keys"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(k))), "{k} of {}", c.id);
    }
    // No key is listed twice.
    let mut keys: Vec<String> = list.iter().filter_map(|x| x["keys"].as_str()).map(str::to_ascii_lowercase).collect();
    let n = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), n);
}

#[test]
fn help_commands_are_in_the_help_menu() {
    for id in ["help.about", "help.commands", "help.shortcuts"] {
        let c = find_command(id).unwrap();
        assert_eq!(c.menu.first(), Some(&"Help"), "{id}");
        assert!(!c.undoable, "{id}");
    }
}

#[test]
fn fonts_list_has_the_stroke_font_and_registered_fonts() {
    let mut s = Session::empty();
    let v = s.execute("fonts.list", &json!({})).unwrap();
    assert_eq!(v["stroke"], bidcad_fonts::BUILTIN_FONT);
    assert!(v["registered"].is_array() && v["system"].is_array());
    assert!(v["message"].as_str().is_some_and(|m| m.starts_with("Fonts:")));
}

/// QA1-020: a browser tab never receives Ctrl+N or Ctrl+W, so the shortcuts list and the command
/// reference show the browser-safe chords the workbench binds instead.
#[test]
fn shortcuts_never_advertise_browser_reserved_chords() {
    let mut s = Session::new();
    let v = s.execute("help.shortcuts", &json!({})).unwrap();
    let list = v["shortcuts"].as_array().unwrap();
    let keys: Vec<String> = list.iter().filter_map(|x| x["keys"].as_str()).map(str::to_ascii_lowercase).collect();
    for reserved in ["ctrl+n", "cmd+n", "ctrl+w", "cmd+w"] {
        assert!(!keys.iter().any(|k| k == reserved), "{reserved} listed: {keys:?}");
    }
    assert_eq!(list.iter().find(|x| x["keys"] == "Alt+N").unwrap()["target"], "new");
    assert_eq!(list.iter().find(|x| x["keys"] == "Alt+W").unwrap()["target"], "close");
    let reference = s.execute("help.commands", &json!({"filter": "close"})).unwrap();
    let close = reference["commands"].as_array().unwrap().iter().find(|c| c["id"] == "close").unwrap().clone();
    assert_eq!(close["shortcut"], "Alt+W");
}

/// QA1-020 at the source: the registry itself never names a chord the browser keeps, so every
/// host (workbench, MCP, CLI) shows and binds the same keys without remapping them.
#[test]
fn registry_shortcuts_are_browser_safe() {
    for c in command_specs() {
        let Some(k) = c.shortcut else { continue };
        assert!(!BROWSER_RESERVED_KEYS.iter().any(|r| r.eq_ignore_ascii_case(k)), "{}: {k}", c.id);
    }
    assert_eq!(find_command("new").and_then(|c| c.shortcut), Some("Alt+N"));
    assert_eq!(find_command("close").and_then(|c| c.shortcut), Some("Alt+W"));
}
