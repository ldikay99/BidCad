//! Things that open: which parts of an object move, how each of them moves, and which has to wait
//! for another.
//!
//! A [`Mover`] is what a person moves: a door leaf, a sash, a drawer. It has one number, its
//! share: 0 closed, 1 all open, and down to -1 for what also opens the other way. A [`Piece`] is
//! solid stuff that goes along with movers: one leaf for a door, every section for a garage door.
//! Whoever makes an object says both ([`crate::build`] and [`crate::components`]), the mesh keeps
//! the triangles of every piece apart, and nobody guesses later from the shape what may move.
//!
//! Meshes are made with their pieces where the drawing says they are. [`Piece::motion`] takes them
//! from there to any other share without making a mesh again.

mod slab;
mod swings;

use bidcad_doc::{Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec2, Vec3};

pub use slab::{Slab, Standing};
pub use swings::Swings;

use crate::build::mat;
use crate::build::opening::Fill;
use crate::build::wall::MAX_OPENINGS;
use crate::{MeshPart, SceneMesh, components};

/// A leaf that others wait for is out of their way from here on.
pub const CLEAR: f64 = 0.15;
/// What comes out through a door, as a rack through that of a dishwasher, needs it open this far.
pub const WIDE: f64 = 0.9;
/// How long it takes from closed to open, seconds.
pub const SECONDS: f64 = 0.55;
/// Shares nearer than this are the same.
pub const SAME: f64 = 1e-4;

/// What a mover is, for words like "open" and "switch on".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MoverKind {
    Leaf,
    Sash,
    Drawer,
    Lid,
    /// Curtains, blinds and roller doors: they are drawn, not opened on a hinge.
    Curtain,
    /// It moves nothing: light goes on and off.
    Lamp,
    Screen,
}

impl MoverKind {
    /// Whether it is switched on and off, not opened.
    pub fn is_switch(self) -> bool {
        matches!(self, MoverKind::Lamp | MoverKind::Screen)
    }

    /// The share of one that nobody touched, in furniture: lamps are on and curtains are drawn aside.
    pub(crate) fn usual(self) -> f64 {
        if matches!(self, MoverKind::Lamp | MoverKind::Curtain) { 1.0 } else { 0.0 }
    }
}

/// What a mover has to mind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tie {
    #[default]
    Free,
    /// It opens after that one and closes before it: the second leaf of a double door.
    After(u32),
    /// It comes out through that one, which has to be [`WIDE`] open: the rack of a dishwasher, and the
    /// seat under a lid.
    Inside(u32),
    /// The shares of all such movers of an object are at most 1 together: closet doors that slide
    /// past each other.
    Turns,
}

impl Tie {
    /// The mover it waits for, and how far that one has to be open.
    fn first(self) -> Option<(u32, f64)> {
        match self {
            Tie::After(i) => Some((i, CLEAR)),
            Tie::Inside(i) => Some((i, WIDE)),
            Tie::Free | Tie::Turns => None,
        }
    }

    /// The same among movers that come after `n` others.
    pub(crate) fn shifted(self, n: u32) -> Tie {
        match self {
            Tie::After(i) => Tie::After(i + n),
            Tie::Inside(i) => Tie::Inside(i + n),
            t => t,
        }
    }
}

/// Something a person opens, closes or switches.
#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    /// What people call it, in English.
    pub name: &'static str,
    pub kind: MoverKind,
    /// The number of its opening in the wall. In other objects the group of those that take turns.
    pub of: u32,
    /// The least share: 0, or -1 for what also opens the other way.
    pub low: f64,
    /// Where it is drawn.
    pub share: f64,
    pub tie: Tie,
    /// What it shows when it opens is made already. Otherwise the object has to be made anew when it
    /// is opened: with shelves behind its door, or with its lamp on.
    pub ready: bool,
}

/// One way of moving, in the coordinates of its piece. `p` below goes from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// About the line through `pin` along `axis`, from an angle to another.
    Turn {
        pin: Vec3,
        axis: Vec3,
        from: f64,
        to: f64,
    },
    Slide {
        by: Vec3,
    },
    /// A leaf of a folding door, the `nth` from its jamb: hinges at `first`, then every `each`
    /// along x, by turns on one face and the other: at the depths `inner` and `outer`. The leaves
    /// turn by `from` to `to`, one this way and the next the other, and the second hinge goes to
    /// `side`.
    Fold {
        first: Vec2,
        inner: f64,
        outer: f64,
        inset: f64,
        each: f64,
        nth: u32,
        side: f64,
        from: f64,
        to: f64,
    },
    /// Up a wall and round a bend: a section of a garage door, or a slat of a roller door.
    Track(Track),
    /// Drawn together towards `pin` along `axis` until this share of its length is left.
    Gather {
        pin: Vec3,
        axis: Vec3,
        left: f64,
    },
}

/// The way of a section that runs in tracks: upright at the depth `y` to the height `top`, then
/// round a bend of `radius` to the side `out`, and on level, or round and round (`coil`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub y: f64,
    pub out: f64,
    pub top: f64,
    pub radius: f64,
    pub coil: bool,
    /// Height of the lower and of the upper edge when closed.
    pub low: f64,
    pub high: f64,
    /// How far it goes along the track.
    pub lift: f64,
}

/// How far the pin of a hinge between two folding leaves is from their faces, metres.
pub(crate) const KNUCKLE: f64 = 0.003;
/// How far folding leaves turn: all but square to the opening, 6 mm apart at their hinge and two
/// centimetres at the far end, so that light falls between them.
pub(crate) const FOLDED: f64 = 1.55;

/// A way of moving for a mover: from where its share is `span[0]` to where it is `span[1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub mover: u32,
    pub way: Way,
    pub span: [f64; 2],
}

impl Step {
    pub fn new(mover: u32, way: Way) -> Step {
        Step { mover, way, span: [0.0, 1.0] }
    }

    fn at(&self, shares: &[f64]) -> Mat4 {
        let s = shares.get(self.mover as usize).copied().unwrap_or(0.0);
        let [a, b] = self.span;
        self.way.at(((s - a) / (b - a)).clamp(0.0, 1.0))
    }
}

/// A part of an object that is solid in itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// The last one applies first.
    pub steps: Vec<Step>,
    /// From the coordinates of the steps to those of the mesh.
    pub place: Mat4,
    /// Its triangles: runs of [`SceneMesh::indices`], first and count.
    pub runs: Vec<[u32; 2]>,
    /// Its lines among [`SceneMesh::edges`], first and count.
    pub edges: [u32; 2],
}

impl Track {
    /// A point at a distance along the track from the foot, depth from the wall and height, and how
    /// far the track has turned there.
    pub(crate) fn point(&self, s: f64) -> (Vec2, f64) {
        let (r, top) = (self.radius, self.top);
        if s <= top {
            return (Vec2::new(0.0, s), 0.0);
        }
        let a = (s - top) / r.max(1e-9);
        if self.coil {
            // Each turn lies in the one before.
            let r = r * (1.0 - 0.035 * a / std::f64::consts::TAU).max(0.3);
            return (Vec2::new(self.radius - r * a.cos(), top + r * a.sin()), a);
        }
        let quarter = std::f64::consts::FRAC_PI_2;
        if a <= quarter { (Vec2::new(r * (1.0 - a.cos()), top + r * a.sin()), a) } else { (Vec2::new(r + s - top - r * quarter, top + r), quarter) }
    }

    /// Its lower edge, the direction from there to the upper one and the distance.
    pub(crate) fn chord(&self, lift: f64) -> (Vec3, Vec3, f64) {
        let at = |p: Vec2| Vec3::new(0.0, self.y + self.out * p.x, p.y);
        let (a, b) = (at(self.point(self.low + lift).0), at(self.point(self.high + lift).0));
        (a, mat::unit(b - a), (b - a).len())
    }

    /// From the section when closed to where it is.
    fn at(&self, lift: f64) -> Mat4 {
        let stand = |(foot, up, long): (Vec3, Vec3, f64)| mat::basis(mat::X, up.cross(mat::X), up * long, foot);
        mat::inverse(&stand(self.chord(0.0))).map_or(Mat4::IDENTITY, |back| stand(self.chord(lift)).mul(&back))
    }
}

impl Way {
    pub fn at(&self, p: f64) -> Mat4 {
        match *self {
            Way::Turn { pin, axis, from, to } => mat::turn_about(from + (to - from) * p, axis, pin),
            Way::Slide { by } => mat::translate(by * p),
            Way::Track(t) => t.at(t.lift * p),
            Way::Gather { pin, axis, left } => {
                let k = 1.0 + (left - 1.0) * p;
                let a = mat::unit(axis);
                let col = |e: Vec3| e + a * (a.dot(e) * (k - 1.0));
                mat::translate(pin).mul(&mat::basis(col(mat::X), col(mat::Y), col(mat::Z), Vec3::ZERO)).mul(&mat::translate(-pin))
            }
            Way::Fold { first, inner, outer, inset, each, nth, side, from, to } => {
                let turn = (from + (to - from) * p) * side * each.signum();
                // Hinges as they are in the closed door: the first one stands a little in from the end.
                let hinge = |i: u32| match i {
                    0 => first,
                    i => Vec2::new(first.x + each * f64::from(i) - inset * each.signum(), if i.is_multiple_of(2) { outer } else { inner }),
                };
                let of = |i: u32| Vec2::from_angle(if i.is_multiple_of(2) { turn } else { -turn });
                let mut at = first;
                for i in 0..nth {
                    let (d, u) = (hinge(i + 1) - hinge(i), of(i));
                    at += Vec2::new(d.x * u.x - d.y * u.y, d.x * u.y + d.y * u.x);
                }
                let u = of(nth);
                let m = mat::basis(Vec3::new(u.x, u.y, 0.0), Vec3::new(-u.y, u.x, 0.0), mat::Z, at.to3(0.0));
                m.mul(&mat::translate(-hinge(nth).to3(0.0)))
            }
        }
    }
}

/// Where a piece is with these shares, in its own coordinates, from where it is closed.
pub fn chain(steps: &[Step], shares: &[f64]) -> Mat4 {
    steps.iter().fold(Mat4::IDENTITY, |m, s| m.mul(&s.at(shares)))
}

impl Piece {
    /// From where the piece is with the shares `drawn` to where it is with `now`, in the
    /// coordinates of the mesh.
    pub fn motion(&self, drawn: &[f64], now: &[f64]) -> Mat4 {
        let from = mat::inverse(&chain(&self.steps, drawn)).zip(mat::inverse(&self.place));
        from.map_or(Mat4::IDENTITY, |(closed, back)| self.place.mul(&chain(&self.steps, now)).mul(&closed).mul(&back))
    }

    /// The line it turns about when closed (a point and a direction in the mesh), or the corner it
    /// slides from.
    pub fn pivot(&self) -> Option<(Vec3, Vec3)> {
        self.steps.first().map(|s| match s.way {
            Way::Turn { pin, axis, .. } => (self.place.apply(pin), mat::unit(mat::turn(&self.place, axis))),
            Way::Fold { first, .. } => (self.place.apply(first.to3(0.0)), mat::unit(mat::turn(&self.place, mat::Z))),
            Way::Gather { pin, axis, .. } => (self.place.apply(pin), mat::unit(mat::turn(&self.place, axis))),
            Way::Slide { by } => (self.place.apply(Vec3::ZERO), mat::unit(mat::turn(&self.place, by))),
            Way::Track(t) => (self.place.apply(Vec3::new(0.0, t.y, t.low)), mat::unit(mat::turn(&self.place, mat::X))),
        })
    }

    /// The mover that moves it first.
    pub fn mover(&self) -> Option<u32> {
        self.steps.last().map(|s| s.mover)
    }

    pub fn holds(&self, triangle: usize) -> bool {
        let i = triangle as u64 * 3;
        self.runs.iter().any(|[a, n]| (u64::from(*a)..u64::from(*a) + u64::from(*n)).contains(&i))
    }
}

fn shares(movers: &[Mover]) -> Vec<f64> {
    movers.iter().map(|m| m.share).collect()
}

/// What can be opened in an object, as it is in the drawing, without making the object. `metres`:
/// of a drawing unit.
pub fn movers(m: &Model3d, metres: f64) -> Vec<Mover> {
    if let Shape3d::Component { id, params } = &m.shape {
        return components::movers(id, &crate::build::shape::metres(params, metres));
    }
    let Shape3d::Wall { openings, thickness, .. } = &m.shape else { return Vec::new() };
    let of = |(i, o): (usize, &bidcad_doc::Opening3d)| {
        let f = Fill::new(o, (o.width * metres, o.height * metres, thickness * metres));
        f.movers().into_iter().map(move |v| Mover { of: i as u32, ..v })
    };
    let mut out: Vec<Mover> = Vec::new();
    for own in openings.iter().enumerate().take(MAX_OPENINGS).map(of) {
        let from = out.len() as u32;
        out.extend(own.map(|v| Mover { tie: v.tie.shifted(from), ..v }));
    }
    out
}

/// One way a mover goes.
#[derive(Clone, Debug, PartialEq)]
pub struct How {
    pub mover: usize,
    /// `turns`, `tilts`, `slides`, `folds`, `rolls`, `gathers` or `switches`.
    pub way: &'static str,
    pub degrees: Option<f64>,
    pub metres: Option<f64>,
}

impl How {
    fn new(mover: usize, w: &Way) -> How {
        let (way, degrees, metres) = match *w {
            Way::Turn { axis, from, to, .. } => (if axis.z.abs() > 0.7 { "turns" } else { "tilts" }, Some((to - from).abs().to_degrees()), None),
            Way::Slide { by } => ("slides", None, Some(by.len())),
            Way::Fold { from, to, .. } => ("folds", Some((to - from).abs().to_degrees()), None),
            Way::Track(t) => ("rolls", None, Some(t.lift)),
            Way::Gather { axis, left, .. } => ("gathers", None, Some((axis.len() * (1.0 - left)).abs())),
        };
        How { mover, way, degrees, metres }
    }
}

/// How each of [`movers`] goes, by the first piece that goes with it.
pub fn how(m: &Model3d, metres: f64) -> Vec<How> {
    let mut out: Vec<How> = Vec::new();
    let mut add = |from: usize, movers: usize, pieces: Vec<Vec<Step>>| {
        for i in 0..movers {
            match pieces.iter().find(|s| s.iter().any(|s| s.mover as usize == i)) {
                Some(s) => out.extend(s.iter().filter(|s| s.mover as usize == i).map(|s| How::new(from + i, &s.way))),
                None => out.push(How { mover: from + i, way: "switches", degrees: None, metres: None }),
            }
        }
    };
    if let Shape3d::Component { id, params } = &m.shape {
        if let Ok(b) = components::build(id, &crate::build::shape::metres(params, metres)) {
            add(0, b.movers.len(), b.pieces.into_iter().map(|p| p.steps).collect());
        }
        return out;
    }
    let Shape3d::Wall { openings, thickness, .. } = &m.shape else { return out };
    let mut from = 0;
    for o in openings.iter().take(MAX_OPENINGS) {
        let f = Fill::new(o, (o.width * metres, o.height * metres, thickness * metres));
        let Ok(b) = crate::build::opening::fill(&f) else { continue };
        add(from, b.movers.len(), b.loose.into_iter().map(|l| l.steps).collect());
        from += b.movers.len();
    }
    out
}

/// Keep how open everything is in the object: one share for each of [`movers`].
pub fn keep(m: &mut Model3d, movers: &[Mover], shares: &[f64]) {
    let tidy = |v: f64| if v.is_finite() { (v * 1e4).round() / 1e4 } else { 0.0 };
    if let Shape3d::Component { params, .. } = &mut m.shape {
        return components::keep(params, movers, &shares.iter().map(|s| tidy(*s)).collect::<Vec<_>>());
    }
    let Shape3d::Wall { openings, .. } = &mut m.shape else { return };
    for (i, o) in openings.iter_mut().enumerate() {
        let own: Vec<f64> = movers.iter().zip(shares).filter(|(v, _)| v.of as usize == i).map(|(_, s)| tidy(*s)).collect();
        // The one that is open the most speaks for the whole door.
        let Some(most) = own.iter().copied().max_by(|a, b| a.abs().total_cmp(&b.abs())) else { continue };
        o.open = most;
        o.each = if own.iter().all(|s| *s == most) { Vec::new() } else { own };
    }
}

/// Make every share one that can be: numbers in range, and nothing through anything else.
pub fn settle(movers: &mut [Mover]) {
    let wanted = shares(movers);
    let settled = allowed(movers, &wanted);
    movers.iter_mut().zip(settled).for_each(|(m, s)| m.share = s);
}

/// How somebody who looks at the scene left an object, without a change of the drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ByHand {
    /// The share of each of its movers; `None`: as drawn.
    pub shares: Option<Vec<f64>>,
    /// Make what is behind its doors though they are closed: they are still closing.
    pub inside: bool,
}

/// The object as it is left. `metres`: metres in one drawing unit.
pub(crate) fn by_hand(m: &Model3d, metres: f64, h: &ByHand) -> Model3d {
    let mut m = m.clone();
    let mut all = movers(&m, metres);
    if let Some(shares) = h.shares.as_ref().filter(|s| s.len() == all.len()) {
        keep(&mut m, &all, shares);
        all = movers(&m, metres);
    }
    if h.inside
        && let Shape3d::Component { params, .. } = &mut m.shape
        && all.iter().any(|m| !m.ready && !m.kind.is_switch())
    {
        params.insert("inside".into(), 1.0);
    }
    m
}

/// The nearest shares to `wanted` that can be at the same time.
pub fn allowed(movers: &[Mover], wanted: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = movers
        .iter()
        .enumerate()
        .map(|(i, m)| wanted.get(i).copied().filter(|s| s.is_finite()).unwrap_or(m.share).clamp(m.low.min(0.0), 1.0))
        .map(|s| if s.is_finite() { s } else { 0.0 })
        .collect();
    let mut room: Vec<(u32, f64)> = Vec::new();
    for (i, m) in movers.iter().enumerate() {
        let most = match (m.tie, m.tie.first()) {
            // A second leaf may stand a little open with the first; nothing comes through a gap.
            (Tie::After(n), _) => out.get(n as usize).map_or(1.0, |s| if s.abs() < CLEAR { s.abs() } else { 1.0 }),
            (_, Some((n, wide))) => out.get(n as usize).map_or(1.0, |s| if s.abs() < wide { 0.0 } else { 1.0 }),
            (Tie::Turns, _) => room.iter().find(|r| r.0 == m.of).map_or(1.0, |r| r.1),
            _ => continue,
        };
        let Some(s) = out.get_mut(i) else { continue };
        *s = s.clamp(-most, most);
        if m.tie == Tie::Turns {
            let left = (most - s.abs()).max(0.0);
            match room.iter_mut().find(|r| r.0 == m.of) {
                Some(r) => r.1 = left,
                None => room.push((m.of, left)),
            }
        }
    }
    out
}

/// The shares to go to when somebody moves one mover: what it waits for opens too, and what stands
/// in its way closes.
pub fn ask(movers: &[Mover], now: &[f64], which: usize, share: f64) -> Vec<f64> {
    let mut to: Vec<f64> = (0..movers.len()).map(|i| now.get(i).copied().unwrap_or(0.0)).collect();
    let Some(m) = movers.get(which) else { return to };
    let share = if share.is_finite() { share.clamp(m.low.min(0.0), 1.0) } else { 0.0 };
    let mut set = |i: usize, v: f64| {
        if let Some(s) = to.get_mut(i) {
            *s = v;
        }
    };
    set(which, share);
    for (i, o) in movers.iter().enumerate().filter(|(i, _)| *i != which) {
        let has = now.get(i).copied().unwrap_or(0.0);
        if m.tie.first().is_some_and(|(n, wide)| n as usize == i && share != 0.0 && has.abs() < wide) {
            set(i, 1.0);
        }
        if o.tie.first().is_some_and(|(n, wide)| n as usize == which && share.abs() < wide && has.abs() > share.abs()) {
            set(i, 0.0);
        }
        if m.tie == Tie::Turns && o.tie == Tie::Turns && o.of == m.of && has.abs() > 1.0 - share.abs() {
            set(i, has.signum() * (1.0 - share.abs()));
        }
    }
    allowed(movers, &to)
}

/// All of an object to one share, as far as its parts let each other.
pub fn ask_all(movers: &[Mover], share: f64) -> Vec<f64> {
    allowed(movers, &vec![share; movers.len()])
}

/// The shares a moment later on the way to `to`, each moved by at most `most`: the second leaf
/// starts once the first is out of its way, and the first closes once the second is in its place.
fn nearer(movers: &[Mover], now: &[f64], to: &[f64], most: &[f64]) -> Vec<f64> {
    let get = |l: &[f64], i: usize| l.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
    let one = |i: usize| {
        let by = get(most, i).max(0.0);
        get(now, i) + (get(to, i) - get(now, i)).clamp(-by, by)
    };
    let mut next: Vec<f64> = (0..movers.len()).map(one).collect();
    for (i, m) in movers.iter().enumerate() {
        if let Some((first, wide)) = m.tie.first() {
            // The first waits where it is just clear of the other.
            let (own, first) = (get(now, i).abs(), first as usize);
            let before = get(now, first);
            let least = if matches!(m.tie, Tie::After(_)) { own.min(wide) } else { wide };
            if own > SAME
                && let Some(s) = next.get_mut(first)
                && s.abs() < least
            {
                *s = if before.abs() < wide { before } else { wide * before.signum() };
            }
        }
        if m.tie == Tie::Turns {
            // Those that go back make room first.
            let others: f64 = (0..movers.len())
                .filter(|j| *j != i && movers.get(*j).is_some_and(|o| o.tie == Tie::Turns && o.of == m.of))
                .map(|j| get(now, j).abs())
                .sum();
            let (room, has) = ((1.0 - others).max(0.0), get(now, i).abs());
            if let Some(s) = next.get_mut(i)
                && s.abs() > has
            {
                *s = s.clamp(-room.max(has), room.max(has));
            }
        }
    }
    allowed(movers, &next)
}

/// Movers on their way: they set off softly and come softly to rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Going {
    pub now: Vec<f64>,
    pub to: Vec<f64>,
    speed: Vec<f64>,
}

impl Going {
    pub fn new(at: Vec<f64>) -> Going {
        Going { speed: vec![0.0; at.len()], to: at.clone(), now: at }
    }

    pub fn there(&self) -> bool {
        self.now.iter().zip(&self.to).all(|(a, b)| a == b)
    }

    /// Go on for `seconds`. `free`: whether a mover may be where these shares put it; one that may
    /// not waits. True when something moved.
    pub fn step(&mut self, movers: &[Mover], seconds: f64, free: impl Fn(usize, &[f64]) -> bool) -> bool {
        // From rest to rest in the time it takes to open.
        const PUSH: f64 = 4.0 / (SECONDS * SECONDS);
        let seconds = if seconds.is_finite() { seconds.clamp(0.0, 1.0) } else { 0.0 };
        self.speed.resize(movers.len(), 0.0);
        let far = |g: &Going, i: usize| g.to.get(i).zip(g.now.get(i)).map_or(0.0, |(a, b)| (a - b).abs());
        let speed: Vec<f64> =
            self.speed.iter().enumerate().map(|(i, v)| (v + PUSH * seconds).min((2.0 * PUSH * far(self, i)).sqrt() + 0.05)).collect();
        let most: Vec<f64> = speed.iter().map(|v| v * seconds).collect();
        let next = nearer(movers, &self.now, &self.to, &most);
        let (before, mut moved) = (self.now.clone(), false);
        self.speed = speed;
        for (i, v) in next.iter().enumerate() {
            let Some(had) = before.get(i).copied() else { continue };
            let mut try_ = self.now.clone();
            if let Some(t) = try_.get_mut(i) {
                *t = *v;
            }
            if (v - had).abs() > 0.0 && free(i, &try_) {
                self.now = try_;
                moved = true;
            } else if let Some(s) = self.speed.get_mut(i) {
                *s = 0.0;
            }
        }
        moved
    }
}

/// A mesh taken apart.
pub struct Apart {
    /// What does not move.
    pub rest: SceneMesh,
    /// The pieces in their order, with their number.
    pub pieces: Vec<(usize, SceneMesh)>,
}

impl SceneMesh {
    /// The movers of one opening (or of an object without openings), with their numbers.
    pub fn movers_of(&self, of: u32) -> impl Iterator<Item = (usize, &Mover)> {
        self.movers.iter().enumerate().filter(move |(_, m)| m.of == of)
    }

    /// Whether all of it is one moving part, that [`Self::apart`] took out of its object.
    pub fn loose(&self) -> bool {
        matches!(self.pieces.as_slice(), [p] if p.runs == [[0, self.indices.len() as u32]])
    }

    /// Shares of all movers as the mesh is made.
    pub fn drawn(&self) -> Vec<f64> {
        shares(&self.movers)
    }

    /// The triangles that do not move with the movers `gone` chooses, with their numbers.
    pub fn without(&self, gone: impl Fn(&Mover) -> bool) -> Vec<(usize, [u32; 3])> {
        let all = self.indices.as_chunks::<3>().0.iter().copied().enumerate();
        let mut runs: Vec<[u32; 2]> = self
            .pieces
            .iter()
            .filter(|p| p.mover().and_then(|m| self.movers.get(m as usize)).is_some_and(&gone))
            .flat_map(|p| p.runs.iter().copied())
            .collect();
        if runs.is_empty() {
            return all.collect();
        }
        runs.sort_unstable();
        let mut next = runs.into_iter().peekable();
        all.filter(|(n, _)| {
            let i = *n as u64 * 3;
            let ends = |r: &[u32; 2]| u64::from(r[0]) + u64::from(r[1]);
            while next.peek().is_some_and(|r| ends(r) <= i) {
                next.next();
            }
            next.peek().is_none_or(|r| i < u64::from(r[0]))
        })
        .collect()
    }

    /// The mover of a triangle, by the number of the triangle.
    pub fn mover_at(&self, triangle: usize) -> Option<usize> {
        self.pieces.iter().find(|p| p.holds(triangle)).and_then(Piece::mover).map(|m| m as usize)
    }

    /// The first piece that a ray meets, and how far away that is in lengths of `dir`. `node`: where
    /// the object is.
    pub fn touched(&self, node: &Mat4, from: Vec3, dir: Vec3) -> Option<(usize, f64)> {
        let back = mat::inverse(node)?;
        let (from, dir) = (back.apply(from), mat::turn(&back, dir));
        let point = |i: &u32| self.positions.get(*i as usize).map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z)));
        let mut best: Option<(usize, f64)> = None;
        for (i, p) in self.pieces.iter().enumerate() {
            for [a, n] in &p.runs {
                let list = self.indices.get(*a as usize..(*a as usize).saturating_add(*n as usize)).unwrap_or(&[]);
                for [a, b, c] in list.as_chunks::<3>().0 {
                    let (Some(a), Some(b), Some(c)) = (point(a), point(b), point(c)) else { continue };
                    let (u, v) = (b - a, c - a);
                    let q = dir.cross(v);
                    let det = u.dot(q);
                    if det == 0.0 {
                        continue;
                    }
                    let s = from - a;
                    let r = s.cross(u);
                    let (x, y, t) = (s.dot(q) / det, dir.dot(r) / det, v.dot(r) / det);
                    if x >= 0.0 && y >= 0.0 && x + y <= 1.0 && t > 0.0 && best.is_none_or(|b| t < b.1) {
                        best = Some((i, t));
                    }
                }
            }
        }
        best
    }

    /// The pieces as meshes of their own, all in the coordinates of this one. `None` when there are
    /// none.
    pub fn apart(&self) -> Option<Apart> {
        let chosen: Vec<usize> = self.pieces.iter().enumerate().filter(|(_, p)| !p.runs.is_empty()).map(|(i, _)| i).collect();
        if chosen.is_empty() {
            return None;
        }
        // Whose every index and every line is.
        const REST: u32 = u32::MAX;
        let (mut of, mut lines) = (vec![REST; self.indices.len() / 3], vec![REST; self.edges.len()]);
        for i in &chosen {
            let Some(p) = self.pieces.get(*i) else { continue };
            for [a, n] in &p.runs {
                let (a, n) = (*a as usize / 3, *n as usize / 3);
                of.iter_mut().skip(a).take(n).for_each(|o| *o = *i as u32);
            }
            lines.iter_mut().skip(p.edges[0] as usize).take(p.edges[1] as usize).for_each(|o| *o = *i as u32);
        }
        let take = |which: u32| {
            let edges = self.edges.iter().zip(&lines).filter(|(_, l)| **l == which).map(|(e, _)| *e).collect();
            let mut m = SceneMesh { edges, ..SceneMesh::default() };
            let mut index = vec![u32::MAX; self.positions.len()];
            for part in &self.parts {
                let start = m.indices.len() as u32;
                let first = part.start as usize / 3;
                for n in first..first + part.count as usize / 3 {
                    if of.get(n) != Some(&which) {
                        continue;
                    }
                    for i in self.indices.get(n * 3..n * 3 + 3).unwrap_or(&[]) {
                        let Some(to) = index.get_mut(*i as usize) else { continue };
                        if *to == u32::MAX {
                            let i = *i as usize;
                            let (Some(p), Some(q), Some(uv)) = (self.positions.get(i), self.normals.get(i), self.uvs.get(i)) else { continue };
                            *to = m.positions.len() as u32;
                            m.positions.push(*p);
                            m.normals.push(*q);
                            m.uvs.push(*uv);
                        }
                        m.indices.push(*to);
                    }
                }
                let count = m.indices.len() as u32 - start;
                if count > 0 {
                    m.parts.push(MeshPart { name: part.name.clone(), start, count, material: part.material });
                }
            }
            m
        };
        // Each still knows how it moves.
        let own = |i: usize| {
            let m = take(i as u32);
            let runs = vec![[0, m.indices.len() as u32]];
            let piece = self.pieces.get(i).map(|p| Piece { runs, edges: [0, m.edges.len() as u32], ..p.clone() });
            SceneMesh { movers: self.movers.clone(), pieces: piece.into_iter().collect(), ..m }
        };
        let rest = SceneMesh { movers: self.movers.clone(), ..take(REST) };
        Some(Apart { rest, pieces: chosen.into_iter().map(|i| (i, own(i))).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mover(tie: Tie) -> Mover {
        Mover { name: "leaf", kind: MoverKind::Leaf, of: 0, low: 0.0, share: 0.0, tie, ready: true }
    }

    fn run(movers: &[Mover], from: &[f64], to: &[f64], mut look: impl FnMut(&[f64])) -> Vec<f64> {
        let mut g = Going { to: to.to_vec(), ..Going::new(from.to_vec()) };
        for _ in 0..200 {
            g.step(movers, 0.02, |_, _| true);
            look(&g.now);
        }
        assert!(g.there());
        g.now
    }

    #[test]
    fn it_takes_half_a_second_and_waits_for_who_stands_in_the_way() {
        let one = [mover(Tie::Free)];
        let mut g = Going { to: vec![1.0], ..Going::new(vec![0.0]) };
        let (mut frames, mut widest) = (0, 0.0f64);
        while !g.there() {
            let was = g.now[0];
            assert!(g.step(&one, 1.0 / 60.0, |_, _| true));
            widest = widest.max(g.now[0] - was);
            frames += 1;
            assert!(frames < 60);
        }
        assert!((27..45).contains(&frames) && widest < 0.08, "{frames} {widest}");
        // Somebody stands where it would be 0.4 open.
        g.to = vec![0.0];
        while g.step(&one, 1.0 / 60.0, |_, s| s[0] > 0.4) {}
        assert!((0.4..0.5).contains(&g.now[0]) && !g.there());
        while g.step(&one, 1.0 / 60.0, |_, _| true) {}
        assert_eq!(g.now, [0.0]);
    }

    #[test]
    fn the_second_leaf_opens_after_the_first_and_closes_before_it() {
        let pair = [mover(Tie::Free), mover(Tie::After(0))];
        // Asked for the second one alone, the first makes way.
        assert_eq!(ask(&pair, &[0.0, 0.0], 1, 1.0), [1.0, 1.0]);
        assert_eq!(ask(&pair, &[0.0, 0.0], 0, 1.0), [1.0, 0.0]);
        assert_eq!(ask(&pair, &[1.0, 1.0], 0, 0.0), [0.0, 0.0]);
        assert_eq!(ask(&pair, &[1.0, 1.0], 1, 0.0), [1.0, 0.0]);
        let order = |s: &[f64]| assert!(s[1] <= s[0] + 1e-9 || s[0] >= CLEAR - 1e-9, "{s:?}");
        assert_eq!(run(&pair, &[0.0, 0.0], &[1.0, 1.0], order), [1.0, 1.0]);
        assert_eq!(run(&pair, &[1.0, 1.0], &[0.0, 0.0], order), [0.0, 0.0]);
        // Drawn a little open together, as in older drawings.
        assert_eq!(allowed(&pair, &[0.1, 0.1]), [0.1, 0.1]);
        assert_eq!(allowed(&pair, &[0.0, 0.7]), [0.0, 0.0]);
    }

    #[test]
    fn a_rack_comes_out_when_its_door_is_all_open() {
        let washer = [mover(Tie::Free), mover(Tie::Inside(0)), mover(Tie::Inside(0))];
        assert_eq!(ask(&washer, &[0.0; 3], 1, 1.0), [1.0, 1.0, 0.0]);
        assert_eq!(ask(&washer, &[1.0, 1.0, 0.5], 0, 0.0), [0.0; 3]);
        assert_eq!(ask(&washer, &[1.0, 1.0, 0.5], 0, 0.3), [0.3, 0.0, 0.0]);
        assert_eq!(allowed(&washer, &[0.5, 0.5, 1.0]), [0.5, 0.0, 0.0]);
        let order = |s: &[f64]| assert!(s[1].max(s[2]) <= SAME || s[0] >= WIDE - 1e-9, "{s:?}");
        assert_eq!(run(&washer, &[0.0; 3], &[1.0; 3], order), [1.0; 3]);
        assert_eq!(run(&washer, &[1.0; 3], &[0.0; 3], order), [0.0; 3]);
    }

    #[test]
    fn doors_that_slide_past_each_other_take_turns() {
        let three = [mover(Tie::Turns), Mover { low: -1.0, ..mover(Tie::Turns) }, mover(Tie::Turns)];
        let one = |s: &[f64]| assert!(s.iter().map(|s| s.abs()).sum::<f64>() <= 1.0 + 1e-9, "{s:?}");
        assert_eq!(ask(&three, &[1.0, 0.0, 0.0], 2, 1.0), [0.0, 0.0, 1.0]);
        assert_eq!(ask(&three, &[0.0, 0.0, 1.0], 1, -0.25), [0.0, -0.25, 0.75]);
        assert_eq!(run(&three, &[1.0, 0.0, 0.0], &[0.0, -1.0, 0.0], one), [0.0, -1.0, 0.0]);
        assert_eq!(ask_all(&three, 1.0), [1.0, 0.0, 0.0]);
        // Two closets in one wall do not wait for each other.
        let two = [mover(Tie::Turns), Mover { of: 1, ..mover(Tie::Turns) }];
        assert_eq!(ask_all(&two, 1.0), [1.0, 1.0]);
    }

    #[test]
    fn no_number_brings_it_to_harm() {
        let all = [mover(Tie::Free), mover(Tie::After(0)), mover(Tie::After(77)), mover(Tie::Turns)];
        for bad in [f64::NAN, f64::INFINITY, -1e300] {
            let mut g = Going { to: vec![bad; 9], ..Going::new(vec![0.0; 4]) };
            g.step(&all, bad, |_, _| true);
            for s in [ask_all(&all, bad), ask(&all, &[bad; 4], 1, bad), ask(&all, &[], 9, bad), g.now] {
                assert!(s.len() == 4 && s.iter().all(|v| (-1.0..=1.0).contains(v)), "{s:?}");
            }
        }
    }
}
