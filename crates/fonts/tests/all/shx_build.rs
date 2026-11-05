//! Builds synthetic compiled shape fonts for the tests, from the documented file layout (no
//! font file is ever read from disk or committed).

/// The signature that starts every compiled shape file (a format sentinel, kept as bytes).
pub const SIGNATURE: [u8; 11] = [0x41, 0x75, 0x74, 0x6F, 0x43, 0x41, 0x44, 0x2D, 0x38, 0x36, 0x20];

pub fn header(word: &str) -> Vec<u8> {
    let mut v = SIGNATURE.to_vec();
    v.extend_from_slice(word.as_bytes());
    v.extend_from_slice(b" 1.0\r\n\x1a");
    v
}

fn le16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// A shape definition: an empty name, then the specification bytes (which should end with 0).
fn def(spec: &[u8]) -> Vec<u8> {
    let mut d = vec![0u8];
    d.extend_from_slice(spec);
    d
}

/// The font information definition: name, then the metric bytes.
fn info(name: &str, rest: &[u8]) -> Vec<u8> {
    let mut d = name.as_bytes().to_vec();
    d.push(0);
    d.extend_from_slice(rest);
    d
}

/// A regular shape font with font information (`above`, `below`) and `shapes`.
pub fn shapes_font(name: &str, above: u8, below: u8, shapes: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut all: Vec<(u16, Vec<u8>)> = vec![(0, info(name, &[above, below, 0, 0]))];
    all.extend(shapes.iter().map(|(c, s)| (*c, def(s))));
    let mut v = header("shapes");
    le16(&mut v, all.iter().map(|s| s.0).min().unwrap_or(0));
    le16(&mut v, all.iter().map(|s| s.0).max().unwrap_or(0));
    le16(&mut v, all.len() as u16);
    for (c, d) in &all {
        le16(&mut v, *c);
        le16(&mut v, d.len() as u16);
    }
    for (_, d) in &all {
        v.extend_from_slice(d);
    }
    v
}

/// A Unicode font.
pub fn unifont(name: &str, above: u8, below: u8, shapes: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = header("unifont");
    v.extend_from_slice(&((shapes.len() + 1) as u32).to_le_bytes());
    let i = info(name, &[above, below, 0, 0, 0, 0]);
    le16(&mut v, i.len() as u16);
    v.extend_from_slice(&i);
    for (c, s) in shapes {
        let d = def(s);
        le16(&mut v, *c);
        le16(&mut v, d.len() as u16);
        v.extend_from_slice(&d);
    }
    v
}

/// A big font with lead-byte `ranges` and double-byte `shapes`.
pub fn bigfont(name: &str, height: u8, ranges: &[(u16, u16)], shapes: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut all: Vec<(u16, Vec<u8>)> = vec![(0, info(name, &[height, 0, 0, height, 0]))];
    all.extend(shapes.iter().map(|(c, s)| (*c, def(s))));
    let mut v = header("bigfont");
    le16(&mut v, (all.len() * 8 + ranges.len() * 4) as u16);
    le16(&mut v, all.len() as u16);
    le16(&mut v, ranges.len() as u16);
    for (a, z) in ranges {
        le16(&mut v, *a);
        le16(&mut v, *z);
    }
    let mut offset = v.len() + all.len() * 8;
    let mut data = Vec::new();
    for (c, d) in &all {
        le16(&mut v, *c);
        le16(&mut v, d.len() as u16);
        v.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += d.len();
        data.extend_from_slice(d);
    }
    v.extend_from_slice(&data);
    v
}

fn s(b: i8) -> u8 {
    b as u8
}

/// The shapes of the test fonts, in vector units with "above" = 6:
/// - `A`: strokes (0,0)-(3,6)-(6,0) and (1,3)-(5,3), advance 8.
/// - `O`: a full octant-arc circle of radius 3 around (3,3), advance 8.
/// - `U`: a bulge arc (half circle through (3,-1)) from (0,2) to (6,2) between verticals, advance 8.
/// - `T`: push/pop and a multiple displacement, advance 8.
/// - `V`: the vertical-only flag before a displacement (skipped), then (0,6)-(3,0)-(6,6), advance 8.
/// - `.`: scaled vectors (divide by 2, multiply back), advance 4.
/// - `C`: a fractional arc of radius 3 around (3,3) from 0 to 135 degrees.
/// - `S`: two bulge arcs (0,0)-(3,3)-(6,6), advance 8.
/// - shape 127 (the degree sign of regular fonts): a small closed square, advance 4.
/// - `Ä` (0xC4): subshape `A`, then two short strokes above it, advance 8.
pub fn latin_shapes() -> Vec<(u16, Vec<u8>)> {
    vec![
        (65, vec![0x63, 0x6D, 2, 8, s(-5), 3, 1, 0x40, 2, 8, 3, s(-3), 0]),
        (79, vec![2, 8, 6, 3, 1, 10, 3, 0x00, 2, 8, 2, s(-3), 0]),
        (85, vec![2, 8, 0, 6, 1, 0x4C, 12, 6, 0, 127, 0x44, 2, 8, 2, s(-6), 0]),
        (84, vec![2, 8, 0, 6, 1, 0x60, 2, 5, 8, s(-3), 0, 1, 0x6C, 6, 2, 9, 2, s(-6), 0, 0, 0]),
        (86, vec![14, 8, 5, 5, 2, 8, 0, 6, 1, 0x6D, 0x63, 2, 8, 2, s(-6), 0]),
        (46, vec![3, 2, 0x20, 0x24, 4, 2, 2, 8, 3, s(-1), 0]),
        (67, vec![2, 8, 6, 3, 1, 11, 0, 0, 0, 3, 0x04, 0]),
        (83, vec![1, 13, 3, 3, 64, 3, 3, s(-64), 0, 0, 2, 8, 2, s(-6), 0]),
        (127, vec![0x20, 0x24, 0x28, 0x2C, 2, 8, 4, 0, 0]),
        (0xC4, vec![7, 65, 2, 8, s(-6), 7, 1, 0x10, 2, 0x20, 1, 0x10, 2, 8, 2, s(-7), 0]),
    ]
}

/// A test font of each kind: a regular font with [`latin_shapes`].
pub fn latin_font(name: &str) -> Vec<u8> {
    shapes_font(name, 6, 2, &latin_shapes())
}
