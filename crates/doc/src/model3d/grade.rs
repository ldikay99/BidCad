//! How the light of a finished picture becomes the picture: what a photographer changes after
//! taking it. It belongs to the drawing (its pictures) or to one camera or animation, and never
//! changes the scene. What a program of another version wrote is kept as it is.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

mod read;

/// Most points of a curve, and the least distance between two of them.
pub const MAX_CURVE_POINTS: usize = 16;
const APART: f64 = 0.001;
/// Longest name of a look.
const MAX_LOOK: usize = 64;

/// One number of a [`Grade3d`].
#[derive(Clone, Copy, Debug)]
pub struct Adjustment {
    pub key: &'static str,
    pub min: f64,
    pub max: f64,
    /// The value that changes nothing.
    pub plain: f64,
    pub about: &'static str,
}

const fn adj(key: &'static str, min: f64, max: f64, about: &'static str) -> Adjustment {
    Adjustment { key, min, max, plain: 0.0, about }
}

/// Every number of a grade, in the order people meet them.
pub const ADJUSTMENTS: [Adjustment; 18] = [
    adj("exposure", -5.0, 5.0, "Brighter or darker, in stops"),
    adj("contrast", -100.0, 100.0, "Distance between dark and bright"),
    adj("highlights", -100.0, 100.0, "Bright parts; under 0 brings back a view or a sky that is too bright"),
    adj("shadows", -100.0, 100.0, "Dark parts; over 0 opens them"),
    adj("whites", -100.0, 100.0, "The brightest tones"),
    adj("blacks", -100.0, 100.0, "The darkest tones; under 0 makes them deeper"),
    adj("temperature", -100.0, 100.0, "Under 0 cooler (blue), over 0 warmer (orange)"),
    adj("tint", -100.0, 100.0, "Under 0 greener, over 0 more magenta"),
    adj("saturation", -100.0, 100.0, "Strength of all colours; -100 is black and white"),
    adj("vibrance", -100.0, 100.0, "Strength of the pale colours; skin and wood stay natural"),
    adj("shadowsAmount", 0.0, 100.0, "How much of `shadowsColor` the dark parts take"),
    adj("lightsAmount", 0.0, 100.0, "How much of `lightsColor` the bright parts take"),
    adj("sharpness", 0.0, 100.0, "Clearer edges and textures"),
    adj("glow", 0.0, 100.0, "Light round lamps, windows and signs"),
    adj("vignette", -100.0, 100.0, "Darker corners; under 0 brighter ones"),
    adj("grain", 0.0, 100.0, "Grain of film"),
    adj("softness", 0.0, 100.0, "A soft lens, most in the corners"),
    Adjustment { key: "lookAmount", min: 0.0, max: 100.0, plain: 100.0, about: "How much of the look" },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Grade3d {
    /// A ready-made look that the rest is added to; empty: none.
    pub look: String,
    /// 0 to 100.
    pub look_amount: f64,
    /// Stops.
    pub exposure: f64,
    pub contrast: f64,
    pub highlights: f64,
    pub shadows: f64,
    pub whites: f64,
    pub blacks: f64,
    pub temperature: f64,
    pub tint: f64,
    pub saturation: f64,
    pub vibrance: f64,
    /// From the brightness of the picture to that wanted, both 0 to 1; empty: as it is. Without a
    /// point at an end the curve goes to that corner.
    pub curve: Vec<[f64; 2]>,
    /// The hue that dark and bright parts take (sRGB), and how much.
    pub shadows_color: [f32; 3],
    pub shadows_amount: f64,
    pub lights_color: [f32; 3],
    pub lights_amount: f64,
    pub sharpness: f64,
    pub glow: f64,
    pub vignette: f64,
    pub grain: f64,
    pub softness: f64,
    /// Fields of a newer version, as JSON.
    pub other: BTreeMap<String, String>,
}

impl Default for Grade3d {
    fn default() -> Self {
        Grade3d {
            look: String::new(),
            look_amount: 100.0,
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            curve: Vec::new(),
            shadows_color: [0.2, 0.45, 0.62],
            shadows_amount: 0.0,
            lights_color: [1.0, 0.72, 0.4],
            lights_amount: 0.0,
            sharpness: 0.0,
            glow: 0.0,
            vignette: 0.0,
            grain: 0.0,
            softness: 0.0,
            other: BTreeMap::new(),
        }
    }
}

impl Grade3d {
    pub const COLORS: [&'static str; 2] = ["shadowsColor", "lightsColor"];

    fn number(&mut self, key: &str) -> Option<&mut f64> {
        Some(match key {
            "lookAmount" => &mut self.look_amount,
            "exposure" => &mut self.exposure,
            "contrast" => &mut self.contrast,
            "highlights" => &mut self.highlights,
            "shadows" => &mut self.shadows,
            "whites" => &mut self.whites,
            "blacks" => &mut self.blacks,
            "temperature" => &mut self.temperature,
            "tint" => &mut self.tint,
            "saturation" => &mut self.saturation,
            "vibrance" => &mut self.vibrance,
            "shadowsAmount" => &mut self.shadows_amount,
            "lightsAmount" => &mut self.lights_amount,
            "sharpness" => &mut self.sharpness,
            "glow" => &mut self.glow,
            "vignette" => &mut self.vignette,
            "grain" => &mut self.grain,
            "softness" => &mut self.softness,
            _ => return None,
        })
    }

    /// The number of this name.
    pub fn get(&self, key: &str) -> Option<f64> {
        Some(match key {
            "lookAmount" => self.look_amount,
            "exposure" => self.exposure,
            "contrast" => self.contrast,
            "highlights" => self.highlights,
            "shadows" => self.shadows,
            "whites" => self.whites,
            "blacks" => self.blacks,
            "temperature" => self.temperature,
            "tint" => self.tint,
            "saturation" => self.saturation,
            "vibrance" => self.vibrance,
            "shadowsAmount" => self.shadows_amount,
            "lightsAmount" => self.lights_amount,
            "sharpness" => self.sharpness,
            "glow" => self.glow,
            "vignette" => self.vignette,
            "grain" => self.grain,
            "softness" => self.softness,
            _ => return None,
        })
    }

    /// Set a number, as near to `v` as it may be. False when there is none of this name.
    pub fn set(&mut self, key: &str, v: f64) -> bool {
        let Some(a) = ADJUSTMENTS.iter().find(|a| a.key == key) else { return false };
        let v = if v.is_finite() { v.clamp(a.min, a.max) } else { a.plain };
        // Two decimals are finer than anybody sees, and keep the text of a drawing short.
        self.number(key).map(|x| *x = (v * 100.0).round() / 100.0).is_some()
    }

    /// Pictures are as they would be without it.
    pub fn is_plain(&self) -> bool {
        *self == Grade3d::default()
    }

    /// A grade as JSON has it. What is out of range or no number is as near as it may be; keys that
    /// are not known are kept.
    pub fn of(v: &Value) -> Grade3d {
        let mut g = Grade3d::default();
        for (key, v) in v.as_object().into_iter().flatten() {
            let known = match (key.as_str(), v) {
                (_, Value::Null) => true,
                ("look", Value::String(t)) => {
                    g.name_look(t);
                    true
                }
                ("shadowsColor", v) => grade_color(v).map(|c| g.shadows_color = c).is_some(),
                ("lightsColor", v) => grade_color(v).map(|c| g.lights_color = c).is_some(),
                ("curve", Value::Array(a)) => {
                    g.curve = curve(a);
                    true
                }
                (k, v) => v.as_f64().is_some_and(|n| g.set(k, n)),
            };
            if !known && !ADJUSTMENTS.iter().any(|a| a.key == key) && !Grade3d::COLORS.contains(&key.as_str()) && key != "look" && key != "curve" {
                g.other.insert(key.clone(), v.to_string());
            }
        }
        g
    }

    /// From [`Grade3d::text`], or any JSON; what is no grade is a plain one.
    pub fn parse(text: &str) -> Grade3d {
        serde_json::from_str(text).map(|v| Grade3d::of(&v)).unwrap_or_default()
    }

    /// The same without what is not known: for who only makes the picture.
    pub fn read(text: &str) -> Grade3d {
        read::read(text)
    }

    fn name_look(&mut self, t: &str) {
        self.look = t.trim().chars().take(MAX_LOOK).collect();
    }

    /// JSON to hand on; empty when it changes nothing.
    pub fn text(&self) -> String {
        if self.is_plain() { String::new() } else { Value::Object(self.to_json()).to_string() }
    }

    /// The same as JSON, only with what is not plain.
    pub fn to_json(&self) -> Map<String, Value> {
        let mut o: Map<String, Value> = self.other.iter().filter_map(|(k, v)| Some((k.clone(), serde_json::from_str(v).ok()?))).collect();
        let plain = Grade3d::default();
        if !self.look.is_empty() {
            o.insert("look".into(), json!(self.look));
        }
        for a in &ADJUSTMENTS {
            if let Some(v) = self.get(a.key).filter(|v| *v != a.plain) {
                o.insert(a.key.into(), json!(v));
            }
        }
        if !self.curve.is_empty() {
            o.insert("curve".into(), json!(self.curve));
        }
        for (key, c, p) in [("shadowsColor", self.shadows_color, plain.shadows_color), ("lightsColor", self.lights_color, plain.lights_color)] {
            if c != p {
                o.insert(key.into(), json!(hex(c)));
            }
        }
        o
    }
}

/// `"#rrggbb"` of an sRGB colour.
fn hex(c: [f32; 3]) -> String {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A colour of a grade: `"#rrggbb"` or three numbers from 0 to 1.
pub fn grade_color(v: &Value) -> Option<[f32; 3]> {
    if let Some(t) = v.as_str() {
        return hex_color(t);
    }
    let n: Vec<f32> = v.as_array()?.iter().map(|x| x.as_f64().map(|x| x.clamp(0.0, 1.0) as f32)).collect::<Option<_>>()?;
    n.try_into().ok()
}

fn hex_color(t: &str) -> Option<[f32; 3]> {
    let t = t.trim().strip_prefix('#').filter(|t| t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(t, 16).ok()?.to_be_bytes();
    Some([r, g, b].map(|b| f32::from(b) / 255.0))
}

fn curve(a: &[Value]) -> Vec<[f64; 2]> {
    let point = |v: &Value| {
        let p = v.as_array()?;
        Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
    };
    curve_of(a.iter().filter_map(point))
}

/// The points that can be used, from left to right.
fn curve_of(points: impl Iterator<Item = [f64; 2]>) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for p in points.take(256) {
        let p = p.map(|x| (x.clamp(0.0, 1.0) * 1e4).round() / 1e4);
        // Each to its place: they are few, and mostly in order.
        out.insert(out.partition_point(|o| o[0] <= p[0]), p);
    }
    out.dedup_by(|b, a| b[0] - a[0] < APART);
    out.truncate(MAX_CURVE_POINTS);
    out
}

impl Serialize for Grade3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Grade3d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Grade3d, D::Error> {
        Ok(Grade3d::of(&Value::deserialize(d)?))
    }
}

/// Where a camera or an animation keeps a grade of its own.
pub const GRADE_INFO: &str = "grade";

impl super::Model3d {
    /// The grade of its own pictures; `None`: they take that of the drawing.
    pub fn grade(&self) -> Option<Grade3d> {
        serde_json::from_str(self.info.get(GRADE_INFO)?).ok()
    }

    pub fn set_grade(&mut self, g: Option<&Grade3d>) {
        match g {
            Some(g) => self.info.insert(GRADE_INFO.into(), Value::Object(g.to_json()).to_string()),
            None => self.info.remove(GRADE_INFO),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_has_a_place() {
        let mut g = Grade3d::default();
        for (i, a) in ADJUSTMENTS.iter().enumerate() {
            assert_eq!(g.get(a.key), Some(a.plain), "{}", a.key);
            assert!(g.set(a.key, 1.0 + i as f64 * 0.1));
        }
        for (i, a) in ADJUSTMENTS.iter().enumerate() {
            assert!((g.get(a.key).unwrap() - (1.0 + i as f64 * 0.1)).abs() < 1e-9, "{}", a.key);
        }
        assert!(!g.set("brightness", 1.0) && g.get("brightness").is_none() && !g.is_plain());
    }

    #[test]
    fn the_text_gives_the_same_again_and_stays_short() {
        assert_eq!(serde_json::to_string(&Grade3d::default()).unwrap(), "{}");
        let v = json!({ "look": "warm evening", "lookAmount": 60, "contrast": 12.5, "curve": [[0.5, 0.6], [0, 0.05]], "shadowsColor": "#204060", "shadowsAmount": 20, "halation": { "size": 3 } });
        let g: Grade3d = serde_json::from_value(v).unwrap();
        assert_eq!((g.contrast, g.look_amount, g.curve.clone()), (12.5, 60.0, vec![[0.0, 0.05], [0.5, 0.6]]));
        assert_eq!(g.other["halation"], r#"{"size":3}"#);
        let back: Grade3d = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back, g);
        let mut m = super::super::Model3d::default();
        assert!(m.grade().is_none());
        m.set_grade(Some(&g));
        assert_eq!(m.grade(), Some(g));
        m.set_grade(None);
        assert!(m.info.is_empty());
    }

    #[test]
    fn hostile_values_do_no_harm() {
        for v in [json!(null), json!(3), json!([1, 2]), json!({ "look": 4, "contrast": "much", "curve": "x", "lightsColor": "#zzz" })] {
            assert!(Grade3d::of(&v).is_plain(), "{v}");
        }
        let many: Vec<Value> = (0..5000).map(|i| json!([f64::from(i % 97) / 50.0, -1e300])).collect();
        let g = Grade3d::of(&json!({ "exposure": 1e300, "glow": -5, "look": "x".repeat(5000), "curve": many, "lightsColor": [9, -4, 0.5] }));
        assert_eq!((g.exposure, g.glow, g.lights_color), (5.0, 0.0, [1.0, 0.0, 0.5]));
        assert!(g.look.len() == MAX_LOOK && g.curve.len() <= MAX_CURVE_POINTS && g.curve.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        let mut g = g;
        assert!(g.set("exposure", f64::NAN) && g.exposure == 0.0);
    }
}
