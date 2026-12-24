//! Lengths and scales as they are written on plans: `12'-6 1/2"`, `3.50 m`, `1/4" = 1'-0"`, `ESC. 1:100`.

/// The unit a length was written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    None,
    Feet,
    Inches,
    Metres,
    Centimetres,
    Millimetres,
}

impl Unit {
    /// Inches in one; a bare number is taken as it is.
    pub fn inches(self) -> f64 {
        match self {
            Unit::None | Unit::Inches => 1.0,
            Unit::Feet => 12.0,
            Unit::Metres => 1000.0 / 25.4,
            Unit::Centimetres => 10.0 / 25.4,
            Unit::Millimetres => 1.0 / 25.4,
        }
    }
}

/// A length read from a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Length {
    /// Inches, or the bare number when there is no unit.
    pub value: f64,
    pub unit: Unit,
}

/// A scale written on a sheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    /// The scale alone, without what stands around it.
    pub text: String,
    /// Real length for one of paper; `None`: it says that it has no scale.
    pub ratio: Option<f64>,
}

/// One way to write quotes, fractions and spaces.
pub(crate) fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{2019}' | '\u{2018}' | '\u{2032}' | '\u{b4}' | '`' => out.push('\''),
            '\u{201d}' | '\u{201c}' | '\u{2033}' => out.push('"'),
            '\u{2013}' | '\u{2014}' | '\u{2212}' | '\u{2010}' | '\u{2011}' | '\u{ad}' => out.push('-'),
            '\u{2044}' => out.push('/'),
            '\u{bd}' => out.push_str(" 1/2"),
            '\u{bc}' => out.push_str(" 1/4"),
            '\u{be}' => out.push_str(" 3/4"),
            '\u{215b}' => out.push_str(" 1/8"),
            '\u{215c}' => out.push_str(" 3/8"),
            '\u{215d}' => out.push_str(" 5/8"),
            '\u{215e}' => out.push_str(" 7/8"),
            '\u{2236}' => out.push(':'),
            c if c.is_whitespace() || c == '\u{a0}' => out.push(' '),
            c => out.push(c),
        }
    }
    out.replace("''", "\"")
}

/// Reads along a text, one letter after the other.
struct Reading<'a> {
    s: &'a [char],
    at: usize,
}

impl Reading<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.at).copied()
    }
    fn spaces(&mut self) {
        while self.peek() == Some(' ') {
            self.at += 1;
        }
    }
    fn take(&mut self, word: &str) -> bool {
        let n = word.chars().count();
        let there = self.s.get(self.at..self.at + n).is_some_and(|s| s.iter().zip(word.chars()).all(|(a, b)| a.eq_ignore_ascii_case(&b)));
        if there {
            self.at += n;
        }
        there
    }
    /// `word`, and no letter after it.
    fn word(&mut self, word: &str) -> bool {
        let from = self.at;
        let ok = self.take(word) && !self.peek().is_some_and(char::is_alphanumeric);
        if !ok {
            self.at = from;
        }
        ok
    }
    fn whole(&mut self) -> Option<f64> {
        let from = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) && self.at - from < 9 {
            self.at += 1;
        }
        self.s.get(from..self.at)?.iter().collect::<String>().parse().ok()
    }
    /// `/8` after a number.
    fn under(&mut self) -> Option<f64> {
        let from = self.at;
        if self.take("/")
            && let Some(d) = self.whole().filter(|d| *d > 0.0)
        {
            return Some(d);
        }
        self.at = from;
        None
    }
    /// `12`, `12.5`, `3/8`, `2 3/8`, `5-1/4`.
    fn number(&mut self) -> Option<f64> {
        let from = self.at;
        let mut n = if self.peek() == Some('.') { 0.0 } else { self.whole()? };
        if let Some(d) = self.under() {
            return Some(n / d);
        }
        let dot = self.at;
        if matches!(self.peek(), Some('.' | ',')) {
            self.at += 1;
            let begin = self.at;
            match self.whole() {
                // `1,998` is one thousand and so on; `2,40` is how many countries write 2.40.
                Some(k) if self.s.get(dot) == Some(&',') && self.at - begin == 3 => n = n * 1000.0 + k,
                Some(k) => n += k / 10f64.powi(i32::try_from(self.at - begin).ok()?),
                None => {
                    self.at = dot;
                    if dot == from {
                        return None;
                    }
                }
            }
            return Some(n);
        }
        if matches!(self.peek(), Some(' ' | '-')) {
            self.at += 1;
            if let Some(a) = self.whole()
                && let Some(b) = self.under()
                && a < b
            {
                return Some(n + a / b);
            }
            self.at = dot;
        }
        Some(n)
    }
    fn length(&mut self) -> Option<Length> {
        let n = self.number()?;
        let after = self.at;
        self.spaces();
        if self.take("'") || self.word("ft") || self.word("feet") {
            let feet = n * 12.0;
            let after = self.at;
            while matches!(self.peek(), Some(' ' | '-')) {
                self.at += 1;
            }
            if self.at > after || self.peek().is_some_and(|c| c.is_ascii_digit()) {
                let gap = self.at > after;
                if let Some(i) = self.number() {
                    let here = self.at;
                    self.spaces();
                    let marked = self.take("\"") || self.word("in");
                    if !marked {
                        self.at = here;
                    }
                    // `12'-6` without its mark; `12' 6` could be two things.
                    if (marked || (gap && self.s.get(after) == Some(&'-'))) && i < 1000.0 {
                        return Some(Length { value: feet + i, unit: Unit::Feet });
                    }
                }
            }
            self.at = after;
            return Some(Length { value: feet, unit: Unit::Feet });
        }
        if self.take("\"") || self.word("in") || self.word("inches") {
            return Some(Length { value: n, unit: Unit::Inches });
        }
        for (w, unit) in [("mm", Unit::Millimetres), ("cm", Unit::Centimetres), ("m", Unit::Metres), ("mts", Unit::Metres), ("mt", Unit::Metres)] {
            if self.word(w) {
                return Some(Length { value: n * unit.inches(), unit });
            }
        }
        self.at = after;
        Some(Length { value: n, unit: Unit::None })
    }
}

/// The length that `text` is, and nothing else but a sign or a plus-or-minus.
#[cfg(feature = "read")]
pub(crate) fn length(text: &str) -> Option<Length> {
    let p = plain(text);
    let t = p.trim().trim_start_matches(['\u{b1}', '+', '\u{d8}', '\u{2300}', '~']).trim_start();
    let t = t.trim_end_matches("+/-").trim_end_matches(['\u{b1}', '.']).trim_end();
    let s: Vec<char> = t.chars().collect();
    let mut r = Reading { s: &s, at: 0 };
    let l = r.length()?;
    r.spaces();
    (r.at == s.len() && l.value.is_finite()).then_some(l)
}

const FEET: [f64; 13] = [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 200.0, 300.0];
const INCHES: [f64; 15] = [1.0 / 32.0, 1.0 / 16.0, 3.0 / 32.0, 1.0 / 8.0, 3.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 6.0, 12.0];
const METRIC: [f64; 24] = [
    1.0, 2.0, 2.5, 5.0, 7.5, 10.0, 15.0, 20.0, 25.0, 30.0, 33.0, 40.0, 50.0, 60.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0,
    1000.0,
];

const SITE: [f64; 8] = [750.0, 1250.0, 1500.0, 2000.0, 2500.0, 4800.0, 5000.0, 10000.0];

/// The scale that plans are drawn at which `ratio` is.
pub(crate) fn usual(ratio: f64) -> Option<f64> {
    let all = INCHES.iter().map(|i| 12.0 / i).chain(FEET.iter().map(|f| 12.0 * f)).chain(METRIC).chain(SITE);
    all.min_by(|a, b| (a - ratio).abs().total_cmp(&(b - ratio).abs())).filter(|r| (ratio / r - 1.0).abs() < 1e-3)
}

pub(crate) fn is_usual(ratio: f64) -> bool {
    usual(ratio).is_some()
}

const WORDS: [&str; 7] = ["SCALE", "ESCALA", "ESC", "SC", "ECHELLE", "MASSSTAB", "SCALA"];

/// The scale written in `text`, if there is one.
pub(crate) fn note(text: &str) -> Option<Note> {
    let p = plain(text);
    let s: Vec<char> = p.chars().collect();
    let cut = |a: usize, b: usize| s.get(a..b).map(|c| c.iter().collect::<String>().trim().to_string()).unwrap_or_default();
    // Two lengths and an equals sign.
    for eq in s.iter().enumerate().filter(|(_, c)| **c == '=').map(|(i, _)| i) {
        let mut r = Reading { s: &s, at: eq + 1 };
        r.spaces();
        let Some(right) = r.length() else { continue };
        let end = r.at;
        let mut best: Option<(bool, usize, f64)> = None;
        for from in (eq.saturating_sub(16)..eq).rev() {
            let starts = s.get(from).is_some_and(|c| c.is_ascii_digit() || *c == '.')
                && !from.checked_sub(1).and_then(|i| s.get(i)).is_some_and(|c| c.is_alphanumeric() || matches!(c, '/' | '.' | ','));
            let mut r = Reading { s: &s, at: from };
            let left = if starts { r.length() } else { None };
            r.spaces();
            let Some(left) = left.filter(|_| r.at == eq) else { continue };
            // `1 = 50` is not a scale, `1" = 50` is short for feet nowhere.
            if left.unit == Unit::None || right.unit == Unit::None || left.value <= 0.0 || right.value <= 0.0 {
                continue;
            }
            let ratio = left.value.max(right.value) / left.value.min(right.value);
            if !(1.0..=20000.0).contains(&ratio) {
                continue;
            }
            // `2 3/16"` can be the number of the view and `3/16"`: the reading that is a usual scale counts.
            let usual = is_usual(ratio);
            if best.is_none_or(|(u, ..)| usual || !u) {
                best = Some((usual, from, ratio));
            }
        }
        if let Some((_, from, ratio)) = best {
            return Some(Note { text: cut(from, end), ratio: Some(ratio) });
        }
    }
    let upper = p.to_uppercase();
    let worded = words(&upper).any(|w| WORDS.contains(&w));
    // One to so many.
    for at in 0..s.len() {
        if at.checked_sub(1).and_then(|i| s.get(i)).is_some_and(|c| c.is_alphanumeric() || matches!(c, ':' | '.' | ',' | '/')) {
            continue;
        }
        let mut r = Reading { s: &s, at };
        if !r.take("1") {
            continue;
        }
        r.spaces();
        let slash = worded && r.peek() == Some('/');
        if !(r.take(":") || r.take("/")) {
            continue;
        }
        r.spaces();
        let Some(n) = r.number() else { continue };
        if r.peek().is_some_and(|c| c.is_alphanumeric() || matches!(c, ':' | '"' | '\'')) || !(1.0..=20000.0).contains(&n) {
            continue;
        }
        let alone = cut(0, at).is_empty() && cut(r.at, s.len()).is_empty();
        if worded || (alone && !slash && is_usual(n) && n >= 5.0) {
            return Some(Note { text: cut(at, r.at), ratio: Some(n) });
        }
    }
    let squeezed: String = upper.chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    let none = words(&squeezed).any(|w| w == "NTS")
        || ["NOT TO SCALE", "NO SCALE", "SIN ESCALA"].iter().any(|n| squeezed.contains(n))
        || upper.split(' ').any(|w| w == "S/E" || w == "N.T.S." || w == "N.T.S");
    none.then(|| Note { text: "NTS".into(), ratio: None })
}

/// A scale as a person gives it: as on a plan, `1:50`, `50` or `1` (the size on paper).
pub fn given(text: &str) -> Option<f64> {
    let t = text.trim();
    let ratio = note(&format!("SCALE {t}")).and_then(|n| n.ratio).or_else(|| t.parse::<f64>().ok());
    ratio.filter(|r| r.is_finite() && (0.01..=100_000.0).contains(r))
}

/// How a ratio is written: `1/4" = 1'-0"` for those of feet and inches, else `1:50`.
#[cfg(feature = "read")]
pub(crate) fn written(ratio: f64) -> String {
    let near = |r: f64| (ratio / r - 1.0).abs() < 1e-3;
    const PARTS: [(&str, f64); 14] = [
        ("1/32", 384.0),
        ("1/16", 192.0),
        ("3/32", 128.0),
        ("1/8", 96.0),
        ("3/16", 64.0),
        ("1/4", 48.0),
        ("3/8", 32.0),
        ("1/2", 24.0),
        ("3/4", 16.0),
        ("1", 12.0),
        ("1 1/2", 8.0),
        ("3", 4.0),
        ("6", 2.0),
        ("12", 1.0),
    ];
    if let Some((p, _)) = PARTS.iter().find(|(_, r)| near(*r)) {
        return format!("{p}\" = 1'-0\"");
    }
    format!("1:{}", (ratio * 100.0).round() / 100.0)
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty())
}

/// The name of a sheet of paper of this size (inches), whichever way it lies.
#[cfg(feature = "read")]
pub(crate) fn paper(w: f64, h: f64) -> Option<&'static str> {
    const PAPERS: [(&str, f64, f64); 20] = [
        ("Letter", 8.5, 11.0),
        ("Legal", 8.5, 14.0),
        ("Tabloid", 11.0, 17.0),
        ("ANSI C", 17.0, 22.0),
        ("ANSI D", 22.0, 34.0),
        ("ANSI E", 34.0, 44.0),
        ("ARCH A", 9.0, 12.0),
        ("ARCH B", 12.0, 18.0),
        ("ARCH C", 18.0, 24.0),
        ("ARCH D", 24.0, 36.0),
        ("ARCH E1", 30.0, 42.0),
        ("ARCH E", 36.0, 48.0),
        ("A5", 5.827, 8.268),
        ("A4", 8.268, 11.693),
        ("A3", 11.693, 16.535),
        ("A2", 16.535, 23.386),
        ("A1", 23.386, 33.11),
        ("A0", 33.11, 46.811),
        ("B1", 27.835, 39.37),
        ("B2", 19.685, 27.835),
    ];
    let (a, b) = (w.min(h), w.max(h));
    PAPERS.iter().find(|(_, x, y)| (a - x).abs() < 0.12 && (b - y).abs() < 0.12).map(|(n, ..)| *n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "read")]
    #[test]
    fn lengths_as_plans_write_them() {
        let v = |s: &str| length(s).map(|l| (l.value * 1e6).round() / 1e6);
        for (s, want) in [
            ("12'-6 1/2\"", 150.5),
            ("12'-6\u{bd}\"", 150.5),
            ("12\u{2019}-6\u{201d}", 150.0),
            ("12' - 0\"", 144.0),
            ("12'", 144.0),
            ("9'-10", 118.0),
            ("3/8\"", 0.375),
            ("5-1/4\"", 5.25),
            ("2 ft", 24.0),
            ("6 1/2''", 6.5),
            ("2.54 cm", 1.0),
            ("254 mm", 10.0),
            ("1.27 m", 50.0),
            ("3.50", 3.5),
            ("2,40", 2.4),
            ("1,250", 1250.0),
            ("\u{b1}10'-0\"", 120.0),
        ] {
            assert_eq!(v(s), Some(want), "{s}");
        }
        for s in ["", "W1", "A-101", "12 x 6", "R 5 1/2 of", "-", "'", "\"", "1/0\"", "."] {
            assert_eq!(v(s), None, "{s}");
        }
        assert_eq!(length("3500").map(|l| l.unit), Some(Unit::None));
    }

    #[test]
    fn scales_as_plans_write_them() {
        let r = |s: &str| note(s).map(|n| n.ratio.map(|r| (r * 1e3).round() / 1e3));
        for (s, want) in [
            ("SCALE: 1/4\" = 1'-0\"", 48.0),
            ("1/4\"=1'-0\"", 48.0),
            ("3/16\" = 1'-0\"   PLAN: THE LOT", 64.0),
            ("2 3/16\" = 1'-0\"", 64.0),
            ("1 1/2\" = 1'-0\"", 8.0),
            ("1'-0\" = 1/8\"", 96.0),
            ("1\" = 20'", 240.0),
            ("1\" = 20'-0\"", 240.0),
            ("ESC. 1:100", 100.0),
            ("Escala 1 : 50", 50.0),
            ("ESC 1/75", 75.0),
            ("1:50", 50.0),
            ("1\u{2236}20", 20.0),
        ] {
            assert_eq!(r(s), Some(Some(want)), "{s}");
        }
        assert_eq!(note("SCALE: 3/8\u{2033} = 1\u{2032}-0\u{2033}   PLAN").map(|n| n.text).as_deref(), Some("3/8\" = 1'-0\""));
        assert_eq!(r("N.T.S."), Some(None));
        assert_eq!(r("NOT TO SCALE"), Some(None));
        for s in ["SLOPE 1:12 MAX", "12:30", "1:7", "X = 5", "SCALE: AS NOTED", "DATE 1/50/20", "AREA = 120 SF", "R=5'", "=", "1:", "SCALE", "HINTS"]
        {
            assert_eq!(r(s), None, "{s}");
        }
        assert_eq!(["1/4\" = 1'-0\"", "1:50", "50", "1", "0", "x"].map(given), [Some(48.0), Some(50.0), Some(50.0), Some(1.0), None, None]);
    }

    #[cfg(feature = "read")]
    #[test]
    fn scales_and_papers_by_their_names() {
        assert_eq!([written(48.0), written(50.0)], ["1/4\" = 1'-0\"", "1:50"]);
        assert_eq!(paper(36.0, 24.0), Some("ARCH D"));
        assert_eq!(paper(210.0 / 25.4, 297.0 / 25.4), Some("A4"));
        assert_eq!(paper(10.0, 10.0), None);
    }
}
