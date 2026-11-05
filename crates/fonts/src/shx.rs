//! Compiled shape fonts: a reader for the binary single-stroke font files drawings name in their
//! text styles (`romans.shx`, a big font for East Asian text, a Unicode font), written from the
//! publicly documented shape description language and file layout only.
//!
//! Three file variants share one header line (a fixed signature, the variant word, a version,
//! then CR LF and the DOS end-of-file byte 0x1A):
//! - **shapes** (a regular shape font): first, last and count of shapes (`u16` little endian),
//!   an index of `(shape number, definition length)` pairs, then the definitions in index order.
//! - **unifont** (a Unicode font): the shape count (`u32`), the font information definition
//!   (`u16` length + bytes), then `(shape number, length, definition)` records. Shape numbers
//!   are Unicode code points.
//! - **bigfont** (a big font for double-byte code pages): three `u16` values (the second is the
//!   shape count, the third the number of lead-byte ranges), the lead-byte ranges, then an index of
//!   `(code, length, file offset)` records. Codes are the double-byte character codes of a code page.
//!
//! Every definition is the shape's name (zero-terminated) followed by its specification bytes,
//! which end with byte 0. Shape 0 is the font information: the font's name, then how many vector
//! units capitals rise above the baseline and descenders drop below it, and the font modes.
//!
//! The specification bytes ([`glyph`]) are vectors (a length nibble and one of 16 directions)
//! and special codes (pen up/down, scale, push/pop, subshapes, displacements, octant, fractional
//! and bulge arcs, and a vertical-text-only flag). Glyphs are decoded on first use and cached.
//!
//! Everything here reads hostile bytes: sizes, counts, offsets, recursion and work per glyph are
//! bounded, and a malformed file is an error, never a panic.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use bidcad_geom::Vec2;

mod glyph;
pub mod registry;

pub use glyph::ShxGlyph;
pub use registry::{find, list, register, register_with_aliases, registered_big_fonts, unregister};

/// Largest shape font file read (the biggest real big fonts are a few megabytes).
pub const MAX_SHX_BYTES: usize = 16 << 20;
/// Most shapes one file may hold (shape numbers are 16-bit).
pub const MAX_SHAPES: usize = 65_536;
/// Most lead-byte ranges a big font may declare.
pub const MAX_RANGES: usize = 256;
/// Most glyphs decoded and kept per font (the cache is cleared when it fills).
const MAX_CACHED_GLYPHS: usize = 70_000;

/// The signature every compiled shape file starts with: a product tag the format fixed in its
/// first version, kept as bytes (it is a format sentinel, not a name we show).
const SIGNATURE: [u8; 11] = [0x41, 0x75, 0x74, 0x6F, 0x43, 0x41, 0x44, 0x2D, 0x38, 0x36, 0x20];
/// The DOS end-of-file byte that closes the header line.
const HEADER_END: u8 = 0x1A;
/// The longest header line accepted (signature, variant word, version, CR LF, 0x1A).
const MAX_HEADER: usize = 40;

/// Which variant of the format a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShxKind {
    /// A regular shape font: shape numbers are single-byte character codes.
    Shapes,
    /// A Unicode font: shape numbers are Unicode code points.
    Unifont,
    /// A big font: shape numbers are double-byte codes of an East Asian code page.
    BigFont,
}

/// Why a file is not a usable shape font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShxError {
    /// Larger than [`MAX_SHX_BYTES`].
    TooLarge,
    /// The file does not start with the compiled shape file signature.
    NotShx,
    /// A shape file of a kind this reader does not know.
    UnknownKind,
    /// The file ends before its index or definitions.
    Truncated,
    /// The file has no font information (shape 0): a plain shape library, not a font.
    NotAFont,
    /// The file declares more than [`MAX_SHAPES`] shapes or [`MAX_RANGES`] ranges.
    TooMany,
    /// The font holds no drawable shape.
    Empty,
}

impl std::fmt::Display for ShxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(f, "the shape font is larger than {} MB", MAX_SHX_BYTES >> 20),
            Self::NotShx => write!(f, "not a compiled shape font"),
            Self::UnknownKind => write!(f, "an unknown kind of compiled shape file"),
            Self::Truncated => write!(f, "the shape font file is cut short"),
            Self::NotAFont => write!(f, "a shape library without font information, not a text font"),
            Self::TooMany => write!(f, "the shape font declares more shapes than BidCad reads"),
            Self::Empty => write!(f, "the shape font has no characters"),
        }
    }
}

impl std::error::Error for ShxError {}

/// Whether `bytes` start like a compiled shape file (cheap: the signature only).
pub fn is_shx(bytes: &[u8]) -> bool {
    bytes.starts_with(&SIGNATURE)
}

/// One entry of the index: a shape number and where its specification bytes are.
#[derive(Clone, Copy, Debug)]
struct Entry {
    code: u32,
    start: usize,
    end: usize,
}

/// A parsed compiled shape font: its index and metrics; glyphs are decoded on demand.
pub struct ShxFont {
    kind: ShxKind,
    /// The font's own name (from its font information), possibly empty.
    name: String,
    /// Vector units a capital letter rises above the baseline (the text height), at least 1.
    above: u8,
    /// Vector units descenders drop below the baseline.
    below: u8,
    /// Font modes (bit 1: the font also draws vertical text).
    modes: u8,
    bytes: Vec<u8>,
    /// Sorted by code; the first definition of a code wins.
    index: Vec<Entry>,
    /// Lead bytes of the big font's double-byte codes.
    lead_ranges: Vec<(u8, u8)>,
    /// The code page a big font's codes belong to.
    codepage: Option<&'static encoding_rs::Encoding>,
    glyphs: Mutex<HashMap<u32, Option<Arc<ShxGlyph>>>>,
}

impl std::fmt::Debug for ShxFont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShxFont")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("above", &self.above)
            .field("below", &self.below)
            .field("shapes", &self.index.len())
            .finish()
    }
}

/// Little-endian `u16` at `at`.
fn le16(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([*s.first()?, *s.get(1)?]))
}

/// Little-endian `u32` at `at`.
fn le32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?]))
}

/// The variant word of the header line and where the data after it starts.
fn header(bytes: &[u8]) -> Result<(ShxKind, usize), ShxError> {
    if !is_shx(bytes) {
        return Err(ShxError::NotShx);
    }
    let line = bytes.get(..MAX_HEADER.min(bytes.len())).unwrap_or_default();
    let end = line.iter().position(|b| *b == HEADER_END).ok_or(ShxError::NotShx)?;
    let words = line.get(SIGNATURE.len()..end).unwrap_or_default();
    let word: Vec<u8> = words.iter().take_while(|b| b.is_ascii_alphabetic()).map(u8::to_ascii_lowercase).collect();
    let kind = match word.as_slice() {
        b"shapes" => ShxKind::Shapes,
        b"unifont" => ShxKind::Unifont,
        b"bigfont" => ShxKind::BigFont,
        _ => return Err(ShxError::UnknownKind),
    };
    Ok((kind, end + 1))
}

/// Splits a definition at `start..end` into its name and the range of its specification bytes.
fn split_definition(bytes: &[u8], start: usize, end: usize) -> Option<(String, usize, usize)> {
    let def = bytes.get(start..end)?;
    let nul = def.iter().position(|b| *b == 0)?;
    let name = String::from_utf8_lossy(def.get(..nul)?).chars().take(255).collect();
    Some((name, start + nul + 1, end))
}

/// The metric bytes of the font information shape: above, below, modes.
fn font_info(bytes: &[u8], start: usize, end: usize) -> Option<(String, u8, u8, u8)> {
    let (name, s, e) = split_definition(bytes, start, end)?;
    let spec = bytes.get(s..e)?;
    let above = spec.first().copied().unwrap_or(0);
    let below = spec.get(1).copied().unwrap_or(0);
    let modes = spec.get(2).copied().unwrap_or(0);
    Some((name, above, below, modes))
}

impl ShxFont {
    /// Parse a compiled shape font. The bytes are kept; glyphs are decoded when first drawn.
    pub fn parse(bytes: Vec<u8>) -> Result<ShxFont, ShxError> {
        if bytes.len() > MAX_SHX_BYTES {
            return Err(ShxError::TooLarge);
        }
        let (kind, data) = header(&bytes)?;
        let mut font = ShxFont {
            kind,
            name: String::new(),
            above: 0,
            below: 0,
            modes: 0,
            bytes: Vec::new(),
            index: Vec::new(),
            lead_ranges: Vec::new(),
            codepage: None,
            glyphs: Mutex::new(HashMap::new()),
        };
        let (entries, info) = match kind {
            ShxKind::Shapes => parse_shapes(&bytes, data)?,
            ShxKind::Unifont => parse_unifont(&bytes, data)?,
            ShxKind::BigFont => {
                let (entries, info, ranges) = parse_bigfont(&bytes, data)?;
                font.lead_ranges = ranges;
                (entries, info)
            }
        };
        let (name, above, below, modes) = info.ok_or(ShxError::NotAFont)?;
        font.name = name;
        // A zero height would make every glyph infinitely large: such a file still draws at a
        // nominal height instead of failing.
        font.above = above.max(1);
        font.below = below;
        font.modes = modes;
        let mut index: Vec<Entry> = entries.into_iter().filter(|e| e.code != 0 && e.end > e.start).collect();
        index.sort_by_key(|e| e.code);
        index.dedup_by_key(|e| e.code);
        if index.is_empty() {
            return Err(ShxError::Empty);
        }
        font.index = index;
        if kind == ShxKind::BigFont {
            font.codepage = Some(guess_codepage(&font.lead_ranges, &font.index));
        }
        font.bytes = bytes;
        Ok(font)
    }

    pub fn kind(&self) -> ShxKind {
        self.kind
    }
    /// The font's own name, from its font information (may be empty).
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Vector units from the baseline to the top of a capital letter (the text height).
    pub fn above(&self) -> f64 {
        f64::from(self.above)
    }
    /// Vector units below the baseline.
    pub fn below(&self) -> f64 {
        f64::from(self.below)
    }
    /// Whether the font also has vertical-text forms.
    pub fn vertical(&self) -> bool {
        self.modes & 2 != 0
    }
    /// How many shapes the font defines (without the font information).
    pub fn len(&self) -> usize {
        self.index.len()
    }
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }
    /// The code page of a big font's codes (`None` for other kinds).
    pub fn codepage(&self) -> Option<&'static str> {
        self.codepage.map(encoding_rs::Encoding::name)
    }
    /// Whether the font defines shape `code`.
    pub fn has_shape(&self, code: u32) -> bool {
        self.spec_range(code).is_some()
    }

    fn spec_range(&self, code: u32) -> Option<(usize, usize)> {
        let i = self.index.binary_search_by_key(&code, |e| e.code).ok()?;
        let e = self.index.get(i)?;
        split_definition(&self.bytes, e.start, e.end).map(|(_, s, end)| (s, end))
    }

    /// The specification bytes of shape `code` (after its name).
    pub(crate) fn spec(&self, code: u32) -> Option<&[u8]> {
        let (s, e) = self.spec_range(code)?;
        self.bytes.get(s..e)
    }

    /// The decoded glyph of shape `code` in vector units (cached).
    pub fn shape(&self, code: u32) -> Option<Arc<ShxGlyph>> {
        if let Some(g) = self.glyphs.lock().unwrap_or_else(PoisonError::into_inner).get(&code) {
            return g.clone();
        }
        let g = self.spec(code).map(|spec| Arc::new(glyph::decode(self, spec)));
        let mut cache = self.glyphs.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED_GLYPHS {
            cache.clear();
        }
        cache.insert(code, g.clone());
        g
    }

    /// The shape numbers that may draw `c` in this font, best first.
    fn codes_for(&self, c: char) -> Vec<u32> {
        let u = u32::from(c);
        match self.kind {
            ShxKind::BigFont => {
                let Some(enc) = self.codepage else { return Vec::new() };
                let mut buf = [0u8; 4];
                let (bytes, _, errors) = enc.encode(c.encode_utf8(&mut buf));
                if errors {
                    return Vec::new();
                }
                match bytes.as_ref() {
                    [b] => vec![u32::from(*b)],
                    [hi, lo] => vec![u32::from(*hi) << 8 | u32::from(*lo)],
                    _ => Vec::new(),
                }
            }
            ShxKind::Unifont | ShxKind::Shapes => {
                // The `%%d`, `%%p` and `%%c` symbols: Unicode fonts use their code points, and
                // regular fonts conventionally put them right after the ASCII range.
                let (unicode, legacy): (&[u32], u32) = match c {
                    '°' => (&[0xB0], 127),
                    '±' => (&[0xB1], 128),
                    '⌀' => (&[0x2300, 0x2205, 0xD8], 129),
                    _ => (&[], 0),
                };
                if legacy == 0 {
                    return vec![u];
                }
                let mut v: Vec<u32> = Vec::with_capacity(4);
                if self.kind == ShxKind::Shapes {
                    v.push(legacy);
                    v.extend_from_slice(unicode);
                } else {
                    v.extend_from_slice(unicode);
                    v.push(legacy);
                }
                v
            }
        }
    }

    /// The glyph that draws `c`, if the font has one.
    pub fn glyph_for(&self, c: char) -> Option<Arc<ShxGlyph>> {
        self.codes_for(c).into_iter().find(|code| self.has_shape(*code)).and_then(|code| self.shape(code))
    }
}

type Parsed = (Vec<Entry>, Option<(String, u8, u8, u8)>);

/// A regular shape font: `first, last, count`, `count` × `(number, length)`, then the definitions.
fn parse_shapes(b: &[u8], at: usize) -> Result<Parsed, ShxError> {
    let count = usize::from(le16(b, at.saturating_add(4)).ok_or(ShxError::Truncated)?);
    let index_at = at.checked_add(6).ok_or(ShxError::Truncated)?;
    let mut pos = index_at.checked_add(count.checked_mul(4).ok_or(ShxError::TooMany)?).ok_or(ShxError::Truncated)?;
    if pos > b.len() {
        return Err(ShxError::Truncated);
    }
    let mut entries = Vec::with_capacity(count.min(MAX_SHAPES));
    let mut info = None;
    for i in 0..count {
        let rec = index_at + i * 4;
        let (Some(code), Some(len)) = (le16(b, rec), le16(b, rec + 2)) else { break };
        let end = pos.checked_add(usize::from(len)).ok_or(ShxError::Truncated)?;
        if end > b.len() {
            break; // cut short: keep what was read
        }
        if code == 0 {
            info = info.or_else(|| font_info(b, pos, end));
        } else {
            entries.push(Entry { code: u32::from(code), start: pos, end });
        }
        pos = end;
    }
    Ok((entries, info))
}

/// A Unicode font: `count: u32`, the font information (`u16` length + bytes), then records of
/// `(number: u16, length: u16, definition)`.
fn parse_unifont(b: &[u8], at: usize) -> Result<Parsed, ShxError> {
    let count = le32(b, at).ok_or(ShxError::Truncated)?;
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count > MAX_SHAPES.saturating_add(1) {
        return Err(ShxError::TooMany);
    }
    let info_len = usize::from(le16(b, at + 4).ok_or(ShxError::Truncated)?);
    let info_at = at + 6;
    let info_end = info_at.checked_add(info_len).ok_or(ShxError::Truncated)?;
    if info_end > b.len() {
        return Err(ShxError::Truncated);
    }
    let info = font_info(b, info_at, info_end);
    let mut pos = info_end;
    let mut entries = Vec::with_capacity(count.min(MAX_SHAPES));
    while entries.len() < count && entries.len() < MAX_SHAPES {
        let (Some(code), Some(len)) = (le16(b, pos), le16(b, pos + 2)) else { break };
        let start = pos + 4;
        let end = start.checked_add(usize::from(len)).ok_or(ShxError::Truncated)?;
        if end > b.len() {
            break;
        }
        entries.push(Entry { code: u32::from(code), start, end });
        pos = end;
    }
    Ok((entries, info))
}

/// A big font: three `u16` values (the shape count is the second), the lead-byte ranges, then
/// `(code: u16, length: u16, offset: u32)` records pointing anywhere in the file.
fn parse_bigfont(b: &[u8], at: usize) -> Result<(Vec<Entry>, Option<(String, u8, u8, u8)>, Vec<(u8, u8)>), ShxError> {
    let first = usize::from(le16(b, at).ok_or(ShxError::Truncated)?);
    let shapes = usize::from(le16(b, at + 2).ok_or(ShxError::Truncated)?);
    let nranges = usize::from(le16(b, at + 4).ok_or(ShxError::Truncated)?);
    if nranges > MAX_RANGES {
        return Err(ShxError::TooMany);
    }
    let ranges_at = at + 6;
    let index_at = ranges_at + nranges * 4;
    let mut ranges = Vec::with_capacity(nranges);
    for i in 0..nranges {
        let (Some(lo), Some(hi)) = (le16(b, ranges_at + i * 4), le16(b, ranges_at + i * 4 + 2)) else {
            return Err(ShxError::Truncated);
        };
        // Ranges name lead bytes; some files store them as full codes (lead byte high).
        let lead = |v: u16| if v > 0xFF { (v >> 8) as u8 } else { (v & 0xFF) as u8 };
        let (a, z) = (lead(lo), lead(hi));
        ranges.push((a.min(z), a.max(z)));
    }
    // The shape count is the second header value; files that put it first are read too.
    for count in [shapes, first] {
        let Some(end) = count.checked_mul(8).and_then(|n| n.checked_add(index_at)) else { continue };
        if count == 0 || end > b.len() {
            continue;
        }
        let mut entries = Vec::with_capacity(count.min(MAX_SHAPES));
        let mut info = None;
        for i in 0..count {
            let rec = index_at + i * 8;
            let (Some(code), Some(len), Some(off)) = (le16(b, rec), le16(b, rec + 2), le32(b, rec + 4)) else { break };
            let Ok(start) = usize::try_from(off) else { continue };
            let Some(end) = start.checked_add(usize::from(len)) else { continue };
            if len == 0 || end > b.len() || start < index_at {
                continue;
            }
            if code == 0 {
                info = info.or_else(|| font_info(b, start, end));
            } else {
                entries.push(Entry { code: u32::from(code), start, end });
            }
        }
        if info.is_some() {
            return Ok((entries, info, ranges));
        }
    }
    Err(ShxError::NotAFont)
}

/// The code page of a big font, from its lead-byte ranges and codes: lead bytes 0x81–0x9F and
/// 0xE0–0xFC only are the Japanese code page; double-byte codes with trail bytes below 0xA1 and
/// lead bytes 0xA1–0xF9 only are the traditional Chinese one; anything else is read as the
/// simplified Chinese code page (a superset of the national standard most big fonts follow).
fn guess_codepage(ranges: &[(u8, u8)], index: &[Entry]) -> &'static encoding_rs::Encoding {
    let in_sjis = |b: u8| (0x81..=0x9F).contains(&b) || (0xE0..=0xFC).contains(&b);
    let leads: Vec<u8> = if ranges.is_empty() {
        index.iter().filter(|e| e.code > 0xFF).map(|e| (e.code >> 8) as u8).collect()
    } else {
        ranges.iter().flat_map(|(a, z)| *a..=*z).collect()
    };
    if !leads.is_empty() && leads.iter().all(|b| in_sjis(*b)) {
        return encoding_rs::SHIFT_JIS;
    }
    let double: Vec<(u8, u8)> = index.iter().filter(|e| e.code > 0xFF).map(|e| ((e.code >> 8) as u8, (e.code & 0xFF) as u8)).collect();
    let big5_leads = !double.is_empty() && double.iter().all(|(l, _)| (0xA1..=0xF9).contains(l));
    let low_trails = double.iter().any(|(_, t)| (0x40..=0x7E).contains(t));
    if big5_leads && low_trails {
        return encoding_rs::BIG5;
    }
    encoding_rs::GBK
}

/// A text style's shape fonts: the main font (`None` when it is missing: the built-in stroke
/// font draws those characters) and the big font for double-byte characters.
#[derive(Clone)]
pub struct ShapeFont {
    pub main: Option<Arc<ShxFont>>,
    pub big: Option<Arc<ShxFont>>,
}

impl std::fmt::Debug for ShapeFont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShapeFont").field("main", &self.main).field("big", &self.big).finish()
    }
}

impl PartialEq for ShapeFont {
    fn eq(&self, other: &ShapeFont) -> bool {
        let same = |a: &Option<Arc<ShxFont>>, b: &Option<Arc<ShxFont>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same(&self.main, &other.main) && same(&self.big, &other.big)
    }
}

/// A glyph found for a character, and the font height (vector units per text height) to size it.
pub struct Found {
    pub glyph: Arc<ShxGlyph>,
    pub above: f64,
}

impl ShapeFont {
    /// The glyph that draws `c`: the main font's, else the big font's, else (for characters
    /// outside ASCII) a registered big font's.
    pub fn glyph(&self, c: char) -> Option<Found> {
        let from = |f: &Arc<ShxFont>| f.glyph_for(c).map(|glyph| Found { glyph, above: f.above() });
        if let Some(g) = self.main.as_ref().and_then(from) {
            return Some(g);
        }
        if let Some(g) = self.big.as_ref().and_then(from) {
            return Some(g);
        }
        if c.is_ascii() {
            return None;
        }
        registered_big_fonts().iter().find_map(from)
    }
}

/// Points of an arc from `from` around `center` by `sweep` radians, `segments` chords.
pub(crate) fn arc_points(center: Vec2, radius: f64, start: f64, sweep: f64) -> Vec<Vec2> {
    let segments = ((sweep.abs() / (std::f64::consts::PI / 16.0)).ceil() as usize).clamp(1, 64);
    (1..=segments)
        .map(|k| {
            let a = start + sweep * (k as f64) / (segments as f64);
            Vec2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

#[cfg(test)]
#[path = "shx/tests.rs"]
mod tests;
