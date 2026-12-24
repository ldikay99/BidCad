//! Bytes as text (RFC 4648), for JSON and drawing files.

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(data: &[u8]) -> String {
    // ASCII bytes first (pushing `char`s re-encodes each one as UTF-8): plots and exports pass
    // through here, so it runs over many megabytes.
    let mut out = Vec::with_capacity(data.len().div_ceil(3) * 4);
    let sym = |n: u32, shift: u32| B64.get(((n >> shift) & 63) as usize).copied().unwrap_or(b'=');
    let (chunks, rest) = data.as_chunks::<3>();
    for &[a, b, c] in chunks {
        let n = (u32::from(a) << 16) | (u32::from(b) << 8) | u32::from(c);
        out.extend_from_slice(&[sym(n, 18), sym(n, 12), sym(n, 6), sym(n, 0)]);
    }
    match *rest {
        [a] => {
            let n = u32::from(a) << 16;
            out.extend_from_slice(&[sym(n, 18), sym(n, 12), b'=', b'=']);
        }
        [a, b] => {
            let n = (u32::from(a) << 16) | (u32::from(b) << 8);
            out.extend_from_slice(&[sym(n, 18), sym(n, 12), sym(n, 6), b'=']);
        }
        _ => {}
    }
    // Every byte is from the ASCII alphabet above, so this never fails.
    String::from_utf8(out).unwrap_or_default()
}

/// `decode`'s value of each byte: 0-63, or one of these two.
const B64_SKIP: u8 = 0xFE;
const B64_BAD: u8 = 0xFF;
const B64_DECODE: [u8; 256] = {
    let mut t = [B64_BAD; 256];
    let mut i = 0;
    while i < 64 {
        t[B64[i] as usize] = i as u8;
        i += 1;
    }
    // The URL-safe alphabet too; padding and line breaks are skipped wherever they are.
    t[b'-' as usize] = 62;
    t[b'_' as usize] = 63;
    t[b'=' as usize] = B64_SKIP;
    t[b'\n' as usize] = B64_SKIP;
    t[b'\r' as usize] = B64_SKIP;
    t[b' ' as usize] = B64_SKIP;
    t
};

pub fn decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = B64_DECODE[usize::from(c)];
        if v == B64_SKIP {
            continue;
        }
        if v == B64_BAD {
            return None;
        }
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{B64, decode, encode};

    /// The former implementation, kept as the reference the faster one must match byte for byte.
    fn reference_encode(data: &[u8]) -> String {
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let b = [chunk.first().copied().unwrap_or(0), chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                out.push(if i <= chunk.len() { char::from(B64[((n >> (18 - 6 * i)) & 63) as usize]) } else { '=' });
            }
        }
        out
    }

    fn reference_decode(s: &str) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let (mut buf, mut bits) = (0u32, 0);
        for c in s.bytes() {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' | b'-' => 62,
                b'/' | b'_' => 63,
                b'=' | b'\n' | b'\r' | b' ' => continue,
                _ => return None,
            };
            buf = (buf << 6) | u32::from(v);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((buf >> bits) & 0xff) as u8);
            }
        }
        Some(out)
    }

    #[test]
    fn encode_and_decode_match_the_reference() {
        let mut x = 0x9E37_79B9_u32;
        let data: Vec<u8> = (0..4099)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x.to_le_bytes()[0]
            })
            .collect();
        for len in (0..40).chain([1000, 1001, 1002, 4099]) {
            let d = &data[..len];
            let e = encode(d);
            assert_eq!(e, reference_encode(d), "len {len}");
            assert_eq!(decode(&e).as_deref(), Some(d), "len {len}");
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(encode(&all), reference_encode(&all));
        // Every byte value, alone and inside text: URL-safe symbols, skipped bytes, rejected bytes.
        for b in 0..=255u8 {
            let s = format!("QU{}JD", char::from(b));
            if s.is_ascii() {
                assert_eq!(decode(&s), reference_decode(&s), "byte {b}");
            }
        }
        for s in ["", "=", "QQ==", "QUI=", "QUJD", "Q U\r\nJ D==", "-_-_", "QUJD!", "QQ=Q", "\u{e9}"] {
            assert_eq!(decode(s), reference_decode(s), "{s:?}");
        }
    }
}
