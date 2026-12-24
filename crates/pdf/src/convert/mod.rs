//! A sheet as objects that can be edited.
//!
//! The steps, each in a module of its own: what is seen of every mark ([`clip`]) becomes shapes ([`shapes`]);
//! pieces become whole lines ([`join`]); letters become texts and paragraphs ([`words`]), or are found out to be
//! only drawn ([`letters`]); then the sheet is read: its title block, notes, tables and legends ([`parts`]), its
//! views and their scales, checked with the dimensions ([`views`], [`dims`]); at last everything gets a layer
//! ([`layers`]).

mod areas;
mod clip;
mod dims;
mod join;
mod layers;
mod letters;
mod parts;
mod patches;
mod shapes;
mod views;
mod words;

use std::collections::{BTreeMap, HashMap, HashSet};

use bidcad_geom::{Bounds2, BoxTree, Vec2, point_in_polygon};

use crate::about::{Named, is_white};
use crate::ink::{Ink, NO_LAYER, Tint};
use crate::plan::{Plan, PlanDash, PlanDoubt, PlanFont, Ring, Shape};
use crate::text::Line;
use crate::{PdfImportOptions, PdfPart};

/// How a line is drawn. Widths in thousandths of a point, so that they compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Look {
    pub color: Tint,
    pub width: u32,
    pub dash: Option<u16>,
    pub clear: u8,
}

impl Look {
    fn plain(color: Tint, clear: u8) -> Look {
        Look { color, width: 0, dash: None, clear }
    }
    pub fn points(&self) -> f64 {
        f64::from(self.width) / 1000.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Kind {
    Picture,
    Fill,
    Line,
    Text,
}

/// An object on its way.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub shape: Shape,
    pub kind: Kind,
    pub look: Look,
    /// Layer of the file, or none.
    pub layer: u16,
    pub part: Option<PdfPart>,
    pub view: u16,
    pub bounds: Bounds2,
}

impl Item {
    fn new(shape: Shape, kind: Kind, look: Look, layer: u16) -> Item {
        let bounds = shape.bounds();
        Item { shape, kind, look, layer, part: None, view: 0, bounds }
    }
}

/// Fewer, larger marks than this are never hidden things nor covers.
const SPECK: f64 = 1.5;
/// Points: a filled strip up to this wide is a line.
const STRIP: f64 = 2.6;

/// Covers over one thing that are looked at in full, and those that are looked for at all: no plan has more.
const TRIED: usize = 64;
const MET: usize = 4096;

/// An opaque area that hides what was drawn before it.
struct Cover {
    rings: Vec<Vec<Vec2>>,
    bounds: Bounds2,
    /// Place of its mark.
    order: usize,
    white: bool,
}

impl Cover {
    fn holds(&self, p: Vec2) -> bool {
        self.rings.iter().filter(|r| point_in_polygon(r, p)).count() % 2 == 1
    }
}

/// Covers in the order they were drawn, in blocks: what is asked for is nearly always near the top.
struct Covers {
    all: Vec<Cover>,
    blocks: Vec<BoxTree>,
    block: usize,
}

impl Covers {
    fn new(all: Vec<Cover>) -> Covers {
        let block = (all.len() / 64).max(512);
        let item = |(i, c): (usize, &Cover)| {
            let b = c.bounds;
            ([b.min.x, b.min.y], [b.max.x, b.max.y], u32::try_from(i).unwrap_or(u32::MAX))
        };
        let numbered: Vec<_> = all.iter().enumerate().map(item).collect();
        let blocks = numbered.chunks(block).map(|c| BoxTree::bulk_load(c.to_vec())).collect();
        Covers { all, blocks, block }
    }

    /// Covers around `p` that `of` takes, from the last one drawn down, until `end` says so.
    fn down(&self, p: Vec2, of: impl Fn(&Cover) -> bool, blocks: std::ops::Range<usize>, mut end: impl FnMut(&Cover) -> bool) {
        if !p.is_finite() {
            return;
        }
        let mut met = 0;
        let mut found: Vec<u32> = Vec::new();
        for tree in self.blocks.get(blocks).unwrap_or_default().iter().rev() {
            found.clear();
            tree.for_each_in([p.x, p.y], [p.x, p.y], &mut |i| found.push(i));
            found.sort_unstable_by(|a, b| b.cmp(a));
            met += found.len();
            if found.iter().filter_map(|i| self.all.get(*i as usize)).filter(|c| of(c)).any(&mut end) || met > MET {
                return;
            }
        }
    }

    /// The last cover over `p` drawn before `order`.
    fn top(&self, order: usize, p: Vec2) -> Option<&Cover> {
        let before = self.all.partition_point(|c| c.order < order);
        let mut top = None;
        let mut tried = 0;
        self.down(
            p,
            |c| c.order < order,
            0..before.div_ceil(self.block),
            |c| {
                tried += 1;
                if tried > TRIED || c.holds(p) {
                    top = Some(c.order);
                }
                top.is_some()
            },
        );
        self.all.get(self.all.binary_search_by_key(&top?, |c| c.order).ok()?)
    }

    /// Whether something drawn at `order` through these points is all under one cover.
    fn hides(&self, order: usize, points: &[Vec2]) -> bool {
        // Asked for in the middle: many things can begin at one point.
        let all = Bounds2::from_points(points.iter().copied());
        let after = self.all.partition_point(|c| c.order <= order);
        let mut hidden = false;
        let mut tried = 0;
        self.down(
            all.center(),
            |c| c.order > order && c.bounds.contains_box(&all),
            after / self.block..self.blocks.len(),
            |c| {
                tried += 1;
                hidden = points.iter().all(|p| c.holds(*p));
                hidden || tried >= TRIED
            },
        );
        hidden
    }

    /// Whether what lies under `p` at `order` is dark, so that white can be seen on it.
    fn dark(&self, order: usize, p: Vec2) -> bool {
        self.top(order, p).is_some_and(|c| !c.white)
    }
}

/// The sheet as a plan. `go_on` hears the share that is done.
pub(crate) fn convert(
    ink: &mut Ink,
    texts: Vec<Line>,
    sheet: u32,
    names: Named,
    o: &PdfImportOptions,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Option<Plan> {
    let mut plan = Plan { sheet, size: ink.size, ..Plan::default() };
    plan.name = name(sheet, &names);
    let windows: Vec<clip::Window> = ink.clips.iter().map(clip::Window::new).collect();
    let mut dashes = Dashes::default();
    let covers = covers(ink, &windows);
    if !go_on(0.1) {
        return None;
    }

    // Lines and areas.
    let mut lines: BTreeMap<(u16, Look), Vec<(Vec2, Vec2)>> = BTreeMap::new();
    let mut items: Vec<Item> = Vec::new();
    let mut again: HashSet<[i64; 5]> = HashSet::new();
    for (order, m) in ink.marks.iter().enumerate() {
        if order % 20_000 == 19_999 && !go_on(0.1 + 0.4 * order as f64 / ink.marks.len() as f64) {
            return None;
        }
        let Some(w) = windows.get(m.clip as usize).filter(|w| !w.is_empty() && w.rect.intersects(&m.bounds)) else { continue };
        if covers.hides(order, &samples(m)) {
            continue;
        }
        if let Some(f) = m.fill {
            let rings = patches::whole(m.ways.iter().filter_map(shapes::ring).collect());
            let middle = m.bounds.center();
            let unseen = is_white(f.color) && !covers.dark(order, middle);
            if unseen && !f.pattern {
                plan.covers += u32::from(!rings.is_empty());
            } else if let Some((a, b, wide)) =
                Some(&rings).filter(|r| r.len() == 1).and_then(|r| shapes::thin(r.first()?)).filter(|t| t.2 <= STRIP && t.0.dist(t.1) > 4.0 * t.2)
            {
                // A line that was drawn as a narrow area.
                let look = Look { color: f.color, width: (wide * 1000.0).round() as u32, dash: None, clear: m.clear };
                let l = crate::ink::Way { segs: vec![crate::ink::Seg::Line(a, b)], closed: false };
                for s in w.way(&l, &m.bounds).iter().flat_map(shapes::stroked) {
                    if let Shape::Line(a, b) = s {
                        lines.entry((m.layer, look)).or_default().push((a, b));
                    }
                }
            } else if let Some(rings) = (!rings.is_empty()).then(|| w.fill(rings, &m.bounds)).flatten() {
                let item = Item::new(Shape::Fill(rings), Kind::Fill, Look::plain(f.color, m.clear), m.layer);
                let b = item.bounds;
                let c = u32::from_be_bytes([0, f.color[0], f.color[1], f.color[2]]);
                let key = [b.min.x, b.min.y, b.max.x, b.max.y].map(|v| (v * 50.0).round() as i64);
                if again.insert([key[0], key[1], key[2], key[3], i64::from(c)]) {
                    items.push(item);
                } else {
                    plan.repeated += 1;
                }
            }
        }
        if let Some(s) = &m.stroke {
            if is_white(s.color) && !covers.dark(order, m.ways.first().and_then(|w| w.segs.first()).map_or(m.bounds.center(), |s| s.from())) {
                plan.covers += 1;
                continue;
            }
            let look = Look { color: s.color, width: (s.width * 1000.0).round().min(1e6) as u32, dash: dashes.of(&s.dash), clear: m.clear };
            for shape in m.ways.iter().flat_map(|way| w.way(way, &m.bounds)).flat_map(|w| shapes::stroked(&w)) {
                match shape {
                    Shape::Line(a, b) => lines.entry((m.layer, look)).or_default().push((a, b)),
                    s => items.push(Item::new(s, Kind::Line, look, m.layer)),
                }
            }
        }
    }
    if !go_on(0.5) {
        return None;
    }
    items = patches::join(items);
    let mut tally = join::Tally::default();
    for ((layer, look), l) in &lines {
        // What was dashed already keeps its own lengths: only pieces of it are joined.
        for j in join::join(l, &mut tally) {
            let mut look = *look;
            if let Some(d) = &j.dash
                && look.dash.is_none()
            {
                look.dash = dashes.of(d);
            }
            items.push(Item::new(Shape::Line(j.a, j.b), Kind::Line, look, *layer));
        }
    }
    plan.repeated += tally.repeated + repeated(&mut items);
    plan.joined = tally.joined;
    if !go_on(0.65) {
        return None;
    }

    // Texts.
    let seen = |l: &Line| {
        windows.get(l.clip as usize).is_some_and(|w| w.shows(l.middle()) || w.shows(l.at + l.dir * l.em * 0.2 + l.up * l.capital * 0.5))
            && !(is_white(l.color) && !covers.dark(usize::MAX, l.middle()))
    };
    let (texts, hidden): (Vec<Line>, Vec<Line>) = texts.into_iter().partition(|l| !l.hidden);
    let texts: Vec<Line> = words::fractions(texts.into_iter().filter(seen).collect());
    let unread: u32 = texts.iter().map(|t| t.unread).sum();
    // Words behind a scan are all the text there is.
    let texts = if texts.is_empty() { hidden } else { texts };
    let rules = Rules::new(&items);
    let words = words::paragraphs(texts.iter().filter(|t| !t.text.is_empty()).cloned().collect(), &|a, b| rules.between(a, b));
    for w in &words {
        let Some(first) = w.lines.first() else { continue };
        let font = plan_font(&mut plan.fonts, ink, first);
        if let Some(s) = w.shape(font) {
            let mut i = Item::new(s, Kind::Text, Look::plain(first.color, 0), first.layer);
            i.bounds = w.bounds();
            items.push(i);
        }
    }

    // Pictures.
    let wanted = !o.leave_out.contains(&PdfPart::Pictures);
    for p in ink.pictures.iter_mut().filter(|_| wanted) {
        if !windows.get(p.clip as usize).is_some_and(|w| w.rect.intersects(&p.bounds())) {
            continue;
        }
        let Some(pixels) = p.pixels.take() else {
            plan.doubts.push(PlanDoubt {
                about: "picture".into(),
                message: "A picture on the sheet could not be read and is missing.".into(),
                objects: Vec::new(),
            });
            continue;
        };
        let picture = u16::try_from(plan.pictures.len()).unwrap_or(u16::MAX);
        plan.pictures.push(pixels);
        items.push(Item::new(Shape::Picture { at: p.at, across: p.across, down: p.down, picture }, Kind::Picture, Look::plain([0; 3], 0), p.layer));
    }
    letters::mark(&mut items, texts.len());
    if !go_on(0.75) {
        return None;
    }

    // What the sheet is made of.
    let found = parts::mark(&mut items, &texts, ink.size, &names);
    let (views, doubts) = views::find(&mut items, &texts, ink.size, &found, o.scale.as_deref());
    plan.views = views;
    if !go_on(0.9) {
        return None;
    }
    items.retain(|i| !i.part.is_some_and(|p| o.leave_out.contains(&p)) && !(i.kind == Kind::Fill && o.leave_out.contains(&PdfPart::Fills)));
    if !o.separate {
        items.iter_mut().filter(|i| !matches!(i.part, Some(PdfPart::DrawnLetters))).for_each(|i| i.part = None);
    }
    items.sort_by_key(|i| i.kind);
    for (mut d, at) in doubts {
        let of = items.iter().enumerate().filter(|(_, i)| i.kind == Kind::Text && at.iter().any(|p| i.bounds.contains(*p)));
        d.objects = of.filter_map(|(n, _)| u32::try_from(n).ok()).collect();
        plan.doubts.push(d);
    }
    plan.dashes = dashes.list;
    layers::give(&mut plan, &items, &ink.layers, o.layers);
    letters::doubt(&mut plan, &items);
    if unread > 0 {
        plan.doubts.push(PlanDoubt {
            about: "unreadable".into(),
            message: format!("{unread} letters have no meaning in the file: their texts have gaps or are missing."),
            objects: Vec::new(),
        });
    }
    let patterns = ink.marks.iter().filter(|m| m.fill.is_some_and(|f| f.pattern)).count();
    if patterns > 0 {
        plan.doubts.push(PlanDoubt {
            about: "pattern".into(),
            message: format!("{patterns} areas are filled with a pattern or a shading: they came in as solid gray."),
            objects: Vec::new(),
        });
    }
    if ink.cut {
        plan.doubts.push(PlanDoubt {
            about: "cut".into(),
            message: "The sheet has more in it than BidCad converts: a part of it is missing.".into(),
            objects: Vec::new(),
        });
    }
    Some(plan)
}

fn name(sheet: u32, names: &Named) -> String {
    let n: Vec<&str> = [names.number.as_deref(), names.title.as_deref()].into_iter().flatten().filter(|t| !t.is_empty()).collect();
    if n.is_empty() { format!("Sheet {sheet}") } else { n.join(" ").chars().take(120).collect() }
}

/// Points of a mark that tell whether all of it is somewhere.
fn samples(m: &crate::ink::Mark) -> Vec<Vec2> {
    let n: usize = m.ways.iter().map(|w| w.segs.len()).sum();
    let step = n.div_ceil(24).max(1);
    let segs = m.ways.iter().flat_map(|w| &w.segs);
    let mut p: Vec<Vec2> = segs.clone().step_by(step).flat_map(|s| [s.from(), s.from().mid(s.to())]).collect();
    p.extend(m.ways.iter().take(24).filter_map(|w| w.segs.last()).map(|s| s.to()));
    if m.stroke.is_none() {
        // An area is inside its edge: another one of the same size over it hides it.
        let middle = Bounds2::from_points(p.iter().copied()).center();
        p.iter_mut().for_each(|p| *p += (middle - *p).normalized() * (0.02_f64).min(0.5 * p.dist(middle)));
    }
    p
}

fn covers(ink: &Ink, windows: &[clip::Window]) -> Covers {
    let mut all = Vec::new();
    for (order, m) in ink.marks.iter().enumerate() {
        let Some(f) = m.fill.filter(|f| m.clear == 0 && !f.pattern) else { continue };
        if m.bounds.width().min(m.bounds.height()) < SPECK || !m.bounds.is_finite() {
            continue;
        }
        let rings: Vec<Ring> = m.ways.iter().filter_map(shapes::ring).collect();
        let Some(rings) = windows.get(m.clip as usize).filter(|_| !rings.is_empty()).and_then(|w| w.fill(rings, &m.bounds)) else { continue };
        let rings: Vec<Vec<Vec2>> = rings.iter().map(clip::points).collect();
        let bounds = Bounds2::from_points(rings.iter().flatten().copied());
        all.push(Cover { rings, bounds, order, white: is_white(f.color) });
    }
    Covers::new(all)
}

/// Drops shapes that are there twice.
fn repeated(items: &mut Vec<Item>) -> u32 {
    let q = |v: f64| (v * 50.0).round() as i64;
    let mut met: HashMap<(u16, Look, [i64; 4]), Vec<Shape>> = HashMap::new();
    let before = items.len();
    items.retain(|i| {
        if i.kind != Kind::Line {
            return true;
        }
        let b = i.bounds;
        let same = met.entry((i.layer, i.look, [q(b.min.x), q(b.min.y), q(b.max.x), q(b.max.y)])).or_default();
        let known = same.iter().any(|s| alike(s, &i.shape));
        if !known {
            same.push(i.shape.clone());
        }
        !known
    });
    u32::try_from(before - items.len()).unwrap_or(u32::MAX)
}

fn alike(a: &Shape, b: &Shape) -> bool {
    match (a, b) {
        (Shape::Circle(..), Shape::Circle(..)) => true,
        (Shape::Line(a, b), Shape::Line(c, d)) => (a.near(*c, 0.03) && b.near(*d, 0.03)) || (a.near(*d, 0.03) && b.near(*c, 0.03)),
        (Shape::Arc(c, r, a, b), Shape::Arc(d, s, e, f)) => c.near(*d, 0.05) && (r - s).abs() < 0.05 && (a - e).abs() < 0.01 && (b - f).abs() < 0.01,
        (Shape::Poly { corners: a, closed: p }, Shape::Poly { corners: b, closed: q }) => {
            p == q
                && a.len() == b.len()
                && (a.iter().zip(b).all(|(a, b)| a.0.near(b.0, 0.03)) || a.iter().zip(b.iter().rev()).all(|(a, b)| a.0.near(b.0, 0.03)))
        }
        (Shape::Curve(a), Shape::Curve(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.near(*b, 0.03)),
        _ => false,
    }
}

/// The lengths of dashed lines that were met, each once.
#[derive(Default)]
struct Dashes {
    list: Vec<PlanDash>,
}

impl Dashes {
    fn of(&mut self, lengths: &[f64]) -> Option<u16> {
        let mut l = lengths.to_vec();
        // An odd number of lengths goes around twice.
        if l.len() % 2 == 1 {
            l.extend_from_slice(lengths);
        }
        if l.is_empty() || l.len() > 16 || l.iter().sum::<f64>() < 0.05 || l.iter().skip(1).step_by(2).all(|gap| *gap < 0.05) {
            return None;
        }
        let near = |a: f64, b: f64| (a - b).abs() <= 0.06 * a.max(b) + 0.03;
        let turned = |d: &PlanDash, by: usize| d.lengths.len() == l.len() && d.lengths.iter().cycle().skip(by).zip(&l).all(|(a, b)| near(*a, *b));
        if let Some(i) = self.list.iter().position(|d| (0..l.len()).step_by(2).any(|by| turned(d, by))) {
            return u16::try_from(i).ok();
        }
        let i = u16::try_from(self.list.len()).ok().filter(|i| *i < 500)?;
        // The longest first, as linetypes are written.
        let at = (0..l.len()).step_by(2).max_by(|a, b| l.get(*a).unwrap_or(&0.0).total_cmp(l.get(*b).unwrap_or(&0.0))).unwrap_or(0);
        l.rotate_left(at);
        let kind = match (l.len() / 2, l.iter().step_by(2).filter(|d| **d < 1.0).count()) {
            (1, 1) => "Dotted",
            (1, _) => "Dashed",
            (n, dots) if dots == n - 1 => "Dash dot",
            _ => "Center",
        };
        let same = self.list.iter().filter(|d| d.name.starts_with(kind)).count();
        let name = if same == 0 { kind.to_string() } else { format!("{kind} {}", same + 1) };
        self.list.push(PlanDash { name, lengths: l });
        Some(i)
    }
}

fn plan_font(fonts: &mut Vec<PlanFont>, ink: &Ink, l: &Line) -> u16 {
    let f = ink.fonts.get(usize::from(l.font)).cloned().unwrap_or_default();
    let f = PlanFont { name: f.name, bold: f.bold || l.heavy, italic: f.italic, serif: f.serif, mono: f.mono };
    let i = fonts.iter().position(|o| *o == f).unwrap_or_else(|| {
        fonts.push(f);
        fonts.len() - 1
    });
    u16::try_from(i).unwrap_or(u16::MAX)
}

/// Level and upright lines, to know what is ruled off.
struct Rules {
    lines: Vec<(Vec2, Vec2)>,
    tree: BoxTree,
}

impl Rules {
    fn new(items: &[Item]) -> Rules {
        let lines: Vec<(Vec2, Vec2)> =
            items.iter().filter(|i| i.kind == Kind::Line).flat_map(|i| straight(&i.shape)).filter(|(a, b)| a.dist(*b) > 12.0).collect();
        let item = |(i, (a, b)): (usize, &(Vec2, Vec2))| {
            let k = Bounds2::from_points([*a, *b]);
            ([k.min.x, k.min.y], [k.max.x, k.max.y], u32::try_from(i).unwrap_or(u32::MAX))
        };
        let tree = BoxTree::bulk_load(lines.iter().enumerate().map(item).collect());
        Rules { lines, tree }
    }
    fn between(&self, a: Vec2, b: Vec2) -> bool {
        let k = Bounds2::from_points([a, b]);
        let mut hit = false;
        self.tree.for_each_in([k.min.x, k.min.y], [k.max.x, k.max.y], &mut |i| {
            if let Some((c, d)) = self.lines.get(i as usize) {
                let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).cross(r - p) > 0.0;
                hit |= side(a, b, *c) != side(a, b, *d) && side(*c, *d, a) != side(*c, *d, b);
            }
        });
        hit
    }
}

/// The straight pieces of a shape.
pub(crate) fn straight(s: &Shape) -> Vec<(Vec2, Vec2)> {
    match s {
        Shape::Line(a, b) => vec![(*a, *b)],
        Shape::Poly { corners, closed } => {
            let next = corners.iter().skip(1).chain(corners.first().filter(|_| *closed));
            corners.iter().zip(next).filter(|(c, _)| c.1 == 0.0).map(|(a, b)| (a.0, b.0)).collect()
        }
        _ => Vec::new(),
    }
}

/// Whether an object has a layer of the file.
pub(crate) fn on_layer(i: &Item) -> bool {
    i.layer != NO_LAYER
}
