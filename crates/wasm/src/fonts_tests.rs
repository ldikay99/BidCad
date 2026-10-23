//! Fonts natively: what the open drawings need, registering a bundled open font from its bytes,
//! and the text drawn with it. The font registry is process-wide; nextest runs every test in a
//! process of its own. Font names are made up: native builds also look at the machine's
//! installed fonts.

use bidcad_engine::doc::Space;
use bidcad_protocol::{self as p, ErrorCode, ExtRequest, FontNeed, FontRegisterParams, TextScript};
use serde_json::{Value, json};

use super::*;
use crate::Facade;

/// The bundled Liberation fonts (`apps/web/public/fonts`), as the browser host fetches them.
const LIBERATION_SANS: &[u8] = include_bytes!("../../../apps/web/public/fonts/LiberationSans-Regular.ttf");
const LIBERATION_MONO_BOLD: &[u8] = include_bytes!("../../../apps/web/public/fonts/LiberationMono-Bold.ttf");
const NOTO_ARABIC: &[u8] = include_bytes!("../../../apps/web/public/fonts/NotoSansArabic-Regular.ttf");

fn exec(f: &mut Facade, id: &str, params: Value) -> Value {
    let out = f.handle(1, p::Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params }), None);
    match out.response.ok {
        Some(p::ResultValue::Json(v)) => v,
        _ => panic!("{id} failed: {:?}", out.response.err),
    }
}

fn register(f: &mut Facade, name: &str, aliases: &[&str], bytes: Option<&[u8]>) -> Result<Value, p::ErrorInfo> {
    let r = ExtRequest::FontsRegister(FontRegisterParams { name: name.into(), aliases: aliases.iter().map(|a| a.to_string()).collect() });
    let out = f.handle_ext(3, r, bytes);
    match (out.response.ok, out.response.err) {
        (Some(p::ResultValue::Json(v)), None) => Ok(v),
        (_, Some(e)) => Err(e),
        other => panic!("{other:?}"),
    }
}

fn needs(f: &mut Facade) -> p::FontNeeds {
    let out = f.handle_ext(4, ExtRequest::FontsNeeds, None);
    match out.response.ok {
        Some(p::ResultValue::Json(v)) => serde_json::from_value(v).unwrap(),
        other => panic!("{other:?} {:?}", out.response.err),
    }
}

fn need(name: &str, bold: bool, italic: bool) -> FontNeed {
    FontNeed { name: name.into(), bold, italic }
}

/// Whether an installed font of this machine covers Arabic (native builds only: the browser has
/// none, and the browser test asserts the script is reported).
fn system_covers_arabic() -> bool {
    bidcad_fonts::ttf::fallback_for('\u{0628}').is_some()
}

#[test]
fn mtext_font_switches_are_found_with_their_weights() {
    let found = mtext_fonts(r"{\fArial|b1|i0|c0|p34;Bold} \\fNot a code {\FTimes New Roman|b0|i1;it} {\fSans;x}\P\fEnd|b1|i1");
    assert_eq!(found, [need("Arial", true, false), need("Times New Roman", false, true), need("Sans", false, false)]);
    assert!(mtext_fonts(r"\f;\f|b1;plain").is_empty(), "empty names are skipped");
    assert!(mtext_fonts("").is_empty());
    let long = format!(r"\f{};", "x".repeat(100_000));
    assert!(mtext_fonts(&long).first().is_some_and(|n| n.name.len() <= 1024), "names are bounded");
}

#[test]
fn scripts_are_told_apart() {
    assert_eq!(script_of('A'), None);
    assert_eq!(script_of('é'), None);
    assert_eq!(script_of('Ω'), Some(TextScript::Greek));
    assert_eq!(script_of('Ж'), Some(TextScript::Cyrillic));
    assert_eq!(script_of('ש'), Some(TextScript::Hebrew));
    assert_eq!(script_of('ب'), Some(TextScript::Arabic));
    assert_eq!(script_of('日'), Some(TextScript::Han));
    assert_eq!(script_of('か'), Some(TextScript::Kana));
    assert_eq!(script_of('한'), Some(TextScript::Hangul));
}

/// A drawing with a sans style, a stroke style, a bold MTEXT font switch and Arabic text.
fn drawing_with_text(f: &mut Facade) {
    exec(f, "style", json!({"name": "Sans", "font": "bidcadsans.ttf", "current": true}));
    exec(f, "style", json!({"name": "Stroke", "font": "romans.shx"}));
    exec(f, "text", json!({"at": [0, 0], "text": "Plan view", "height": 2.5}));
    exec(
        f,
        "mtext",
        json!({"at": [0, 10], "text": "{\\fBidCad Mono|b1;Note} \u{0645}\u{0631}\u{062D}\u{0628}\u{0627}", "height": 2.5, "style": "Sans"}),
    );
}

#[test]
fn needs_lists_unresolved_fonts_and_uncovered_scripts() {
    let mut f = Facade::default();
    drawing_with_text(&mut f);
    let arabic: &[TextScript] = if system_covers_arabic() { &[] } else { &[TextScript::Arabic] };
    let n = needs(&mut f);
    assert!(n.families.contains(&need("bidcadsans.ttf", false, false)), "{n:?}");
    assert!(n.families.contains(&need("BidCad Mono", true, false)), "{n:?}");
    assert!(!n.families.iter().any(|x| x.name.to_ascii_lowercase().ends_with(".shx")), "stroke fonts are never needed: {n:?}");
    assert_eq!(n.scripts, arabic, "{n:?}");
    assert!(!n.truncated);

    // Liberation Sans registered under the style's name: the style resolves.
    register(&mut f, "LiberationSans-Regular.ttf", &["bidcadsans", "Helvetica"], Some(LIBERATION_SANS)).unwrap();
    let n = needs(&mut f);
    assert!(!n.families.iter().any(|x| x.name == "bidcadsans.ttf"), "{n:?}");
    assert!(n.families.contains(&need("BidCad Mono", true, false)), "{n:?}");
    // The bold face answers to one of the names the text layout tries first.
    register(&mut f, "LiberationMono-Bold.ttf", &["BidCad Mono bold"], Some(LIBERATION_MONO_BOLD)).unwrap();
    assert!(!needs(&mut f).families.iter().any(|x| x.name == "BidCad Mono"));

    register(&mut f, "NotoSansArabic-Regular.ttf", &[], Some(NOTO_ARABIC)).unwrap();
    assert!(needs(&mut f).scripts.is_empty());
}

#[test]
fn registering_a_font_redraws_every_drawing_without_dirtying_them() {
    let mut f = Facade::default();
    drawing_with_text(&mut f);
    exec(&mut f, "new", json!({}));
    let _ = f.delta();
    let before: Vec<u64> = f.session.docs.iter().map(|d| d.revision).collect();
    let dirty: Vec<bool> = f.session.docs.iter().map(|d| d.is_dirty()).collect();
    let scenes = f.renderer.scene_changes;
    let out = f.handle_ext(
        3,
        ExtRequest::FontsRegister(FontRegisterParams { name: "LiberationSans-Regular.ttf".into(), aliases: vec!["bidcadsans".into()] }),
        Some(LIBERATION_SANS),
    );
    let Some(p::ResultValue::Json(v)) = out.response.ok else { panic!("{:?}", out.response.err) };
    assert_eq!(v["names"], json!(["liberationsans-regular", "bidcadsans"]));
    assert_eq!(v["family"], "Liberation Sans");
    assert_eq!(v["faces"], 1);
    assert!(out.response.delta.docs.is_some(), "the delta tells the UI the drawings changed");
    let after: Vec<u64> = f.session.docs.iter().map(|d| d.revision).collect();
    assert!(before.iter().zip(&after).all(|(b, a)| a > b), "{before:?} -> {after:?}");
    assert_eq!(f.session.docs.iter().map(|d| d.is_dirty()).collect::<Vec<_>>(), dirty, "a font is not an edit");
    assert!(f.renderer.scene_changes > scenes, "the renderer is told");
    let out = f.handle_ext(5, ExtRequest::RegistryFonts, None);
    let Some(p::ResultValue::Json(list)) = out.response.ok else { panic!("{:?}", out.response.err) };
    assert!(list["registered"].as_array().unwrap().iter().any(|n| n == "bidcadsans"), "{list}");
}

#[test]
fn text_in_a_liberation_style_is_drawn_as_outlines() {
    let mut f = Facade::default();
    exec(&mut f, "style", json!({"name": "Sans", "font": "BidCad Test Sans", "current": true}));
    exec(&mut f, "text", json!({"at": [0, 0], "text": "ABC", "height": 10}));
    let filled = |f: &Facade| {
        let d = f.session.doc().unwrap();
        bidcad_engine::render::build(d, &Space::Model, &bidcad_engine::render::Options::default()).tris.len()
    };
    assert_eq!(filled(&f), 0, "without the font the stroke font draws lines only");
    register(&mut f, "LiberationSans-Regular.ttf", &["BidCad Test Sans"], Some(LIBERATION_SANS)).unwrap();
    assert!(bidcad_fonts::TextFont::resolve("BidCad Test Sans").is_outline());
    assert!(filled(&f) > 0, "outline glyphs are filled");
}

/// The synthetic drawing of the end-to-end font test (`e2e/specs/fonts.spec.ts`), as text.
const TEXT_DXF: &str = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nSTYLE\n70\n2\n\
0\nSTYLE\n2\nSANS\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\nbidcad e2e sans.ttf\n4\n\n\
0\nSTYLE\n2\nTITLE\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n5.0\n3\nbidcad e2e serif bold.ttf\n4\n\n\
0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
0\nTEXT\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n40\n2.5\n1\nPlan view\n7\nSANS\n\
0\nTEXT\n8\n0\n10\n0.0\n20\n10.0\n30\n0.0\n40\n5.0\n1\nTitle\n7\nTITLE\n\
0\nENDSEC\n0\nEOF\n";

#[test]
fn text_styles_read_from_a_dxf_are_reported() {
    let mut f = Facade::default();
    let open = p::DocOpenParams { name: "titles.dxf".into(), title: None, restore: false, path: None };
    let out = f.handle(1, p::Request::DocOpen(open), Some(TEXT_DXF.as_bytes()));
    assert!(out.response.err.is_none(), "{:?}", out.response.err);
    assert_eq!(f.session.doc().unwrap().model.iter().count(), 2);
    let n = needs(&mut f);
    assert!(n.families.contains(&need("bidcad e2e sans.ttf", false, false)), "{n:?}");
    assert!(n.families.contains(&need("bidcad e2e serif bold.ttf", false, false)), "{n:?}");
}

#[test]
fn hostile_registrations_are_errors() {
    let mut f = Facade::default();
    let code = |r: Result<Value, p::ErrorInfo>| r.err().map(|e| e.code);
    assert_eq!(code(register(&mut f, "a.ttf", &[], None)), Some(ErrorCode::Protocol), "no bytes");
    assert_eq!(code(register(&mut f, "a.ttf", &[], Some(&[0xFF; 64]))), Some(ErrorCode::BadParams), "not a font");
    assert_eq!(code(register(&mut f, "a.ttf", &[], Some(&[]))), Some(ErrorCode::BadParams));
    assert_eq!(code(register(&mut f, "romans.shx", &[], Some(LIBERATION_SANS))), Some(ErrorCode::BadParams), "a stroke name");
    assert_eq!(code(register(&mut f, "a.ttf", &["simplex"], Some(LIBERATION_SANS))), Some(ErrorCode::BadParams));
    let long = "x".repeat(p::MAX_FONT_NAME + 1);
    assert_eq!(code(register(&mut f, &long, &[], Some(LIBERATION_SANS))), Some(ErrorCode::TooLarge));
    assert_eq!(code(register(&mut f, "a.ttf", &[long.as_str()], Some(LIBERATION_SANS))), Some(ErrorCode::TooLarge));
    let many: Vec<String> = (0..=p::MAX_FONT_ALIASES).map(|i| format!("alias{i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(code(register(&mut f, "a.ttf", &many, Some(LIBERATION_SANS))), Some(ErrorCode::TooLarge));
    assert!(bidcad_fonts::ttf::list().is_empty(), "nothing was registered: {:?}", bidcad_fonts::ttf::list());
}
