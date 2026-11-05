//! The shape specification bytes, decoded into strokes (in vector units, baseline at y = 0,
//! the pen starting at the origin).
//!
//! Per the published shape description language:
//! - A byte whose high nibble is not zero is a **vector**: the high nibble is its length (1–15),
//!   the low nibble one of 16 directions spaced around a square (0 = east, 4 = north, 8 = west,
//!   12 = south; odd directions are half steps, so direction 1 is (1, 0.5)).
//! - Otherwise it is a **special code**: 0 end of shape, 1 pen down, 2 pen up, 3 divide vector
//!   lengths by the next byte, 4 multiply them by it, 5 push the location, 6 pop it, 7 draw a
//!   subshape, 8 one x-y displacement (two signed bytes), 9 several displacements ending with
//!   (0, 0), 10 an octant arc (radius, then a signed byte: start octant in the high nibble,
//!   octant count in the low nibble, negative = clockwise), 11 a fractional arc (start and end
//!   offsets in 1/256 of an octant, a 16-bit radius and the octant byte), 12 an arc by
//!   displacement and bulge (127 = a half circle), 13 several such arcs ending with (0, 0), and
//!   14 "the next command is for vertical text only" (skipped: BidCad draws horizontal text).
//! - The pen is down when a shape starts. A shape ends with the pen where the next character
//!   starts, so the end position is the advance.
//!
//! Work is bounded: subshape depth, commands per glyph, points per glyph and the location stack.

use bidcad_geom::Vec2;

use super::{ShxFont, ShxKind, arc_points};

/// How deeply subshapes may nest (a shape drawing itself stops here).
const MAX_DEPTH: usize = 8;
/// Most commands one glyph runs, subshapes included.
const MAX_STEPS: usize = 20_000;
/// Most points one glyph keeps.
const MAX_POINTS: usize = 50_000;
/// Deepest location stack (the language allows four; a few more cost nothing).
const MAX_STACK: usize = 16;
/// Vector scale bounds (scale bytes multiply and divide it).
const MIN_SCALE: f64 = 1e-6;
const MAX_SCALE: f64 = 1e6;

/// A decoded glyph: open strokes and the pen position at its end, in vector units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShxGlyph {
    pub strokes: Vec<Vec<Vec2>>,
    /// Where the pen ends: the next character's origin (its x is the advance).
    pub advance: Vec2,
}

/// The 16 vector directions (x, y) around a square.
const DIRECTIONS: [(f64, f64); 16] = [
    (1.0, 0.0),
    (1.0, 0.5),
    (1.0, 1.0),
    (0.5, 1.0),
    (0.0, 1.0),
    (-0.5, 1.0),
    (-1.0, 1.0),
    (-1.0, 0.5),
    (-1.0, 0.0),
    (-1.0, -0.5),
    (-1.0, -1.0),
    (-0.5, -1.0),
    (0.0, -1.0),
    (0.5, -1.0),
    (1.0, -1.0),
    (1.0, -0.5),
];

struct Pen<'a> {
    font: &'a ShxFont,
    pos: Vec2,
    down: bool,
    scale: f64,
    stack: Vec<Vec2>,
    current: Vec<Vec2>,
    strokes: Vec<Vec<Vec2>>,
    steps: usize,
    points: usize,
}

/// A signed displacement byte.
fn signed(b: u8) -> f64 {
    f64::from(i8::from_ne_bytes([b]))
}

/// The octant byte of an arc: (start octant, octant count (0 = 8), counter-clockwise).
fn octants(b: u8) -> (f64, f64, bool) {
    let v = i16::from(i8::from_ne_bytes([b]));
    let m = v.unsigned_abs();
    let start = f64::from((m >> 4) & 7);
    let count = match m & 7 {
        0 => 8.0,
        n => f64::from(n),
    };
    (start, count, v >= 0)
}

const OCTANT: f64 = std::f64::consts::FRAC_PI_4;

/// Decode one shape's specification bytes.
pub(crate) fn decode(font: &ShxFont, spec: &[u8]) -> ShxGlyph {
    let mut pen = Pen {
        font,
        pos: Vec2::new(0.0, 0.0),
        down: true,
        scale: 1.0,
        stack: Vec::new(),
        current: Vec::new(),
        strokes: Vec::new(),
        steps: 0,
        points: 0,
    };
    pen.run(spec, 0);
    pen.flush();
    ShxGlyph { strokes: pen.strokes, advance: pen.pos }
}

impl Pen<'_> {
    fn flush(&mut self) {
        if self.current.len() >= 2 {
            self.strokes.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
    }

    /// Move to `to`, drawing when the pen is down.
    fn line_to(&mut self, to: Vec2) {
        if !(to.x.is_finite() && to.y.is_finite()) {
            return;
        }
        if self.down && self.points < MAX_POINTS {
            if self.current.is_empty() {
                self.current.push(self.pos);
            }
            self.current.push(to);
            self.points += 1;
        }
        self.pos = to;
    }

    fn move_by(&mut self, dx: f64, dy: f64) {
        let to = Vec2::new(self.pos.x + dx * self.scale, self.pos.y + dy * self.scale);
        self.line_to(to);
    }

    /// An arc from the current location (which lies on it at angle `start`) by `sweep` radians.
    fn arc(&mut self, radius: f64, start: f64, sweep: f64) {
        if !(radius.is_finite() && radius > 0.0) {
            return;
        }
        let center = Vec2::new(self.pos.x - radius * start.cos(), self.pos.y - radius * start.sin());
        for p in arc_points(center, radius, start, sweep) {
            self.line_to(p);
        }
    }

    /// An arc to the location `(dx, dy)` away, bulging by `bulge` / 127 of half the chord.
    fn bulge_arc(&mut self, dx: f64, dy: f64, bulge: f64) {
        let (dx, dy) = (dx * self.scale, dy * self.scale);
        let b = bulge / 127.0;
        let chord = dx.hypot(dy);
        if b == 0.0 || chord == 0.0 {
            self.line_to(Vec2::new(self.pos.x + dx, self.pos.y + dy));
            return;
        }
        // Polyline bulge convention: b = tan(sweep / 4), positive = counter-clockwise.
        let sweep = 4.0 * b.atan();
        let radius = chord / (2.0 * (sweep / 2.0).sin().abs());
        let mid = Vec2::new(self.pos.x + dx / 2.0, self.pos.y + dy / 2.0);
        // Distance from the chord's midpoint to the centre, to the left for a counter-clockwise arc.
        let d = (radius * radius - chord * chord / 4.0).max(0.0).sqrt();
        let (nx, ny) = (-dy / chord, dx / chord);
        let side = if (sweep.abs() < std::f64::consts::PI) == (sweep > 0.0) { 1.0 } else { -1.0 };
        let center = Vec2::new(mid.x + nx * d * side, mid.y + ny * d * side);
        let start = (self.pos.y - center.y).atan2(self.pos.x - center.x);
        let end = Vec2::new(self.pos.x + dx, self.pos.y + dy);
        let pts = arc_points(center, radius, start, sweep);
        let n = pts.len();
        for (i, p) in pts.into_iter().enumerate() {
            // The last point is the exact displacement (no drift from the trigonometry).
            self.line_to(if i + 1 == n { end } else { p });
        }
    }

    /// Run a subshape by number (the current location, pen and scale carry over).
    fn subshape(&mut self, code: u32, depth: usize) {
        if depth + 1 >= MAX_DEPTH {
            return;
        }
        let font = self.font;
        if let Some(spec) = font.spec(code) {
            self.down = true;
            self.run(spec, depth + 1);
        }
    }

    fn run(&mut self, spec: &[u8], depth: usize) {
        let byte = |i: usize| spec.get(i).copied();
        let mut i = 0usize;
        while let Some(b) = byte(i) {
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return;
            }
            let len = b >> 4;
            if len != 0 {
                let (dx, dy) = DIRECTIONS.get(usize::from(b & 0x0F)).copied().unwrap_or((0.0, 0.0));
                self.move_by(dx * f64::from(len), dy * f64::from(len));
                i += 1;
                continue;
            }
            match b {
                0 => return,
                1 => {
                    self.down = true;
                    i += 1;
                }
                2 => {
                    self.down = false;
                    self.flush();
                    i += 1;
                }
                3 | 4 => {
                    let Some(k) = byte(i + 1) else { return };
                    if k != 0 {
                        let k = f64::from(k);
                        self.scale = if b == 3 { self.scale / k } else { self.scale * k }.clamp(MIN_SCALE, MAX_SCALE);
                    }
                    i += 2;
                }
                5 => {
                    if self.stack.len() < MAX_STACK {
                        self.stack.push(self.pos);
                    }
                    i += 1;
                }
                6 => {
                    if let Some(p) = self.stack.pop() {
                        self.flush();
                        self.pos = p;
                    }
                    i += 1;
                }
                7 => {
                    let (code, next) = match subshape_ref(self.font.kind, spec, i) {
                        Some(r) => r,
                        None => return,
                    };
                    self.subshape(code, depth);
                    i = next;
                }
                8 => {
                    let (Some(x), Some(y)) = (byte(i + 1), byte(i + 2)) else { return };
                    self.move_by(signed(x), signed(y));
                    i += 3;
                }
                9 => {
                    i += 1;
                    loop {
                        let (Some(x), Some(y)) = (byte(i), byte(i + 1)) else { return };
                        i += 2;
                        if x == 0 && y == 0 {
                            break;
                        }
                        self.move_by(signed(x), signed(y));
                    }
                }
                10 => {
                    let (Some(r), Some(o)) = (byte(i + 1), byte(i + 2)) else { return };
                    let (s, c, ccw) = octants(o);
                    let dir = if ccw { 1.0 } else { -1.0 };
                    self.arc(f64::from(r) * self.scale, s * OCTANT, dir * c * OCTANT);
                    i += 3;
                }
                11 => {
                    let (Some(so), Some(eo), Some(rh), Some(rl), Some(o)) = (byte(i + 1), byte(i + 2), byte(i + 3), byte(i + 4), byte(i + 5)) else {
                        return;
                    };
                    let (s, c, ccw) = octants(o);
                    let dir = if ccw { 1.0 } else { -1.0 };
                    let radius = (f64::from(rh) * 256.0 + f64::from(rl)) * self.scale;
                    let a0 = s * OCTANT + dir * f64::from(so) / 256.0 * OCTANT;
                    // The arc ends in the octant `count - 1` octants after the start one.
                    let a1 = (s + dir * (c - 1.0)) * OCTANT + dir * f64::from(eo) / 256.0 * OCTANT;
                    let mut sweep = a1 - a0;
                    let full = std::f64::consts::TAU;
                    if ccw && sweep <= 0.0 {
                        sweep += full;
                    } else if !ccw && sweep >= 0.0 {
                        sweep -= full;
                    }
                    self.arc(radius, a0, sweep);
                    i += 6;
                }
                12 => {
                    let (Some(x), Some(y), Some(h)) = (byte(i + 1), byte(i + 2), byte(i + 3)) else { return };
                    self.bulge_arc(signed(x), signed(y), signed(h));
                    i += 4;
                }
                13 => {
                    i += 1;
                    loop {
                        let (Some(x), Some(y)) = (byte(i), byte(i + 1)) else { return };
                        if x == 0 && y == 0 {
                            i += 2;
                            break;
                        }
                        let Some(h) = byte(i + 2) else { return };
                        self.bulge_arc(signed(x), signed(y), signed(h));
                        i += 3;
                    }
                }
                14 => {
                    // Vertical text only: skip the next command.
                    i = skip(self.font.kind, spec, i + 1);
                }
                _ => i += 1,
            }
        }
    }
}

/// The shape number a subshape command at `i` names, and the index after it. Regular fonts use
/// one byte, Unicode fonts two (high byte first), big fonts a 0 byte then two bytes (or one
/// non-zero byte for a single-byte shape).
fn subshape_ref(kind: ShxKind, spec: &[u8], i: usize) -> Option<(u32, usize)> {
    let byte = |k: usize| spec.get(k).copied();
    match kind {
        ShxKind::Shapes => Some((u32::from(byte(i + 1)?), i + 2)),
        ShxKind::Unifont => Some((u32::from(byte(i + 1)?) << 8 | u32::from(byte(i + 2)?), i + 3)),
        ShxKind::BigFont => match byte(i + 1)? {
            0 => Some((u32::from(byte(i + 2)?) << 8 | u32::from(byte(i + 3)?), i + 4)),
            n => Some((u32::from(n), i + 2)),
        },
    }
}

/// The index after the command at `i` (for the vertical-only flag, which skips one command).
fn skip(kind: ShxKind, spec: &[u8], mut i: usize) -> usize {
    let byte = |k: usize| spec.get(k).copied();
    // A run of flags skips the command after the last one.
    while byte(i) == Some(14) {
        i += 1;
    }
    let Some(b) = byte(i) else { return spec.len() };
    if b >> 4 != 0 {
        return i + 1;
    }
    match b {
        3 | 4 => i + 2,
        7 => subshape_ref(kind, spec, i).map_or(spec.len(), |(_, n)| n),
        8 | 10 => i + 3,
        11 => i + 6,
        12 => i + 4,
        9 => {
            let mut k = i + 1;
            while let (Some(x), Some(y)) = (byte(k), byte(k + 1)) {
                k += 2;
                if x == 0 && y == 0 {
                    return k;
                }
            }
            spec.len()
        }
        13 => {
            let mut k = i + 1;
            while let (Some(x), Some(y)) = (byte(k), byte(k + 1)) {
                if x == 0 && y == 0 {
                    return k + 2;
                }
                k += 3;
            }
            spec.len()
        }
        _ => i + 1,
    }
}
