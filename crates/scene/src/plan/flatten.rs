//! The drawing's plan as plain pieces in metres: lines, arcs, circles, closed outlines, texts and
//! block references.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bidcad_doc::{Drawing, Entity, EntityKind, EntityStore, Handle, Insert, Layer};
use bidcad_geom::{Bounds2, Ellipse, Mat3, PolyVertex, Polyline, Segment, Vec2};

use super::{LayerRole, MAX_PIECES, PlanOptions, Work, words};

/// Deepest block nesting followed.
const MAX_DEPTH: usize = 12;
/// Most pieces kept for one block definition.
const MAX_SYMBOL: usize = 4000;
/// Most vertices of one outline.
const MAX_VERTICES: usize = 20_000;

/// Where a piece comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tag {
    pub layer: u32,
    /// Index in [`Sheet::sources`].
    pub src: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LineP {
    pub a: Vec2,
    pub b: Vec2,
    pub tag: Tag,
    /// Part of the closed outline with this index in [`Sheet::loops`].
    pub of_loop: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ArcP {
    pub c: Vec2,
    pub r: f64,
    /// Start angle; the arc runs counter-clockwise by `sweep`.
    pub start: f64,
    pub sweep: f64,
    pub tag: Tag,
}

#[derive(Clone, Debug)]
pub(super) struct LoopP {
    pub verts: Vec<PolyVertex>,
    pub tag: Tag,
    /// A hatch or solid: the inside is filled.
    pub fill: bool,
}

impl LoopP {
    /// The outline as points.
    pub fn points(&self) -> Vec<Vec2> {
        let mut p = Polyline { vertices: self.verts.clone(), closed: true }.tessellate(0.004);
        if p.len() > 1 && p.first().zip(p.last()).is_some_and(|(a, b)| a.near(*b, 1e-9)) {
            p.pop();
        }
        p
    }
}

/// A run drawn as one object with a width: a wide polyline or a multiline.
#[derive(Clone, Debug)]
pub(super) struct WideP {
    pub seg: Segment,
    pub width: f64,
    pub tag: Tag,
}

#[derive(Clone, Debug)]
pub(super) struct TextP {
    pub p: Vec2,
    pub h: f64,
    pub value: String,
    pub tag: Tag,
}

/// Something drawn, in the local metres of a block or of a group of loose pieces.
#[derive(Clone, Debug)]
pub(super) enum Mark {
    Line(Vec2, Vec2),
    /// Centre, radius, start, sweep.
    Arc(Vec2, f64, f64, f64),
    Circle(Vec2, f64),
    Ellipse(Ellipse),
    Loop(Vec<Vec2>),
    Text(Vec2, String),
}

impl Mark {
    pub fn bounds(&self) -> Bounds2 {
        match self {
            Mark::Line(a, b) => Bounds2::new(*a, *b),
            Mark::Arc(c, r, s, w) => bidcad_geom::Arc::new(*c, *r, *s, s + w).bounds(),
            Mark::Circle(c, r) => Bounds2::new(*c - Vec2::new(*r, *r), *c + Vec2::new(*r, *r)),
            Mark::Ellipse(e) => e.bounds(),
            Mark::Loop(p) => Bounds2::from_points(p.iter().copied()),
            Mark::Text(..) => Bounds2::EMPTY,
        }
    }
}

/// A block reference, or a group of loose pieces that belong together.
#[derive(Clone, Debug)]
pub(super) struct Symbol {
    /// Block name; empty for loose pieces.
    pub name: String,
    pub tag: Tag,
    pub attribs: Vec<(String, String)>,
    pub marks: Vec<Mark>,
    /// Bounds of the marks without texts.
    pub bounds: Bounds2,
    /// Local metres to the sheet: a rotation, maybe a mirror, and a translation.
    pub place: Mat3,
    pub sources: Vec<u32>,
}

impl Symbol {
    pub fn center(&self) -> Vec2 {
        self.place.apply(self.bounds.center())
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.bounds.width(), self.bounds.height())
    }
}

#[derive(Clone, Debug)]
pub(super) struct LayerP {
    pub name: String,
    pub role: LayerRole,
}

/// A schedule of the drawing: rows of texts.
pub(super) type Rows = Vec<Vec<String>>;

#[derive(Clone, Debug, Default)]
pub(super) struct Sheet {
    /// Metres per drawing unit.
    pub mpu: f64,
    /// Drawing point at the sheet's origin.
    pub origin: Vec2,
    pub layers: Vec<LayerP>,
    pub sources: Vec<Handle>,
    pub lines: Vec<LineP>,
    pub arcs: Vec<ArcP>,
    /// Centre, radius.
    pub circles: Vec<(Vec2, f64, Tag)>,
    pub ellipses: Vec<(Ellipse, Tag)>,
    pub loops: Vec<LoopP>,
    pub wides: Vec<WideP>,
    pub texts: Vec<TextP>,
    pub symbols: Vec<Symbol>,
    pub tables: Vec<Rows>,
    pub notes: Vec<String>,
    /// Objects read and used as something the recogniser has no use for (images, 3D faces).
    pub skipped: BTreeMap<String, usize>,
    pub hidden: usize,
}

impl Sheet {
    pub fn role(&self, t: Tag) -> LayerRole {
        self.layers.get(t.layer as usize).map_or(LayerRole::Unknown, |l| l.role)
    }
    pub fn layer_name(&self, t: Tag) -> &str {
        self.layers.get(t.layer as usize).map_or("0", |l| l.name.as_str())
    }
    pub fn handle(&self, src: u32) -> Handle {
        self.sources.get(src as usize).copied().unwrap_or_default()
    }
    pub fn handles(&self, src: &[u32]) -> Vec<Handle> {
        let mut v: Vec<Handle> = src.iter().map(|s| self.handle(*s)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    /// Sheet metres to drawing units.
    pub fn out(&self, p: Vec2) -> Vec2 {
        let q = p / self.mpu + self.origin;
        Vec2::new(self.tidy(q.x), self.tidy(q.y))
    }

    /// A length in metres in drawing units.
    pub fn length(&self, v: f64) -> f64 {
        self.tidy(v / self.mpu)
    }

    /// A value in drawing units without the noise of the calculation in its last digits: rounded
    /// to a decimal place below a micron.
    fn tidy(&self, v: f64) -> f64 {
        let f = 10f64.powf((self.mpu * 1e10).log10().floor().clamp(0.0, 15.0));
        let r = (v * f).round();
        // Beyond 2^53 there is nothing left to round.
        if r.abs() < 9.0e15 { r / f } else { v }
    }

    /// Multiply every length by `k` (from drawing units to metres).
    fn scale(&mut self, k: f64) {
        for l in &mut self.lines {
            l.a = l.a * k;
            l.b = l.b * k;
        }
        for a in &mut self.arcs {
            a.c = a.c * k;
            a.r *= k;
        }
        for c in &mut self.circles {
            c.0 = c.0 * k;
            c.1 *= k;
        }
        let ell = |e: &mut Ellipse| {
            e.center = e.center * k;
            e.major = e.major * k;
        };
        self.ellipses.iter_mut().for_each(|e| ell(&mut e.0));
        for l in &mut self.loops {
            l.verts.iter_mut().for_each(|v| v.p = v.p * k);
        }
        for w in &mut self.wides {
            w.width *= k;
            w.seg = match &w.seg {
                Segment::Line(l) => Segment::Line(bidcad_geom::Line::new(l.a * k, l.b * k)),
                Segment::Arc { arc, ccw } => {
                    Segment::Arc { arc: bidcad_geom::Arc { center: arc.center * k, radius: arc.radius * k, ..*arc }, ccw: *ccw }
                }
            };
        }
        for t in &mut self.texts {
            t.p = t.p * k;
            t.h *= k;
        }
        for s in &mut self.symbols {
            for m in &mut s.marks {
                match m {
                    Mark::Line(a, b) => {
                        *a = *a * k;
                        *b = *b * k;
                    }
                    Mark::Arc(c, r, ..) | Mark::Circle(c, r) => {
                        *c = *c * k;
                        *r *= k;
                    }
                    Mark::Ellipse(e) => ell(e),
                    Mark::Loop(p) => p.iter_mut().for_each(|v| *v = *v * k),
                    Mark::Text(p, _) => *p = *p * k,
                }
            }
            s.bounds.min = s.bounds.min * k;
            s.bounds.max = s.bounds.max * k;
            s.place.e *= k;
            s.place.f *= k;
        }
        self.mpu = k;
    }
}

/// `*` any text, `?` any character, any case.
pub(super) fn matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().flat_map(char::to_lowercase).take(256).collect();
    let n: Vec<char> = name.chars().flat_map(char::to_lowercase).take(1024).collect();
    let (mut i, mut j, mut star, mut mark) = (0usize, 0usize, None, 0usize);
    while j < n.len() {
        match (p.get(i), n.get(j)) {
            (Some('*'), _) => {
                star = Some(i);
                mark = j;
                i += 1;
            }
            (Some(a), Some(b)) if *a == '?' || a == b => {
                i += 1;
                j += 1;
            }
            _ => match star {
                Some(s) => {
                    i = s + 1;
                    mark += 1;
                    j = mark;
                }
                None => return false,
            },
        }
    }
    p.iter().skip(i).all(|c| *c == '*')
}

/// Farthest a plan may lie from the origin, drawing units: national grids in millimetres fit, and
/// a double still resolves a hundredth of a millimetre there.
const MAX_COORDINATE: f64 = 1e11;
/// Most tables looked at for door and window sizes.
const MAX_TABLES: usize = 200;

/// The texts of a table's cells.
fn rows(t: &bidcad_doc::Table) -> Rows {
    t.cells.iter().take(500).map(|r| r.iter().take(50).map(|c| words::plain_mtext(&c.text)).collect()).collect()
}

/// Whether an object can say anything about the building. Dimensions, leaders, tolerances,
/// points, construction lines and masks do not, and 3D objects are what is made.
pub(super) fn readable(k: &EntityKind) -> bool {
    use EntityKind as K;
    matches!(
        k,
        K::Line(_)
            | K::Arc(_)
            | K::Polyline3d(_)
            | K::Region(_)
            | K::LwPolyline(_)
            | K::Circle(_)
            | K::Ellipse(_)
            | K::Spline(_)
            | K::Text(_)
            | K::MText(_)
            | K::Hatch(_)
            | K::Solid(_)
            | K::Trace(_)
            | K::MLine(_)
            | K::Insert(_)
            | K::Table(_)
            // Counted as not read.
            | K::Image(_)
            | K::Face3d(_)
            | K::Unknown(_)
            | K::Helix(_)
    )
}

/// [`super::same_plan`].
pub(super) fn same_plan(a: &Drawing, b: &Drawing) -> bool {
    if std::ptr::eq(a, b) {
        return true;
    }
    // The layers of the 3D objects come and go with them.
    let made = |l: &Layer| l.name.starts_with("3D-") && super::is_model_layer(&l.name);
    let layers = |d: &Drawing| d.layers.iter().filter(|l| !made(l)).map(|l| (l.name.clone(), l.visible())).collect::<Vec<_>>();
    layers(a) == layers(b)
        && crate::metres_per_unit(a) == crate::metres_per_unit(b)
        && a.hidden_objects == b.hidden_objects
        && a.blocks.len() == b.blocks.len()
        && a.blocks.iter().zip(&b.blocks).all(|((n, x), (m, y))| n == m && std::sync::Arc::ptr_eq(x, y))
        && same_objects(&a.model, &b.model, readable)
        && a.layouts.len() == b.layouts.len()
        && a.layouts.iter().zip(&b.layouts).all(|(x, y)| same_objects(&x.entities, &y.entities, |k| matches!(k, EntityKind::Table(_))))
}

/// Whether two stores have the same objects of some kinds in the same order. Only parts of them
/// that are not shared are looked at.
fn same_objects(a: &EntityStore, b: &EntityStore, of: fn(&EntityKind) -> bool) -> bool {
    if a.same_as(b) {
        return true;
    }
    let keys = |s: &EntityStore| s.chunk_slices().map(|c| c.0).collect::<BTreeSet<usize>>();
    let (in_a, in_b) = (keys(a), keys(b));
    let own = |s: &'_ EntityStore, other: &BTreeSet<usize>| -> Vec<std::sync::Arc<Entity>> {
        s.chunk_slices().filter(|c| !other.contains(&c.0)).flat_map(|c| c.1).filter(|e| of(&e.kind)).cloned().collect()
    };
    let (x, y) = (own(a, &in_b), own(b, &in_a));
    // Of what every object has, only this is looked at.
    let common = |p: &Entity, q: &Entity| p.common.layer == q.common.layer && p.common.visible == q.common.visible;
    let same = |p: &Entity, q: &Entity| p.handle == q.handle && common(p, q) && p.kind == q.kind;
    x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| std::sync::Arc::ptr_eq(p, q) || same(p, q))
}

struct Reader<'a> {
    d: &'a Drawing,
    sheet: Sheet,
    ids: HashMap<String, u32>,
    pieces: usize,
    full: bool,
    options: &'a PlanOptions,
    /// Lower-cased layer names that are off or frozen.
    layer_of: HashMap<String, &'a Layer>,
    /// Block definitions as symbols, in drawing units, keyed by name and scale.
    blocks: HashMap<(String, [u64; 2]), Option<(Vec<Mark>, Bounds2)>>,
    /// The references being expanded, from the outside in: a block is never opened in itself.
    open: Vec<String>,
}

/// Read the drawing's model space. Lengths come out in metres.
pub(super) fn read(d: &Drawing, options: &PlanOptions, work: &mut Work) -> Sheet {
    let mut r = Reader {
        d,
        sheet: Sheet { mpu: 1.0, ..Sheet::default() },
        ids: HashMap::new(),
        pieces: 0,
        full: false,
        options,
        layer_of: d.layers.iter().map(|l| (l.name.to_lowercase(), l)).collect(),
        blocks: HashMap::new(),
        open: Vec::new(),
    };
    let window = options.window.map(|[a, b]| Bounds2::new(a, b));
    // The middle of what is read becomes the origin, so that a plan drawn at survey coordinates
    // keeps full precision.
    let mut all = Bounds2::EMPTY;
    let mut chosen: Vec<&Entity> = Vec::new();
    for e in d.model.iter() {
        if options.only.as_ref().is_some_and(|s| !s.contains(&e.handle)) {
            continue;
        }
        if !readable(&e.kind) {
            continue;
        }
        let hidden = !e.common.visible || d.is_hidden_object(e.handle);
        // Known then and hidden now: the plan has not changed for that.
        let known = options.unseen.as_ref().is_some_and(|u| !u.objects.contains(&e.handle));
        if hidden && !known || !r.shown(&e.common.layer) {
            r.sheet.hidden += 1;
            continue;
        }
        let b = match &e.kind {
            // (A curve stays within its control points, and following it takes longer than reading
            // the rest of the plan.)
            EntityKind::Spline(s) if window.is_none() => Bounds2::from_points(s.control.iter().copied()),
            _ => bidcad_doc::entity_bounds(d, e, 0),
        };
        if !b.is_empty() && !(b.is_finite() && b.reach() < MAX_COORDINATE) {
            *r.sheet.skipped.entry("objects with coordinates out of range".into()).or_default() += 1;
            continue;
        }
        if window.is_some_and(|w| b.is_empty() || !w.contains_box(&b)) {
            continue;
        }
        if !b.is_empty() {
            all = all.union(&b);
        }
        chosen.push(e);
    }
    if !all.is_empty() && all.is_finite() {
        // A whole number keeps the coordinates of a tidy drawing tidy, and one that is a multiple
        // of the size of the plan stays the same when something is drawn at its edge: what was
        // not touched then comes out the same to the last digit.
        let c = all.center();
        let step = all.width().max(all.height()).max(1.0).log2().ceil().exp2();
        r.sheet.origin = Vec2::new((c.x / step).round() * step, (c.y / step).round() * step);
    }
    let to = Mat3::translate(-r.sheet.origin);
    for e in chosen {
        if r.full {
            break;
        }
        let src = r.source(e.handle);
        r.entity(e, &to, src, None, 0);
    }
    if r.full {
        r.sheet.notes.push(format!(
            "The drawing has more than {MAX_PIECES} lines, arcs and outlines; the rest was not read. Select just the plan, or a window around it."
        ));
    }
    let mut sheet = r.sheet;
    // Door and window schedules are often on a sheet of their own.
    for e in d.layouts.iter().flat_map(|l| l.entities.iter()) {
        if let EntityKind::Table(t) = &e.kind
            && sheet.tables.len() < MAX_TABLES
        {
            sheet.tables.push(rows(t));
        }
    }
    let k = unit(d, options, &mut sheet, all, work);
    sheet.scale(k);
    sheet
}

impl Reader<'_> {
    fn source(&mut self, h: Handle) -> u32 {
        self.sheet.sources.push(h);
        u32::try_from(self.sheet.sources.len() - 1).unwrap_or(u32::MAX)
    }

    fn shown(&self, layer: &str) -> bool {
        let name = layer.to_lowercase();
        let known = || self.options.unseen.as_ref().is_some_and(|u| !u.layers.contains(&name));
        self.options.hidden_layers || self.layer_of.get(&name).is_none_or(|l| l.visible()) || known()
    }

    fn layer(&mut self, name: &str) -> u32 {
        if let Some(i) = self.ids.get(name) {
            return *i;
        }
        let rule = self.options.layers.iter().find(|r| matches(&r.pattern, name));
        let role = rule.map_or_else(|| words::layer_role(name), |r| r.role);
        let i = u32::try_from(self.sheet.layers.len()).unwrap_or(u32::MAX);
        self.sheet.layers.push(LayerP { name: name.to_string(), role });
        self.ids.insert(name.to_string(), i);
        i
    }

    fn count(&mut self, n: usize) -> bool {
        self.pieces = self.pieces.saturating_add(n);
        if self.pieces > MAX_PIECES {
            self.full = true;
        }
        !self.full
    }

    fn segments(&mut self, segs: Vec<Segment>, tag: Tag, of_loop: Option<u32>) {
        for s in segs {
            if !self.count(1) {
                return;
            }
            match s {
                Segment::Line(l) if l.a.is_finite() && l.b.is_finite() => self.sheet.lines.push(LineP { a: l.a, b: l.b, tag, of_loop }),
                Segment::Arc { arc, .. } if arc.center.is_finite() && arc.radius.is_finite() && arc.radius > 0.0 => {
                    self.sheet.arcs.push(ArcP { c: arc.center, r: arc.radius, start: arc.start, sweep: arc.sweep(), tag });
                }
                _ => {}
            }
        }
    }

    /// One entity, transformed to the sheet. `on` is the layer of the block reference it is in.
    fn entity(&mut self, e: &Entity, m: &Mat3, src: u32, on: Option<&str>, depth: usize) {
        if self.full {
            return;
        }
        let own = e.common.layer.as_str();
        let name = if own == "0" { on.unwrap_or(own) } else { own };
        let tag = Tag { layer: self.layer(name), src };
        if self.sheet.role(tag) == LayerRole::Ignore {
            return;
        }
        let mut kind;
        let k = if *m == Mat3::default() {
            &e.kind
        } else {
            kind = e.kind.clone();
            if !matches!(kind, EntityKind::Insert(_)) {
                kind.transform(m);
            }
            &kind
        };
        match k {
            EntityKind::Line(_) | EntityKind::Arc(_) | EntityKind::Polyline3d(_) | EntityKind::Region(_) => {
                let segs = k.prims().into_iter().filter_map(|p| if let bidcad_doc::Prim::Seg(s) = p { Some(s) } else { None }).collect();
                self.segments(segs, tag, None);
            }
            EntityKind::LwPolyline(p) => {
                if p.vertices.len() > MAX_VERTICES || p.vertices.iter().any(|v| !v.p.is_finite() || !v.bulge.is_finite()) {
                    return;
                }
                let width = if p.const_width > 0.0 {
                    p.const_width
                } else {
                    let w: Vec<f64> = p.vertices.iter().map(|v| v.start_width.min(v.end_width)).filter(|w| *w > 0.0).collect();
                    if w.len() + 1 >= p.vertices.len() { w.iter().copied().fold(f64::INFINITY, f64::min) } else { 0.0 }
                };
                let pl = Polyline { vertices: p.vertices.clone(), closed: p.closed };
                if width.is_finite() && width > 0.0 {
                    for seg in pl.segments() {
                        if !self.count(1) {
                            return;
                        }
                        self.sheet.wides.push(WideP { seg, width, tag });
                    }
                    return;
                }
                // Drawn back to its start without the closed flag is closed all the same.
                let ends = p.vertices.first().zip(p.vertices.last()).map(|(a, b)| (a.p, b.p));
                let back = p.vertices.len() > 3 && ends.is_some_and(|(a, b)| a.dist(b) < 1e-6 * (1.0 + a.len()));
                self.outline(p.vertices.clone(), p.closed || back, tag, false);
            }
            EntityKind::Circle(c) if c.radius.is_finite() && c.radius > 0.0 && self.count(1) => {
                self.sheet.circles.push((c.center.xy(), c.radius, tag));
            }
            EntityKind::Ellipse(_) => {
                if let Some(bidcad_doc::Prim::Ellipse(el)) = k.prims().into_iter().next()
                    && self.count(1)
                {
                    self.sheet.ellipses.push((el, tag));
                }
            }
            EntityKind::Spline(s) => {
                let tol = 0.004 / rough_unit(self.d);
                let pts = s.tessellate(tol);
                if pts.len() <= MAX_VERTICES {
                    let verts = pts.into_iter().filter(|p| p.is_finite()).map(PolyVertex::new).collect::<Vec<_>>();
                    let closed = verts.len() > 3 && verts.first().zip(verts.last()).is_some_and(|(a, b)| a.p.dist(b.p) < tol);
                    self.outline(verts, closed, tag, false);
                }
            }
            EntityKind::Text(t) if self.count(1) => {
                let p = t.justify_point();
                self.sheet.texts.push(TextP { p, h: t.height.abs(), value: words::plain_mtext(&t.value), tag });
            }
            EntityKind::MText(t) if self.count(1) => {
                self.sheet.texts.push(TextP { p: t.insert.xy(), h: t.height.abs(), value: words::plain_mtext(&t.contents), tag });
            }
            EntityKind::Hatch(h) => {
                let n: usize = h.loops.iter().map(|l| l.vertices.len()).sum();
                if n <= MAX_VERTICES {
                    for l in &h.loops {
                        self.outline(l.vertices.clone(), true, tag, true);
                    }
                }
            }
            EntityKind::Solid(s) | EntityKind::Trace(s) => {
                let [a, b, c, e4] = s.corners;
                let mut v: Vec<PolyVertex> = [a, b, e4, c].iter().map(|p| PolyVertex::new(p.xy())).collect();
                v.dedup_by(|a, b| a.p.near(b.p, 1e-9));
                self.outline(v, true, tag, true);
            }
            EntityKind::MLine(ml) => {
                let off = ml.offsets();
                let (hi, lo) = off.iter().fold((f64::MIN, f64::MAX), |(h, l), o| (h.max(*o), l.min(*o)));
                let width = hi - lo;
                let pts = ml.points();
                let miters = ml.miters();
                if !(width.is_finite() && width > 0.0) || pts.len() > MAX_VERTICES || pts.len() != miters.len() {
                    return;
                }
                let mut verts: Vec<PolyVertex> = pts.iter().zip(&miters).map(|(p, q)| PolyVertex::new(*p + *q * ((hi + lo) / 2.0))).collect();
                if verts.iter().any(|v| !v.p.is_finite()) {
                    return;
                }
                if ml.closed
                    && let Some(f) = verts.first().copied()
                {
                    verts.push(f);
                }
                // Breaks cut in the multiline are its openings: keep them as gaps.
                for (i, w) in verts.windows(2).enumerate() {
                    let [a, b] = w else { continue };
                    let len = a.p.dist(b.p);
                    let cuts: Vec<(f64, f64)> = ml.vertices.get(i).map(|v| v.cuts.iter().map(|c| (c.start, c.end)).collect()).unwrap_or_default();
                    for (s, t) in keep(len, &cuts) {
                        if !self.count(1) {
                            return;
                        }
                        let seg = Segment::Line(bidcad_geom::Line::new(a.p.lerp(b.p, s / len), a.p.lerp(b.p, t / len)));
                        self.sheet.wides.push(WideP { seg, width, tag });
                    }
                }
            }
            EntityKind::Insert(ins) => self.insert(ins, m, tag, name.to_string(), depth),
            EntityKind::Table(t) => {
                if self.sheet.tables.len() < MAX_TABLES {
                    self.sheet.tables.push(rows(t));
                }
            }
            EntityKind::Image(_) | EntityKind::Face3d(_) | EntityKind::Unknown(_) | EntityKind::Helix(_) => {
                *self.sheet.skipped.entry(format!("{} objects", e.kind.type_name())).or_default() += 1;
            }
            // Dimensions, leaders, tolerances, points and masks say nothing about the building.
            _ => {}
        }
    }

    fn outline(&mut self, verts: Vec<PolyVertex>, closed: bool, tag: Tag, fill: bool) {
        if verts.len() < 2 || verts.iter().any(|v| !v.p.is_finite() || !v.bulge.is_finite()) {
            return;
        }
        let segs = Polyline { vertices: verts.clone(), closed }.segments();
        let id = if closed && (verts.len() > 2 || verts.iter().any(|v| v.bulge != 0.0)) && self.count(1) {
            self.sheet.loops.push(LoopP { verts, tag, fill });
            u32::try_from(self.sheet.loops.len() - 1).ok()
        } else {
            None
        };
        self.segments(segs, tag, id);
    }

    fn insert(&mut self, ins: &Insert, m: &Mat3, tag: Tag, layer: String, depth: usize) {
        let Some(block) = self.d.block(&ins.block).cloned() else {
            return;
        };
        if self.open.contains(&block.name) || depth >= MAX_DEPTH || !(ins.insert.is_finite() && ins.scale.is_finite() && ins.rotation.is_finite()) {
            return;
        }
        let whole = m.then_before(ins.transform(block.base.xy()));
        if !(whole.det().is_finite() && whole.det().abs() > 1e-18) {
            return;
        }
        if !self.count(1) {
            return;
        }
        let kind = words::block_kind(&block.name);
        if kind == Some("@ignore") {
            // Its texts still count: titles and room names are often in such blocks.
            self.block_texts(ins, m, &whole, tag);
            return;
        }
        let copies = u64::from(ins.cols.clamp(1, 200)) * u64::from(ins.rows.clamp(1, 200));
        for k in 0..copies.min(2000) {
            let (col, row) = (k % u64::from(ins.cols.clamp(1, 200)), k / u64::from(ins.cols.clamp(1, 200)));
            let step = Vec2::new(col as f64 * ins.col_spacing, row as f64 * ins.row_spacing).rotate(ins.rotation);
            if !step.is_finite() {
                continue;
            }
            let at = Mat3 { e: whole.e + m.apply_vec(step).x, f: whole.f + m.apply_vec(step).y, ..whole };
            // A reference that holds other references or walls is a container (a bound plan, a
            // whole flat): open it. One without a known name and larger than any furniture too.
            let holds = matches!(kind, None | Some("@kitchen")) && block.entities.iter().any(|e| matches!(e.kind, EntityKind::Insert(_)));
            if holds || block.xref_path.is_some() || self.is_container(&block, kind) {
                self.open.push(block.name.clone());
                for e in block.entities.iter() {
                    if !self.count(0) {
                        break;
                    }
                    if e.common.visible && self.shown(&e.common.layer) {
                        // Each part is an object of its own, known by the reference's handle.
                        let src = self.source(self.sheet.handle(tag.src));
                        self.entity(e, &at, src, Some(&layer), depth + 1);
                    }
                }
                self.open.pop();
                self.block_texts(ins, m, &at, tag);
                continue;
            }
            // Local metres: the block's geometry with its scale, without rotation or mirror.
            let (ux, uy) = (at.apply_vec(Vec2::new(1.0, 0.0)), at.apply_vec(Vec2::new(0.0, 1.0)));
            let (sx, sy) = (ux.len(), uy.len());
            if !(sx > 1e-12 && sy > 1e-12) || (ux.dot(uy) / (sx * sy)).abs() > 0.02 {
                // Sheared by nested scales: no longer a block with a front and a side.
                continue;
            }
            let flip = if at.is_mirroring() { -1.0 } else { 1.0 };
            let x = ux / sx;
            let y = x.perp() * flip;
            // The marks are measured from the block's base point, so the symbol sits where that lands.
            let o = at.apply(block.base.xy());
            let place = Mat3 { a: x.x, b: x.y, c: y.x, d: y.y, e: o.x, f: o.y };
            let key = (block.name.clone(), [sx.to_bits(), sy.to_bits()]);
            if !self.blocks.contains_key(&key) {
                let mut marks = Vec::new();
                self.marks(&block, &Mat3::scale(sx, sy), &mut marks, 0);
                let b = marks.iter().fold(Bounds2::EMPTY, |b, k| b.union(&k.bounds()));
                let v = (!b.is_empty() && b.is_finite()).then_some((marks, b));
                self.blocks.insert(key.clone(), v);
            }
            let Some(Some((marks, bounds))) = self.blocks.get(&key) else { continue };
            let (marks, bounds) = (marks.clone(), *bounds);
            if !self.count(1 + marks.len() / 8) {
                return;
            }
            let attribs = ins.attribs.iter().take(64).map(|a| (a.tag.clone(), words::plain_mtext(&a.text.value))).collect();
            self.sheet.symbols.push(Symbol { name: block.name.clone(), tag, attribs, marks, bounds, place, sources: vec![tag.src] });
        }
    }

    /// The attributes of a reference as texts of the sheet.
    fn block_texts(&mut self, ins: &Insert, m: &Mat3, whole: &Mat3, tag: Tag) {
        for a in ins.attribs.iter().take(256).filter(|a| !a.invisible) {
            if self.count(1) {
                let p = a.text.justify_point();
                // An attribute is stored where it is drawn, in the space of its reference.
                let p = m.apply(p);
                self.sheet.texts.push(TextP { p, h: a.text.height.abs(), value: words::plain_mtext(&a.text.value), tag });
            }
        }
        if let Some(b) = self.d.block(&ins.block).cloned() {
            for e in b.entities.iter().take(2000) {
                if matches!(e.kind, EntityKind::Text(_) | EntityKind::MText(_)) && e.common.visible {
                    self.entity(e, whole, tag.src, None, MAX_DEPTH);
                }
            }
        }
    }

    fn is_container(&self, block: &bidcad_doc::Block, kind: Option<&'static str>) -> bool {
        if kind.is_some() {
            return false;
        }
        let mut walls = 0usize;
        for e in block.entities.iter().take(20_000) {
            if words::layer_role(&e.common.layer) == LayerRole::Wall {
                walls += 1;
            }
        }
        if walls > 1 {
            return true;
        }
        let b = block.entities.iter().take(20_000).fold(Bounds2::EMPTY, |b, e| b.union(&bidcad_doc::entity_bounds(self.d, e, 1)));
        // Larger than a car: a group of things.
        let k = rough_unit(self.d);
        !b.is_empty() && b.width().min(b.height()) * k > 2.6
    }

    fn marks(&mut self, block: &bidcad_doc::Block, m: &Mat3, out: &mut Vec<Mark>, depth: usize) {
        if depth > MAX_DEPTH || self.open.contains(&block.name) || !self.count(1) {
            return;
        }
        self.open.push(block.name.clone());
        let m = m.then_before(Mat3::translate(if depth == 0 { -block.base.xy() } else { Vec2::ZERO }));
        for e in block.entities.iter() {
            if out.len() >= MAX_SYMBOL {
                break;
            }
            if !e.common.visible || !self.shown(&e.common.layer) {
                continue;
            }
            if let EntityKind::Insert(i) = &e.kind {
                if let Some(b) = self.d.block(&i.block).cloned() {
                    let t = m.then_before(i.transform(b.base.xy()));
                    if t.det().is_finite() && t.det().abs() > 1e-18 {
                        self.marks(&b, &t, out, depth + 1);
                    }
                }
                continue;
            }
            let mut k = e.kind.clone();
            k.transform(&m);
            match &k {
                EntityKind::Circle(c) if c.radius > 0.0 => out.push(Mark::Circle(c.center.xy(), c.radius)),
                EntityKind::LwPolyline(p) if p.vertices.len() <= MAX_VERTICES => {
                    let pl = Polyline { vertices: p.vertices.clone(), closed: p.closed };
                    let mut pts = pl.tessellate(pl.bounds().width().max(pl.bounds().height()) * 2e-3);
                    if pts.len() < 2 || pts.len() > MAX_VERTICES || pts.iter().any(|p| !p.is_finite()) {
                        continue;
                    }
                    let back = pts.len() > 3 && pts.first().zip(pts.last()).is_some_and(|(a, b)| a.near(*b, 1e-6 * (1.0 + a.len())));
                    if p.closed || back {
                        if back {
                            pts.pop();
                        }
                        out.push(Mark::Loop(pts));
                    } else {
                        for s in pl.segments() {
                            out.push(segment_mark(&s));
                        }
                    }
                }
                EntityKind::Ellipse(_) => {
                    if let Some(bidcad_doc::Prim::Ellipse(e)) = k.prims().into_iter().next() {
                        out.push(Mark::Ellipse(e));
                    }
                }
                EntityKind::Spline(s) => {
                    let b = s.control.iter().fold(Bounds2::EMPTY, |mut b, p| {
                        b.add(*p);
                        b
                    });
                    let pts = s.tessellate((b.width().max(b.height()) * 5e-3).max(1e-9));
                    for w in pts.windows(2).take(MAX_SYMBOL) {
                        if let [a, b] = w {
                            out.push(Mark::Line(*a, *b));
                        }
                    }
                }
                EntityKind::Text(t) => out.push(Mark::Text(t.justify_point(), words::plain_mtext(&t.value))),
                EntityKind::MText(t) => out.push(Mark::Text(t.insert.xy(), words::plain_mtext(&t.contents))),
                EntityKind::Solid(_) | EntityKind::Trace(_) => {
                    if let Some(bidcad_doc::Prim::Fill(p)) = k.prims().into_iter().next() {
                        out.push(Mark::Loop(p));
                    }
                }
                EntityKind::Line(_) | EntityKind::Arc(_) | EntityKind::Polyline3d(_) | EntityKind::MLine(_) | EntityKind::Region(_) => {
                    for p in k.prims() {
                        if let bidcad_doc::Prim::Seg(s) = p {
                            out.push(segment_mark(&s));
                        }
                    }
                }
                // Hatches repeat outlines that are drawn anyway.
                _ => {}
            }
        }
        self.open.pop();
        out.retain(|m| m.bounds().is_finite() || matches!(m, Mark::Text(p, _) if p.is_finite()));
    }
}

fn segment_mark(s: &Segment) -> Mark {
    match s {
        Segment::Line(l) => Mark::Line(l.a, l.b),
        Segment::Arc { arc, .. } => Mark::Arc(arc.center, arc.radius, arc.start, arc.sweep()),
    }
}

/// The parts of `0..len` outside the cuts.
fn keep(len: f64, cuts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut c: Vec<(f64, f64)> = cuts.iter().filter(|(a, b)| a.is_finite() && b.is_finite()).map(|(a, b)| (a.min(*b), a.max(*b))).collect();
    c.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut at = 0.0;
    for (a, b) in c {
        if a > at && a < len {
            out.push((at, a));
        }
        at = f64::max(at, b);
    }
    if len > at + 1e-12 {
        out.push((at, len));
    }
    out
}

/// Metres per unit before the plan is checked, for tolerances only.
fn rough_unit(d: &Drawing) -> f64 {
    crate::metres_per_unit(d).clamp(1e-6, 1e4)
}

/// Units a plan can be drawn in.
const UNITS: [(f64, &str); 5] = [(0.001, "millimetres"), (0.01, "centimetres"), (1.0, "metres"), (0.0254, "inches"), (0.3048, "feet")];

/// Metres per drawing unit: the drawing's, unless its doors or its size say it is wrong.
fn unit(d: &Drawing, options: &PlanOptions, s: &mut Sheet, all: Bounds2, work: &mut Work) -> f64 {
    if let Some(u) = options.metres_per_unit {
        return u;
    }
    let declared = crate::metres_per_unit(d);
    // Door leaves swing through a quarter circle of 0.6 to 1.25 m.
    let mut radii: Vec<f64> = Vec::new();
    let quarter = |w: f64| (1.3..=1.85).contains(&w);
    // On a layer that is not one of doors, only an arc with its leaf counts: a line of the same
    // length from its centre.
    let mut ends: Vec<(Vec2, f64)> = s.lines.iter().flat_map(|l| [(l.a, l.a.dist(l.b)), (l.b, l.a.dist(l.b))]).collect();
    ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut leaf = |c: Vec2, r: f64| {
        let near = 0.08 * r;
        let from = ends.partition_point(|e| e.0.x < c.x - near);
        ends.iter().skip(from).take_while(|e| e.0.x <= c.x + near && work.take(1)).any(|e| e.0.dist(c) <= near && (e.1 - r).abs() < 0.05 * r)
    };
    for a in s.arcs.iter().filter(|a| quarter(a.sweep)) {
        match s.role(a.tag) {
            LayerRole::Door => radii.push(a.r),
            LayerRole::Unknown | LayerRole::Wall if leaf(a.c, a.r) => radii.push(a.r),
            _ => {}
        }
    }
    for y in &s.symbols {
        let kind = words::block_kind(&y.name);
        let door = matches!(kind, Some("@door" | "@door2")) || s.role(y.tag) == LayerRole::Door;
        if !door && kind.is_some() {
            continue;
        }
        for m in &y.marks {
            let Mark::Arc(c, r, _, w) = m else { continue };
            let of = |a: Vec2, b: Vec2| a.dist(*c) <= 0.08 * r && (a.dist(b) - r).abs() < 0.05 * r;
            let leaf = || {
                y.marks.iter().any(|m| match m {
                    Mark::Line(a, b) => of(*a, *b) || of(*b, *a),
                    Mark::Loop(p) => super::poly::edges(p).any(|(a, b)| of(a, b) || of(b, a)),
                    _ => false,
                })
            };
            if quarter(*w) && work.take(1) && (door || leaf()) {
                radii.push(*r);
            }
        }
    }
    let doors = |u: f64| radii.iter().filter(|r| (0.58..=1.27).contains(&(*r * u))).count();
    let size = all.width().max(all.height());
    let fits = |u: f64| (3.0..=400.0).contains(&(size * u));
    let name = |u: f64| UNITS.iter().find(|(v, _)| (v / u - 1.0).abs() < 1e-6).map_or("another unit", |(_, n)| n);
    let best =
        UNITS.iter().map(|(u, _)| (doors(*u), *u)).max_by(|a, b| a.0.cmp(&b.0).then((b.1 - declared).abs().total_cmp(&(a.1 - declared).abs())));
    let wrong = |found: f64, why: &str| {
        format!(
            "The drawing's unit is {}, but {why} as if it were drawn in {}. The plan was read in {}; set the drawing's unit (INSUNITS) to it so that the model has its real size.",
            name(declared),
            name(found),
            name(found)
        )
    };
    if let Some((n, u)) = best
        && n >= 2
        && doors(declared) * 2 < n
        && fits(u)
    {
        s.notes.push(wrong(u, "its doors measure"));
        return u;
    }
    // The size of a site plan or of a machine part says nothing.
    let building = |t: Tag| matches!(s.role(t), LayerRole::Wall | LayerRole::Door | LayerRole::Window);
    let plan = s.lines.iter().any(|l| building(l.tag)) || s.wides.iter().any(|w| building(w.tag)) || s.symbols.iter().any(|y| building(y.tag));
    if plan && doors(declared) == 0 && !fits(declared) && !all.is_empty() {
        let mid = |u: f64| (size * u / 20.0).ln().abs();
        if let Some((u, _)) = UNITS.iter().filter(|(u, _)| fits(*u)).min_by(|a, b| mid(a.0).total_cmp(&mid(b.0))) {
            s.notes.push(wrong(*u, "its size is"));
            return *u;
        }
    }
    declared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_patterns() {
        assert!(matches("A-WALL*", "a-wall-full"));
        assert!(matches("*wall?", "A-WALL2"));
        assert!(!matches("wall", "A-WALL"));
        assert!(matches("*", ""));
        assert_eq!(keep(10.0, &[(2.0, 3.0), (2.5, 4.0)]), vec![(0.0, 2.0), (4.0, 10.0)]);
    }
}
