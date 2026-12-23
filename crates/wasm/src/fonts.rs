//! The browser's fonts: what the host registers (`fonts.register`) and what the open drawings
//! need that nothing registered provides (`fonts.needs`), so the host can fetch exactly those
//! files and register them.
//!
//! Font bytes live in the process-wide registry of `bidcad-fonts` (the browser has no system
//! fonts). Registering a font changes how text already on screen is drawn, so every open drawing
//! is touched (its revision bumps, which rebuilds the display list) without an undo step.

use std::collections::BTreeSet;

use bidcad_engine::doc::{Drawing, Entity, EntityKind, Shape3d, TEXT3D_FONT};
use bidcad_engine::{Session, doc::EntityStore};
use bidcad_fonts::ttf;
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, FontNeed, FontNeeds, TextScript};

/// Most entities `fonts.needs` looks at across the open drawings.
pub const MAX_SCAN_ENTITIES: usize = 500_000;
/// Most distinct characters it checks for coverage.
pub const MAX_SCAN_CHARS: usize = 8192;
/// Most font names it reports.
pub const MAX_NEEDS: usize = 256;

/// Names that mean the built-in stroke font (never looked up as an outline font): `.shx` files
/// and the classic single-stroke names. The host maps further names to the stroke font itself.
fn is_stroke_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.is_empty() || n.ends_with(".shx") || n == bidcad_fonts::BUILTIN_FONT.to_ascii_lowercase() || matches!(n.as_str(), "txt" | "simplex" | "romans")
}

/// The writing system of `c`, among those a font may be missing for.
fn script_of(c: char) -> Option<TextScript> {
    Some(match c {
        '\u{0370}'..='\u{03FF}' | '\u{1F00}'..='\u{1FFF}' => TextScript::Greek,
        '\u{0400}'..='\u{052F}' | '\u{2DE0}'..='\u{2DFF}' | '\u{A640}'..='\u{A69F}' => TextScript::Cyrillic,
        '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}' => TextScript::Hebrew,
        '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' => {
            TextScript::Arabic
        }
        '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}' => TextScript::Kana,
        '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7AF}' => TextScript::Hangul,
        '\u{2E80}'..='\u{2FDF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3134F}' => {
            TextScript::Han
        }
        _ => return None,
    })
}

/// The fonts an MTEXT string switches to (`\fArial|b1|i0;`), with their bold and italic flags.
/// `\\` is an escaped backslash; an unterminated code ends the scan.
pub fn mtext_fonts(contents: &str) -> Vec<FontNeed> {
    let mut out = Vec::new();
    let mut chars = contents.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        // An escaped backslash, or any other code: its letter is skipped.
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
            let mut parts = arg.split('|');
            let name = parts.next().unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let (mut bold, mut italic) = (false, false);
            for p in parts {
                match p.trim() {
                    "b1" => bold = true,
                    "i1" => italic = true,
                    _ => {}
                }
            }
            out.push(FontNeed { name, bold, italic });
        }
    }
    out
}

/// Whether the font named `need` (with its weight) resolves to a registered font, trying the
/// names the text layout tries (`Arial bold`, `Arial-bold`, `Arialbd` before `Arial`).
fn resolves(need: &FontNeed) -> bool {
    let name = need.name.as_str();
    let style = match (need.bold, need.italic) {
        (true, true) => Some("bold italic"),
        (true, false) => Some("bold"),
        (false, true) => Some("italic"),
        (false, false) => None,
    };
    match style {
        Some(st) => [format!("{name} {st}"), format!("{name}-{}", st.replace(' ', "")), format!("{name}{}", if need.bold { "bd" } else { "i" })]
            .iter()
            .any(|c| ttf::find(c).is_some()),
        None => ttf::find(name).is_some(),
    }
}

/// What a scan collects.
#[derive(Default)]
struct Scan {
    families: BTreeSet<FontNeed>,
    chars: BTreeSet<char>,
    entities: usize,
    truncated: bool,
}

impl Scan {
    fn text(&mut self, s: &str) {
        for c in s.chars() {
            if script_of(c).is_none() {
                continue;
            }
            if self.chars.len() >= MAX_SCAN_CHARS {
                self.truncated = true;
                return;
            }
            self.chars.insert(c);
        }
    }

    fn family(&mut self, need: FontNeed) {
        if is_stroke_name(&need.name) {
            return;
        }
        if self.families.len() >= MAX_NEEDS {
            self.truncated = true;
            return;
        }
        self.families.insert(need);
    }

    fn entity(&mut self, e: &Entity) {
        match &e.kind {
            EntityKind::Text(t) => self.text(&t.value),
            EntityKind::MText(m) => {
                self.text(&m.contents);
                for f in mtext_fonts(&m.contents) {
                    self.family(f);
                }
            }
            EntityKind::AttDef(a) => self.text(&a.text.value),
            EntityKind::Insert(i) => {
                for a in &i.attribs {
                    self.text(&a.text.value);
                }
            }
            EntityKind::Model3d(m) => m.shape.each(&mut |s| {
                if let Shape3d::Text { text, font, bold, italic, .. } = s {
                    self.text(text);
                    let name = if font.is_empty() { TEXT3D_FONT } else { font.trim() };
                    self.family(FontNeed { name: name.to_string(), bold: *bold, italic: *italic });
                }
            }),
            _ => {}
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
            self.family(FontNeed { name: ts.font.trim().to_string(), bold: false, italic: false });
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

/// What the open drawings need that no registered font provides.
pub fn needs(session: &Session) -> FontNeeds {
    let mut scan = Scan::default();
    for st in &session.docs {
        scan.drawing(&st.doc);
    }
    let mut seen = BTreeSet::new();
    let families: Vec<FontNeed> =
        scan.families.into_iter().filter(|n| seen.insert((n.name.to_lowercase(), n.bold, n.italic))).filter(|n| !resolves(n)).collect();
    let scripts: BTreeSet<TextScript> = scan.chars.iter().filter(|c| ttf::fallback_for(**c).is_none()).filter_map(|c| script_of(*c)).collect();
    FontNeeds { families, scripts: scripts.into_iter().collect(), truncated: scan.truncated }
}

fn name_ok(name: &str) -> Result<(), ErrorInfo> {
    if name.len() > p::MAX_FONT_NAME {
        return Err(ErrorInfo::new(ErrorCode::TooLarge, format!("font name too long: {} bytes (at most {})", name.len(), p::MAX_FONT_NAME)));
    }
    Ok(())
}

/// The family a font file names itself (its first face's, empty when none) and its face count.
fn family_of(bytes: &std::sync::Arc<Vec<u8>>) -> (String, u32) {
    let faces = ttf::faces(bytes);
    let family = faces.first().and_then(ttf::Face::family).unwrap_or_default();
    (family, u32::try_from(faces.len()).unwrap_or(u32::MAX))
}

/// Register `bytes` under the request's name and aliases, and redraw every open drawing.
pub fn register(session: &mut Session, prm: &p::FontRegisterParams, bytes: Option<&[u8]>) -> Result<p::FontRegistered, ErrorInfo> {
    name_ok(&prm.name)?;
    if prm.aliases.len() > p::MAX_FONT_ALIASES {
        return Err(ErrorInfo::new(ErrorCode::TooLarge, format!("too many aliases: {} (at most {})", prm.aliases.len(), p::MAX_FONT_ALIASES)));
    }
    for a in &prm.aliases {
        name_ok(a)?;
    }
    let data = bytes.ok_or_else(|| ErrorInfo::protocol("`fonts.register` needs the font file as the message's bytes"))?;
    if data.len() > ttf::MAX_REGISTERED_BYTES {
        return Err(ErrorInfo::new(
            ErrorCode::TooLarge,
            format!("the font file is too large: {} MB (at most {} MB)", data.len() >> 20, ttf::MAX_REGISTERED_BYTES >> 20),
        ));
    }
    let owned = std::sync::Arc::new(data.to_vec());
    let (family, faces) = family_of(&owned);
    let aliases: Vec<&str> = prm.aliases.iter().map(String::as_str).collect();
    let bytes = std::sync::Arc::try_unwrap(owned).unwrap_or_else(|a| a.as_ref().clone());
    let names = ttf::register_with_aliases(&prm.name, &aliases, bytes).map_err(|e| {
        let code = match e {
            ttf::RegisterError::BadName => ErrorCode::BadParams,
            ttf::RegisterError::NotAFont => ErrorCode::BadParams,
            ttf::RegisterError::TooLarge | ttf::RegisterError::TooMany => ErrorCode::TooLarge,
        };
        ErrorInfo::new(code, format!("{}: {e}", prm.name))
    })?;
    // Text already drawn may now use the font: redraw every drawing (no undo step, not dirty).
    let active = session.active;
    for i in 0..session.docs.len() {
        session.active = i;
        session.touch();
    }
    session.active = active;
    Ok(p::FontRegistered { names, family, faces })
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;
