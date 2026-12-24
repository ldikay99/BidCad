//! PDF.SHEETS and PDF.PICTURE: parameters, answers and plain errors. The reader is a stand-in; the real one has
//! its own tests in `crates/pdf`, and `apps/cli` tests both together.

use bidcad_engine::Session;
use bidcad_engine::cmd::file::{base64_decode, base64_encode};
use bidcad_engine::cmd::pdf::{PdfReader, set_pdf_reader};
use bidcad_pdf::{PdfPicture, PdfSheet, PdfSheets};
use serde_json::{Value, json};

/// A file of two sheets. It has the password `open` when it starts with `locked`.
pub fn install() {
    fn opened(bytes: &[u8], password: Option<&str>) -> Result<(), String> {
        if bytes.starts_with(b"locked") && password != Some("open") { Err("The file is protected with a password.".into()) } else { Ok(()) }
    }
    set_pdf_reader(PdfReader {
        sheets: |bytes, password, which| {
            opened(&bytes, password)?;
            let all = [1, 2].map(|n| PdfSheet { sheet: n, label: format!("A-{n}"), width: 36.0, height: 24.0, ..PdfSheet::default() });
            let sheets = all.into_iter().filter(|s| which.is_empty() || which.contains(&s.sheet)).collect();
            Ok(PdfSheets { count: 2, sheets, ..PdfSheets::default() })
        },
        picture: |bytes, password, sheet, side| {
            opened(&bytes, password)?;
            if sheet > 2 {
                return Err(format!("There is no sheet {sheet}: the file has 2."));
            }
            Ok((PdfPicture { sheet, width: side, height: 8 }, vec![255; side as usize * 8 * 4]))
        },
        convert: |bytes, o| {
            opened(&bytes, o.password.as_deref())?;
            let mut plans: Vec<_> = o.sheets.iter().map(|n| super::pdf_import::plan(*n)).collect();
            if o.leave_out.contains(&bidcad_pdf::PdfPart::Pictures) {
                plans.iter_mut().for_each(|p| p.pictures.clear());
            }
            Ok(plans)
        },
    });
}

pub fn call(s: &mut Session, id: &str, p: Value) -> Result<Value, String> {
    s.execute(id, &p).map_err(|e| e.to_string())
}

#[test]
fn sheets_are_listed_all_or_some() {
    install();
    let mut s = Session::new();
    let data = base64_encode(b"%PDF-1.7");
    let r = call(&mut s, "pdf.sheets", json!({ "data": data })).unwrap();
    assert_eq!((r["count"].clone(), r["sheets"][0]["label"].clone(), r["sheets"].as_array().unwrap().len()), (json!(2), json!("A-1"), 2));
    let r = call(&mut s, "pdf.sheets", json!({ "data": data, "sheets": [2] })).unwrap();
    assert_eq!((r["sheets"][0]["sheet"].clone(), r["sheets"].as_array().unwrap().len()), (json!(2), 1));
    assert!(!s.state().unwrap().is_dirty(), "nothing is added to the drawing");
    // A file by its path.
    let path = std::env::temp_dir().join(format!("bidcad-pdf-plans-{}.pdf", std::process::id()));
    std::fs::write(&path, b"%PDF-1.7").unwrap();
    let r = call(&mut s, "pdf.sheets", json!({ "source": path.to_string_lossy() }));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(r.unwrap()["count"], 2);
}

#[test]
fn a_picture_is_a_png() {
    install();
    let mut s = Session::new();
    let r = call(&mut s, "pdf.picture", json!({ "data": base64_encode(b"%PDF-1.7"), "sheet": 1, "side": 32 })).unwrap();
    assert_eq!((r["width"].clone(), r["height"].clone()), (json!(32), json!(8)));
    assert!(base64_decode(r["data"].as_str().unwrap()).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn what_is_wrong_is_said_in_plain_words() {
    install();
    let mut s = Session::new();
    let locked = base64_encode(b"locked");
    let e = |s: &mut Session, id: &str, p: Value| call(s, id, p).unwrap_err();
    assert!(e(&mut s, "pdf.sheets", json!({})).contains("`path`"));
    assert!(e(&mut s, "pdf.sheets", json!({ "data": "?" })).contains("base64"));
    assert!(e(&mut s, "pdf.sheets", json!({ "data": locked })).contains("protected"));
    assert!(call(&mut s, "pdf.sheets", json!({ "data": locked, "password": "open" })).is_ok());
    for sheets in [json!([0]), json!([1.5]), json!(["A-101"]), json!(-1)] {
        assert!(e(&mut s, "pdf.sheets", json!({ "data": locked, "sheets": sheets })).contains("1 is the first"));
    }
    assert!(e(&mut s, "pdf.picture", json!({ "data": locked })).contains("`sheet`"));
    assert!(e(&mut s, "pdf.picture", json!({ "data": locked, "sheet": 1, "side": 100_000 })).contains("`side`"));
    assert!(e(&mut s, "pdf.picture", json!({ "data": locked, "password": "open", "sheet": 9 })).contains("no sheet 9"));
}
