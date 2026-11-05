//! Plot style tables in plots and exports: the PDF content stream carries the
//! table's colours and pen widths, layout SVG exports follow "Display plot styles", and the
//! page setup's table and flag survive a DXF round trip.

use bidcad_color::Color;
use bidcad_doc::{Common, Drawing, EntityKind, Line, Space};
use bidcad_geom::Vec3;
use bidcad_io::{read_dxf, svg, write_dxf};
use serde_json::json;

fn layout_with_red_line() -> Drawing {
    let mut d = Drawing::new_metric();
    let line = EntityKind::Line(Line { a: Vec3::new(10.0, 10.0, 0.0), b: Vec3::new(100.0, 10.0, 0.0) });
    d.add(&Space::Paper("Layout1".into()), Common { color: Color::Index(1), ..Default::default() }, line).unwrap();
    d
}

/// The uncompressed PDF of Layout1 with extra plot options.
fn pdf_text(d: &Drawing, extra: serde_json::Value) -> String {
    let mut opts = json!({"compress": false});
    if let (Some(o), Some(e)) = (opts.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    let bytes = bidcad_io::plot(d, &Space::Paper("Layout1".into()), &opts).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn pdf_uses_the_page_setup_table() {
    let mut d = layout_with_red_line();
    assert!(pdf_text(&d, json!({})).contains("1 0 0 RG"), "no table: red");
    d.layouts[0].page.plot_style_table = "monochrome.ctb".into();
    let mono = pdf_text(&d, json!({}));
    assert!(mono.contains("0 0 0 RG") && !mono.contains("1 0 0 RG"), "{mono}");
    // The plot's own option replaces the page setup's; "None" plots object colours.
    assert!(pdf_text(&d, json!({"plotStyleTable": "None"})).contains("1 0 0 RG"));
    let gray = pdf_text(&d, json!({"plotStyleTable": "grayscale.ctb"}));
    assert!(!gray.contains("1 0 0 RG") && !gray.contains("0 0 0 RG"), "red prints mid grey: {gray}");
}

#[test]
fn layout_svg_follows_display_plot_styles() {
    let mut d = layout_with_red_line();
    d.layouts[0].page.plot_style_table = "monochrome.ctb".into();
    let space = Space::Paper("Layout1".into());
    assert!(svg::export(&d, &space).contains("#ff0000"));
    d.layouts[0].page.show_plot_styles = true;
    let s = svg::export(&d, &space);
    assert!(!s.contains("#ff0000") && s.contains("#000000"), "{s}");
}

#[test]
fn page_setup_table_and_display_flag_round_trip() {
    let mut d = layout_with_red_line();
    d.layouts[0].page.plot_style_table = "grayscale.ctb".into();
    d.layouts[0].page.show_plot_styles = true;
    let back = read_dxf(write_dxf(&d).as_bytes()).unwrap();
    let page = &back.layout("Layout1").unwrap().page;
    assert_eq!(page.plot_style_table, "grayscale.ctb");
    assert!(page.show_plot_styles);
    assert!(!read_dxf(write_dxf(&layout_with_red_line()).as_bytes()).unwrap().layout("Layout1").unwrap().page.show_plot_styles);
}

#[test]
fn named_plot_styles_round_trip_through_the_plot_style_dictionary() {
    use bidcad_doc::{Layer, PlotStyle, PlotStyleTable};
    let mut d = layout_with_red_line();
    d.layers.push(Layer { plot_style: "Black".into(), ..Layer::new("Walls") });
    let line = |y: f64| EntityKind::Line(Line { a: Vec3::new(0.0, y, 0.0), b: Vec3::new(1.0, y, 0.0) });
    let named = d.add(&Space::Model, Common { plot_style: "Thick".into(), ..Default::default() }, line(0.0)).unwrap();
    let by_layer = d.add(&Space::Model, Common::default(), line(1.0)).unwrap();
    let mut pens = PlotStyleTable::named("pens.stb", "ours", vec![PlotStyle { name: "Thick".into(), lineweight: Some(70), ..PlotStyle::default() }]);
    pens.description = "office pens".into();
    d.plot_style_tables.push(pens.clone());
    let text = write_dxf(&d);
    assert!(text.contains("ACAD_PLOTSTYLENAME") && text.contains("ACDBPLACEHOLDER") && text.contains("ACDBDICTIONARYWDFLT"));
    assert!(text.contains("BIDCAD_PLOTSTYLES"));
    let back = read_dxf(text.as_bytes()).unwrap();
    assert_eq!(back.layer("Walls").unwrap().plot_style, "Black");
    assert_eq!(back.layer("0").unwrap().plot_style, "Normal");
    assert_eq!(back.entity(named).unwrap().common.plot_style, "Thick");
    assert_eq!(back.entity(by_layer).unwrap().common.plot_style, "ByLayer");
    assert_eq!(back.plot_style_tables, vec![pens]);
    // A drawing without named styles still writes the dictionary with Normal, and no tables.
    let plain = write_dxf(&Drawing::new_metric());
    assert!(plain.contains("ACAD_PLOTSTYLENAME") && !plain.contains("BIDCAD_PLOTSTYLES"));
}

#[test]
fn pdf_applies_a_named_table_from_the_drawing() {
    use bidcad_doc::{PlotStyle, PlotStyleTable};
    let mut d = layout_with_red_line();
    let blue = PlotStyleTable::named(
        "blue.stb",
        "",
        vec![PlotStyle { name: "Blue".into(), color: Some(bidcad_color::Rgb(0, 0, 255)), ..PlotStyle::default() }],
    );
    d.plot_style_tables.push(blue);
    let space = Space::Paper("Layout1".into());
    let h = d.space(&space).unwrap().iter().next().unwrap().handle;
    d.modify_entity(h, |e| e.common.plot_style = "Blue".into()).unwrap();
    d.layouts[0].page.plot_style_table = "blue.stb".into();
    let text = pdf_text(&d, json!({}));
    assert!(text.contains("0 0 1 RG") && !text.contains("1 0 0 RG"), "{text}");
}

// ---------- every plot output applies the table (P6.3) ----------

use crate::plot_model_png_scale::decode_rgba;
use bidcad_doc::{Layer, Lineweight, PlotStyle, PlotStyleTable, plotstyle_file};

/// A red and a green line, both in model space and on Layout1.
fn coloured_lines() -> Drawing {
    let mut d = Drawing::new_metric();
    for (space, y) in [(Space::Model, 0.0), (Space::Paper("Layout1".into()), 50.0)] {
        for (aci, dy) in [(1, 0.0), (3, 20.0)] {
            let line = EntityKind::Line(Line { a: Vec3::new(20.0, y + dy + 20.0, 0.0), b: Vec3::new(150.0, y + dy + 20.0, 0.0) });
            d.add(&space, Common { color: Color::Index(aci), ..Default::default() }, line).unwrap();
        }
    }
    d
}

fn plot(d: &Drawing, space: &Space, opts: serde_json::Value) -> Vec<u8> {
    let mut o = json!({"compress": false, "resolution": 100, "paper": "A4", "landscape": true});
    if let (Some(o), Some(e)) = (o.as_object_mut(), opts.as_object()) {
        o.extend(e.clone());
    }
    bidcad_io::plotter::plot(d, space, &o).unwrap()
}

/// Pixels of a PNG plot: (strongly coloured, dark) counts.
fn ink(png: &[u8]) -> (usize, usize) {
    let (_, rows) = decode_rgba(png);
    let mut coloured = 0;
    let mut dark = 0;
    for r in &rows {
        for p in r.chunks(4) {
            let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            if (r - g).abs() > 80 || (g - b).abs() > 80 || (r - b).abs() > 80 {
                coloured += 1;
            }
            if r < 100 && g < 100 && b < 100 {
                dark += 1;
            }
        }
    }
    (coloured, dark)
}

#[test]
fn monochrome_turns_coloured_lines_black_in_pdf_svg_and_png() {
    let d = coloured_lines();
    let layout = Space::Paper("Layout1".into());
    for space in [Space::Model, layout.clone()] {
        let mono = json!({"plotStyleTable": "monochrome.ctb"});
        // PDF
        let pdf = String::from_utf8_lossy(&plot(&d, &space, mono.clone())).into_owned();
        assert!(pdf.contains("0 0 0 RG") && !pdf.contains("1 0 0 RG") && !pdf.contains("0 1 0 RG"), "{space:?}");
        let plain = String::from_utf8_lossy(&plot(&d, &space, json!({}))).into_owned();
        assert!(plain.contains("1 0 0 RG"), "{space:?}: object colours without a table");
        // SVG
        let mut svg_opts = mono.clone();
        svg_opts["output"] = json!("svg");
        let svg = String::from_utf8(plot(&d, &space, svg_opts)).unwrap();
        assert!(svg.contains("#000000") && !svg.contains("#ff0000") && !svg.contains("#00ff00"), "{space:?}: {svg}");
        let plain = String::from_utf8(plot(&d, &space, json!({"output": "svg"}))).unwrap();
        assert!(plain.contains("#ff0000"), "{space:?}");
        // PNG
        let mut png_opts = mono.clone();
        png_opts["output"] = json!("png");
        let (coloured, dark) = ink(&plot(&d, &space, png_opts));
        assert_eq!(coloured, 0, "{space:?}: nothing coloured left");
        assert!(dark > 0, "{space:?}");
        assert!(ink(&plot(&d, &space, json!({"output": "png"}))).0 > 0, "{space:?}: coloured without a table");
    }
}

#[test]
fn a_layouts_page_setup_table_applies_to_its_svg_and_png_plots() {
    let mut d = coloured_lines();
    d.layouts[0].page.plot_style_table = "monochrome.ctb".into();
    let layout = Space::Paper("Layout1".into());
    let svg = String::from_utf8(plot(&d, &layout, json!({"output": "svg"}))).unwrap();
    assert!(!svg.contains("#ff0000"), "{svg}");
    assert_eq!(ink(&plot(&d, &layout, json!({"output": "png"}))).0, 0);
    // The plot's own `plotStyleTable` wins over the page setup's.
    let svg = String::from_utf8(plot(&d, &layout, json!({"output": "svg", "plotStyleTable": "None"}))).unwrap();
    assert!(svg.contains("#ff0000"));
}

/// A colour-dependent table whose colour 1 prints 2 mm wide.
fn thick_red() -> PlotStyleTable {
    PlotStyleTable::color_dependent("thick.ctb", "", |i| (i == 1).then(|| PlotStyle { lineweight: Some(200), ..PlotStyle::default() }))
}

/// The line widths (`w` operator values) of an uncompressed PDF.
fn pdf_widths(pdf: &str) -> Vec<f64> {
    pdf.lines().filter_map(|l| l.strip_suffix(" w")).filter_map(|v| v.trim().parse().ok()).collect()
}

#[test]
fn a_tables_lineweight_override_changes_pdf_png_and_svg_stroke_widths() {
    let mut d = coloured_lines();
    d.plot_style_tables.push(thick_red());
    let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    for space in [Space::Model, Space::Paper("Layout1".into())] {
        let thin = pdf_widths(&String::from_utf8_lossy(&plot(&d, &space, json!({"lineweights": true}))));
        let thick = pdf_widths(&String::from_utf8_lossy(&plot(&d, &space, json!({"lineweights": true, "plotStyleTable": "thick.ctb"}))));
        assert!(max(&thick) > 3.0 * max(&thin).max(0.1), "{space:?}: {thin:?} -> {thick:?}");
        let (_, thin_px) = ink(&plot(&d, &space, json!({"output": "png", "lineweights": true, "plotStyleTable": "monochrome.ctb"})));
        let mut mono_thick = thick_red();
        mono_thick.name = "monothick.ctb".into();
        for st in &mut mono_thick.styles {
            st.color = Some(bidcad_color::Rgb(0, 0, 0));
        }
        let mut d2 = d.clone();
        d2.plot_style_tables.push(mono_thick);
        let (_, thick_px) = ink(&plot(&d2, &space, json!({"output": "png", "lineweights": true, "plotStyleTable": "monothick.ctb"})));
        assert!(thick_px > 2 * thin_px, "{space:?}: {thin_px} -> {thick_px} dark pixels");
        let svg_w = |table: &str| {
            let s = String::from_utf8(plot(&d, &space, json!({"output": "svg", "lineweights": true, "plotStyleTable": table}))).unwrap();
            s.split("stroke-width=\"").skip(1).filter_map(|t| t.split('"').next()?.parse::<f64>().ok()).fold(0.0, f64::max)
        };
        assert!(svg_w("thick.ctb") > 3.0 * svg_w("None"), "{space:?}");
    }
}

#[test]
fn named_styles_on_objects_and_layers_apply_in_every_output() {
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { plot_style: "Blue".into(), ..Layer::new("Walls") });
    let layout = Space::Paper("Layout1".into());
    let line = |y: f64| EntityKind::Line(Line { a: Vec3::new(20.0, y, 0.0), b: Vec3::new(150.0, y, 0.0) });
    // ByLayer on Walls prints Blue; an object naming "Green" prints green.
    d.add(&layout, Common { layer: "Walls".into(), color: Color::Index(1), ..Default::default() }, line(30.0)).unwrap();
    let green = Common { plot_style: "Green".into(), color: Color::Index(1), lineweight: Lineweight::Mm100(25), ..Default::default() };
    d.add(&layout, green, line(60.0)).unwrap();
    d.plot_style_tables.push(PlotStyleTable::named(
        "pens.stb",
        "",
        vec![
            PlotStyle { name: "Blue".into(), color: Some(bidcad_color::Rgb(0, 0, 255)), ..PlotStyle::default() },
            PlotStyle { name: "Green".into(), color: Some(bidcad_color::Rgb(0, 255, 0)), ..PlotStyle::default() },
        ],
    ));
    d.layouts[0].page.plot_style_table = "pens.stb".into();
    let pdf = String::from_utf8_lossy(&plot(&d, &layout, json!({}))).into_owned();
    assert!(pdf.contains("0 0 1 RG") && pdf.contains("0 1 0 RG") && !pdf.contains("1 0 0 RG"));
    let svg = String::from_utf8(plot(&d, &layout, json!({"output": "svg"}))).unwrap();
    assert!(svg.contains("#0000ff") && svg.contains("#00ff00") && !svg.contains("#ff0000"), "{svg}");
    let (_, rows) = decode_rgba(&plot(&d, &layout, json!({"output": "png"})));
    // Hairlines are antialiased: a pixel counts by which channel stands out.
    let stands_out = |p: &[u8], c: usize| (0..3).filter(|i| *i != c).all(|i| i32::from(p[c]) > i32::from(p[i]) + 80);
    let red = rows.iter().flat_map(|r| r.chunks(4)).filter(|p| stands_out(p, 0)).count();
    let blue = rows.iter().flat_map(|r| r.chunks(4)).filter(|p| stands_out(p, 2)).count();
    assert_eq!(red, 0);
    assert!(blue > 0);
}

#[test]
fn a_table_read_from_a_compressed_file_plots_like_the_original() {
    let mut d = coloured_lines();
    let bytes = plotstyle_file::write_table_binary(&thick_red());
    let t = plotstyle_file::read_table_file(&bytes, "imported.ctb").unwrap();
    assert_eq!(t.name, "imported.ctb");
    d.plot_style_tables.push(t);
    let mut original = coloured_lines();
    let mut renamed = thick_red();
    renamed.name = "imported.ctb".into();
    original.plot_style_tables.push(renamed);
    let opts = json!({"lineweights": true, "plotStyleTable": "imported.ctb"});
    assert_eq!(plot(&d, &Space::Model, opts.clone()), plot(&original, &Space::Model, opts));
}

#[test]
fn plot_style_mode_round_trips_through_dxf() {
    for mode in [0, 1] {
        let mut d = Drawing::new_metric();
        d.header.set_i64("PSTYLEMODE", mode);
        let text = write_dxf(&d);
        assert!(text.contains("$PSTYLEMODE"));
        assert_eq!(read_dxf(text.as_bytes()).unwrap().header.i64("PSTYLEMODE", 9), mode);
    }
}

#[test]
fn print_ready_pdf_asks_for_actual_size_and_reports_its_paper() {
    let d = coloured_lines();
    let bytes = plot(&d, &Space::Model, json!({"print": true}));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/PrintScaling /None") && text.contains("/PickTrayByPDFSize true"));
    let sizes = bidcad_io::pdf::media_sizes(&bytes);
    assert_eq!(sizes.len(), 1);
    let (w, h) = sizes[0];
    assert!((w / 72.0 * 25.4 - 297.0).abs() < 0.1 && (h / 72.0 * 25.4 - 210.0).abs() < 0.1, "A4 landscape: {sizes:?}");
    assert!(!String::from_utf8_lossy(&plot(&d, &Space::Model, json!({}))).contains("/PrintScaling"));
    let two = bidcad_io::plot(&d, &Space::Model, &json!({"layouts": ["Model", "Layout1"], "compress": false})).unwrap();
    assert_eq!(bidcad_io::pdf::media_sizes(&two).len(), 2);
    assert!(bidcad_io::pdf::media_sizes(b"/MediaBox [0 0 x y]/MediaBox [0 0 ").is_empty());
}
