//! The layers of a living material: what lies on it, wears it down or moves over it.
//!
//! A layer is data, never a program: every renderer has one fixed evaluator (`bidcad_scene::layer`)
//! that reads this short list, so changing a number changes the picture in the same frame. What a
//! layer leaves out is taken from its kind ([`LayerKind3d::info`]), so `{"kind": "moss"}` is whole.

use serde::{Deserialize, Serialize};

/// Metres of texture that a layer `room` takes for one window. Whoever makes windows with rooms behind
/// them gives each bay of a storey a square of this size, whatever the size of the bay. Which square says
/// what is behind it: upwards the squares count from [`ROOM_CODED`] on, their two lowest bits are the use
/// (offices, flats, a hotel, shops), the next four the storey, so that all of it is alike, and two more tell
/// one room from another. To the right the three lowest bits are the bay within its room: 0 alone, 1 and 2
/// of two, 3 to 5 of three ([`ROOM_BAYS`]); the others also tell rooms apart.
pub const ROOM: f32 = 3.0;
pub const ROOM_CODED: i32 = 256;
pub const ROOM_BAYS: i32 = 8;
/// Most layers one material may have.
pub const MAX_LAYERS: usize = 6;

/// What a layer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerKind3d {
    #[default]
    Noise,
    Clouds,
    Cells,
    Scratches,
    Fingerprints,
    Dust,
    Wear,
    Stains,
    RainStreaks,
    Wet,
    Ripples,
    Moss,
    Snow,
    Weave,
    Brushed,
    Flakes,
    Gradient,
    Glow,
    Screen,
    Drops,
    Room,
    Picture,
}

/// How the colour of a layer meets the one below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Blend3d {
    #[default]
    Mix,
    Multiply,
    Screen,
    Add,
}

/// What a layer is fixed to: the object, which carries it along, or the place in the world, so that it
/// runs on from one object to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerSpace3d {
    #[default]
    Object,
    World,
}

/// What a mask looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaskBy3d {
    /// The whole surface.
    #[default]
    None,
    /// Metres above the foot of the object, or above zero for a layer fixed to the world.
    Height,
    /// 1 looks up, 0 is a wall, -1 looks down.
    Slope,
    /// Metres to the nearest outer edge.
    Edge,
    /// Patches, 0 to 1.
    Noise,
    /// Metres above the ground.
    Ground,
}

impl MaskBy3d {
    pub const ALL: [(MaskBy3d, &'static str); 6] = [
        (MaskBy3d::None, "none"),
        (MaskBy3d::Height, "height"),
        (MaskBy3d::Slope, "slope"),
        (MaskBy3d::Edge, "edge"),
        (MaskBy3d::Noise, "noise"),
        (MaskBy3d::Ground, "ground"),
    ];

    /// `from` and `to` of a mask that does not say them.
    pub fn usual(self) -> (f32, f32) {
        match self {
            MaskBy3d::None => (0.0, 0.0),
            MaskBy3d::Height => (0.0, 1.0),
            MaskBy3d::Slope => (0.3, 0.8),
            MaskBy3d::Edge => (0.05, 0.0),
            MaskBy3d::Noise => (0.4, 0.6),
            MaskBy3d::Ground => (1.0, 0.0),
        }
    }
}

/// Where a layer is: nothing at `from`, all of it from `to` on. `from` above `to` turns it round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LayerMask3d {
    pub by: MaskBy3d,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<f32>,
}

impl LayerMask3d {
    fn is_plain(&self) -> bool {
        self.by == MaskBy3d::None
    }

    pub fn range(&self) -> (f32, f32) {
        let (from, to) = self.by.usual();
        (self.from.unwrap_or(from), self.to.unwrap_or(to))
    }
}

fn yes() -> bool {
    true
}
fn is_true(v: &bool) -> bool {
    *v
}
fn is_false(v: &bool) -> bool {
    !*v
}
fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// One layer of a material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layer3d {
    pub kind: LayerKind3d,
    /// Shown. A layer that is off keeps its values.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub on: bool,
    /// 0..1: how much of it there is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f32>,
    /// Size of its features, metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    /// Another number, another arrangement.
    #[serde(skip_serializing_if = "is_zero")]
    pub seed: u32,
    /// sRGB, 0..1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metallic: Option<f32>,
    /// Relief, metres; below zero it is cut in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    #[serde(skip_serializing_if = "LayerMask3d::is_plain")]
    pub mask: LayerMask3d,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend3d>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<LayerSpace3d>,
    /// How fast it moves, see [`LayerInfo::speed`]; 0 stands still.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
    /// Of a picture: its name among those of the drawing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub picture: String,
    /// Its width and height, metres. Left out: `scale` wide, and as high as the picture asks for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    /// Its lower left corner on the surface, metres; it turns about this corner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
    /// Degrees, counter-clockwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<f32>,
    /// Over and over instead of once.
    #[serde(skip_serializing_if = "is_false")]
    pub repeat: bool,
    /// How strongly it shines by itself, as a screen does: the `emissionStrength` of its light parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<f32>,
    /// Its pixels, put here when the scene is made; `None` when there is no such picture.
    #[serde(skip)]
    pub pixels: Option<std::sync::Arc<super::Pixels3d>>,
}

impl Default for Layer3d {
    fn default() -> Self {
        Layer3d::new(LayerKind3d::Noise)
    }
}

impl Layer3d {
    /// A layer with everything its kind has by itself.
    pub fn new(kind: LayerKind3d) -> Layer3d {
        Layer3d {
            kind,
            on: true,
            amount: None,
            scale: None,
            seed: 0,
            color: None,
            roughness: None,
            metallic: None,
            height: None,
            mask: LayerMask3d::default(),
            blend: None,
            space: None,
            speed: None,
            picture: String::new(),
            size: None,
            at: None,
            turn: None,
            repeat: false,
            glow: None,
            pixels: None,
        }
    }

    /// Take out what is no number or out of all bounds: a layer from a file is as good as one from
    /// the commands then.
    pub fn clean(&mut self) {
        let fit = |v: &mut Option<f32>, lo: f32, hi: f32| *v = v.filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi));
        fit(&mut self.amount, 0.0, 1.0);
        fit(&mut self.scale, 1e-4, 1e4);
        fit(&mut self.roughness, 0.0, 1.0);
        fit(&mut self.metallic, 0.0, 1.0);
        fit(&mut self.height, -1.0, 1.0);
        fit(&mut self.speed, -100.0, 100.0);
        fit(&mut self.mask.from, -1e6, 1e6);
        fit(&mut self.mask.to, -1e6, 1e6);
        fit(&mut self.turn, -1e4, 1e4);
        fit(&mut self.glow, 0.0, 1e4);
        let pair = |v: &mut Option<[f32; 2]>, lo: f32, hi: f32| {
            *v = v.filter(|x| x.iter().all(|x| x.is_finite())).map(|x| x.map(|x| x.clamp(lo, hi)));
        };
        pair(&mut self.size, 1e-3, 1e4);
        pair(&mut self.at, -1e5, 1e5);
        self.color = self.color.filter(|c| c.iter().all(|x| x.is_finite())).map(|c| c.map(|x| x.clamp(0.0, 1.0)));
    }
}

/// What a kind of layer is like when nothing else is said.
#[derive(Clone, Copy, Debug)]
pub struct LayerInfo {
    pub kind: LayerKind3d,
    pub name: &'static str,
    /// For people and for machines that write materials.
    pub about: &'static str,
    pub amount: f32,
    /// Usual size of its features and the sizes that make sense, metres.
    pub scale: f32,
    pub scales: (f32, f32),
    /// `None`: it leaves the colour of the material.
    pub color: Option<[f32; 3]>,
    pub roughness: Option<f32>,
    pub metallic: Option<f32>,
    pub height: f32,
    pub blend: Blend3d,
    pub space: LayerSpace3d,
    pub speed: f32,
    /// What `speed` counts; empty: it does not move.
    pub moves: &'static str,
}

const fn info(kind: LayerKind3d, name: &'static str, about: &'static str) -> LayerInfo {
    LayerInfo {
        kind,
        name,
        about,
        amount: 0.5,
        scale: 0.2,
        scales: (0.01, 20.0),
        color: None,
        roughness: None,
        metallic: None,
        height: 0.0,
        blend: Blend3d::Mix,
        space: LayerSpace3d::Object,
        speed: 0.0,
        moves: "",
    }
}

const DRIFT: &str = "metres per second along x";

/// Every kind, in the order of [`LayerKind3d`].
pub static LAYER_KINDS: [LayerInfo; 22] = [
    LayerInfo {
        color: Some([0.45, 0.42, 0.38]),
        blend: Blend3d::Multiply,
        moves: DRIFT,
        ..info(LayerKind3d::Noise, "noise", "mottled tone all over, fine and coarse")
    },
    LayerInfo {
        color: Some([0.55, 0.52, 0.48]),
        blend: Blend3d::Multiply,
        scale: 1.2,
        scales: (0.05, 100.0),
        moves: DRIFT,
        ..info(LayerKind3d::Clouds, "clouds", "large soft patches")
    },
    LayerInfo {
        color: Some([0.2, 0.18, 0.16]),
        scale: 0.12,
        scales: (0.002, 5.0),
        amount: 0.8,
        height: 0.003,
        ..info(LayerKind3d::Cells, "cells", "rounded pieces with joints between them: cobbles, leather, dry earth")
    },
    LayerInfo {
        color: Some([0.8, 0.8, 0.8]),
        roughness: Some(0.5),
        scale: 0.12,
        scales: (0.01, 2.0),
        amount: 0.4,
        height: -0.00004,
        ..info(LayerKind3d::Scratches, "scratches", "fine scratches in all directions")
    },
    LayerInfo {
        roughness: Some(0.42),
        scale: 0.09,
        scales: (0.03, 0.5),
        amount: 0.5,
        ..info(LayerKind3d::Fingerprints, "fingerprints", "prints of fingers that show in the reflection")
    },
    LayerInfo {
        color: Some([0.62, 0.57, 0.5]),
        roughness: Some(0.95),
        metallic: Some(0.0),
        scale: 0.15,
        ..info(LayerKind3d::Dust, "dust", "dust on what looks up")
    },
    LayerInfo {
        color: Some([0.72, 0.68, 0.62]),
        roughness: Some(0.5),
        scale: 0.012,
        scales: (0.001, 0.5),
        height: -0.0005,
        ..info(LayerKind3d::Wear, "wear", "rubbed off along the outer edges; `scale` is how far in")
    },
    LayerInfo {
        color: Some([0.56, 0.5, 0.42]),
        blend: Blend3d::Multiply,
        roughness: Some(0.75),
        scale: 0.6,
        amount: 0.3,
        ..info(LayerKind3d::Stains, "stains", "stains with a darker rim; brown with `blend` mix it is rust")
    },
    LayerInfo {
        color: Some([0.3, 0.29, 0.27]),
        blend: Blend3d::Multiply,
        roughness: Some(0.85),
        scale: 0.09,
        scales: (0.01, 2.0),
        moves: "metres per second down",
        ..info(LayerKind3d::RainStreaks, "rainStreaks", "dark runs of rain down the walls")
    },
    LayerInfo {
        roughness: Some(0.05),
        scale: 1.6,
        scales: (0.1, 50.0),
        amount: 0.6,
        height: 0.0008,
        space: LayerSpace3d::World,
        moves: "drops of rain falling into the puddles, per second",
        ..info(LayerKind3d::Wet, "wet", "darker and shiny, with puddles on what is level; `height` is that of the rings of rain")
    },
    LayerInfo {
        scale: 0.9,
        scales: (0.05, 50.0),
        height: 0.006,
        amount: 1.0,
        space: LayerSpace3d::World,
        speed: 1.0,
        moves: "times the speed of real waves",
        ..info(LayerKind3d::Ripples, "ripples", "small waves of moving water")
    },
    LayerInfo {
        color: Some([0.22, 0.29, 0.1]),
        roughness: Some(1.0),
        metallic: Some(0.0),
        scale: 0.25,
        height: 0.006,
        ..info(LayerKind3d::Moss, "moss", "moss, most on what looks up and near the ground")
    },
    LayerInfo {
        color: Some([0.95, 0.96, 0.98]),
        roughness: Some(0.75),
        metallic: Some(0.0),
        scale: 0.4,
        amount: 0.9,
        height: 0.02,
        ..info(LayerKind3d::Snow, "snow", "snow on what looks up")
    },
    LayerInfo {
        color: Some([0.75, 0.72, 0.68]),
        blend: Blend3d::Multiply,
        scale: 0.0015,
        scales: (0.0002, 0.2),
        amount: 0.6,
        height: 0.0002,
        ..info(LayerKind3d::Weave, "weave", "threads over and under each other; `scale` is one thread")
    },
    LayerInfo {
        roughness: Some(0.45),
        scale: 0.0006,
        scales: (0.0001, 0.05),
        height: 0.00001,
        ..info(LayerKind3d::Brushed, "brushed", "fine parallel lines of a brush, along the length of the piece")
    },
    LayerInfo {
        color: Some([0.9, 0.9, 0.92]),
        metallic: Some(1.0),
        roughness: Some(0.25),
        scale: 0.0012,
        scales: (0.0002, 0.05),
        ..info(LayerKind3d::Flakes, "flakes", "metal flakes under the varnish of a car; give the material `clearcoat`")
    },
    LayerInfo {
        color: Some([0.25, 0.25, 0.3]),
        scale: 1.0,
        scales: (0.01, 1000.0),
        amount: 1.0,
        ..info(LayerKind3d::Gradient, "gradient", "another colour towards the top; `scale` is the height at which it is reached")
    },
    LayerInfo {
        color: Some([1.0, 1.0, 1.0]),
        blend: Blend3d::Multiply,
        scale: 0.3,
        amount: 0.6,
        speed: 0.5,
        moves: "pulses per second",
        ..info(
            LayerKind3d::Glow,
            "glow",
            "the light of the material (`emission`) is a sign, seen in its colour however bright it is, and pulses by `amount`: 0 is a steady sign",
        )
    },
    LayerInfo {
        color: Some([1.0, 1.0, 1.0]),
        blend: Blend3d::Multiply,
        scale: 0.06,
        scales: (0.002, 2.0),
        amount: 1.0,
        speed: 0.05,
        moves: "metres per second up",
        ..info(LayerKind3d::Screen, "screen", "the light of the material (`emission`) shows lines and blocks that scroll; `scale` is one line")
    },
    LayerInfo {
        scale: 0.02,
        scales: (0.003, 0.3),
        height: 0.0025,
        moves: "metres per second at which drops run down",
        ..info(LayerKind3d::Drops, "drops", "drops of water that stick and run: rain on glass")
    },
    LayerInfo {
        scale: ROOM,
        scales: (0.5, 20.0),
        amount: 1.0,
        ..info(
            LayerKind3d::Room,
            "room",
            "a look through a window into a room with walls, lamps, furniture, sometimes people, blinds and curtains, which moves as one \
             walks past: one every `scale` metres and one for each window of a building. `emission` is the light in the rooms (none: they \
             are dark, and seen by daylight), `color` tints the glass; with `height` above 0 they are shops full of goods",
        )
    },
    LayerInfo {
        scale: 1.0,
        scales: (0.01, 100.0),
        amount: 1.0,
        moves: "metres per second to the left, round and round: a line of news",
        ..info(
            LayerKind3d::Picture,
            "picture",
            "a picture of the drawing (`picture`), once or repeated; `size` is [width, height] in metres, `at` its lower left corner on the surface, `glow` how strongly it shines by itself. One for each material",
        )
    },
];

impl LayerKind3d {
    pub fn info(self) -> &'static LayerInfo {
        LAYER_KINDS.get(self as usize).unwrap_or(&LAYER_KINDS[0])
    }

    pub fn named(name: &str) -> Option<LayerKind3d> {
        LAYER_KINDS.iter().find(|i| i.name.eq_ignore_ascii_case(name.trim())).map(|i| i.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_of_kinds_is_in_order_and_names_them_as_files_do() {
        for (i, k) in LAYER_KINDS.iter().enumerate() {
            assert_eq!(k.kind as usize, i, "{}", k.name);
            assert_eq!(serde_json::to_value(k.kind).unwrap(), k.name);
            assert!(k.scales.0 <= k.scale && k.scale <= k.scales.1 && (0.0..=1.0).contains(&k.amount), "{}", k.name);
        }
    }

    #[test]
    fn a_layer_says_only_what_differs_from_its_kind() {
        let l: Layer3d = serde_json::from_str(r#"{"kind":"moss"}"#).unwrap();
        assert_eq!(l, Layer3d::new(LayerKind3d::Moss));
        assert_eq!(serde_json::to_string(&l).unwrap(), r#"{"kind":"moss"}"#);
        let l = Layer3d { on: false, amount: Some(0.25), mask: LayerMask3d { by: MaskBy3d::Slope, from: None, to: Some(1.0) }, seed: 7, ..l };
        assert_eq!(serde_json::from_str::<Layer3d>(&serde_json::to_string(&l).unwrap()).unwrap(), l);
    }
}
