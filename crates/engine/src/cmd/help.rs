//! The Help menu and the font list: HELP.ABOUT (product and version), HELP.COMMANDS (the command
//! registry for a command reference), HELP.SHORTCUTS (the default keyboard shortcuts) and
//! FONTS.LIST (the fonts text styles can use). None of them changes the drawing.

use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

/// The product's name, as the About box shows it.
pub const PRODUCT_NAME: &str = "BidCad";
/// The engine's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The default keyboard shortcuts that are not a registry command's own `shortcut`: keys, what
/// they do (`command`, `mode` or `action`) and a label.
const DEFAULT_KEYS: &[(&str, &str, &str, &str)] = &[
    ("F2", "action", "history", "Command History"),
    ("F3", "mode", "OSNAP", "Object Snap"),
    ("F7", "mode", "GRID", "Grid Display"),
    ("F8", "mode", "ORTHO", "Ortho Mode"),
    ("F9", "mode", "SNAP", "Snap Mode"),
    ("F10", "mode", "POLAR", "Polar Tracking"),
    ("F11", "mode", "OTRACK", "Object Snap Tracking"),
    ("F12", "mode", "DYN", "Dynamic Input"),
    ("Alt+N", "action", "new", "New"),
    ("Ctrl+O", "action", "open", "Open"),
    ("Ctrl+S", "action", "save", "Save"),
    ("Ctrl+Shift+S", "action", "saveAs", "Save As"),
    ("Ctrl+Y", "command", "redo", "Redo"),
    ("Enter", "action", "repeat", "Repeat the last command / end input"),
    ("Space", "action", "repeat", "Repeat the last command / end input"),
    ("Escape", "action", "cancel", "Cancel the command"),
];

/// Chords a browser tab never receives (a new browser window, closing the tab) and the
/// browser-safe chord the web workbench binds for them instead.
pub const BROWSER_SAFE_KEYS: &[(&str, &str)] = &[("Cmd+N", "Alt+N"), ("Ctrl+N", "Alt+N"), ("Cmd+W", "Alt+W"), ("Ctrl+W", "Alt+W")];

/// A registry shortcut as the workbench binds it: a browser-reserved chord becomes its
/// browser-safe one ([`BROWSER_SAFE_KEYS`]).
pub fn browser_safe(keys: &str) -> &str {
    BROWSER_SAFE_KEYS.iter().find(|(k, _)| k.eq_ignore_ascii_case(keys)).map_or(keys, |(_, safe)| safe)
}

/// Most commands one HELP.COMMANDS answer describes.
const MAX_LISTED: usize = 10_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("help.about", "About BidCad", run_about)
            .menu(&["Help", "About BidCad"])
            .params("{} → {product, version}")
            .enabled(always)
            .noundo(),
        CommandSpec::new("help.commands", "Command Reference", run_commands)
            .menu(&["Help", "Command Reference"])
            .params("{filter?: text (id, alias, label or menu words), limit?} → {count, commands: [{id, label, menu, shortcut, aliases, params, interactive, enabled}]}")
            .enabled(always)
            .noundo(),
        CommandSpec::new("help.shortcuts", "Keyboard Shortcuts", run_shortcuts)
            .menu(&["Help", "Keyboard Shortcuts"])
            .params("{} → {shortcuts: [{keys, kind: command | mode | action, target, label}]}")
            .enabled(always)
            .noundo(),
        CommandSpec::new("fonts.list", "List Fonts", run_fonts)
            .params("{} → {stroke, registered: [names], system: [file names] (native builds; the browser has none)}")
            .enabled(always)
            .noundo(),
    ]
}

fn run_about(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({
        "product": PRODUCT_NAME,
        "version": VERSION,
        "message": format!("{PRODUCT_NAME} {VERSION}"),
    }))
}

/// Whether `spec` matches every word of `filter` (lower case) in its id, aliases, label or menu.
fn matches(spec: &CommandSpec, words: &[String]) -> bool {
    let hay = format!("{} {} {} {}", spec.id, spec.aliases.join(" "), spec.label, spec.menu.join(" ")).to_lowercase();
    words.iter().all(|w| hay.contains(w.as_str()))
}

fn run_commands(s: &mut Session, p: &Value) -> Result<Value> {
    let filter = match p.get("filter") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(t)) if t.len() <= 256 => t.to_lowercase(),
        Some(_) => return Err(bad("help.commands", "`filter` must be a short text")),
    };
    let limit = match p.get("limit") {
        None | Some(Value::Null) => MAX_LISTED,
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| bad("help.commands", "`limit` must be a positive whole number"))?
            .min(MAX_LISTED),
    };
    let words: Vec<String> = filter.split_whitespace().map(str::to_string).collect();
    let found: Vec<&CommandSpec> = command_specs().iter().filter(|c| matches(c, &words)).collect();
    let commands: Vec<Value> = found
        .iter()
        .take(limit)
        .map(|c| {
            let info = c.info(s);
            json!({
                "id": c.id,
                "label": c.label,
                "menu": c.menu,
                "shortcut": c.shortcut.map(browser_safe),
                "aliases": c.aliases,
                "params": c.params,
                "interactive": c.interactive.is_some(),
                "enabled": info.enabled,
            })
        })
        .collect();
    let message = if words.is_empty() { format!("{} commands.", found.len()) } else { format!("{} commands match \"{filter}\".", found.len()) };
    Ok(json!({ "count": found.len(), "commands": commands, "message": message }))
}

/// Every default shortcut: the fixed keys, then the registry's own shortcuts (sorted by keys).
pub fn default_shortcuts() -> Vec<Value> {
    let mut out: Vec<Value> =
        DEFAULT_KEYS.iter().map(|(keys, kind, target, label)| json!({ "keys": keys, "kind": kind, "target": target, "label": label })).collect();
    let mut from_registry: Vec<(&str, &CommandSpec)> = command_specs().iter().filter_map(|c| c.shortcut.map(|k| (browser_safe(k), c))).collect();
    from_registry.sort_by_key(|(k, c)| (k.to_ascii_lowercase(), c.id));
    for (keys, c) in from_registry {
        if DEFAULT_KEYS.iter().any(|(k, ..)| k.eq_ignore_ascii_case(keys)) {
            continue;
        }
        out.push(json!({ "keys": keys, "kind": "command", "target": c.id, "label": c.label }));
    }
    out
}

fn run_shortcuts(_s: &mut Session, _p: &Value) -> Result<Value> {
    let shortcuts = default_shortcuts();
    let lines: Vec<String> =
        shortcuts.iter().map(|v| format!("{:<14} {}", v["keys"].as_str().unwrap_or_default(), v["label"].as_str().unwrap_or_default())).collect();
    Ok(json!({ "shortcuts": shortcuts, "message": lines.join("\n") }))
}

/// The fonts text styles can use: the built-in stroke font, the fonts the host registered and
/// (native builds) the installed system fonts.
pub fn font_list() -> Value {
    json!({
        "stroke": bidcad_fonts::BUILTIN_FONT,
        "registered": bidcad_fonts::ttf::list(),
        "system": bidcad_fonts::ttf::installed(),
    })
}

fn run_fonts(_s: &mut Session, _p: &Value) -> Result<Value> {
    let mut v = font_list();
    let count = |k: &str| v.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    let message = format!("Fonts: {}, {} registered, {} installed.", bidcad_fonts::BUILTIN_FONT, count("registered"), count("system"));
    if let Some(o) = v.as_object_mut() {
        o.insert("message".into(), json!(message));
    }
    Ok(v)
}

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;
