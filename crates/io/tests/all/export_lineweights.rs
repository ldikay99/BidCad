//! PNG and SVG exports draw lineweights the way the plotted PDF does: lineweights are
//! millimetres of paper, scaled as the default plot of the space prints them, so a heavy line
//! comes out heavier than a thin one (regression: Q.16 item 4, every line was a hairline).

use bidcad_doc::{Common, Drawing, EntityKind, Line, Lineweight, Space};
use bidcad_geom::Vec3;
use bidcad_io::{svg, write};
use serde_json::json;

/// Two 1000-unit horizontal lines: 0.13 mm at y = 0 and 1.00 mm at y = 200.
fn drawing() -> Drawing {
    let mut d = Drawing::new_metric();
    for (y, lw) in [(0.0, 13), (200.0, 100)] {
        let c = Common { lineweight: Lineweight::Mm100(lw), ..Common::default() };
        d.add(&Space::Model, c, EntityKind::Line(Line { a: Vec3::new(0.0, y, 0.0), b: Vec3::new(1000.0, y, 0.0) })).unwrap();
    }
    d
}

/// How many pixels of the column at `x` differ from the top-left (background) pixel, in the
/// band of rows `rows`.
fn thickness(pm: &tiny_skia::Pixmap, x: u32, rows: std::ops::Range<u32>) -> usize {
    let bg = pm.pixel(0, 0).unwrap();
    rows.filter(|y| {
        let p = pm.pixel(x, *y).unwrap();
        let diff = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
        diff(p.red(), bg.red()) + diff(p.green(), bg.green()) + diff(p.blue(), bg.blue()) > 60
    })
    .count()
}

#[test]
fn png_export_draws_heavier_lines_for_heavier_lineweights() {
    let png = write(&drawing(), "a.png").unwrap();
    let pm = tiny_skia::Pixmap::decode_png(&png).unwrap();
    let (w, h) = (pm.width(), pm.height());
    // The heavy line is in the upper half of the image, the thin one in the lower half.
    let heavy = thickness(&pm, w / 2, 0..h / 2);
    let thin = thickness(&pm, w / 2, h / 2..h);
    assert!(thin >= 1, "the thin line is drawn ({thin} px)");
    assert!(heavy >= 4 * thin, "1.00 mm must be much heavier than 0.13 mm: {heavy} px vs {thin} px");
    // Lineweights scale like the plot: on the default model-space sheet (A4 landscape, 6.35 mm
    // margins) the 1000-unit line fits 284.3 mm, 0.2843 mm per unit; the image shows 2.28 px per
    // unit, so about 8 px per mm and 1.00 mm is about 8 px.
    assert!((6..=10).contains(&heavy), "1.00 mm at the plot's scale: {heavy} px");
}

#[test]
fn png_export_with_a_window_keeps_lineweights_on_paper_scale() {
    // A window is plotted on the same sheet as the whole drawing would be, so the image of the
    // window shows the lineweight with about the same pixels (paper mm, not drawing units).
    let d = drawing();
    let all = tiny_skia::Pixmap::decode_png(&write(&d, "a.png").unwrap()).unwrap();
    let win = bidcad_geom::Bounds2::new(bidcad_geom::Vec2::new(400.0, 150.0), bidcad_geom::Vec2::new(600.0, 250.0));
    let zoomed = tiny_skia::Pixmap::decode_png(&bidcad_io::write_framed(&d, "a.png", Some(win)).unwrap()).unwrap();
    let a = thickness(&all, all.width() / 2, 0..all.height() / 2);
    let z = thickness(&zoomed, zoomed.width() / 2, 0..zoomed.height());
    assert!(z >= 4 && z.abs_diff(a) <= 2, "the lineweight stays in paper mm: {z} px vs {a} px");
}

/// The stroke widths of the `<polyline>` elements, in document order.
fn stroke_widths(s: &str) -> Vec<f64> {
    s.split("<polyline").skip(1).filter_map(|e| e.split("stroke-width=\"").nth(1)?.split('"').next()?.parse().ok()).collect()
}

#[test]
fn svg_export_draws_lineweights() {
    let s = svg::export(&drawing(), &Space::Model);
    let w = stroke_widths(&s);
    assert_eq!(w.len(), 2, "{s}");
    let (thin, heavy) = (w[0], w[1]);
    assert!(heavy > 4.0 * thin, "1.00 mm must be much heavier than 0.13 mm: {heavy} vs {thin}");
    // 1.00 mm of paper at the fitted A4 scale (284.3 mm for 1000 units) in drawing units.
    assert!((heavy - 1000.0 / 284.3).abs() < 0.01, "heavy stroke {heavy}");
}

#[test]
fn svg_plot_of_model_space_draws_lineweights() {
    let bytes = bidcad_io::plotter::plot(&drawing(), &Space::Model, &json!({"output": "svg"})).unwrap();
    let w = stroke_widths(&String::from_utf8(bytes).unwrap());
    assert!(w.len() >= 2);
    let (min, max) = w.iter().fold((f64::MAX, 0.0_f64), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    assert!(max > 4.0 * min, "plotted SVG keeps lineweights: {w:?}");
    // Turning lineweights off draws hairlines only.
    let bytes = bidcad_io::plotter::plot(&drawing(), &Space::Model, &json!({"output": "svg", "lineweights": false})).unwrap();
    let w = stroke_widths(&String::from_utf8(bytes).unwrap());
    assert!(w.windows(2).all(|p| (p[0] - p[1]).abs() < 1e-12), "no lineweights: {w:?}");
}

#[test]
fn hostile_lineweights_and_extents_never_panic() {
    let mut d = Drawing::new_metric();
    let c = Common { lineweight: Lineweight::Mm100(u16::MAX), ..Common::default() };
    d.add(&Space::Model, c.clone(), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(1e-9, 0.0, 0.0) })).unwrap();
    d.add(&Space::Model, c, EntityKind::Line(Line { a: Vec3::new(1e11, 0.0, 0.0), b: Vec3::new(-1e11, 1.0, 0.0) })).unwrap();
    assert!(write(&d, "a.png").is_ok());
    assert!(svg::export(&d, &Space::Model).starts_with("<svg"));
}
