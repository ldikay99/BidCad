//! Lengths the way programs and people write them in a building document: a number in the unit of
//! the document, or a text with its own unit (`"150 mm"`, `"8' 6\""`).

use serde_json::Value;

/// Units a document can be written in, with the metres in each.
pub const UNITS: [(&str, f64); 5] = [("m", 1.0), ("cm", 0.01), ("mm", 0.001), ("ft", 0.3048), ("in", 0.0254)];

/// How the lengths of a document turn into drawing units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub name: &'static str,
    /// Drawing units in one unit of the document.
    pub scale: f64,
    /// Drawing units in a metre.
    pub per_metre: f64,
}

impl Unit {
    /// The unit called `name` (`"drawing"`: the drawing's own) in a drawing with `per_metre` units
    /// in a metre.
    pub fn named(name: &str, per_metre: f64) -> Option<Unit> {
        let t = name.trim().to_ascii_lowercase();
        let t = match t.as_str() {
            "metre" | "metres" | "meter" | "meters" => "m",
            "centimetres" | "centimeters" => "cm",
            "millimetres" | "millimeters" => "mm",
            "feet" | "foot" => "ft",
            "inches" | "inch" => "in",
            t => t,
        };
        if t == "drawing" {
            return Some(Unit { name: "drawing", scale: 1.0, per_metre });
        }
        UNITS.iter().find(|(n, _)| *n == t).map(|(n, m)| Unit { name: n, scale: m * per_metre, per_metre })
    }

    /// Decimals worth writing: about a hundredth of a millimetre.
    pub fn decimals(&self) -> i32 {
        let metres = self.scale / self.per_metre;
        (5.0 + metres.log10()).round().clamp(1.0, 9.0) as i32
    }

    /// A length of the drawing in this unit, without noise.
    pub fn out(&self, v: f64) -> f64 {
        round(v / self.scale, self.decimals())
    }

    /// Differences below this, in drawing units, come from writing with so many decimals.
    pub fn noise(&self) -> f64 {
        1.5 * 10f64.powi(-self.decimals()) * self.scale
    }

    /// A length as written, in drawing units; `None` when it is not one.
    pub fn read(&self, v: &Value) -> Option<f64> {
        let n = match v {
            Value::Number(n) => n.as_f64()? * self.scale,
            Value::String(t) => self.text(t)?,
            _ => return None,
        };
        bidcad_geom::in_range(n).then_some(n)
    }

    fn text(&self, t: &str) -> Option<f64> {
        let t = t.trim();
        if let Ok(v) = t.parse::<f64>() {
            return Some(v * self.scale);
        }
        let lower = t.to_ascii_lowercase();
        for (name, metres) in [("mm", 0.001), ("cm", 0.01), ("m", 1.0), ("ft", 0.3048), ("in", 0.0254)] {
            if let Some(v) = lower.strip_suffix(name).and_then(|n| n.trim().parse::<f64>().ok()) {
                return Some(v * metres * self.per_metre);
            }
        }
        // Feet and inches: 8' 6", 6 1/2".
        if t.contains(['\'', '"']) {
            return crate::units::parse_distance(t).map(|inches| inches * 0.0254 * self.per_metre);
        }
        None
    }
}

/// `v` with `decimals` decimals.
pub fn round(v: f64, decimals: i32) -> f64 {
    let k = 10f64.powi(decimals);
    let r = (v * k).round() / k;
    // Not "-0".
    if r == 0.0 || !r.is_finite() { if r == 0.0 { 0.0 } else { v } } else { r }
}

/// The candidate closest to a misspelt word, when one is close.
pub fn closest<'a>(word: &str, among: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let plain = |t: &str| t.chars().filter(char::is_ascii_alphanumeric).take(40).collect::<String>().to_ascii_lowercase();
    let w = plain(word);
    if w.is_empty() {
        return None;
    }
    let far = |c: &str| {
        let c = plain(c);
        if c == w { 0 } else { edits(w.as_bytes(), c.as_bytes()) }
    };
    among.into_iter().map(|c| (far(c), c)).min_by_key(|(d, _)| *d).filter(|(d, _)| *d <= 1 + w.len() / 4).map(|(_, c)| c)
}

/// Letters to change, add or drop to get from one word to the other.
fn edits(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = i;
        let mut left = i + 1;
        if let Some(f) = row.first_mut() {
            *f = left;
        }
        for (y, cell) in b.iter().zip(row.iter_mut().skip(1)) {
            let up = *cell;
            left = (corner + usize::from(x != y)).min(up + 1).min(left + 1);
            corner = up;
            *cell = left;
        }
    }
    row.last().copied().unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lengths_in_every_unit() {
        let mm = Unit::named("m", 1000.0).unwrap();
        let near = |v: Value, want: f64| {
            let got = mm.read(&v).unwrap();
            assert!((got - want).abs() < 1e-9 * want.abs().max(1.0), "{v}: {got}");
        };
        near(json!(2.5), 2500.0);
        near(json!("2.5"), 2500.0);
        near(json!("150 mm"), 150.0);
        near(json!("15cm"), 150.0);
        near(json!("8' 6\""), 102.0 * 25.4);
        near(json!("6 1/2\""), 6.5 * 25.4);
        near(json!("2ft"), 609.6);
        for v in [json!("NaN"), json!("inf m"), json!("wide"), json!(""), json!(null), json!([1]), json!(1e300), json!("1e300m")] {
            assert_eq!(mm.read(&v), None, "{v}");
        }
        assert_eq!(Unit::named("metres", 1.0).map(|u| u.name), Some("m"));
        assert_eq!(Unit::named("yards", 1.0), None);
        assert_eq!((mm.decimals(), Unit::named("mm", 1000.0).unwrap().decimals()), (5, 2));
        assert_eq!(mm.out(1234.500000001), 1.2345);
    }

    #[test]
    fn misspelt_words() {
        let names = ["thickness", "height", "points", "doors"];
        assert_eq!(closest("thikness", names), Some("thickness"));
        assert_eq!(closest("Height", names), Some("height"));
        assert_eq!(closest("door", names), Some("doors"));
        assert_eq!(closest("colour", names), None);
        assert_eq!(closest("", names), None);
    }
}
