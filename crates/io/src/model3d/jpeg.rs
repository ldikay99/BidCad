//! Baseline JPEG files (ITU-T T.81) for the pattern images of 3D models: noise that PNG keeps
//! bit by bit at three times the size. Huffman tables are made for each image (T.81, annex K.2).

use bidcad_scene::pattern::det;

use super::Image;

/// Order in which the frequencies of a block are written (T.81, figure A.6).
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43,
    36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
/// Steps of brightness and colour frequencies at quality 50 (T.81, tables K.1 and K.2), row by row.
const LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56,
    68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

type Block = [f32; 64];

/// What to keep of an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Keep {
    /// A photograph-like colour: colour at half the resolution, as eyes see it.
    Look,
    /// Numbers in the channels (normals, roughness): all of them alike.
    Numbers,
}

/// The steps for a quality of 1 to 100, in the order of `ZIGZAG`.
fn steps(table: &[u8; 64], quality: u32) -> [u8; 64] {
    let q = quality.clamp(1, 100);
    let k = if q < 50 { 5000 / q } else { 200 - 2 * q };
    ZIGZAG.map(|i| {
        let v = table.get(usize::from(i)).copied().map_or(16, u32::from);
        ((v * k + 50) / 100).clamp(1, 255) as u8
    })
}

/// One channel, with its sides a multiple of `unit` (the last pixels repeated).
struct Plane {
    width: usize,
    height: usize,
    data: Vec<f32>,
}

impl Plane {
    fn halved(&self) -> Plane {
        let (width, height) = (self.width / 2, self.height / 2);
        let at = |x: usize, y: usize| self.data.get(y * self.width + x).copied().unwrap_or(0.0);
        let data = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width * 2, i / width * 2);
                (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) * 0.25
            })
            .collect();
        Plane { width, height, data }
    }

    fn block(&self, bx: usize, by: usize) -> Block {
        let mut out = [0.0; 64];
        for (y, row) in out.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let from = (by * 8 + y) * self.width + bx * 8;
            if let Some(line) = self.data.get(from..from + 8) {
                row.copy_from_slice(line);
            }
        }
        out
    }
}

/// Brightness and two colour differences of each pixel, minus 128 (JFIF).
fn planes(img: &Image, unit: usize) -> Option<[Plane; 3]> {
    let (w, h) = (usize::try_from(img.width).ok()?, usize::try_from(img.height).ok()?);
    let (width, height) = (w.next_multiple_of(unit), h.next_multiple_of(unit));
    let pixels = img.rgba.as_chunks::<4>().0;
    let mut out = [(); 3].map(|()| Plane { width, height, data: Vec::with_capacity(width * height) });
    for y in 0..height {
        let row = pixels.get(y.min(h - 1) * w..)?;
        for x in 0..width {
            let [r, g, b, _] = row.get(x.min(w - 1))?.map(f32::from);
            let [luma, blue, red] = &mut out;
            luma.data.push(0.299 * r + 0.587 * g + 0.114 * b - 128.0);
            blue.data.push(-0.168_736 * r - 0.331_264 * g + 0.5 * b);
            red.data.push(0.5 * r - 0.418_688 * g - 0.081_312 * b);
        }
    }
    Some(out)
}

/// The cosines of T.81, A.3.3, by frequency and position.
fn cosines() -> [[f32; 8]; 8] {
    std::array::from_fn(|u| {
        let k = if u == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 } * 0.5;
        std::array::from_fn(|x| k * det::sincos_turn(((2 * x + 1) * u) as f32 / 32.0).1)
    })
}

/// Rows to frequencies, then turned over: twice of it is the whole transform. All eight rows go
/// together, which is how vector instructions want them.
fn transform(b: &Block, c: &[[f32; 8]; 8]) -> Block {
    let mut columns = [[0.0f32; 8]; 8];
    for (y, row) in b.as_chunks::<8>().0.iter().enumerate() {
        for (column, v) in columns.iter_mut().zip(row) {
            if let Some(to) = column.get_mut(y) {
                *to = *v;
            }
        }
    }
    let mut out = [0.0; 64];
    for (o, line) in out.as_chunks_mut::<8>().0.iter_mut().zip(c) {
        for (column, k) in columns.iter().zip(line) {
            for (sum, v) in o.iter_mut().zip(column) {
                *sum += v * k;
            }
        }
    }
    out
}

/// `v` to the nearest whole number, halves away from zero: `f32::round`, which the browser has no
/// instruction for.
fn whole(v: f32) -> i32 {
    let down = v.trunc();
    let up = if (v - down).abs() >= 0.5 { 1.0f32.copysign(v) } else { 0.0 };
    (down + up) as i32
}

/// A symbol of one of the four Huffman tables and the bits that follow it.
#[derive(Clone, Copy)]
struct Code {
    table: u8,
    symbol: u8,
    count: u8,
    bits: u16,
}

/// Bits that hold `v`, and `v` written in them (T.81, F.1.2.1).
fn magnitude(v: i32) -> (u8, u16) {
    let n = 32 - v.unsigned_abs().leading_zeros();
    let bits = if v < 0 { v - 1 } else { v };
    (n as u8, (bits & ((1i32 << n) - 1)) as u16)
}

fn codes(b: &[i32; 64], before: &mut i32, kind: u8, out: &mut Vec<Code>) {
    let [first, rest @ ..] = b;
    let (count, bits) = magnitude(first - *before);
    *before = *first;
    out.push(Code { table: kind, symbol: count, count, bits });
    let table = kind + 2;
    let mut zeros = 0u8;
    for v in rest {
        if *v == 0 {
            zeros += 1;
            continue;
        }
        while zeros > 15 {
            out.push(Code { table, symbol: 0xF0, count: 0, bits: 0 });
            zeros -= 16;
        }
        let (count, bits) = magnitude(*v);
        out.push(Code { table, symbol: zeros << 4 | count, count, bits });
        zeros = 0;
    }
    if zeros > 0 {
        out.push(Code { table, symbol: 0, count: 0, bits: 0 });
    }
}

/// The best code for symbols used this often: how many codes have each length of 1 to 16 bits,
/// and the symbols from the shortest code to the longest (T.81, K.2).
fn huffman(used: &[u32; 256]) -> ([u8; 16], Vec<u8>) {
    // One more symbol takes the code of all ones, which is not allowed.
    let mut left: Vec<(u64, Vec<usize>)> = used.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, n)| (u64::from(*n), vec![i])).collect();
    left.push((0, vec![256]));
    let mut length = [0usize; 257];
    while left.len() > 1 {
        left.sort_by_key(|a| std::cmp::Reverse(a.0));
        let (Some(a), Some(b)) = (left.pop(), left.pop()) else { break };
        let both: Vec<usize> = a.1.into_iter().chain(b.1).collect();
        for i in &both {
            if let Some(l) = length.get_mut(*i) {
                *l += 1;
            }
        }
        left.push((a.0 + b.0, both));
    }
    // Codes per length, those over 16 bits made shorter by lengthening others.
    let mut many = [0i32; 258];
    for l in length.iter().filter(|l| **l > 0) {
        if let Some(m) = many.get_mut(*l) {
            *m += 1;
        }
    }
    let get = |m: &[i32; 258], i: usize| m.get(i).copied().unwrap_or(0);
    let add = |m: &mut [i32; 258], i: usize, n: i32| {
        if let Some(v) = m.get_mut(i) {
            *v += n;
        }
    };
    for i in (17..257).rev() {
        while get(&many, i) > 0 {
            let Some(j) = (1..i - 1).rev().find(|j| get(&many, *j) > 0) else { break };
            add(&mut many, i, -2);
            add(&mut many, i - 1, 1);
            add(&mut many, j + 1, 2);
            add(&mut many, j, -1);
        }
    }
    // The extra symbol has the longest code.
    if let Some(l) = (1..=16).rev().find(|l| get(&many, *l) > 0) {
        add(&mut many, l, -1);
    }
    let mut order: Vec<usize> = (0..256).filter(|i| length.get(*i).is_some_and(|l| *l > 0)).collect();
    order.sort_by_key(|i| (length.get(*i).copied().unwrap_or(0), *i));
    (std::array::from_fn(|i| u8::try_from(get(&many, i + 1)).unwrap_or(0)), order.into_iter().filter_map(|i| u8::try_from(i).ok()).collect())
}

/// A marker segment.
fn segment(out: &mut Vec<u8>, marker: u8, data: &[u8]) -> Option<()> {
    out.extend([0xFF, marker]);
    out.extend(u16::try_from(data.len() + 2).ok()?.to_be_bytes());
    out.extend(data);
    Some(())
}

/// The image as JPEG; its alpha is left out.
pub(super) fn encode(img: &Image, keep: Keep, quality: u32) -> Option<Vec<u8>> {
    if !img.is_valid() || img.width > 65_535 || img.height > 65_535 {
        return None;
    }
    // Blocks of brightness along each side of a unit.
    let side = if keep == Keep::Look { 2usize } else { 1 };
    let [luma, blue, red] = planes(img, 8 * side)?;
    let small = |p: Plane| if side == 2 { p.halved() } else { p };
    let (blue, red) = (small(blue), small(red));
    let tables = if keep == Keep::Look { [steps(&LUMA, quality), steps(&CHROMA, quality)] } else { [steps(&LUMA, quality); 2] };
    let cos = cosines();
    let mut list = Vec::with_capacity(luma.data.len() / 4);
    let mut before = [0i32; 3];
    let mut put = |p: &Plane, x: usize, y: usize, which: usize| {
        let f = transform(&transform(&p.block(x, y), &cos), &cos);
        let kind = usize::from(which > 0);
        let q = tables.get(kind)?;
        let mut b = [0i32; 64];
        for ((o, i), q) in b.iter_mut().zip(ZIGZAG).zip(q) {
            // Larger values than a baseline file can hold do not come from 8 bits.
            *o = whole(f.get(usize::from(i))? / f32::from(*q)).clamp(-1023, 1023);
        }
        codes(&b, before.get_mut(which)?, u8::from(which > 0), &mut list);
        Some(())
    };
    for y in 0..luma.height / (8 * side) {
        for x in 0..luma.width / (8 * side) {
            for i in 0..side * side {
                put(&luma, x * side + i % side, y * side + i / side, 0)?;
            }
            put(&blue, x, y, 1)?;
            put(&red, x, y, 2)?;
        }
    }
    let mut used = [[0u32; 256]; 4];
    for c in &list {
        *used.get_mut(usize::from(c.table))?.get_mut(usize::from(c.symbol))? += 1;
    }
    let mut out = vec![0xFF, 0xD8];
    segment(&mut out, 0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0")?;
    for (i, t) in (0u8..).zip(&tables) {
        segment(&mut out, 0xDB, &[&[i][..], t].concat())?;
    }
    let [h1, h0] = u16::try_from(img.height).ok()?.to_be_bytes();
    let [w1, w0] = u16::try_from(img.width).ok()?.to_be_bytes();
    let sides = side as u8 * 0x11;
    segment(&mut out, 0xC0, &[8, h1, h0, w1, w0, 3, 1, sides, 0, 2, 0x11, 1, 3, 0x11, 1])?;
    // Code and length by table and symbol.
    let mut code = [[(0u32, 0u32); 256]; 4];
    for ((id, used), code) in [0x00u8, 0x01, 0x10, 0x11].into_iter().zip(&used).zip(&mut code) {
        let (many, symbols) = huffman(used);
        segment(&mut out, 0xC4, &[&[id][..], &many, &symbols].concat())?;
        let (mut next, mut order) = (0u32, symbols.iter());
        for (length, n) in (1u32..).zip(many) {
            for s in order.by_ref().take(usize::from(n)) {
                *code.get_mut(usize::from(*s))? = (next, length);
                next += 1;
            }
            next <<= 1;
        }
    }
    segment(&mut out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0])?;
    let (mut held, mut n) = (0u64, 0u32);
    let mut bits = |value: u32, count: u32, out: &mut Vec<u8>| {
        held = held << count | u64::from(value);
        n += count;
        while n >= 8 {
            n -= 8;
            let b = (held >> n) as u8;
            out.push(b);
            if b == 0xFF {
                out.push(0);
            }
        }
        held &= (1 << n) - 1;
    };
    for c in &list {
        let (value, length) = *code.get(usize::from(c.table))?.get(usize::from(c.symbol))?;
        bits(value, length, &mut out);
        bits(u32::from(c.bits), u32::from(c.count), &mut out);
    }
    // The last byte is filled with ones.
    bits(0x7F, 7, &mut out);
    out.extend([0xFF, 0xD9]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers_are_those_of_round() {
        for i in -40_000i32..40_000 {
            let v = i as f32 * 0.03125;
            for v in [v, v.next_up(), v.next_down()] {
                assert_eq!(whole(v), v.round() as i32, "{v}");
            }
        }
    }

    /// A small baseline decoder: brightness and colour differences of every component.
    fn decode(b: &[u8]) -> (usize, usize, Vec<[f32; 3]>) {
        let be = |i: usize| usize::from(b[i]) << 8 | usize::from(b[i + 1]);
        let (mut at, mut quant, mut codes) = (2, vec![[0u8; 64]; 2], vec![std::collections::HashMap::new(); 32]);
        let (mut w, mut h, mut side) = (0, 0, 1);
        assert_eq!((&b[..2], &b[b.len() - 2..]), (&[0xFF, 0xD8][..], &[0xFF, 0xD9][..]));
        loop {
            let (marker, n) = (b[at + 1], be(at + 2));
            let d = &b[at + 4..at + 2 + n];
            match marker {
                0xDB => quant[usize::from(d[0])].copy_from_slice(&d[1..65]),
                0xC0 => ((h, w), side) = ((be(at + 5), be(at + 7)), usize::from(d[7] >> 4)),
                0xC4 => {
                    let (mut code, mut k) = (0u32, 17);
                    for l in 1..=16 {
                        for _ in 0..d[l] {
                            codes[usize::from(d[0])].insert((l, code), d[k]);
                            (code, k) = (code + 1, k + 1);
                        }
                        assert!(code < 1 << l, "no code of all ones");
                        code <<= 1;
                    }
                    assert_eq!(k, d.len());
                }
                _ => {}
            }
            at += 2 + n;
            if marker == 0xDA {
                break;
            }
        }
        let mut bits = Vec::new();
        let mut i = at;
        while i < b.len() - 2 {
            bits.extend((0..8).rev().map(|k| b[i] >> k & 1));
            i += if b[i] == 0xFF { 2 } else { 1 };
        }
        let mut pos = 0;
        let cos = cosines();
        let (mw, mh) = (w.div_ceil(8 * side), h.div_ceil(8 * side));
        let mut out = vec![[0f32; 3]; mw * mh * 64 * side * side];
        let mut dc = [0i32; 3];
        for m in 0..mw * mh {
            for part in 0..side * side + 2 {
                let c = (part + 1).saturating_sub(side * side);
                let mut f = [0f32; 64];
                let mut k = 0;
                while k < 64 {
                    let table = &codes[usize::from(c > 0) + if k > 0 { 16 } else { 0 }];
                    let (mut code, mut l) = (0, 0);
                    let s = loop {
                        code = code << 1 | u32::from(bits[pos]);
                        (pos, l) = (pos + 1, l + 1);
                        if let Some(s) = table.get(&(l, code)) {
                            break *s;
                        }
                    };
                    let n = usize::from(s & 15);
                    let raw = bits[pos..pos + n].iter().fold(0i32, |a, b| a << 1 | i32::from(*b));
                    pos += n;
                    let v = if n > 0 && raw < 1 << (n - 1) { raw - (1 << n) + 1 } else { raw };
                    if k == 0 {
                        dc[c] += v;
                        f[0] = (dc[c] * i32::from(quant[usize::from(c > 0)][0])) as f32;
                    } else if s == 0 {
                        break;
                    } else {
                        k += usize::from(s >> 4);
                        f[usize::from(ZIGZAG[k])] = (v * i32::from(quant[usize::from(c > 0)][k])) as f32;
                    }
                    k += 1;
                }
                for p in 0..64 {
                    let (x, y) = (p % 8, p / 8);
                    let v: f32 = (0..64).map(|q| f[q] * cos[q / 8][y] * cos[q % 8][x]).sum();
                    let (x0, y0) = (m % mw * 8 * side, m / mw * 8 * side);
                    let grow = if c > 0 { side } else { 1 };
                    let (px, py) = if c > 0 { (x * grow, y * grow) } else { (part % side * 8 + x, part / side * 8 + y) };
                    for (i, j) in (0..grow * grow).map(|g| (g % grow, g / grow)) {
                        out[(y0 + py + j) * mw * 8 * side + x0 + px + i][c] = v;
                    }
                }
            }
        }
        let wide = mw * 8 * side;
        (w, h, (0..w * h).map(|i| out[i / w * wide + i % w]).collect())
    }

    #[test]
    fn pictures_come_back_nearly_the_same() {
        let (w, h) = (45u32, 37u32);
        let rgba: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let wave = |a: f32| (127.0 + 90.0 * (a * 0.1).sin()) as u8;
                [wave(x), wave(y + 3.0), wave(x + y), 255]
            })
            .collect();
        let img = Image { width: w, height: h, rgba };
        for (keep, most, usual) in [(Keep::Look, 32.0, 6.0), (Keep::Numbers, 8.0, 2.0)] {
            let bytes = encode(&img, keep, 92).unwrap();
            assert!(bytes.len() < img.rgba.len() / 2);
            let (dw, dh, px) = decode(&bytes);
            assert_eq!((dw, dh), (45, 37));
            let mut sum = 0.0;
            for (i, ([y, b, r], p)) in px.into_iter().zip(img.rgba.as_chunks::<4>().0).enumerate() {
                let y = y + 128.0;
                let rgb = [y + 1.402 * r, y - 0.344_136 * b - 0.714_136 * r, y + 1.772 * b];
                for (a, b) in rgb.iter().zip(p) {
                    let off = a - f32::from(*b);
                    assert!(off.abs() < most, "{keep:?} {i}: {rgb:?} {p:?}");
                    sum += off * off;
                }
            }
            let off = (sum / (w * h * 3) as f32).sqrt();
            assert!(off < usual, "{keep:?}: {off}");
        }
    }

    #[test]
    fn any_image_gives_a_file_or_nothing() {
        assert!(encode(&Image::default(), Keep::Look, 90).is_none());
        assert!(encode(&Image { width: 70_000, height: 1, rgba: vec![0; 280_000] }, Keep::Look, 90).is_none());
        let one = encode(&Image { width: 1, height: 1, rgba: vec![255, 0, 9, 1] }, Keep::Look, 0).unwrap();
        assert_eq!(decode(&one).0, 1);
        // Noise uses many symbols: their codes must stay within 16 bits.
        let mut seed = 7u32;
        let rgba = (0..64 * 64 * 4).map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        });
        let noise = encode(&Image { width: 64, height: 64, rgba: rgba.collect() }, Keep::Numbers, 100).unwrap();
        assert_eq!(decode(&noise).2.len(), 64 * 64);
    }
}
