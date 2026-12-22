//! PNG files of 8-bit images (PNG specification, W3C), compressed with `miniz_oxide`.

use super::Image;

/// Bits of the reversed CRC-32 polynomial (PNG specification, annex D).
const POLY: u32 = 0xEDB8_8320;

fn crc(parts: [&[u8]; 2]) -> u32 {
    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { POLY ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = u32::MAX;
    for b in parts.into_iter().flatten() {
        c = table.get(usize::from((c as u8) ^ b)).copied().unwrap_or(0) ^ (c >> 8);
    }
    !c
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Option<()> {
    out.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
    out.extend(kind);
    out.extend(data);
    out.extend(crc([kind, data]).to_be_bytes());
    Some(())
}

/// The image as PNG, without its alpha when every pixel is opaque.
pub(super) fn encode(img: &Image) -> Option<Vec<u8>> {
    if !img.is_valid() {
        return None;
    }
    let opaque = img.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let bpp = if opaque { 3 } else { 4 };
    let row_len = usize::try_from(img.width).ok()?.checked_mul(4)?;
    let mut raw: Vec<u8> = Vec::with_capacity(img.rgba.len());
    for row in img.rgba.chunks_exact(row_len) {
        // Filter 1 (Sub): each byte minus the same channel of the pixel before.
        raw.push(1);
        let mut before = [0u8; 4];
        for p in row.as_chunks::<4>().0 {
            raw.extend(p.iter().zip(before).take(bpp).map(|(v, b)| v.wrapping_sub(b)));
            before = *p;
        }
    }
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    let mut head = Vec::with_capacity(13);
    head.extend(img.width.to_be_bytes());
    head.extend(img.height.to_be_bytes());
    head.extend([8, if opaque { 2 } else { 6 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head)?;
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6))?;
    chunk(&mut out, b"IEND", &[])?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_come_back() {
        for alpha in [255u8, 90] {
            let rgba: Vec<u8> = (0..5 * 3).flat_map(|i| [i as u8 * 13, 200 - i as u8, i as u8, if i == 4 { alpha } else { 255 }]).collect();
            let img = Image { width: 5, height: 3, rgba };
            let png = img.to_png().unwrap();
            assert_eq!(
                tiny_skia::Pixmap::decode_png(&png).unwrap().pixels().iter().filter(|p| p.alpha() == 255).count(),
                if alpha == 255 { 15 } else { 14 }
            );
            let px = tiny_skia::Pixmap::decode_png(&png).unwrap().pixel(1, 2).unwrap();
            assert_eq!([px.red(), px.green(), px.blue()], [11 * 13, 189, 11]);
        }
        assert!(Image { width: 4, height: 4, rgba: vec![0; 3] }.to_png().is_none());
        assert!(Image { width: u32::MAX, height: u32::MAX, rgba: vec![] }.to_png().is_none());
        assert!(Image::default().to_png().is_none());
    }
}
