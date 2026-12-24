//! A tour at a glance: small images of its moments on one sheet, each with its caption.

use bidcad_engine::cmd::Sheet;
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::shoot::Shooting;

/// Pixels of a caption, of its letters, and between images.
const CAPTION: u32 = 24;
const LETTERS: f64 = 11.0;
const GAP: u32 = 8;

fn paint(r: u8, g: u8, b: u8) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    p.set_color_rgba8(r, g, b, 255);
    p
}

/// Write a line of text with its baseline at `y`.
fn write(on: &mut Pixmap, text: &str, x: f32, y: f32, ink: &Paint<'_>) {
    let shaped = bidcad_fonts::shape_stroke(text, LETTERS, 1.0, 0.0);
    let mut b = PathBuilder::new();
    for line in &shaped.strokes {
        for (i, p) in line.iter().enumerate() {
            let (px, py) = (x + p.x as f32, y - p.y as f32);
            if i == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
    }
    let pen = Stroke { width: 1.4, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    if let Some(path) = b.finish() {
        on.stroke_path(&path, ink, &pen, Transform::identity(), None);
    }
}

/// The sheet as a PNG file.
pub fn sheet(s: &Sheet) -> Result<Vec<u8>, String> {
    let mut shooting = Shooting::new(&s.video, &|| false)?;
    let (w, h, columns) = (s.video.width, s.video.height, s.columns.max(1));
    let rows = u32::try_from(s.images.len()).unwrap_or(u32::MAX).div_ceil(columns);
    let (across, down) = (columns.saturating_mul(w + GAP) + GAP, rows.saturating_mul(h + CAPTION + GAP) + GAP);
    let mut page = Pixmap::new(across, down).filter(|_| down <= 16_384).ok_or("the sheet would be too large")?;
    page.fill(Color::from_rgba8(24, 27, 33, 255));
    let (light, red) = (paint(236, 239, 244), paint(176, 38, 38));
    for (i, image) in (0_u32..).zip(&s.images) {
        let (x, y) = (GAP + i % columns * (w + GAP), GAP + i / columns * (h + CAPTION + GAP));
        let pixels = shooting.still(&s.video, image.time)?;
        let long = across as usize * 4;
        let rows = pixels.chunks_exact(w as usize * 4);
        for (to, from) in page.data_mut().chunks_exact_mut(long).skip(y as usize).zip(rows) {
            if let Some(to) = to.get_mut(x as usize * 4..(x + w) as usize * 4) {
                to.copy_from_slice(from);
                // The page is opaque, whatever the view left there.
                to.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
            }
        }
        if image.wrong
            && let Some(r) = Rect::from_xywh(x as f32, (y + h) as f32, w as f32, CAPTION as f32)
        {
            page.fill_rect(r, &red, Transform::identity(), None);
        }
        write(&mut page, &image.label, x as f32 + 8.0, (y + h + CAPTION) as f32 - 7.0, &light);
    }
    page.encode_png().map_err(|e| e.to_string())
}
