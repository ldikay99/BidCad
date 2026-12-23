//! Living materials ready to use: one of the library with layers on it ([`crate::layer`]).

use bidcad_doc::{Blend3d, Layer3d, LayerKind3d as Kind, LayerMask3d, LayerSpace3d, MaskBy3d, Material3d, Pattern3d};

fn layer(kind: Kind, amount: f32) -> Layer3d {
    Layer3d { amount: Some(amount), ..Layer3d::new(kind) }
}

/// Rust: brown stains that cover the metal instead of tinting it.
pub fn rust(amount: f32, scale: f32) -> Layer3d {
    Layer3d {
        scale: Some(scale),
        color: Some([0.33, 0.165, 0.085]),
        blend: Some(Blend3d::Mix),
        roughness: Some(0.95),
        metallic: Some(0.0),
        height: Some(0.001),
        ..layer(Kind::Stains, amount)
    }
}

/// The grain of an asphalt surface: small stones in the tar.
fn grit() -> Layer3d {
    Layer3d { scale: Some(0.02), color: Some([0.3, 0.3, 0.29]), blend: Some(Blend3d::Mix), height: Some(0.005), ..layer(Kind::Noise, 0.7) }
}

fn on_the_ground(l: Layer3d) -> Layer3d {
    Layer3d { mask: LayerMask3d { by: MaskBy3d::Ground, from: Some(1.4), to: Some(0.1) }, ..l }
}

/// Every look, under names that the plain library does not have.
pub fn looks() -> Vec<Material3d> {
    let like = |name: &str, base: &str, change: &dyn Fn(&mut Material3d), layers: Vec<Layer3d>| {
        let mut m = crate::library::plain(base).unwrap_or_default();
        change(&mut m);
        (m.name, m.layers) = (name.to_string(), layers);
        m
    };
    // Glass that mirrors the street, and a room behind it with its light. Higher numbers would burn white
    // in the dark, and it is the colour of the lamp that is meant.
    let lit = |name: &str, emission: [f32; 3], strength: f32, goods: Option<f32>| {
        let change = |m: &mut Material3d| (m.emission, m.emission_strength) = (emission, strength);
        like(name, "glass.facade", &change, vec![Layer3d { height: goods, ..Layer3d::new(Kind::Room) }])
    };
    // The same without light. Glass with a coat against the sun has a tint and mirrors more.
    let dark = |name: &str, tint: [f32; 3], ior: f32| {
        like(name, "glass.facade", &|m| m.ior = ior, vec![Layer3d { color: Some(tint), ..Layer3d::new(Kind::Room) }])
    };
    let as_it_is: &dyn Fn(&mut Material3d) = &|_| {};
    vec![
        like(
            "asphalt.wet",
            "asphalt",
            &|m| m.pattern = Pattern3d::None,
            vec![grit(), Layer3d { scale: Some(2.5), ..layer(Kind::Clouds, 0.35) }, Layer3d { scale: Some(1.8), ..layer(Kind::Wet, 0.3) }],
        ),
        like(
            "asphalt.puddles",
            "asphalt",
            &|m| m.pattern = Pattern3d::None,
            vec![
                grit(),
                Layer3d { scale: Some(2.5), ..layer(Kind::Clouds, 0.35) },
                Layer3d { scale: Some(2.2), speed: Some(0.8), ..layer(Kind::Wet, 0.75) },
            ],
        ),
        like(
            "paving.wet",
            "paving",
            as_it_is,
            vec![Layer3d { scale: Some(1.2), ..layer(Kind::Clouds, 0.35) }, Layer3d { scale: Some(1.6), ..layer(Kind::Wet, 0.6) }],
        ),
        like(
            "floor.oak.worn",
            "floor.oak",
            as_it_is,
            vec![
                Layer3d { color: Some([0.62, 0.55, 0.45]), roughness: Some(0.68), scale: Some(0.9), ..layer(Kind::Clouds, 0.55) },
                Layer3d { scale: Some(0.35), ..layer(Kind::Scratches, 0.55) },
                Layer3d { scale: Some(0.3), color: Some([0.6, 0.5, 0.4]), ..layer(Kind::Stains, 0.08) },
            ],
        ),
        like("marble.touched", "marble.white", &|m| m.roughness = 0.06, vec![layer(Kind::Fingerprints, 0.55), layer(Kind::Dust, 0.06)]),
        like("steel.brushed", "chrome", &|m| (m.color, m.roughness, m.anisotropy) = ([0.72, 0.73, 0.74], 0.3, 0.8), vec![layer(Kind::Brushed, 0.7)]),
        like(
            "paint.car.flakes",
            "paint.car",
            &|m| (m.color, m.metallic, m.roughness, m.coat_roughness) = ([0.05, 0.13, 0.36], 0.35, 0.3, 0.03),
            vec![Layer3d { color: Some([0.45, 0.62, 0.95]), ..layer(Kind::Flakes, 0.65) }],
        ),
        like(
            "fabric.linen",
            "fabric.cream",
            &|m| (m.pattern, m.color, m.sheen) = (Pattern3d::None, [0.82, 0.77, 0.67], 0.25),
            vec![Layer3d { scale: Some(0.12), ..layer(Kind::Noise, 0.12) }, layer(Kind::Weave, 0.75)],
        ),
        like(
            "fabric.velvet",
            "fabric.rust",
            &|m| (m.pattern, m.color, m.roughness, m.sheen) = (Pattern3d::None, [0.36, 0.05, 0.09], 0.9, 1.0),
            vec![Layer3d { scale: Some(0.25), color: Some([0.6, 0.55, 0.55]), ..layer(Kind::Clouds, 0.5) }],
        ),
        like(
            "curtain.sheer",
            "fabric.white",
            &|m| (m.pattern, m.thin, m.sheen) = (Pattern3d::None, 0.6, 0.15),
            vec![Layer3d { scale: Some(0.001), ..layer(Kind::Weave, 0.5) }],
        ),
        like("glass.misted", "glass.frosted", as_it_is, vec![Layer3d { scale: Some(0.3), ..layer(Kind::Noise, 0.15) }]),
        like("glass.rain", "glass", as_it_is, vec![Layer3d { speed: Some(0.05), ..layer(Kind::Drops, 0.65) }]),
        like(
            "neon.pink",
            "lamp.red",
            &|m| (m.color, m.emission, m.emission_strength) = ([0.9, 0.3, 0.5], [1.0, 0.12, 0.42], 5.0),
            vec![Layer3d { amount: Some(0.25), speed: Some(0.4), ..Layer3d::new(Kind::Glow) }],
        ),
        like(
            "neon.blue",
            "lamp.red",
            &|m| (m.color, m.emission, m.emission_strength) = ([0.3, 0.6, 0.9], [0.1, 0.5, 1.0], 5.0),
            vec![Layer3d { amount: Some(0.25), speed: Some(0.3), ..Layer3d::new(Kind::Glow) }],
        ),
        like("screen.scrolling", "screen", &|m| (m.emission, m.emission_strength) = ([0.75, 0.88, 1.0], 1.2), vec![layer(Kind::Screen, 1.0)]),
        lit("window.lit", [1.0, 0.88, 0.72], 0.04, None),
        lit("window.lit.cool", [0.98, 0.98, 1.0], 0.06, None),
        lit("window.lit.dim", [1.0, 0.84, 0.63], 0.02, None),
        lit("shop.lit", [1.0, 0.93, 0.83], 0.08, Some(1.0)),
        dark("window.dark", [1.0, 1.0, 1.0], 1.6),
        dark("window.dark.grey", [0.6, 0.62, 0.64], 2.1),
        dark("window.dark.bronze", [0.72, 0.58, 0.45], 2.2),
        dark("window.dark.blue", [0.5, 0.64, 0.8], 2.3),
        dark("window.dark.green", [0.55, 0.75, 0.66], 2.1),
        dark("window.mirror", [0.5, 0.54, 0.58], 3.2),
        like(
            "steel.rusty",
            "aluminium",
            &|m| (m.color, m.roughness) = ([0.5, 0.51, 0.52], 0.42),
            vec![
                Layer3d { scale: Some(0.7), ..layer(Kind::Clouds, 0.4) },
                rust(0.55, 0.22),
                Layer3d { scale: Some(0.05), color: Some([0.24, 0.115, 0.065]), seed: 5, ..rust(0.3, 0.05) },
                Layer3d { color: Some([0.5, 0.26, 0.13]), ..layer(Kind::RainStreaks, 0.45) },
            ],
        ),
        like(
            "brick.mossy",
            "brick",
            as_it_is,
            vec![
                Layer3d { scale: Some(0.8), ..layer(Kind::Stains, 0.3) },
                layer(Kind::RainStreaks, 0.4),
                layer(Kind::Moss, 0.42),
                on_the_ground(Layer3d { scale: Some(0.12), seed: 3, ..layer(Kind::Moss, 0.45) }),
            ],
        ),
        like(
            "brick.old.wet",
            "brick",
            as_it_is,
            vec![
                Layer3d { scale: Some(0.8), ..layer(Kind::Stains, 0.4) },
                layer(Kind::RainStreaks, 0.6),
                layer(Kind::Moss, 0.2),
                layer(Kind::Wet, 0.7),
            ],
        ),
        like(
            "concrete.weathered",
            "concrete",
            as_it_is,
            vec![
                Layer3d { scale: Some(1.6), ..layer(Kind::Clouds, 0.45) },
                layer(Kind::RainStreaks, 0.5),
                Layer3d { scale: Some(0.4), color: Some([0.62, 0.59, 0.54]), ..layer(Kind::Stains, 0.12) },
                Layer3d { scale: Some(0.015), color: Some([0.7, 0.69, 0.66]), ..layer(Kind::Wear, 0.5) },
            ],
        ),
        like(
            "wood.painted.worn",
            "paint.blue",
            as_it_is,
            vec![
                Layer3d { scale: Some(0.02), color: Some([0.6, 0.48, 0.34]), roughness: Some(0.75), ..layer(Kind::Wear, 0.7) },
                Layer3d { scale: Some(0.3), ..layer(Kind::Clouds, 0.25) },
            ],
        ),
        like(
            "snow",
            "paint.white",
            &|m| (m.color, m.roughness) = ([0.93, 0.95, 0.98], 0.75),
            vec![
                Layer3d { scale: Some(0.5), color: Some([0.8, 0.86, 0.95]), height: Some(0.06), ..layer(Kind::Clouds, 0.4) },
                Layer3d { scale: Some(0.02), color: Some([0.88, 0.92, 0.97]), height: Some(0.002), ..layer(Kind::Noise, 0.4) },
            ],
        ),
        like("pool.water", "water", &|m| m.bump = 0.0, vec![Layer3d { scale: Some(0.7), height: Some(0.014), ..layer(Kind::Ripples, 0.9) }]),
        like(
            "earth.dry",
            "soil",
            &|m| (m.color, m.pattern) = ([0.5, 0.4, 0.29], Pattern3d::None),
            vec![
                Layer3d { scale: Some(0.8), ..layer(Kind::Clouds, 0.4) },
                Layer3d {
                    scale: Some(0.14),
                    color: Some([0.16, 0.11, 0.07]),
                    height: Some(0.006),
                    space: Some(LayerSpace3d::World),
                    ..layer(Kind::Cells, 0.9)
                },
                Layer3d { scale: Some(0.03), height: Some(0.001), ..layer(Kind::Noise, 0.4) },
            ],
        ),
        like(
            "pearl",
            "ceramic",
            &|m| (m.color, m.roughness, m.iridescence) = ([0.86, 0.84, 0.82], 0.25, 0.7),
            vec![Layer3d { scale: Some(0.15), color: Some([0.8, 0.82, 0.88]), ..layer(Kind::Clouds, 0.4) }],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::Layers;

    #[test]
    fn every_look_has_a_name_of_its_own_and_layers_that_do_something() {
        let mut seen = std::collections::BTreeSet::new();
        for m in looks() {
            assert!(crate::library::plain(&m.name).is_none() && seen.insert(m.name.clone()), "{} is taken", m.name);
            assert_eq!(Layers::new(&m).len(), m.layers.len(), "{}", m.name);
            assert!((1..=bidcad_doc::MAX_LAYERS).contains(&m.layers.len()), "{}", m.name);
            assert_eq!(crate::library::builtin(&m.name).as_ref(), Some(&m));
        }
        assert!(seen.len() >= 20);
    }
}
