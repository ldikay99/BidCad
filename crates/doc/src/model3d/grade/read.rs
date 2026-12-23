//! A grade out of its text without a whole JSON library: the browser modules that make pictures
//! are small, and this is all the JSON they meet.

use super::{Grade3d, MAX_CURVE_POINTS, curve_of, hex_color};

/// Deepest brackets that are looked into: a curve in a grade.
const DEEP: usize = 3;
/// Most numbers of one field.
const NUMBERS: usize = 512;

enum Token<'a> {
    Open,
    Close,
    Text(&'a [u8]),
    Number(f64),
    /// `true`, `false`, `null`.
    Word,
}

struct Tokens<'a>(&'a [u8]);

impl<'a> Tokens<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        let (a, b) = self.0.split_at_checked(n).unwrap_or((self.0, &[]));
        self.0 = b;
        a
    }

    /// Commas and colons say nothing that the order does not.
    fn next(&mut self) -> Option<Token<'a>> {
        let blank = self.0.iter().take_while(|b| b.is_ascii_whitespace() || **b == b',' || **b == b':').count();
        self.take(blank);
        match *self.0.first()? {
            b'{' | b'[' => {
                self.take(1);
                Some(Token::Open)
            }
            b'}' | b']' => {
                self.take(1);
                Some(Token::Close)
            }
            b'"' => {
                self.take(1);
                let mut escaped = false;
                let n = self.0.iter().position(|b| {
                    let end = *b == b'"' && !escaped;
                    escaped = *b == b'\\' && !escaped;
                    end
                })?;
                let t = self.take(n);
                self.take(1);
                Some(Token::Text(t))
            }
            b'-' | b'0'..=b'9' => {
                let n = self.0.iter().take_while(|b| matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')).count();
                number(self.take(n)).map(Token::Number)
            }
            b'a'..=b'z' => {
                let n = self.0.iter().take_while(|b| b.is_ascii_lowercase()).count();
                self.take(n);
                Some(Token::Word)
            }
            _ => None,
        }
    }
}

/// A number of a text; right to the last bit as long as it has at most fifteen digits, as all in a grade have.
fn number(t: &[u8]) -> Option<f64> {
    let (minus, t) = t.strip_prefix(b"-").map_or((false, t), |t| (true, t));
    let (mut digits, mut power, mut after, mut rest) = (0u64, 0i32, false, t);
    while let Some((b, r)) = rest.split_first() {
        match b {
            b'0'..=b'9' if digits < 1 << 52 => {
                digits = digits * 10 + u64::from(b - b'0');
                power -= i32::from(after);
            }
            // Finer than anything here; before the point it only makes the number larger.
            b'0'..=b'9' => power = power.saturating_add(i32::from(!after)),
            b'.' if !after => after = true,
            b'e' | b'E' => break,
            _ => return None,
        }
        rest = r;
    }
    if let Some((_, e)) = rest.split_first() {
        let (down, e) = match e.split_first()? {
            (b'-', e) => (true, e),
            (b'+', e) => (false, e),
            _ => (false, e),
        };
        if e.is_empty() || !e.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let n = e.iter().fold(0i32, |n, b| n.saturating_mul(10).saturating_add(i32::from(b - b'0')));
        power = power.saturating_add(if down { -n } else { n });
    }
    let v = digits as f64;
    let v = if power < 0 { v / 10f64.powi(power.saturating_neg()) } else { v * 10f64.powi(power) };
    let v = if digits == 0 { 0.0 } else { v };
    Some(if minus { -v } else { v })
}

/// A grade out of [`Grade3d::text`] or other JSON; what is not known is left out, and what is no JSON is a
/// plain one.
pub fn read(text: &str) -> Grade3d {
    fields(text).unwrap_or_default()
}

fn fields(text: &str) -> Option<Grade3d> {
    let mut g = Grade3d::default();
    let mut from = Tokens(text.trim_start().as_bytes());
    if from.0.first() != Some(&b'{') {
        return None;
    }
    from.take(1);
    loop {
        let key = match from.next()? {
            Token::Close => return Some(g),
            Token::Text(k) => k,
            _ => return None,
        };
        let key = std::str::from_utf8(key).unwrap_or_default();
        match from.next()? {
            Token::Number(n) => {
                g.set(key, n);
            }
            Token::Text(t) => {
                let t = std::str::from_utf8(t).unwrap_or_default();
                match key {
                    "look" => g.name_look(t),
                    "shadowsColor" => g.shadows_color = hex_color(t).unwrap_or(g.shadows_color),
                    "lightsColor" => g.lights_color = hex_color(t).unwrap_or(g.lights_color),
                    _ => {}
                }
            }
            Token::Open => {
                let mut deep = 1usize;
                let (mut n, mut points) = (Vec::new(), Vec::new());
                while deep > 0 {
                    match from.next()? {
                        Token::Open => {
                            deep += 1;
                            n.clear();
                        }
                        Token::Close => {
                            deep -= 1;
                            if let (1, [x, y, ..]) = (deep, n.as_slice()) {
                                points.push([*x, *y]);
                            }
                            if deep > 0 {
                                n.clear();
                            }
                        }
                        Token::Number(v) if deep < DEEP && n.len() < NUMBERS => n.push(v),
                        _ => {}
                    }
                    points.truncate(MAX_CURVE_POINTS * 16);
                }
                let color = <[f64; 3]>::try_from(n).ok().map(|c| c.map(|v| v.clamp(0.0, 1.0) as f32));
                match (key, color) {
                    ("curve", _) => g.curve = curve_of(points.into_iter()),
                    ("shadowsColor", Some(c)) => g.shadows_color = c,
                    ("lightsColor", Some(c)) => g.lights_color = c,
                    _ => {}
                }
            }
            Token::Word => {}
            Token::Close => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model3d::ADJUSTMENTS;

    /// The same as the whole library reads, without what is not known.
    fn known(t: &str) -> Grade3d {
        Grade3d { other: Default::default(), ..Grade3d::parse(t) }
    }

    #[test]
    fn it_reads_what_the_library_reads() {
        let mut g = Grade3d { look: "warm evening".into(), curve: vec![[0.0, 0.0457], [0.25, 0.2551], [1.0, 0.98]], ..Grade3d::default() };
        (g.shadows_color, g.lights_color) = ([0.2, 0.4, 0.6], [1.0, 0.0, 0.8]);
        let mut x = 7u32;
        for round in 0..400 {
            for a in &ADJUSTMENTS {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                g.set(a.key, a.min + (a.max - a.min) * f64::from(x >> 8) / f64::from(1u32 << 24));
            }
            let t = g.text();
            assert_eq!(read(&t), known(&t), "{round}: {t}");
        }
        for t in [
            "",
            "{}",
            " { } ",
            "null",
            "[1]",
            r#"{"contrast": 1.5e1, "glow": 2E+1, "exposure": -1e-1, "tint": -0}"#,
            r#"{"new": {"a": [1, {"b": "}"}], "c": null}, "contrast": 5, "x": true, "vignette": null}"#,
            r##"{"shadowsColor": [0, 0.5, 9], "lightsColor": "#zzz", "curve": [[0.5, 0.6], [0, 0.1], [0.5, 0.7]]}"##,
            r#"{"look": 5, "contrast": "x", "curve": 3, "saturation": 1e400}"#,
            r#"{"say \"it\"": 3, "contrast": 100000000000000000000000}"#,
        ] {
            assert_eq!(read(t), known(t), "{t}");
        }
    }

    #[test]
    fn hostile_texts_do_no_harm() {
        for t in [
            "{",
            "{\"contrast\"",
            "{\"contrast\":",
            "{\"a\":\"\\",
            "{\"curve\":[[",
            "{\"curve\":[[1",
            "{\"contrast\":1-2}",
            "{\"contrast\":1e}",
            "{]",
            "{\"a\":}",
            "\u{fe0f}{",
        ] {
            assert!(read(t).is_plain(), "{t}");
        }
        assert!(read(&"[".repeat(100_000)).is_plain() && read(&format!("{{\"curve\":{}", "[".repeat(100_000))).is_plain());
        let long = format!("{{\"contrast\":{}, \"curve\":[{}[1,1]]}}", "9".repeat(100_000), "[0.5,-3],".repeat(20_000));
        assert!(read(&long).contrast <= 100.0);
        assert_eq!(read(&format!("{{\"contrast\":1e{}}}", "9".repeat(400))).contrast, 0.0);
    }
}
