//! Buildings of several storeys drawn in code, for the tests of this crate and of the engine.
//!
//! Each storey is a plan on one sheet, in millimetres, beside the one below it. Lengths here are
//! metres.

#![allow(dead_code)]

use std::sync::Arc as Shared;

use bidcad_doc::{Arc, Block, Circle, Common, Drawing, EntityKind, Handle, Insert, Layer, Line, LwPolyline, Space, Text};
use bidcad_geom::{PolyVertex, Vec2, Vec3};

/// Drawing units per metre.
const K: f64 = 1000.0;
/// From one plan to the next.
pub const NEXT: f64 = 20.0;

pub fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// A wall between two points of its axis, with doors `d`, windows `w` and passages `p` from and
/// to along it.
#[derive(Clone, Debug)]
pub struct WallDef {
    pub a: Vec2,
    pub b: Vec2,
    pub t: f64,
    pub opens: Vec<(char, f64, f64)>,
}

/// A straight stair: where one steps on it and where it goes, how many lines, and what is written
/// at `foot`.
#[derive(Clone, Debug)]
pub struct StairDef {
    pub foot: Vec2,
    pub to: Vec2,
    pub width: f64,
    pub lines: usize,
    pub sign: String,
}

/// A plan.
#[derive(Clone, Debug, Default)]
pub struct Def {
    pub title: String,
    pub walls: Vec<WallDef>,
    /// Names of rooms and floor levels.
    pub texts: Vec<(Vec2, String)>,
    pub stairs: Vec<StairDef>,
    /// Squares on the column layer: middle and side.
    pub columns: Vec<(Vec2, f64)>,
    /// Circles on a layer.
    pub circles: Vec<(String, Vec2, f64)>,
}

fn wall(ax: f64, ay: f64, bx: f64, by: f64, t: f64, opens: &[(char, f64, f64)]) -> WallDef {
    WallDef { a: v(ax, ay), b: v(bx, by), t, opens: opens.to_vec() }
}

/// 10 x 8 m: a large room on the left with the stair along its upper wall, two on the right.
/// `marks` are written in every room.
pub fn floor(title: &str, marks: &[&str], names: [&str; 3], stair: Option<(usize, &str)>) -> Def {
    let ground = title.contains("GROUND");
    let below = title.contains("BASEMENT");
    let front: &[(char, f64, f64)] = match (ground, below) {
        (true, _) => &[('d', 1.0, 2.0), ('w', 3.0, 5.0), ('w', 7.0, 9.0)],
        (_, true) => &[],
        _ => &[('w', 1.5, 4.5), ('w', 7.0, 9.0)],
    };
    let side: &[(char, f64, f64)] = if below { &[] } else { &[('w', 1.5, 3.0), ('w', 5.0, 6.5)] };
    let mut texts = Vec::new();
    for ((at, name), n) in [v(3.0, 3.0), v(8.0, 2.4), v(8.0, 6.2)].into_iter().zip(names).zip(0..) {
        texts.push((at, name.to_string()));
        for (k, m) in marks.iter().enumerate() {
            texts.push((at - v(0.6 - 0.1 * f64::from(n), 0.6 + 0.5 * k as f64), (*m).to_string()));
        }
    }
    let stairs = stair
        .map(|(lines, sign)| StairDef { foot: v(0.7, 7.2), to: v(0.7 + 0.27 * (lines as f64 - 1.0), 7.2), width: 1.0, lines, sign: sign.into() })
        .into_iter()
        .collect();
    Def {
        title: title.into(),
        walls: vec![
            wall(0.0, 0.1, 10.0, 0.1, 0.2, front),
            wall(0.0, 7.9, 10.0, 7.9, 0.2, if below { &[] } else { &[('w', 7.0, 9.0)] }),
            wall(0.1, 0.2, 0.1, 7.8, 0.2, if below { &[] } else { &[('w', 2.0, 4.0)] }),
            wall(9.9, 0.2, 9.9, 7.8, 0.2, side),
            wall(6.0, 0.2, 6.0, 7.8, 0.1, &[('d', 1.5, 2.4), ('d', 5.0, 5.9)]),
            wall(6.05, 4.5, 9.8, 4.5, 0.1, &[]),
        ],
        texts,
        stairs,
        ..Def::default()
    }
}

/// A sheet with plans.
pub struct Paper {
    pub d: Drawing,
}

impl Paper {
    pub fn new() -> Paper {
        let mut d = Drawing::new_metric();
        d.header.set_i64("INSUNITS", 4);
        let mut p = Paper { d };
        let quarter = std::f64::consts::FRAC_PI_2;
        let line = |a: Vec2, b: Vec2| EntityKind::Line(Line { a: (a * K).to3(0.0), b: (b * K).to3(0.0) });
        p.block("DOOR", vec![line(v(0.0, 0.0), v(0.0, 1.0)), EntityKind::Arc(Arc { center: Vec3::ZERO, radius: K, start: 0.0, end: quarter })]);
        let frame = |a: Vec2, b: Vec2| ring(&[a * K, v(b.x, a.y) * K, b * K, v(a.x, b.y) * K]);
        p.block("WINDOW", vec![frame(v(0.0, -0.5), v(1.0, 0.5)), line(v(0.0, 0.0), v(1.0, 0.0))]);
        p
    }

    fn block(&mut self, name: &str, parts: Vec<EntityKind>) {
        let mut b = Block::new(name);
        for (i, kind) in parts.into_iter().enumerate() {
            let handle = Handle(0x900_000 + self.d.blocks.len() as u64 * 1000 + i as u64);
            b.entities.push(bidcad_doc::Entity { handle, common: Common { layer: "0".into(), ..Common::default() }, kind });
        }
        self.d.blocks.insert(name.to_uppercase(), Shared::new(b));
    }

    pub fn add(&mut self, layer: &str, kind: EntityKind) -> Handle {
        if self.d.layer(layer).is_none() {
            self.d.layers.push(Layer::new(layer));
        }
        self.d.add(&Space::Model, Common { layer: layer.into(), ..Common::default() }, kind).unwrap()
    }

    pub fn text(&mut self, layer: &str, at: Vec2, h: f64, value: &str) -> Handle {
        let t = Text {
            insert: (at * K).to3(0.0),
            align_pt: None,
            height: h * K,
            value: value.into(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style: "Standard".into(),
            halign: Default::default(),
            valign: Default::default(),
        };
        self.add(layer, EntityKind::Text(t))
    }

    fn insert(&mut self, layer: &str, name: &str, at: Vec2, rotation: f64, scale: Vec2) {
        let kind = EntityKind::Insert(Insert {
            block: name.into(),
            insert: (at * K).to3(0.0),
            scale: Vec3::new(scale.x, scale.y, 1.0),
            rotation,
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        });
        self.add(layer, kind);
    }

    /// Draw a plan with its lower left corner at `at`.
    pub fn plan(&mut self, at: Vec2, p: &Def) {
        for w in &p.walls {
            let (u, len) = ((w.b - w.a).normalized(), w.a.dist(w.b));
            let n = u.perp() * (w.t / 2.0);
            let mut opens = w.opens.clone();
            opens.sort_by(|a, b| a.1.total_cmp(&b.1));
            // Openings are given along the building's own axes.
            let start = if u.x.abs() > 0.5 { w.a.x } else { w.a.y };
            let mut s = 0.0;
            for (_, a, b) in opens.iter().map(|o| (o.0, o.1 - start, o.2 - start)).chain([(' ', len, len)]) {
                if a - s > 0.01 {
                    let (p, q) = (at + w.a + u * s, at + w.a + u * a);
                    self.add("A-WALL", ring(&[(p - n) * K, (q - n) * K, (q + n) * K, (p + n) * K]));
                }
                s = b;
            }
            for (kind, a, b) in opens {
                let p = at + w.a + u * (a - start);
                match kind {
                    'd' => self.insert("A-DOOR", "DOOR", p + n, u.angle(), v(b - a, b - a)),
                    'w' => self.insert("A-GLAZ", "WINDOW", p, u.angle(), v(b - a, w.t)),
                    _ => {}
                }
            }
        }
        for (q, t) in &p.texts {
            let layer = if t.starts_with(['+', '-', '%']) { "A-LEVEL" } else { "A-ROOM" };
            self.text(layer, at + *q, if layer == "A-ROOM" { 0.2 } else { 0.15 }, t);
        }
        for s in &p.stairs {
            let u = (s.to - s.foot).normalized();
            let (n, step) = (u.perp() * (s.width / 2.0), s.foot.dist(s.to) / (s.lines as f64 - 1.0));
            for i in 0..s.lines {
                let c = at + s.foot + u * (step * i as f64);
                self.add("A-STAIR", EntityKind::Line(Line { a: ((c - n) * K).to3(0.0), b: ((c + n) * K).to3(0.0) }));
            }
            if !s.sign.is_empty() {
                self.text("A-STAIR", at + s.foot - u * 0.25, 0.15, &s.sign);
            }
        }
        for (c, side) in &p.columns {
            let h = v(side / 2.0, side / 2.0);
            let (a, b) = (at + *c - h, at + *c + h);
            self.add("A-COLUMN", ring(&[a * K, v(b.x, a.y) * K, b * K, v(a.x, b.y) * K]));
        }
        for (layer, c, r) in &p.circles {
            self.add(layer, EntityKind::Circle(Circle { center: ((at + *c) * K).to3(0.0), radius: r * K }));
        }
        if !p.title.is_empty() {
            self.text("NOTES", at + v(3.0, -2.0), 0.35, &p.title);
        }
    }

    /// Plans beside each other, from the left.
    pub fn row(plans: &[Def]) -> Drawing {
        let mut p = Paper::new();
        for (i, d) in plans.iter().enumerate() {
            p.plan(v(NEXT * i as f64, 0.0), d);
        }
        p.d
    }
}

fn ring(p: &[Vec2]) -> EntityKind {
    EntityKind::LwPolyline(LwPolyline {
        vertices: p.iter().map(|p| PolyVertex::new(*p)).collect(),
        closed: true,
        const_width: 0.0,
        elevation: 0.0,
        plinegen: false,
    })
}

const DAY: [&str; 3] = ["LIVING ROOM", "KITCHEN", "STUDY"];
const NIGHT: [&str; 3] = ["HALL", "BEDROOM 1", "BEDROOM 2"];

/// Ground floor 3.00 m high and one over it.
pub fn two() -> Vec<Def> {
    vec![floor("GROUND FLOOR", &["+0.00"], DAY, Some((17, "UP"))), floor("LEVEL 2", &["+3.00"], NIGHT, Some((17, "DN")))]
}

/// A high ground floor and one plan for the two storeys over it.
pub fn typical() -> Vec<Def> {
    vec![floor("GROUND FLOOR", &["+0.00"], DAY, Some((20, "UP"))), floor("TYPICAL FLOOR, LEVELS 2-3", &["+3.60", "+6.60"], NIGHT, Some((17, "UP")))]
}

/// A basement under two storeys.
pub fn basement() -> Vec<Def> {
    vec![
        floor("BASEMENT", &["-2.80"], ["CELLAR", "STORAGE", "PLANT ROOM"], Some((16, "UP"))),
        floor("GROUND FLOOR", &["+0.00"], DAY, Some((17, "UP"))),
        floor("LEVEL 2", &["+3.00"], NIGHT, Some((17, "DN"))),
    ]
}

/// The right half of both storeys 1.40 m lower than the left one: three half stairs.
pub fn split() -> Vec<Def> {
    let half = |title: &str, names: [&str; 2], marks: [&str; 2], opens: &[(char, f64, f64)], stairs: Vec<StairDef>| {
        let ground = title.contains("GROUND");
        Def {
            title: title.into(),
            walls: vec![
                wall(
                    0.0,
                    0.1,
                    12.0,
                    0.1,
                    0.2,
                    if ground { &[('d', 1.0, 2.0), ('w', 3.0, 5.0), ('w', 8.5, 10.5)] } else { &[('w', 2.0, 4.0), ('w', 8.5, 10.5)] },
                ),
                wall(0.0, 7.9, 12.0, 7.9, 0.2, &[('w', 1.0, 3.0), ('w', 8.5, 10.5)]),
                wall(0.1, 0.2, 0.1, 7.8, 0.2, &[('w', 3.0, 5.0)]),
                wall(11.9, 0.2, 11.9, 7.8, 0.2, &[('w', 3.0, 5.0)]),
                wall(6.0, 0.2, 6.0, 7.8, 0.2, opens),
            ],
            texts: vec![
                (v(2.5, 4.0), names[0].into()),
                (v(2.0, 3.4), marks[0].into()),
                (v(9.0, 5.5), names[1].into()),
                (v(9.0, 4.9), marks[1].into()),
            ],
            stairs,
            ..Def::default()
        }
    };
    let stair = |fx: f64, tx: f64, y: f64, sign: &str| StairDef { foot: v(fx, y), to: v(tx, y), width: 1.0, lines: 8, sign: sign.into() };
    let up = 0.27 * 7.0;
    // Two on the low side: from the low part up to the high one, and beside it from there up to the
    // low part of the next storey. The third goes on from there on the high side, under its roof.
    let (low, high) = (6.1, 6.1 + up);
    vec![
        half(
            "GROUND FLOOR",
            ["LIVING ROOM", "FAMILY ROOM"],
            ["+0.00", "-1.40"],
            &[('p', 1.0, 2.2), ('p', 2.9, 4.1)],
            vec![stair(high, low, 1.6, "UP"), stair(low, high, 3.5, "UP")],
        ),
        half(
            "LEVEL 2",
            ["GALLERY", "BEDROOM"],
            ["+2.90", "+1.50"],
            &[('p', 4.7, 5.9)],
            vec![stair(high, low, 3.5, "DN"), stair(5.9, 5.9 - up, 5.3, "UP")],
        ),
    ]
}
