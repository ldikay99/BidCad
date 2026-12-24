//! Everything a sheet draws, as plain lines, shapes, letters and pictures in points from its lower left corner.

use std::collections::HashMap;

use bidcad_geom::{Bounds2, Vec2};
use hayro::hayro_interpret as interpret;
use hayro::kurbo::{Affine, BezPath, PathEl, Point, Shape};
use hayro_syntax::object::{Array, Dict, Name};
use interpret::font::{Glyph as PdfGlyph, GlyphRun};
use interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, FillRule, Image, ImageDrawProps, Paint, SoftMask};

use crate::catalog::text;
use crate::limits;
use crate::plan::PlanPicture;

/// Red, green, blue.
pub(crate) type Tint = [u8; 3];

/// Layer number of what is on none.
pub(crate) const NO_LAYER: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Seg {
    Line(Vec2, Vec2),
    Curve(Vec2, Vec2, Vec2, Vec2),
}

impl Seg {
    pub fn from(&self) -> Vec2 {
        match self {
            Seg::Line(a, _) | Seg::Curve(a, ..) => *a,
        }
    }
    pub fn to(&self) -> Vec2 {
        match self {
            Seg::Line(_, b) | Seg::Curve(_, _, _, b) => *b,
        }
    }
}

/// A way of a path: connected pieces.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Way {
    pub segs: Vec<Seg>,
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stroke {
    pub color: Tint,
    /// Points; 0: as thin as it can be.
    pub width: f64,
    /// Lengths on and off, points; empty: continuous.
    pub dash: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fill {
    pub color: Tint,
    /// Holes by counting (even-odd) and not by direction.
    pub even_odd: bool,
    /// Not one colour but a pattern or a shading.
    pub pattern: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    pub ways: Vec<Way>,
    pub stroke: Option<Stroke>,
    pub fill: Option<Fill>,
    pub layer: u16,
    /// What is seen through it, 0 to 100.
    pub clear: u8,
    /// Index into [`Ink::clips`].
    pub clip: u32,
    pub bounds: Bounds2,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Letter {
    /// One letter nearly always; empty: the file does not say which it is.
    pub text: Box<str>,
    /// Where it stands on its line.
    pub at: Vec2,
    /// To where the next one stands.
    pub step: Vec2,
    /// Up, one em long.
    pub up: Vec2,
    pub font: u16,
    pub color: Tint,
    pub layer: u16,
    /// Not shown: the words that a program recognised behind a scanned sheet.
    pub hidden: bool,
    pub clip: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Font {
    /// As the file names it, without the letters of its subset.
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub mono: bool,
    /// Height of its capitals, of an em, when one was seen.
    pub capital: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picture {
    /// Corner of its first pixel (upper left) and the ways along its width and height, all of it.
    pub at: Vec2,
    pub across: Vec2,
    pub down: Vec2,
    pub layer: u16,
    pub clip: u32,
    /// When they were asked for.
    pub pixels: Option<PlanPicture>,
}

impl Picture {
    pub fn bounds(&self) -> Bounds2 {
        let mut b = Bounds2::EMPTY;
        for p in [self.at, self.at + self.across, self.at + self.down, self.at + self.across + self.down] {
            b.add(p);
        }
        b
    }
}

/// What is shown: inside `rect`, and inside every one of `ways` (each with its holes).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Clip {
    pub rect: Bounds2,
    pub ways: Vec<std::rc::Rc<(Vec<Way>, bool)>>,
}

#[derive(Debug, Default)]
pub(crate) struct Ink {
    /// Points.
    pub size: Vec2,
    pub marks: Vec<Mark>,
    pub letters: Vec<Letter>,
    pub fonts: Vec<Font>,
    pub pictures: Vec<Picture>,
    /// The file's layers that were met.
    pub layers: Vec<String>,
    pub clips: Vec<Clip>,
    /// There was more than could be kept.
    pub cut: bool,
    /// The person asked to stop.
    pub stopped: bool,
}

/// Collects what is drawn.
pub(crate) struct Collector<'w> {
    pub ink: Ink,
    /// Pieces kept so far.
    pieces: usize,
    fonts: HashMap<u128, u16>,
    /// The layer of every open part, `None` when it says nothing about layers.
    parts: Vec<Option<u16>>,
    clips: Vec<u32>,
    /// How much of each open group is seen.
    groups: Vec<f32>,
    /// Asked now and then: false stops it.
    go_on: &'w mut dyn FnMut(usize) -> bool,
    asked: usize,
    /// Pictures keep their pixels.
    pub keep_pixels: bool,
}

impl<'w> Collector<'w> {
    pub fn new(width: f64, height: f64, go_on: &'w mut dyn FnMut(usize) -> bool) -> Self {
        let mut rect = Bounds2::EMPTY;
        rect.add(Vec2::ZERO);
        rect.add(Vec2::new(width, height));
        let ink = Ink { size: Vec2::new(width, height), clips: vec![Clip { rect, ways: Vec::new() }], ..Ink::default() };
        Collector { ink, pieces: 0, fonts: HashMap::new(), parts: Vec::new(), clips: vec![0], groups: vec![1.0], go_on, asked: 0, keep_pixels: false }
    }

    /// Whether there is room for `n` more pieces.
    fn room(&mut self, n: usize) -> bool {
        if self.ink.stopped || self.ink.cut {
            return false;
        }
        self.pieces = self.pieces.saturating_add(n.max(1));
        if self.pieces > limits::PIECES {
            self.ink.cut = true;
            return false;
        }
        if self.pieces >= self.asked + 4096 {
            self.asked = self.pieces;
            if !(self.go_on)(self.pieces) {
                self.ink.stopped = true;
                return false;
            }
        }
        true
    }

    fn layer(&self) -> u16 {
        self.parts.iter().rev().find_map(|l| *l).unwrap_or(NO_LAYER)
    }

    fn clip(&self) -> u32 {
        self.clips.last().copied().unwrap_or(0)
    }

    fn seen(&self, alpha: f32) -> f32 {
        (alpha * self.groups.last().copied().unwrap_or(1.0)).clamp(0.0, 1.0)
    }

    fn current(&self) -> Clip {
        self.ink.clips.get(self.clip() as usize).cloned().unwrap_or(Clip { rect: Bounds2::EMPTY, ways: Vec::new() })
    }

    fn push_clip(&mut self, clip: Clip) {
        if self.ink.clips.last() != Some(&clip) {
            self.ink.clips.push(clip);
        }
        self.clips.push(u32::try_from(self.ink.clips.len()).unwrap_or(u32::MAX).saturating_sub(1));
    }

    fn path(&mut self, path: &BezPath, t: Affine) -> Option<(Vec<Way>, Bounds2)> {
        if !self.room(path.elements().len()) {
            return None;
        }
        let ways = ways(path, t);
        let mut b = Bounds2::EMPTY;
        for s in ways.iter().flat_map(|w| &w.segs) {
            match s {
                Seg::Line(a, z) => [*a, *z].into_iter().for_each(|p| b.add(p)),
                Seg::Curve(a, c, d, z) => [*a, *c, *d, *z].into_iter().for_each(|p| b.add(p)),
            }
        }
        (!ways.is_empty() && b.min.is_finite() && b.max.is_finite()).then_some((ways, b))
    }

    fn font(&mut self, g: &interpret::font::OutlineGlyph) -> u16 {
        let key = g.identifier().font_key();
        let i = match self.fonts.get(&key) {
            Some(i) => *i,
            None => {
                let i = u16::try_from(self.ink.fonts.len()).unwrap_or(u16::MAX);
                let mut f = Font::default();
                if let Some(d) = g.font_data() {
                    f.name = d.postscript_name.as_deref().map(plain_font_name).unwrap_or_default();
                    let low = f.name.to_ascii_lowercase();
                    f.bold = d.weight.is_some_and(|w| w >= 600) || low.contains("bold") || low.contains("black");
                    f.italic = d.is_italic || low.contains("italic") || low.contains("oblique");
                    (f.serif, f.mono) = (d.is_serif, d.is_monospace);
                }
                self.ink.fonts.push(f);
                self.fonts.insert(key, i);
                i
            }
        };
        if let Some(f) = self.ink.fonts.get_mut(usize::from(i))
            && f.capital.is_none()
            && let Some(c) = g.as_unicode().and_then(|u| u.to_text().chars().next())
            && "HEFILTXZKMN".contains(c)
        {
            let h = g.outline().bounding_box().y1 / 1000.0;
            f.capital = (0.3..1.2).contains(&h).then_some(h);
        }
        i
    }
}

/// `ABCDEF+Arial-BoldMT` is `Arial-BoldMT`.
fn plain_font_name(n: &str) -> String {
    match n.split_once('+') {
        Some((tag, name)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => name.to_string(),
        _ => n.to_string(),
    }
}

/// The words of a glyph, whatever way they come.
trait Words {
    fn to_text(&self) -> String;
}

impl Words for interpret::hayro_cmap::BfString {
    fn to_text(&self) -> String {
        match self {
            Self::Char(c) => c.to_string(),
            Self::String(s) => s.clone(),
        }
    }
}

fn v(p: Point) -> Vec2 {
    Vec2::new(p.x, p.y)
}

fn ways(path: &BezPath, t: Affine) -> Vec<Way> {
    let mut out: Vec<Way> = Vec::new();
    let mut way = Way::default();
    let (mut start, mut at) = (Vec2::ZERO, Vec2::ZERO);
    let mut take = |w: &mut Way| {
        let w = std::mem::take(w);
        if !w.segs.is_empty() {
            out.push(w);
        }
    };
    for e in path.elements() {
        match e {
            PathEl::MoveTo(p) => {
                take(&mut way);
                start = v(t * *p);
                at = start;
            }
            PathEl::LineTo(p) => {
                let p = v(t * *p);
                way.segs.push(Seg::Line(at, p));
                at = p;
            }
            PathEl::QuadTo(c, p) => {
                let (c, p) = (v(t * *c), v(t * *p));
                way.segs.push(Seg::Curve(at, at + (c - at) * (2.0 / 3.0), p + (c - p) * (2.0 / 3.0), p));
                at = p;
            }
            PathEl::CurveTo(c, d, p) => {
                let p = v(t * *p);
                way.segs.push(Seg::Curve(at, v(t * *c), v(t * *d), p));
                at = p;
            }
            PathEl::ClosePath => {
                if at.dist(start) > 1e-6 {
                    way.segs.push(Seg::Line(at, start));
                }
                way.closed = true;
                take(&mut way);
                at = start;
            }
        }
    }
    take(&mut way);
    out
}

fn tint(p: &Paint<'_>) -> (Tint, f32, bool) {
    match p {
        Paint::Color(c) => {
            let [r, g, b, a] = c.to_rgba().components();
            let u = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            ([u(r), u(g), u(b)], a, false)
        }
        Paint::Pattern(_) => ([128, 128, 128], 1.0, true),
    }
}

impl<'a> Device<'a> for Collector<'_> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        let (fill, stroke) = match mode {
            DrawMode::Fill(r) => (Some(*r), None),
            DrawMode::Stroke(s) => (None, Some(s)),
            DrawMode::FillAndStroke(r, s) => (Some(*r), Some(s)),
            DrawMode::Invisible => return,
        };
        let (color, alpha, pattern) = tint(&props.paint);
        let alpha = self.seen(alpha);
        if alpha < 0.02 {
            return;
        }
        let Some((ways, bounds)) = self.path(path, props.transform) else { return };
        let k = props.transform.determinant().abs().sqrt();
        let stroke = stroke.map(|s| Stroke {
            color,
            width: f64::from(s.line_width).abs() * k,
            dash: if s.dash_array.iter().any(|d| *d > 0.0) { s.dash_array.iter().map(|d| f64::from(d.abs()) * k).collect() } else { Vec::new() },
        });
        let fill = fill.map(|r| Fill { color, even_odd: r == FillRule::EvenOdd, pattern });
        let clear = ((1.0 - alpha) * 100.0).round() as u8;
        let mark = Mark { ways, stroke, fill, layer: self.layer(), clear, clip: self.clip(), bounds };
        // A shape that is filled and then outlined with the same path comes in two steps.
        if let (Some(last), true) = (self.ink.marks.last_mut(), mark.fill.is_none())
            && last.stroke.is_none()
            && last.fill.is_some()
            && last.layer == mark.layer
            && last.clip == mark.clip
            && last.clear == mark.clear
            && last.ways == mark.ways
        {
            last.stroke = mark.stroke;
            return;
        }
        self.ink.marks.push(mark);
    }

    fn push_clip_path(&mut self, c: &ClipPath) {
        let mut clip = self.current();
        let ways = ways(&c.path, Affine::IDENTITY);
        let mut b = Bounds2::EMPTY;
        ways.iter().flat_map(|w| &w.segs).for_each(|s| {
            if let Seg::Curve(_, c, d, _) = s {
                b.add(*c);
                b.add(*d);
            }
            b.add(s.from());
            b.add(s.to());
        });
        clip.rect = meet(&clip.rect, &b);
        self.pieces = self.pieces.saturating_add(ways.len());
        if !is_upright_rect(&ways) && !self.ink.cut {
            clip.ways.push(std::rc::Rc::new((ways, c.fill == FillRule::EvenOdd)));
        }
        self.push_clip(clip);
    }

    fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    fn push_transparency_group(&mut self, opacity: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {
        self.groups.push(self.seen(opacity));
    }

    fn pop_transparency_group(&mut self) {
        if self.groups.len() > 1 {
            self.groups.pop();
        }
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let (color, alpha, _) = tint(&props.paint);
        let hidden = matches!(mode, DrawMode::Invisible) || self.seen(alpha) < 0.02;
        let (layer, clip) = (self.layer(), self.clip());
        for g in run.glyphs() {
            if !self.room(1) {
                return;
            }
            let t = props.transform * g.transform();
            let (font, text, wide) = match &**g {
                PdfGlyph::Outline(o) => (self.font(o), o.as_unicode().map(|u| u.to_text()), o.advance_width()),
                PdfGlyph::Type3(o) => {
                    let text = o.as_unicode().map(|u| u.to_text()).filter(|s| s.chars().all(|c| !c.is_control()) && !s.is_empty());
                    if text.is_none() {
                        // A letter that is only a drawing.
                        o.interpret(self, props.transform, g.transform(), &props.paint);
                        continue;
                    }
                    (u16::MAX, text, o.advance_width())
                }
            };
            let at = v(t * Point::ZERO);
            let step = v(t * Point::new(f64::from(wide.unwrap_or(500.0)), 0.0)) - at;
            let up = v(t * Point::new(0.0, 1000.0)) - at;
            if !(at.is_finite() && step.is_finite() && up.is_finite()) {
                continue;
            }
            let text = text.unwrap_or_default().into_boxed_str();
            self.ink.letters.push(Letter { text, at, step, up, font, color, layer, hidden, clip });
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        if !self.room(1) || self.seen(1.0) < 0.02 {
            return;
        }
        let (w, h) = (f64::from(image.width()), f64::from(image.height()));
        let at = v(props.transform * Point::ZERO);
        let across = v(props.transform * Point::new(w, 0.0)) - at;
        let down = v(props.transform * Point::new(0.0, h)) - at;
        if at.is_finite() && across.is_finite() && down.is_finite() {
            let (layer, clip) = (self.layer(), self.clip());
            let pixels = if self.keep_pixels { crate::pixels::picture(&image) } else { None };
            self.ink.pictures.push(Picture { at, across, down, layer, clip, pixels });
        }
    }

    fn begin_marked_content(&mut self, tag: &[u8], properties: Option<&Dict<'_>>) {
        let name = if tag == b"OC" { properties.and_then(layer_name) } else { None };
        let layer = name.and_then(|n| match self.ink.layers.iter().position(|l| *l == n) {
            Some(i) => u16::try_from(i).ok(),
            None if self.ink.layers.len() < limits::LAYERS => {
                self.ink.layers.push(n);
                u16::try_from(self.ink.layers.len() - 1).ok()
            }
            None => None,
        });
        self.parts.push(layer);
    }

    fn end_marked_content(&mut self) {
        self.parts.pop();
    }
}

/// The name of a layer, or of the first of several that decide together.
fn layer_name(d: &Dict<'_>) -> Option<String> {
    let own = |d: &Dict<'_>| d.get::<hayro_syntax::object::String<'_>>("Name").map(|s| text(s.as_bytes())).filter(|n| !n.is_empty());
    own(d).or_else(|| {
        d.get::<Name<'_>>("Type").filter(|t| t.as_ref() == b"OCMD")?;
        d.get::<Dict<'_>>("OCGs").and_then(|g| own(&g)).or_else(|| d.get::<Array<'_>>("OCGs")?.filter_iter::<Dict<'_>>().find_map(|g| own(&g)))
    })
}

fn meet(a: &Bounds2, b: &Bounds2) -> Bounds2 {
    let min = Vec2::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y));
    let max = Vec2::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y));
    if min.x <= max.x && min.y <= max.y { Bounds2::new(min, max) } else { Bounds2::EMPTY }
}

fn is_upright_rect(ways: &[Way]) -> bool {
    let [w] = ways else { return false };
    let upright = |s: &Seg| matches!(s, Seg::Line(a, b) if (a.x - b.x).abs() < 1e-6 || (a.y - b.y).abs() < 1e-6);
    let n = w.segs.iter().filter(|s| s.from().dist(s.to()) > 1e-6).count();
    n == 4 && w.segs.iter().all(upright) && w.segs.first().map(Seg::from).zip(w.segs.last().map(Seg::to)).is_some_and(|(a, b)| a.dist(b) < 1e-6)
}
