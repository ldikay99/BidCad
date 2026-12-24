//! A drawing that was printed to PDF comes back from it: what the reader of PDF files is for.

use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> (bool, Vec<Value>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_bidcad-cli")).args(args).output().unwrap();
    let lines = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    (out.status.success(), lines, String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_printed_drawing_comes_back_at_its_size() {
    let dir = std::env::temp_dir().join(format!("bidcad-cli-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = dir.join("room.pdf");
    let pdf = pdf.to_str().unwrap();
    let plot = format!(r#"plot {{"path":"{pdf}","layout":"Model","paper":"A3","landscape":true,"fit":false,"scale":"1:50"}}"#);
    let (ok, _, err) = run(&[
        "run",
        "--metric",
        "--cmd",
        r#"rectang {"p1":[0,0],"p2":[6000,4000]}"#,
        "--cmd",
        r#"circle {"center":[3000,2000],"radius":750}"#,
        "--cmd",
        r#"text {"at":[500,500],"height":250,"text":"KITCHEN"}"#,
        "--cmd",
        &plot,
    ]);
    assert!(ok, "{err}");

    let (ok, r, err) = run(&["run", "--cmd", &format!(r#"pdf.sheets {{"path":"{pdf}"}}"#)]);
    assert!(ok, "{err}");
    assert_eq!((r[0]["count"].as_u64(), r[0]["sheets"][0]["paper"].as_str()), (Some(1), Some("A3")), "{r:?}");

    let back = dir.join("back.dxf");
    let import = format!(r#"pdf.import {{"path":"{pdf}","sheets":[1],"scale":"1:50","place":[0,0]}}"#);
    let (ok, r, err) = run(&["run", "--metric", "--cmd", &import, "--save", back.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(r[0]["sheets"][0]["views"][0]["ratio"].as_f64(), Some(50.0), "{r:?}");
    let dxf = std::fs::read_to_string(&back).unwrap();
    let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
    let pairs: Vec<(&str, &str)> = lines.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
    // The standard font of a drawing is printed as lines: that is said, and they are on a layer of their own.
    assert_eq!(r[0]["doubts"][0]["about"].as_str(), Some("letters"), "{r:?}");
    assert!(pairs.contains(&("8", "PDF Drawn letters")));
    let circle = pairs.iter().skip_while(|p| **p != ("0", "CIRCLE")).find(|p| p.0 == "40");
    let radius: f64 = circle.unwrap_or_else(|| panic!("no circle: {r:?}")).1.parse().unwrap();
    assert!((radius - 750.0).abs() < 1.0, "{radius}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_is_no_pdf_is_an_error_in_plain_words() {
    let p = std::env::temp_dir().join(format!("bidcad-cli-no-{}.pdf", std::process::id()));
    std::fs::write(&p, b"nothing of the kind").unwrap();
    let (ok, _, err) = run(&["run", "--cmd", &format!(r#"pdf.sheets {{"path":"{}"}}"#, p.to_str().unwrap())]);
    assert!(!ok && err.contains("PDF"), "{err}");
    let _ = std::fs::remove_file(&p);
}
