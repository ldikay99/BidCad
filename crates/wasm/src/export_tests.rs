use super::*;
use serde_json::json;

/// A drawing with lines, a circle and text in model space, as the editing engine snapshots it.
fn snapshot() -> Vec<u8> {
    crate::hooks::install();
    let mut s = Session::new();
    s.execute("new", &json!({ "units": "metric" })).unwrap();
    s.cmdline("line 0,0 100,0 100,60").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("circle 50,30 20").unwrap();
    s.execute("text", &json!({ "at": [10, 10], "height": 5, "text": "EXPORT" })).unwrap();
    file::drawing_bytes(&s, "Plan.dxf", &SaveAs::default()).unwrap()
}

fn job(format: &str, params: Value) -> ExportJob {
    ExportJob { format: format.into(), params }
}

fn loaded() -> Exporter {
    let mut x = Exporter::new();
    x.open(&snapshot(), "Plan.dxf").unwrap();
    x
}

/// Width and height from a PNG's header.
fn png_size(b: &[u8]) -> (u32, u32) {
    let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (be(16), be(20))
}

#[test]
fn open_reads_the_snapshot_and_lists_the_layouts() {
    let mut x = Exporter::new();
    assert!(!x.loaded());
    let l = x.open(&snapshot(), "Plan.dxf").unwrap();
    assert!(x.loaded());
    assert_eq!(l.layouts.first().map(String::as_str), Some("Model"));
    assert!(l.layouts.len() >= 2, "a new drawing has at least one layout: {:?}", l.layouts);
    assert_eq!(l.model_entities, 4);
}

#[test]
fn every_format_is_written() {
    let mut x = loaded();
    let pdf = x.render(&job("pdf", json!({ "layout": "Model" }))).unwrap();
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf.mime, "application/pdf");
    assert_eq!(pdf.layout, "Model");
    let png = x.render(&job("png", json!({ "layout": "Model", "resolution": 50 }))).unwrap();
    assert!(png.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(png.mime, "image/png");
    let svg = x.render(&job("svg", json!({ "layout": "Model" }))).unwrap();
    let text = String::from_utf8(svg.bytes).unwrap();
    assert!(text.starts_with("<svg"), "{}", &text[..text.len().min(80)]);
    assert!(text.contains("<polyline") || text.contains("<path"), "the lines are drawn");
    let dxf = x.render(&job("dxf", Value::Null)).unwrap();
    assert!(String::from_utf8_lossy(&dxf.bytes).contains("SECTION"));
    assert_eq!(dxf.mime, "application/dxf");
}

#[test]
fn png_shows_the_drawing_not_a_blank_sheet() {
    let mut x = loaded();
    let drawn = x.render(&job("png", json!({ "layout": "Model", "resolution": 50 }))).unwrap().bytes;
    let mut empty = Exporter::new();
    let mut s = Session::new();
    s.execute("new", &json!({ "units": "metric" })).unwrap();
    empty.open(&file::drawing_bytes(&s, "Empty.dxf", &SaveAs::default()).unwrap(), "Empty.dxf").unwrap();
    let blank = empty.render(&job("png", json!({ "layout": "Model", "resolution": 50 }))).unwrap().bytes;
    assert_eq!(png_size(&drawn), png_size(&blank), "same sheet, same size");
    assert_ne!(drawn, blank, "the drawing's objects are on the sheet");
}

#[test]
fn png_resolution_sets_the_pixel_size() {
    let mut x = loaded();
    let low = png_size(&x.render(&job("png", json!({ "layout": "Model", "resolution": 50 }))).unwrap().bytes);
    let high = png_size(&x.render(&job("png", json!({ "layout": "Model", "resolution": 100 }))).unwrap().bytes);
    assert!(high.0 > low.0 * 19 / 10 && high.0 < low.0 * 21 / 10, "{low:?} -> {high:?}");
}

#[test]
fn layouts_export_their_sheet() {
    let mut x = loaded();
    let layout = x.open(&snapshot(), "Plan.dxf").unwrap().layouts[1].clone();
    let pdf = x.render(&job("pdf", json!({ "layout": layout }))).unwrap();
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf.layout, layout);
    assert!(x.render(&job("svg", json!({ "layout": layout }))).unwrap().bytes.starts_with(b"<svg"));
    let err = x.render(&job("pdf", json!({ "layout": "No Such Layout" }))).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadParams);
}

#[test]
fn plot_parameters_are_the_engine_commands() {
    let mut x = loaded();
    // A window, a paper and a scale as `plot` / `exportpdf` take them.
    let a3 = x
        .render(&job(
            "pdf",
            json!({ "layout": "Model", "paper": "A3", "landscape": true, "plotArea": "window", "window": [[0, 0], [50, 30]], "scale": "1:2", "fit": false }),
        ))
        .unwrap();
    assert!(a3.bytes.starts_with(b"%PDF-"));
    let fitted = x.render(&job("pdf", json!({ "layout": "Model" }))).unwrap();
    assert_ne!(a3.bytes, fitted.bytes);
    // Their refusals come back as the engine words them.
    let e = x.render(&job("pdf", json!({ "layout": "Model", "plotArea": "window" }))).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadParams);
    assert!(e.message.contains("window"), "{}", e.message);
    let e = x.render(&job("png", json!({ "layout": "Model", "scale": -2 }))).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadParams);
}

#[test]
fn a_path_is_ignored_the_file_comes_back() {
    let mut x = loaded();
    let r = x.render(&job("pdf", json!({ "layout": "Model", "path": "/etc/out.pdf" }))).unwrap();
    assert!(r.bytes.starts_with(b"%PDF-"));
}

#[test]
fn dxf_is_written_at_the_version_asked_for_and_reads_back_the_same() {
    let mut x = loaded();
    for v in ["R2000", "R2004", "R2007", "R2010", "R2013", "R2018"] {
        let out = x.render(&job("dxf", json!({ "version": v }))).unwrap().bytes;
        let code = Version::parse(v).unwrap().code();
        assert!(String::from_utf8_lossy(&out).contains(code), "{v} writes $ACADVER {code}");
        let back = bidcad_io::read(&out, "back.dxf").unwrap();
        assert_eq!(back.model.len(), 4, "{v}: every object reads back");
    }
    let binary = x.render(&job("dxf", json!({ "binary": true }))).unwrap().bytes;
    let ascii = x.render(&job("dxf", Value::Null)).unwrap().bytes;
    assert_ne!(binary, ascii, "binary DXF is not the ASCII file");
    assert!(binary.contains(&0), "binary DXF carries binary values");
    assert_eq!(bidcad_io::read(&binary, "back.dxf").unwrap().model.len(), 4);
    // The export is the drawing: written again from what it reads back, it is the same file.
    let first = x.render(&job("dxf", json!({ "version": "R2018" }))).unwrap().bytes;
    let mut again = Exporter::new();
    again.open(&first, "Again.dxf").unwrap();
    assert_eq!(again.render(&job("dxf", json!({ "version": "R2018" }))).unwrap().bytes, first);
}

#[test]
fn bad_jobs_are_refused_with_a_typed_error() {
    let mut x = Exporter::new();
    let e = x.render(&job("pdf", Value::Null)).unwrap_err();
    assert_eq!(e.code, ErrorCode::NoDocument, "nothing loaded yet");
    let mut x = loaded();
    for (j, code) in [
        (job("dwf", Value::Null), ErrorCode::BadParams),
        (job("", Value::Null), ErrorCode::BadParams),
        (job("pdf", json!([1, 2])), ErrorCode::BadParams),
        (job("pdf", json!("A4")), ErrorCode::BadParams),
        (job("dxf", json!({ "version": "R12" })), ErrorCode::BadParams),
        (job("dxf", json!({ "version": 2018 })), ErrorCode::BadParams),
        (job("dxf", json!({ "binary": "yes" })), ErrorCode::BadParams),
        (job("png", json!({ "layout": "Model", "offset": [f64::MAX, 0] })), ErrorCode::BadParams),
        (job("pdf", json!({ "pad": "x".repeat(MAX_PARAMS_JSON) })), ErrorCode::TooLarge),
    ] {
        assert_eq!(x.render(&j).unwrap_err().code, code, "{j:?}");
    }
    // The drawing is still there after refusals.
    assert!(x.render(&job("pdf", json!({ "layout": "Model" }))).is_ok());
    // Formats are matched without case or a leading dot.
    assert!(x.render(&job(".PNG", json!({ "layout": "Model", "resolution": 50 }))).is_ok());
}

#[test]
fn hostile_snapshots_are_errors_not_crashes() {
    let mut x = Exporter::new();
    for (bytes, name) in [
        (&b""[..], "a.dxf"),
        (&b"not a drawing"[..], "a.dxf"),
        (&b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n"[..], "a.dxf"),
        (&b"\x89PNG\r\n\x1a\n"[..], "a.png"),
    ] {
        let e = x.open(bytes, name).unwrap_err();
        assert_eq!(e.code, ErrorCode::Io, "{name}: {}", e.message);
        assert!(!x.loaded());
    }
    let long = "n".repeat(MAX_NAME + 1);
    assert_eq!(x.open(&snapshot(), &long).unwrap_err().code, ErrorCode::TooLarge);
    // Truncated at every few bytes, the snapshot never panics.
    let snap = snapshot();
    for cut in (0..snap.len()).step_by(97) {
        let _ = x.open(&snap[..cut], "cut.dxf");
    }
    // A good snapshot still loads after all that.
    assert!(x.open(&snap, "Plan.dxf").is_ok());
}

#[test]
fn fonts_register_in_the_exporters_own_registry() {
    let mut x = Exporter::new();
    let e = x.register_font("", Vec::new(), b"not a font").unwrap_err();
    assert_eq!(e.code, ErrorCode::BadParams);
    let e = x.register_font("Broken.ttf", Vec::new(), b"not a font").unwrap_err();
    assert_eq!(e.code, ErrorCode::BadParams);
}

#[test]
fn print_makes_a_print_ready_pdf_sized_to_the_paper() {
    let mut x = loaded();
    let r = x.render(&job("print", json!({ "layout": "Model", "paper": "A3", "landscape": true, "plotStyleTable": "monochrome.ctb" }))).unwrap();
    assert!(r.bytes.starts_with(b"%PDF-"));
    assert_eq!(r.mime, "application/pdf");
    assert_eq!(r.layout, "Model");
    let paper = r.paper.clone().unwrap();
    assert_eq!((paper.width_mm, paper.height_mm, paper.landscape, paper.pages), (420.0, 297.0, true, 1));
    let text = String::from_utf8_lossy(&r.bytes);
    assert!(text.contains("/PrintScaling /None"), "printed at 100 %");
    assert!(!text.contains("/OCProperties"), "no PDF layers unless asked");
    // Portrait, and a layout sized by its own page setup.
    let portrait = x.render(&job("print", json!({ "layout": "Model", "paper": "A4", "landscape": false }))).unwrap().paper.unwrap();
    assert_eq!((portrait.width_mm, portrait.height_mm, portrait.landscape), (210.0, 297.0, false));
    let layout = x.open(&snapshot(), "Plan.dxf").unwrap().layouts[1].clone();
    let sheet = x.render(&job("print", json!({ "layout": layout }))).unwrap();
    assert_eq!(sheet.layout, layout);
    assert!(sheet.paper.unwrap().width_mm > 0.0);
    // Exports carry no paper; a bad print job is refused like the command refuses it.
    assert!(x.render(&job("pdf", json!({ "layout": "Model" }))).unwrap().paper.is_none());
    assert_eq!(x.render(&job("print", json!({ "layout": "Model", "paper": "Napkin" }))).unwrap_err().code, ErrorCode::BadParams);
    assert_eq!(PrintPaper::of_pdf(b"not a pdf"), None);
}

#[test]
fn clear_drops_the_drawing() {
    let mut x = loaded();
    x.clear();
    assert!(!x.loaded());
    assert_eq!(x.render(&job("pdf", Value::Null)).unwrap_err().code, ErrorCode::NoDocument);
}

#[test]
fn print_uses_the_model_page_setup_kept_in_the_snapshot() {
    crate::hooks::install();
    let mut s = Session::new();
    s.execute("new", &json!({ "units": "metric" })).unwrap();
    s.cmdline("line 0,0 100,0").unwrap();
    s.cmdline("").unwrap();
    s.execute("pagesetup", &json!({ "layout": "Model", "paper": "A3", "landscape": false })).unwrap();
    let bytes = file::drawing_bytes(&s, "Plan.dxf", &SaveAs::default()).unwrap();
    let mut x = Exporter::new();
    x.open(&bytes, "Plan.dxf").unwrap();
    let paper = x.render(&job("print", json!({ "layout": "Model" }))).unwrap().paper.unwrap();
    assert_eq!((paper.width_mm, paper.height_mm, paper.landscape), (297.0, 420.0, false));
}
