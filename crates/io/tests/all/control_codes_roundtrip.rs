//! `%%` control codes (`%%c`, `%%d`, `%%p`, `%%%`) are display codes: the file keeps them raw.
//! Reading and writing a drawing at every version never expands them, so the text another
//! program reads back is the text it wrote (Q.16 item 3: expansion happens only at glyph lookup).

use bidcad_doc::EntityKind;
use bidcad_dxf::Version;
use bidcad_io::{SaveOptions, read, write_with};

const RAW: &str = "%%c10 H7 45%%d %%p0.1 100%%%";

/// A TEXT and an MTEXT holding the raw codes, as a hand-written DXF.
fn dxf() -> String {
    format!(
        "0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n2.5\n1\n{RAW}\n0\nMTEXT\n8\n0\n10\n0\n20\n10\n40\n2.5\n1\n{RAW}\\P%%C5\n0\nENDSEC\n0\nEOF\n"
    )
}

fn texts(d: &bidcad_doc::Drawing) -> Vec<String> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Text(t) => Some(t.value.clone()),
            EntityKind::MText(m) => Some(m.contents.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn control_codes_survive_every_version_raw() {
    let d = read(dxf().as_bytes(), "c.dxf").unwrap();
    let want = vec![RAW.to_string(), format!("{RAW}\\P%%C5")];
    assert_eq!(texts(&d), want, "read keeps the codes");
    for v in Version::ALL {
        for binary in [false, true] {
            let bytes = write_with(&d, "c.dxf", &SaveOptions { version: Some(v), binary }).unwrap();
            let groups: Vec<String> = bidcad_dxf::parse(&bytes).unwrap().iter().filter(|t| t.code == 1).map(bidcad_dxf::Tag::str).collect();
            assert!(groups.iter().any(|g| g == RAW), "{v:?} binary={binary}: TEXT written raw: {groups:?}");
            assert!(!groups.iter().any(|g| g.contains('\u{2300}') || g.contains('\u{00B0}')), "{v:?}: nothing expanded");
            let back = read(&bytes, "c.dxf").unwrap();
            assert_eq!(texts(&back), want, "{v:?} binary={binary}: read back raw");
        }
    }
}
