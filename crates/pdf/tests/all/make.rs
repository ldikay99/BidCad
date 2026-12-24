//! Writes PDF files for the tests.

/// Objects one after the other, numbered from 1; the first is the catalog.
pub fn file(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let table = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for a in at {
        out.extend_from_slice(format!("{a:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

pub fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut o = format!("<< /Length {} {dict} >>\nstream\n", data.len()).into_bytes();
    o.extend_from_slice(data);
    o.extend_from_slice(b"\nendstream");
    o
}

/// A file with a sheet for each content, all of `size` points. `resources` goes to all of them and may name the
/// objects of `more`, which are numbered from 4 on; Helvetica is `/F1`.
pub fn sheets(size: (f64, f64), contents: &[&str], resources: &str, catalog: &str, more: &[Vec<u8>]) -> Vec<u8> {
    let first = 4 + more.len();
    let kids: Vec<String> = (0..contents.len()).map(|i| format!("{} 0 R", first + 2 * i)).collect();
    let mut o: Vec<Vec<u8>> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into_bytes(),
        format!("<< /Type /Pages /Count {} /Kids [{}] >>", contents.len(), kids.join(" ")).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    o.extend_from_slice(more);
    for (i, c) in contents.iter().enumerate() {
        let fonts = if resources.contains("/Font") { "" } else { "/Font << /F1 3 0 R >>" };
        o.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R /Resources << {fonts} {resources} >> >>",
                size.0,
                size.1,
                first + 2 * i + 1
            )
            .into_bytes(),
        );
        o.push(stream("", c.as_bytes()));
    }
    file(&o)
}

/// One sheet of 36 x 24 inches.
pub fn sheet(content: &str) -> Vec<u8> {
    sheets((2592.0, 1728.0), &[content], "", "", &[])
}

/// Text with its lower left corner at a place.
pub fn words(x: f64, y: f64, size: f64, text: &str) -> String {
    format!("BT /F1 {size} Tf {x} {y} Td ({}) Tj ET\n", text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)"))
}
