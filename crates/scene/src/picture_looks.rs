//! Ready-made looks for finished pictures, and a grade with its look put together. Every look is
//! an ordinary [`Grade3d`]: it can be taken as a start and changed.

use bidcad_doc::{ADJUSTMENTS, Drawing, EntityKind, Grade3d, Handle};

/// A ready-made look.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// The name it is asked for with.
    pub name: &'static str,
    pub about: &'static str,
    json: &'static str,
}

impl Look {
    pub fn grade(&self) -> Grade3d {
        Grade3d::read(self.json)
    }
}

const fn look(name: &'static str, about: &'static str, json: &'static str) -> Look {
    Look { name, about, json }
}

/// All of them, the calm ones first.
#[rustfmt::skip]
pub static LOOKS: [Look; 16] = [
    look("natural", "A little more depth and colour; right for nearly everything",
        r#"{"contrast":10,"highlights":-12,"shadows":8,"vibrance":10,"sharpness":12}"#),
    look("clean architecture", "Pure whites, calm colours, crisp lines",
        r#"{"contrast":8,"highlights":-22,"shadows":20,"whites":14,"temperature":-6,"saturation":-14,"vibrance":6,"sharpness":28}"#),
    look("real estate bright", "Open, light and friendly rooms",
        r#"{"exposure":0.78,"contrast":5,"highlights":-50,"shadows":26,"whites":12,"temperature":-13,"tint":2,"vibrance":10,"sharpness":16}"#),
    look("magazine", "Muted colours, warm light, soft dark tones",
        r##"{"contrast":14,"highlights":-14,"shadows":6,"saturation":-16,"vibrance":4,"curve":[[0,0.02],[0.5,0.5],[1,1]],"shadowsColor":"#2f5a6a","shadowsAmount":16,"lightsColor":"#ffc890","lightsAmount":14,"vignette":8,"sharpness":16}"##),
    look("nordic calm", "Pale, even and quiet",
        r#"{"contrast":-5,"highlights":-22,"shadows":24,"whites":12,"temperature":-5,"saturation":-30,"sharpness":12}"#),
    look("warm evening", "Lamplight and the last sun",
        r##"{"contrast":10,"highlights":-20,"shadows":12,"temperature":16,"tint":3,"vibrance":4,"shadowsColor":"#5a4a80","shadowsAmount":12,"lightsColor":"#ffb066","lightsAmount":10,"glow":18,"vignette":12}"##),
    look("golden hour", "Low sun over everything",
        r##"{"exposure":0.05,"contrast":6,"highlights":-20,"shadows":10,"temperature":20,"vibrance":8,"lightsColor":"#ffc070","lightsAmount":14,"glow":14,"softness":8}"##),
    look("blue hour", "Deep blue dusk with warm windows",
        r##"{"exposure":-0.4,"contrast":8,"highlights":-16,"temperature":-46,"tint":2,"vibrance":6,"shadowsColor":"#1f4f9a","shadowsAmount":28,"lightsColor":"#a0c0ff","lightsAmount":12,"glow":14,"vignette":14}"##),
    look("neon night", "Signs and lamps that shine in deep darks",
        r##"{"exposure":-0.05,"contrast":26,"highlights":-20,"blacks":-10,"temperature":2,"tint":18,"vibrance":26,"shadowsColor":"#6a1f9a","shadowsAmount":38,"lightsColor":"#ff8ac0","lightsAmount":12,"glow":40,"vignette":18}"##),
    look("winter", "Cold clear air",
        r##"{"exposure":0.12,"contrast":6,"highlights":-14,"shadows":12,"whites":8,"temperature":-22,"saturation":-20,"shadowsColor":"#3f6a90","shadowsAmount":14,"lightsColor":"#b8d8ff","lightsAmount":12,"sharpness":14}"##),
    look("soft film", "Gentle contrast and faded darks",
        r##"{"contrast":-6,"highlights":-10,"temperature":6,"saturation":-12,"curve":[[0,0.045],[0.25,0.255],[0.75,0.765],[1,0.98]],"shadowsColor":"#3a6a60","shadowsAmount":18,"lightsColor":"#ffd8a0","lightsAmount":14,"glow":12,"softness":14}"##),
    look("cinema", "Teal darks against warm light",
        r##"{"contrast":16,"highlights":-18,"blacks":-5,"saturation":-10,"vibrance":6,"shadowsColor":"#1f6a7a","shadowsAmount":28,"lightsColor":"#ffb37a","lightsAmount":14,"glow":8,"vignette":14}"##),
    look("vivid", "Strong clear colours",
        r#"{"contrast":14,"highlights":-14,"shadows":8,"saturation":8,"vibrance":36,"sharpness":14}"#),
    look("high contrast", "Deep darks and bright lights",
        r#"{"contrast":36,"highlights":-14,"whites":6,"blacks":-12,"vibrance":6,"sharpness":20}"#),
    look("black and white", "Without colour, full of depth",
        r#"{"contrast":20,"highlights":-14,"shadows":6,"saturation":-100,"sharpness":16}"#),
    look("warm black and white", "Without colour, on warm paper",
        r##"{"contrast":4,"highlights":-12,"shadows":8,"saturation":-100,"curve":[[0,0.03],[0.5,0.51],[1,0.985]],"shadowsColor":"#6a5040","shadowsAmount":22,"lightsColor":"#ffe0b0","lightsAmount":14,"vignette":10}"##),
];

/// The look of this name, whatever its case and however its words are joined.
pub fn find(name: &str) -> Option<&'static Look> {
    let plain = |t: &str| t.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect::<String>();
    let n = plain(name);
    LOOKS.iter().find(|l| plain(l.name) == n)
}

/// The grade of a picture: that of the camera or animation it is taken with, when it has one, else that of
/// the drawing.
pub fn grade_for(d: &Drawing, with: Option<Handle>) -> Grade3d {
    let own = with.and_then(|h| d.entity(h)).and_then(|e| if let EntityKind::Model3d(m) = &e.kind { m.grade() } else { None });
    own.unwrap_or_else(|| d.scene3d.grade.clone())
}

/// A grade with its look worked in.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    /// All numbers, with the look in them. (Its curve and colours are only its own: use those below.)
    pub sum: Grade3d,
    /// Curves one after the other.
    pub curves: Vec<Vec<[f64; 2]>>,
    /// Colours of the dark and of the bright parts, sRGB, each with its strength from 0 to 1.
    pub shadows: Vec<([f32; 3], f32)>,
    pub lights: Vec<([f32; 3], f32)>,
}

impl Whole {
    /// The picture stays as it is.
    pub fn is_plain(&self) -> bool {
        let none = |v: &[([f32; 3], f32)]| v.iter().all(|c| c.1 <= 0.0);
        // The strength of a look that is not there, and the colour of what takes none, say nothing.
        ADJUSTMENTS.iter().all(|a| a.key == "lookAmount" || self.sum.get(a.key) == Some(a.plain))
            && self.curves.is_empty()
            && none(&self.shadows)
            && none(&self.lights)
    }
}

/// Puts the look of a grade and its own adjustments together. A look that is not known is none.
pub fn whole(g: &Grade3d) -> Whole {
    let share = (g.look_amount / 100.0).clamp(0.0, 1.0);
    let base = find(&g.look).filter(|_| share > 0.0).map(Look::grade).unwrap_or_default();
    let mut sum = g.clone();
    for a in ADJUSTMENTS.iter().filter(|a| a.key != "lookAmount") {
        let (l, own) = (base.get(a.key).unwrap_or(0.0) * share, g.get(a.key).unwrap_or(0.0));
        // Strength of colour multiplies: a black and white look stays without colour.
        let v = if a.key == "saturation" { ((1.0 + l / 100.0) * (1.0 + own / 100.0) - 1.0) * 100.0 } else { l + own };
        sum.set(a.key, v);
    }
    let mut curves = Vec::new();
    if !base.curve.is_empty() {
        curves.push(base.curve.iter().map(|[x, y]| [*x, x + (y - x) * share]).collect());
    }
    if !g.curve.is_empty() {
        curves.push(g.curve.clone());
    }
    let part = |v: f64| (v / 100.0) as f32;
    let colors =
        |a: ([f32; 3], f64), b: ([f32; 3], f64)| [(a.0, part(a.1 * share)), (b.0, part(b.1))].into_iter().filter(|c| c.1 > 0.0).collect::<Vec<_>>();
    Whole {
        curves,
        shadows: colors((base.shadows_color, base.shadows_amount), (g.shadows_color, g.shadows_amount)),
        lights: colors((base.lights_color, base.lights_amount), (g.lights_color, g.lights_amount)),
        sum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_known_by_name_and_say_only_what_exists() {
        for l in &LOOKS {
            let g = l.grade();
            assert!(!g.is_plain() && g.other.is_empty() && g.look.is_empty() && !l.about.is_empty(), "{}", l.name);
            assert_eq!(g.grain, 0.0, "{}: grain is only for who asks for it", l.name);
            // None was cut off by its range.
            for (key, v) in serde_json::from_str::<serde_json::Value>(l.json).unwrap().as_object().unwrap().iter().filter(|v| v.1.is_number()) {
                assert_eq!(g.get(key), v.as_f64(), "{}: {key}", l.name);
            }
        }
        assert_eq!(find("Warm-Evening").map(|l| l.name), Some("warm evening"));
        assert!(find("").is_none() && find("sepia dream").is_none());
    }

    #[test]
    fn a_look_and_what_is_added_to_it() {
        let g = Grade3d { look: "black and white".into(), look_amount: 50.0, contrast: 5.0, saturation: 50.0, ..Grade3d::default() };
        let w = whole(&g);
        assert_eq!((w.sum.contrast, w.sum.saturation), (15.0, -25.0));
        let full = whole(&Grade3d { look_amount: 100.0, ..g.clone() });
        assert_eq!(full.sum.saturation, -100.0);
        assert_eq!(whole(&Grade3d { look: "soft film".into(), look_amount: 0.0, ..Grade3d::default() }).curves.len(), 0);
        assert!(whole(&Grade3d { look: "gone".into(), look_amount: 30.0, ..Grade3d::default() }).is_plain());
        assert!(whole(&Grade3d::default()).is_plain() && !w.is_plain());
        assert!(whole(&Grade3d { lights_color: [0.0; 3], ..Grade3d::default() }).is_plain());
    }
}
