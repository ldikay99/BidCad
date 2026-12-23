//! Changes in words: "warmer, a little more contrast", "bring back the window", "menos color".

use bidcad_doc::Grade3d;
use bidcad_scene::picture_looks::LOOKS;

use crate::Result;
use crate::cmd::bad;

/// Words that say all by themselves, and what they add. The first that is found counts.
#[rustfmt::skip]
const PLAIN: &[(&[&str], &[(&str, f64)])] = &[
    (&["warmer", "warm", "calido", "calida", "calidez"], &[("temperature", 16.0)]),
    (&["cooler", "cool", "colder", "cold", "frio", "fria"], &[("temperature", -16.0)]),
    (&["greener", "verdoso"], &[("tint", -14.0)]),
    (&["pinker", "magenta", "rosado"], &[("tint", 14.0)]),
    (&["dramatic", "dramatico", "dramatica"], &[("contrast", 20.0), ("highlights", -10.0), ("shadows", -8.0), ("vignette", 12.0)]),
    (&["airy", "airier", "luminoso", "luminosa"], &[("exposure", 0.25), ("shadows", 20.0), ("highlights", -15.0)]),
    (&["vivid", "punchy", "punchier", "vibrant", "vivo", "vivos", "viva"], &[("vibrance", 22.0), ("contrast", 5.0)]),
    (&["muted", "paler", "pale", "duller", "apagado", "apagados", "palido"], &[("saturation", -18.0)]),
    (&["dreamy", "sonador"], &[("glow", 20.0), ("softness", 15.0), ("contrast", -5.0)]),
    (&["flatter", "plano"], &[("contrast", -14.0)]),
];

/// Things that more or less can be had of; the number is one step more.
#[rustfmt::skip]
const THINGS: &[(&[&str], &str, f64)] = &[
    (&["contrast", "contraste"], "contrast", 14.0),
    (&["shadow", "shadows", "sombra", "sombras"], "shadows", 25.0),
    (&["highlight", "highlights", "window", "windows", "sky", "view", "luces", "ventana", "ventanas", "cielo", "vista"], "highlights", 30.0),
    (&["black", "blacks", "negro", "negros"], "blacks", 20.0),
    (&["white", "whites", "blanco", "blancos"], "whites", 20.0),
    (&["temperature", "warmth", "temperatura"], "temperature", 16.0),
    (&["tint", "tinte"], "tint", 14.0),
    (&["saturation", "saturated", "color", "colour", "colors", "colours", "colorful", "colourful", "saturacion", "colores"], "saturation", 16.0),
    (&["vibrance", "vibrancia"], "vibrance", 20.0),
    (&["sharpness", "sharper", "sharp", "crisper", "crisp", "clearer", "detail", "details", "nitidez", "nitido", "detalle"], "sharpness", 22.0),
    (&["glow", "bloom", "resplandor", "brillo"], "glow", 22.0),
    (&["vignette", "vignetting", "corners", "vineta", "esquinas"], "vignette", 22.0),
    (&["grain", "grano"], "grain", 15.0),
    (&["softness", "softer", "soft", "blur", "suave", "suavidad"], "softness", 22.0),
    (&["exposure", "light", "lighter", "bright", "brighter", "brightness", "exposicion", "luz", "claro", "clara", "brillante"], "exposure", 0.35),
    (&["darker", "dark", "oscuro", "oscura"], "exposure", -0.35),
];

const UP: &[&str] = &[
    "more", "higher", "brighter", "lighter", "open", "lift", "raise", "increase", "add", "up", "stronger", "mas", "sube", "subir", "aumenta",
    "aumentar", "abre", "abrir", "aclara", "agrega",
];
const DOWN: &[&str] = &[
    "less",
    "lower",
    "darker",
    "deeper",
    "reduce",
    "decrease",
    "recover",
    "back",
    "down",
    "weaker",
    "fewer",
    "menos",
    "baja",
    "bajar",
    "reducir",
    "recupera",
    "recuperar",
    "oscurece",
    "quita",
];
const NONE: &[&str] = &["no", "without", "remove", "off", "sin", "ningun"];
/// How much; "a little more" is half a step.
#[rustfmt::skip]
const MUCH: &[(&[&str], f64)] = &[
    (&["touch", "hint", "tiny"], 0.3),
    (&["little", "slightly", "bit", "poco", "ligeramente", "somewhat", "algo"], 0.5),
    (&["much", "lot", "very", "strongly", "far", "mucho", "mucha", "muy", "bastante"], 2.0),
];

const EXAMPLES: &str = "warmer, cooler, brighter, darker, more contrast, less colour, open the shadows, bring back the window, sharper, more glow, no grain, or the name of a look";

/// Letters without their accents, small.
fn plain(t: &str) -> String {
    let one = |c: char| match c {
        'á' | 'à' | 'ä' => 'a',
        'é' | 'è' => 'e',
        'í' | 'ì' => 'i',
        'ó' | 'ò' | 'ö' => 'o',
        'ú' | 'ù' | 'ü' => 'u',
        'ñ' => 'n',
        c => c,
    };
    t.chars().flat_map(char::to_lowercase).map(one).collect()
}

/// The grade after what `text` asks for, and what was done.
pub fn apply(cmd: &str, g: &Grade3d, text: &str) -> Result<(Grade3d, String)> {
    let mut g = g.clone();
    let mut done: Vec<String> = Vec::new();
    let text = plain(&text.chars().take(1000).collect::<String>());
    // "black and white" is one thing.
    let text = LOOKS.iter().rev().fold(text, |t, l| t.replace(l.name, &l.name.replace(' ', "_")));
    let text = text.replace("blanco y negro", "black_and_white");
    // (A dot may be in a number.)
    let text = [". ", " and ", " but ", " y ", " pero ", " with "].iter().fold(text, |t, w| t.replace(w, ", "));
    for phrase in text.split([',', ';', '\n']).map(|p| p.trim().trim_matches('.')).filter(|p| !p.is_empty()) {
        let words: Vec<&str> =
            phrase.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '+' || c == '.')).filter(|w| !w.is_empty()).collect();
        let any = |list: &[&str]| words.iter().any(|w| list.contains(w));
        let much = MUCH.iter().find(|(l, _)| any(l)).map_or(1.0, |m| m.1);
        let mut add = |g: &mut Grade3d, key: &'static str, by: f64| {
            let from = g.get(key).unwrap_or(0.0);
            g.set(key, from + by);
            let to = g.get(key).unwrap_or(0.0);
            done.push(format!("{key} {}{}", if to > 0.0 { "+" } else { "" }, super::guide::number_text(to)));
        };
        if any(&["reset", "original", "undo"]) {
            g = Grade3d::default();
            done.push("as taken".into());
            continue;
        }
        if let Some(l) = LOOKS
            .iter()
            .find(|l| words.contains(&l.name.replace(' ', "_").as_str()))
            .filter(|l| words.len() == 1 || any(&["look", "style", "estilo", "like", "como"]) || l.name.contains(' '))
        {
            g.look = l.name.into();
            g.look_amount = 100.0 * if much < 1.0 { 0.5 } else { 1.0 };
            done.push(format!("the look \"{}\"", l.name));
            continue;
        }
        let less = any(DOWN);
        if let Some((_, what)) = PLAIN.iter().find(|(l, _)| any(l)) {
            let way = if less || any(NONE) { -much } else { much };
            what.iter().for_each(|(k, v)| add(&mut g, k, v * way));
            continue;
        }
        let Some((names, key, step)) = THINGS.iter().find(|(l, ..)| any(l)) else {
            return Err(bad(cmd, format!("\"{phrase}\" is not understood. Say things like {EXAMPLES}.")));
        };
        // A number is meant as it is.
        if let Some(n) = words.iter().find_map(|w| w.parse::<f64>().ok().map(|n| (w, n))) {
            let from = g.get(key).unwrap_or(0.0);
            let relative = n.0.starts_with(['+', '-']) || any(UP) || less;
            let by = if less { -n.1.abs() } else { n.1 };
            add(&mut g, key, if relative { by } else { n.1 - from });
            continue;
        }
        if any(NONE) {
            let to = if *key == "saturation" { -100.0 } else { 0.0 };
            let from = g.get(key).unwrap_or(0.0);
            add(&mut g, key, to - from);
            continue;
        }
        let way = match *key {
            // "More shadow" is a deeper one, "brighter shadows" are open.
            "shadows" if any(&["more", "mas", "stronger"]) => -1.0,
            "shadows" if any(&["less", "menos", "fewer", "reduce", "weaker"]) => 1.0,
            // "Darker": the word is the thing itself.
            "exposure" if less && !names.contains(&"darker") => -1.0,
            _ if less && !names.contains(&"darker") => -1.0,
            _ => 1.0,
        };
        add(&mut g, key, step * way * much);
    }
    if done.is_empty() {
        return Err(bad(cmd, format!("Say what should change, like {EXAMPLES}.")));
    }
    Ok((g, format!("Now: {}.", done.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(t: &str) -> Grade3d {
        apply("render.grade", &Grade3d::default(), t).unwrap_or_else(|e| panic!("{t}: {e}")).0
    }

    #[test]
    fn people_and_programs_are_understood() {
        let g = said("Warmer, a little more contrast");
        assert_eq!((g.temperature, g.contrast), (16.0, 7.0));
        let g = said("much darker and less saturated");
        assert_eq!((g.exposure, g.saturation), (-0.7, -16.0));
        assert!(said("open the shadows").shadows > 0.0 && said("brighter shadows").shadows > 0.0 && said("deeper shadows").shadows < 0.0);
        assert!(said("more shadow").shadows < 0.0 && said("less shadows").shadows > 0.0);
        assert!(said("bring back the window").highlights < 0.0 && said("darker sky").highlights < 0.0);
        assert!(said("a bit brighter").exposure > 0.0 && said("no color").saturation == -100.0 && said("less warm").temperature < 0.0);
        assert_eq!(said("contrast 30").contrast, 30.0);
        assert_eq!(said("Exposure +0.5. Warmer."), Grade3d { exposure: 0.5, temperature: 16.0, ..Grade3d::default() });
        assert_eq!(said("warm black and white").look, "warm black and white");
        assert_eq!(apply("x", &said("contrast 30"), "contrast -10; more glow").unwrap().0.contrast, 20.0);
        assert_eq!(said("make it black and white with more grain").look, "black and white");
        assert_eq!(said("Vivid").look, "vivid");
        assert!(said("more vivid").look.is_empty());
        assert_eq!(said("natural look but cooler"), Grade3d { look: "natural".into(), temperature: -16.0, ..Grade3d::default() });
        let g = said("más cálido, un poco menos de contraste y sin grano");
        assert_eq!((g.temperature, g.contrast, g.grain), (16.0, -7.0, 0.0));
        assert_eq!(said("mucho más claro").exposure, 0.7);
        assert_eq!(said("en blanco y negro").look, "black and white");
    }

    #[test]
    fn what_is_not_understood_is_said() {
        for t in ["", " , ;", "frobnicate", "warmer, frobnicate", &"x".repeat(100_000), "\u{0}\u{ffff}"] {
            let e = apply("render.grade", &Grade3d::default(), t).unwrap_err().to_string();
            assert!(e.contains("warmer"), "{e}");
        }
        assert_eq!(said(&"warmer, ".repeat(50)).temperature, 100.0);
        assert_eq!(said("contrast 1e300").contrast, 100.0);
    }
}
