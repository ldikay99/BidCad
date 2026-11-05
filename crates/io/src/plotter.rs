//! The plot hook the apps install ([`plot`]): PDF, PNG or SVG output of a plotter configuration (`output`), on the
//! device's paper (`width`/`height`, `margins` in mm) at its `resolution`.
//!
//! PDF goes to [`crate::pdf`]. PNG draws the sheet on white paper at the device resolution
//! (capped at [`MAX_PNG_PIXELS`]), with the plot style table and lineweights as PDF uses them.
//! SVG shows the sheet of a layout or the model-space extents. Every output applies the plot
//! style table (the `plotStyleTable` option, else the page setup's): pen colours, screening,
//! lineweights, linetype overrides and end/join/fill styles.

use std::sync::Arc;

use bidcad_color::Rgb;
use bidcad_doc::{Drawing, Space};
use bidcad_geom::{Bounds2, Vec2};
use bidcad_render::{Sheet, paper, raster};
use serde_json::Value;

use crate::{IoError, PdfOptions, Result, pdf};

/// Largest PNG plot (pixels); larger sheets are drawn at a lower resolution.
pub const MAX_PNG_PIXELS: f64 = 40.0e6;

/// Plot `space` with JSON options (the engine's `plot` hook): PDF unless `output` is `png` or
/// `svg`. `margins: [l, b, r, t]` (mm) bound the printable area of this plot (model space or a
/// layout).
pub fn plot(d: &Drawing, space: &Space, opts: &Value) -> Result<Vec<u8>> {
    pdf::validate_plot_offset_json(opts)?;
    if matches!(space, Space::Model)
        && opts.get("output").and_then(Value::as_str).is_some_and(|output| output.eq_ignore_ascii_case("svg"))
        && opts.get("center").and_then(Value::as_bool) == Some(false)
    {
        return Err(IoError::Format("model-space plot offsets are not supported for SVG; choose PDF/PNG or center the plot".into()));
    }
    let margins = pdf::margins(opts.get("margins"));
    let with_margins;
    let d = match (space, margins) {
        (Space::Paper(n), Some(m)) => {
            let mut c = d.clone();
            if let Some(l) = c.layouts.iter_mut().find(|l| l.name.eq_ignore_ascii_case(n)) {
                l.page.margins_mm = m;
            }
            with_margins = c;
            &with_margins
        }
        _ => d,
    };
    match opts.get("output").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref() {
        None | Some("pdf") => pdf::plot(d, space, opts),
        Some("png") => png(d, space, opts),
        Some("svg") => svg(d, space, opts),
        Some(other) => Err(IoError::Unsupported(other.to_string())),
    }
}

/// The sheet a plot draws on (a model-space plot's printable area inside the device margins).
/// The options come back completed from the page setup ([`pdf::resolve`]).
fn sheet(d: &Drawing, space: &Space, o: &PdfOptions) -> Result<(Sheet, bidcad_doc::PageSetup, PdfOptions)> {
    let (page, o) = pdf::resolve(d, space, o)?;
    Ok((Sheet::from_page(&page, paper::page_unit_mm(d, &page)), page, o))
}

/// Paper units per drawing unit fitting `b` into the printable area; with `fit: false`, the
/// `scale` option or 1:1, as PDF plots it.
fn fit_scale(b: &Bounds2, sheet: &Sheet, o: &PdfOptions) -> f64 {
    pdf::plot_scale(b, sheet, o.fit != Some(false), o.scale)
}

fn png(d: &Drawing, space: &Space, opts: &Value) -> Result<Vec<u8>> {
    let (sheet, page, o) = sheet(d, space, &PdfOptions::from_json(opts))?;
    let dpi = opts.get("resolution").and_then(Value::as_f64).filter(|r| r.is_finite()).unwrap_or(300.0).clamp(50.0, 2400.0);
    // Pixels per paper unit, lowered so the image stays within the caps.
    let mut k = sheet.unit_mm / 25.4 * dpi;
    let (w, h) = (sheet.size.x * k, sheet.size.y * k);
    let shrink = (MAX_PNG_PIXELS / (w * h).max(1.0)).sqrt().min(16384.0 / w.max(h).max(1.0)).min(1.0);
    if !(shrink.is_finite() && shrink > 0.0) {
        return Err(IoError::Format("the sheet is too large to plot as an image".into()));
    }
    k *= shrink;
    let px = |v: f64| (v * k).round().clamp(1.0, 16384.0) as u32;
    let (width, height) = (px(sheet.size.x), px(sheet.size.y));
    let lineweights = o.lineweights.unwrap_or(if space.is_paper() { page.lineweights } else { true });
    let table = bidcad_doc::plot_style_table(d, &page.plot_style_table).map(Arc::new);
    // Paper units per drawing unit: 1 for a whole layout at 1:1, the fitted (or given) scale for
    // model space and for part of a layout's sheet.
    let window = o.window.filter(|w| !w.is_empty());
    let fit = matches!(space, Space::Model) || o.fit == Some(true) || window.is_some();
    let est = if fit { fit_scale(&window.unwrap_or_else(|| d.extents(space)), &sheet, &o) } else { 1.0 };
    // Chord tolerance: a fifth of a pixel.
    let tolerance = (0.2 / (k * est)).max(1e-9);
    let transparency = o.plot_transparency.unwrap_or(page.plot_transparency);
    let ropts = bidcad_render::Options { tolerance, lineweights, plot_style_table: table, transparency, ..bidcad_render::Options::default() };
    let mut list = bidcad_render::build_plot(d, space, &ropts);
    let half = Vec2::new(f64::from(width), f64::from(height)) / (2.0 * k);
    let b = window.unwrap_or(list.bounds);
    let s = if fit { fit_scale(&b, &sheet, &o) } else { 1.0 };
    // Plot style ends, joins and fill patterns at the plot scale, as PDF draws them (a layout's
    // are already drawn).
    bidcad_render::pen::apply(&mut list, s * sheet.unit_mm);
    let placed = fit.then(|| pdf::placement(space, &b, true, window.is_some(), &sheet, &o));
    if page.upside_down {
        // Turned about the world point at the centre of the plot area, as PDF turns it.
        let c = match placed {
            Some((from, to)) => from + (sheet.printable.center() - to) / s,
            None => half,
        };
        turn_upside_down(&mut list, c);
    }
    let view = match placed {
        Some((from, to)) => {
            // The world point at the image centre, mapped through the same paper origin as PDF.
            let center = from + (half - to) / s;
            raster::View { center, scale: k * s, width, height }
        }
        None => raster::View { center: half, scale: k, width, height },
    };
    let px_per_mm = if lineweights { (k / sheet.unit_mm) as f32 } else { 0.0 };
    let ro = raster::RasterOptions { background: Rgb(255, 255, 255), hairline: 1.0, px_per_mm, antialias: true };
    raster::render_png(&list, &view, &ro).ok_or_else(|| IoError::Format("render failed".into()))
}

fn svg(d: &Drawing, space: &Space, opts: &Value) -> Result<Vec<u8>> {
    let (sheet, page, o) = sheet(d, space, &PdfOptions::from_json(opts))?;
    let window = o.window.filter(|w| !w.is_empty());
    if space.is_paper() && window.is_none() {
        // A layout's sheet at 1:1, as plotted: its plot style table (pens, ends, joins, fills),
        // its lineweights and only the layers that plot.
        let transparency = o.plot_transparency.unwrap_or(page.plot_transparency);
        let table = bidcad_doc::plot_style_table(d, &page.plot_style_table).map(Arc::new);
        let lineweights = o.lineweights.unwrap_or(page.lineweights);
        let tolerance = (0.05 / sheet.unit_mm).max(1e-9);
        let tolerance = if tolerance.is_finite() { tolerance } else { bidcad_render::Options::default().tolerance };
        let ropts = bidcad_render::Options { tolerance, lineweights, plot_style_table: table, transparency, ..bidcad_render::Options::default() };
        let mut list = bidcad_render::build_plot(d, space, &ropts);
        bidcad_render::pen::apply(&mut list, sheet.unit_mm);
        if page.upside_down {
            turn_upside_down(&mut list, sheet.bounds().center());
        }
        let mm = lineweights.then_some(sheet.unit_mm);
        return Ok(crate::svg::export_list_weighted(&list, Some(sheet.bounds()), mm).into_bytes());
    }
    // Model space (or part of a layout's sheet) as plotted: the plot style table, lineweights,
    // and the table's ends, joins and fills at the scale that fits the window (or the extents)
    // on the device's paper.
    let table = bidcad_doc::plot_style_table(d, &page.plot_style_table).map(Arc::new);
    let lineweights = o.lineweights.unwrap_or(true);
    let est = fit_scale(&window.unwrap_or_else(|| d.extents(space)), &sheet, &o);
    // Chord tolerance: about 0.05 mm on paper.
    let tolerance = (0.05 / (sheet.unit_mm * est)).max(1e-9);
    let tolerance = if tolerance.is_finite() { tolerance } else { bidcad_render::Options::default().tolerance };
    let transparency = o.plot_transparency.unwrap_or(page.plot_transparency);
    let ropts = bidcad_render::Options { tolerance, lineweights, plot_style_table: table, transparency, ..bidcad_render::Options::default() };
    let mut list = bidcad_render::build_plot(d, space, &ropts);
    let s = fit_scale(&window.unwrap_or(list.bounds), &sheet, &o);
    bidcad_render::pen::apply(&mut list, s * sheet.unit_mm);
    if page.upside_down {
        let shown = window.unwrap_or(list.bounds);
        if !shown.is_empty() {
            turn_upside_down(&mut list, shown.center());
        }
    }
    let mm = lineweights.then_some(s * sheet.unit_mm);
    Ok(crate::svg::export_list_weighted(&list, window, mm).into_bytes())
}

/// Turn a plot's display list half a turn about world point `c` (plot upside-down): every point
/// mirrored through `c`, infinite lines' directions reversed, plotted glyphs turned with them.
pub fn turn_upside_down(list: &mut bidcad_render::DisplayList, c: Vec2) {
    if !c.is_finite() {
        return;
    }
    let twice = c * 2.0;
    let turn = |p: Vec2| twice - p;
    for v in &mut list.verts {
        *v = turn(*v);
    }
    for v in &mut list.tris {
        *v = turn(*v);
    }
    // An infinite line's second point is its direction: reversed, not mirrored.
    for p in list.prims.iter().filter(|p| matches!(p.kind, bidcad_render::Kind::Infinite { .. })) {
        if let Some(i) = p.range().filter(|r| r.len() >= 2).map(|r| r.start + 1)
            && let Some(v) = list.verts.get_mut(i)
        {
            *v -= twice;
        }
    }
    for t in &mut list.texts {
        t.glyph.origin = turn(t.glyph.origin);
        t.glyph.x = Vec2::ZERO - t.glyph.x;
        t.glyph.y = Vec2::ZERO - t.glyph.y;
        if !t.bounds.is_empty() {
            t.bounds = Bounds2::new(turn(t.bounds.max), turn(t.bounds.min));
        }
    }
    if !list.bounds.is_empty() {
        list.bounds = Bounds2::new(turn(list.bounds.max), turn(list.bounds.min));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bidcad_doc::{Common, EntityKind, Line};
    use bidcad_geom::{Bounds2, Vec2, Vec3};
    use serde_json::json;

    /// Width and height from a PNG's header.
    fn png_size(b: &[u8]) -> (u32, u32) {
        let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        (be(16), be(20))
    }

    fn drawing() -> Drawing {
        let mut d = Drawing::new_metric();
        d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(100.0, 50.0, 0.0) })).unwrap();
        d
    }

    #[test]
    fn png_and_svg_devices() {
        let d = drawing();
        let a4 = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5]});
        let png = plot(&d, &Space::Model, &a4).unwrap();
        assert_eq!(png_size(&png), (1169, 827), "A4 landscape at 100 dpi");
        // Huge sheets at a high resolution are capped.
        let big = json!({"output": "png", "resolution": 2400, "width": 841, "height": 1189});
        let (w, h) = png_size(&plot(&d, &Space::Model, &big).unwrap());
        assert!(f64::from(w) * f64::from(h) <= MAX_PNG_PIXELS * 1.01 && w <= 16384 && h <= 16384);
        let layout = Space::Paper(d.layouts[0].name.clone());
        let svg = String::from_utf8(plot(&d, &layout, &json!({"output": "svg"})).unwrap()).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(plot(&d, &layout, &json!({"output": "png", "resolution": f64::NAN, "margins": [1, 2, 3]})).is_ok());
        assert!(plot(&d, &Space::Model, &json!({"output": "dwf"})).is_err());
        assert!(plot(&d, &Space::Model, &json!({})).unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn model_plot_placement_preserves_centering_and_applies_mm_offsets() {
        let model = Space::Model;
        let bounds = Bounds2::new(Vec2::new(10.0, 20.0), Vec2::new(110.0, 70.0));
        let metric = drawing();
        let metric_sheet = Sheet::from_page(&pdf::page_for(&metric, &model, &PdfOptions::default()).unwrap(), 1.0);
        let centered = PdfOptions::from_json(&json!({"center": true}));
        assert_eq!(
            pdf::placement(&model, &bounds, true, false, &metric_sheet, &PdfOptions::default()),
            (bounds.center(), metric_sheet.printable.center())
        );
        assert_eq!(pdf::placement(&model, &bounds, true, false, &metric_sheet, &centered), (bounds.center(), metric_sheet.printable.center()));
        let moved = PdfOptions::from_json(&json!({"center": false, "offset": [10.0, 20.0]}));
        assert_eq!(
            pdf::placement(&model, &bounds, true, false, &metric_sheet, &moved),
            (bounds.min, metric_sheet.printable.min + Vec2::new(10.0, 20.0))
        );
        let origin = PdfOptions::from_json(&json!({"center": false}));
        assert_eq!(pdf::placement(&model, &bounds, true, false, &metric_sheet, &origin), (bounds.min, metric_sheet.printable.min));
        let negative = PdfOptions::from_json(&json!({"center": false, "offset": [-10.0, -20.0]}));
        assert_eq!(
            pdf::placement(&model, &bounds, true, false, &metric_sheet, &negative),
            (bounds.min, metric_sheet.printable.min - Vec2::new(10.0, 20.0))
        );

        let imperial = Drawing::new_imperial();
        let imperial_sheet = Sheet::from_page(&pdf::page_for(&imperial, &model, &PdfOptions::default()).unwrap(), 25.4);
        assert_eq!(
            pdf::placement(&model, &bounds, true, false, &imperial_sheet, &moved),
            (bounds.min, imperial_sheet.printable.min + Vec2::new(10.0 / 25.4, 20.0 / 25.4))
        );
        assert_eq!(
            pdf::placement(&model, &bounds, true, false, &imperial_sheet, &negative),
            (bounds.min, imperial_sheet.printable.min - Vec2::new(10.0 / 25.4, 20.0 / 25.4))
        );
    }

    #[test]
    fn plot_offsets_keep_default_bytes_and_match_across_pdf_and_png() {
        let d = drawing();
        let model = Space::Model;
        let pdf_default = plot(&d, &model, &json!({})).unwrap();
        let pdf_centered = plot(&d, &model, &json!({"center": true})).unwrap();
        assert_eq!(pdf_default, pdf_centered, "explicit center preserves legacy PDF bytes");

        let png_options = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5]});
        let png_default = plot(&d, &model, &png_options).unwrap();
        let mut centered_png = png_options.clone();
        centered_png["center"] = json!(true);
        assert_eq!(png_default, plot(&d, &model, &centered_png).unwrap(), "explicit center preserves legacy PNG bytes");

        let mut pdf_moved = json!({"center": false, "offset": [10.0, 20.0]});
        let moved_pdf = plot(&d, &model, &pdf_moved).unwrap();
        assert_ne!(pdf_default, moved_pdf);
        pdf_moved["output"] = json!("png");
        pdf_moved["resolution"] = json!(100);
        pdf_moved["width"] = json!(210);
        pdf_moved["height"] = json!(297);
        pdf_moved["landscape"] = json!(true);
        pdf_moved["margins"] = json!([5, 5, 5, 5]);
        let moved_png = plot(&d, &model, &pdf_moved).unwrap();
        assert_ne!(png_default, moved_png);

        let layout = Space::Paper(d.layouts[0].name.clone());
        assert_eq!(plot(&d, &layout, &json!({})).unwrap(), plot(&d, &layout, &json!({"center": false, "offset": [10.0, 20.0]})).unwrap());
    }

    #[test]
    fn invalid_and_unsupported_plot_offsets_are_reported() {
        let d = drawing();
        let model = Space::Model;
        for offset in [json!([1]), json!([1, 2, 3]), json!([1, "2"]), json!([f64::NAN, 2]), json!([100_001, 0])] {
            assert!(plot(&d, &model, &json!({"offset": offset})).is_err());
        }
        let err = plot(&d, &model, &json!({"output": "svg", "center": false, "offset": [0, 0]})).unwrap_err();
        assert!(err.to_string().contains("not supported for SVG"));
        assert!(plot(&d, &model, &json!({"output": "svg", "center": true})).unwrap().starts_with(b"<svg"));
    }
}
