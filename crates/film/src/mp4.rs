//! A small MP4 (ISO base media) writer for one video track of images that all last the same:
//!
//! ```text
//! ftyp | mdat (64-bit size, filled in at the end) | moov
//! ```
//!
//! Images go straight to the file; only a few numbers for each stay in memory. Times are counted in ticks
//! of 1/(fps * TICKS) s, so N images at F a second last N/F seconds exactly. The twin of
//! `packages/engine-client/src/video/mp4.ts`.

use std::io::{Result, Seek, SeekFrom, Write};

/// Ticks of each image.
const TICKS: u32 = 512;
/// Seconds from 1904, where the clock of the format begins, to 1970.
const EPOCH: u64 = 2_082_844_800;

const UNITY: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

struct Chunk {
    at: u64,
    images: u32,
}

pub struct Mp4<W> {
    out: W,
    width: u16,
    height: u16,
    fps: u32,
    at: u64,
    /// Where the images begin.
    data: u64,
    sizes: Vec<u32>,
    keys: Vec<u32>,
    chunks: Vec<Chunk>,
    /// The parameter sets of the video.
    sps: Vec<u8>,
    pps: Vec<u8>,
}

/// A box with its size before it.
fn boxed(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&(size as u32).to_be_bytes());
    out.extend_from_slice(name);
    for p in parts {
        out.extend_from_slice(p);
    }
    out
}

fn numbers(values: impl IntoIterator<Item = u32>) -> Vec<u8> {
    values.into_iter().flat_map(u32::to_be_bytes).collect()
}

/// A box that begins with a version (0) and flags.
fn full(name: &[u8; 4], flags: u32, parts: &[&[u8]]) -> Vec<u8> {
    let head = flags.to_be_bytes();
    let all: Vec<&[u8]> = std::iter::once(&head[..]).chain(parts.iter().copied()).collect();
    boxed(name, &all)
}

/// The units of a stream in which each begins after 0 0 1.
fn units(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while let Some(w) = stream.get(i..i + 3) {
        if w == [0, 0, 1] {
            starts.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    let ends = starts.iter().skip(1).copied().chain([stream.len()]);
    let unit = |(from, to): (&usize, usize)| {
        let mut u = stream.get(from + 3..to).unwrap_or_default();
        // The next one begins with more zeros, or these are what fills up the last byte.
        while let Some((0, rest)) = u.split_last() {
            u = rest;
        }
        u
    };
    starts.iter().zip(ends).map(unit).filter(|u| !u.is_empty()).collect()
}

impl<W: Write + Seek> Mp4<W> {
    pub fn new(mut out: W, width: u32, height: u32, fps: u32) -> Result<Mp4<W>> {
        let head = boxed(b"ftyp", &[b"isom", &0x200_u32.to_be_bytes(), b"isomiso2avc1mp41"]);
        out.write_all(&head)?;
        // Size 1: the real one follows in eight bytes.
        out.write_all(&numbers([1]))?;
        out.write_all(b"mdat")?;
        out.write_all(&16_u64.to_be_bytes())?;
        let data = head.len() as u64;
        let side = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
        Ok(Mp4 {
            out,
            width: side(width),
            height: side(height),
            fps: fps.max(1),
            at: data + 16,
            data,
            sizes: Vec::new(),
            keys: Vec::new(),
            chunks: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
        })
    }

    /// The next image, as an encoder gives it.
    pub fn add(&mut self, stream: &[u8]) -> Result<()> {
        let mut image = Vec::with_capacity(stream.len() + 16);
        let mut key = false;
        for u in units(stream) {
            match u.first().map(|b| b & 31) {
                Some(7) => u.clone_into(&mut self.sps),
                Some(8) => u.clone_into(&mut self.pps),
                kind => {
                    key |= kind == Some(5);
                    image.extend_from_slice(&(u.len() as u32).to_be_bytes());
                    image.extend_from_slice(u);
                }
            }
        }
        self.sizes.push(image.len() as u32);
        if key {
            self.keys.push(self.sizes.len() as u32);
        }
        match self.chunks.last_mut().filter(|c| c.images < self.fps) {
            Some(c) => c.images += 1,
            None => self.chunks.push(Chunk { at: self.at, images: 1 }),
        }
        self.at += image.len() as u64;
        self.out.write_all(&image)
    }

    pub fn finish(mut self) -> Result<W> {
        let moov = self.moov();
        self.out.write_all(&moov)?;
        self.out.seek(SeekFrom::Start(self.data + 8))?;
        self.out.write_all(&(self.at - self.data).to_be_bytes())?;
        self.out.seek(SeekFrom::End(0))?;
        self.out.flush()?;
        Ok(self.out)
    }

    fn moov(&self) -> Vec<u8> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let now = u32::try_from(now + EPOCH).unwrap_or(0);
        let (scale, long) = (self.fps * TICKS, (self.sizes.len() as u32).saturating_mul(TICKS));
        let unity = numbers(UNITY);
        let mvhd =
            full(b"mvhd", 0, &[&numbers([now, now, scale, long, 0x10000]), &0x100_u16.to_be_bytes(), &[0; 10], &unity, &[0; 24], &numbers([2])]);
        let size = numbers([u32::from(self.width) << 16, u32::from(self.height) << 16]);
        let tkhd = full(b"tkhd", 3, &[&numbers([now, now, 1, 0, long]), &[0; 16], &unity, &size]);
        // No language.
        let mdhd = full(b"mdhd", 0, &[&numbers([now, now, scale, long]), &[0x55, 0xc4, 0, 0]]);
        let hdlr = full(b"hdlr", 0, &[&[0; 4], b"vide", &[0; 12], b"Video\0"]);
        let dinf = boxed(b"dinf", &[&full(b"dref", 0, &[&numbers([1]), &full(b"url ", 1, &[])])]);
        let minf = boxed(b"minf", &[&full(b"vmhd", 1, &[&[0; 8]]), &dinf, &self.stbl()]);
        let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
        boxed(b"moov", &[&mvhd, &boxed(b"trak", &[&tkhd, &mdia])])
    }

    /// How the decoder is set up.
    fn avcc(&self) -> Vec<u8> {
        let of = |i: usize| self.sps.get(i).copied().unwrap_or(0);
        let mut c = vec![1, of(1), of(2), of(3), 0xff, 0xe1];
        c.extend_from_slice(&(self.sps.len() as u16).to_be_bytes());
        c.extend_from_slice(&self.sps);
        c.push(1);
        c.extend_from_slice(&(self.pps.len() as u16).to_be_bytes());
        c.extend_from_slice(&self.pps);
        // The high profiles tell their colours again: one of four, eight bits each.
        if of(1) >= 100 {
            c.extend_from_slice(&[0xfd, 0xf8, 0xf8, 0]);
        }
        boxed(b"avcC", &[&c])
    }

    fn stbl(&self) -> Vec<u8> {
        let images = self.sizes.len() as u32;
        let (w, h) = (self.width.to_be_bytes(), self.height.to_be_bytes());
        // The colours of high-definition video, not in full range.
        let colr = boxed(b"colr", &[b"nclx", &[0, 1, 0, 1, 0, 1, 0]]);
        let pasp = boxed(b"pasp", &[&numbers([1, 1])]);
        let dots = numbers([0x48_0000, 0x48_0000, 0]);
        let entry = boxed(b"avc1", &[&[0; 6], &[0, 1], &[0; 16], &w, &h, &dots, &[0, 1], &[0; 32], &[0, 24, 0xff, 0xff], &self.avcc(), &colr, &pasp]);
        // Runs of chunks with as many images: first chunk, images, description.
        let mut runs: Vec<[u32; 3]> = Vec::new();
        for (i, c) in self.chunks.iter().enumerate() {
            if runs.last().is_none_or(|r| r[1] != c.images) {
                runs.push([i as u32 + 1, c.images, 1]);
            }
        }
        let stsc = numbers(std::iter::once(runs.len() as u32).chain(runs.into_iter().flatten()));
        let count = self.chunks.len() as u32;
        let large = self.chunks.iter().any(|c| c.at > u64::from(u32::MAX));
        let at = if large {
            let list = self.chunks.iter().flat_map(|c| [(c.at >> 32) as u32, c.at as u32]);
            full(b"co64", 0, &[&numbers(std::iter::once(count).chain(list))])
        } else {
            full(b"stco", 0, &[&numbers(std::iter::once(count).chain(self.chunks.iter().map(|c| c.at as u32)))])
        };
        boxed(
            b"stbl",
            &[
                &full(b"stsd", 0, &[&numbers([1]), &entry]),
                &full(b"stts", 0, &[&numbers([1, images, TICKS])]),
                &full(b"stss", 0, &[&numbers(std::iter::once(self.keys.len() as u32).chain(self.keys.iter().copied()))]),
                &full(b"stsc", 0, &[&stsc]),
                &full(b"stsz", 0, &[&numbers([0, images].into_iter().chain(self.sizes.iter().copied()))]),
                &at,
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_units_of_a_stream_are_found() {
        let s = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 9, 9, 0];
        assert_eq!(units(&s), [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 9, 9]]);
        for s in [&[][..], &[0, 0], &[0, 0, 1], &[1, 2, 3]] {
            assert!(units(s).is_empty(), "{s:?}");
        }
    }
}
