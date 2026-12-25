//! What a sheet draws of kitchens, baths and closets is what is made: every part of it, on the side
//! it is used from, with doors that can open. What the sheet does not draw is said.

use bidcad_doc::Shape3d;
use bidcad_geom::Vec2;
use bidcad_scene::plan::{PlanObject, PlanResult};

use super::plan::{Pen, components, v};

/// The layer everything but the walls is on: it says nothing.
const INK: &str = "PDF Blue 0.18 mm";

/// Draws in the frame of a piece: from the middle of its back, turned.
struct Piece<'a> {
    p: &'a mut Pen,
    at: Vec2,
    turn: f64,
}

impl Piece<'_> {
    fn to(&self, x: f64, y: f64) -> Vec2 {
        self.at + v(x, y).rotate(self.turn.to_radians())
    }
    fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let q = [self.to(x0, y0), self.to(x1, y0), self.to(x1, y1), self.to(x0, y1)];
        self.p.poly(INK, &q, true, 0.0);
    }
    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.p.line(INK, self.to(x0, y0), self.to(x1, y1));
    }
    /// A circle as a PDF gives a small one: ten short strokes.
    fn dot(&mut self, x: f64, y: f64, r: f64) {
        let q: Vec<Vec2> = (0..10).map(|i| f64::from(i) * std::f64::consts::TAU / 10.0).map(|a| self.to(x + r * a.cos(), y + r * a.sin())).collect();
        self.p.poly(INK, &q, true, 0.0);
    }
    /// A box with round corners.
    fn soft(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: f64) {
        let corner = [(x1 - c, y1 - c), (x0 + c, y1 - c), (x0 + c, y0 + c), (x1 - c, y0 + c)];
        let at = |i: usize| f64::from(i as u32) * std::f64::consts::FRAC_PI_2 / 4.0;
        let q: Vec<Vec2> = corner
            .iter()
            .enumerate()
            .flat_map(|(k, (x, y))| (0..5).map(move |i| (*x, *y, at(4 * k + i))))
            .map(|(x, y, a)| self.to(x + c * a.cos(), y + c * a.sin()))
            .collect();
        self.p.poly(INK, &q, true, 0.0);
    }
    fn shower(&mut self, w: f64, d: f64) {
        self.rect(-w / 2.0, 0.0, w / 2.0, d);
        for (x, y) in [(-1.0, 0.04), (1.0, 0.04), (-1.0, d - 0.04), (1.0, d - 0.04)] {
            self.line(x * (w / 2.0 - 0.04), y, x * 0.03, d / 2.0 + if y < d / 2.0 { -0.03 } else { 0.03 });
        }
        self.dot(0.0, d / 2.0, 0.045);
    }
    fn tub(&mut self) {
        self.rect(-0.85, 0.0, 0.85, 0.78);
        self.soft(-0.77, 0.08, 0.77, 0.7, 0.25);
        self.dot(0.6, 0.39, 0.03);
    }
    fn toilet(&mut self) {
        self.rect(-0.19, 0.0, 0.19, 0.17);
        let q: Vec<Vec2> =
            (0..20).map(|i| f64::from(i) * std::f64::consts::TAU / 20.0).map(|a| self.to(0.18 * a.cos(), 0.44 + 0.26 * a.sin())).collect();
        self.p.poly(INK, &q, true, 0.0);
    }
    fn wardrobe(&mut self, w: f64) {
        self.rect(-w / 2.0, 0.0, w / 2.0, 0.6);
        self.line(-w / 2.0, 0.56, w / 2.0, 0.56);
        self.line(0.04 - w / 2.0, 0.29, w / 2.0 - 0.04, 0.29);
        let mut x = 0.1 - w / 2.0;
        while x < w / 2.0 - 0.1 {
            self.line(x, 0.09, x + 0.025, 0.49);
            x += 0.115;
        }
    }
    /// A bed with two pillows and a box with a lamp on either side.
    fn bed(&mut self) {
        self.rect(-0.9, 0.0, 0.9, 2.1);
        self.soft(-0.8, 0.1, -0.1, 0.5, 0.06);
        self.soft(0.1, 0.1, 0.8, 0.5, 0.06);
        self.line(-0.9, 0.7, 0.9, 0.7);
        for x in [-1.15, 1.15] {
            self.rect(x - 0.22, 0.0, x + 0.22, 0.42);
            self.p.circle(INK, self.to(x, 0.21), 0.11);
        }
    }
}

fn shell(w: f64, h: f64, name: &str) -> Pen {
    let mut p = Pen::new(4);
    p.rect("WALL", v(-0.2, -0.2), v(w + 0.2, h + 0.2));
    p.rect("WALL", v(0.0, 0.0), v(w, h));
    p.text("PDF Text", v(w * 0.5, h * 0.62), 0.12, name);
    p
}

fn on(p: &mut Pen, x: f64, y: f64, turn: f64) -> Piece<'_> {
    Piece { p, at: v(x, y), turn }
}

fn one<'a>(r: &'a PlanResult, id: &str) -> &'a PlanObject {
    let l = components(r, id);
    assert_eq!(l.len(), 1, "{id}: {:?}", all(r));
    l[0]
}

/// What was found, for the messages.
fn all(r: &PlanResult) -> Vec<String> {
    let at = |o: &PlanObject| format!("{:.2},{:.2}", o.model.placement.m[0][3], o.model.placement.m[1][3]);
    let things = r.objects.iter().filter_map(|o| match &o.model.shape {
        Shape3d::Component { id, params, .. } if !id.starts_with("lamp") => Some(format!("{id} at {} to {:?} {params:?}", at(o), front(o))),
        _ => None,
    });
    let stay = r.report.unsure.iter().map(|u| format!("stays: {} {:?} {:.2}", u.what, u.line, u.thickness));
    let rooms = r.report.rooms.iter().map(|q| format!("{} {:.2} m2 of storey {}", q.name, q.area, q.level));
    things.chain(stay).chain(rooms).chain(r.report.warnings.iter().cloned()).collect()
}

fn param(o: &PlanObject, name: &str) -> Option<f64> {
    let Shape3d::Component { params, .. } = &o.model.shape else { return None };
    params.get(name).copied()
}

fn front(o: &PlanObject) -> Vec2 {
    v(o.model.placement.m[0][1], o.model.placement.m[1][1])
}

fn says(r: &PlanResult, what: &str) -> bool {
    r.report.assumptions.iter().any(|a| a.contains(what))
}

/// A shower in the corner beside a tub: one steps in where nothing stands. The tub between it and
/// the wall is built in; one with free ends is not.
#[test]
fn a_shower_opens_to_its_free_side() {
    for turn in [0.0, 90.0, 180.0, 270.0] {
        let mut p = Pen::new(4);
        let at = |x: f64, y: f64| v(x, y).rotate(f64::to_radians(turn));
        p.poly("WALL", &[at(-0.2, -0.2), at(2.9, -0.2), at(2.9, 2.45), at(-0.2, 2.45)], true, 0.0);
        p.poly("WALL", &[at(0.0, 0.0), at(2.7, 0.0), at(2.7, 2.25), at(0.0, 2.25)], true, 0.0);
        p.text("PDF Text", at(1.4, 1.5), 0.12, "BATHROOM");
        let (a, b) = (at(0.485, 0.0), at(1.84, 0.0));
        on(&mut p, a.x, a.y, turn).shower(0.97, 1.0);
        on(&mut p, b.x, b.y, turn).tub();
        let r = p.run();
        let s = one(&r, "shower");
        assert!(front(s).dist(at(0.0, 1.0)) < 1e-6, "turned {turn}: {:?}", all(&r));
        assert_eq!(param(s, "doors"), None, "turned {turn}");
        assert!(!s.model.info.contains_key("doubt"), "turned {turn}: {:?}", s.model.info);
        assert!(matches!(&one(&r, "bathtub").model.shape, Shape3d::Component { id, .. } if id == "bathtub.builtin"), "turned {turn}");
    }
    let mut p = shell(4.0, 3.0, "BATHROOM");
    on(&mut p, 2.0, 0.0, 0.0).tub();
    assert!(matches!(&one(&p.run(), "bathtub").model.shape, Shape3d::Component { id, .. } if id == "bathtub"));
}

/// Doors slide where something stands before them, and the answer says so.
#[test]
fn doors_without_room_before_them_slide() {
    // A toilet stands 18 cm before the shower across the end of the room.
    let mut p = shell(2.7, 1.5, "BATHROOM");
    on(&mut p, 2.7, 0.75, 90.0).shower(1.5, 0.85);
    on(&mut p, 1.48, 1.5, 180.0).toilet();
    let r = p.run();
    let s = one(&r, "shower");
    assert!(front(s).dist(v(-1.0, 0.0)) < 1e-6, "{:?}", front(s));
    assert_eq!(param(s, "doors"), Some(1.0));
    assert!(says(&r, "1 closet or shower was given sliding doors"), "{:?}", r.report.assumptions);
    // A box beside the bed, 13 cm before the closet; without the bed there is room.
    for bed in [true, false] {
        let mut p = shell(4.4, 4.2, "BEDROOM");
        on(&mut p, 1.45, 0.0, 0.0).wardrobe(2.9);
        if bed {
            on(&mut p, 0.0, 2.1, 270.0).bed();
        }
        let r = p.run();
        assert_eq!(param(one(&r, "wardrobe"), "doors"), bed.then_some(1.0), "bed {bed}");
        assert_eq!(says(&r, "sliding doors"), bed);
    }
    // The wall of a narrow room is in the way too.
    let mut p = shell(6.0, 1.0, "CLOSET");
    on(&mut p, 1.2, 0.0, 0.0).wardrobe(2.4);
    assert_eq!(param(one(&p.run(), "wardrobe"), "doors"), Some(1.0));
}

/// A worktop with a double sink, and round the corner a row of a refrigerator, an oven and two tall
/// cabinets. Wall cabinets are not drawn: they are added, and said.
#[test]
fn every_unit_of_a_kitchen_is_made() {
    let mut p = shell(5.0, 4.4, "KITCHEN");
    let mut k = on(&mut p, 3.0, 4.4, 180.0);
    k.rect(-1.36, 0.0, 2.0, 0.62);
    k.line(-1.36, 0.595, 2.0, 0.595);
    k.soft(-0.4, 0.09, 0.39, 0.52, 0.04);
    k.soft(-0.37, 0.12, -0.01, 0.49, 0.06);
    k.soft(0.02, 0.12, 0.36, 0.49, 0.06);
    k.dot(-0.19, 0.3, 0.03);
    k.dot(0.19, 0.3, 0.03);
    k.dot(0.0, 0.06, 0.028);
    k.line(0.0, 0.06, 0.0, 0.26);
    let mut k = on(&mut p, 5.0, 2.91, 90.0);
    k.rect(-1.49, 0.0, 1.49, 0.64);
    k.line(-1.49, 0.61, 1.49, 0.61);
    for x in [-0.59, 0.01, 0.61] {
        k.line(x, 0.0, x, 0.64);
    }
    k.line(-1.49, 0.0, -0.59, 0.61);
    k.line(-1.49, 0.61, -0.59, 0.0);
    k.soft(-0.55, 0.06, -0.03, 0.56, 0.02);
    k.soft(-0.51, 0.1, -0.07, 0.48, 0.02);
    k.line(0.01, 0.61, 0.61, 0.0);
    k.line(0.61, 0.61, 1.49, 0.0);
    let (a, b) = (k.to(-1.12, 0.655), k.to(-0.38, 0.655));
    p.text("PDF Text", a, 0.09, "FR");
    p.text("PDF Text", b, 0.09, "OV");
    let r = p.run();
    let base = one(&r, "cabinet.base");
    assert_eq!(param(base, "sink"), Some(1.0), "{:?}", base.model);
    let x = param(base, "sink_x").unwrap() / p.k;
    assert!((x + 0.325).abs() < 0.02, "the sink is {x} from the middle");
    assert!(front(base).dist(v(0.0, -1.0)) < 1e-6);
    one(&r, "refrigerator");
    one(&r, "oven");
    let tall = components(&r, "cabinet.tall");
    let mut wide: Vec<f64> = tall.iter().filter_map(|o| param(o, "w")).map(|w| (w / p.k * 100.0).round() / 100.0).collect();
    wide.sort_by(f64::total_cmp);
    assert_eq!(wide, [0.6, 0.6, 0.88]);
    assert!(tall.iter().all(|o| front(o).dist(v(-1.0, 0.0)) < 1e-6));
    let over = components(&r, "cabinet.wall").len();
    assert_eq!(says(&r, "does not draw what hangs over the worktops"), over > 0, "{over}: {:?}", r.report.assumptions);
}

/// Seats at a garden table stand where they are drawn.
#[test]
fn seats_of_a_garden_table_stay_on_their_side() {
    for rows in [1, 2] {
        let mut p = shell(5.0, 4.0, "LIVING ROOM");
        let mut t = on(&mut p, 2.5, 7.0, 0.0);
        t.soft(-1.0, -0.475, 1.0, 0.475, 0.03);
        for x in [-0.62, 0.0, 0.62] {
            t.soft(x - 0.23, -0.91, x + 0.23, -0.47, 0.06);
            t.rect(x - 0.2, -0.91, x + 0.2, -0.86);
            if rows == 2 {
                t.soft(x - 0.23, 0.47, x + 0.23, 0.91, 0.06);
                t.rect(x - 0.2, 0.86, x + 0.2, 0.91);
            }
        }
        let r = p.run();
        if rows == 2 {
            assert_eq!(param(one(&r, "set.outdoor"), "seats"), Some(6.0));
            continue;
        }
        one(&r, "table.dining");
        let chairs = components(&r, "chair.dining");
        assert_eq!(chairs.len(), 3, "{:?}", r.report.counts);
        assert!(chairs.iter().all(|o| front(o).dist(v(0.0, 1.0)) < 1e-6));
    }
}

/// A basin whose tap is drawn on the side away from its wall is made to be used from the room, and
/// it is said that the two do not agree. One drawn well is certain.
#[test]
fn a_basin_drawn_the_wrong_way_round_is_a_doubt() {
    for (turn, y, sure) in [(0.0, 0.0, true), (180.0, 0.45, false)] {
        let mut p = shell(4.4, 3.2, "BATHROOM");
        let mut b = on(&mut p, 1.2, y, turn);
        b.rect(-0.3, 0.0, 0.3, 0.45);
        b.soft(-0.23, 0.07, 0.23, 0.37, 0.14);
        b.dot(0.0, 0.05, 0.022);
        let r = p.run();
        let made = one(&r, "basin");
        assert!(front(made).y > 0.9, "{:?}", all(&r));
        assert_eq!(r.report.doubtful == 0, sure, "{:?}", all(&r));
    }
}

/// What stays lines is said where a person reads it before the model is made.
#[test]
fn outlines_that_stay_lines_are_said() {
    let mut p = shell(5.0, 4.0, "HALL");
    on(&mut p, 2.5, 0.0, 0.0).rect(-0.7, 0.0, 0.7, 0.35);
    let r = p.run();
    assert_eq!(r.report.unsure.len(), 1, "{:?}", r.report.counts);
    assert!(says(&r, "1 outline is as large as a piece of furniture"), "{:?}", r.report.assumptions);
}

/// A box with a border all round is a rug when something stands on it or across its edge. Without
/// that, and in a bathroom, it stays lines, and what it may be is said.
#[test]
fn a_rug_has_a_border_and_something_on_it() {
    let rug = |p: &mut Pen, x: f64, y: f64, w: f64, d: f64| {
        on(p, x, y, 0.0).rect(-w / 2.0, -d / 2.0, w / 2.0, d / 2.0);
        on(p, x, y, 0.0).rect(0.07 - w / 2.0, 0.07 - d / 2.0, w / 2.0 - 0.07, d / 2.0 - 0.07);
    };
    let mut p = shell(6.0, 5.0, "BEDROOM");
    on(&mut p, 2.0, 5.0, 180.0).bed();
    rug(&mut p, 2.0, 3.0, 2.8, 2.2);
    let r = p.run();
    let made = one(&r, "rug");
    let size = [param(made, "w"), param(made, "d")].map(|x| x.unwrap_or(0.0));
    assert!((size[0] / p.k - 2.2).abs() < 0.03 && (size[1] / p.k - 2.8).abs() < 0.03, "{size:?}");
    one(&r, "bed.double");
    assert!(r.report.unsure.is_empty(), "{:?}", all(&r));

    let mut p = shell(6.0, 5.0, "BEDROOM");
    rug(&mut p, 3.0, 2.0, 2.1, 1.5);
    on(&mut p, 1.0, 4.6, 0.0).rect(-0.6, -0.3, 0.6, 0.3);
    let r = p.run();
    let may: Vec<Option<&str>> = r.report.unsure.iter().map(|u| u.likely.as_deref()).collect();
    assert!(components(&r, "rug").is_empty() && may.contains(&Some("rug")) && may.contains(&Some("desk")), "{:?}", all(&r));

    let mut p = shell(3.0, 3.0, "BATHROOM");
    rug(&mut p, 1.5, 1.5, 1.5, 1.4);
    let r = p.run();
    assert!(components(&r, "rug").is_empty(), "{:?}", all(&r));
}

/// A house of one room, 6.0 x 4.0 m, with a door in its south wall from `x` on.
fn with_a_door(x: f64) -> Pen {
    let mut p = Pen::new(4);
    p.rect("WALL", v(-0.2, -0.2), v(x, 0.0));
    p.rect("WALL", v(x + 0.9, -0.2), v(6.2, 0.0));
    p.rect("WALL", v(-0.2, 4.0), v(6.2, 4.2));
    p.rect("WALL", v(-0.2, 0.0), v(0.0, 4.0));
    p.rect("WALL", v(6.0, 0.0), v(6.2, 4.0));
    p.line(INK, v(x, 0.0), v(x, 0.9));
    p.arc(INK, v(x, 0.0), 0.9, 0.0, std::f64::consts::FRAC_PI_2);
    p.text("PDF Text", v(4.6, 2.4), 0.12, "HALL");
    p
}

/// Top and bottom of what has this name, in metres over the floor.
fn heights(r: &PlanResult, p: &Pen, name: &str) -> Vec<[f64; 2]> {
    let of = r.objects.iter().filter(|o| o.called == name);
    of.filter_map(|o| match &o.model.shape {
        Shape3d::Slab { thickness, .. } => Some([o.model.placement.m[2][3] / p.k, (o.model.placement.m[2][3] - thickness) / p.k]),
        _ => None,
    })
    .collect()
}

/// A box before the entrance is a step, a little over the ground, and like boxes that go on from it
/// are the slabs of a path. A box elsewhere at the house stays what is drawn.
#[test]
fn a_step_before_the_entrance_and_the_path_to_it() {
    for slabs in [1, 4] {
        let mut p = with_a_door(2.0);
        for i in 0..slabs {
            let y = -0.25 - 0.9 * f64::from(i);
            p.rect(INK, v(1.8, y - 0.6), v(3.0, y));
        }
        p.rect(INK, v(4.4, -0.85), v(5.6, -0.25));
        p.rect(INK, v(-2.0, 1.0), v(-0.8, 1.6));
        let r = p.run();
        let step = heights(&r, &p, "Entrance step");
        assert_eq!(step.len(), 1, "{:?}", all(&r));
        let ground = r.scene.ground_level;
        assert!(step[0][0] > ground + 0.01 && step[0][0] < ground + 0.1 && step[0][1] < ground, "{step:?}, ground at {ground}");
        assert_eq!(heights(&r, &p, "Path").len(), slabs as usize - 1, "{:?}", all(&r));
        let told = r.objects.iter().filter(|o| matches!(o.called.as_str(), "Entrance step" | "Path"));
        assert!(told.clone().all(|o| o.model.info.contains_key("doubt") && !o.sources.is_empty()));
        assert_eq!(told.count(), slabs as usize);
    }
}
