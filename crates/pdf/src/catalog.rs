//! What a file says about its sheets as a whole: how they are numbered, its bookmarks and its layers.

use std::collections::{HashMap, HashSet};

use hayro_syntax::Pdf;
use hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, String as Bytes};

use crate::limits;

/// A text of the file (not of a sheet) as characters.
pub(crate) fn text(b: &[u8]) -> String {
    let s: String = match b {
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // Files that write UTF-8 without saying so are common; Latin-1 otherwise.
        _ => std::str::from_utf8(b).map_or_else(|_| b.iter().map(|b| char::from(*b)).collect(), str::to_string),
    };
    let clean: String = s.chars().filter(|c| !c.is_control()).take(limits::NAME).collect();
    clean.trim().to_string()
}

fn utf16(b: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|p| unit(*p)).collect();
    String::from_utf16_lossy(&units)
}

fn root(pdf: &Pdf) -> Option<Dict<'_>> {
    pdf.xref().get::<Dict<'_>>(pdf.xref().root_id())
}

/// The names of the layers, in the order the file shows them.
pub(crate) fn layers(pdf: &Pdf) -> Vec<String> {
    let mut out = Vec::new();
    let Some(groups) = root(pdf).and_then(|r| r.get::<Dict<'_>>("OCProperties")).and_then(|p| p.get::<Array<'_>>("OCGs")) else {
        return out;
    };
    let mut met = HashSet::new();
    for g in groups.filter_iter::<Dict<'_>>().take(limits::LAYERS) {
        if let Some(n) = g.get::<Bytes<'_>>("Name").map(|n| text(n.as_bytes())).filter(|n| !n.is_empty())
            && met.insert(n.clone())
        {
            out.push(n);
        }
    }
    out
}

/// How the file numbers each of its `count` sheets.
pub(crate) fn labels(pdf: &Pdf, count: usize) -> Vec<Option<String>> {
    let mut from: Vec<(usize, Dict<'_>)> = Vec::new();
    if let Some(tree) = root(pdf).and_then(|r| r.get::<Dict<'_>>("PageLabels")) {
        let mut open = vec![(tree, 0usize)];
        while let Some((d, depth)) = open.pop() {
            if let Some(n) = d.get::<Array<'_>>("Nums") {
                let mut key = None;
                for o in n.iter::<Object<'_>>().take(2 * limits::SHEETS) {
                    match (key.take(), o) {
                        (None, Object::Number(k)) => key = usize::try_from(k.as_i64()).ok(),
                        (Some(k), Object::Dict(d)) => from.push((k, d)),
                        _ => {}
                    }
                }
            }
            if depth < 8
                && let Some(kids) = d.get::<Array<'_>>("Kids")
            {
                open.extend(kids.filter_iter::<Dict<'_>>().take(limits::SHEETS).map(|k| (k, depth + 1)));
            }
            if open.len() > limits::SHEETS {
                break;
            }
        }
    }
    from.sort_by_key(|(k, _)| *k);
    let mut out = vec![None; count];
    for (i, (k, d)) in from.iter().enumerate() {
        let until = from.get(i + 1).map_or(count, |(k, _)| *k).min(count);
        let before = d.get::<Bytes<'_>>("P").map(|p| text(p.as_bytes())).unwrap_or_default();
        let first = d.get::<u32>("St").unwrap_or(1).max(1);
        let style = d.get::<Name<'_>>("S").and_then(|s| s.as_ref().first().copied());
        for (n, slot) in out.iter_mut().take(until).skip(*k).enumerate() {
            let number = first.saturating_add(u32::try_from(n).unwrap_or(u32::MAX));
            let label = format!("{before}{}", style.map(|s| numeral(s, number)).unwrap_or_default());
            *slot = Some(label).filter(|l| !l.trim().is_empty());
        }
    }
    out
}

fn numeral(style: u8, n: u32) -> String {
    let word = match style {
        b'R' | b'r' if n < 5000 => {
            const PARTS: [(u32, &str); 13] = [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ];
            let mut left = n;
            let mut s = String::new();
            for (v, w) in PARTS {
                while left >= v {
                    s.push_str(w);
                    left -= v;
                }
            }
            s
        }
        // A to Z, then AA to ZZ.
        b'A' | b'a' if n <= 26 * 20 => {
            let letter = char::from(b'A' + u8::try_from((n - 1) % 26).unwrap_or(0));
            std::iter::repeat_n(letter, 1 + (n as usize - 1) / 26).collect()
        }
        _ => return n.to_string(),
    };
    if style.is_ascii_lowercase() { word.to_ascii_lowercase() } else { word }
}

/// The bookmark of each sheet, by the sheet's own number in the file.
pub(crate) fn bookmarks(pdf: &Pdf) -> HashMap<ObjectIdentifier, String> {
    let mut out = HashMap::new();
    let Some(root) = root(pdf) else { return out };
    let Some(first) = root.get::<Dict<'_>>("Outlines").and_then(|o| o.get::<Dict<'_>>("First")) else { return out };
    let mut met = HashSet::new();
    let mut open = vec![first];
    while let Some(d) = open.pop() {
        if d.obj_id().is_some_and(|i| !met.insert(i)) || met.len() > 4 * limits::SHEETS || open.len() > 4 * limits::SHEETS {
            continue;
        }
        // Inner ones first: they are the more exact, but the sheet keeps the first that names it.
        open.extend(d.get::<Dict<'_>>("Next"));
        open.extend(d.get::<Dict<'_>>("First"));
        let goal = d.get::<Array<'_>>("Dest").or_else(|| d.get::<Dict<'_>>("A").and_then(|a| a.get::<Array<'_>>("D")));
        let sheet = goal.and_then(|g| match g.raw_iter().next() {
            Some(MaybeRef::Ref(r)) => Some(ObjectIdentifier::from(r)),
            _ => None,
        });
        if let (Some(sheet), Some(t)) = (sheet, d.get::<Bytes<'_>>("Title")) {
            let t = text(t.as_bytes());
            if !t.is_empty() {
                out.entry(sheet).or_insert(t);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_and_numerals_of_the_file() {
        assert_eq!(text(b"\xfe\xff\x00P\x00l\x00\xe1\x00n"), "Plán");
        assert_eq!(text(b"Escalera\xf3"), "Escaleraó");
        assert_eq!(text("Planta día".as_bytes()), "Planta día");
        let n = |s, n| numeral(s, n);
        assert_eq!([n(b'r', 4), n(b'R', 1994), n(b'A', 27), n(b'a', 2), n(b'D', 7)], ["iv", "MCMXCIV", "AA", "b", "7"]);
        assert_eq!(numeral(b'R', u32::MAX), u32::MAX.to_string());
    }
}
