//! A material from words, by fixed rules: what it is made of, then what happened to it. The same words
//! always give the same material; nothing is asked of any service.

use bidcad_doc::{Blend3d, Layer3d, LayerKind3d as Kind, LayerMask3d, MAX_LAYERS, MaskBy3d, Material3d};
use bidcad_scene::looks::rust;

use super::{catalogue, materials::srgb};

pub struct Described {
    pub material: Material3d,
    pub understood: Vec<String>,
    pub unknown: Vec<String>,
}

/// Words for what a thing is made of, with the material of the library. Longer ones come first.
const BASES: &[(&str, &str)] = &[
    ("wood floor", "floor.oak"),
    ("wooden floor", "floor.oak"),
    ("parquet", "floor.oak"),
    ("frosted glass", "glass.misted"),
    ("car paint", "paint.car.flakes"),
    ("garden soil", "soil"),
    ("stainless steel", "steel"),
    ("roof tiles", "roof.clay"),
    ("dry earth", "earth.dry"),
    ("brick", "brick"),
    ("bricks", "brick"),
    ("asphalt", "asphalt"),
    ("tarmac", "asphalt"),
    ("road", "asphalt"),
    ("street", "asphalt"),
    ("paving", "paving"),
    ("pavement", "paving"),
    ("concrete", "concrete"),
    ("cement", "concrete"),
    ("plaster", "plaster"),
    ("render", "render.white"),
    ("stucco", "render.white"),
    ("stone", "tile.stone"),
    ("marble", "marble.white"),
    ("granite", "granite"),
    ("quartz", "quartz"),
    ("tile", "tile.white"),
    ("tiles", "tile.white"),
    ("oak", "wood.oak"),
    ("walnut", "wood.walnut"),
    ("teak", "wood.teak"),
    ("cedar", "wood.cedar"),
    ("decking", "decking"),
    ("wood", "wood.oak"),
    ("wooden", "wood.oak"),
    ("timber", "wood.oak"),
    ("floor", "floor.oak"),
    ("steel", "steel"),
    ("iron", "metal.black"),
    ("metal", "steel"),
    ("chrome", "chrome"),
    ("aluminium", "aluminium"),
    ("aluminum", "aluminium"),
    ("brass", "brass"),
    ("copper", "copper"),
    ("gold", "brass"),
    ("glass", "glass"),
    ("window", "glass"),
    ("mirror", "mirror"),
    ("ceramic", "ceramic"),
    ("porcelain", "ceramic"),
    ("plastic", "plastic.white"),
    ("rubber", "rubber"),
    ("leather", "leather.brown"),
    ("velvet", "fabric.velvet"),
    ("linen", "fabric.linen"),
    ("fabric", "fabric.linen"),
    ("cloth", "fabric.linen"),
    ("curtain", "curtain.sheer"),
    ("grass", "grass"),
    ("lawn", "grass"),
    ("gravel", "gravel"),
    ("soil", "soil"),
    ("earth", "soil"),
    ("mud", "soil"),
    ("water", "pool.water"),
    ("pool", "pool.water"),
    ("snow", "snow"),
    ("pearl", "pearl"),
    ("screen", "screen.scrolling"),
    ("display", "screen.scrolling"),
    ("neon", "neon.pink"),
    ("sign", "lamp.red"),
    ("paint", "paint.white"),
    ("wall", "render.white"),
    ("leaf", "leaf"),
    ("bark", "bark"),
];

/// Words that say more or less of the next one.
const DEGREES: &[(&str, f32)] = &[
    ("a little", 0.5),
    ("a bit", 0.5),
    ("slightly", 0.5),
    ("lightly", 0.5),
    ("some", 0.7),
    ("quite", 1.15),
    ("very", 1.5),
    ("heavily", 1.6),
    ("completely", 2.5),
    ("fully", 2.5),
];

/// Words that say nothing here.
const FILLERS: &[&str] = &[
    "a", "an", "the", "with", "and", "of", "in", "on", "its", "from", "by", "made", "that", "is", "to", "lots", "marks", "covered", "colour",
    "color", "coloured", "colored",
];

const CONDITIONS: &[&str] = &[
    "rain streaks",
    "old",
    "aged",
    "ancient",
    "weathered",
    "worn",
    "used",
    "wet",
    "damp",
    "moist",
    "puddles",
    "puddle",
    "rainy",
    "rain",
    "raining",
    "drops",
    "droplets",
    "moss",
    "mossy",
    "overgrown",
    "snowy",
    "snow",
    "dusty",
    "dust",
    "dirty",
    "stained",
    "stains",
    "rusty",
    "rust",
    "rusted",
    "scratched",
    "scratches",
    "fingerprints",
    "touched",
    "greasy",
    "polished",
    "shiny",
    "glossy",
    "matte",
    "matt",
    "rough",
    "smooth",
    "brushed",
    "varnished",
    "lacquered",
    "cracked",
    "frosted",
    "misted",
    "flakes",
    "metallic",
    "sparkling",
    "glowing",
    "pulsing",
    "scrolling",
    "moving",
    "rippling",
    "faded",
    "streaks",
    "streaked",
    "shimmering",
    "iridescent",
    "sheer",
    "translucent",
    "soft",
];

fn layer(kind: Kind, amount: f32) -> Layer3d {
    Layer3d { amount: Some(amount), ..Layer3d::new(kind) }
}

/// Lay it, or make what is already there stronger.
fn lay(all: &mut Vec<Layer3d>, l: Layer3d) {
    let same = |a: &&mut Layer3d| a.kind == l.kind && a.blend == l.blend;
    match all.iter_mut().find(same) {
        Some(old) => {
            let most = |a: Option<f32>, b: Option<f32>| if b > a { b } else { a };
            old.amount = most(old.amount, l.amount);
            old.speed = most(old.speed, l.speed);
        }
        None => all.push(l),
    }
}

fn apply(m: &mut Material3d, word: &str, much: f32) {
    let k = |x: f32| (x * much).clamp(0.0, 1.0);
    let all = &mut m.layers;
    match word {
        "old" | "aged" | "ancient" | "weathered" => {
            lay(all, Layer3d { scale: Some(0.8), ..layer(Kind::Stains, k(0.35)) });
            if m.metallic < 0.5 {
                lay(all, layer(Kind::RainStreaks, k(0.5)));
            }
            lay(all, layer(Kind::Wear, k(0.45)));
        }
        "worn" | "used" => {
            lay(all, layer(Kind::Wear, k(0.6)));
            lay(all, layer(Kind::Scratches, k(0.5)));
        }
        "faded" => lay(all, Layer3d { color: Some([0.85, 0.84, 0.82]), blend: Some(Blend3d::Mix), ..layer(Kind::Clouds, k(0.4)) }),
        "wet" => lay(all, layer(Kind::Wet, k(0.6))),
        "damp" | "moist" => lay(all, layer(Kind::Wet, k(0.3))),
        "puddle" | "puddles" => lay(all, layer(Kind::Wet, k(0.8))),
        "rain" | "raining" | "rainy" if m.transmission > 0.5 => lay(all, Layer3d { speed: Some(0.05), ..layer(Kind::Drops, k(0.7)) }),
        "rain" | "raining" | "rainy" => lay(all, Layer3d { speed: Some(0.8), ..layer(Kind::Wet, k(0.75)) }),
        "drops" | "droplets" => lay(all, layer(Kind::Drops, k(0.6))),
        "moss" | "mossy" => lay(all, layer(Kind::Moss, k(0.42))),
        "overgrown" => lay(all, layer(Kind::Moss, k(0.7))),
        "snow" | "snowy" => lay(all, layer(Kind::Snow, k(0.85))),
        "dust" | "dusty" => lay(all, layer(Kind::Dust, k(0.55))),
        "dirty" => {
            lay(all, layer(Kind::Stains, k(0.4)));
            lay(all, Layer3d { mask: LayerMask3d { by: MaskBy3d::Ground, from: Some(0.8), to: Some(0.0) }, ..layer(Kind::Noise, k(0.8)) });
        }
        "stained" | "stains" => lay(all, layer(Kind::Stains, k(0.4))),
        "rust" | "rusty" | "rusted" => lay(all, rust(k(0.5), 0.3)),
        "scratched" | "scratches" => lay(all, layer(Kind::Scratches, k(0.6))),
        "fingerprints" | "touched" | "greasy" => lay(all, layer(Kind::Fingerprints, k(0.55))),
        "streaks" | "streaked" | "rain streaks" => lay(all, layer(Kind::RainStreaks, k(0.6))),
        "polished" | "shiny" | "glossy" => {
            m.roughness = (m.roughness * (1.0 - 0.75 * k(1.0))).max(0.03);
            m.clearcoat = m.clearcoat.max(if m.metallic > 0.5 { 0.0 } else { 0.5 });
        }
        "varnished" | "lacquered" => (m.clearcoat, m.coat_roughness) = (1.0, 0.05),
        "matte" | "matt" | "rough" => (m.roughness, m.clearcoat) = (m.roughness.max(k(0.9)), 0.0),
        "smooth" => (m.bump, m.roughness) = (m.bump * 0.3, m.roughness * 0.7),
        "brushed" => {
            m.anisotropy = 0.8;
            lay(all, layer(Kind::Brushed, k(0.7)));
        }
        "cracked" => lay(all, Layer3d { scale: Some(0.16), ..layer(Kind::Cells, k(0.85)) }),
        "frosted" | "misted" => m.roughness = m.roughness.max(0.35),
        "flakes" | "sparkling" => {
            m.clearcoat = m.clearcoat.max(0.9);
            lay(all, layer(Kind::Flakes, k(0.6)));
        }
        "metallic" => m.metallic = m.metallic.max(k(0.9)),
        "glowing" => {
            if m.emission_strength <= 0.0 {
                (m.emission, m.emission_strength) = (m.color, 4.0 * much);
            }
        }
        "pulsing" => {
            if m.emission_strength <= 0.0 {
                (m.emission, m.emission_strength) = (m.color, 4.0);
            }
            lay(all, layer(Kind::Glow, k(0.7)));
        }
        "scrolling" => lay(all, layer(Kind::Screen, 1.0)),
        "moving" | "rippling" => lay(all, layer(Kind::Ripples, k(0.8))),
        "iridescent" | "shimmering" => m.iridescence = k(0.7),
        "sheer" | "translucent" => m.thin = k(0.6),
        "soft" => m.sheen = m.sheen.max(k(0.5)),
        _ => {}
    }
}

/// The colour of the material itself: paint, cloth and light take it; bricks and wood are tinted.
fn tint(m: &mut Material3d, c: [f32; 3]) {
    let of = |c: [f32; 3]| (c[0] + c[1] + c[2]) / 3.0;
    let k = (of(m.color2) / of(m.color).max(0.05)).clamp(0.3, 2.0);
    m.color2 = c.map(|c| (c * k).clamp(0.0, 1.0));
    m.color = c;
    if m.emission_strength > 0.0 {
        m.emission = c;
    }
}

/// The words of `all` that the text goes on with, longest first.
fn starts<'a>(words: &[String], all: impl Iterator<Item = &'a str>) -> Option<(&'a str, usize)> {
    let fits = |t: &str| {
        let n = t.split(' ').count();
        words.get(..n).is_some_and(|w| w.iter().zip(t.split(' ')).all(|(a, b)| a == b)).then_some(n)
    };
    all.filter_map(|t| fits(t).map(|n| (t, n))).max_by_key(|(_, n)| *n)
}

pub fn describe(text: &str) -> Described {
    let words: Vec<String> = text
        .chars()
        .take(400)
        .collect::<String>()
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let mut out = Described { material: Material3d::default(), understood: Vec::new(), unknown: Vec::new() };
    let (mut base, mut colors, mut said): (Option<&str>, Vec<[f32; 3]>, Vec<(&str, f32)>) = (None, Vec::new(), Vec::new());
    let (mut i, mut much) = (0, 1.0f32);
    while let Some(rest) = words.get(i..).filter(|r| !r.is_empty()) {
        if let Some((w, n)) = starts(rest, DEGREES.iter().map(|d| d.0)) {
            much *= DEGREES.iter().find(|d| d.0 == w).map_or(1.0, |d| d.1);
            i += n;
            continue;
        }
        // The first thing named is what it is made of, unless the word can only be a state: "snow on
        // stone" and "stone with snow" are both stone.
        let made = starts(rest, BASES.iter().map(|b| b.0));
        let state = starts(rest, CONDITIONS.iter().copied());
        let later = |w: &str| {
            words
                .get(i + 1..)
                .is_some_and(|r| (0..r.len()).any(|k| r.get(k..).and_then(|r| starts(r, BASES.iter().map(|b| b.0))).is_some_and(|(b, _)| b != w)))
        };
        let n = match (made, state) {
            (Some((w, n)), s) if base.is_none() && !(s.is_some() && later(w)) => {
                base = BASES.iter().find(|b| b.0 == w).map(|b| b.1);
                out.understood.push(w.to_string());
                n
            }
            (_, Some((w, n))) => {
                said.push((w, much));
                out.understood.push(w.to_string());
                n
            }
            _ => {
                let w = &rest[0];
                // The words for colours of the drawing are signals (pure red): these are paints.
                let named = || if w.chars().all(char::is_alphabetic) { srgb("material.describe", "color", &serde_json::json!(w)).ok() } else { None };
                let color = shades(w).or_else(named);
                if let Some(c) = color {
                    colors.push(c);
                    out.understood.push(w.clone());
                } else if made.is_none() && !FILLERS.contains(&w.as_str()) {
                    out.unknown.push(w.clone());
                }
                made.map_or(1, |m| m.1)
            }
        };
        much = 1.0;
        i += n;
    }
    if let Some(b) = base {
        out.material = catalogue::library_materials().iter().find(|m| m.name == b).cloned().unwrap_or_default();
    }
    if let Some(c) = colors.first() {
        tint(&mut out.material, *c);
    }
    // A sign is seen in its colour however bright it is, and does not pulse unless it is said.
    if out.understood.iter().any(|w| w == "sign") {
        out.material.emission_strength = 5.0;
        out.material.layers.push(layer(Kind::Glow, 0.0));
    }
    said.iter().for_each(|(w, much)| apply(&mut out.material, w, *much));
    // Water lies over dirt, and snow over both.
    let order = |l: &Layer3d| match l.kind {
        Kind::Wear | Kind::Scratches | Kind::Brushed | Kind::Weave | Kind::Cells | Kind::Flakes => 0,
        Kind::Moss | Kind::Dust => 2,
        Kind::Wet | Kind::Drops | Kind::Ripples | Kind::Fingerprints => 3,
        Kind::Snow => 4,
        _ => 1,
    };
    out.material.layers.sort_by_key(order);
    out.material.layers.truncate(MAX_LAYERS);
    out
}

/// Colours that people say and drawings do not number.
fn shades(word: &str) -> Option<[f32; 3]> {
    Some(match word {
        "dark" => [0.14, 0.14, 0.15],
        "pale" | "light" => [0.85, 0.83, 0.79],
        "brown" => [0.36, 0.23, 0.14],
        "beige" => [0.8, 0.72, 0.59],
        "cream" => [0.92, 0.87, 0.75],
        "orange" => [0.9, 0.42, 0.1],
        "pink" => [0.93, 0.45, 0.6],
        "purple" | "violet" => [0.42, 0.2, 0.55],
        "turquoise" => [0.16, 0.62, 0.6],
        "gray" | "grey" => [0.5, 0.5, 0.5],
        "white" => [0.9, 0.9, 0.88],
        "black" => [0.05, 0.05, 0.055],
        "red" => [0.6, 0.08, 0.06],
        "green" => [0.16, 0.38, 0.17],
        "blue" => [0.12, 0.25, 0.52],
        "yellow" => [0.9, 0.7, 0.12],
        _ => return None,
    })
}
