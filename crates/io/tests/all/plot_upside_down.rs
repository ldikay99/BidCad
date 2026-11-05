//! Plot upside-down (the page setup's `upside_down`, the plots' `upsideDown`): every plot output
//! turns the plot half a turn on the paper, and the setting and the plot window survive DXF.

use bidcad_doc::{Common, Drawing, EntityKind, Line, Space};
use bidcad_geom::Vec3;
use bidcad_io::{read_dxf, write_dxf};
use serde_json::{Value, json};

use crate::plot_model_png_scale::decode_rgba;

/// A short line near the lower-left corner of model space and of Layout1's sheet.
fn drawing() -> Drawing {
    let mut d = Drawing::new_metric();
    let low = |x: f64, y: f64| EntityKind::Line(Line { a: Vec3::new(x, y, 0.0), b: Vec3::new(x + 40.0, y, 0.0) });
    d.add(&Space::Model, Common::default(), low(0.0, 0.0)).unwrap();
    // A second model line far up and right, so the extents are the rectangle between them.
    d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::new(200.0, 140.0, 0.0), b: Vec3::new(200.0, 141.0, 0.0) })).unwrap();
    d.add(&Space::Paper("Layout1".into()), Common::default(), low(20.0, 20.0)).unwrap();
    d
}

fn plot(d: &Drawing, space: &Space, opts: Value) -> Vec<u8> {
    let mut o = json!({"compress": false, "resolution": 100, "paper": "A4", "landscape": true, "margins": [10, 10, 10, 10]});
    if let (Some(o), Some(e)) = (o.as_object_mut(), opts.as_object()) {
        o.extend(e.clone());
    }
    bidcad_io::plotter::plot(d, space, &o).unwrap()
}

/// The centre of the dark pixels of a PNG plot, as fractions of its width and height.
fn ink_centre(png: &[u8]) -> (f64, f64) {
    let (w, rows) = decode_rgba(png);
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for (y, r) in rows.iter().enumerate() {
        for x in 0..w {
            if r[x * 4] < 128 {
                sx += x as f64;
                sy += y as f64;
                n += 1.0;
            }
        }
    }
    assert!(n > 0.0, "nothing plotted");
    (sx / n / w as f64, sy / n / rows.len() as f64)
}

#[test]
fn png_plots_turn_half_a_turn() {
    let d = drawing();
    for space in [Space::Model, Space::Paper("Layout1".into())] {
        let (x, y) = ink_centre(&plot(&d, &space, json!({"output": "png"})));
        let (ux, uy) = ink_centre(&plot(&d, &space, json!({"output": "png", "upsideDown": true})));
        assert!((x + ux - 1.0).abs() < 0.02 && (y + uy - 1.0).abs() < 0.02, "{space:?}: ({x}, {y}) -> ({ux}, {uy})");
    }
}

/// The `x y m` points of an uncompressed PDF content stream.
fn moves(pdf: &[u8]) -> Vec<(f64, f64)> {
    String::from_utf8_lossy(pdf)
        .lines()
        .filter_map(|l| l.strip_suffix(" m"))
        .filter_map(|l| {
            let mut it = l.split_whitespace().map(|v| v.parse::<f64>().ok());
            Some((it.next()??, it.next()??))
        })
        .collect()
}

#[test]
fn pdf_plots_turn_about_the_plot_area() {
    let d = drawing();
    for space in [Space::Model, Space::Paper("Layout1".into())] {
        let up = plot(&d, &space, json!({}));
        let down = plot(&d, &space, json!({"upsideDown": true}));
        let (w, h) = bidcad_io::pdf::media_sizes(&up)[0];
        let (a, b) = (moves(&up), moves(&down));
        assert_eq!(a.len(), b.len(), "{space:?}");
        // Margins are equal on every side, so the plot area's centre is the page's.
        for ((x, y), (ux, uy)) in a.iter().zip(&b) {
            let ok = |p: f64, q: f64, size: f64| (p + q - size).abs() < 0.5 || (p - (size - q)).abs() < 0.5;
            let mirrored = b.iter().any(|(bx, by)| ok(*x, *bx, w) && ok(*y, *by, h));
            assert!(mirrored, "{space:?}: ({x}, {y}) has no mirror among {b:?} (first {ux}, {uy})");
        }
    }
    // The page setup's setting applies when the plot does not say.
    let mut d = drawing();
    d.layouts[0].page.upside_down = true;
    let layout = Space::Paper("Layout1".into());
    assert_eq!(plot(&d, &layout, json!({})), plot(&drawing(), &layout, json!({"upsideDown": true})));
    assert_ne!(plot(&d, &layout, json!({})), plot(&d, &layout, json!({"upsideDown": false})));
}

#[test]
fn svg_plots_turn_too() {
    let d = drawing();
    let layout = Space::Paper("Layout1".into());
    let up = String::from_utf8(plot(&d, &layout, json!({"output": "svg"}))).unwrap();
    let down = String::from_utf8(plot(&d, &layout, json!({"output": "svg", "upsideDown": true}))).unwrap();
    assert_ne!(up, down);
    let model_up = String::from_utf8(plot(&d, &Space::Model, json!({"output": "svg"}))).unwrap();
    let model_down = String::from_utf8(plot(&d, &Space::Model, json!({"output": "svg", "upsideDown": true}))).unwrap();
    assert_ne!(model_up, model_down);
}

#[test]
fn upside_down_and_the_plot_window_round_trip_through_dxf() {
    for landscape in [false, true] {
        let mut d = drawing();
        let page = &mut d.layouts[0].page;
        page.upside_down = true;
        page.landscape = landscape;
        page.plot_area = "window".into();
        page.window = Some([1.0, 2.0, 30.0, 40.0]);
        let back = read_dxf(write_dxf(&d).as_bytes()).unwrap();
        let p = &back.layout("Layout1").unwrap().page;
        assert!(p.upside_down, "landscape {landscape}");
        assert_eq!(p.landscape, landscape);
        assert_eq!((p.plot_area.as_str(), p.window), ("window", Some([1.0, 2.0, 30.0, 40.0])));
    }
    let plain = read_dxf(write_dxf(&drawing()).as_bytes()).unwrap();
    let p = &plain.layout("Layout1").unwrap().page;
    assert!(!p.upside_down && p.window.is_none());
}
