//! FONTS (the Fonts manager's data: which fonts the drawing uses, which of them are available
//! and what draws the ones that are not) and FONTS.REMOVE (drop a font the host registered).
//!
//! Fonts are process-wide (the host registers TrueType / OpenType and compiled shape fonts
//! with `bidcad-fonts`), so neither command changes the drawing or the undo history; removing a
//! font redraws every open drawing.

use std::collections::BTreeMap;

use bidcad_doc::{Drawing, Entity, EntityKind, EntityStore};
use bidcad_fonts::{BUILTIN_FONT, FontSource, font_resolution, shx, ttf};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

/// Most entities FONTS looks at for MTEXT font switches.
pub const MAX_SCAN_ENTITIES: usize = 500_000;
/// Most distinct font names FONTS reports for a drawing.
pub const MAX_DRAWING_FONTS: usize = 512;
/// Longest font name FONTS.REMOVE accepts.
const MAX_NAME: usize = 256;

/// Typed or picked from a menu, FONTS.REMOVE asks for the font's name (its JSON form needs it).
static REMOVE_FORM: crate::ask::Form = crate::ask::Form {
    id: "fonts.remove",
    steps: &[crate::ask::Ask::Text { key: "name", msg: "Enter the name of the font to remove", default: None, optional: false }],
    prepare: None,
    report: None,
};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("fonts", "Fonts", run_fonts)
            .menu(&["Format", "Fonts..."])
            .params(
                "{} → {stroke, fontAlt, registered: [{name, kind: truetype | shape}], system: [file names], drawing: [{name, use: font | bigFont | mtext, styles: [text style names], found, kind: builtin | truetype | shape, drawnWith}], missing: [font names], truncated}",
            )
            .enabled(always)
            .noundo(),
        CommandSpec::new("fonts.remove", "Remove Font", run_remove)
            .interactive(|_| Ok(Box::new(crate::ask::AskRun::new(&REMOVE_FORM, "FONTS.REMOVE")) as Box<dyn crate::Interactive>))
            .params("{name: a registered font's name} → {name, removed} (the open drawings are redrawn)")
            .enabled(always)
            .noundo(),
    ]
}

/// The fonts an MTEXT string switches to (`\fArial|b1|i0;`, `\Fromans.shx;`). `\\` is an
/// escaped backslash; an unterminated code ends the scan.
pub fn mtext_font_names(contents: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = contents.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        if let Some('f' | 'F') = chars.next() {
            let mut arg = String::new();
            let mut closed = false;
            for ch in chars.by_ref() {
                if ch == ';' {
                    closed = true;
                    break;
                }
                if arg.len() < 1024 {
                    arg.push(ch);
                }
            }
            if !closed {
                break;
            }
            let name = arg.split('|').next().unwrap_or("").trim().to_string();
            if !name.is_empty() {
                out.push(name);
            }
        }
    }
    out
}

/// One font name a drawing uses, and where.
struct Use {
    name: String,
    kind: &'static str,
    styles: Vec<String>,
}

#[derive(Default)]
struct Scan {
    /// By lower-case name and use.
    uses: BTreeMap<(String, &'static str), Use>,
    entities: usize,
    truncated: bool,
}

impl Scan {
    fn add(&mut self, name: &str, kind: &'static str, style: Option<&str>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let key = (name.to_lowercase(), kind);
        if !self.uses.contains_key(&key) && self.uses.len() >= MAX_DRAWING_FONTS {
            self.truncated = true;
            return;
        }
        let u = self.uses.entry(key).or_insert_with(|| Use { name: name.to_string(), kind, styles: Vec::new() });
        if let Some(s) = style
            && !u.styles.iter().any(|x| x == s)
        {
            u.styles.push(s.to_string());
        }
    }

    fn entity(&mut self, e: &Entity) {
        if let EntityKind::MText(m) = &e.kind {
            for n in mtext_font_names(&m.contents) {
                self.add(&n, "mtext", None);
            }
        }
    }

    fn store(&mut self, store: &EntityStore) {
        for e in store.iter() {
            if self.entities >= MAX_SCAN_ENTITIES {
                self.truncated = true;
                return;
            }
            self.entities += 1;
            self.entity(e);
        }
    }

    fn drawing(&mut self, d: &Drawing) {
        for ts in &d.text_styles {
            self.add(&ts.font, "font", Some(&ts.name));
            self.add(&ts.big_font, "bigFont", Some(&ts.name));
        }
        self.store(&d.model);
        for l in &d.layouts {
            self.store(&l.entities);
        }
        for b in d.blocks.values() {
            self.store(&b.entities);
        }
    }
}

fn source_name(s: FontSource) -> &'static str {
    match s {
        FontSource::Builtin => "builtin",
        FontSource::Outline => "truetype",
        FontSource::Shape => "shape",
    }
}

/// How one used font is drawn.
fn describe(u: &Use) -> Value {
    let (found, kind, drawn_with) = if u.kind == "bigFont" {
        // A big font draws only double-byte characters: without it, the fallback fonts do.
        match shx::find(&u.name) {
            Some(_) => (true, "shape", u.name.clone()),
            None => (false, "builtin", BUILTIN_FONT.to_string()),
        }
    } else {
        let r = font_resolution(&u.name);
        (r.found, source_name(r.source), r.drawn_with)
    };
    json!({ "name": u.name, "use": u.kind, "styles": u.styles, "found": found, "kind": kind, "drawnWith": drawn_with })
}

fn run_fonts(s: &mut Session, _p: &Value) -> Result<Value> {
    let mut scan = Scan::default();
    if let Ok(d) = s.doc() {
        scan.drawing(d);
    }
    let drawing: Vec<Value> = scan.uses.values().map(describe).collect();
    let mut missing: Vec<String> = Vec::new();
    for v in &drawing {
        if v["found"] == false
            && let Some(n) = v["name"].as_str()
            && !missing.iter().any(|m| m.eq_ignore_ascii_case(n))
        {
            missing.push(n.to_string());
        }
    }
    let registered: Vec<Value> = ttf::list()
        .into_iter()
        .map(|n| {
            let kind = if n.ends_with(".shx") { "shape" } else { "truetype" };
            json!({ "name": n, "kind": kind })
        })
        .collect();
    let message = if missing.is_empty() {
        format!("Fonts: {} used by the drawing, all available.", drawing.len())
    } else {
        format!("Fonts: {} used by the drawing; not available: {}. Their text is drawn with substitutes.", drawing.len(), missing.join(", "))
    };
    Ok(json!({
        "stroke": BUILTIN_FONT,
        "fontAlt": ttf::font_alt(),
        "registered": registered,
        "system": ttf::installed(),
        "drawing": drawing,
        "missing": missing,
        "truncated": scan.truncated,
        "message": message,
    }))
}

fn run_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let name = match p.get("name") {
        Some(Value::String(n)) if !n.trim().is_empty() && n.len() <= MAX_NAME => n.trim().to_string(),
        Some(Value::String(_)) => return Err(bad("fonts.remove", format!("`name` must be a font name of 1 to {MAX_NAME} characters"))),
        _ => return Err(bad("fonts.remove", "`name` (the registered font's name) is required")),
    };
    let removed = ttf::unregister(&name);
    if removed {
        // Text in that font is drawn with its substitute now: redraw every drawing (no undo step).
        let active = s.active;
        for i in 0..s.docs.len() {
            s.active = i;
            s.touch();
        }
        s.active = active;
    }
    let message = if removed { format!("Font {name} removed.") } else { format!("No registered font is named {name}.") };
    Ok(json!({ "name": name, "removed": removed, "message": message }))
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;
