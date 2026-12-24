//! Plans as they come from paper: nothing says which lines are walls. A house of our own is drawn
//! in the ways such sheets are drawn, and what is recognised is measured against it.

use bidcad_doc::{Arc, Circle, Common, EntityKind, Hatch, HatchLoop, OpeningKind, Shape3d, Space};
use bidcad_geom::{PolyVertex, Vec2};
use bidcad_scene::plan::{PlanOptions, PlanResult, recognise};

use super::plan::{Pen, is_window, opens, seg, text, v, walls};

/// How the walls are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    /// Filled on a layer named after the fill.
    Filled,
    /// Their outline only.
    Outline,
    /// A closed outline for every piece; leaves drawn as boxes, and a line over each threshold.
    Pieces,
}

#[derive(Clone, Copy)]
struct Style {
    look: Look,
    /// Everything on one layer.
    one: bool,
    /// The sheet is turned by this many degrees.
    turn: f64,
    unit: i64,
}

const PLAIN: Style = Style { look: Look::Filled, one: false, turn: 0.0, unit: 4 };

/// A piece of wall: ends of the axis and thickness.
type Piece = (Vec2, Vec2, f64);

struct Paper {
    p: Pen,
    s: Style,
    walls: Vec<Piece>,
    doors: Vec<(Vec2, Vec2)>,
    windows: Vec<(Vec2, Vec2)>,
}

/// What stands in a wall, by its distances along the axis.
#[derive(Clone, Copy)]
enum In {
    Window(f64, f64),
    /// Hinged at its start or end, opening to the left or to the right of the wall's direction.
    Door(f64, f64, bool, bool),
}

impl Paper {
    fn new(s: Style) -> Paper {
        Paper { p: Pen::new(s.unit), s, walls: Vec::new(), doors: Vec::new(), windows: Vec::new() }
    }
    fn layer(&self, name: &'static str) -> &'static str {
        if self.s.one { "PDF Black 0.18 mm" } else { name }
    }
    fn to(&self, p: Vec2) -> Vec2 {
        p.rotate(self.s.turn.to_radians())
    }
    fn line(&mut self, a: Vec2, b: Vec2) {
        let l = self.layer("PDF Black 0.18 mm");
        self.p.line(l, self.to(a), self.to(b));
    }
    fn ring(&mut self, q: &[Vec2]) {
        let q: Vec<Vec2> = q.iter().map(|p| self.to(*p)).collect();
        self.p.poly(self.layer("PDF Black 0.18 mm"), &q, true, 0.0);
    }
    fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.ring(&[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]);
    }
    fn text(&mut self, at: Vec2, h: f64, value: &str) {
        self.p.text("PDF Text", self.to(at), h, value);
    }
    fn fill(&mut self, q: &[Vec2]) {
        let k = self.p.k;
        let vertices = q.iter().map(|p| PolyVertex::new(self.to(*p) * k)).collect();
        let l = self.layer("PDF Fill black");
        let h = Hatch {
            pattern: "SOLID".into(),
            solid: true,
            loops: vec![HatchLoop { vertices, outer: true, sources: Vec::new() }],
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
        self.p.add(l, EntityKind::Hatch(h));
    }
    fn wall(&mut self, a: Vec2, b: Vec2, t: f64, longer: [f64; 2], list: &[In]) {
        let len = a.dist(b);
        let d = (b - a).normalized();
        let at = |s: f64, off: f64| a + d * s + d.perp() * off;
        let mut from = -longer[0];
        for x in list {
            let (s0, s1) = match *x {
                In::Window(s0, s1) => {
                    for off in [-t / 2.0, -0.03, 0.03, t / 2.0] {
                        self.line(at(s0, off), at(s1, off));
                    }
                    self.windows.push((at(s0, 0.0), at(s1, 0.0)));
                    (s0, s1)
                }
                In::Door(s0, s1, first, left) => {
                    let side = if left { t / 2.0 } else { -t / 2.0 };
                    let (h, j) = if first { (s0, s1) } else { (s1, s0) };
                    let (hinge, jamb, open) = (at(h, side), at(j, side), at(h, side + side.signum() * (s1 - s0)));
                    self.line(hinge, open);
                    if self.s.look == Look::Pieces {
                        let u = (jamb - hinge).normalized() * 0.04;
                        self.line(open, open + u);
                        self.line(open + u, hinge + u);
                        self.line(hinge, jamb);
                    }
                    let (p, q) = if (jamb - hinge).cross(open - hinge) > 0.0 { (jamb, open) } else { (open, jamb) };
                    let (h2, p2, q2) = (self.to(hinge), self.to(p), self.to(q));
                    let l = self.layer("PDF Black 0.18 mm");
                    self.p.arc(l, h2, s1 - s0, h2.angle_to(p2), h2.angle_to(q2));
                    self.doors.push((at(s0, 0.0), at(s1, 0.0)));
                    (s0, s1)
                }
            };
            self.walls.push((at(from, 0.0), at(s0, 0.0), t));
            from = s1;
        }
        self.walls.push((at(from, 0.0), at(len + longer[1], 0.0), t));
    }
    /// Put the walls on the paper in the style.
    fn draw_walls(&mut self) {
        let boxes: Vec<[Vec2; 4]> = self
            .walls
            .iter()
            .map(|(a, b, t)| {
                let n = (*b - *a).normalized().perp() * (t / 2.0);
                [*a - n, *b - n, *b + n, *a + n]
            })
            .collect();
        match self.s.look {
            Look::Filled => boxes.iter().for_each(|b| self.fill(b)),
            Look::Pieces => boxes.iter().for_each(|b| self.ring(b)),
            Look::Outline => {
                for (a, b) in union(&boxes) {
                    let l = self.layer("PDF Black 0.35 mm");
                    self.p.line(l, self.to(a), self.to(b));
                }
            }
        }
    }
    fn run(&self) -> PlanResult {
        recognise(&self.p.d, &PlanOptions::default())
    }
}

/// The outline of boxes that overlap: their edges without what lies in another one.
fn union(boxes: &[[Vec2; 4]]) -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    for (i, q) in boxes.iter().enumerate() {
        for k in 0..4 {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            let len = a.dist(b);
            let d = (b - a).normalized();
            let mut cut: Vec<(f64, f64)> = Vec::new();
            for (j, o) in boxes.iter().enumerate().filter(|(j, _)| *j != i) {
                // An edge that lies on an edge of an earlier one is not drawn twice.
                let e = if j < i { 1e-6 } else { -1e-6 };
                let (mut t0, mut t1) = (0.0f64, len);
                for m in 0..4 {
                    let (p, n) = (o[m], (o[(m + 1) % 4] - o[m]).normalized().perp());
                    let (at, slope) = (n.dot(a - p) + e, n.dot(d));
                    if slope.abs() < 1e-9 {
                        if at < 0.0 {
                            t1 = -1.0;
                        }
                    } else if slope > 0.0 {
                        t0 = t0.max(-at / slope);
                    } else {
                        t1 = t1.min(-at / slope);
                    }
                }
                if t1 - t0 > 1e-5 {
                    cut.push((t0, t1));
                }
            }
            cut.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut at = 0.0;
            for (x, y) in cut.into_iter().chain([(len, len)]) {
                if x > at + 1e-5 {
                    out.push((a + d * at, a + d * x));
                }
                at = f64::max(at, y);
            }
        }
    }
    out
}

/// A house with thick outer walls, one of them slanted, thin partitions, dimension chains, floor
/// boards and furniture along the walls.
fn house(s: Style) -> Paper {
    use In::{Door, Window};
    let mut p = Paper::new(s);
    let (t, h) = (0.35, 0.175);
    p.wall(v(0.0, 0.0), v(12.0, 0.0), t, [h, h], &[Window(1.0, 2.4), Door(5.0, 5.95, true, true), Window(8.0, 10.0)]);
    p.wall(v(12.0, 0.0), v(12.0, 5.0), t, [0.0, 0.06], &[Window(1.5, 3.0)]);
    p.wall(v(12.0, 5.0), v(8.0, 9.0), t, [0.05, 0.05], &[Window(1.5, 3.2)]);
    p.wall(v(8.0, 9.0), v(0.0, 9.0), t, [0.05, h], &[Window(1.2, 2.5), Window(4.8, 6.3)]);
    p.wall(v(0.0, 9.0), v(0.0, 0.0), t, [0.0, 0.0], &[Window(1.6, 3.1), Window(6.0, 7.5)]);
    p.wall(v(0.0, 4.6), v(7.0, 4.6), 0.1, [-h, 0.05], &[Door(2.5, 3.3, true, true), Door(5.2, 6.0, false, false)]);
    p.wall(v(4.2, 4.6), v(4.2, 9.0), 0.1, [-0.05, -h], &[]);
    p.wall(v(7.0, h), v(7.0, 9.0), 0.075, [0.0, -h], &[Door(2.4, 3.2, true, true), Door(5.6, 6.4, false, true)]);
    p.wall(v(7.0, 4.0), v(12.0, 4.0), 0.075, [-0.0375, -h], &[Door(1.2, 2.0, true, false)]);
    p.wall(v(9.6, 4.0), v(9.6, 7.4), 0.075, [-0.0375, -0.21], &[Door(0.6, 1.4, true, true)]);
    p.draw_walls();
    // Two dimension chains on two sides, as far apart as the faces of a wall.
    for (y, marks) in [(-0.75, vec![-h, 1.0, 2.4, 5.0, 5.95, 8.0, 10.0, 12.0 + h]), (-1.05, vec![-h, 12.0 + h])] {
        p.line(v(-h, y), v(12.0 + h, y));
        for x in marks {
            p.line(v(x, -0.3), v(x, y - 0.1));
            p.line(v(x - 0.06, y - 0.06), v(x + 0.06, y + 0.06));
            p.text(v(x + 0.5, y + 0.04), 0.1, "1400");
        }
    }
    for x in [-0.8, -1.1] {
        p.line(v(x, -h), v(x, 9.0 + h));
        for y in [-h, 1.5, 3.0, 4.6, 5.9, 7.4, 9.0 + h] {
            p.line(v(-0.3, y), v(x - 0.1, y));
        }
    }
    // Axes with bubbles that run along the walls.
    for x in [0.0, 7.0, 12.0] {
        p.line(v(x, 9.6), v(x, 11.0));
        p.line(v(x, 9.0), v(x, 9.5));
        let c = p.to(v(x, 11.3));
        let l = p.layer("PDF Black 0.18 mm");
        p.p.circle(l, c, 0.3);
    }
    // Floor boards in the living room, cut where the rug lies.
    for i in 0..20 {
        let y = 0.36 + 0.19 * f64::from(i);
        if y < 4.5 {
            if (1.2..3.4).contains(&y) {
                p.line(v(0.55, y), v(1.2, y));
                p.line(v(3.6, y), v(6.9625, y));
            } else {
                p.line(v(h, y), v(6.9625, y));
            }
        }
    }
    // Shelves, a wardrobe, a bed, a worktop with a sink, a rug with a border, a radiator.
    p.rect(h, 0.475, h + 0.32, 2.575);
    for i in 1..6 {
        let y = 0.475 + 0.35 * f64::from(i);
        p.line(v(h, y), v(h + 0.32, y));
    }
    p.rect(2.6, 8.205, 4.1, 9.0 - h);
    p.rect(h + 0.05, 5.2, h + 2.05, 6.8);
    p.rect(h + 0.1, 5.3, h + 0.5, 5.95);
    p.rect(h + 0.1, 6.05, h + 0.5, 6.7);
    p.line(v(h + 0.8, 5.2), v(h + 0.8, 6.8));
    p.rect(4.3, 8.225, 6.9, 8.825);
    p.rect(5.2, 8.32, 5.8, 8.72);
    p.rect(1.2, 1.2, 3.6, 3.4);
    p.rect(1.28, 1.28, 3.52, 3.32);
    p.rect(7.05, 0.6, 7.45, 2.6);
    for i in 0..9 {
        let x = 10.6 + 0.13 * f64::from(i);
        p.line(v(x, 0.9), v(x, 1.9));
    }
    for (x, y, name, area) in [
        (1.5, 3.8, "LIVING ROOM", "29.7 m2"),
        (2.6, 6.2, "BEDROOM", "16.6 m2"),
        (5.4, 6.5, "KITCHEN", "11.3 m2"),
        (9.0, 2.2, "STUDY", "18.0 m2"),
        (8.2, 6.0, "BATHROOM", "10.8 m2"),
        (10.1, 4.8, "PANTRY", "4.3 m2"),
    ] {
        p.text(v(x, y), 0.18, name);
        p.text(v(x, y - 0.25), 0.14, area);
    }
    p
}

/// Metres of the walls found right, missing, and found where there is none, and where the last two
/// are.
fn measure(p: &Paper, r: &PlanResult) -> ([f64; 3], Vec<String>) {
    const STEP: f64 = 0.05;
    let found: Vec<Piece> = walls(r)
        .iter()
        .flat_map(|w| {
            w.pts
                .windows(2)
                .map(|q| {
                    let back = |a: Vec2| (a / p.p.k).rotate(-p.s.turn.to_radians());
                    (back(q[0]), back(q[1]), w.t / p.p.k)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let covered = |q: Vec2, d: Vec2, t: f64, list: &[Piece]| {
        list.iter().any(|(a, b, u)| {
            let e = (*b - *a).normalized();
            let (s, off, len) = ((q - *a).dot(e), e.cross(q - *a).abs(), a.dist(*b));
            if d.cross(e).abs() < 0.05 {
                s > -0.06 && s < len + 0.06 && off < 0.03 && (t - u).abs() < 0.02
            } else {
                s > -0.2 && s < len + 0.2 && off < u / 2.0 + 0.03
            }
        })
    };
    let share = |of: &[Piece], by: &[Piece]| {
        let (mut yes, mut no) = (0.0, 0.0);
        let mut at = Vec::new();
        for (a, b, t) in of {
            let before = no;
            let n = (a.dist(*b) / STEP).ceil().max(1.0) as usize;
            for i in 0..n {
                let q = a.lerp(*b, (i as f64 + 0.5) / n as f64);
                *if covered(q, (*b - *a).normalized(), *t, by) { &mut yes } else { &mut no } += a.dist(*b) / n as f64;
            }
            if no > before + 0.1 {
                at.push(format!("{:.2} m of {:.2},{:.2} to {:.2},{:.2} ({t:.3} thick)", no - before, a.x, a.y, b.x, b.y));
            }
        }
        (yes, no, at)
    };
    let (right, missing, mut at) = share(&p.walls, &found);
    // A wall runs over its openings.
    let open = |t: f64| p.doors.iter().chain(&p.windows).map(move |(a, b)| (*a, *b, t));
    let whole: Vec<Piece> = p.walls.iter().copied().chain([0.35, 0.1, 0.075].into_iter().flat_map(open)).collect();
    let (_, wrong, more) = share(&found, &whole);
    at.push("| wrong:".into());
    at.extend(more);
    ([right, missing, wrong], at)
}

/// What is not right about the walls, doors and windows of a style; nothing when all is well.
fn faults(name: &str, s: Style) -> Option<String> {
    let p = house(s);
    let r = p.run();
    let ([right, missing, wrong], at) = measure(&p, &r);
    let all = right + missing;
    let count = |f: &dyn Fn(OpeningKind) -> bool| opens(&r).iter().filter(|o| f(o.kind)).count();
    let found = (count(&|k| k == OpeningKind::Door), count(&is_window), r.report.rooms.len());
    let real = (p.doors.len(), p.windows.len(), 6);
    let told = r.report.assumptions.iter().any(|a| a.contains("by their shape"));
    if all > 45.0 && missing < 0.03 * all && wrong < 0.02 * all && found == real && told {
        return None;
    }
    Some(format!(
        "{name}: {right:.2} m of walls right, {missing:.2} missing, {wrong:.2} wrong; doors, windows, rooms {found:?} for {real:?}; {told}\n    missing: {}",
        at.join("\n    ")
    ))
}

#[test]
fn walls_in_every_style_without_a_layer_that_says_so() {
    let mut bad = Vec::new();
    for look in [Look::Filled, Look::Outline, Look::Pieces] {
        for one in [false, true] {
            bad.extend(faults(&format!("{look:?}, one layer: {one}"), Style { look, one, ..PLAIN }));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn walls_on_a_turned_sheet_and_in_other_units() {
    let mut bad = Vec::new();
    for (turn, unit) in [(90.0, 4), (30.0, 4), (7.3, 6), (0.0, 1), (180.0, 2)] {
        bad.extend(faults(&format!("turned {turn}, unit {unit}"), Style { look: Look::Outline, one: true, turn, unit }));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Where no layer says it, boards and beds make no stairs, tables or chairs, and the answer says
/// what stays as lines.
#[test]
fn nothing_is_made_up_where_no_layer_says_it() {
    for look in [Look::Filled, Look::Outline, Look::Pieces] {
        let r = house(Style { look, one: true, ..PLAIN }).run();
        let stairs = r.objects.iter().filter(|x| matches!(x.model.shape, Shape3d::Stair { .. })).count();
        let tables = r.report.counts.iter().filter(|(k, _)| k.contains("tables") || k.contains("seats")).count();
        assert_eq!((stairs, tables), (0, 0), "{look:?} {:?}", r.report.counts);
    }
}

/// Lines that are no plan: found out in bounded work, and nothing is made of them.
#[test]
fn rows_of_lines_and_broken_numbers_are_no_walls() {
    for (columns, one) in [(3, true), (10, true), (10, false)] {
        let mut boards = Paper::new(Style { one, ..PLAIN });
        for i in 0..200 * columns {
            let (x, y) = (9.0 * f64::from(i / 200), 0.2 * f64::from(i % 200));
            boards.line(v(x, y), v(x + 8.0, y));
        }
        let r = boards.run();
        assert!(walls(&r).is_empty(), "{columns} fields of boards: {:?} {:#?}", r.report.counts, r.report.assumptions);
    }
    // Numbers at both ends of what a drawing can hold, in lines, arcs, circles and texts. The
    // drawing may refuse some; what it takes must give a result with numbers in it.
    let mut odd = house(Style { look: Look::Outline, one: true, ..PLAIN });
    for x in [f64::NAN, f64::INFINITY, 1e300, -1e12, 1e9, -1e7, 1e5, 1e-300, 0.0] {
        let circle = Circle { center: v(1.0, x).to3(0.0), radius: x };
        for kind in [
            seg(v(x, 0.0), v(1.0, x)),
            seg(v(x, x), v(x, x)),
            EntityKind::Arc(Arc { center: v(x, 1.0).to3(0.0), radius: x, start: x, end: 1.0 }),
            EntityKind::Circle(circle),
            EntityKind::Text(text(v(x, x), x, "HALL")),
        ] {
            let _ = odd.p.d.add(&Space::Model, Common { layer: "PDF Text".into(), ..Common::default() }, kind);
        }
    }
    odd.p.run();
}
