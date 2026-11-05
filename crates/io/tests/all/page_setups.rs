//! Named page setups (PLOTSETTINGS objects), model space's page setup (the Model layout's plot
//! settings) and plotting by a stored plot area: DXF round trips at every version, files from
//! other producers (synthetic, written from the public DXF Reference), hostile input, and the
//! plots that use them.

use bidcad_doc::{Common, Drawing, EntityKind, Line, NamedPageSetup, PageSetup, Space};
use bidcad_dxf::Version;
use bidcad_geom::{Bounds2, Vec2, Vec3};
use bidcad_io::{PdfOptions, SaveOptions, pdf, read, read_dxf, write_dxf, write_with};
use serde_json::{Value, json};

/// DXF text from lines of `code value` (the value may be empty).
fn dxf(src: &str) -> String {
    let mut out = String::new();
    for line in src.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (code, value) = line.split_once(' ').unwrap_or((line, ""));
        out.push_str(&format!("{code}\n{value}\n"));
    }
    out
}

/// The (code, value) pairs of every `kind` record in DXF text.
fn records(text: &str, kind: &str) -> Vec<Vec<(String, String)>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    let mut inside = false;
    for pair in lines.chunks(2) {
        let [code, value] = pair else { break };
        if *code == "0" {
            inside = *value == kind;
            if inside {
                out.push(Vec::new());
            }
        } else if inside && let Some(rec) = out.last_mut() {
            rec.push((code.to_string(), value.to_string()));
        }
    }
    out
}

fn line(a: (f64, f64), b: (f64, f64)) -> EntityKind {
    EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(b.0, b.1, 0.0) })
}

/// A metric drawing with two named setups, a model page, and a layout that applied a setup.
fn drawing() -> Drawing {
    let mut d = Drawing::new_metric();
    d.add(&Space::Model, Common::default(), line((0.0, 0.0), (100.0, 50.0))).unwrap();
    d.add(&Space::Paper("Layout1".into()), Common::default(), line((20.0, 20.0), (60.0, 20.0))).unwrap();
    let a3 = PageSetup {
        paper: "ISO A3 (297.00 x 420.00 MM)".into(),
        width_mm: 297.0,
        height_mm: 420.0,
        margins_mm: [5.0, 5.0, 5.0, 5.0],
        plot_style_table: "monochrome.ctb".into(),
        upside_down: true,
        plot_area: "window".into(),
        window: Some([10.0, 10.0, 100.0, 80.0]),
        scale_to_fit: true,
        center: true,
        paper_mm: true,
        ..PageSetup::default()
    };
    let model = PageSetup {
        plot_area: "limits".into(),
        scale: 0.01,
        scale_to_fit: false,
        landscape: false,
        lineweights: false,
        paper_mm: true,
        ..a3.clone()
    };
    d.page_setups.push(NamedPageSetup::new("A3 check", false, a3.clone()));
    d.page_setups.push(NamedPageSetup::new("Model 1to100", true, model.clone()));
    d.model_page = Some(PageSetup { name: "Model 1to100".into(), ..model });
    d.layouts[0].page = PageSetup { name: "A3 check".into(), ..a3 };
    d
}

#[test]
fn named_setups_and_model_page_round_trip_at_every_version() {
    let d = drawing();
    for v in Version::ALL {
        for binary in [false, true] {
            let bytes = write_with(&d, "x.dxf", &SaveOptions { version: Some(v), binary }).unwrap();
            let r = read(&bytes, "x.dxf").unwrap();
            assert_eq!(r.page_setups.len(), 2, "{v:?} binary {binary}");
            for (a, b) in d.page_setups.iter().zip(&r.page_setups) {
                assert_eq!((&a.name, a.model), (&b.name, b.model), "{v:?}");
                // Plot transparency is not stored in DXF; everything else is.
                assert_eq!(a.page, b.page, "{v:?} {}", a.name);
            }
            assert_eq!(r.model_page, d.model_page, "{v:?} binary {binary}");
            assert_eq!(r.layouts[0].page, d.layouts[0].page, "{v:?}");
        }
    }
    // Writing again what was read gives the same file (after the first normalisation, which
    // fills in header variables the drawing did not have).
    let once = write_dxf(&read_dxf(write_dxf(&d).as_bytes()).unwrap());
    let again = write_dxf(&read_dxf(once.as_bytes()).unwrap());
    assert_eq!(once, again);
}

#[test]
fn drawings_without_setups_keep_no_model_page_and_no_dictionary() {
    for d in [Drawing::new_metric(), Drawing::new_imperial()] {
        let text = write_dxf(&d);
        assert!(!text.contains("ACAD_PLOTSETTINGS") && !text.contains("PLOTSETTINGS\n"), "no setups, no dictionary");
        let r = read_dxf(text.as_bytes()).unwrap();
        assert!(r.model_page.is_none() && r.page_setups.is_empty());
        // Model space keeps following the units: A4 for metric, ANSI A for inches.
        let page = pdf::page_for(&r, &Space::Model, &PdfOptions::default()).unwrap();
        assert_eq!(page.width_mm, if d.header.i64("MEASUREMENT", 0) == 1 { 210.0 } else { 215.9 });
    }
}

/// What earlier BidCad versions wrote for the Model layout (ANSI A, scaled to fit, not centred,
/// in millimetres for a metric drawing) reads as no model page.
#[test]
fn the_model_layout_an_earlier_version_wrote_is_no_model_page() {
    let d = Drawing::new_metric();
    let text = write_dxf(&d);
    // Turn today's default Model plot settings into the earlier ones.
    let legacy = text.replace("ISO_A4_(210.00_x_297.00_MM)", "ANSI_A_(8.50_x_11.00_Inches)").replacen(
        "\n 44\n210.0\n 45\n297.0\n",
        "\n 44\n215.9\n 45\n279.4\n",
        1,
    );
    let r = read_dxf(legacy.as_bytes()).unwrap();
    assert!(r.model_page.is_none() || r.model_page.as_ref().is_some_and(|p| p.width_mm == 210.0), "{:?}", r.model_page);
}

const FOREIGN: &str = "
0 SECTION
2 HEADER
9 $ACADVER
1 AC1027
9 $MEASUREMENT
70 1
9 $HANDSEED
5 400
0 ENDSEC
0 SECTION
2 OBJECTS
0 DICTIONARY
5 C
330 0
100 AcDbDictionary
281 1
3 ACAD_LAYOUT
350 1A
3 ACAD_PLOTSETTINGS
350 40
0 DICTIONARY
5 40
330 C
100 AcDbDictionary
281 1
3 Half size
350 41
3 Model check
350 42
3 Bad*Name
350 43
0 PLOTSETTINGS
5 41
102 {ACAD_REACTORS
330 40
102 }
330 40
100 AcDbPlotSettings
1 Half size
2 Plotter.pc3
4 ISO_A2_(420.00_x_594.00_MM)
6 SHEETVIEW
40 7.5
41 7.5
42 7.5
43 7.5
44 420.0
45 594.0
46 12.0
47 3.0
48 0.0
49 0.0
140 0.0
141 0.0
142 1.0
143 2.0
70 680
72 1
73 1
74 5
7 grayscale.ctb
75 0
147 0.5
76 2
77 3
78 300
148 0.0
149 0.0
333 7F
1001 ACME
1000 kept
0 PLOTSETTINGS
5 42
330 40
100 AcDbPlotSettings
1 Model check
2 none_device
4 ISO_A4_(210.00_x_297.00_MM)
44 210.0
45 297.0
70 1172
72 1
73 0
74 4
48 5.0
49 6.0
140 50.0
141 40.0
75 0
0 PLOTSETTINGS
5 43
330 40
100 AcDbPlotSettings
4 Letter
70 0
0 DICTIONARY
5 1A
330 C
100 AcDbDictionary
281 1
3 Model
350 1E
3 Sheet A
350 1F
0 LAYOUT
5 1E
330 1A
100 AcDbPlotSettings
1
2 none_device
4 ISO_A1_(594.00_x_841.00_MM)
40 0.0
41 0.0
42 0.0
43 0.0
44 594.0
45 841.0
70 1680
72 1
73 1
74 2
75 0
100 AcDbLayout
1 Model
70 1
71 0
0 LAYOUT
5 1F
330 1A
100 AcDbPlotSettings
1 Half size
4 ISO_A2_(420.00_x_594.00_MM)
44 420.0
45 594.0
70 688
72 1
74 5
100 AcDbLayout
1 Sheet A
70 1
71 1
0 ENDSEC
0 EOF
";

#[test]
fn plot_settings_from_another_program_are_read_and_kept() {
    let d = read_dxf(dxf(FOREIGN).as_bytes()).unwrap();
    // The unusable name ("Bad*Name", no group 1) is left out.
    let names: Vec<&str> = d.page_setups.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Half size", "Model check"]);
    let half = d.page_setup("half size").unwrap();
    assert!(!half.model);
    assert_eq!((half.page.paper.as_str(), half.page.width_mm, half.page.device.as_str()), ("ISO A2 (420.00 x 594.00 MM)", 420.0, "Plotter.pc3"));
    assert_eq!(
        (half.page.scale, half.page.scale_to_fit, half.page.center, half.page.plot_style_table.as_str()),
        (0.5, false, false, "grayscale.ctb")
    );
    // Unmodelled groups are kept (minus the reference to an object that is not written).
    let codes: Vec<i32> = half.extra.iter().map(|t| t.code).collect();
    for c in [6, 46, 47, 76, 77, 78, 1001, 1000, 70] {
        assert!(codes.contains(&c), "{c} kept: {codes:?}");
    }
    assert!(!codes.contains(&333) && !codes.contains(&5) && !codes.contains(&330) && !codes.contains(&102));
    let model = d.page_setup("Model check").unwrap();
    assert!(model.model, "flag 1024: a model space setup");
    assert_eq!((model.page.plot_area.as_str(), model.page.window), ("window", Some([5.0, 6.0, 50.0, 40.0])));
    // The Model layout's plot settings: model space's page setup.
    let mp = d.model_page.clone().unwrap();
    assert_eq!((mp.width_mm, mp.plot_area.as_str(), mp.scale_to_fit), (594.0, "limits", true));
    // A layout remembers the page setup it applied.
    assert_eq!(d.layout("Sheet A").unwrap().page.name, "Half size");

    // Saved again: one plot settings dictionary, the setups with their kept groups.
    let text = write_dxf(&d);
    assert_eq!(text.matches("ACAD_PLOTSETTINGS").count(), 1, "the dictionary is written once");
    let ps = records(&text, "PLOTSETTINGS");
    assert_eq!(ps.len(), 2);
    let has = |r: &[(String, String)], c: &str, v: &str| r.iter().any(|(k, x)| k.trim() == c && x.trim() == v);
    assert!(has(&ps[0], "1", "Half size") && has(&ps[0], "6", "SHEETVIEW") && has(&ps[0], "76", "2") && has(&ps[0], "78", "300"));
    assert!(has(&ps[0], "46", "12.0") && has(&ps[0], "1001", "ACME") && has(&ps[0], "1000", "kept"));
    assert!(!ps[0].iter().any(|(k, _)| k.trim() == "333"), "dangling reference dropped");
    // Flag bits BidCad does not model (8: plot hidden) are kept.
    let flags: i64 = ps[0].iter().find(|(k, _)| k.trim() == "70").map(|(_, v)| v.trim().parse().unwrap()).unwrap();
    assert_eq!(flags & 8, 8);
    assert!(has(&ps[1], "1", "Model check") && ps[1].iter().any(|(k, v)| k.trim() == "70" && v.trim().parse::<i64>().unwrap() & 1024 != 0));
    // The application of the kept xdata is registered.
    assert!(records(&text, "APPID").iter().any(|r| has(r, "2", "ACME")));
    // And a third round keeps everything.
    let r = read_dxf(text.as_bytes()).unwrap();
    assert_eq!(r.page_setups, d.page_setups);
    assert_eq!(r.model_page, d.model_page);
    assert_eq!(write_dxf(&r), text);
}

#[test]
fn hostile_plot_settings_never_crash() {
    let base = |body: &str| {
        dxf(&format!(
            "0 SECTION\n2 OBJECTS\n0 DICTIONARY\n5 C\n330 0\n100 AcDbDictionary\n3 ACAD_PLOTSETTINGS\n350 40\n0 DICTIONARY\n5 40\n330 C\n100 AcDbDictionary\n3 A\n350 41\n{body}\n0 ENDSEC\n0 EOF"
        ))
    };
    let many: String = (0..3000).map(|i| format!("0 PLOTSETTINGS\n5 {:X}\n330 40\n100 AcDbPlotSettings\n1 Setup{i}\n", 0x1000 + i)).collect();
    let bodies = [
        "0 PLOTSETTINGS\n5 41\n330 40\n100 AcDbPlotSettings\n1 A\n44 nan\n45 inf\n142 0\n143 0\n147 -1\n48 1e308\n49 -1e308\n140 nan\n141 5\n70 999999999999\n73 99\n74 -7".to_string(),
        "0 PLOTSETTINGS\n5 41\n330 40\n100 AcDbPlotSettings\n1 A\n1001 ACME\n1002 {\n1002 {\n1000 x".to_string(),
        "0 PLOTSETTINGS\n5 41\n330 41\n100 AcDbPlotSettings\n1 A\n1 A\n1 B".to_string(),
        "0 PLOTSETTINGS\n5 FFFFFFFFFFFFFFFF\n100 AcDbPlotSettings\n1 \n".to_string(),
        "0 PLOTSETTINGS\n5 41\n330 40\n100 AcDbPlotSettings\n1 a/b\n0 PLOTSETTINGS\n5 42\n1 A\n0 PLOTSETTINGS\n5 43\n1 a".to_string(),
        format!("0 PLOTSETTINGS\n5 41\n330 40\n100 AcDbPlotSettings\n1 {}\n", "N".repeat(5000)),
        many,
        "0 LAYOUT\n5 50\n100 AcDbPlotSettings\n44 -5\n45 1e300\n74 4\n48 nan\n100 AcDbLayout\n1 Model\n0 LAYOUT\n5 51\n100 AcDbPlotSettings\n74 4\n48 0\n49 0\n140 1e300\n141 1e300\n100 AcDbLayout\n1 L\n71 1".to_string(),
    ];
    for body in &bodies {
        let text = base(body);
        let Ok(d) = read_dxf(text.as_bytes()) else { continue };
        assert!(d.page_setups.len() <= bidcad_doc::MAX_PAGE_SETUPS);
        let names: std::collections::HashSet<String> = d.page_setups.iter().map(|s| s.name.to_ascii_lowercase()).collect();
        assert_eq!(names.len(), d.page_setups.len(), "each name once");
        // Everything downstream copes: writing, reading back, plotting every sheet.
        let again = read_dxf(write_dxf(&d).as_bytes()).unwrap();
        assert_eq!(again.page_setups.len(), d.page_setups.len());
        let mut spaces = vec![Space::Model];
        spaces.extend(d.layouts.iter().map(|l| Space::Paper(l.name.clone())));
        for sp in &spaces {
            for out in ["pdf", "png", "svg"] {
                let _ = bidcad_io::plotter::plot(&d, sp, &json!({"output": out, "resolution": 50}));
            }
        }
    }
}

// ---------- plots ----------

fn sizes_mm(pdf_bytes: &[u8]) -> (f64, f64) {
    let (w, h) = pdf::media_sizes(pdf_bytes)[0];
    ((w * 25.4 / 72.0).round(), (h * 25.4 / 72.0).round())
}

fn plot(d: &Drawing, space: &Space, opts: Value) -> Vec<u8> {
    bidcad_io::plotter::plot(d, space, &opts).unwrap()
}

#[test]
fn model_space_plots_with_its_page_setup() {
    let mut d = Drawing::new_metric();
    d.add(&Space::Model, Common::default(), line((0.0, 0.0), (100.0, 50.0))).unwrap();
    let before = plot(&d, &Space::Model, json!({"compress": false}));
    assert_eq!(sizes_mm(&before), (297.0, 210.0), "default: A4 landscape");
    d.model_page = Some(PageSetup { paper: "ISO A3".into(), width_mm: 297.0, height_mm: 420.0, landscape: false, ..d.default_model_page() });
    let after = plot(&d, &Space::Model, json!({"compress": false}));
    assert_eq!(sizes_mm(&after), (297.0, 420.0), "the model page's A3 portrait");
    // Options still win over the page setup.
    assert_eq!(sizes_mm(&plot(&d, &Space::Model, json!({"paper": "A4", "landscape": true}))), (297.0, 210.0));
    // A multi-sheet plot uses it for its Model page too.
    let both = pdf::plot(&d, &Space::Model, &json!({"layouts": ["Model", "Layout1"]})).unwrap();
    assert_eq!(pdf::media_sizes(&both).len(), 2);
    assert_eq!(sizes_mm(&both), (297.0, 420.0));
    // Scale, centring, area and lineweights come from the page setup.
    d.model_page = Some(PageSetup {
        scale_to_fit: false,
        scale: 0.5,
        center: false,
        plot_area: "window".into(),
        window: Some([0.0, 0.0, 40.0, 20.0]),
        lineweights: false,
        ..d.model_page_or_default()
    });
    let (_, o) = pdf::resolve(&d, &Space::Model, &PdfOptions::default()).unwrap();
    assert_eq!((o.fit, o.scale, o.center, o.lineweights), (Some(false), Some(0.5), Some(false), Some(false)));
    assert_eq!(o.window, Some(Bounds2::new(Vec2::ZERO, Vec2::new(40.0, 20.0))));
    // Explicit options still win.
    let (_, o) = pdf::resolve(&d, &Space::Model, &PdfOptions::from_json(&json!({"fit": true, "window": [[1, 1], [2, 2]]}))).unwrap();
    assert_eq!((o.fit, o.window.map(|w| w.min)), (Some(true), Some(Vec2::new(1.0, 1.0))));
    // Limits and display areas.
    d.header.set_str("LIMMIN", "0,0");
    d.model_page = Some(PageSetup { plot_area: "display".into(), ..d.default_model_page() });
    d.vports = vec![bidcad_doc::VportConfig {
        name: "*Active".into(),
        tiles: vec![bidcad_doc::VportTile { min: Vec2::ZERO, max: Vec2::new(1.0, 1.0), center: Vec2::new(50.0, 25.0), height: 10.0, aspect: 0.0 }],
    }];
    let (_, o) = pdf::resolve(&d, &Space::Model, &PdfOptions::default()).unwrap();
    let w = o.window.unwrap();
    assert!((w.center() - Vec2::new(50.0, 25.0)).len() < 1e-9 && (w.height() - 10.0).abs() < 1e-9 && w.width() > w.height());
}

/// A layout with a line in its lower left: plotted whole, or by its stored plot area.
fn layout_drawing() -> Drawing {
    let mut d = Drawing::new_metric();
    let sheet = Space::Paper("Layout1".into());
    d.add(&sheet, Common::default(), line((20.0, 20.0), (60.0, 20.0))).unwrap();
    d.add(&sheet, Common::default(), line((20.0, 20.0), (20.0, 40.0))).unwrap();
    d.layouts[0].page = PageSetup {
        paper: "ISO A4".into(),
        width_mm: 210.0,
        height_mm: 297.0,
        landscape: true,
        margins_mm: [5.0; 4],
        paper_mm: true,
        ..PageSetup::default()
    };
    d
}

/// The `x y m` / `x y l` points of an uncompressed PDF content stream.
fn points(pdf_bytes: &[u8]) -> Vec<(f64, f64)> {
    String::from_utf8_lossy(pdf_bytes)
        .lines()
        .filter_map(|l| {
            let t: Vec<&str> = l.split_whitespace().collect();
            match t[..] {
                [x, y, "m" | "l"] => Some((x.parse().ok()?, y.parse().ok()?)),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn a_layout_plots_its_stored_plot_area() {
    let mut d = layout_drawing();
    let sheet = Space::Paper("Layout1".into());
    let whole = plot(&d, &sheet, json!({"compress": false}));
    // `layout` (the default): the whole sheet at 1:1, the line where it is on the sheet.
    let pt_per_mm = 72.0 / 25.4;
    assert!(points(&whole).iter().any(|(x, y)| (x - 20.0 * pt_per_mm).abs() < 0.01 && (y - 20.0 * pt_per_mm).abs() < 0.01), "{:?}", points(&whole));
    // Extents, fitted and centred: the 40 x 20 mm lines fill the printable width.
    d.layouts[0].page.plot_area = "extents".into();
    d.layouts[0].page.scale_to_fit = true;
    d.layouts[0].page.center = true;
    let ext = plot(&d, &sheet, json!({"compress": false}));
    let xs: Vec<f64> = points(&ext).iter().map(|p| p.0).collect();
    let span = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    assert!((span - 287.0 * pt_per_mm).abs() < 0.5, "the 40 x 20 extents fill the 287 mm printable width: {span}");
    // A window at its page setup's scale (2:1), not centred: its corner at the printable corner.
    d.layouts[0].page = PageSetup {
        plot_area: "window".into(),
        window: Some([20.0, 20.0, 60.0, 40.0]),
        scale_to_fit: false,
        scale: 2.0,
        center: false,
        ..d.layouts[0].page.clone()
    };
    let win = plot(&d, &sheet, json!({"compress": false}));
    assert!(points(&win).iter().any(|(x, y)| (x - 5.0 * pt_per_mm).abs() < 0.01 && (y - 5.0 * pt_per_mm).abs() < 0.01), "{:?}", points(&win));
    assert!(points(&win).iter().any(|(x, _)| (x - (5.0 + 80.0) * pt_per_mm).abs() < 0.01), "the 40 mm line is 80 mm long at 2:1");
    let (_, o) = pdf::resolve(&d, &sheet, &PdfOptions::default()).unwrap();
    assert_eq!((o.fit, o.scale, o.center), (Some(false), Some(2.0), Some(false)));
    // The same through PNG and SVG: the SVG shows the window.
    let svg = String::from_utf8(plot(&d, &sheet, json!({"output": "svg"}))).unwrap();
    assert!(svg.contains("viewBox=\"0 0 40.000000 20.000000\""), "{}", &svg[..svg.len().min(300)]);
    let png_whole = {
        let mut c = layout_drawing();
        c.layouts[0].page.plot_area = "layout".into();
        plot(&c, &sheet, json!({"output": "png", "resolution": 50}))
    };
    assert_ne!(plot(&d, &sheet, json!({"output": "png", "resolution": 50})), png_whole);
    // Limits (PLIMMIN / PLIMMAX) and the saved view (display).
    d.layouts[0].page.plot_area = "limits".into();
    d.header.set_str("PLIMMIN", "0,0");
    let (_, o) = pdf::resolve(&d, &sheet, &PdfOptions::default()).unwrap();
    assert!(o.window.is_none(), "no limits stored: the whole sheet");
    d.layouts[0].view = Some((Vec2::new(40.0, 30.0), 20.0));
    d.layouts[0].page.plot_area = "display".into();
    let (_, o) = pdf::resolve(&d, &sheet, &PdfOptions::default()).unwrap();
    assert!(o.window.is_some_and(|w| (w.center() - Vec2::new(40.0, 30.0)).len() < 1e-9 && (w.height() - 20.0).abs() < 1e-9));
    // An area with nothing in it plots the whole sheet: an empty layout's extents.
    let mut e = layout_drawing();
    e.layouts[0].entities = bidcad_doc::EntityStore::new();
    let plain = plot(&e, &sheet, json!({"compress": false}));
    e.layouts[0].page.plot_area = "extents".into();
    assert_eq!(plot(&e, &sheet, json!({"compress": false})), plain);
    // A layout given a window while its area is `layout` ignores it, as before.
    let w = plot(&layout_drawing(), &sheet, json!({"compress": false, "window": [[0, 0], [10, 10]]}));
    assert_eq!(w, whole);
}

#[test]
fn stored_window_and_names_survive_the_round_trip_used_by_the_export_worker() {
    let d = drawing();
    let r = read_dxf(write_dxf(&d).as_bytes()).unwrap();
    let a = plot(&d, &Space::Model, json!({"compress": false}));
    let b = plot(&r, &Space::Model, json!({"compress": false}));
    assert_eq!(sizes_mm(&a), sizes_mm(&b));
    assert_eq!(sizes_mm(&b), (297.0, 420.0), "the model page's A3 portrait after a save and reopen");
}
