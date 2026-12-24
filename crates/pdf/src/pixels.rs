//! The pixels of a picture on a sheet, as a PNG file.

use hayro::hayro_interpret::{Image, ImageData, LumaData, Paint};

use crate::plan::PlanPicture;

/// Pixels along the longer side of a picture that comes in: a letter sheet at 270 dots an inch.
const SIDE: u32 = 3_000;

/// `None`: it could not be decoded.
pub(crate) fn picture(image: &Image<'_, '_>) -> Option<PlanPicture> {
    let (w, h) = (image.width(), image.height());
    let long = w.max(h).max(1);
    let want = (long > SIDE).then(|| {
        let of = |v: u32| (u64::from(v) * u64::from(SIDE) / u64::from(long)).max(1) as u32;
        (of(w), of(h))
    });
    let mut out = None;
    match image {
        Image::Stencil(s) => s.with_stencil(
            |mask, paint| {
                let color = if let Paint::Color(c) = paint {
                    let c = c.to_rgba().to_rgba8();
                    [c[0], c[1], c[2]]
                } else {
                    [0; 3]
                };
                let color: Vec<u8> = color.repeat(mask.data.len());
                out = encode(mask.width, mask.height, &color, 3, Some(&mask));
            },
            want,
        ),
        Image::Raster(r) => r.with_rgba(
            |image, alpha| {
                out = match &image {
                    ImageData::Rgb(i) => encode(i.width, i.height, &i.data, 3, alpha.as_ref()),
                    ImageData::Luma(i) => encode(i.width, i.height, &i.data, 1, alpha.as_ref()),
                }
            },
            want,
        ),
    }
    out
}

/// `alpha` can have another size than the picture.
fn encode(width: u32, height: u32, data: &[u8], channels: usize, alpha: Option<&LumaData>) -> Option<PlanPicture> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || data.len() < w.checked_mul(h)?.checked_mul(channels)? {
        return None;
    }
    let alpha = alpha.filter(|a| a.width > 0 && a.height > 0 && a.data.iter().any(|v| *v < 255));
    let mut rows = Vec::with_capacity(h * (1 + w * (channels + usize::from(alpha.is_some()))));
    for (y, row) in data.chunks_exact(w * channels).take(h).enumerate() {
        rows.push(0);
        let Some(a) = alpha else {
            rows.extend_from_slice(row);
            continue;
        };
        let line = (y * a.height as usize / h) * a.width as usize;
        for (x, pixel) in row.chunks_exact(channels).enumerate() {
            rows.extend_from_slice(pixel);
            rows.push(a.data.get(line + x * a.width as usize / w).copied().unwrap_or(255));
        }
    }
    let kind = match (channels, alpha.is_some()) {
        (1, false) => 0,
        (1, true) => 4,
        (_, false) => 2,
        (_, true) => 6,
    };
    Some(PlanPicture { width, height, png: base64(&png(width, height, kind, &rows)), path: String::new() })
}

fn png(width: u32, height: u32, kind: u8, rows: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let sum = crc(out.get(from..).unwrap_or_default());
        out.extend_from_slice(&sum.to_be_bytes());
    };
    let head = [&width.to_be_bytes()[..], &height.to_be_bytes()[..], &[8, kind, 0, 0, 0]].concat();
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(rows, 6));
    chunk(b"IEND", &[]);
    out
}

fn crc(data: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|n| (0..8).fold(n as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }));
    !data.iter().fold(!0, |c, b| table.get(((c ^ u32::from(*b)) & 0xFF) as usize).copied().unwrap_or(0) ^ (c >> 8))
}

fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for three in data.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            let digit = DIGITS.get((bits >> (18 - 6 * i) & 63) as usize).copied().unwrap_or(b'A');
            out.push(if i <= three.len() { char::from(digit) } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_and_digits_are_the_standard_ones() {
        assert_eq!(crc(b"IEND"), 0xAE42_6082);
        assert_eq!([base64(b"f"), base64(b"fo"), base64(b"foo"), base64(b"")], ["Zg==", "Zm8=", "Zm9v", ""]);
    }

    #[test]
    fn a_picture_with_less_data_than_it_says_is_none() {
        assert!(encode(10, 10, &[0; 30], 3, None).is_none());
        assert!(encode(0, 10, &[], 3, None).is_none());
        let p = encode(2, 1, &[1, 2], 1, None).unwrap();
        assert_eq!((p.width, p.height), (2, 1));
    }
}
