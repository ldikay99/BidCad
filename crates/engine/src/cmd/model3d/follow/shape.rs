//! Where the forms made from a plan are: outlines and paths compared in the plan, whatever corner
//! they start at and however far they are from their insertion point.

use bidcad_doc::{Model3d, Opening3d, Profile3d, Shape3d, WallSide};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3, shoelace};

use crate::cmd::model3d::{wallpath::WallPath, xf};

/// Most corners of outlines that are compared from every corner.
const MAX_TURNS: usize = 2_000;

/// A placement that only turns in the plan and moves.
pub fn is_upright(m: &Mat4) -> bool {
    let r = &m.m;
    let small = |v: f64| v.abs() <= 1e-9;
    small(r[0][2])
        && small(r[1][2])
        && small(r[2][0])
        && small(r[2][1])
        && small(r[2][2] - 1.0)
        && small(r[0][0] - r[1][1])
        && small(r[0][1] + r[1][0])
        && small(r[0][0].hypot(r[1][0]) - 1.0)
}

/// The part of a definition that says where it lies, for what is drawn in its place.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// Its place is its insertion point.
    Point,
    Area {
        outer: Vec<PolyVertex>,
        holes: Vec<Vec<PolyVertex>>,
    },
    Path {
        verts: Vec<PolyVertex>,
        closed: bool,
    },
    Line(Vec<Vec3>),
}

pub fn form(s: &Shape3d) -> Form {
    match s {
        Shape3d::Extrude { profile, .. } | Shape3d::Slab { profile, .. } => Form::Area { outer: profile.outer.clone(), holes: profile.holes.clone() },
        Shape3d::Roof { outline, .. } => Form::Area { outer: outline.clone(), holes: Vec::new() },
        Shape3d::Wall { path, closed, .. } => Form::Path { verts: path.clone(), closed: *closed },
        Shape3d::Railing { path, .. } | Shape3d::Run { path, .. } => Form::Line(path.clone()),
        _ => Form::Point,
    }
}

/// Put a form in a definition of the same kind.
pub fn set_form(s: &mut Shape3d, f: Form) {
    match (s, f) {
        (Shape3d::Extrude { profile, .. } | Shape3d::Slab { profile, .. }, Form::Area { outer, holes }) => *profile = Profile3d { outer, holes },
        (Shape3d::Roof { outline, .. }, Form::Area { outer, .. }) => *outline = outer,
        (Shape3d::Wall { path, closed, .. }, Form::Path { verts, closed: c }) => (*path, *closed) = (verts, c),
        (Shape3d::Railing { path, .. } | Shape3d::Run { path, .. }, Form::Line(l)) => *path = l,
        _ => {}
    }
}

/// The points of a definition that say where it lies, in its own coordinates.
pub fn spots(s: &Shape3d) -> Vec<Vec3> {
    let flat = |v: &[PolyVertex]| v.iter().map(|v| v.p.to3(0.0)).collect::<Vec<_>>();
    let l = match form(s) {
        Form::Point => Vec::new(),
        Form::Area { outer, .. } => flat(&outer),
        Form::Path { verts, .. } => flat(&verts),
        Form::Line(l) => l,
    };
    if l.is_empty() { vec![Vec3::ZERO] } else { l }
}

pub fn ring_in(m: &Mat4, v: &[PolyVertex]) -> Vec<PolyVertex> {
    v.iter().map(|v| PolyVertex { p: m.apply(v.p.to3(0.0)).xy(), ..*v }).collect()
}

fn same_vertex(a: &PolyVertex, b: &PolyVertex, by: Vec2, tol: f64) -> bool {
    (a.p + by).dist(b.p) <= tol && (a.bulge - b.bulge).abs() <= 1e-6
}

/// Whether an open or closed path moved by `by` is another, corner by corner.
fn same_path(a: &[PolyVertex], b: &[PolyVertex], by: Vec2, tol: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_vertex(a, b, by, tol))
}

/// The same for an outline, whatever corner it starts at.
fn same_ring(a: &[PolyVertex], b: &[PolyVertex], by: Vec2, tol: f64) -> bool {
    let n = a.len();
    if n != b.len() {
        return false;
    }
    if n == 0 || same_path(a, b, by, tol) {
        return true;
    }
    let turned = |k: usize| a.iter().zip(b.iter().cycle().skip(k)).all(|(a, b)| same_vertex(a, b, by, tol));
    n <= MAX_TURNS && (1..n).any(turned)
}

fn middle(v: &[PolyVertex]) -> Vec2 {
    v.iter().fold(Vec2::ZERO, |s, v| s + v.p) * (1.0 / v.len().max(1) as f64)
}

/// A form where it stands in the plan.
#[derive(Clone, Debug)]
pub struct Placed {
    pub at: Mat4,
    pub form: Form,
}

impl Placed {
    pub fn of(m: &Model3d) -> Placed {
        Placed { at: m.placement, form: form(&m.shape) }
    }
    fn outer(&self) -> Vec<PolyVertex> {
        match &self.form {
            Form::Area { outer: v, .. } | Form::Path { verts: v, .. } => ring_in(&self.at, v),
            Form::Point | Form::Line(_) => Vec::new(),
        }
    }
    fn holes(&self) -> Vec<Vec<PolyVertex>> {
        match &self.form {
            Form::Area { holes, .. } => holes.iter().map(|h| ring_in(&self.at, h)).collect(),
            _ => Vec::new(),
        }
    }
    fn line(&self) -> Vec<Vec3> {
        match &self.form {
            Form::Line(l) => l.iter().map(|p| self.at.apply(*p) - Vec3::new(0.0, 0.0, self.at.m[2][3])).collect(),
            _ => Vec::new(),
        }
    }
    /// The outline without its holes, moved by `by`, is the one of `o`.
    pub fn same_outer(&self, o: &Placed, by: Vec2, tol: f64) -> bool {
        let up = |m: &Mat4| self.at.m[2].iter().zip(&m.m[2]).take(3).all(|(a, b)| (a - b).abs() <= 1e-9);
        if !up(&o.at) {
            return false;
        }
        match (&self.form, &o.form) {
            (Form::Path { closed: a, .. }, Form::Path { closed: b, .. }) => a == b && same_path(&self.outer(), &o.outer(), by, tol),
            (Form::Area { .. }, Form::Area { .. }) => same_ring(&self.outer(), &o.outer(), by, tol),
            (Form::Line(_), Form::Line(_)) => {
                let (a, b) = (self.line(), o.line());
                a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (*a + by.to3(0.0) - *b).len() <= tol)
            }
            _ => false,
        }
    }
    pub fn same_holes(&self, o: &Placed, by: Vec2, tol: f64) -> bool {
        let (a, b) = (self.holes(), o.holes());
        a.len() == b.len() && a.iter().all(|h| b.iter().any(|g| same_ring(h, g, by, tol)))
    }
    pub fn same(&self, o: &Placed, tol: f64) -> bool {
        self.same_outer(o, Vec2::ZERO, tol) && self.same_holes(o, Vec2::ZERO, tol)
    }
    /// How far it was moved to be `o`, when it is the same otherwise.
    pub fn moved_to(&self, o: &Placed, tol: f64) -> Option<Vec2> {
        let by = match (&self.form, &o.form) {
            (Form::Line(_), _) => {
                let (a, b) = (self.line(), o.line());
                (*b.first()? - *a.first()?).xy()
            }
            _ => middle(&o.outer()) - middle(&self.outer()),
        };
        (self.same_outer(o, by, tol) && self.same_holes(o, by, tol)).then_some(by)
    }
    /// The holes of `o` in this outline.
    pub fn with_holes_of(&self, o: &Placed) -> Option<Placed> {
        let back = xf::inverse(&self.at)?;
        let Form::Area { outer, .. } = &self.form else { return None };
        let holes = o.holes().iter().map(|h| ring_in(&back, h)).collect();
        Some(Placed { at: self.at, form: Form::Area { outer: outer.clone(), holes } })
    }
    pub fn moved(&self, by: Vec2) -> Placed {
        Placed { at: xf::translate(by.to3(0.0)).mul(&self.at), form: self.form.clone() }
    }
    /// The path of a wall in the plan.
    pub fn path(&self) -> WallPath {
        WallPath::new(&self.outer(), matches!(self.form, Form::Path { closed: true, .. }))
    }
}

/// The wall `new` written as `old` is: going the same way and, when it closes, from the same
/// corner. The recognition may take the same wall from its other end.
pub fn as_before(new: &mut Model3d, old: &Model3d) {
    if new.placement == old.placement && new.shape == old.shape {
        return;
    }
    let (a, b) = (Placed::of(old).outer(), Placed::of(new).outer());
    let (Some(a0), Some(a1), Some(b0), Some(b1)) = (a.first(), a.last(), b.first(), b.last()) else { return };
    let Shape3d::Wall { path, closed, side, openings, .. } = &mut new.shape else { return };
    if *closed {
        let area = |v: &[PolyVertex]| shoelace(&v.iter().map(|v| v.p).collect::<Vec<_>>());
        if area(&a) * area(&b) < 0.0 {
            turn_back(path, true, side, openings);
        }
        let near = |v: &PolyVertex| new.placement.apply(v.p.to3(0.0)).xy().dist(a0.p);
        let first = path.iter().enumerate().min_by(|x, y| near(x.1).total_cmp(&near(y.1))).map_or(0, |x| x.0);
        let w = WallPath::new(path, true);
        let from = w.starts.get(first).copied().unwrap_or(0.0);
        let first = first.min(path.len());
        path.rotate_left(first);
        for o in openings.iter_mut() {
            o.offset = if o.offset + 1e-9 >= from { o.offset - from } else { o.offset - from + w.length };
        }
    } else if a0.p.dist(b1.p) + a1.p.dist(b0.p) < a0.p.dist(b0.p) + a1.p.dist(b1.p) {
        turn_back(path, false, side, openings);
    }
    // The insertion point is the first corner, as the recognition writes it.
    let first = path.first().map_or(Vec2::ZERO, |v| v.p);
    if first != Vec2::ZERO {
        path.iter_mut().for_each(|v| v.p -= first);
        new.placement = new.placement.mul(&xf::translate(first.to3(0.0)));
    }
}

/// Give a plant the way of growing of `old`: the recognition takes the number it grows from out of
/// where it stands, and nobody sets it by hand.
pub fn same_growth(new: &mut Model3d, old: &Model3d) {
    const SEED: &str = "seed";
    let (Shape3d::Component { id, params, .. }, Shape3d::Component { id: was, params: of, .. }) = (&mut new.shape, &old.shape) else { return };
    if id != was {
        return;
    }
    match of.get(SEED) {
        Some(v) => params.insert(SEED.into(), *v),
        None => params.remove(SEED),
    };
}

fn turn_back(path: &mut Vec<PolyVertex>, closed: bool, side: &mut WallSide, openings: &mut [Opening3d]) {
    let length = WallPath::new(path, closed).length;
    let n = path.len();
    let bulge = |i: usize| -> f64 {
        // The stretch that arrives at a corner is the one that leaves it now.
        let k = if i == 0 { if closed { n.checked_sub(1) } else { None } } else { i.checked_sub(1) };
        k.and_then(|k| path.get(k)).map_or(0.0, |v| -v.bulge)
    };
    let turned: Vec<PolyVertex> = path.iter().enumerate().rev().map(|(i, v)| PolyVertex { bulge: bulge(i), ..*v }).collect();
    *path = turned;
    *side = match side {
        WallSide::Left => WallSide::Right,
        WallSide::Center => WallSide::Center,
        WallSide::Right => WallSide::Left,
    };
    for o in openings {
        o.offset = length - o.offset - o.width;
        (o.hinge_end, o.swing_right) = (!o.hinge_end, !o.swing_right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bidcad_doc::{Category3d, OpeningKind};

    fn wall(path: &[(f64, f64, f64)], closed: bool) -> Model3d {
        let path = path.iter().map(|(x, y, b)| PolyVertex::with_bulge(Vec2::new(*x, *y), *b)).collect();
        let door = Opening3d { kind: OpeningKind::Door, offset: 1.0, width: 0.9, height: 2.1, ..Opening3d::default() };
        let shape = Shape3d::Wall { path, closed, thickness: 0.2, height: 2.7, side: WallSide::Left, openings: vec![door] };
        Model3d::new("Wall", Category3d::Wall, shape)
    }

    fn door(m: &Model3d) -> (Vec2, Vec2, bool) {
        let Shape3d::Wall { openings, .. } = &m.shape else { panic!() };
        let o = &openings[0];
        let (p, along) = Placed::of(m).path().at(o.offset + o.width / 2.0).unwrap();
        let hinge = if o.hinge_end { along } else { along * -1.0 };
        (p, hinge, (along.perp().dot(Vec2::Y) > 0.0) != o.swing_right)
    }

    #[test]
    fn a_wall_taken_from_its_other_end_is_the_same_wall() {
        let old = wall(&[(0.0, 0.0, 0.0), (4.0, 0.0, 0.5), (8.0, 0.0, 0.0)], false);
        let mut new = old.clone();
        let Shape3d::Wall { path, side, openings, .. } = &mut new.shape else { panic!() };
        turn_back(path, false, side, openings);
        assert_ne!(new, old);
        assert_eq!(door(&new).1, door(&old).1);
        as_before(&mut new, &old);
        assert!(Placed::of(&new).same(&Placed::of(&old), 1e-9), "{new:?}");
        assert!(door(&new).0.dist(door(&old).0) < 1e-9 && door(&new).1.dist(door(&old).1) < 1e-9 && door(&new).2 == door(&old).2);
    }

    #[test]
    fn a_closed_wall_starts_where_it_started() {
        let old = wall(&[(0.0, 0.0, 0.0), (4.0, 0.0, 0.3), (4.0, 3.0, 0.0), (0.0, 3.0, 0.0)], true);
        for back in [false, true] {
            let mut new = old.clone();
            let Shape3d::Wall { path, side, openings, .. } = &mut new.shape else { panic!() };
            let w = WallPath::new(path, true);
            let from = w.starts[2];
            path.rotate_left(2);
            openings[0].offset += w.length - from;
            if back {
                turn_back(path, true, side, openings);
            }
            as_before(&mut new, &old);
            assert!(Placed::of(&new).same(&Placed::of(&old), 1e-9), "{back} {new:?}");
            assert!(door(&new).0.dist(door(&old).0) < 1e-9 && door(&new).2 == door(&old).2, "{back}");
        }
    }

    #[test]
    fn outlines_are_the_same_from_any_corner() {
        let slab = |v: &[(f64, f64)]| {
            let outer = v.iter().map(|(x, y)| PolyVertex::new(Vec2::new(*x, *y))).collect();
            Placed::of(&Model3d::new("Floor", Category3d::Floor, Shape3d::Slab { profile: Profile3d { outer, holes: Vec::new() }, thickness: 0.1 }))
        };
        let a = slab(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]);
        let b = slab(&[(4.0, 3.0), (0.0, 3.0), (0.0, 0.0), (4.0, 0.0)]);
        assert!(a.same(&b, 1e-9));
        assert!(a.moved(Vec2::new(1.0, 2.0)).moved_to(&b, 1e-9).unwrap().dist(Vec2::new(-1.0, -2.0)) < 1e-12);
        let wider = slab(&[(0.0, 0.0), (5.0, 0.0), (5.0, 3.0), (0.0, 3.0)]);
        assert!(!a.same(&wider, 1e-9) && a.moved_to(&wider, 1e-9).is_none());
    }
}
