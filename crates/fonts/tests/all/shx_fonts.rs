//! Compiled shape fonts: the reader, the glyph decoder, the registry and text drawn with them.
//! Every font here is synthetic, built by `shx_build` (no font file is read or committed).
//!
//! The registry is process-wide and tests run in parallel: each test registers its own names.

use bidcad_fonts::shx::{self, ShxError, ShxFont, ShxKind};
use bidcad_fonts::{FontSource, TextFont, font_resolution, shape_line, text_width, ttf};
use bidcad_geom::Vec2;

use super::shx_build::{SIGNATURE, bigfont, header, latin_font, latin_shapes, shapes_font, unifont};

fn close(a: Vec2, x: f64, y: f64) -> bool {
    (a.x - x).abs() < 1e-9 && (a.y - y).abs() < 1e-9
}

#[test]
fn reads_a_regular_shape_font() {
    let f = ShxFont::parse(latin_font("BidCad Test")).unwrap();
    assert_eq!(f.kind(), ShxKind::Shapes);
    assert_eq!(f.name(), "BidCad Test");
    assert_eq!((f.above(), f.below()), (6.0, 2.0));
    assert_eq!(f.len(), latin_shapes().len());
    assert!(f.has_shape(65) && !f.has_shape(66) && !f.has_shape(0));
}

#[test]
fn vectors_pen_moves_and_advance() {
    let f = ShxFont::parse(latin_font("t")).unwrap();
    let a = f.shape(65).unwrap();
    assert_eq!(a.strokes.len(), 2, "{a:?}");
    let s0 = &a.strokes[0];
    assert!(close(s0[0], 0.0, 0.0) && close(s0[1], 3.0, 6.0) && close(s0[2], 6.0, 0.0), "{s0:?}");
    let s1 = &a.strokes[1];
    assert!(close(s1[0], 1.0, 3.0) && close(s1[1], 5.0, 3.0), "{s1:?}");
    assert!(close(a.advance, 8.0, 0.0));
}

#[test]
fn octant_arc_draws_a_full_circle() {
    let f = ShxFont::parse(latin_font("t")).unwrap();
    let o = f.shape(79).unwrap();
    assert_eq!(o.strokes.len(), 1);
    let c = &o.strokes[0];
    assert!(c.len() > 16, "a smooth circle");
    for p in c {
        assert!(((p.x - 3.0).hypot(p.y - 3.0) - 3.0).abs() < 1e-9, "{p:?}");
    }
    assert!(close(*c.first().unwrap(), 6.0, 3.0) && (c.last().unwrap().x - 6.0).abs() < 1e-9);
    assert!(close(o.advance, 8.0, 0.0));
}

#[test]
fn bulge_arc_is_a_half_circle_below_the_chord() {
    let f = ShxFont::parse(latin_font("t")).unwrap();
    let u = f.shape(85).unwrap();
    let pts = &u.strokes[0];
    let miny = pts.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    assert!((miny + 1.0).abs() < 1e-6, "lowest point {miny}");
    assert!(pts.iter().any(|p| close(*p, 6.0, 2.0)), "ends exactly at the displacement");
    assert!(close(*pts.last().unwrap(), 6.0, 6.0));
    // Two bulge arcs in a row (code 13) end exactly where their displacements say.
    let s = f.shape(83).unwrap();
    assert!(s.strokes[0].iter().any(|p| close(*p, 3.0, 3.0)));
    assert!(close(*s.strokes[0].last().unwrap(), 6.0, 6.0));
    assert!(close(s.advance, 8.0, 0.0));
}

#[test]
fn push_pop_scale_and_vertical_only_codes() {
    let f = ShxFont::parse(latin_font("t")).unwrap();
    let t = f.shape(84).unwrap();
    assert_eq!(t.strokes.len(), 2, "{t:?}");
    assert!(close(t.strokes[1][0], 3.0, 6.0) && close(t.strokes[1][1], 3.0, 0.0));
    assert!(close(t.advance, 8.0, 0.0), "pop returned to (6,6): {:?}", t.advance);
    // The displacement after the vertical-only flag is skipped in horizontal text.
    let v = f.shape(86).unwrap();
    assert!(close(v.strokes[0][0], 0.0, 6.0) && close(v.strokes[0][1], 3.0, 0.0), "{v:?}");
    assert!(close(v.advance, 8.0, 0.0));
    // Divide by 2, then multiply back.
    let dot = f.shape(46).unwrap();
    assert!(close(dot.strokes[0][1], 1.0, 0.0) && close(dot.strokes[0][2], 1.0, 1.0));
    assert!(close(dot.advance, 4.0, 0.0));
}

#[test]
fn fractional_arc_and_subshape() {
    let f = ShxFont::parse(latin_font("t")).unwrap();
    let c = f.shape(67).unwrap();
    for p in &c.strokes[0] {
        assert!(((p.x - 3.0).hypot(p.y - 3.0) - 3.0).abs() < 1e-9, "{p:?}");
    }
    let end = *c.strokes[0].last().unwrap();
    let angle = (end.y - 3.0).atan2(end.x - 3.0).to_degrees();
    assert!((angle - 135.0).abs() < 1e-6, "ends at {angle} degrees");
    let a = f.shape(65).unwrap();
    let umlaut = f.shape(0xC4).unwrap();
    assert_eq!(&umlaut.strokes[..2], &a.strokes[..], "the subshape is drawn first");
    assert_eq!(umlaut.strokes.len(), 4);
    assert!(close(umlaut.advance, 8.0, 0.0));
}

#[test]
fn text_in_a_registered_shape_font() {
    let names = shx::register("bidcad-test-latin.shx", latin_font("t")).unwrap();
    assert_eq!(names, "bidcad-test-latin.shx");
    let font = TextFont::resolve("BIDCAD-TEST-LATIN.SHX");
    assert!(font.is_shape() && !font.is_outline());
    assert!(TextFont::resolve("bidcad-test-latin").is_shape(), "the name without its extension");
    // Height 3 = 6 vector units: half a unit per drawing unit.
    let sh = shape_line(&font, "AO", 3.0, 1.0, 0.0);
    assert!((sh.width - 8.0).abs() < 1e-9, "{}", sh.width);
    assert!((text_width(&font, "AO", 3.0, 1.0) - sh.width).abs() < 1e-9);
    let maxy = sh.strokes.iter().flatten().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!((maxy - 3.0).abs() < 1e-9, "capitals reach the text height: {maxy}");
    // Width factor and obliquing.
    let wide = shape_line(&font, "A", 3.0, 2.0, 0.0);
    assert!((wide.width - 8.0).abs() < 1e-9);
    let slanted = shape_line(&font, "A", 3.0, 1.0, 0.3);
    let apex = slanted.strokes[0][1];
    assert!((apex.x - (1.5 + 3.0 * 0.3f64.tan())).abs() < 1e-9 && (apex.y - 3.0).abs() < 1e-9);
    assert!(shx::unregister("bidcad-test-latin.shx"));
    assert!(!TextFont::resolve("bidcad-test-latin.shx").is_shape());
}

#[test]
fn characters_the_font_lacks_use_the_stroke_font() {
    shx::register("bidcad-test-fallback.shx", latin_font("t")).unwrap();
    let font = TextFont::resolve("bidcad-test-fallback.shx");
    let stroke = shape_line(&TextFont::Stroke, "x", 3.0, 1.0, 0.0);
    let mixed = shape_line(&font, "Ax", 3.0, 1.0, 0.0);
    // `A` then the stroke font's `x` (its advance includes the stroke font's letter gap).
    assert!(mixed.strokes.len() >= 2 + stroke.strokes.len());
    assert!((text_width(&font, "Ax", 3.0, 1.0) - mixed.width).abs() < 1e-9);
    assert!(mixed.width > 4.0 + stroke.width - 1e-9);
    // `%%d` is the regular font's shape 127; `%%%` a percent sign.
    let deg = shape_line(&font, "%%d", 3.0, 1.0, 0.0);
    assert_eq!(deg.strokes.len(), 1);
    assert!((deg.width - 2.0).abs() < 1e-9);
    assert!(!shape_line(&font, "%%%", 3.0, 1.0, 0.0).strokes.is_empty());
    // Underline spans the text.
    let under = shape_line(&font, "%%uAA", 3.0, 1.0, 0.0);
    assert!(under.strokes.iter().any(|s| s.len() == 2 && (s[0].y + 0.6).abs() < 1e-9 && (s[1].x - 8.0).abs() < 1e-9));
    shx::unregister("bidcad-test-fallback.shx");
}

#[test]
fn unicode_font_draws_code_points() {
    let mut shapes = latin_shapes();
    // U+4E2D drawn as a box with a vertical bar: two-byte subshape reference to `O`.
    shapes.push((0x4E2D, vec![0x60, 0x64, 0x68, 0x6C, 2, 8, 3, 0, 1, 0x64, 2, 7, 0, 79, 0]));
    shapes.push((0x00B0, vec![0x20, 0x24, 2, 8, 2, (-2i8) as u8, 0]));
    let f = ShxFont::parse(unifont("Unicode test", 6, 2, &shapes)).unwrap();
    assert_eq!(f.kind(), ShxKind::Unifont);
    assert_eq!(f.above(), 6.0);
    let g = f.glyph_for('中').unwrap();
    assert!(g.strokes.len() >= 3, "box, bar and the O subshape: {g:?}");
    // `%%d` is U+00B0 in a Unicode font, ahead of the regular fonts' shape 127.
    assert_eq!(f.glyph_for('°').unwrap().strokes[0].len(), 3);
    shx::register("bidcad-test-uni.shx", unifont("Unicode test", 6, 2, &shapes)).unwrap();
    let sh = shape_line(&TextFont::resolve("bidcad-test-uni.shx"), "中", 6.0, 1.0, 0.0);
    assert!(sh.strokes.len() >= 3);
    shx::unregister("bidcad-test-uni.shx");
}

#[test]
fn big_font_draws_double_byte_characters() {
    // Japanese code page: あ is 0x82A0, 漢 is 0x8ABF.
    let box_shape = vec![0x80, 0x84, 0x88, 0x8C, 2, 8, 9, 0, 0];
    let big = bigfont("Big test", 8, &[(0x81, 0x9F), (0xE0, 0xFC)], &[(0x82A0, box_shape.clone()), (0x8ABF, box_shape.clone())]);
    let f = ShxFont::parse(big.clone()).unwrap();
    assert_eq!(f.kind(), ShxKind::BigFont);
    assert_eq!(f.codepage(), Some("Shift_JIS"));
    assert!(f.glyph_for('あ').is_some() && f.glyph_for('漢').is_some() && f.glyph_for('い').is_none());
    shx::register("bidcad-test-main.shx", latin_font("t")).unwrap();
    shx::register("bidcad-test-big.shx", big).unwrap();
    // The style's big font draws あ at the text height (8 units = height).
    let font = TextFont::resolve_with_big_font("bidcad-test-main.shx", "bidcad-test-big.shx");
    let sh = shape_line(&font, "Aあ", 4.0, 1.0, 0.0);
    let a_advance = 8.0 * 4.0 / 6.0;
    let pts: Vec<Vec2> = sh.strokes.iter().flatten().copied().filter(|p| p.x > a_advance + 1e-9).collect();
    let maxy = pts.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!((maxy - 4.0).abs() < 1e-9, "the big font glyph spans the text height: {maxy}");
    assert!((sh.width - (a_advance + 4.5)).abs() < 1e-9, "{}", sh.width);
    // A missing main font with a big font: Latin from the stroke font, あ from the big font.
    let font = TextFont::resolve_with_big_font("no-such-main-font.shx", "bidcad-test-big.shx");
    assert!(font.is_shape());
    assert!(!shape_line(&font, "Aあ", 4.0, 1.0, 0.0).strokes.is_empty());
    shx::unregister("bidcad-test-main.shx");
    shx::unregister("bidcad-test-big.shx");
}

#[test]
fn big_font_code_pages_are_recognised() {
    let box_shape = vec![0x80, 0x84, 0x88, 0x8C, 0];
    // Simplified Chinese (中 is 0xD6D0), traditional Chinese (中 is 0xA4A4, plus a low trail byte).
    let gbk = ShxFont::parse(bigfont("g", 8, &[(0x81, 0xFE)], &[(0xD6D0, box_shape.clone())])).unwrap();
    assert_eq!(gbk.codepage(), Some("GBK"));
    assert!(gbk.glyph_for('中').is_some());
    let big5 = ShxFont::parse(bigfont("b", 8, &[(0xA1, 0xF9)], &[(0xA4A4, box_shape.clone()), (0xA440, box_shape.clone())])).unwrap();
    assert_eq!(big5.codepage(), Some("Big5"));
    assert!(big5.glyph_for('中').is_some());
}

#[test]
fn registering_through_the_font_registry_routes_shape_fonts() {
    let names = ttf::register_with_aliases("bidcad-test-routed.shx", &["bidcad-test-alias"], latin_font("t")).unwrap();
    assert_eq!(names, vec!["bidcad-test-routed.shx".to_string(), "bidcad-test-alias.shx".to_string()]);
    let listed = ttf::list();
    assert!(listed.contains(&"bidcad-test-routed.shx".to_string()) && listed.contains(&"bidcad-test-alias.shx".to_string()));
    assert!(TextFont::resolve("bidcad-test-alias.shx").is_shape());
    let r = font_resolution("bidcad-test-routed.shx");
    assert!(r.found && r.source == FontSource::Shape);
    assert!(ttf::unregister("bidcad-test-routed.shx"));
    assert!(ttf::unregister("bidcad-test-alias"));
    assert!(!ttf::unregister("bidcad-test-alias.shx"));
    let r = font_resolution("bidcad-test-routed.shx");
    assert!(!r.found && r.source == FontSource::Builtin && r.drawn_with == bidcad_fonts::BUILTIN_FONT, "{r:?}");
    // Not a font at all: the TrueType error, and nothing registered.
    let mut junk = SIGNATURE.to_vec();
    junk.extend_from_slice(b"shapes 1.0\r\n\x1a");
    assert_eq!(ttf::register("bidcad-test-junk.shx", junk), Err(ttf::RegisterError::NotAFont));
    assert!(shx::find("bidcad-test-junk.shx").is_none());
}

#[test]
fn missing_fonts_resolve_to_the_builtin_font() {
    let r = font_resolution("romans-not-registered-here.shx");
    assert!(!r.found);
    assert_eq!(r.drawn_with, bidcad_fonts::BUILTIN_FONT);
    let r = font_resolution("");
    assert!(r.found && r.source == FontSource::Builtin);
    assert!(!TextFont::resolve("romans-not-registered-here.shx").is_shape());
}

#[test]
fn malformed_headers_are_errors() {
    assert_eq!(ShxFont::parse(Vec::new()).unwrap_err(), ShxError::NotShx);
    assert_eq!(ShxFont::parse(b"hello".to_vec()).unwrap_err(), ShxError::NotShx);
    assert_eq!(ShxFont::parse(SIGNATURE.to_vec()).unwrap_err(), ShxError::NotShx, "no end of header");
    assert_eq!(ShxFont::parse(header("vectors")).unwrap_err(), ShxError::UnknownKind);
    assert_eq!(ShxFont::parse(header("shapes")).unwrap_err(), ShxError::Truncated);
    assert_eq!(ShxFont::parse(header("unifont")).unwrap_err(), ShxError::Truncated);
    assert_eq!(ShxFont::parse(header("bigfont")).unwrap_err(), ShxError::Truncated);
    // A shape library without font information is not a text font.
    let mut lib = header("shapes");
    lib.extend_from_slice(&[65, 0, 65, 0, 1, 0, 65, 0, 3, 0, 0, 0x10, 0]);
    assert_eq!(ShxFont::parse(lib).unwrap_err(), ShxError::NotAFont);
    // Font information only.
    assert_eq!(ShxFont::parse(shapes_font("x", 6, 2, &[])).unwrap_err(), ShxError::Empty);
    // Too large: refused before anything is read.
    let mut huge = latin_font("t");
    huge.resize(shx::MAX_SHX_BYTES + 1, 0);
    assert_eq!(ShxFont::parse(huge).unwrap_err(), ShxError::TooLarge);
    // A declared count far beyond the data.
    let mut v = header("shapes");
    v.extend_from_slice(&[0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    assert_eq!(ShxFont::parse(v).unwrap_err(), ShxError::Truncated);
    let mut v = header("unifont");
    v.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 2, 0]);
    assert_eq!(ShxFont::parse(v).unwrap_err(), ShxError::TooMany);
    let mut v = header("bigfont");
    v.extend_from_slice(&[0, 0, 1, 0, 0xFF, 0xFF]);
    assert_eq!(ShxFont::parse(v).unwrap_err(), ShxError::TooMany);
}

/// Every downstream use of a parsed font: each glyph, text in it, its width.
fn exercise(bytes: Vec<u8>) {
    let Ok(f) = ShxFont::parse(bytes) else { return };
    for code in [0u32, 1, 32, 46, 65, 67, 79, 83, 84, 85, 86, 127, 0xC4, 0x4E2D, 0x82A0, 0xFFFF] {
        if let Some(g) = f.shape(code) {
            assert!(g.strokes.iter().flatten().all(|p| p.x.is_finite() && p.y.is_finite()));
            assert!(g.advance.x.is_finite() && g.advance.y.is_finite());
        }
    }
    for c in ['A', 'x', '中', 'あ', '°'] {
        let _ = f.glyph_for(c);
    }
}

#[test]
fn truncation_at_every_offset_never_panics() {
    let box_shape = vec![0x80, 0x84, 0x88, 0x8C, 0];
    for full in [latin_font("t"), unifont("u", 6, 2, &latin_shapes()), bigfont("b", 8, &[(0x81, 0x9F), (0xE0, 0xFC)], &[(0x82A0, box_shape.clone())])]
    {
        for n in 0..=full.len() {
            exercise(full[..n].to_vec());
        }
    }
}

/// A fixed-seed generator (the tests stay deterministic).
struct XorShift(u64);
impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn random_byte_mutations_never_panic() {
    let mut rng = XorShift(0x5EED_F00D);
    let box_shape = vec![0x80, 0x84, 0x88, 0x8C, 0];
    for base in [
        latin_font("t"),
        unifont("u", 6, 2, &latin_shapes()),
        bigfont("b", 8, &[(0x81, 0x9F)], &[(0x82A0, box_shape.clone()), (0x82A2, vec![7, 0, 0x82, 0xA0, 0])]),
    ] {
        for _ in 0..1500 {
            let mut v = base.clone();
            for _ in 0..(1 + rng.next() % 6) {
                let i = (rng.next() as usize) % v.len();
                v[i] = rng.next() as u8;
            }
            exercise(v);
        }
    }
}

#[test]
fn hostile_specifications_are_bounded() {
    // A shape that draws itself, shapes that draw each other, endless displacement lists, huge
    // scales, a stack overflow and underflow, arcs with zero radius, a lone vertical flag.
    let shapes = vec![
        (65u16, vec![7, 65, 0x1F, 0]),
        (66, vec![7, 67, 0x10, 0]),
        (67, vec![7, 66, 0x10, 0]),
        (68, vec![9, 1, 1, 1, 1, 1, 1]),
        (69, vec![4, 255, 4, 255, 4, 255, 4, 255, 0xF0, 3, 0, 0xF0, 0]),
        (70, vec![5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 0]),
        (71, vec![10, 0, 0x80, 11, 0, 0, 0, 0, 0x7F, 12, 0, 0, 127, 13, 0, 0, 5, 0, 0]),
        (72, vec![14]),
        (73, vec![14, 14, 14, 9, 1, 1]),
        (74, vec![13, 1, 1]),
    ];
    let f = ShxFont::parse(shapes_font("hostile", 6, 2, &shapes)).unwrap();
    for code in 65..=74 {
        let g = f.shape(code).unwrap();
        assert!(g.strokes.iter().flatten().all(|p| p.x.is_finite() && p.y.is_finite()), "{code}");
        assert!(g.strokes.iter().map(Vec::len).sum::<usize>() <= 60_000, "{code}");
    }
    // Recursion through 65 stops: a bounded number of strokes.
    assert!(f.shape(65).unwrap().strokes.len() <= 10);
}

mod properties {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// Any specification bytes decode to finite, bounded strokes.
        #[test]
        fn any_specification_decodes(spec in proptest::collection::vec(any::<u8>(), 0..200), unicode in any::<bool>()) {
            let shapes = vec![(65u16, spec.clone()), (66u16, spec)];
            let bytes = if unicode { unifont("p", 6, 2, &shapes) } else { shapes_font("p", 6, 2, &shapes) };
            let f = ShxFont::parse(bytes).unwrap();
            for code in [65, 66] {
                let g = f.shape(code).unwrap();
                prop_assert!(g.strokes.iter().flatten().all(|p| p.x.is_finite() && p.y.is_finite()));
                prop_assert!(g.strokes.iter().map(Vec::len).sum::<usize>() <= 60_000);
            }
        }

        /// Any bytes after a valid header never panic the reader.
        #[test]
        fn any_body_parses_or_fails_cleanly(word in 0usize..3, body in proptest::collection::vec(any::<u8>(), 0..400)) {
            let mut v = header(["shapes", "unifont", "bigfont"][word]);
            v.extend_from_slice(&body);
            exercise(v);
        }
    }
}

/// A large big font (tens of thousands of shapes, megabytes) parses quickly, and its glyphs
/// decode on demand: opening a drawing does not stall the engine.
#[test]
fn a_large_big_font_parses_quickly() {
    let mut shapes = Vec::new();
    for lead in 0x81u16..=0xFE {
        for trail in 0x40u16..=0xFE {
            if trail == 0x7F {
                continue;
            }
            // A glyph of about 80 bytes: a scaled grid of vectors.
            let mut spec = vec![3, 2];
            for k in 0..36u8 {
                spec.push(0x10 | (k % 16));
                spec.push(0x20 | ((k + 4) % 16));
            }
            spec.extend_from_slice(&[4, 2, 2, 8, 9, 0, 0]);
            shapes.push((lead << 8 | trail, spec));
        }
    }
    let bytes = bigfont("large", 8, &[(0x81, 0xFE)], &shapes);
    assert!(bytes.len() > 1 << 20, "{} bytes", bytes.len());
    let n = shapes.len();
    let t = std::time::Instant::now();
    let f = ShxFont::parse(bytes).unwrap();
    let parse = t.elapsed();
    assert_eq!(f.len(), n);
    let t = std::time::Instant::now();
    let mut drawn = 0usize;
    for (code, _) in shapes.iter().take(2000) {
        drawn += f.shape(u32::from(*code)).map_or(0, |g| g.strokes.len());
    }
    let decode = t.elapsed();
    eprintln!("large big font: {n} shapes, parsed in {parse:?}; 2000 glyphs decoded in {decode:?}");
    assert!(drawn >= 2000);
    assert!(parse.as_millis() < 500, "parsing took {parse:?}");
}
