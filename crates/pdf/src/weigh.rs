//! How much work a sheet is, before anything is done with it.
//!
//! A small file can ask for endless work: a form that draws ten forms that draw ten forms each, or a stream that
//! unpacks to many gigabytes. Here the instructions of a sheet are counted as often as they would run, and
//! streams are measured without keeping what they unpack to.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use hayro_syntax::Filter;
use hayro_syntax::content::UntypedIter;
use hayro_syntax::object::{Array, Dict, Name, Object, ObjectIdentifier, Stream};
use hayro_syntax::page::{Page, Resources};
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use crate::limits;

/// What a sheet asks for, everything it repeats counted each time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Weight {
    /// Instructions of any kind.
    pub operators: u64,
    /// Those that paint a path.
    pub paths: u64,
    /// Those that write.
    pub texts: u64,
    pub pictures: u64,
}

impl Weight {
    fn add(&mut self, o: Weight, times: u64) {
        let k = |a: u64, b: u64| a.saturating_add(b.saturating_mul(times));
        self.operators = k(self.operators, o.operators);
        self.paths = k(self.paths, o.paths);
        self.texts = k(self.texts, o.texts);
        self.pictures = k(self.pictures, o.pictures);
    }
}

type Outcome<T> = Result<T, String>;

/// What sheets share, so that it is weighed once.
#[derive(Default)]
pub(crate) struct Scales {
    /// `None` while it is weighed: a form that comes to itself again.
    forms: HashMap<ObjectIdentifier, Option<Weight>>,
    /// Pictures that were measured and are not too large.
    pictures: HashSet<ObjectIdentifier>,
    /// Bytes unpacked by the sheet.
    unpacked: u64,
}

pub(crate) fn weigh(page: &Page<'_>, scales: &mut Scales) -> Outcome<Weight> {
    scales.unpacked = 0;
    let raw = page.raw();
    if let Some(s) = raw.get::<Stream<'_>>("Contents") {
        scales.unpack(&s)?;
    } else if let Some(parts) = raw.get::<Array<'_>>("Contents") {
        for s in parts.filter_iter::<Stream<'_>>() {
            scales.unpack(&s)?;
        }
    }
    let mut w = scales.content(page.page_stream().unwrap_or_default(), page.resources(), 0)?;
    if let Some(notes) = raw.get::<Array<'_>>("Annots") {
        for n in notes.filter_iter::<Dict<'_>>() {
            let Some(looks) = n.get::<Dict<'_>>("AP") else { continue };
            let form = looks.get::<Stream<'_>>("N").or_else(|| {
                let states = looks.get::<Dict<'_>>("N")?;
                n.get::<Name<'_>>("AS").and_then(|s| states.get::<Stream<'_>>(s)).or_else(|| states.get::<Stream<'_>>("Off"))
            });
            if let Some(form) = form {
                w.add(scales.form(&form, page.resources(), 0)?, 1);
            }
        }
    }
    check(w)?;
    Ok(w)
}

fn check(w: Weight) -> Outcome<()> {
    if w.operators > limits::OPERATORS { Err("it asks for more drawing than BidCad does for one sheet".into()) } else { Ok(()) }
}

impl Scales {
    fn unpack(&mut self, s: &Stream<'_>) -> Outcome<()> {
        let left = limits::UNPACKED.saturating_sub(self.unpacked);
        let n = unpacked_len(&s.raw_data(), &s.filters(), left).ok_or("it unpacks to more than BidCad reads for one sheet")?;
        self.unpacked = self.unpacked.saturating_add(n);
        Ok(())
    }

    fn content(&mut self, bytes: &[u8], r: &Resources<'_>, depth: usize) -> Outcome<Weight> {
        if depth > limits::NESTING {
            return Err("its parts are nested too deep".into());
        }
        let mut w = Weight::default();
        let mut ops = UntypedIter::new(bytes);
        // The heaviest glyph of the font in use, when its glyphs are small drawings.
        let mut glyph = Weight::default();
        while let Some(op) = ops.next() {
            w.operators = w.operators.saturating_add(1);
            let name = |i: usize| op.operands().nth(i).cloned().and_then(Object::into_name);
            match op.operator.as_ref() {
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"sh" => w.paths = w.paths.saturating_add(1),
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    w.texts = w.texts.saturating_add(1);
                    if glyph.operators > 0 {
                        let letters: usize = op.operands().map(letters).sum();
                        w.add(glyph, letters as u64);
                    }
                }
                b"BI" | b"EI" => w.pictures = w.pictures.saturating_add(1),
                b"Tf" => {
                    glyph = match name(0).and_then(|n| r.fonts.get::<Dict<'_>>(n)) {
                        Some(f) if f.get::<Name<'_>>("Subtype").is_some_and(|t| t.as_ref() == b"Type3") => self.drawn_font(&f, r, depth)?,
                        _ => Weight::default(),
                    }
                }
                b"Do" => {
                    let Some(x) = name(0).and_then(|n| r.x_objects.get::<Stream<'_>>(n)) else { continue };
                    if x.dict().get::<Name<'_>>("Subtype").is_some_and(|t| t.as_ref() == b"Form") {
                        w.add(self.form(&x, r, depth)?, 1);
                    } else {
                        w.pictures = w.pictures.saturating_add(1);
                        self.picture(&x)?;
                    }
                }
                b"gs" => {
                    let mask = name(0).and_then(|n| r.ext_g_states.get::<Dict<'_>>(n)).and_then(|g| g.get::<Dict<'_>>("SMask"));
                    if let Some(form) = mask.and_then(|m| m.get::<Stream<'_>>("G")) {
                        w.add(self.form(&form, r, depth)?, 1);
                    }
                }
                b"scn" | b"SCN" => {
                    let last = op.operands().last().cloned().and_then(Object::into_name);
                    if let Some(p) = last.and_then(|n| r.patterns.get::<Stream<'_>>(n)) {
                        w.add(self.form(&p, r, depth)?, 1);
                    }
                }
                _ => {}
            }
            if w.operators > limits::OPERATORS {
                check(w)?;
            }
        }
        Ok(w)
    }

    /// A form, a pattern or a mask: its content once.
    fn form(&mut self, s: &Stream<'_>, parent: &Resources<'_>, depth: usize) -> Outcome<Weight> {
        let id = s.obj_id();
        let shared = id.obj_number != 0;
        if shared {
            match self.forms.get(&id) {
                Some(Some(w)) => return Ok(*w),
                Some(None) => return Err("a part of it contains itself".into()),
                None => {
                    self.forms.insert(id, None);
                }
            }
        }
        let w = self.form_once(s, parent, depth);
        if shared {
            match &w {
                Ok(w) => self.forms.insert(id, Some(*w)),
                Err(_) => self.forms.remove(&id),
            };
        }
        w
    }

    fn form_once(&mut self, s: &Stream<'_>, parent: &Resources<'_>, depth: usize) -> Outcome<Weight> {
        self.unpack(s)?;
        let own = s.dict().get::<Dict<'_>>("Resources").map(Resources::new);
        let bytes = s.decoded_data().unwrap_or_default();
        self.content(&bytes, own.as_ref().unwrap_or(parent), depth + 1)
    }

    fn drawn_font(&mut self, font: &Dict<'_>, parent: &Resources<'_>, depth: usize) -> Outcome<Weight> {
        let own = font.get::<Dict<'_>>("Resources").map(Resources::new);
        let mut most = Weight::default();
        let Some(glyphs) = font.get::<Dict<'_>>("CharProcs") else { return Ok(most) };
        for k in glyphs.keys().take(limits::GLYPHS) {
            let Some(s) = glyphs.get::<Stream<'_>>(k) else { continue };
            let w = self.form(&s, own.as_ref().unwrap_or(parent), depth)?;
            if w.operators > most.operators {
                most = w;
            }
        }
        // Its instructions count, not what is in it: a letter is a letter.
        Ok(Weight { operators: most.operators.max(1), ..Weight::default() })
    }

    /// A picture that cannot be unpacked in the memory there is.
    fn picture(&mut self, s: &Stream<'_>) -> Outcome<()> {
        let id = s.obj_id();
        if id.obj_number == 0 || self.pictures.insert(id) {
            picture_size(s)?;
        }
        Ok(())
    }
}

/// Width and height of a picture that can be unpacked, or why it cannot be.
pub(crate) fn picture_size(s: &Stream<'_>) -> Outcome<(u32, u32)> {
    let too_large = || String::from("a picture in it is larger than BidCad reads");
    let d = s.dict();
    let side = |long: &str, short: &str| d.get::<u32>(short).or_else(|| d.get::<u32>(long)).unwrap_or(0);
    let (w, h) = (side("Width", "W"), side("Height", "H"));
    let filters = s.filters();
    let fits = |w: u32, h: u32| u64::from(w).checked_mul(u64::from(h)).is_some_and(|n| n <= limits::PIXELS);
    if !fits(w, h) {
        return Err(too_large());
    }
    // Black and white fax: the width can be written in its own parameters.
    if let Some(p) = d.get::<Dict<'_>>("DecodeParms").or_else(|| d.get::<Array<'_>>("DecodeParms")?.filter_iter::<Dict<'_>>().last())
        && !fits(p.get::<u32>("Columns").unwrap_or(0), h.max(1))
    {
        return Err(too_large());
    }
    let raw = s.raw_data();
    if filters.contains(&Filter::JpxDecode)
        && let Some((w, h)) = jpeg2000_size(&raw)
        && !fits(w, h)
    {
        return Err(too_large());
    }
    unpacked_len(&raw, &filters, limits::UNPACKED).ok_or_else(too_large)?;
    Ok((w, h))
}

/// The size in the header of a JPEG 2000 picture: after the markers for its beginning and for the size.
fn jpeg2000_size(b: &[u8]) -> Option<(u32, u32)> {
    let at = b.windows(4).take(4096).position(|w| w == [0xff, 0x4f, 0xff, 0x51])?;
    let n = |i: usize| Some(u32::from_be_bytes(*b.get(at.checked_add(i)?..)?.first_chunk::<4>()?));
    Some((n(8)?.saturating_sub(n(16)?), n(12)?.saturating_sub(n(20)?)))
}

fn letters(o: &Object<'_>) -> usize {
    match o {
        Object::String(s) => s.as_bytes().len(),
        Object::Array(a) => a.filter_iter::<hayro_syntax::object::String<'_>>().map(|s| s.as_bytes().len()).sum(),
        _ => 0,
    }
}

// ---------- the size of unpacked streams ----------

/// Most bytes one packed byte can become.
fn growth(f: Filter) -> u64 {
    match f {
        Filter::FlateDecode => 1040,
        Filter::LzwDecode => 4096,
        Filter::RunLengthDecode => 130,
        _ => 1,
    }
}

/// How many bytes `raw` unpacks to (or a safe guess when it is little anyway); `None` when it is more than `most`.
/// Pictures' own formats count as they are: their size in pixels is checked apart.
pub(crate) fn unpacked_len(raw: &[u8], filters: &[Filter], most: u64) -> Option<u64> {
    let mut data = Cow::Borrowed(raw);
    let mut rest = filters;
    loop {
        // Nothing to fear even if every byte grew as much as it can.
        let bound = rest.iter().fold(data.len() as u64, |n, f| n.saturating_mul(growth(*f)));
        if bound <= most.min(limits::HARMLESS) {
            return Some(bound.min(most));
        }
        let Some((f, after)) = rest.split_first() else {
            return (data.len() as u64 <= most).then_some(data.len() as u64);
        };
        // The last one that grows is only measured.
        let last = after.iter().all(|f| growth(*f) == 1);
        data = match f {
            Filter::FlateDecode if last => return inflated(&data, most, None),
            Filter::LzwDecode if last => return lzw_len(&data, most),
            Filter::RunLengthDecode if last => return run_length_len(&data, most),
            Filter::FlateDecode => {
                let mut out = Vec::new();
                inflated(&data, most, Some(&mut out))?;
                Cow::Owned(out)
            }
            // Packed twice, and not in a way any program does.
            Filter::LzwDecode | Filter::RunLengthDecode => return None,
            Filter::Ascii85Decode => Cow::Owned(ascii85(&data)),
            Filter::AsciiHexDecode => Cow::Owned(ascii_hex(&data)),
            _ => data,
        };
        rest = after;
    }
}

fn inflated(data: &[u8], most: u64, mut keep: Option<&mut Vec<u8>>) -> Option<u64> {
    let zlib = matches!(data, [a, b, ..] if a & 0x0f == 8 && (u16::from(*a) << 8 | u16::from(*b)).is_multiple_of(31));
    let mut state = InflateState::new_boxed(if zlib { DataFormat::ZLibIgnoreChecksum } else { DataFormat::Raw });
    let mut out = vec![0u8; 1 << 16];
    let (mut at, mut n) = (0usize, 0u64);
    loop {
        let r = inflate(&mut state, data.get(at..).unwrap_or_default(), &mut out, MZFlush::None);
        at = at.saturating_add(r.bytes_consumed);
        n = n.saturating_add(r.bytes_written as u64);
        if n > most {
            return None;
        }
        if let Some(k) = keep.as_deref_mut() {
            k.extend_from_slice(out.get(..r.bytes_written).unwrap_or_default());
        }
        match r.status {
            Ok(MZStatus::Ok) if r.bytes_consumed > 0 || r.bytes_written > 0 => {}
            Err(MZError::Buf) if r.bytes_written > 0 => {}
            // The end, or damage: the reader keeps what it got until there as well.
            _ => return Some(n),
        }
    }
}

/// The length alone: of every entry of its table only the length is needed.
fn lzw_len(data: &[u8], most: u64) -> Option<u64> {
    let (mut held, mut bits, mut width) = (0u32, 0u32, 9u32);
    let mut table: Vec<u64> = Vec::new();
    let mut before: Option<u64> = None;
    let mut n = 0u64;
    for b in data {
        held = held << 8 | u32::from(*b);
        bits += 8;
        if bits < width {
            continue;
        }
        bits -= width;
        let code = (held >> bits & ((1 << width) - 1)) as usize;
        held &= (1 << bits) - 1;
        match code {
            256 => {
                table.clear();
                before = None;
            }
            257 => return Some(n),
            _ => {
                let len = match code.checked_sub(258) {
                    None => 1,
                    Some(i) => match table.get(i) {
                        Some(l) => *l,
                        None => before.map_or(1, |l| l + 1),
                    },
                };
                n = n.saturating_add(len);
                if n > most {
                    return None;
                }
                if let Some(l) = before
                    && table.len() < 4096 - 258
                {
                    table.push(l + 1);
                }
                before = Some(len);
            }
        }
        // The width grows one code early, as nearly every file has it; late, the lengths differ little.
        width = match table.len() + 258 + 1 {
            ..512 => 9,
            512..1024 => 10,
            1024..2048 => 11,
            _ => 12,
        };
    }
    Some(n)
}

fn run_length_len(data: &[u8], most: u64) -> Option<u64> {
    let (mut at, mut n) = (0usize, 0u64);
    while let Some(b) = data.get(at) {
        let (skip, out) = match b {
            128 => break,
            0..=127 => (usize::from(*b) + 2, u64::from(*b) + 1),
            _ => (2, 257 - u64::from(*b)),
        };
        at = at.saturating_add(skip);
        n = n.saturating_add(out);
        if n > most {
            return None;
        }
    }
    Some(n)
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let (mut group, mut k) = (0u32, 0);
    for b in data {
        match b {
            b'z' if k == 0 => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                group = group.wrapping_mul(85).wrapping_add(u32::from(b - b'!'));
                k += 1;
                if k == 5 {
                    out.extend_from_slice(&group.to_be_bytes());
                    (group, k) = (0, 0);
                }
            }
            b'~' => break,
            _ => {}
        }
    }
    if k > 1 {
        for _ in k..5 {
            group = group.wrapping_mul(85).wrapping_add(84);
        }
        out.extend(group.to_be_bytes().into_iter().take(k - 1));
    }
    out
}

fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = data.iter().take_while(|b| **b != b'>').filter_map(|b| char::from(*b).to_digit(16)).map(|d| d as u8).collect();
    digits.chunks(2).map(|p| p.first().copied().unwrap_or(0) << 4 | p.get(1).copied().unwrap_or(0)).collect()
}

/// Whether the packed lists of objects in the file unpack to a size that can be read: they are unpacked while the
/// file is opened, before there is a sheet.
pub(crate) fn lists_fit(file: &[u8]) -> bool {
    let mut left = limits::UNPACKED;
    let mut from = 0usize;
    while let Some(at) = find(file, b"stream", from) {
        from = at + 6;
        if at.checked_sub(3).and_then(|a| file.get(a..at)) == Some(b"end") {
            continue;
        }
        let head = file.get(at.saturating_sub(1024)..at).unwrap_or_default();
        let head = rfind(head, b"obj").and_then(|k| head.get(k..)).unwrap_or(head);
        if find(head, b"ObjStm", 0).is_none() && find(head, b"XRef", 0).is_none() {
            continue;
        }
        let body = file.get(from..).unwrap_or_default();
        let body = body.strip_prefix(b"\r\n").or_else(|| body.strip_prefix(b"\n")).unwrap_or(body);
        let end = find(body, b"endstream", 0).unwrap_or(body.len());
        let Some(n) = unpacked_len(body.get(..end).unwrap_or_default(), &[Filter::FlateDecode], left) else { return false };
        left = left.saturating_sub(n);
        from += end;
    }
    true
}

fn find(in_: &[u8], what: &[u8], from: usize) -> Option<usize> {
    in_.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| i + from)
}

fn rfind(in_: &[u8], what: &[u8]) -> Option<usize> {
    in_.windows(what.len()).rposition(|w| w == what)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: u64 = 1 << 40;

    #[test]
    fn measures_what_streams_unpack_to() {
        let plain = vec![7u8; 3_000_000];
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&plain, 6);
        assert_eq!(inflated(&z, ALL, None), Some(3_000_000));
        assert_eq!(inflated(&z, 1_000_000, None), None);
        let raw = miniz_oxide::deflate::compress_to_vec(&plain, 6);
        assert_eq!(inflated(&raw, ALL, None), Some(3_000_000));
        // Packed twice: a few bytes that become many.
        let twice = miniz_oxide::deflate::compress_to_vec_zlib(&miniz_oxide::deflate::compress_to_vec_zlib(&vec![0u8; 300 << 20], 9), 9);
        assert!(twice.len() < 10_000, "{}", twice.len());
        assert_eq!(unpacked_len(&twice, &[Filter::FlateDecode, Filter::FlateDecode], 200 << 20), None);
        assert_eq!(unpacked_len(&twice, &[Filter::FlateDecode, Filter::FlateDecode], 400 << 20), Some(300 << 20));
        assert_eq!(run_length_len(&[129, 9, 0, 1, 128, 5], ALL), Some(129));
        assert_eq!(ascii85(b"87cURDZ~>"), b"Hello");
        assert_eq!(ascii_hex(b"48 65 6c6C6F>"), b"Hello");
        // Cut short, it still ends.
        assert!(inflated(z.get(..z.len() / 2).unwrap(), ALL, None).is_some());
    }

    #[test]
    fn measures_lzw() {
        // Clear, "-----A---B", end: the example of the PDF reference.
        let data = [0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01];
        assert_eq!(lzw_len(&data, ALL), Some(10));
        assert_eq!(lzw_len(&data, 8), None);
    }
}
