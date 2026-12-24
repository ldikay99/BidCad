//! A converted sheet on its way from the reader to the drawing.
//!
//! Places and lengths are points on the paper (1/72 inch) from the sheet's lower left corner. Every object belongs
//! to a view, and the view says where it goes and how much larger it is there.

use std::collections::BTreeMap;

use bidcad_geom::{Bounds2, Vec2};
use serde::{Deserialize, Serialize};

use crate::{PdfDoubtCode, PdfPart, PdfSure};

/// Most sheets in one import.
pub const SHEETS: usize = 200;
/// Most bytes that packed plans unpack to.
const UNPACKED: usize = 1 << 30;

/// Plans as one small piece, to go from one module to the other.
pub fn pack(plans: &[Plan]) -> Result<Vec<u8>, String> {
    let text = serde_json::to_vec(plans).map_err(|e| e.to_string())?;
    Ok(miniz_oxide::deflate::compress_to_vec_zlib(&text, 4))
}

pub fn unpack(bytes: &[u8]) -> Result<Vec<Plan>, String> {
    let text = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, UNPACKED).map_err(|_| "the plan is damaged".to_string())?;
    let plans: Vec<Plan> = serde_json::from_slice(&text).map_err(|e| format!("the plan is damaged: {e}"))?;
    if plans.len() > SHEETS {
        return Err(format!("at most {SHEETS} sheets at once"));
    }
    Ok(plans)
}

/// Inches of a point.
pub const POINT: f64 = 1.0 / 72.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    /// Its place in the file, 1 the first.
    pub sheet: u32,
    /// `A-101 FURNISHED FLOOR PLAN`.
    pub name: String,
    pub size: Vec2,
    /// The first is the sheet itself: what is in no other view goes with it.
    pub views: Vec<PlanView>,
    pub layers: Vec<PlanLayer>,
    pub dashes: Vec<PlanDash>,
    pub fonts: Vec<PlanFont>,
    pub objects: Vec<PlanObject>,
    pub pictures: Vec<PlanPicture>,
    pub doubts: Vec<PlanDoubt>,
    /// Pieces that were joined, lines drawn again, and white covers: none of them is an object.
    pub joined: u32,
    pub repeated: u32,
    pub covers: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanView {
    pub title: Option<String>,
    /// As it is written.
    pub scale: Option<String>,
    /// Real length for one of paper.
    pub ratio: f64,
    pub sure: PdfSure,
    pub agree: u32,
    pub disagree: u32,
    /// On the paper.
    pub area: Bounds2,
    /// This point of the paper goes to that place, in real inches from the sheet's own corner.
    pub from: Vec2,
    pub to: Vec2,
}

impl Default for PlanView {
    fn default() -> Self {
        PlanView {
            title: None,
            scale: None,
            ratio: 1.0,
            sure: PdfSure::Unknown,
            agree: 0,
            disagree: 0,
            area: Bounds2::EMPTY,
            from: Vec2::ZERO,
            to: Vec2::ZERO,
        }
    }
}

impl PlanView {
    /// Real inches of one point of paper.
    pub fn factor(&self) -> f64 {
        self.ratio * POINT
    }
    /// Where a point of the paper is, real inches from the sheet's own corner.
    pub fn place(&self, p: Vec2) -> Vec2 {
        self.to + (p - self.from) * self.factor()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanLayer {
    pub name: String,
    pub color: [u8; 3],
    /// Points; `None`: usual.
    pub weight: Option<f64>,
    pub dash: Option<u16>,
    pub part: Option<PdfPart>,
}

/// Lengths of a dashed line: on, off, on, off, points. 0 is a dot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanDash {
    pub name: String,
    pub lengths: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanFont {
    /// As the file names it: `ArialNarrow-Bold`.
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub mono: bool,
}

/// What an object has of its own; `None`: as its layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanObject {
    #[serde(rename = "l")]
    pub layer: u16,
    #[serde(rename = "v", default, skip_serializing_if = "is_zero")]
    pub view: u16,
    #[serde(rename = "c", default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(rename = "w", default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    /// Index into [`Plan::dashes`]; `Some(None)`: continuous on a dashed layer.
    #[serde(rename = "d", default, skip_serializing_if = "PlanStyle::is_layer")]
    pub dash: PlanStyle,
    /// What is seen through it, 0 to 90 percent.
    #[serde(rename = "t", default, skip_serializing_if = "is_zero")]
    pub clear: u16,
    #[serde(rename = "s")]
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanStyle {
    #[default]
    Layer,
    Solid,
    Dash(u16),
}

impl PlanStyle {
    pub fn is_layer(&self) -> bool {
        *self == PlanStyle::Layer
    }
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

/// A corner of a polyline and how much the way to the next one bulges (tangent of a quarter of its angle).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Corner(pub Vec2, #[serde(default)] pub f64);

/// Closed: its last corner is joined to the first.
pub type Ring = Vec<Corner>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Line(Vec2, Vec2),
    Poly {
        corners: Vec<Corner>,
        closed: bool,
    },
    Circle(Vec2, f64),
    /// Counterclockwise from the first angle to the second.
    Arc(Vec2, f64, f64, f64),
    /// A cubic Bezier chain: 3 n + 1 points.
    Curve(Vec<Vec2>),
    /// Filled inside an odd number of rings.
    Fill(Vec<Ring>),
    /// A text on one line.
    Text {
        at: Vec2,
        text: String,
        /// Height of its capitals.
        height: f64,
        width: f64,
        /// Radians.
        turn: f64,
        font: u16,
    },
    /// Lines of text under each other, from the upper left corner.
    Words {
        at: Vec2,
        lines: Vec<String>,
        height: f64,
        width: f64,
        /// From one line to the next.
        spacing: f64,
        turn: f64,
        font: u16,
    },
    /// Corner of its first pixel (upper left), the way along its width and the one down.
    Picture {
        at: Vec2,
        across: Vec2,
        down: Vec2,
        picture: u16,
    },
}

/// The pixels of a picture as a PNG file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanPicture {
    pub width: u32,
    pub height: u32,
    /// Base64.
    pub png: String,
    /// Where the file is, once it is one.
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanDoubt {
    pub about: String,
    pub code: Option<PdfDoubtCode>,
    pub values: BTreeMap<String, String>,
    pub message: String,
    /// Indices into [`Plan::objects`].
    pub objects: Vec<u32>,
}

impl PlanDoubt {
    pub fn new(code: PdfDoubtCode, message: impl Into<String>) -> PlanDoubt {
        let about = match code {
            PdfDoubtCode::ScaleMissing | PdfDoubtCode::NotToScale | PdfDoubtCode::ScaleDiffers => "scale",
            PdfDoubtCode::LettersDrawn => "letters",
            PdfDoubtCode::LettersUnreadable => "unreadable",
            PdfDoubtCode::PictureUnreadable => "picture",
            PdfDoubtCode::Pattern => "pattern",
            PdfDoubtCode::Cut => "cut",
        };
        PlanDoubt { about: about.into(), code: Some(code), message: message.into(), ..PlanDoubt::default() }
    }

    /// With a number or a name that belongs in its sentence.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl ToString) -> PlanDoubt {
        self.values.insert(name.into(), value.to_string());
        self
    }
}

impl Shape {
    pub fn bounds(&self) -> Bounds2 {
        let mut b = Bounds2::EMPTY;
        match self {
            Shape::Line(a, z) => [*a, *z].into_iter().for_each(|p| b.add(p)),
            Shape::Poly { corners, closed } => ring_bounds(corners, *closed, &mut b),
            Shape::Circle(c, r) => {
                b.add(*c - Vec2::new(*r, *r));
                b.add(*c + Vec2::new(*r, *r));
            }
            Shape::Arc(c, r, from, to) => return bidcad_geom::Arc::new(*c, *r, *from, *to).bounds(),
            Shape::Curve(p) => p.iter().for_each(|p| b.add(*p)),
            Shape::Fill(rings) => rings.iter().for_each(|r| ring_bounds(r, true, &mut b)),
            Shape::Text { at, height, width, turn, .. } => {
                let (x, y) = (Vec2::from_angle(*turn) * *width, Vec2::from_angle(*turn).perp() * *height);
                [*at, *at + x, *at + y, *at + x + y].into_iter().for_each(|p| b.add(p));
            }
            Shape::Words { at, lines, width, height, spacing, turn, .. } => {
                let tall = height + spacing * lines.len().saturating_sub(1) as f64;
                let (x, y) = (Vec2::from_angle(*turn) * *width, Vec2::from_angle(*turn).perp() * -tall);
                [*at, *at + x, *at + y, *at + x + y].into_iter().for_each(|p| b.add(p));
            }
            Shape::Picture { at, across, down, .. } => {
                [*at, *at + *across, *at + *down, *at + *across + *down].into_iter().for_each(|p| b.add(p));
            }
        }
        b
    }
}

fn ring_bounds(corners: &[Corner], closed: bool, b: &mut Bounds2) {
    let next = corners.iter().skip(1).chain(corners.first().filter(|_| closed));
    corners.iter().for_each(|c| b.add(c.0));
    for (c, n) in corners.iter().zip(next) {
        if c.1 != 0.0
            && let Some((arc, _)) = bidcad_geom::bulge_to_arc(c.0, n.0, c.1)
        {
            *b = b.union(&arc.bounds());
        }
    }
}
