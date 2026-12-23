//! Kernels without their comments and indents. A browser loads the text of every kernel before the first
//! picture, and a fourth of it is only for who reads the source.

/// The text of a kernel (WGSL) as small as it can be with every line still a line, made while compiling.
#[macro_export]
macro_rules! lean {
    ($text:expr) => {{
        const TEXT: &str = $text;
        const SIZE: usize = $crate::lean::size(TEXT);
        static LEAN: [u8; SIZE] = $crate::lean::lean(TEXT);
        // Only whole lines and what follows `//` were left out, so it still is text.
        ::std::str::from_utf8(&LEAN).unwrap_or_default()
    }};
}

/// Bytes of what [`lean`] gives.
pub const fn size(text: &str) -> usize {
    strip(text.as_bytes(), &mut [])
}

/// `N` has to be [`size`] of the same text.
pub const fn lean<const N: usize>(text: &str) -> [u8; N] {
    let mut out = [0; N];
    strip(text.as_bytes(), &mut out);
    out
}

/// Writes as much as there is room for, and tells how much there is.
#[allow(clippy::indexing_slicing)] // Every index is compared with the length just before; it runs while compiling.
const fn strip(t: &[u8], out: &mut [u8]) -> usize {
    let (mut i, mut n, mut start) = (0, 0, true);
    while i < t.len() {
        let b = t[i];
        if b == b'/' && i + 1 < t.len() && t[i + 1] == b'/' {
            while i < t.len() && t[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        i += 1;
        if start && (b == b' ' || b == b'\n' || b == b'\r' || b == b'\t') {
            continue;
        }
        start = b == b'\n';
        if n < out.len() {
            out[n] = b;
        }
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_kernel_loses_its_comments_and_nothing_else() {
        assert_eq!(crate::lean!("// All.\nfn a() { // it\n\n    let x = 1 / 2; // half\n}\n// \u{e9}"), "fn a() { \nlet x = 1 / 2; \n}\n");
        assert_eq!((crate::lean!(""), crate::lean!("//"), crate::lean!("/")), ("", "", "/"));
    }
}
