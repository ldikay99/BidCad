//! PNG files of 8-bit images (PNG specification, W3C), compressed with `miniz_oxide`.

use std::collections::{HashMap, HashSet};

use miniz_oxide::deflate::core::{CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output, create_comp_flags_from_zip_params};

use super::Image;
use super::simplify::Fast;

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

/// The colours of an image in order, when there are 256 at most.
pub(super) fn palette(img: &Image) -> Option<Vec<[u8; 4]>> {
    let mut seen: HashSet<u32, Fast> = HashSet::with_hasher(Fast);
    let mut last = None;
    for p in img.rgba.as_chunks::<4>().0 {
        if last != Some(p) && seen.insert(u32::from_be_bytes(*p)) && seen.len() > 256 {
            return None;
        }
        last = Some(p);
    }
    let mut out: Vec<_> = seen.into_iter().map(u32::to_be_bytes).collect();
    // Transparent ones first: only those need an alpha in the file.
    out.sort_unstable_by_key(|[r, g, b, a]| (*a, *g, *r, *b));
    Some(out)
}

/// The image as PNG: with a palette when it has few colours, else without its alpha when every
/// pixel is opaque.
pub(super) fn encode(img: &Image) -> Option<Vec<u8>> {
    if !img.is_valid() {
        return None;
    }
    let row_len = usize::try_from(img.width).ok()?.checked_mul(4)?;
    let mut raw: Vec<u8> = Vec::with_capacity(img.rgba.len());
    let palette = palette(img);
    let (depth, kind) = if let Some(colors) = &palette {
        let depth = match colors.len() {
            0..=2 => 1,
            3..=4 => 2,
            5..=16 => 4,
            _ => 8u8,
        };
        let place: HashMap<u32, u8, Fast> = colors.iter().map(|c| u32::from_be_bytes(*c)).zip(0..=255).collect();
        for row in img.rgba.chunks_exact(row_len) {
            // Filter 0 (None): neighbouring numbers of a palette say nothing of each other.
            raw.push(0);
            for some in row.as_chunks::<4>().0.chunks(usize::from(8 / depth)) {
                let mut b = 0;
                for (p, shift) in some.iter().zip((0..8 / depth).rev()) {
                    b |= place.get(&u32::from_be_bytes(*p)).copied().unwrap_or(0) << (shift * depth);
                }
                raw.push(b);
            }
        }
        (depth, 3)
    } else {
        let opaque = img.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        for row in img.rgba.chunks_exact(row_len) {
            // Filter 1 (Sub): each byte minus the same channel of the pixel before.
            raw.push(1);
            let mut before = [0u8; 4];
            for p in row.as_chunks::<4>().0 {
                raw.extend(p.iter().zip(before).take(if opaque { 3 } else { 4 }).map(|(v, b)| v.wrapping_sub(b)));
                before = *p;
            }
        }
        (8, if opaque { 2 } else { 6 })
    };
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    let mut head = Vec::with_capacity(13);
    head.extend(img.width.to_be_bytes());
    head.extend(img.height.to_be_bytes());
    head.extend([depth, kind, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head)?;
    if let Some(colors) = &palette {
        chunk(&mut out, b"PLTE", &colors.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect::<Vec<_>>())?;
        let clear: Vec<u8> = colors.iter().map(|c| c[3]).filter(|a| *a < 255).collect();
        if !clear.is_empty() {
            chunk(&mut out, b"tRNS", &clear)?;
        }
    }
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6))?;
    chunk(&mut out, b"IEND", &[])?;
    Some(out)
}

/// About how long the file would be, from an eighth of the image in bands all over it; 0 when it is too
/// small to be worth it.
pub(super) fn guess(img: &Image) -> usize {
    const ROWS: usize = 8;
    let band = usize::try_from(img.width).unwrap_or(0).saturating_mul(4 * ROWS);
    if band == 0 || img.height < 128 || !img.is_valid() {
        return 0;
    }
    let rgba = img.rgba.chunks_exact(band).step_by(8).flatten().copied().collect::<Vec<u8>>();
    let height = u32::try_from(rgba.len() / band * ROWS).unwrap_or(0);
    let some = encode(&Image { width: img.width, height, rgba });
    some.map_or(0, |b| (b.len() as f64 * f64::from(img.height) / f64::from(height.max(1))) as usize)
}

/// An opaque image written a few rows at a time, from the top: it is never whole in memory.
pub(crate) struct Rows {
    out: Vec<u8>,
    zip: Box<CompressorOxide>,
    /// Bytes of a row, and rows that are still to come.
    row: usize,
    left: u32,
}

impl Rows {
    pub(crate) fn new(width: u32, height: u32) -> Option<Rows> {
        let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
        let mut head = Vec::with_capacity(13);
        head.extend(width.to_be_bytes());
        head.extend(height.to_be_bytes());
        head.extend([8, 2, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &head)?;
        let flags = create_comp_flags_from_zip_params(6, 1, 0);
        let row = usize::try_from(width).ok()?.checked_mul(4).filter(|n| *n > 0)?;
        Some(Rows { out, zip: Box::new(CompressorOxide::new(flags)), row, left: height })
    }

    fn pack(&mut self, raw: &[u8], flush: TDEFLFlush) -> Option<()> {
        let mut packed = Vec::new();
        let (status, _) = compress_to_output(&mut self.zip, raw, flush, |b| {
            packed.extend(b);
            true
        });
        let done = if matches!(flush, TDEFLFlush::Finish) { TDEFLStatus::Done } else { TDEFLStatus::Okay };
        if status != done {
            return None;
        }
        if packed.is_empty() { Some(()) } else { chunk(&mut self.out, b"IDAT", &packed) }
    }

    /// Whole rows, four bytes a pixel.
    pub(crate) fn add(&mut self, rgba: &[u8]) -> Option<()> {
        let rows = rgba.chunks_exact(self.row);
        self.left = self.left.checked_sub(u32::try_from(rows.len()).ok()?)?;
        let mut raw = Vec::with_capacity(rgba.len());
        for row in rows {
            raw.push(1);
            let mut before = [0u8; 4];
            for p in row.as_chunks::<4>().0 {
                raw.extend(p.iter().zip(before).take(3).map(|(v, b)| v.wrapping_sub(b)));
                before = *p;
            }
        }
        self.pack(&raw, TDEFLFlush::None)
    }

    /// The file; `None` when rows are missing.
    pub(crate) fn finish(mut self) -> Option<Vec<u8>> {
        if self.left > 0 {
            return None;
        }
        self.pack(&[], TDEFLFlush::Finish)?;
        chunk(&mut self.out, b"IEND", &[])?;
        Some(self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guess_is_near_the_length() {
        let mut x = 1u32;
        let mut noise = |many: u32| {
            x = x.wrapping_mul(0x343F_D5AD).wrapping_add(0x0026_9EC3);
            ((x >> 16) % many) as u8
        };
        for many in [2, 40, 250] {
            let rgba: Vec<u8> = (0..256 * 200).flat_map(|_| [noise(many), 0, 0, 255]).collect();
            let img = Image { width: 256, height: 200, rgba };
            let (real, guess) = (encode(&img).unwrap().len() as f64, guess(&img) as f64);
            assert!((guess / real - 1.0).abs() < 0.2, "{many}: {guess} for {real}");
        }
        assert_eq!([guess(&Image::default()), guess(&Image { width: 4, height: 4, rgba: vec![9; 64] })], [0; 2]);
        assert_eq!(guess(&Image { width: u32::MAX, height: u32::MAX, rgba: vec![] }), 0);
    }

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
        // Many colours, few, and two.
        for (n, step) in [(4096u32, 1u32), (4096, 40), (4096, 2048)] {
            let rgba: Vec<u8> = (0..n).map(|i| i / step).flat_map(|i| [(i & 63) as u8 * 4, (i >> 6) as u8 * 4, 9, 255]).collect();
            let png = Image { width: 64, height: 64, rgba: rgba.clone() }.to_png().unwrap();
            assert_eq!(png[25], if step == 1 { 2 } else { 3 });
            assert_eq!(tiny_skia::Pixmap::decode_png(&png).unwrap().data(), rgba);
        }
        assert!(Image { width: 4, height: 4, rgba: vec![0; 3] }.to_png().is_none());
        assert!(Image { width: u32::MAX, height: u32::MAX, rgba: vec![] }.to_png().is_none());
        assert!(Image::default().to_png().is_none());
    }
}
