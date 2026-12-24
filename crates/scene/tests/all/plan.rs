//! Plans built in code, recognised, and compared with what was drawn.

use std::{collections::BTreeSet, sync::Arc as Shared};

use bidcad_doc::{
    Arc, Attrib, Block, Circle, Common, Drawing, Ellipse, EntityKind, Hatch, HatchLoop, Insert, Layer, Layout, Line, LwPolyline, MLine, MLineJust,
    MLineStyle, OpeningKind, Shape3d, Space, Table, TableCell, Text,
};
use bidcad_geom::{PolyVertex, Vec2, Vec3, shoelace};
use bidcad_scene::plan::{
    LayerRole, LayerRule, MAX_OBJECTS, MAX_WORK, PlanChoice, PlanObject, PlanOptions, PlanResult, RoofChoice, RoomKind, recognise, recognise_counted,
    same_plan,
};

pub(super) fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// Draws in metres into a drawing of any unit.
pub(super) struct Pen {
    pub(super) d: Drawing,
    /// Drawing units per metre.
    pub(super) k: f64,
    /// Everything is moved by this, in metres.
    pub(super) at: Vec2,
}

impl Pen {
    /// `insunits`: 1 inches, 2 feet, 4 millimetres, 6 metres.
    pub(super) fn new(insunits: i64) -> Pen {
        let mut d = Drawing::new_metric();
        d.header.set_i64("INSUNITS", insunits);
        let k = match insunits {
            1 => 1.0 / 0.0254,
            2 => 1.0 / 0.3048,
            4 => 1000.0,
            _ => 1.0,
        };
        Pen { d, k, at: Vec2::ZERO }
    }
    pub(super) fn p(&self, p: Vec2) -> Vec2 {
        (p + self.at) * self.k
    }
    pub(super) fn add(&mut self, layer: &str, kind: EntityKind) {
        if self.d.layer(layer).is_none() {
            self.d.layers.push(Layer::new(layer));
        }
        self.d.add(&Space::Model, Common { layer: layer.into(), ..Common::default() }, kind).unwrap();
    }
    pub(super) fn line(&mut self, layer: &str, a: Vec2, b: Vec2) {
        let kind = EntityKind::Line(Line { a: self.p(a).to3(0.0), b: self.p(b).to3(0.0) });
        self.add(layer, kind);
    }
    pub(super) fn poly(&mut self, layer: &str, pts: &[Vec2], closed: bool, width: f64) {
        let kind = poly(&pts.iter().map(|p| self.p(*p)).collect::<Vec<_>>(), closed, width * self.k);
        self.add(layer, kind);
    }
    pub(super) fn rect(&mut self, layer: &str, a: Vec2, b: Vec2) {
        self.poly(layer, &[a, v(b.x, a.y), b, v(a.x, b.y)], true, 0.0);
    }
    pub(super) fn arc(&mut self, layer: &str, c: Vec2, r: f64, start: f64, end: f64) {
        let kind = EntityKind::Arc(Arc { center: self.p(c).to3(0.0), radius: r * self.k, start, end });
        self.add(layer, kind);
    }
    pub(super) fn circle(&mut self, layer: &str, c: Vec2, r: f64) {
        let kind = EntityKind::Circle(Circle { center: self.p(c).to3(0.0), radius: r * self.k });
        self.add(layer, kind);
    }
    pub(super) fn text(&mut self, layer: &str, p: Vec2, h: f64, value: &str) {
        let t = text(self.p(p), h * self.k, value);
        self.add(layer, EntityKind::Text(t));
    }
    /// A block drawn in metres at its own origin.
    pub(super) fn block(&mut self, name: &str, parts: Vec<EntityKind>) {
        let mut b = Block::new(name);
        let k = self.k;
        for (i, e) in parts.into_iter().enumerate() {
            let e = match e {
                EntityKind::Line(l) => EntityKind::Line(Line { a: l.a * k, b: l.b * k }),
                EntityKind::Arc(a) => EntityKind::Arc(Arc { center: a.center * k, radius: a.radius * k, ..a }),
                EntityKind::Circle(c) => EntityKind::Circle(Circle { center: c.center * k, radius: c.radius * k }),
                EntityKind::LwPolyline(mut p) => {
                    p.vertices.iter_mut().for_each(|q| q.p = q.p * k);
                    EntityKind::LwPolyline(p)
                }
                e => e,
            };
            let common = Common { layer: "0".into(), ..Common::default() };
            let handle = bidcad_doc::Handle(0x900_000 + self.d.blocks.len() as u64 * 1000 + i as u64);
            b.entities.push(bidcad_doc::Entity { handle, common, kind: e });
        }
        self.d.blocks.insert(name.to_uppercase(), Shared::new(b));
    }
    pub(super) fn insert(&mut self, layer: &str, name: &str, at: Vec2, rotation: f64, scale: Vec2, attribs: &[(&str, &str)]) {
        let insert = self.p(at).to3(0.0);
        let attribs = attribs
            .iter()
            .map(|(tag, value)| Attrib {
                tag: (*tag).into(),
                text: text(insert.xy(), 0.1 * self.k, value),
                invisible: false,
                constant: false,
                prompt: String::new(),
                props: Default::default(),
                multiline: None,
                modes: Default::default(),
            })
            .collect();
        let kind = EntityKind::Insert(Insert {
            block: name.into(),
            insert,
            scale: Vec3::new(scale.x, scale.y, 1.0),
            rotation,
            attribs,
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        });
        self.add(layer, kind);
    }
    pub(super) fn run(&self) -> PlanResult {
        self.with(&PlanOptions::default())
    }
    pub(super) fn with(&self, o: &PlanOptions) -> PlanResult {
        let r = recognise(&self.d, o);
        check(&r);
        r
    }
}

pub(super) fn text(p: Vec2, height: f64, value: &str) -> Text {
    Text {
        insert: p.to3(0.0),
        align_pt: None,
        height,
        value: value.into(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: Default::default(),
        valign: Default::default(),
    }
}

pub(super) fn poly(pts: &[Vec2], closed: bool, width: f64) -> EntityKind {
    EntityKind::LwPolyline(LwPolyline {
        vertices: pts.iter().map(|p| PolyVertex::new(*p)).collect(),
        closed,
        const_width: width,
        elevation: 0.0,
        plinegen: false,
    })
}

pub(super) fn seg(a: Vec2, b: Vec2) -> EntityKind {
    EntityKind::Line(Line { a: a.to3(0.0), b: b.to3(0.0) })
}

pub(super) fn boxed(a: Vec2, b: Vec2) -> EntityKind {
    poly(&[a, v(b.x, a.y), b, v(a.x, b.y)], true, 0.0)
}

/// A wall in the world: its path in drawing units, thickness, and openings.
pub(super) struct Seen {
    pub(super) pts: Vec<Vec2>,
    pub(super) t: f64,
    pub(super) opens: Vec<SeenOpen>,
    arcs: bool,
}

pub(super) struct SeenOpen {
    pub(super) kind: OpeningKind,
    pub(super) a: Vec2,
    pub(super) b: Vec2,
    hinge: Vec2,
    /// Into the side the leaf swings to.
    swing: Vec2,
    sill: f64,
    head: f64,
    mark: String,
}

pub(super) fn at(o: &PlanObject, p: Vec2) -> Vec2 {
    o.model.placement.apply(p.to3(0.0)).xy()
}

/// Where a component stands and the direction of its front.
pub(super) fn stands(o: &PlanObject) -> (Vec2, Vec2) {
    (at(o, Vec2::ZERO), (at(o, Vec2::Y) - at(o, Vec2::ZERO)).normalized())
}

pub(super) fn walls(r: &PlanResult) -> Vec<Seen> {
    let mut out = Vec::new();
    for o in &r.objects {
        let Shape3d::Wall { path, closed, thickness, openings, .. } = &o.model.shape else { continue };
        if !o.model.name.starts_with("Wall") {
            continue;
        }
        let mut pts: Vec<Vec2> = path.iter().map(|p| at(o, p.p)).collect();
        if *closed {
            pts.push(pts[0]);
        }
        let on = |s: f64| {
            let mut left = s;
            for w in pts.windows(2) {
                let l = w[0].dist(w[1]);
                if left <= l + 1e-6 {
                    return (w[0].lerp(w[1], left / l), (w[1] - w[0]).normalized());
                }
                left -= l;
            }
            (*pts.last().unwrap(), Vec2::X)
        };
        let opens = openings
            .iter()
            .map(|q| {
                let ((a, u), (b, _)) = (on(q.offset), on(q.offset + q.width));
                SeenOpen {
                    kind: q.kind,
                    a,
                    b,
                    hinge: if q.hinge_end { b } else { a },
                    swing: if q.swing_right { -u.perp() } else { u.perp() },
                    sill: q.sill,
                    head: q.sill + q.height,
                    mark: q.mark.clone(),
                }
            })
            .collect();
        out.push(Seen { t: *thickness, opens, arcs: path.iter().any(|p| p.bulge != 0.0), pts });
    }
    out
}

pub(super) fn opens(r: &PlanResult) -> Vec<SeenOpen> {
    walls(r).into_iter().flat_map(|w| w.opens).collect()
}

pub(super) fn components<'a>(r: &'a PlanResult, id: &str) -> Vec<&'a PlanObject> {
    r.objects.iter().filter(|o| matches!(&o.model.shape, Shape3d::Component { id: i, .. } if i.starts_with(id))).collect()
}

/// What must hold for every result: finite numbers, openings inside their walls and in order.
pub(super) fn check(r: &PlanResult) {
    for o in &r.objects {
        assert!(o.model.placement.m.iter().flatten().all(|x| x.is_finite()), "{}", o.model.name);
        let text = format!("{:?}", o.model);
        assert!(!text.contains("NaN") && !text.contains(": inf") && !text.contains(": -inf"), "{text}");
        if let Shape3d::Wall { path, closed, thickness, height, openings, .. } = &o.model.shape {
            assert!(path.len() > 1 && *thickness > 0.0 && *height > 0.0);
            let mut length = 0.0;
            for i in 0..path.len() - usize::from(!closed) {
                let (a, b) = (path[i], path[(i + 1) % path.len()]);
                let chord = a.p.dist(b.p);
                assert!(chord > 0.0, "{} of {} has point {i} twice: {path:?}", o.model.name, o.model.placement.m[0][3]);
                let sweep = 4.0 * a.bulge.atan();
                length += if sweep.abs() < 1e-9 { chord } else { chord / (2.0 * (sweep / 2.0).sin().abs()) * sweep.abs() };
            }
            let eps = 1e-6 * length;
            let mut end = 0.0;
            for q in openings {
                assert!(
                    q.offset >= end - eps && q.width > 0.0 && q.height > 0.0 && q.sill >= 0.0,
                    "openings overlap or are out of order in {}",
                    o.model.name
                );
                end = q.offset + q.width;
                assert!(end <= length + eps, "an opening of {} ends at {end} beyond its {length}", o.model.name);
                assert!(q.sill + q.height <= height * (1.0 + 1e-9));
            }
        }
        assert!(o.level.is_none_or(|l| l < r.levels.len()));
        // Library components bring their own materials.
        let own = matches!(o.model.shape, Shape3d::Component { .. } | Shape3d::Light { .. } | Shape3d::Camera { .. });
        assert!(own || !o.model.material.is_empty(), "{} has no material", o.model.name);
    }
    assert!(r.scene.camera.is_none_or(|c| matches!(r.objects[c].model.shape, Shape3d::Camera { .. })));
}

pub(super) fn is_window(k: OpeningKind) -> bool {
    matches!(k, OpeningKind::Window | OpeningKind::SlidingWindow | OpeningKind::AwningWindow | OpeningKind::FixedWindow)
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

// ---- One room, drawn in every way -----------------------------------------------------------

/// Outer corners of a room 5 x 4 m inside with walls of 0.2 m, and its inner corners.
const OUT: [Vec2; 2] = [Vec2 { x: 0.0, y: 0.0 }, Vec2 { x: 5.4, y: 4.4 }];
const IN: [Vec2; 2] = [Vec2 { x: 0.2, y: 0.2 }, Vec2 { x: 5.2, y: 4.2 }];

fn one_room(name: &str, p: &Pen, gap: bool) {
    let r = p.run();
    let w = walls(&r);
    assert_eq!(r.report.rooms.len(), 1, "{name}: rooms {:?} {:?}", r.report.rooms, r.report);
    assert!(near(r.report.rooms[0].area, 20.0, 0.02), "{name}: {}", r.report.rooms[0].area);
    assert_eq!(w.len(), 4, "{name}: walls");
    for x in &w {
        assert!(near(x.t / p.k, 0.2, 1e-6), "{name}: thickness {}", x.t / p.k);
    }
    // Every corner of the outside is filled by the end of a wall.
    for c in [v(0.0, 0.0), v(5.4, 0.0), v(5.4, 4.4), v(0.0, 4.4)] {
        let hit = w.iter().any(|x| {
            let (a, b) = (x.pts[0], x.pts[1]);
            let u = (b - a).normalized();
            let q = p.p(c) - a;
            let (s, n) = (q.dot(u), q.cross(u));
            s > -1e-6 && s < a.dist(b) + 1e-6 && n.abs() < x.t / 2.0 + 1e-6
        });
        assert!(hit, "{name}: the corner {c:?} is open");
    }
    let o = opens(&r);
    assert_eq!(o.len(), usize::from(gap), "{name}: openings");
    if gap {
        assert_eq!(o[0].kind, OpeningKind::Hole);
        assert!(near(o[0].a.dist(o[0].b) / p.k, 1.0, 1e-3), "{name}");
    }
    assert!(!components(&r, "lamp.").is_empty());
    assert_eq!(r.objects.iter().filter(|o| o.model.name.starts_with("Floor Room")).count(), 1);
}

/// The four walls of the room as outlines; the south one in two parts round a gap of a metre.
fn parts(gap: bool) -> Vec<[Vec2; 2]> {
    let mut l = vec![[v(0.0, 4.2), v(5.4, 4.4)], [v(0.0, 0.2), v(0.2, 4.2)], [v(5.2, 0.2), v(5.4, 4.2)]];
    if gap {
        l.extend([[v(0.0, 0.0), v(2.0, 0.2)], [v(3.0, 0.0), v(5.4, 0.2)]]);
    } else {
        l.push([v(0.0, 0.0), v(5.4, 0.2)]);
    }
    l
}

#[test]
fn a_room_in_every_wall_style() {
    for gap in [false, true] {
        // Both faces as lines, corners closed, jambs drawn.
        let mut p = Pen::new(4);
        for (a, b) in [(OUT[0], OUT[1]), (IN[0], IN[1])] {
            if gap {
                p.poly("WALLS", &[v(3.0, a.y), v(b.x, a.y), b, v(a.x, b.y), a, v(2.0, a.y)], false, 0.0);
            } else {
                p.rect("WALLS", a, b);
            }
        }
        if gap {
            p.line("WALLS", v(2.0, 0.0), v(2.0, 0.2));
            p.line("WALLS", v(3.0, 0.0), v(3.0, 0.2));
        }
        one_room("faces", &p, gap);

        // One outline round all the walls (with a gap it is a single ring).
        if gap {
            let mut p = Pen::new(6);
            let ring = [
                v(3.0, 0.0),
                v(5.4, 0.0),
                v(5.4, 4.4),
                v(0.0, 4.4),
                v(0.0, 0.0),
                v(2.0, 0.0),
                v(2.0, 0.2),
                v(0.2, 0.2),
                v(0.2, 4.2),
                v(5.2, 4.2),
                v(5.2, 0.2),
                v(3.0, 0.2),
            ];
            p.poly("Muros", &ring, true, 0.0);
            one_room("one outline", &p, gap);
        }

        // Separate rectangles, and the same as solid fills.
        let mut p = Pen::new(1);
        parts(gap).iter().for_each(|[a, b]| p.rect("A-WALL", *a, *b));
        one_room("rectangles", &p, gap);
        let mut p = Pen::new(4);
        for [a, b] in parts(gap) {
            let vertices = [a, v(b.x, a.y), b, v(a.x, b.y)].iter().map(|q| PolyVertex::new(p.p(*q))).collect();
            let loops = vec![HatchLoop { vertices, outer: true, sources: Vec::new() }];
            let h = Hatch {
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
            };
            p.add("WAND", EntityKind::Hatch(h));
        }
        one_room("fills", &p, gap);

        // Along the axis: wide polylines, multilines, single lines with the thickness in the name.
        let axis = [v(3.0, 0.1), v(5.3, 0.1), v(5.3, 4.3), v(0.1, 4.3), v(0.1, 0.1), v(2.0, 0.1)];
        let (pts, closed) = if gap { (&axis[..], false) } else { (&axis[1..5], true) };
        let mut p = Pen::new(4);
        p.poly("WALLS", pts, closed, 0.2);
        one_room("wide", &p, gap);
        let mut p = Pen::new(4);
        let style = MLineStyle::default();
        let world: Vec<Vec2> = pts.iter().map(|q| p.p(*q)).collect();
        let kind = EntityKind::MLine(MLine::new(&style, &world, closed, MLineJust::Zero, 200.0));
        p.add("WALLS", kind);
        one_room("multiline", &p, gap);
        let mut p = Pen::new(4);
        p.poly("WALL-200", pts, closed, 0.0);
        one_room("centre line", &p, gap);
    }
}

// ---- A house ---------------------------------------------------------------------------------

/// Pseudo-random numbers in 0..1.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `horizontal`, wall axis, from, to, hinge at the start, swings to the positive side.
const DOORS: [(bool, f64, f64, f64, bool, bool); 6] = [
    (true, 4.6, 1.0, 1.9, true, true),
    (true, 4.6, 5.0, 5.9, false, true),
    (true, 4.6, 9.0, 9.9, true, true),
    (true, 3.4, 7.0, 7.9, false, false),
    (true, 3.4, 10.0, 10.8, true, false),
    (false, 0.0, 3.55, 4.45, true, true),
];
/// On horizontal walls: axis, from, to.
const WINDOWS: [(f64, f64, f64); 6] = [(8.0, 1.0, 3.0), (8.0, 5.0, 7.0), (8.0, 9.0, 11.0), (0.0, 1.4, 4.6), (0.0, 7.0, 8.4), (0.0, 10.4, 11.0)];
const PASSAGE: (f64, f64, f64) = (3.4, 2.0, 3.2);

/// Three bedrooms over a hall, living room, kitchen and bathroom under it, 12 x 8 m between axes.
/// Walls are pairs of face lines broken at the openings and the junctions.
fn house(p: &mut Pen, sloppy: Option<u64>, names: [&str; 7]) {
    let mut dice = Dice(sloppy.unwrap_or(1) | 1);
    let mut face = |p: &mut Pen, horizontal: bool, at: f64, from: f64, to: f64, cuts: &[(f64, f64)]| {
        let mut cuts = cuts.to_vec();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut s = from;
        for (a, b) in cuts.into_iter().chain([(to, to)]) {
            if a - s > 0.01 {
                let mut spans = vec![(s, a)];
                if sloppy.is_some() {
                    if a - s > 1.0 {
                        // Split, with a gap or an overlap.
                        let m = s + (a - s) * (0.3 + 0.4 * dice.next());
                        let e = 0.005 * (2.0 * dice.next() - 1.0);
                        spans = vec![(s, m), (m + e, a)];
                    }
                    if dice.next() < 0.3 {
                        spans.push(spans[0]);
                    }
                }
                for (a, b) in spans {
                    let mut j = || if sloppy.is_some() { 0.004 * (2.0 * dice.next() - 1.0) } else { 0.0 };
                    let (a, b, n) = (a + j(), b + j(), at + 0.4 * j());
                    let q = |s: f64| if horizontal { v(s, n) } else { v(n, s) };
                    p.line("A-WALL", q(a), q(b));
                }
            }
            s = b;
        }
    };
    let on = |horizontal: bool, at: f64| -> Vec<(f64, f64)> {
        let mut l: Vec<(f64, f64)> = DOORS.iter().filter(|d| d.0 == horizontal && d.1 == at).map(|d| (d.2, d.3)).collect();
        if horizontal {
            l.extend(WINDOWS.iter().filter(|w| w.0 == at).map(|w| (w.1, w.2)));
            if PASSAGE.0 == at {
                l.push((PASSAGE.1, PASSAGE.2));
            }
        }
        l
    };
    // Outside, then inside faces with the stubs of the partitions left open.
    let stub = |c: f64| (c - 0.05, c + 0.05);
    face(p, true, -0.1, -0.1, 12.1, &on(true, 0.0));
    face(p, true, 8.1, -0.1, 12.1, &on(true, 8.0));
    face(p, false, -0.1, -0.1, 8.1, &on(false, 0.0));
    face(p, false, 12.1, -0.1, 8.1, &[]);
    let with = |mut a: Vec<(f64, f64)>, b: &[(f64, f64)]| {
        a.extend_from_slice(b);
        a
    };
    face(p, true, 0.1, 0.1, 11.9, &with(on(true, 0.0), &[stub(6.0), stub(9.5)]));
    face(p, true, 7.9, 0.1, 11.9, &with(on(true, 8.0), &[stub(4.0), stub(8.0)]));
    face(p, false, 0.1, 0.1, 7.9, &with(on(false, 0.0), &[stub(3.4), stub(4.6)]));
    face(p, false, 11.9, 0.1, 7.9, &[stub(3.4), stub(4.6)]);
    face(p, true, 3.35, 0.1, 11.9, &with(on(true, 3.4), &[stub(6.0), stub(9.5)]));
    face(p, true, 3.45, 0.1, 11.9, &on(true, 3.4));
    face(p, true, 4.55, 0.1, 11.9, &on(true, 4.6));
    face(p, true, 4.65, 0.1, 11.9, &with(on(true, 4.6), &[stub(4.0), stub(8.0)]));
    for (x, y0, y1) in [(6.0, 0.1, 3.35), (9.5, 0.1, 3.35), (4.0, 4.65, 7.9), (8.0, 4.65, 7.9)] {
        face(p, false, x - 0.05, y0, y1, &[]);
        face(p, false, x + 0.05, y0, y1, &[]);
    }
    // Blocks: a door a metre wide, hinge at its origin, closed along +X, open along +Y.
    let quarter = std::f64::consts::FRAC_PI_2;
    p.block("DOOR", vec![seg(v(0.0, 0.0), v(0.0, 1.0)), EntityKind::Arc(Arc { center: Vec3::ZERO, radius: 1.0, start: 0.0, end: quarter })]);
    p.block("WINDOW", vec![boxed(v(0.0, -0.1), v(1.0, 0.1)), seg(v(0.0, 0.0), v(1.0, 0.0))]);
    for (horizontal, c, a, b, first, positive) in DOORS {
        let w = b - a;
        let t = if c == 0.0 { 0.1 } else { 0.05 };
        let (hinge, along) = if first { (a, 1.0) } else { (b, -1.0) };
        let side = if positive { 1.0 } else { -1.0 };
        let c = c + side * t;
        if horizontal {
            p.insert("A-DOOR", "DOOR", v(hinge, c), 0.0, v(along * w, side * w), &[]);
        } else {
            // Turned a quarter: +X becomes up and +Y left.
            p.insert("A-DOOR", "DOOR", v(c, hinge), quarter, v(along * w, -side * w), &[]);
        }
    }
    for (y, a, b) in WINDOWS {
        p.insert("A-GLAZ", "WINDOW", v(a, y), 0.0, v(b - a, 1.0), &[("MARK", if b - a > 2.5 { "W2" } else { "W1" })]);
    }
    for (at, name) in [v(2.0, 6.0), v(6.0, 6.0), v(10.0, 6.0), v(6.5, 4.0), v(3.0, 1.5), v(7.8, 1.8), v(10.6, 1.6)].into_iter().zip(names) {
        p.text("A-ROOM", at, 0.2, name);
    }
}

const ENGLISH: [&str; 7] = ["Bedroom 1", "Bedroom 2", "Bedroom 3", "Hall", "Living room", "Kitchen", "Bathroom"];
/// Clear areas in the same order.
const AREAS: [f64; 7] = [3.85 * 3.25, 3.9 * 3.25, 3.85 * 3.25, 11.8 * 1.1, 5.85 * 3.25, 3.4 * 3.25, 2.35 * 3.25];

fn is_the_house(p: &Pen, r: &PlanResult, names: [&str; 7], kinds: [RoomKind; 7], tol: f64) {
    assert_eq!(r.report.rooms.len(), 7, "{:#?}", r.report);
    for ((name, area), kind) in names.iter().zip(AREAS).zip(kinds) {
        let room = r.report.rooms.iter().find(|x| x.name == *name).unwrap_or_else(|| panic!("no {name}: {:?}", r.report.rooms));
        assert!(near(room.area, area, tol * area), "{name}: {} for {area}", room.area);
        assert_eq!(room.kind, kind, "{name}");
    }
    let w = walls(r);
    assert_eq!(w.len(), 10, "4 outer walls, 2 along the hall, 4 partitions");
    let o = opens(r);
    let of = |k: OpeningKind| o.iter().filter(|x| x.kind == k).count();
    assert_eq!((of(OpeningKind::Door), o.iter().filter(|x| is_window(x.kind)).count(), of(OpeningKind::Hole)), (6, 6, 1));
    let place = if tol > 0.01 { 0.012 } else { 1e-6 };
    let find = |a: Vec2, b: Vec2| {
        let (a, b) = (p.p(a), p.p(b));
        let e = place * p.k;
        o.iter().find(|x| x.a.dist(a) < e && x.b.dist(b) < e || x.a.dist(b) < e && x.b.dist(a) < e)
    };
    for (horizontal, c, a, b, first, positive) in DOORS {
        let q = |s: f64| if horizontal { v(s, c) } else { v(c, s) };
        let x = find(q(a), q(b)).unwrap_or_else(|| panic!("no door at {c} {a}..{b}"));
        assert!(x.hinge.dist(p.p(q(if first { a } else { b }))) < 0.02 * p.k, "hinge of {c} {a}..{b}");
        let side = if positive { 1.0 } else { -1.0 };
        assert!(x.swing.dot(if horizontal { Vec2::Y } else { Vec2::X }) * side > 0.99, "swing of {c} {a}..{b}");
        assert!(near(x.head / p.k, 2.1, 1e-9) && x.sill == 0.0);
    }
    for (c, a, b) in WINDOWS {
        let x = find(v(a, c), v(b, c)).unwrap_or_else(|| panic!("no window at {c} {a}..{b}"));
        assert!(is_window(x.kind));
        assert_eq!(x.mark, if b - a > 2.5 { "W2" } else { "W1" });
        // The bathroom's is a high one, the wide one a picture window.
        let sill = if b - a < 0.7 {
            1.5
        } else if b - a > 2.5 {
            0.3
        } else {
            0.9
        };
        assert!(near(x.sill / p.k, sill, 1e-9), "sill of {c} {a}..{b}: {}", x.sill / p.k);
    }
    assert_eq!(find(v(PASSAGE.1, PASSAGE.0), v(PASSAGE.2, PASSAGE.0)).unwrap().kind, OpeningKind::Hole);
    assert!(r.report.left_out.is_empty(), "{:?}", r.report.left_out);
    assert!(r.report.warnings.is_empty(), "{:?}", r.report.warnings);
    assert_eq!(r.report.counts.get("doors"), Some(&6));
}

const KINDS: [RoomKind; 7] =
    [RoomKind::Bedroom, RoomKind::Bedroom, RoomKind::Bedroom, RoomKind::Hall, RoomKind::Living, RoomKind::Kitchen, RoomKind::Bathroom];

#[test]
fn a_house_in_four_units() {
    for unit in [4, 1, 2, 6] {
        let mut p = Pen::new(unit);
        house(&mut p, None, ENGLISH);
        let r = p.run();
        is_the_house(&p, &r, ENGLISH, KINDS, 1e-6);
        assert!(near(r.report.metres_per_unit * p.k, 1.0, 1e-9));
        // Two cameras outside (the glass is on the sides away from the door) and one in each main room, inside its room.
        let cameras: Vec<&PlanObject> = r.objects.iter().filter(|o| matches!(o.model.shape, Shape3d::Camera { .. })).collect();
        let names: Vec<&str> = cameras.iter().map(|c| c.model.name.as_str()).collect();
        assert_eq!((names.len(), names[0], names[1]), (8, "Camera exterior", "Camera garden"), "{names:?}");
        for c in cameras.iter().skip(2) {
            let e = at(c, Vec2::ZERO) / p.k;
            assert!(e.x > 0.25 && e.x < 11.75 && e.y > 0.25 && e.y < 7.75, "{e:?}");
            assert!((1.19..=1.61).contains(&(c.model.origin().z / p.k)));
            assert!(view(&r, &c.model.name, p.k).1.z.abs() < 1e-9, "verticals stay vertical");
        }
        let e = at(cameras[0], Vec2::ZERO) / p.k;
        assert!(e.x < -2.0, "the entrance is in the west wall: {e:?}");
    }
}

#[test]
fn a_house_drawn_carelessly() {
    for seed in 1..=12u64 {
        let mut p = Pen::new(if seed % 2 == 0 { 4 } else { 1 });
        house(&mut p, Some(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)), ENGLISH);
        is_the_house(&p, &p.run(), ENGLISH, KINDS, 0.02);
    }
}

#[test]
fn a_house_with_foreign_names_far_from_the_origin() {
    let names = ["DORMITORIO 1", "CHAMBRE 2", "Schlafzimmer", "PASILLO", "SALA DE ESTAR", "COZINHA", "BAÑO"];
    let mut p = Pen::new(4);
    p.at = v(512_000.0, 4_128_000.0);
    house(&mut p, None, names);
    is_the_house(&p, &p.run(), names, KINDS, 1e-4);
}

#[test]
fn a_wrong_unit_is_noticed_by_the_doors() {
    // Drawn in metres in a drawing that says inches.
    let mut p = Pen::new(6);
    house(&mut p, None, ENGLISH);
    p.d.header.set_i64("INSUNITS", 1);
    let r = p.run();
    assert!(near(r.report.metres_per_unit, 1.0, 1e-9));
    assert!(r.report.warnings.iter().any(|w| w.contains("inches") && w.contains("metres")), "{:?}", r.report.warnings);
    assert_eq!(r.report.rooms.len(), 7);
}

#[test]
fn a_machine_part_is_not_taken_for_a_plan() {
    let mut p = Pen::new(4);
    // A plate of 200 x 120 mm with rounded corners and holes: the arcs are not doors.
    for (x, y, turn) in [(0.02, 0.02, 2.0), (0.18, 0.02, 3.0), (0.18, 0.1, 0.0), (0.02, 0.1, 1.0)] {
        let start = turn * std::f64::consts::FRAC_PI_2;
        p.arc("PART", v(x, y), 0.02, start, start + std::f64::consts::FRAC_PI_2);
        p.circle("PART", v(x, y), 0.005);
    }
    for (a, b) in [(v(0.02, 0.0), v(0.18, 0.0)), (v(0.02, 0.12), v(0.18, 0.12)), (v(0.0, 0.02), v(0.0, 0.1)), (v(0.2, 0.02), v(0.2, 0.1))] {
        p.line("PART", a, b);
    }
    let r = p.run();
    assert_eq!(r.report.metres_per_unit, 0.001);
    assert!(r.objects.is_empty());
    assert_eq!(r.report.warnings.len(), 1, "{:?}", r.report.warnings);
}

#[test]
fn walls_on_a_layer_without_a_telling_name() {
    let mut p = Pen::new(4);
    house(&mut p, None, ENGLISH);
    let layer = p.d.layers.iter_mut().find(|l| l.name == "A-WALL").unwrap();
    layer.name = "CAPA7".into();
    let handles: Vec<_> = p.d.model.iter().filter(|e| e.common.layer == "A-WALL").map(|e| e.handle).collect();
    for h in handles {
        p.d.modify_entity(h, |e| e.common.layer = "CAPA7".into()).unwrap();
    }
    let r = p.run();
    is_the_house(&p, &r, ENGLISH, KINDS, 1e-6);
    assert!(r.report.assumptions.iter().any(|a| a.contains("CAPA7")));
    // A rule of the caller makes it certain.
    let o = PlanOptions { layers: vec![LayerRule { pattern: "capa*".into(), role: LayerRole::Wall }], ..PlanOptions::default() };
    let r = p.with(&o);
    is_the_house(&p, &r, ENGLISH, KINDS, 1e-6);
    assert!(!r.report.assumptions.iter().any(|a| a.contains("CAPA7")));
}

// ---- Shapes of walls -------------------------------------------------------------------------

/// The inner face of a wall is broken where a partition met it that is not drawn, or is said to be
/// none. No one goes through seven centimetres: the wall goes on, and its end is not taken for a
/// passage over the rest of itself.
#[test]
fn a_broken_face_is_no_gap_in_the_wall() {
    for (from, to) in [(1.0, 1.07), (2.4, 2.65), (3.9, 4.25)] {
        let mut p = Pen::new(4);
        p.poly("WALL", &[v(-0.3, -0.3), v(5.3, -0.3), v(5.3, 4.3), v(-0.3, 4.3)], true, 0.0);
        p.poly("WALL", &[v(to, 4.0), v(5.0, 4.0), v(5.0, 0.0), v(0.0, 0.0), v(0.0, 4.0), v(from, 4.0)], false, 0.0);
        let r = p.run();
        let long: f64 = walls(&r).iter().flat_map(|w| w.pts.windows(2).map(|q| q[0].dist(q[1])).collect::<Vec<_>>()).sum();
        assert!((long / p.k - 2.0 * (5.3 + 4.3)).abs() < 0.35, "{from}: {}", long / p.k);
        assert!(walls(&r).iter().all(|w| w.opens.is_empty()), "{from}: {:?}", r.report.counts);
        assert_eq!(r.report.rooms.len(), 1, "{from}");
    }
}

#[test]
fn diagonal_walls() {
    // A square room of 4 m turned by 30 degrees, faces and a window.
    let mut p = Pen::new(4);
    let turn = |x: f64, y: f64| v(x, y).rotate(30f64.to_radians()) + v(3.0, 1.0);
    let ring = |a: f64, b: f64| [turn(a, a), turn(b, a), turn(b, b), turn(a, b)];
    p.poly("WALL", &ring(-0.2, 4.2), true, 0.0);
    p.poly("WALL", &ring(0.0, 4.0), true, 0.0);
    for y in [-0.2, -0.1, 0.0] {
        p.line("WINDOW", turn(1.0, y), turn(2.5, y));
    }
    let r = p.run();
    assert_eq!(walls(&r).len(), 4);
    assert!(near(r.report.rooms[0].area, 16.0, 1e-6));
    let o = opens(&r);
    assert!(o.len() == 1 && is_window(o[0].kind));
    assert!(near(o[0].a.dist(o[0].b), 1500.0, 1e-3));
}

#[test]
fn a_room_with_a_bay_and_a_corner_cut_off() {
    // Not square corners: the walls join by mitres in one path.
    let mut p = Pen::new(6);
    let out = [v(0.0, 0.0), v(6.0, 0.0), v(6.0, 3.0), v(4.0, 5.0), v(0.0, 5.0)];
    p.poly("WALL", &out, true, 0.0);
    let t = 0.25;
    let k = t * (std::f64::consts::FRAC_PI_8).tan();
    let inner = [v(t, t), v(6.0 - t, t), v(6.0 - t, 3.0 - k), v(4.0 - k, 5.0 - t), v(t, 5.0 - t)];
    p.poly("WALL", &inner, true, 0.0);
    let r = p.run();
    assert_eq!(r.report.rooms.len(), 1);
    assert!(near(r.report.rooms[0].area, shoelace(&inner).abs(), 1e-6), "{}", r.report.rooms[0].area);
}

#[test]
fn curved_walls() {
    // A half round end: straight walls 4 m, then a half circle of 2 m inside.
    let mut p = Pen::new(4);
    let half = std::f64::consts::FRAC_PI_2;
    for (r, x) in [(2.0, 0.2), (2.2, 0.0)] {
        p.line("WALL", v(4.0, 2.2 - r), v(x, 2.2 - r));
        p.line("WALL", v(4.0, 2.2 + r), v(x, 2.2 + r));
        p.line("WALL", v(x, 2.2 - r), v(x, 2.2 + r));
        p.arc("WALL", v(4.0, 2.2), r, -half, half);
    }
    let r = p.run();
    assert_eq!(r.report.rooms.len(), 1, "{:?}", r.report);
    let area = 3.8 * 4.0 + std::f64::consts::PI * 2.0;
    assert!(near(r.report.rooms[0].area, area, 0.02), "{} for {area}", r.report.rooms[0].area);
    assert!(walls(&r).iter().any(|w| w.arcs));
}

// ---- Two storeys -----------------------------------------------------------------------------

#[test]
fn two_storeys_side_by_side() {
    let mut p = Pen::new(4);
    // The upper one is drawn first and to the left.
    house(&mut p, None, ENGLISH);
    p.text("NOTES", v(4.0, -2.0), 0.3, "LEVEL 2");
    p.at = v(20.0, 0.0);
    house(&mut p, None, ENGLISH);
    p.text("NOTES", v(4.0, -2.0), 0.3, "GROUND FLOOR");
    // A stair in the living room: 16 lines, up to the east.
    for i in 0..16 {
        let x = 0.6 + 0.27 * f64::from(i);
        p.line("A-STAIR", v(x, 0.4), v(x, 1.4));
    }
    p.text("A-STAIR", v(0.45, 0.9), 0.15, "UP");
    let r = p.run();
    assert_eq!(r.levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), vec!["GROUND FLOOR", "LEVEL 2"]);
    assert!(near(r.levels[1].elevation, 2950.0, 1e-6) && r.levels[0].elevation == 0.0);
    assert_eq!(r.report.rooms.len(), 14);
    assert_eq!(r.report.plans.len(), 2);
    // The upper storey was moved over the lower one.
    let moved = r.report.plans.iter().find(|p| p.title == "LEVEL 2").unwrap().moved;
    assert!(moved.near(v(20_000.0, 0.0), 1.0), "{moved:?}");
    let of = |l: usize| {
        let mut w: Vec<(i64, i64)> = r
            .objects
            .iter()
            .filter(|o| o.level == Some(l) && o.model.name.starts_with("Wall"))
            .map(|o| (at(o, Vec2::ZERO).x.round() as i64, at(o, Vec2::ZERO).y.round() as i64))
            .collect();
        w.sort_unstable();
        w
    };
    assert_eq!((of(0).len(), of(0)), (10, of(1)));
    let stair = r.objects.iter().find(|o| matches!(o.model.shape, Shape3d::Stair { .. })).unwrap();
    let (foot, up) = stands(stair);
    assert!(up.near(Vec2::X, 1e-9) && foot.near(v(20_600.0, 1400.0), 1e-3), "{foot:?} {up:?}");
    let Shape3d::Stair { height, .. } = stair.model.shape else { panic!() };
    assert!(near(height, 2950.0, 1e-6));
    // It has a hole in the floor above it.
    let holes = r
        .objects
        .iter()
        .filter(|o| o.level == Some(1))
        .filter(|o| matches!(&o.model.shape, Shape3d::Slab { profile, .. } if !profile.holes.is_empty()))
        .count();
    assert!(holes >= 1, "no hole for the stair");
    // Only one of them.
    let ground = r.report.plans.iter().position(|p| p.title == "GROUND FLOOR").unwrap();
    let r = p.with(&PlanOptions { plans: PlanChoice::Pick(vec![ground]), ..PlanOptions::default() });
    assert_eq!((r.levels.len(), r.report.rooms.len()), (1, 7));
    // By where they are, in the order that is asked for; an area without a plan is no storey.
    let area = |x: f64| [v(x - 500.0, -400.0), v(x + 12_000.0, 8_500.0)];
    let r = p.with(&PlanOptions { plans: PlanChoice::Areas(vec![area(0.0), area(60_000.0), area(20_000.0)]), ..PlanOptions::default() });
    assert_eq!(r.levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), vec!["LEVEL 2", "GROUND FLOOR"]);
    let odd = [v(f64::NAN, 0.0), v(f64::INFINITY, 1.0)];
    assert!(p.with(&PlanOptions { plans: PlanChoice::Areas(vec![odd]), ..PlanOptions::default() }).levels.len() < 2);
    // Or a window round it.
    let r = p.with(&PlanOptions { window: Some([v(18_000.0, -3_000.0), v(34_000.0, 10_000.0)]), ..PlanOptions::default() });
    assert_eq!((r.levels.len(), r.report.rooms.len()), (1, 7));
}

#[test]
fn the_storey_height_comes_from_the_levels() {
    let mut p = Pen::new(4);
    for (i, (title, level, x)) in [("GROUND FLOOR", "+0.00", 0.0), ("LEVEL 2", "+3.20", 20.0)].into_iter().enumerate() {
        p.at = v(x, 0.0);
        house(&mut p, None, ENGLISH);
        p.text("NOTES", v(4.0, -2.0), 0.3, title);
        p.text("NOTES", v(2.0, 1.8), 0.15, level);
        // The same stair on both: on the upper plan it is the one that arrives.
        for k in 0..16 {
            let x = 0.6 + 0.27 * f64::from(k);
            p.line("A-STAIR", v(x, 0.4), v(x, 1.4));
        }
        p.text("A-STAIR", v(0.45, 0.9), 0.15, if i == 0 { "UP" } else { "DN" });
    }
    let r = p.run();
    assert_eq!(r.levels.len(), 2);
    assert_eq!((r.levels[1].elevation, r.levels[0].height), (3200.0, 3200.0), "{:?}", r.report);
    let walls: Vec<f64> =
        r.objects.iter().filter_map(|o| if let Shape3d::Wall { height, .. } = o.model.shape { Some(height) } else { None }).collect();
    assert!(walls.contains(&2950.0), "{walls:?}");
    let stairs: Vec<(Option<usize>, f64)> =
        r.objects.iter().filter_map(|o| if let Shape3d::Stair { height, .. } = o.model.shape { Some((o.level, height)) } else { None }).collect();
    assert_eq!(stairs, vec![(Some(0), 3200.0)]);
    assert!(!r.report.warnings.iter().any(|w| w.contains("marked at level")), "{:?}", r.report.warnings);
    // Unless the caller says how high.
    let r = p.with(&PlanOptions { height_from_levels: false, ..PlanOptions::default() });
    assert_eq!(r.levels[1].elevation, 2950.0);
}

#[test]
fn a_note_about_the_garden_does_not_name_a_room() {
    let mut p = Pen::new(4);
    room(&mut p, 6.0, 5.0, "LIVING ROOM");
    p.text("NOTES", v(3.0, 1.0), 0.4, "REAR, GARDEN SIDE");
    p.text("NOTES", v(3.0, 2.0), 0.15, "-1.00");
    p.text("NOTES", v(3.0, 2.5), 0.15, "-1.00");
    let r = p.run();
    assert_eq!((r.report.rooms.len(), r.report.rooms[0].kind), (1, RoomKind::Living), "{:?}", r.report.rooms);
    assert_eq!(r.report.rooms[0].name, "LIVING ROOM");
}

#[test]
fn lengths_are_clean_numbers() {
    let mut p = Pen::new(4);
    house(&mut p, None, ENGLISH);
    for w in p.run().objects.iter() {
        if let Shape3d::Wall { path, thickness, openings, .. } = &w.model.shape {
            let all = path
                .iter()
                .flat_map(|v| [v.p.x, v.p.y])
                .chain([*thickness])
                .chain(openings.iter().flat_map(|o| [o.offset, o.width, o.sill, o.height]));
            for x in all {
                assert!((x * 1e6).fract() == 0.0 && x == (x * 1e3).round() / 1e3, "{x} in {}", w.model.name);
            }
        }
    }
}

// ---- Furniture -------------------------------------------------------------------------------

fn room(p: &mut Pen, w: f64, d: f64, name: &str) {
    p.rect("WALL", v(-0.2, -0.2), v(w + 0.2, d + 0.2));
    p.rect("WALL", v(0.0, 0.0), v(w, d));
    p.text("ROOM", v(w / 2.0, d - 0.4), 0.2, name);
}

/// A chair at the origin, its back on the -Y side.
fn chair() -> Vec<EntityKind> {
    vec![boxed(v(-0.22, -0.2), v(0.22, 0.24)), boxed(v(-0.22, -0.26), v(0.22, -0.2))]
}

#[test]
fn every_chair_of_a_table_of_eight_faces_it() {
    let seats: Vec<(Vec2, Vec2)> = [-0.75, 0.0, 0.75]
        .iter()
        .flat_map(|x| [(v(*x, 0.75), v(0.0, -1.0)), (v(*x, -0.75), v(0.0, 1.0))])
        .chain([(v(1.45, 0.0), v(-1.0, 0.0)), (v(-1.45, 0.0), v(1.0, 0.0))])
        .collect();
    let c = v(3.0, 3.0);
    for (style, turn) in [0, 1, 2, 3].into_iter().flat_map(|s| [(s, 0.0), (s, 35f64.to_radians())]) {
        let mut p = Pen::new(4);
        room(&mut p, 7.0, 6.0, "Dining room");
        p.block("CHAIR", chair());
        p.block("TABLE", vec![boxed(v(-1.1, -0.45), v(1.1, 0.45))]);
        match style {
            // Chairs of their own, turned as they stand; and all drawn the same way round.
            0 | 1 => {
                p.insert("FURNITURE", "TABLE", c, turn, v(1.0, 1.0), &[]);
                for (at, f) in &seats {
                    let a = if style == 0 { f.angle() - std::f64::consts::FRAC_PI_2 + turn } else { turn };
                    p.insert("FURNITURE", "CHAIR", c + at.rotate(turn), a, v(1.0, 1.0), &[]);
                }
            }
            // One block with nothing in its name, and loose lines.
            _ => {
                let mut all = vec![boxed(v(-1.1, -0.45), v(1.1, 0.45))];
                for (at, _) in &seats {
                    all.push(boxed(*at + v(-0.21, -0.21), *at + v(0.21, 0.21)));
                }
                if style == 2 {
                    p.block("XREF$0$12", all);
                    p.insert("FURNITURE", "XREF$0$12", c, turn, v(1.0, 1.0), &[]);
                } else {
                    for e in all {
                        let EntityKind::LwPolyline(l) = e else { panic!() };
                        let pts: Vec<Vec2> = l.vertices.iter().map(|q| c + q.p.rotate(turn)).collect();
                        p.poly("FURNITURE", &pts, true, 0.0);
                    }
                }
            }
        }
        let r = p.run();
        let chairs = components(&r, "chair.");
        assert_eq!(chairs.len(), 8, "style {style} turn {turn}: {:?} {:?}", r.report.counts, r.report.left_out);
        assert_eq!(components(&r, "table.dining").len(), 1, "style {style}: {:?}", r.report.counts);
        for o in chairs {
            let (at, front) = stands(o);
            // From the chair to the nearest side of the table.
            let local = (at / 1000.0 - c).rotate(-turn);
            let want = seats.iter().min_by(|a, b| a.0.dist(local).total_cmp(&b.0.dist(local))).unwrap().1;
            assert!(front.rotate(-turn).dot(want) > 0.98, "style {style} turn {turn}: a chair at {local:?} looks to {:?}", front.rotate(-turn));
        }
    }
}

#[test]
fn furniture_turns_its_back_to_the_wall() {
    // Shapes without telling names, each against a wall, in all four directions.
    let bed = || {
        vec![boxed(v(-0.8, 0.0), v(0.8, 2.0)), boxed(v(-0.7, 0.1), v(-0.05, 0.5)), boxed(v(0.05, 0.1), v(0.7, 0.5)), seg(v(-0.8, 0.7), v(0.8, 0.7))]
    };
    for (i, q) in [0.0, 0.5, 1.0, 1.5].iter().enumerate() {
        let a = q * std::f64::consts::PI;
        let front = Vec2::Y.rotate(a);
        // The middle of the wall behind.
        let back = |side: f64| v(2.5, 2.5) - front * 2.5 + front.perp() * side;
        let mut p = Pen::new(4);
        room(&mut p, 5.0, 5.0, "Bedroom");
        p.block("B1", bed());
        p.insert("FURN", "B1", back(0.0), a, v(1.0, 1.0), &[]);
        p.block("ARMARIO", vec![boxed(v(-0.6, 0.0), v(0.6, 0.6))]);
        p.insert("FURN", "ARMARIO", back(1.8), a, v(1.0, 1.0), &[]);
        let r = p.run();
        let b = components(&r, "bed.");
        assert_eq!(b.len(), 1, "{i}: {:?}", r.report);
        assert!(stands(b[0]).1.dot(front) > 0.999 && stands(b[0]).0.near(back(0.0) * 1000.0, 1.0), "{i} {:?}", stands(b[0]));
        let w = components(&r, "wardrobe");
        assert!(w.len() == 1 && stands(w[0]).1.dot(front) > 0.999, "{i}");

        let mut p = Pen::new(1);
        room(&mut p, 5.0, 5.0, "Bathroom");
        // The bowl of a toilet and its tank; a sofa's name on a plain rectangle drawn backwards.
        p.block("WC-01", vec![boxed(v(-0.2, 0.0), v(0.2, 0.18)), EntityKind::Circle(Circle { center: Vec3::new(0.0, 0.42, 0.0), radius: 0.2 })]);
        p.insert("PLUMB", "WC-01", back(1.0), a, v(1.0, 1.0), &[]);
        p.block("SOFA 2", vec![boxed(v(-0.9, -0.9), v(0.9, 0.0))]);
        p.insert("FURN", "SOFA 2", back(-1.0), a + std::f64::consts::PI, v(1.0, 1.0), &[]);
        let r = p.run();
        for id in ["toilet", "sofa"] {
            let o = components(&r, id);
            assert_eq!(o.len(), 1, "{i} {id}: {:?}", r.report);
            assert!(stands(o[0]).1.dot(front) > 0.999, "{i} {id} {:?}", stands(o[0]));
        }
    }
}

#[test]
fn a_worktop_becomes_cabinets() {
    let mut p = Pen::new(4);
    room(&mut p, 4.0, 3.0, "COCINA");
    // Along the north wall, with a window over its middle, a sink and burners.
    p.rect("CABINETS", v(0.0, 2.4), v(3.6, 3.0));
    for y in [3.0, 3.1, 3.2] {
        p.line("WINDOW", v(1.2, y), v(2.4, y));
    }
    p.rect("FIXTURES", v(1.4, 2.5), v(2.2, 2.9));
    p.rect("FIXTURES", v(1.45, 2.55), v(1.8, 2.85));
    for (x, y) in [(2.85, 2.6), (3.15, 2.6), (2.85, 2.8), (3.15, 2.8)] {
        p.circle("FIXTURES", v(x, y), 0.08);
    }
    let r = p.run();
    let base = components(&r, "cabinet.base");
    assert!(!base.is_empty(), "{:?}", r.report);
    for b in &base {
        assert!(stands(b).1.near(v(0.0, -1.0), 1e-9));
    }
    let above = components(&r, "cabinet.wall");
    assert!(!above.is_empty());
    for c in above {
        let x = stands(c).0.x / 1000.0;
        assert!(!(1.3..=2.3).contains(&x), "a wall cabinet before the window at {x}");
    }
    let o = opens(&r);
    assert!(o.len() == 1 && near(o[0].sill, 1100.0, 1e-9), "the window clears the worktop");
}

#[test]
fn tags_of_other_trades_do_not_name_openings() {
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 4.0, "Bedroom");
    for y in [-0.2, -0.1, 0.0] {
        p.line("WINDOW", v(1.6, y), v(3.4, y));
    }
    p.text("E-POWR", v(2.5, -0.3), 0.1, "C5");
    p.text("NOTES", v(2.4, 0.2), 0.1, "K2");
    p.text("NOTES", v(2.5, -0.7), 0.1, "W3");
    let o = opens(&p.run());
    assert_eq!((o.len(), o[0].mark.as_str()), (1, "W3"));
}

#[test]
fn sizes_come_from_a_schedule_on_another_sheet() {
    let mut p = Pen::new(4);
    room(&mut p, 6.0, 4.0, "Living");
    for y in [-0.2, -0.1, 0.0] {
        p.line("WINDOW", v(1.0, y), v(5.4, y));
    }
    p.text("NOTES", v(3.2, -0.6), 0.1, "W2");
    let cells = [["MARK", "SIZE", "TYPE"], ["W2", "14'-5\" x 7'-6 1/2\"", "Fixed, three panels"]];
    let table = Table {
        insert: Vec3::ZERO,
        col_widths: vec![30.0; 3],
        row_heights: vec![8.0; 2],
        cells: cells.iter().map(|r| r.iter().map(|c| TableCell { text: (*c).into(), ..TableCell::default() }).collect()).collect(),
        style: "Standard".into(),
        text_height: 3.0,
        title: false,
        header: true,
        row_styles: Vec::new(),
        breaks: None,
        data_link: None,
    };
    p.d.layouts.push(Layout::new("SCHEDULES", 9));
    p.d.add(&Space::Paper("SCHEDULES".into()), Common::default(), EntityKind::Table(table)).unwrap();
    let r = p.run();
    let o = opens(&r);
    assert_eq!((o.len(), o[0].kind, o[0].mark.as_str()), (1, OpeningKind::FixedWindow, "W2"));
    assert!(near(o[0].head - o[0].sill, 2298.7, 1e-6), "{:?}", (o[0].sill, o[0].head));
    assert!(!r.report.assumptions.iter().any(|a| a.contains("no height on the plan")), "{:?}", r.report.assumptions);
}

#[test]
fn kitchen_units_and_plain_fixtures() {
    let mut p = Pen::new(4);
    room(&mut p, 4.0, 3.0, "Kitchen");
    p.block("BASE-UNIT-600", vec![boxed(v(-0.3, 0.0), v(0.3, 0.6)), seg(v(-0.3, 0.58), v(0.3, 0.58))]);
    for i in 0..3 {
        p.insert("A-FURN", "BASE-UNIT-600", v(0.9 + 0.6 * f64::from(i), 0.0), 0.0, v(1.0, 1.0), &[]);
    }
    let r = p.run();
    let base = components(&r, "cabinet.base");
    assert_eq!(base.len(), 3, "{:?}", r.report);
    assert!(base.iter().all(|b| stands(b).1.near(v(0.0, 1.0), 1e-9)));

    // A bathroom without blocks: a tank with a bowl that runs into it, and a round basin.
    let mut p = Pen::new(4);
    room(&mut p, 3.0, 2.4, "BATH");
    p.rect("FURNITURE", v(0.6, 2.2), v(1.05, 2.4));
    p.add(
        "FURNITURE",
        EntityKind::Ellipse(Ellipse {
            center: p.p(v(0.825, 1.98)).to3(0.0),
            major: Vec3::new(0.0, 250.0, 0.0),
            ratio: 0.72,
            start: 0.0,
            end: std::f64::consts::TAU,
        }),
    );
    p.circle("FURNITURE", v(2.0, 2.1), 0.25);
    let r = p.run();
    let toilet = components(&r, "toilet");
    assert_eq!((toilet.len(), components(&r, "basin").len()), (1, 1), "{:?}", r.report);
    assert!(stands(toilet[0]).1.near(v(0.0, -1.0), 1e-9), "its tank is at the wall");
}

// ---- Services, lamps, columns, options -------------------------------------------------------

#[test]
fn services_columns_lamps_and_north() {
    let mut p = Pen::new(4);
    room(&mut p, 6.0, 5.0, "Office");
    p.poly("P-COLD", &[v(1.0, 1.0), v(4.0, 1.0), v(4.0, 3.0)], false, 0.0);
    p.line("M-DUCT-SUPPLY", v(1.0, 2.0), v(5.0, 2.0));
    p.line("M-DUCT-SUPPLY", v(1.0, 2.4), v(5.0, 2.4));
    p.rect("S-COLS", v(2.9, 3.4), v(3.2, 3.7));
    p.circle("E-LIGHT", v(1.5, 4.0), 0.08);
    p.block("NORTH", vec![seg(v(0.0, 0.0), v(0.0, 1.0)), seg(v(0.0, 1.0), v(-0.2, 0.6)), seg(v(0.0, 1.0), v(0.2, 0.6))]);
    p.insert("NOTES", "NORTH", v(9.0, 4.0), 0.3, v(1.0, 1.0), &[]);
    let r = p.run();
    let pipes: Vec<&PlanObject> = r.objects.iter().filter(|o| matches!(o.model.shape, Shape3d::Run { .. })).collect();
    assert_eq!(pipes.len(), 2, "{:?}", pipes.iter().map(|o| &o.model.name).collect::<Vec<_>>());
    let duct = pipes.iter().find(|o| o.layer == "3D-Air").unwrap();
    let Shape3d::Run { size, .. } = &duct.model.shape else { panic!() };
    assert!(near(size.x, 400.0, 1e-6) && duct.model.origin().z > 2200.0);
    assert_eq!(r.report.counts.get("columns"), Some(&1));
    let lamps = components(&r, "lamp.");
    assert_eq!(lamps.len(), 1);
    assert!(near(lamps[0].model.origin().x, 1500.0, 1.0));
    assert!(near(r.scene.north.unwrap(), std::f64::consts::FRAC_PI_2 + 0.3, 1e-9));
}

#[test]
fn what_is_not_understood_is_said() {
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 4.0, "Hall");
    p.block("QXZ", vec![seg(v(0.0, 0.0), v(0.9, 0.3)), seg(v(0.9, 0.3), v(0.2, 0.8)), seg(v(0.4, 0.1), v(0.3, 0.7))]);
    p.insert("FURNITURE", "QXZ", v(2.0, 2.0), 0.0, v(1.0, 1.0), &[]);
    let h = p.d.model.iter().last().unwrap().handle;
    let r = p.run();
    let l = r.report.left_out.iter().find(|l| l.handle == h).unwrap_or_else(|| panic!("{:?}", r.report));
    assert!(l.what.contains("QXZ") && !l.reason.is_empty() && !l.suggestion.is_empty());
}

#[test]
fn roofs() {
    let mut p = Pen::new(4);
    room(&mut p, 8.0, 5.0, "Living");
    let count = |o: RoofChoice| p.with(&PlanOptions { roof: o, ..PlanOptions::default() }).report.counts.get("roof parts").copied().unwrap_or(0);
    assert_eq!(count(RoofChoice::None), 0);
    assert_eq!(count(RoofChoice::Flat { parapet: 0.4 }), 2);
    assert_eq!(count(RoofChoice::Gable { angle: 0.5, overhang: 0.4 }), 3);
    assert_eq!(count(RoofChoice::Hip { angle: 0.5, overhang: 0.4 }), 1);
}

/// Where a camera of the result stands (metres), which way it looks and how wide (tangent of half).
fn view(r: &PlanResult, name: &str, k: f64) -> (Vec3, Vec3, f64) {
    let c = r.objects.iter().find(|o| o.model.name == name).unwrap_or_else(|| panic!("no {name}"));
    let Shape3d::Camera { fov, .. } = c.model.shape else { panic!("{name} is no camera") };
    let look = c.model.placement.apply(Vec3::new(0.0, 0.0, -1.0)) - c.model.origin();
    (c.model.origin() * (1.0 / k), look.normalized(), (fov / 2.0).tan())
}

/// How far from the middle of the picture a place is: 1 at its left and right edges.
fn aside(v: &(Vec3, Vec3, f64), p: Vec2) -> f64 {
    let (d, u) = (p - v.0.xy(), v.1.xy().normalized());
    if d.dot(u) <= 0.0 { f64::INFINITY } else { (d.cross(u) / (d.dot(u) * v.2)).abs() }
}

#[test]
fn cameras_show_what_is_in_the_room() {
    // A narrow bathroom with everything along one wall, and a door in a corner.
    let mut p = Pen::new(4);
    let (w, d) = (2.7, 1.6);
    p.rect("WALLS", v(-0.2, -0.2), v(w + 0.2, d + 0.2));
    p.rect("WALLS", v(0.0, 0.0), v(w, d));
    p.text("NOTES", v(w / 2.0, 0.3), 0.15, "Bathroom");
    p.block("WC-01", vec![boxed(v(-0.2, 0.0), v(0.2, 0.18)), EntityKind::Circle(Circle { center: Vec3::new(0.0, 0.42, 0.0), radius: 0.2 })]);
    p.block("SHOWER", vec![boxed(v(-0.45, 0.0), v(0.45, 0.9))]);
    p.block("LAVATORY", vec![boxed(v(-0.3, 0.0), v(0.3, 0.45))]);
    let turned = std::f64::consts::PI;
    for (name, x) in [("WC-01", 1.3), ("SHOWER", 0.5), ("LAVATORY", 2.2)] {
        p.insert("PLUMB", name, v(x, d), turned, v(1.0, 1.0), &[]);
    }
    let r = p.run();
    let c = view(&r, "Camera Bathroom", p.k);
    assert!(c.1.z.abs() < 1e-9 && c.0.x > 0.05 && c.0.x < w - 0.05 && c.0.y > 0.05 && c.0.y < d - 0.05, "{c:?}");
    for (x, y) in [(1.3, d - 0.3), (0.5, d - 0.45), (2.2, d - 0.22)] {
        assert!(
            aside(&c, v(x, y)) < 1.0,
            "the thing at {x} is outside the picture of {c:?}: {:?}",
            components(&r, "").iter().map(|o| (&o.model.shape, stands(o))).collect::<Vec<_>>()
        );
    }
    assert!(c.2 > 40f64.to_radians().tan(), "a small room needs a wide lens");

    // A bedroom: the bed is seen whole, and the camera is not in the wardrobe.
    let mut p = Pen::new(4);
    room(&mut p, 4.0, 3.6, "Bedroom");
    p.block("BED", vec![boxed(v(-0.8, 0.0), v(0.8, 2.0)), boxed(v(-0.7, 0.1), v(-0.05, 0.5)), boxed(v(0.05, 0.1), v(0.7, 0.5))]);
    p.insert("FURN", "BED", v(2.0, 0.0), 0.0, v(1.0, 1.0), &[]);
    p.block("WARDROBE", vec![boxed(v(-1.0, 0.0), v(1.0, 0.6))]);
    p.insert("FURN", "WARDROBE", v(1.2, 3.6), turned, v(1.0, 1.0), &[]);
    let r = p.run();
    let c = view(&r, "Camera Bedroom", p.k);
    assert!(!(c.0.x < 2.2 && c.0.y > 3.0) && !(c.0.x > 1.2 && c.0.x < 2.8 && c.0.y < 2.0), "{c:?}");
    for q in [v(1.2, 0.0), v(2.8, 0.0), v(1.2, 2.0), v(2.8, 2.0)] {
        assert!(aside(&c, q) < 1.0, "{q:?} is outside the picture of {c:?}");
    }
}

/// How much of a picture's width shows an upright rectangle from `a` to `b`, in front of all else.
fn width_of(c: &(Vec3, Vec3, f64), a: Vec2, b: Vec2) -> f64 {
    let (eye, ahead) = (c.0.xy(), c.1.xy().normalized());
    let ring = [a, v(b.x, a.y), b, v(a.x, b.y)];
    let hit = |x: f64| {
        let d = ahead + ahead.perp() * (x * c.2);
        (0..4).any(|i| {
            let (p, e) = (ring[i], ring[(i + 1) % 4] - ring[i]);
            let k = d.cross(e);
            k.abs() > 1e-12 && (p - eye).cross(e) / k > 0.0 && (0.0..=1.0).contains(&((p - eye).cross(d) / k))
        })
    };
    (0..200).filter(|i| hit(f64::from(*i) / 100.0 - 0.995)).count() as f64 / 200.0
}

/// The end of a wardrobe is no picture, even if it is not close.
#[test]
fn no_cupboard_fills_one_side_of_the_picture() {
    let mut p = Pen::new(4);
    let (w, d) = (3.4, 4.8);
    room(&mut p, w, d, "Bedroom");
    let turned = std::f64::consts::PI;
    p.block("BED", vec![boxed(v(-0.7, 0.0), v(0.7, 2.0)), boxed(v(-0.6, 0.1), v(-0.05, 0.5)), boxed(v(0.05, 0.1), v(0.6, 0.5))]);
    p.insert("FURN", "BED", v(1.3, d), turned, v(1.0, 1.0), &[]);
    p.block("WARDROBE", vec![boxed(v(-1.2, 0.0), v(1.2, 0.6))]);
    p.insert("FURN", "WARDROBE", v(w, 1.5), turned / 2.0, v(1.0, 1.0), &[]);
    p.block("DESK", vec![boxed(v(-0.75, 0.0), v(0.75, 0.65))]);
    p.insert("FURN", "DESK", v(1.5, 0.0), 0.0, v(1.0, 1.0), &[]);
    let r = p.run();
    let c = view(&r, "Camera Bedroom", p.k);
    assert_eq!((components(&r, "wardrobe").len(), components(&r, "bed.").len(), components(&r, "desk").len()), (1, 1, 1));
    // From where its end is seen, that end takes little of the picture; its front may take more.
    let end = width_of(&c, v(w - 0.6, 2.69), v(w, 2.7));
    let front = width_of(&c, v(w - 0.6, 0.3), v(w - 0.59, 2.7));
    assert!(end < 0.12 || front > end, "{end} of the picture is the end of the wardrobe: {c:?}");
    for q in [v(0.6, d), v(2.0, d), v(0.6, d - 2.0), v(2.0, d - 2.0)] {
        assert!(aside(&c, q) < 1.0, "the bed is cut at {q:?}: {c:?}");
    }
}

/// One sees past a washstand under the mirror on the wall, and not through the glass of a shower.
#[test]
fn a_bathroom_is_seen_over_the_washstand_and_not_through_glass() {
    let mut p = Pen::new(4);
    let (w, d) = (2.68, 2.24);
    room(&mut p, w, d, "Bathroom");
    let turned = std::f64::consts::PI;
    p.block("WC-01", vec![boxed(v(-0.2, 0.0), v(0.2, 0.18)), EntityKind::Circle(Circle { center: Vec3::new(0.0, 0.42, 0.0), radius: 0.2 })]);
    p.insert("PLUMB", "WC-01", v(w, 1.22), turned / 2.0, v(1.0, 1.0), &[]);
    p.block("SHOWER", vec![boxed(v(-0.5, 0.0), v(0.5, 0.97))]);
    p.insert("PLUMB", "SHOWER", v(0.0, 0.5), -turned / 2.0, v(1.0, 1.0), &[]);
    p.block("BATHTUB", vec![boxed(v(-0.85, 0.0), v(0.85, 0.78))]);
    p.insert("PLUMB", "BATHTUB", v(1.83, 0.0), 0.0, v(1.0, 1.0), &[]);
    p.block("VANITY-1400", vec![boxed(v(-0.7, 0.0), v(0.7, 0.5)), boxed(v(-0.3, 0.1), v(0.3, 0.4))]);
    p.insert("PLUMB", "VANITY-1400", v(1.59, d), turned, v(1.0, 1.0), &[]);
    let r = p.run();
    let count = |id: &str| components(&r, id).len();
    assert_eq!((count("toilet"), count("shower"), count("bathtub"), count("vanity")), (1, 1, 1, 1), "{:?}", r.report.counts);
    let c = view(&r, "Camera Bathroom", p.k);
    let there = [("toilet", v(w - 0.35, 1.22)), ("shower", v(0.5, 0.5)), ("bathtub", v(1.83, 0.39)), ("vanity", v(1.59, d - 0.25))];
    let seen: Vec<&str> = there.iter().filter(|(_, q)| aside(&c, *q) < 0.8).map(|x| x.0).collect();
    assert!(seen.len() >= 3 && seen.contains(&"vanity"), "only {seen:?} are in the picture of {c:?}");
    let glass = width_of(&c, v(0.0, 0.0), v(0.97, 1.0));
    assert!(glass < 0.12, "{glass} of the picture is seen through the shower: {c:?}");
}

#[test]
fn outside_views_show_the_house_over_the_garden_wall() {
    let mut p = Pen::new(4);
    p.rect("WALLS", v(-0.2, -0.2), v(10.2, 8.2));
    p.rect("WALLS", v(0.0, 0.0), v(10.0, 8.0));
    p.text("NOTES", v(5.0, 4.0), 0.2, "Living");
    // A door in the south, a terrace and a pool in the north, a wall around everything.
    p.arc("DOORS", v(4.0, 0.0), 1.0, 0.0, std::f64::consts::FRAC_PI_2);
    p.line("DOORS", v(4.0, 0.0), v(4.0, 1.0));
    p.rect("TERRACE", v(1.0, 8.2), v(9.0, 11.0));
    p.text("NOTES", v(5.0, 9.5), 0.2, "TERRACE");
    p.rect("POOL", v(2.0, 12.0), v(8.0, 15.0));
    for (a, b) in [(v(-6.0, -6.0), v(16.0, -5.8)), (v(-6.0, 20.0), v(16.0, 20.2)), (v(-6.0, -5.8), v(-5.8, 20.0)), (v(15.8, -5.8), v(16.0, 20.0))] {
        p.rect("SITE", a, b);
    }
    let r = p.run();
    let k = p.k;
    let mut sides = Vec::new();
    for name in ["Camera exterior", "Camera garden"] {
        let c = view(&r, name, k);
        for q in [v(-0.2, -0.2), v(10.2, -0.2), v(10.2, 8.2), v(-0.2, 8.2)] {
            assert!(aside(&c, q) < 1.0, "{name}: {q:?} is outside the picture of {c:?}");
        }
        let inside = c.0.x > -5.8 && c.0.x < 15.8 && c.0.y > -5.8 && c.0.y < 20.0;
        assert!(inside || c.0.z > 1.65 + 0.3, "{name} looks at the garden wall: {c:?}");
        sides.push(c.0.y);
    }
    assert!(sides[1] > 8.2 && sides[0] < sides[1], "{sides:?}");
}

#[test]
fn cars_stand_on_paving_and_drives_lead_to_the_road() {
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 6.0, "Living");
    p.rect("A-OVHD", v(6.0, 0.0), v(9.6, 6.0));
    p.text("NOTES", v(7.8, 3.0), 0.2, "CARPORT");
    for x in [6.2, 9.4] {
        p.line("SITE", v(x, 0.0), v(x, -8.0));
    }
    // A fence with crosses, its gate standing open, and what it is.
    for (a, b) in [(0.0, 3.0), (4.0, 7.0)] {
        p.line("SITE", v(a, 9.0), v(b, 9.0));
        for x in [a + 0.8, a + 1.4, a + 2.0] {
            p.line("SITE", v(x - 0.06, 8.94), v(x + 0.06, 9.06));
            p.line("SITE", v(x - 0.06, 9.06), v(x + 0.06, 8.94));
        }
    }
    p.line("SITE", v(3.0, 9.0), v(3.0, 8.0));
    p.arc("SITE", v(3.0, 9.0), 1.0, -std::f64::consts::FRAC_PI_2, 0.0);
    p.text("SITE", v(4.2, 9.2), 0.15, "POOL FENCE 4'-0\" WITH GATE");
    let r = p.run();
    let k = p.k;
    let named = |n: &str| r.objects.iter().find(|o| o.model.name == n).unwrap_or_else(|| panic!("no {n}: {:?}", r.report.counts));
    let (drive, [low, top]) = plate(named("Driveway"));
    let b = bidcad_geom::Bounds2::from_points(drive.iter().map(|p| *p / k));
    assert!(near(b.min.x, 6.2, 1e-6) && near(b.max.x, 9.4, 1e-6) && near(b.min.y, -8.0, 1e-6) && near(b.max.y, 0.0, 1e-6), "{b:?}");
    let ground = r.scene.ground_level * k;
    assert!(top > ground && low < ground, "neither floating nor buried: {low} {top} {ground}");
    let (floor, _) = plate(named("Carport paving"));
    assert!(bidcad_geom::point_in_polygon(&floor, v(7.8, 3.0) * k));
    let fences = components(&r, "fence");
    let mut wide: Vec<f64> = Vec::new();
    for f in &fences {
        let Shape3d::Component { params, .. } = &f.model.shape else { continue };
        wide.push(params["w"] / k);
        assert!(near(params["h"] / k, 1.2192, 1e-6), "{params:?}");
    }
    wide.sort_by(f64::total_cmp);
    assert!(wide.len() == 3 && near(wide[0], 0.98, 1e-6) && near(wide[2], 3.0, 1e-6), "{wide:?}");
}

/// The other way to draw a fence: single slanted strokes at even distances. The piece beyond the
/// gate is too short for more than one; and a line with strokes anywhere is a dimension.
#[test]
fn a_fence_may_have_single_strokes() {
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 6.0, "Living");
    for (a, b, strokes) in [(0.0, 3.0, &[0.5, 1.1, 1.7, 2.3][..]), (4.0, 4.6, &[4.3]), (0.0, 4.0, &[0.5, 0.9, 2.9])] {
        let y = if strokes.len() == 3 { 11.0 } else { 9.0 };
        p.line("SITE", v(a, y), v(b, y));
        for x in strokes {
            p.line("SITE", v(x - 0.06, y - 0.06), v(x + 0.06, y + 0.06));
        }
    }
    p.arc("SITE", v(3.0, 9.0), 1.0, -std::f64::consts::FRAC_PI_2, 0.0);
    let r = p.run();
    let mut wide: Vec<f64> = Vec::new();
    for f in components(&r, "fence") {
        let Shape3d::Component { params, .. } = &f.model.shape else { continue };
        wide.push(params["w"] / p.k);
    }
    wide.sort_by(f64::total_cmp);
    assert!(wide.len() == 3 && near(wide[0], 0.6, 1e-6) && near(wide[1], 0.98, 1e-6) && near(wide[2], 3.0, 1e-6), "{wide:?}");
}

/// The outline of a plate as placed, and its height span.
fn plate(o: &PlanObject) -> (Vec<Vec2>, [f64; 2]) {
    let Shape3d::Slab { profile, thickness } = &o.model.shape else { panic!("{} is no slab", o.model.name) };
    let top = o.model.origin().z;
    (profile.outer.iter().map(|p| at(o, p.p)).collect(), [top - thickness, top])
}

/// Whether a wall stands over `p` and reaches from its foot to `z`.
fn wall_at(r: &PlanResult, p: Vec2, z: f64) -> bool {
    r.objects.iter().filter(|o| o.model.name.starts_with("Wall") || o.model.name.starts_with("Parapet")).any(|o| {
        let Shape3d::Wall { path, closed, thickness, height, .. } = &o.model.shape else { return false };
        let foot = o.model.origin().z;
        let mut line: Vec<Vec2> = path.iter().map(|q| at(o, q.p)).collect();
        if *closed {
            line.push(line[0]);
        }
        let inside = line.windows(2).any(|w| {
            let (d, l) = ((w[1] - w[0]).normalized(), w[0].dist(w[1]));
            let s = (p - w[0]).dot(d);
            // (Rings have mitred corners: their pieces reach a little further.)
            let more = if *closed { thickness / 2.0 } else { 0.0 };
            s > -more && s < l + more && d.cross(p - w[0]).abs() < thickness / 2.0
        });
        inside && z >= foot && z < foot + height
    })
}

#[test]
fn outer_walls_run_up_around_the_roof() {
    // An L: the wall between its arms goes on inside as the wall between two rooms.
    let mut p = Pen::new(4);
    let ring = [v(0.0, 0.0), v(9.0, 0.0), v(9.0, 4.0), v(5.0, 4.0), v(5.0, 8.0), v(0.0, 8.0)];
    p.poly("WALLS", &ring, true, 0.0);
    p.rect("WALLS", v(0.2, 0.2), v(8.8, 3.8));
    p.rect("WALLS", v(0.2, 4.0), v(4.8, 7.8));
    p.text("NOTES", v(4.0, 2.0), 0.2, "Living");
    p.text("NOTES", v(2.5, 6.0), 0.2, "Bedroom");
    let o = PlanOptions::default();
    let r = p.run();
    let k = p.k;
    let named = |n: &str| r.objects.iter().filter(|o| o.model.name.starts_with(n)).collect::<Vec<_>>();
    let [roof] = named("Roof slab")[..] else { panic!("{:?}", r.report.counts) };
    let (edge, [low, top]) = plate(roof);
    let parapet = (o.wall_height + o.slab_thickness + 0.4) * k;
    assert!(near(low / k, o.wall_height, 1e-9) && near(top / k, o.wall_height + o.slab_thickness, 1e-9));
    // All around: the facade is wall from the ground to the parapet, and the slab ends behind it.
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let into = (b - a).normalized().perp();
        for s in 0..=40 {
            let q = a.lerp(b, 0.004 + 0.992 * f64::from(s) / 40.0) + into * 0.03;
            let q = v(q.x.clamp(0.03, 8.97), q.y.clamp(0.03, 7.97)) * k;
            for z in [0.5 * o.wall_height * k, (low + top) / 2.0, parapet - 1.0] {
                assert!(wall_at(&r, q, z), "no wall at {q:?}, {z}");
            }
            assert!(!wall_at(&r, q, parapet + 1.0));
            assert!(!bidcad_geom::point_in_polygon(&edge, q), "the slab reaches into the wall at {q:?}");
        }
    }
    // Where the slab is, no wall reaches into it, and it covers everything between them.
    for i in 0..60 {
        for j in 0..60 {
            let q = v(9.0 * (f64::from(i) + 0.43) / 60.0, 8.0 * (f64::from(j) + 0.43) / 60.0);
            if !bidcad_geom::point_in_polygon(&ring, q) {
                continue;
            }
            let (slab, wall) = (bidcad_geom::point_in_polygon(&edge, q * k), wall_at(&r, q * k, (low + top) / 2.0));
            assert!(slab != wall, "at {q:?} slab {slab}, wall {wall}");
        }
    }
    assert_eq!((named("Coping").len(), named("Parapet").len()), (1, 0));
    // The wall inside ends at the ceiling.
    assert!(!wall_at(&r, v(2.0, 3.9) * k, (low + top) / 2.0) && wall_at(&r, v(2.0, 3.9) * k, 0.5 * low));
}

#[test]
fn the_edge_of_a_round_house_is_wall_too() {
    let mut p = Pen::new(4);
    for r in [3.0, 2.8] {
        p.circle("WALLS", v(3.0, 3.0), r);
    }
    p.text("NOTES", v(3.0, 3.0), 0.2, "Hall");
    let r = p.run();
    let z = (PlanOptions::default().wall_height + 0.1) * p.k;
    if !r.report.rooms.is_empty() {
        for i in 0..24 {
            let q = v(3.0, 3.0) + Vec2::from_angle(f64::from(i) * 0.26) * 2.93;
            let slab = r.objects.iter().filter(|o| o.model.name == "Roof slab").any(|o| bidcad_geom::point_in_polygon(&plate(o).0, q * p.k));
            assert!(!slab, "the slab shows at {q:?} {z}");
        }
    }
}

#[test]
fn a_kitchen_sink_is_part_of_its_cabinets() {
    let mut p = Pen::new(4);
    room(&mut p, 4.0, 3.0, "COCINA");
    p.rect("CABINETS", v(0.0, 2.4), v(3.6, 3.0));
    // A bowl with its tap, off the middle.
    p.rect("FIXTURES", v(2.3, 2.5), v(3.1, 2.9));
    p.rect("FIXTURES", v(2.35, 2.55), v(2.7, 2.85));
    p.circle("FIXTURES", v(2.7, 2.87), 0.02);
    let r = p.run();
    assert!(components(&r, "kitchen.sink").is_empty(), "a sink inside closed cabinets is not seen");
    let base = components(&r, "cabinet.base");
    let with: Vec<_> = base
        .iter()
        .filter_map(|o| match &o.model.shape {
            Shape3d::Component { params, .. } if params.get("sink") == Some(&1.0) => Some((at(o, v(params["sink_x"], 0.0)), params["w"])),
            _ => None,
        })
        .collect();
    assert!(with.len() == 1 && near(with[0].0.x / p.k, 2.7, 0.03) && near(with[0].1 / p.k, 3.6, 1e-6), "{with:?}");
}

#[test]
fn a_mirror_ends_below_the_window_behind_it() {
    let mirror = |window: bool| -> Option<f64> {
        let mut p = Pen::new(4);
        room(&mut p, 3.0, 2.4, "BATHROOM");
        if window {
            for y in [2.4, 2.5, 2.6] {
                p.line("WINDOW", v(1.0, y), v(1.8, y));
            }
        }
        p.block("VANITY-1200", vec![boxed(v(-0.6, -0.5), v(0.6, 0.0)), boxed(v(-0.3, -0.4), v(0.3, -0.1))]);
        p.insert("FIXTURES", "VANITY-1200", v(1.4, 2.4), 0.0, v(1.0, 1.0), &[]);
        let r = p.run();
        let list = components(&r, "vanity");
        assert_eq!(list.len(), 1);
        match &list[0].model.shape {
            Shape3d::Component { params, .. } => params.get("mirror_h").map(|m| m / p.k),
            _ => None,
        }
    };
    assert_eq!(mirror(false), None);
    // The window of a bathroom begins at 1.5 m, the washstand is 0.85 m high.
    assert!(mirror(true).is_some_and(|m| (0.3..0.6).contains(&m)), "{:?}", mirror(true));
}

#[test]
fn rooms_get_the_light_they_need() {
    let (mut p, area) = (Pen::new(4), 5.0 * 4.0);
    room(&mut p, 5.0, 4.0, "Kitchen");
    let lamps = |r: &PlanResult| -> (f64, f64) {
        let list = components(r, "lamp");
        let get = |o: &PlanObject, k: &str| match &o.model.shape {
            Shape3d::Component { params, .. } => params.get(k).copied().unwrap_or_default(),
            _ => 0.0,
        };
        (list.iter().map(|o| get(o, "power")).sum(), list.iter().map(|o| get(o, "white")).sum::<f64>() / list.len() as f64)
    };
    let kitchen = lamps(&p.run());
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 4.0, "Bedroom");
    let bedroom = lamps(&p.run());
    // About 65 % of 683 lumens per watt reach the floor.
    let lux = |w: f64| w * 683.0 * 0.65 / area;
    assert!((450.0..=550.0).contains(&lux(kitchen.0)) && (260.0..=340.0).contains(&lux(bedroom.0)), "{} {}", lux(kitchen.0), lux(bedroom.0));
    assert!(kitchen.1 > 0.6 && bedroom.1 < 0.3);
}

#[test]
fn the_same_drawing_gives_the_same_result() {
    let mut p = Pen::new(4);
    house(&mut p, Some(77), ENGLISH);
    let (a, b) = (p.run(), p.run());
    assert_eq!(a, b);
}

// ---- Hostile input ---------------------------------------------------------------------------

/// The work ends at its allowance, counted in steps because a clock also counts what else the
/// machine does. A plan that was not read to its end says so.
#[track_caller]
fn bounded(p: &Pen, what: &str) {
    let (r, steps) = recognise_counted(&p.d, &PlanOptions::default());
    println!("{what}: {steps} steps, {} objects", r.objects.len());
    assert!(steps > 0 && steps <= MAX_WORK && r.objects.len() <= MAX_OBJECTS, "{what}: {steps} steps, {} objects", r.objects.len());
    let short = r.report.warnings.iter().any(|w| w.contains("too large to be read completely"));
    // (What is left when it stops is less than one more loop would take.)
    assert!(!short || steps > MAX_WORK / 2, "{what}: stopped after {steps} steps");
}

#[test]
fn two_hundred_thousand_random_lines() {
    for layer in ["WALL", "X"] {
        let mut p = Pen::new(4);
        let mut dice = Dice(0x5EED);
        for _ in 0..200_000 {
            let a = v(60.0 * dice.next(), 60.0 * dice.next());
            let b = a + v(6.0 * dice.next() - 3.0, 6.0 * dice.next() - 3.0);
            p.line(layer, a, b);
        }
        bounded(&p, layer);
    }
}

#[test]
fn a_grid_of_walls_is_bounded() {
    let mut p = Pen::new(4);
    for i in 0..400 {
        let c = f64::from(i) * 0.5;
        p.line("WALL", v(c, 0.0), v(c, 200.0));
        p.line("WALL", v(0.0, c), v(200.0, c));
    }
    bounded(&p, "a grid");
}

#[test]
fn hostile_numbers_and_options() {
    let bad = [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e308, -1e308, 0.0, 1e-300, 1.0];
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 4.0, "Kitchen");
    p.block("DOOR", vec![seg(v(0.0, 0.0), v(f64::NAN, 1.0)), seg(v(0.0, 0.0), v(1e200, 1.0))]);
    let mut dice = Dice(9);
    let mut pick = || bad[(dice.next() * bad.len() as f64) as usize % bad.len()];
    for i in 0..400 {
        let (a, b, r) = (v(pick(), pick()), v(pick(), pick()), pick());
        let common = Common { layer: ["WALL", "DOOR", "WINDOW", "FURNITURE", "P-COLD", "STAIR"][i % 6].into(), ..Common::default() };
        let kind = match i % 5 {
            0 => EntityKind::Line(Line { a: a.to3(0.0), b: b.to3(pick()) }),
            1 => EntityKind::Arc(Arc { center: a.to3(0.0), radius: r, start: pick(), end: pick() }),
            2 => EntityKind::Circle(Circle { center: a.to3(0.0), radius: r }),
            3 => poly(&[a, b, v(r, r)], i % 2 == 0, pick()),
            _ => EntityKind::Insert(Insert {
                block: "DOOR".into(),
                insert: a.to3(0.0),
                scale: Vec3::new(pick(), pick(), pick()),
                rotation: pick(),
                attribs: Vec::new(),
                cols: 1 + (i as u32 % 3) * 40_000,
                rows: 1,
                col_spacing: pick(),
                row_spacing: pick(),
            }),
        };
        // The drawing itself refuses most of these; what it takes must be harmless.
        let _ = p.d.add(&Space::Model, common, kind);
    }
    let r = p.run();
    assert!(!r.report.rooms.is_empty(), "the good part is still found");
    for x in bad.iter().chain([&-5.0]) {
        let o = PlanOptions {
            wall_height: *x,
            wall_thickness: [*x, -*x],
            centre_line_thickness: *x,
            slab_thickness: *x,
            max_gap: *x,
            door_open: *x,
            metres_per_unit: Some(*x),
            window: Some([v(*x, *x), v(-*x, 1e6)]),
            roof: RoofChoice::Gable { angle: *x, overhang: *x },
            layers: vec![LayerRule { pattern: "*".repeat(200), role: LayerRole::Wall }],
            plans: PlanChoice::Pick(vec![usize::MAX, 0, 0]),
            ..PlanOptions::default()
        };
        p.with(&o);
    }
    // The right plan in the wrong unit, up to parsecs, near and far from the origin.
    for unit in 0..=24 {
        for (at, forced) in [(0.0, None), (9.0e7, None), (0.0, Some(1.1e-7)), (9.0e7, Some(9.9e4))] {
            let mut p = Pen::new(4);
            p.at = v(at, at);
            room(&mut p, 5.0, 4.0, "Kitchen");
            p.block("SINK", vec![boxed(v(-0.4, -0.3), v(0.4, 0.3)), EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 0.15 })]);
            p.insert("FIXTURES", "SINK", v(2.0, 3.7), 0.0, v(1.0, 1.0), &[]);
            p.circle("FURNITURE", v(1.0, 1.0), 0.3);
            p.d.header.set_i64("INSUNITS", unit);
            let r = p.with(&PlanOptions { metres_per_unit: forced, ..PlanOptions::default() });
            assert!(r.objects.iter().flat_map(|o| o.model.placement.m.iter().flatten()).all(|x| x.is_finite()), "unit {unit}");
        }
    }
}

#[test]
fn a_block_inside_itself_and_an_empty_drawing() {
    let mut p = Pen::new(4);
    let r = p.run();
    assert!(r.objects.is_empty() && r.report.warnings.len() == 1, "{:?}", r.report);
    let own = EntityKind::Insert(Insert {
        block: "LOOP".into(),
        insert: Vec3::ZERO,
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.1,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
    });
    p.block("LOOP", vec![own.clone(), own, boxed(v(0.0, 0.0), v(1.0, 1.0))]);
    p.insert("WALL", "LOOP", Vec2::ZERO, 0.0, v(1.0, 1.0), &[]);
    p.run();
}

#[test]
fn only_the_selection_is_read() {
    let mut p = Pen::new(4);
    room(&mut p, 5.0, 4.0, "Bedroom");
    let first: BTreeSet<_> = p.d.model.iter().map(|e| e.handle).collect();
    p.at = v(40.0, 0.0);
    room(&mut p, 3.0, 3.0, "Study");
    assert_eq!(p.run().report.rooms.len(), 2);
    let r = p.with(&PlanOptions { only: Some(first), ..PlanOptions::default() });
    assert_eq!(r.report.rooms.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["Bedroom"]);
}

/// Blocks are usually made from objects lying anywhere in the drawing, with a base point there.
#[test]
fn a_block_with_a_base_point_far_from_its_origin_lands_where_it_is_drawn() {
    let far = v(20.0, -7.5);
    let bed = |o: Vec2| {
        let b = |x: (f64, f64), y: (f64, f64)| boxed(o + v(x.0, x.1), o + v(y.0, y.1));
        vec![b((-0.8, 0.0), (0.8, 2.0)), b((-0.7, 0.1), (-0.05, 0.5)), b((0.05, 0.1), (0.7, 0.5))]
    };
    let place = |base: Vec2, turn: f64, scale: Vec2, nested: bool| {
        let mut p = Pen::new(4);
        room(&mut p, 6.0, 6.0, "Bedroom");
        p.block("BED DOUBLE", bed(base));
        let set = |p: &mut Pen, name: &str, b: Vec2| {
            let base = (b * p.k).to3(0.0);
            Shared::make_mut(p.d.blocks.get_mut(name).unwrap()).base = base;
        };
        set(&mut p, "BED DOUBLE", base);
        if nested {
            // The same bed inside a group that has a base point of its own.
            let inner = EntityKind::Insert(Insert {
                block: "BED DOUBLE".into(),
                insert: (base * p.k).to3(0.0),
                scale: Vec3::new(1.0, 1.0, 1.0),
                rotation: 0.0,
                attribs: Vec::new(),
                cols: 1,
                rows: 1,
                col_spacing: 0.0,
                row_spacing: 0.0,
            });
            p.block("GROUP-7", vec![inner]);
            set(&mut p, "GROUP-7", base);
            p.insert("FURN", "GROUP-7", v(3.0, 3.0), turn, scale, &[]);
        } else {
            p.insert("FURN", "BED DOUBLE", v(3.0, 3.0), turn, scale, &[]);
        }
        let r = p.run();
        let b = components(&r, "bed.");
        assert_eq!(b.len(), 1, "base {base:?} turn {turn} scale {scale:?} nested {nested}: {:?}", r.report);
        stands(b[0])
    };
    for nested in [false, true] {
        for (turn, scale) in [(0.0, v(1.0, 1.0)), (0.5, v(1.0, 1.0)), (std::f64::consts::PI, v(-1.0, 1.0)), (1.0, v(1.1, 1.1))] {
            let (here, there) = (place(Vec2::ZERO, turn, scale, nested), place(far, turn, scale, nested));
            assert!(here.0.near(there.0, 1e-3) && here.1.near(there.1, 1e-6), "nested {nested} turn {turn}: {here:?} {there:?}");
        }
    }
}

// ---- What the 3D is kept up to date with ------------------------------------------------------

#[test]
fn only_a_change_of_the_plan_makes_another_plan() {
    let mut p = Pen::new(4);
    house(&mut p, None, ENGLISH);
    let first = p.d.clone();
    assert!(same_plan(&first, &p.d));
    // The model and its layers, dimensions and the look of things are not the plan.
    p.add(
        "3D-Walls",
        EntityKind::Model3d(Box::new(bidcad_doc::Model3d::new("Box", bidcad_doc::Category3d::Generic, Shape3d::Sphere { radius: 1.0 }))),
    );
    let h = p.d.model.iter().next().unwrap().handle;
    p.d.modify_entity(h, |e| e.common.lineweight = bidcad_doc::Lineweight::Mm100(35)).unwrap();
    p.d.layers.iter_mut().find(|l| l.name == "A-WALL").unwrap().plot = false;
    assert!(same_plan(&first, &p.d));
    // Everything the recognition reads is.
    let seen = |what: &str, f: &dyn Fn(&mut Pen)| {
        let mut p = Pen { d: first.clone(), k: p.k, at: p.at };
        f(&mut p);
        assert!(!same_plan(&first, &p.d), "{what}");
    };
    seen("a line", &|p| p.line("A-WALL", v(0.0, 0.0), v(1.0, 0.0)));
    seen("moved", &|p| p.d.modify_entity(h, |e| e.kind = EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(1.0, 0.0, 0.0) })).unwrap());
    seen("another layer", &|p| p.d.modify_entity(h, |e| e.common.layer = "0".into()).unwrap());
    seen("erased", &|p| {
        p.d.remove_entity(h).unwrap();
    });
    seen("a layer that is off", &|p| p.d.layers.iter_mut().find(|l| l.name == "A-DOOR").unwrap().on = false);
    seen("a block", &|p| p.block("DOOR", vec![seg(v(0.0, 0.0), v(0.0, 0.9))]));
    seen("the units", &|p| p.d.header.set_i64("INSUNITS", 6));
}

#[test]
fn a_moved_plan_gives_the_same_model_moved() {
    // Whole drawings stand far from the origin; what the plan gives may not depend on where.
    let far = v(1234.5, -987.25);
    let run = |at: Vec2| {
        let mut p = Pen::new(4);
        p.at = at;
        house(&mut p, None, ENGLISH);
        p.run()
    };
    let (a, b) = (run(Vec2::ZERO), run(far));
    let names = |r: &PlanResult| r.objects.iter().map(|o| (o.model.name.clone(), o.sources.clone())).collect::<Vec<_>>();
    assert_eq!(names(&a), names(&b));
    for (x, y) in a.objects.iter().zip(&b.objects) {
        let (p, q) = (at(x, Vec2::ZERO), at(y, Vec2::ZERO));
        assert!((q - p).near(far * 1000.0, 1e-3), "{}: {p:?} {q:?}", x.model.name);
    }
}

#[test]
fn the_plan_says_what_each_thing_comes_from() {
    let mut p = Pen::new(4);
    house(&mut p, None, ENGLISH);
    let r = p.run();
    let of = |o: &PlanObject| o.sources.iter().filter_map(|h| p.d.entity(*h)).map(|e| e.common.layer.clone()).collect::<BTreeSet<_>>();
    for o in r.objects.iter().filter(|o| matches!(o.model.shape, Shape3d::Wall { .. }) && o.model.name.starts_with("Wall")) {
        assert!(of(o).contains("A-WALL"), "{}: {:?}", o.model.name, of(o));
        let Shape3d::Wall { openings, .. } = &o.model.shape else { continue };
        assert_eq!(openings.len(), o.openings.len(), "{}", o.model.name);
        for (q, from) in openings.iter().zip(&o.openings) {
            let layers: BTreeSet<_> = from.iter().filter_map(|h| p.d.entity(*h)).map(|e| e.common.layer.as_str()).collect();
            let want = if is_window(q.kind) { "A-GLAZ" } else { "A-DOOR" };
            assert!(q.kind == OpeningKind::Hole || layers.contains(want), "{:?}: {layers:?}", q.kind);
        }
    }
    let rooms = r.objects.iter().filter(|o| o.model.name.starts_with("Floor ") && o.model.name != "Floor slab");
    assert!(rooms.clone().count() >= 7 && rooms.clone().all(|o| !o.sources.is_empty()));
}
