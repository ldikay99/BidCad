//! Converted sheets into the drawing: every object at its true size, in the drawing's unit.

use std::collections::BTreeMap;

use bidcad_color::{Color, Rgb};
use bidcad_doc::{
    Arc, Circle, Common, DashElement, Drawing, EntityKind, Group, Handle, Hatch, HatchLoop, Image, Layer, Line, Linetype, Lineweight, LwPolyline,
    MText, Space, Text, TextStyle, Transparency,
};
use bidcad_fonts::TextFont;
use bidcad_geom::{Bounds2, PolyVertex, Spline, Vec2, Vec3};
use bidcad_pdf::plan::{Corner, POINT, Plan, PlanFont, PlanObject, PlanStyle, PlanView, Shape};
use bidcad_pdf::{PdfConverted, PdfDoubt, PdfImported, PdfSure, PdfView};

use super::super::groups;
use crate::{Result, Session};

/// Objects that one doubt names at most.
const NAMED: usize = 200;

/// Where a sheet goes.
struct Frame<'a> {
    plan: &'a Plan,
    /// Drawing units in an inch.
    inch: f64,
    /// Its lower left corner.
    at: Vec2,
}

impl Frame<'_> {
    fn view(&self, o: &PlanObject) -> PlanView {
        self.plan.views.get(usize::from(o.view)).or(self.plan.views.first()).cloned().unwrap_or_default()
    }
    fn point(&self, v: &PlanView, p: Vec2) -> Vec2 {
        self.at + v.place(p) * self.inch
    }
    /// Drawing units of a point of paper.
    fn factor(&self, v: &PlanView) -> f64 {
        v.factor() * self.inch
    }
    /// All of the sheet and the views beside it.
    fn bounds(&self) -> Bounds2 {
        let paper = self.plan.views.first().cloned().unwrap_or_default();
        let mut b = Bounds2::new(self.point(&paper, Vec2::ZERO), self.point(&paper, self.plan.size));
        for v in self.plan.views.iter().skip(1) {
            b.add(self.point(v, v.area.min));
            b.add(self.point(v, v.area.max));
        }
        b
    }
}

/// The names that the tables of a plan got in the drawing.
struct Names {
    layers: Vec<String>,
    dashes: Vec<String>,
    styles: Vec<(String, TextFont)>,
}

/// Puts `plans` side by side, the first with its lower left corner at `place`, and says what came in.
pub(super) fn place(s: &mut Session, plans: &[Plan], place: Option<Vec2>) -> Result<PdfImported> {
    let space = s.space();
    let d = s.doc_mut()?;
    let inch = 0.0254 / bidcad_scene::metres_per_unit(d).max(1e-9);
    let mut at = place.unwrap_or_else(|| {
        // Beside what is there.
        let b = d.extents(&space);
        if b.is_empty() || !b.is_finite() { Vec2::ZERO } else { Vec2::new(b.max.x + 0.05 * b.width().max(b.height()), b.min.y) }
    });
    let mut out = PdfImported::default();
    let mut all = Vec::new();
    for plan in plans {
        let f = Frame { plan, inch, at };
        let b = f.bounds();
        at.x = b.max.x + 0.05 * b.width();
        let (done, doubts, handles) = sheet(d, &space, &f)?;
        out.sheets.push(done);
        out.doubts.extend(doubts);
        all.extend(handles);
    }
    out.message = message(&out);
    s.set_selection(Vec::new());
    Ok(out)
}

/// What ends the description of a group that came from a PDF file.
const OURS: &str = "of a PDF file";

pub(super) fn is_ours(g: &Group) -> bool {
    g.description.ends_with(OURS)
}

fn sheet(d: &mut Drawing, space: &Space, f: &Frame<'_>) -> Result<(PdfConverted, Vec<PdfDoubt>, Vec<Handle>)> {
    let plan = f.plan;
    let names = tables(d, plan);
    let lt = Some(d.header.f64("LTSCALE", 1.0)).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0);
    let mut handles: Vec<Handle> = Vec::with_capacity(plan.objects.len());
    let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
    let mut views: Vec<Vec<Handle>> = vec![Vec::new(); plan.views.len().max(1)];
    for o in &plan.objects {
        let v = f.view(o);
        let Some(kind) = entity(f, &v, o, &names, plan) else {
            // Its place in the list stays, for the doubts.
            handles.push(Handle(0));
            continue;
        };
        *kinds.entry(kind.type_name().to_string()).or_default() += 1;
        let common = Common {
            layer: names.layers.get(usize::from(o.layer)).cloned().unwrap_or_else(|| "0".into()),
            color: o.color.map_or(Color::ByLayer, color),
            linetype: match o.dash {
                PlanStyle::Layer => "ByLayer".into(),
                PlanStyle::Solid => "Continuous".into(),
                PlanStyle::Dash(n) => names.dashes.get(usize::from(n)).cloned().unwrap_or_else(|| "ByLayer".into()),
            },
            lineweight: o.weight.map_or(Lineweight::ByLayer, weight),
            // The lengths of its dashes are inches of paper.
            ltscale: v.ratio * f.inch / lt,
            transparency: if o.clear == 0 { Transparency::ByLayer } else { Transparency::Percent(o.clear.min(90) as u8) },
            ..Common::default()
        };
        let h = d.add(space, common, kind).map_err(|e| super::refused("pdf.import", e.to_string()))?;
        handles.push(h);
        if let Some(l) = views.get_mut(usize::from(o.view)) {
            l.push(h);
        }
    }
    let real: Vec<Handle> = handles.iter().copied().filter(|h| h.0 != 0).collect();
    let name = group(d, &plan.name, &format!("A sheet {OURS}"), real.clone());
    let mut shown = Vec::new();
    for (n, v) in plan.views.iter().enumerate() {
        // A sheet with several views has a group for each, so that one can be scaled alone.
        if plan.views.len() > 1
            && let Some(own) = views.get(n)
        {
            group(d, &format!("{name} - {}", v.title.as_deref().unwrap_or("View")), &format!("A view of a sheet {OURS}"), own.clone());
        }
        let (a, b) = (f.point(v, v.area.min), f.point(v, v.area.max));
        shown.push(PdfView {
            title: v.title.clone(),
            scale: v.scale.clone(),
            ratio: v.ratio,
            sure: v.sure,
            agree: v.agree,
            disagree: v.disagree,
            area: [[a.x, a.y], [b.x, b.y]],
        });
    }
    let b = f.bounds();
    let doubts = plan
        .doubts
        .iter()
        .map(|q| {
            let of = q.objects.iter().filter_map(|i| handles.get(*i as usize)).filter(|h| h.0 != 0).take(NAMED);
            PdfDoubt {
                sheet: plan.sheet,
                about: q.about.clone(),
                code: q.code,
                values: q.values.clone(),
                message: q.message.clone(),
                handles: of.map(|h| h.hex()).collect(),
            }
        })
        .collect();
    let done = PdfConverted {
        sheet: plan.sheet,
        name,
        views: shown,
        area: [[b.min.x, b.min.y], [b.max.x, b.max.y]],
        objects: kinds,
        layers: names.layers,
        joined: plan.joined,
        repeated: plan.repeated,
        covers: plan.covers,
    };
    Ok((done, doubts, real))
}

/// A group that is found by its name but does not get in the way of picking. Returns the name it got.
fn group(d: &mut Drawing, name: &str, description: &str, members: Vec<Handle>) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "<>/\\\":;?*|,=`".contains(c) { ' ' } else { c }).take(200).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = if clean.is_empty() { "Sheet".to_string() } else { clean };
    let mut name = clean.clone();
    let mut n = 2;
    while groups::find(d, &name).is_some() {
        name = format!("{clean} ({n})");
        n += 1;
    }
    d.groups.push(Group { name: name.clone(), description: description.into(), selectable: false, members });
    name
}

fn color(c: [u8; 3]) -> Color {
    // What is black on paper is white on a dark screen.
    if c.iter().all(|v| *v < 30) { Color::Index(7) } else { Color::True(Rgb(c[0], c[1], c[2])) }
}

/// The line width of drawings next to so many points.
fn weight(points: f64) -> Lineweight {
    const WIDTHS: [u16; 24] = [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];
    let mm = points * POINT * 2540.0;
    let w = WIDTHS.iter().min_by(|a, b| (f64::from(**a) - mm).abs().total_cmp(&(f64::from(**b) - mm).abs()));
    Lineweight::Mm100(w.copied().unwrap_or(25))
}

/// Adds the layers, linetypes and text styles that the drawing does not have yet.
fn tables(d: &mut Drawing, plan: &Plan) -> Names {
    let dashes: Vec<String> = plan
        .dashes
        .iter()
        .map(|q| {
            let pattern: Vec<DashElement> =
                q.lengths.iter().enumerate().map(|(i, l)| DashElement::dash(if i % 2 == 0 { *l * POINT } else { -*l * POINT })).collect();
            // The same lengths again keep their name.
            let same = |l: &Linetype| {
                l.pattern.len() == pattern.len()
                    && l.pattern.iter().zip(&pattern).all(|(a, b)| a.text.is_none() && (a.length - b.length).abs() < 1e-3)
            };
            let base = format!("PDF {}", q.name);
            if let Some(l) = d.linetypes.iter().find(|l| l.name.starts_with("PDF ") && same(l)) {
                return l.name.clone();
            }
            let taken = |n: &str| d.linetypes.iter().any(|l| l.name.eq_ignore_ascii_case(n));
            let name = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base} ({n})"))).find(|n| !taken(n)).unwrap_or(base);
            d.linetypes.push(Linetype { name: name.clone(), description: "From a PDF file, inches of paper".into(), pattern });
            name
        })
        .collect();
    let layers = plan
        .layers
        .iter()
        .map(|l| {
            let name: String = l.name.chars().map(|c| if c.is_control() || "<>/\\\":;?*|,=`".contains(c) { '-' } else { c }).take(200).collect();
            let name = if name.trim().is_empty() { "PDF".to_string() } else { name.trim().to_string() };
            if let Some(known) = d.layers.iter().find(|k| k.name.eq_ignore_ascii_case(&name)) {
                return known.name.clone();
            }
            d.layers.push(Layer {
                name: name.clone(),
                color: color(l.color),
                lineweight: l.weight.map_or(Lineweight::Default, weight),
                linetype: l.dash.and_then(|n| dashes.get(usize::from(n))).cloned().unwrap_or_else(|| "Continuous".into()),
                description: "From a PDF file".into(),
                ..Layer::default()
            });
            name
        })
        .collect();
    let styles = plan
        .fonts
        .iter()
        .map(|f| {
            let (name, font) = nearest(f);
            if !d.text_styles.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
                d.text_styles.push(TextStyle { name: name.clone(), font: font.clone(), ..TextStyle::default() });
            }
            (name, TextFont::resolve(&font))
        })
        .collect();
    Names { layers, dashes, styles }
}

/// The text style and the font next to one of the file: a family that every BidCad has, in its bold and italic.
fn nearest(f: &PlanFont) -> (String, String) {
    let low = f.name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let family = if f.mono || has(&["mono", "courier", "consol", "typewriter"]) {
        "LiberationMono"
    } else if (f.serif && !has(&["sans", "arial", "helvet"])) || has(&["times", "garamond", "georgia", "palatino", "roman", "bookman"]) {
        "LiberationSerif"
    } else {
        "LiberationSans"
    };
    let (tail, words) = match (f.bold, f.italic) {
        (true, true) => ("BoldItalic", " bold italic"),
        (true, false) => ("Bold", " bold"),
        (false, true) => ("Italic", " italic"),
        (false, false) => ("Regular", ""),
    };
    let plain = family.trim_start_matches("Liberation");
    (format!("PDF {plain}{words}"), format!("{family}-{tail}"))
}

fn corners(c: &[Corner], at: impl Fn(Vec2) -> Vec2) -> Vec<PolyVertex> {
    c.iter().map(|c| PolyVertex::with_bulge(at(c.0), if c.1.is_finite() { c.1 } else { 0.0 })).collect()
}

/// `None`: there is nothing to see of it.
fn entity(f: &Frame<'_>, v: &PlanView, o: &PlanObject, names: &Names, plan: &Plan) -> Option<EntityKind> {
    let at = |p: Vec2| f.point(v, p);
    let flat = |p: Vec2| Vec3::new(p.x, p.y, 0.0);
    let spot = |p: Vec2| flat(at(p));
    let k = f.factor(v);
    let style = |font: u16| names.styles.get(usize::from(font));
    Some(match &o.shape {
        Shape::Line(a, b) => EntityKind::Line(Line { a: spot(*a), b: spot(*b) }),
        Shape::Poly { corners: c, closed } => {
            EntityKind::LwPolyline(LwPolyline { vertices: corners(c, at), closed: *closed, const_width: 0.0, elevation: 0.0, plinegen: true })
        }
        Shape::Circle(c, r) => EntityKind::Circle(Circle { center: spot(*c), radius: r * k }),
        Shape::Arc(c, r, start, end) => EntityKind::Arc(Arc { center: spot(*c), radius: r * k, start: *start, end: *end }),
        Shape::Curve(p) => {
            // The knots of a chain of cubic curves: three at every joint.
            let n = p.len().checked_sub(1).filter(|n| n % 3 == 0 && *n > 0)? / 3;
            let knots = std::iter::once(0).chain((0..=n).flat_map(|i| [i; 3])).chain([n]).map(|i| i as f64).collect();
            EntityKind::Spline(Spline { degree: 3, knots, control: p.iter().map(|p| at(*p)).collect(), ..Spline::default() })
        }
        Shape::Fill(rings) => {
            let loops: Vec<HatchLoop> =
                rings.iter().enumerate().map(|(i, r)| HatchLoop { vertices: corners(r, at), outer: i == 0, sources: Vec::new() }).collect();
            EntityKind::Hatch(Hatch {
                pattern: "SOLID".into(),
                solid: true,
                loops,
                scale: 1.0,
                angle: 0.0,
                associative: false,
                style: 0,
                elevation: 0.0,
                gradient: None,
                origin: Vec2::ZERO,
                background: None,
                pattern_lines: Vec::new(),
            })
        }
        Shape::Text { at: p, text, height, width, turn, font } => {
            let (style, face) = style(*font)?;
            let own = bidcad_fonts::text_width(face, text, *height, 1.0);
            let wide = if own > 0.0 { width / own } else { 1.0 };
            // A little off is the difference of two fonts, not a width that somebody chose.
            let wide = if (0.97..1.03).contains(&wide) { 1.0 } else { wide.clamp(0.3, 3.0) };
            EntityKind::Text(Text {
                insert: spot(*p),
                align_pt: None,
                height: height * k,
                value: text.clone(),
                rotation: *turn,
                width_factor: wide,
                oblique: 0.0,
                style: style.clone(),
                halign: Default::default(),
                valign: Default::default(),
            })
        }
        Shape::Words { at: p, lines, height, width, spacing, turn, font } => {
            let (style, face) = style(*font)?;
            let own = lines.iter().map(|l| bidcad_fonts::text_width(face, l, *height, 1.0)).fold(0.0, f64::max);
            let wide = if own > 0.0 { (width / own).clamp(0.3, 3.0) } else { 1.0 };
            let lead = if (0.97..1.03).contains(&wide) { String::new() } else { format!("\\W{wide:.3};") };
            let lines: Vec<String> = lines.iter().map(|l| escaped(l)).collect();
            EntityKind::MText(MText {
                insert: spot(*p),
                height: height * k,
                // A little room, so that no line breaks by itself.
                width: width * k * 1.08,
                attach: 1,
                rotation: *turn,
                style: style.clone(),
                contents: lead + &lines.join("\\P"),
                line_spacing: (spacing / (height * 5.0 / 3.0)).clamp(0.25, 4.0),
                line_spacing_exact: true,
                columns: None,
            })
        }
        Shape::Picture { at: p, across, down, picture } => {
            let q = plan.pictures.get(usize::from(*picture)).filter(|q| q.width > 0 && q.height > 0)?;
            let (w, h) = (f64::from(q.width), f64::from(q.height));
            EntityKind::Image(Image {
                insert: spot(*p + *down),
                u: flat(*across * (k / w)),
                v: flat(*down * (-k / h)),
                size: Vec2::new(w, h),
                path: q.path.clone(),
                name: String::new(),
                clip: Vec::new(),
                clipping: false,
                display: 7,
                ..Image::default()
            })
        }
    })
}

fn escaped(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        if matches!(c, '\\' | '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn message(r: &PdfImported) -> String {
    let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let objects: u32 = r.sheets.iter().flat_map(|s| s.objects.values()).sum();
    let mut m = format!("{} came in with {}.", count(r.sheets.len(), "sheet", "sheets"), count(objects as usize, "object", "objects"));
    for s in &r.sheets {
        for v in &s.views {
            let scale = v.scale.as_deref().unwrap_or("its size on paper");
            let name = v.title.as_deref().unwrap_or(&s.name);
            m += &match v.sure {
                PdfSure::Sure if v.agree > 0 => format!(" {name}: {scale}, {} agree.", count(v.agree as usize, "dimension", "dimensions")),
                PdfSure::Sure => format!(" {name}: {scale}, as given."),
                PdfSure::Likely if v.agree > 0 => {
                    format!(" {name}: {scale}, by {}; check a known length.", count(v.agree as usize, "dimension", "dimensions"))
                }
                PdfSure::Likely if v.disagree > 0 => format!(" {name}: {scale}, as written; its dimensions do not tell. Check a known length."),
                PdfSure::Likely => format!(" {name}: {scale}, as written; there is no dimension to check it with."),
                PdfSure::Doubtful => format!(" {name}: {scale}, but its dimensions say something else."),
                PdfSure::Unknown => format!(" {name}: no scale was found; it has the size of the paper."),
            };
        }
    }
    if !r.doubts.is_empty() {
        m += &format!(" {} to look at.", count(r.doubts.len(), "thing", "things"));
    }
    m
}
