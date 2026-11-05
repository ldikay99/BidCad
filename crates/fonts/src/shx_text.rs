//! Text in a compiled shape font: glyph strokes scaled so the font's "above" height is the text
//! height, advanced by each shape's end position. Characters the shape fonts lack are drawn by
//! the built-in stroke font (and its fallback fonts), so nothing disappears. Right-to-left lines
//! go through the stroke font's bidirectional path (shape fonts have no joining forms).

use bidcad_geom::Vec2;

use crate::shx::ShapeFont;
use crate::{Shaped, bidi, decode_controls, decorations, shape_stroke, stroke_advance};

fn sane_height(h: f64) -> f64 {
    if h.is_finite() && h > 0.0 { h } else { 1.0 }
}

fn sane_width_factor(wf: f64) -> f64 {
    if wf.is_finite() && wf.abs() > 1e-6 { wf } else { 1.0 }
}

/// Advance of `c` at height `h` and width factor `wf` in `font`, with the stroke font's advance
/// for characters it lacks.
fn advance(font: &ShapeFont, c: char, h: f64, wf: f64) -> f64 {
    if bidi::is_format_control(c) {
        return 0.0;
    }
    match font.glyph(c) {
        Some(f) => {
            let x = f.glyph.advance.x * h / f.above * wf;
            if x.is_finite() { x } else { 0.0 }
        }
        None => stroke_advance(c, h, wf),
    }
}

/// Shape one line (baseline at y = 0, x from 0).
pub(crate) fn shape(font: &ShapeFont, s: &str, height: f64, width_factor: f64, oblique: f64) -> Shaped {
    let h = sane_height(height);
    let wf = sane_width_factor(width_factor);
    if bidi::has_rtl(s) {
        return shape_stroke(s, h, wf, oblique);
    }
    let shear = if oblique.is_finite() { oblique.tan().clamp(-10.0, 10.0) } else { 0.0 };
    let mut out = Shaped::default();
    let mut spans: Vec<(f64, f64, bool, bool)> = Vec::new();
    let mut x = 0.0;
    let mut buf = [0u8; 4];
    for (c, under, over) in decode_controls(s) {
        if bidi::is_format_control(c) {
            continue;
        }
        let x0 = x;
        match font.glyph(c) {
            Some(f) => {
                let k = h / f.above;
                for st in &f.glyph.strokes {
                    let pts: Vec<Vec2> = st.iter().map(|p| Vec2::new(x + p.x * k * wf + p.y * k * shear, p.y * k)).collect();
                    if pts.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
                        out.strokes.push(pts);
                    }
                }
                let adv = f.glyph.advance.x * k * wf;
                x += if adv.is_finite() { adv } else { 0.0 };
            }
            None => {
                // The stroke font draws it (or its fallback font, or the missing-glyph box). A
                // lone `%` is drawn as itself: the control codes were decoded above.
                let one: &str = c.encode_utf8(&mut buf);
                if !c.is_whitespace() {
                    let mut sh = if c == '%' { shape_stroke("%%%", h, wf, oblique) } else { shape_stroke(one, h, wf, oblique) };
                    sh.map(|p| Vec2::new(p.x + x, p.y));
                    sh.width = 0.0;
                    out.extend(sh);
                }
                x += stroke_advance(c, h, wf);
            }
        }
        spans.push((x0, x, under, over));
    }
    out.strokes.extend(decorations(&spans, h));
    out.width = x.max(0.0);
    out
}

/// Width of one line, without building strokes.
pub(crate) fn width(font: &ShapeFont, s: &str, height: f64, width_factor: f64) -> f64 {
    let h = sane_height(height);
    let wf = sane_width_factor(width_factor);
    if bidi::has_rtl(s) {
        return shape_stroke(s, h, wf, 0.0).width;
    }
    decode_controls(s).iter().map(|(c, _, _)| advance(font, *c, h, wf)).sum::<f64>().max(0.0)
}
