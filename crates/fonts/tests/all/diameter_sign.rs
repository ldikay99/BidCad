//! `%%c` (and a typed U+2300 DIAMETER SIGN) in a TrueType text style: most text fonts lack
//! U+2300 but have U+00D8, so the text's own face draws that glyph instead of a fallback
//! font's sign or the missing-glyph box (regression: Q.16 item 3).
//!
//! The font is a tiny synthetic TrueType file built here (no font files in the repository).

use bidcad_fonts::{TextFont, decode_controls, shape_line, text_width, ttf};

fn be16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_be_bytes());
}
fn be32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

/// A simple glyph: one closed contour of on-curve points.
fn simple_glyph(pts: &[(i16, i16)]) -> Vec<u8> {
    let mut g = Vec::new();
    let xs: Vec<i16> = pts.iter().map(|p| p.0).collect();
    let ys: Vec<i16> = pts.iter().map(|p| p.1).collect();
    be16(&mut g, 1);
    for v in [*xs.iter().min().unwrap(), *ys.iter().min().unwrap(), *xs.iter().max().unwrap(), *ys.iter().max().unwrap()] {
        be16(&mut g, v as u16);
    }
    be16(&mut g, pts.len() as u16 - 1);
    be16(&mut g, 0);
    g.extend(std::iter::repeat_n(1u8, pts.len()));
    let (mut px, mut py) = (0i16, 0i16);
    for (x, _) in pts {
        be16(&mut g, (x - px) as u16);
        px = *x;
    }
    for (_, y) in pts {
        be16(&mut g, (y - py) as u16);
        py = *y;
    }
    while g.len() % 4 != 0 {
        g.push(0);
    }
    g
}

/// A TrueType font with glyphs .notdef (empty), `A` (gid 1) and U+00D8 (gid 2), and no U+2300.
fn test_font() -> Vec<u8> {
    let glyphs = [Vec::new(), simple_glyph(&[(50, 0), (550, 0), (300, 700)]), simple_glyph(&[(50, 0), (550, 0), (550, 700), (50, 700)])];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        be32(&mut loca, glyf.len() as u32);
        glyf.extend_from_slice(g);
    }
    be32(&mut loca, glyf.len() as u32);
    let mut head = Vec::new();
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0);
    be32(&mut head, 0x5F0F_3CF5);
    be16(&mut head, 0);
    be16(&mut head, 1000);
    head.extend_from_slice(&[0; 16]);
    for v in [0i16, 0, 600, 700] {
        be16(&mut head, v as u16);
    }
    for v in [0u16, 8, 2, 1, 0] {
        be16(&mut head, v);
    }
    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    for v in [800i16, -200, 0, 600, 0, 0, 600, 1, 0, 0, 0, 0, 0, 0, 0] {
        be16(&mut hhea, v as u16);
    }
    be16(&mut hhea, 3);
    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0001_0000);
    for v in [3u16, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0] {
        be16(&mut maxp, v);
    }
    let mut hmtx = Vec::new();
    for _ in 0..3 {
        be16(&mut hmtx, 600);
        be16(&mut hmtx, 50);
    }
    // cmap: format 4, 'A' → 1, U+00D8 → 2.
    let mut sub = Vec::new();
    let segs: [(u16, u16, u16); 3] = [(0x41, 0x41, 1u16.wrapping_sub(0x41)), (0xD8, 0xD8, 2u16.wrapping_sub(0xD8)), (0xFFFF, 0xFFFF, 1)];
    be16(&mut sub, 4);
    be16(&mut sub, (16 + segs.len() * 8) as u16);
    be16(&mut sub, 0);
    be16(&mut sub, (segs.len() * 2) as u16);
    for v in [4u16, 1, 2] {
        be16(&mut sub, v);
    }
    for s in segs {
        be16(&mut sub, s.1);
    }
    be16(&mut sub, 0);
    for s in segs {
        be16(&mut sub, s.0);
    }
    for s in segs {
        be16(&mut sub, s.2);
    }
    for _ in segs {
        be16(&mut sub, 0);
    }
    let mut cmap = Vec::new();
    for v in [0u16, 1, 3, 1] {
        be16(&mut cmap, v);
    }
    be32(&mut cmap, 12);
    cmap.extend_from_slice(&sub);
    let os2 = vec![0u8; 78];
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> =
        vec![(b"OS/2", os2), (b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)];
    tables.sort_by_key(|t| *t.0);
    let mut out = Vec::new();
    be32(&mut out, 0x0001_0000);
    for v in [tables.len() as u16, 128, 3, tables.len() as u16 * 16 - 128] {
        be16(&mut out, v);
    }
    let mut off = 12 + 16 * tables.len();
    for (t, d) in &tables {
        out.extend_from_slice(*t);
        be32(&mut out, 0);
        be32(&mut out, off as u32);
        be32(&mut out, d.len() as u32);
        off += d.len().div_ceil(4) * 4;
    }
    for (_, d) in &tables {
        out.extend_from_slice(d);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}

fn face() -> ttf::Face {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ttf::register("bidcad-diameter-test.ttf", test_font()).expect("the test font registers");
    });
    ttf::find("bidcad-diameter-test").expect("the test font is found")
}

#[test]
fn diameter_control_code_draws_the_fonts_own_o_with_stroke() {
    let face = face();
    assert!(face.has_glyph('\u{00D8}') && !face.has_glyph('\u{2300}'), "the synthetic font is as described");
    let font = TextFont::Outline(face.clone());
    for s in ["%%c", "%%C", "\u{2300}", "\u{00D8}"] {
        let sh = shape_line(&font, s, 2.5, 1.0, 0.0);
        assert_eq!(sh.text.len(), 1, "{s:?}: one font glyph, not the missing-glyph shape");
        let g = &sh.text[0];
        assert!(g.face == face, "{s:?}: drawn by the text's own face, not a fallback font");
        assert_eq!(g.gid, 2, "{s:?}: the U+00D8 glyph");
        assert_eq!(g.ch, '\u{00D8}', "{s:?}: the character it shows (text output maps it back)");
        assert!(!sh.glyphs[0].is_empty(), "{s:?}: an outline is drawn");
    }
    // Width and shape agree, and the typed sign and the control code measure the same.
    let w = text_width(&font, "%%c", 2.5, 1.0);
    assert!((w - shape_line(&font, "%%c", 2.5, 1.0, 0.0).width).abs() < 1e-9);
    assert!((w - text_width(&font, "\u{00D8}", 2.5, 1.0)).abs() < 1e-9);
}

#[test]
fn every_control_code_expands_before_glyph_lookup() {
    let face = face();
    let font = TextFont::Outline(face);
    // `%%%` is a literal percent sign, `%%d`/`%%p` become their signs: none survives as text.
    let decoded: String = decode_controls("A%%cA%%%%%d%%p").iter().map(|c| c.0).collect();
    assert_eq!(decoded, "A\u{2300}A%\u{00B0}\u{00B1}");
    let sh = shape_line(&font, "A%%cA", 2.5, 1.0, 0.0);
    let gids: Vec<u16> = sh.text.iter().map(|g| g.gid).collect();
    assert_eq!(gids, [1, 2, 1], "A, diameter, A from the text's own face");
}

#[test]
fn right_to_left_lines_substitute_the_diameter_sign_too() {
    let face = face();
    let font = TextFont::Outline(face);
    // A Hebrew letter sends the line through the bidi shaper; the diameter still comes from
    // the face as its U+00D8 glyph (the synthetic one is an axis-aligned square).
    let sh = shape_line(&font, "\u{05D0} %%c", 2.5, 1.0, 0.0);
    assert!(sh.width > 0.0 && sh.width.is_finite());
    let square = |c: &Vec<bidcad_geom::Vec2>| c.len() == 5 && c.windows(2).all(|w| (w[0].x - w[1].x).abs() < 1e-9 || (w[0].y - w[1].y).abs() < 1e-9);
    assert!(sh.glyphs.iter().any(|g| g.len() == 1 && square(&g[0])), "the face's own U+00D8 glyph: {:?}", sh.glyphs);
}
