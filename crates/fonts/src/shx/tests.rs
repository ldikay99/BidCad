//! Unit tests of the private helpers (the public reader is tested in `tests/all/shx_fonts.rs`).

use super::*;

fn entry(code: u32) -> Entry {
    Entry { code, start: 0, end: 1 }
}

#[test]
fn code_page_from_lead_bytes_and_codes() {
    assert_eq!(guess_codepage(&[(0x81, 0x9F), (0xE0, 0xFC)], &[entry(0x82A0)]), encoding_rs::SHIFT_JIS);
    assert_eq!(guess_codepage(&[(0x81, 0xFE)], &[entry(0xD6D0)]), encoding_rs::GBK);
    assert_eq!(guess_codepage(&[(0xA1, 0xF9)], &[entry(0xA4A4), entry(0xA440)]), encoding_rs::BIG5);
    // Without ranges, the codes' lead bytes decide.
    assert_eq!(guess_codepage(&[], &[entry(0x82A0), entry(0x9F40)]), encoding_rs::SHIFT_JIS);
    assert_eq!(guess_codepage(&[], &[]), encoding_rs::GBK);
}

#[test]
fn header_variants() {
    let mut v = SIGNATURE.to_vec();
    v.extend_from_slice(b"UNIFONT 1.0\r\n\x1a");
    assert_eq!(header(&v), Ok((ShxKind::Unifont, v.len())));
    let mut v = SIGNATURE.to_vec();
    v.extend_from_slice(b"shapes 1.1\r\n\x1a");
    assert_eq!(header(&v), Ok((ShxKind::Shapes, v.len())));
    // The end-of-header byte must come within the first line.
    let mut v = SIGNATURE.to_vec();
    v.extend_from_slice(&[b' '; 60]);
    v.push(HEADER_END);
    assert_eq!(header(&v), Err(ShxError::NotShx));
}

#[test]
fn arc_points_are_bounded() {
    assert_eq!(arc_points(Vec2::new(0.0, 0.0), 1.0, 0.0, f64::NAN).len(), 1);
    assert_eq!(arc_points(Vec2::new(0.0, 0.0), 1.0, 0.0, 1e300).len(), 64);
    assert_eq!(arc_points(Vec2::new(0.0, 0.0), 1.0, 0.0, std::f64::consts::TAU).len(), 32);
}
