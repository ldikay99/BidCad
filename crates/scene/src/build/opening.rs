//! What fills the openings of walls: doors, windows, sliding panels and garage doors.
//!
//! Everything is made in the coordinates of the opening, in metres: x along the wall from the
//! start of the opening, y from the middle of the wall to its left, z up from the sill. Sizes of
//! profiles are those of ordinary joinery and shrink when the opening is too small for them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use bidcad_doc::{Opening3d, OpeningKind};
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::TriMesh;

use super::body::{Baked, Body, Finish, Part, Uv, bake, make};
use super::{Res, mat};
use crate::moving::{Mover, MoverKind, Step, Tie, Track, Way, chain, settle};

mod doors;
mod windows;

/// Most shares of one opening that are looked at: no door has so many leaves.
const MAX_EACH: usize = 40;

/// An opening that fits in its wall.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fill {
    pub kind: OpeningKind,
    pub w: f64,
    pub h: f64,
    /// Thickness of the wall.
    pub t: f64,
    pub hinge_end: bool,
    pub swing_right: bool,
    /// 0 to 1, or from -1 on where it also opens the other way.
    pub open: f64,
    /// The same of every mover that differs.
    pub each: Vec<f64>,
    pub panels: u32,
}

/// Joinery ready to be drawn, by its definition: most doors of a house are alike.
#[derive(Default)]
pub(crate) struct Store(RefCell<HashMap<Vec<u64>, (Arc<Baked>, bool)>>);

impl Store {
    pub fn get(&self, f: &Fill) -> Res<Arc<Baked>> {
        let flags = u64::from(f.hinge_end) | u64::from(f.swing_right) << 1;
        let n = [f.w, f.h, f.t, f.open].map(f64::to_bits);
        let mut key = vec![f.kind as u64, n[0], n[1], n[2], n[3], flags, u64::from(f.panels)];
        key.extend(f.each.iter().map(|v| v.to_bits()));
        if let Some((b, used)) = self.0.borrow_mut().get_mut(&key) {
            *used = true;
            return Ok(b.clone());
        }
        let made = Arc::new(bake(fill(f)?)?);
        self.0.borrow_mut().insert(key, (made.clone(), true));
        Ok(made)
    }

    /// Forgets what was not used since the last call, once there is a lot of it.
    pub fn sweep(&mut self) {
        let all = self.0.get_mut();
        if all.len() > 256 {
            all.retain(|_, v| v.1);
        }
        all.values_mut().for_each(|v| v.1 = false);
    }
}

const DOOR_FRAME: Finish = Finish::Named("lacquer.white");
const DOOR_LEAF: Finish = Finish::Named("wood.oak");
const WINDOW_FRAME: Finish = Finish::Named("lacquer.white");
const SLIDER_FRAME: Finish = Finish::Named("aluminium");
const GARAGE_LEAF: Finish = Finish::Named("metal.white");
const TRACK: Finish = Finish::Named("galvanized");
const HANDLE: Finish = Finish::Named("steel");
const GLASS: Finish = Finish::Named("glass");
const SILL: Finish = Finish::Named("quartz");

/// Most leaves or panes side by side.
const MAX_PANELS: u32 = 40;
/// Play between a leaf and its frame.
const PLAY: f64 = 0.003;

impl Fill {
    /// `size`: width, height and thickness of the wall, metres.
    pub fn new(o: &Opening3d, (w, h, t): (f64, f64, f64)) -> Fill {
        Fill {
            kind: o.kind,
            w,
            h,
            t,
            hinge_end: o.hinge_end,
            swing_right: o.swing_right,
            open: if o.open.is_finite() { o.open.clamp(o.kind.least_open(), 1.0) } else { 0.0 },
            each: o.each.iter().take(MAX_EACH).copied().collect(),
            panels: o.panels,
        }
    }

    /// How many leaves or panes there are side by side.
    pub fn count(&self) -> u32 {
        let by = |size: f64, least: u32| ((self.w / size).round() as u32).max(least);
        let n = match self.kind {
            OpeningKind::Hole | OpeningKind::SlidingDoor => return 1,
            OpeningKind::Door => return 1,
            OpeningKind::DoubleDoor | OpeningKind::HungWindow => return 2,
            OpeningKind::PivotDoor => return 1,
            OpeningKind::SwingDoor if self.panels == 0 => return if self.w > 1.3 { 2 } else { 1 },
            OpeningKind::SwingDoor | OpeningKind::WallSlidingDoor => return if self.panels == 2 { 2 } else { 1 },
            OpeningKind::Gate if self.panels == 0 => return if self.w > 1.6 { 2 } else { 1 },
            OpeningKind::Gate => return self.panels.min(2),
            OpeningKind::BypassDoor if self.panels == 0 => return if self.w > 2.3 { 3 } else { 2 },
            OpeningKind::BypassDoor => return self.panels.clamp(2, 3),
            // Leaves fold in pairs.
            OpeningKind::FoldingDoor | OpeningKind::AccordionDoor => {
                let size = if self.kind == OpeningKind::FoldingDoor { 0.45 } else { 0.13 };
                let n = if self.panels > 0 { self.panels } else { (self.w / size).round() as u32 };
                return (n.div_ceil(2) * 2).clamp(2, MAX_PANELS);
            }
            OpeningKind::RollerDoor => return ((self.h / 0.095).round() as u32).clamp(2, 60),
            OpeningKind::LouvreWindow if self.panels == 0 => return ((self.h / 0.11).round() as u32).clamp(2, MAX_PANELS),
            _ if self.panels > 0 => self.panels,
            OpeningKind::GlassSlider => by(1.3, 2),
            OpeningKind::GarageDoor => by(0.65, 1),
            OpeningKind::Window => by(0.75, 1),
            OpeningKind::SlidingWindow => by(1.0, 2),
            OpeningKind::AwningWindow | OpeningKind::HopperWindow => by(1.2, 1),
            OpeningKind::TiltTurnWindow => by(0.95, 1),
            OpeningKind::FixedWindow => by(1.6, 1),
            OpeningKind::LouvreWindow => self.panels,
        };
        n.clamp(1, MAX_PANELS)
    }

    /// What can be opened in it, along the wall from its start.
    pub fn movers(&self) -> Vec<Mover> {
        use OpeningKind as K;
        let n = self.count();
        let one =
            |name: &'static str, kind: MoverKind| Mover { name, kind, of: 0, low: self.kind.least_open(), share: 0.0, tie: Tie::Free, ready: true };
        let leaf = one("leaf", MoverKind::Leaf);
        let sash = one("sash", MoverKind::Sash);
        let turns = |low: f64| Mover { low, tie: Tie::Turns, ..leaf.clone() };
        let mut out = match self.kind {
            K::Hole | K::FixedWindow => Vec::new(),
            K::Door | K::SlidingDoor | K::GarageDoor | K::PivotDoor | K::AccordionDoor => vec![leaf],
            K::RollerDoor => vec![Mover { kind: MoverKind::Curtain, ..leaf }],
            K::SwingDoor | K::WallSlidingDoor => vec![leaf; n as usize],
            K::DoubleDoor | K::Gate if n == 2 => {
                let mut pair = vec![Mover { name: "active leaf", ..leaf.clone() }, Mover { name: "second leaf", tie: Tie::After(0), ..leaf }];
                if self.hinge_end {
                    pair.reverse();
                    pair.iter_mut().filter(|m| m.tie != Tie::Free).for_each(|m| m.tie = Tie::After(1));
                }
                pair
            }
            K::DoubleDoor | K::Gate => vec![leaf],
            K::BypassDoor if n == 3 => vec![turns(0.0), turns(-1.0), turns(0.0)],
            K::BypassDoor => vec![turns(0.0), turns(0.0)],
            K::FoldingDoor => vec![leaf; self.packs().len()],
            K::GlassSlider | K::SlidingWindow => (0..n).filter(|i| self.slides(*i).1).map(|_| one("pane", MoverKind::Sash)).collect(),
            K::Window | K::TiltTurnWindow | K::AwningWindow | K::HopperWindow => (0..n).filter(|i| !self.fixed(*i)).map(|_| sash.clone()).collect(),
            K::HungWindow if self.panels == 1 => vec![Mover { name: "lower sash", ..sash }],
            K::HungWindow => ["lower sash", "upper sash"].map(|name| Mover { name, tie: Tie::Turns, ..sash.clone() }).to_vec(),
            K::LouvreWindow => vec![one("blades", MoverKind::Sash)],
        };
        for (i, m) in out.iter_mut().enumerate() {
            m.share = self.each.get(i).copied().unwrap_or(self.open);
        }
        settle(&mut out);
        out
    }

    /// How far a sash that leans in or out does so when it is all open, radians.
    pub fn lean(&self) -> f64 {
        match self.kind {
            // It leans a hand's breadth into the room, however high it is.
            OpeningKind::TiltTurnWindow => (0.16 / self.h.max(0.05)).min(0.35),
            OpeningKind::HopperWindow => 0.6,
            _ => 0.8,
        }
    }

    /// Whether the sash `i` of a row has its hinges at its end.
    pub fn hinge_at_end(&self, i: u32) -> bool {
        let n = self.count();
        if n == 1 { self.hinge_end } else { i + 1 == n }
    }

    /// Whether a pane of a row does not open: the middle ones of a wide window.
    pub fn fixed(&self, i: u32) -> bool {
        let n = self.count();
        let middle = matches!(self.kind, OpeningKind::Window | OpeningKind::TiltTurnWindow) && n > 2 && i > 0 && i + 1 < n;
        self.kind == OpeningKind::FixedWindow || middle
    }

    /// Which way a pane of a sliding row goes, and whether it does.
    pub fn slides(&self, i: u32) -> (f64, bool) {
        let n = self.count();
        // An even row opens in its middle, any other at the side without the hinge.
        let half = n / 2;
        if n > 2 && n.is_multiple_of(2) {
            if i < half { (-1.0, (half - 1 - i).is_multiple_of(2)) } else { (1.0, (i - half).is_multiple_of(2)) }
        } else if self.hinge_end {
            (1.0, (n - 1 - i) % 2 == 1)
        } else {
            (-1.0, i % 2 == 1)
        }
    }

    /// Where a pane of a sliding row starts when it is closed, and how wide each is. Neighbours lap
    /// by `lap`, but for the two in the middle of an even row: they meet, on the same track.
    pub fn pane(&self, i: u32, wide: f64, lap: f64) -> (f64, f64) {
        let n = self.count();
        let meets = n > 2 && n.is_multiple_of(2);
        let each = (wide + lap * f64::from(n - if meets { 2 } else { 1 })) / f64::from(n);
        ((each - lap) * f64::from(i) + if meets && i >= n / 2 { lap } else { 0.0 }, each)
    }

    /// The leaves of a folding door that fold together, and whether they do so against the end.
    fn packs(&self) -> Vec<(u32, bool)> {
        let n = self.count();
        if n > 2 && n.is_multiple_of(4) { vec![(n / 2, false), (n / 2, true)] } else { vec![(n, self.hinge_end)] }
    }

    /// Where one can go through a sliding door that is all open, from its start: only some of its
    /// panes move.
    pub fn way_through(&self) -> (f64, f64) {
        let (clear, stile, n) = (self.between(), self.stile(), self.count());
        let at = |i: u32| {
            let (x, each) = self.pane(i, clear.1 - clear.0, stile);
            (clear.0 + x, clear.0 + x + each)
        };
        if n < 2 {
            return clear;
        }
        if n > 2 && n.is_multiple_of(2) {
            return (at(n / 2 - 1).0 + stile, at(n / 2).1 - stile);
        }
        // The pane that moves nearest to the side it opens at.
        let i = if self.hinge_end { n - 2 } else { 1 };
        if self.hinge_end {
            (if i == 0 { clear.0 } else { at(i - 1).1 }, at(i).1 - stile)
        } else {
            (at(i).0 + stile, if i + 1 == n { clear.1 } else { at(i + 1).0 })
        }
    }

    /// Where the uprights of the frame of a slider end.
    fn between(&self) -> (f64, f64) {
        let j = if self.kind.is_door() { 0.045f64 } else { 0.035 }.min(self.w * 0.05).min(self.h * 0.06);
        (j, self.w - j)
    }

    /// How wide the uprights of the panes of a slider are.
    fn stile(&self) -> f64 {
        let (a, b) = self.between();
        if self.kind.is_door() { 0.06f64 } else { 0.045 }.min((b - a) / f64::from(self.count()) * 0.2)
    }

    /// 1 when it opens to the left of the wall, -1 to the right.
    pub fn out(&self) -> f64 {
        if self.swing_right { -1.0 } else { 1.0 }
    }
}

/// Upright and level members of one name, with the grain along each.
#[derive(Clone, Copy)]
struct Boards {
    up: u16,
    level: u16,
}

fn boards(b: &mut Body, name: &'static str, finish: Finish) -> Boards {
    let part = |uv: Uv| Part::new(name, finish).uv(uv);
    Boards { up: b.part(part(Uv::Along(mat::Z))), level: b.part(part(Uv::Along(mat::X))) }
}

/// Widths of the four members of a frame.
#[derive(Clone, Copy)]
struct Widths {
    start: f64,
    end: f64,
    low: f64,
    high: f64,
}

impl Widths {
    fn all(w: f64) -> Widths {
        Widths { start: w, end: w, low: w, high: w }
    }
    /// Jambs and head only.
    fn door(w: f64) -> Widths {
        Widths { low: 0.0, ..Widths::all(w) }
    }
}

/// A rectangle standing in the plane of the wall.
#[derive(Clone, Copy)]
struct Pane {
    x: (f64, f64),
    z: (f64, f64),
}

impl Pane {
    fn inside(self, w: Widths) -> Pane {
        Pane { x: (self.x.0 + w.start, self.x.1 - w.end), z: (self.z.0 + w.low, self.z.1 - w.high) }
    }
    fn grown(self, d: f64) -> Pane {
        Pane { x: (self.x.0 - d, self.x.1 + d), z: (self.z.0 - d, self.z.1 + d) }
    }
    fn width(self) -> f64 {
        self.x.1 - self.x.0
    }
    fn height(self) -> f64 {
        self.z.1 - self.z.0
    }
    fn block(self, y: (f64, f64)) -> TriMesh {
        if self.width() <= 1e-6 || self.height() <= 1e-6 {
            return TriMesh::default();
        }
        make::cube(Vec3::new(self.x.0, y.0, self.z.0), Vec3::new(self.x.1, y.1, self.z.1))
    }
}

/// Mitred members around `p`, between the depths `y`.
fn frame(b: &mut Body, p: Pane, w: Widths, y: (f64, f64), parts: Boards) {
    let i = p.inside(w);
    if i.width() <= 1e-4 || i.height() <= 1e-4 {
        b.add(p.block(y), parts.level);
        return;
    }
    let at = |x: f64, z: f64, y: f64| Vec3::new(x, y, z);
    // Outer and inner corners, counter-clockwise seen from the right of the wall.
    let outer = [(p.x.0, p.z.0), (p.x.1, p.z.0), (p.x.1, p.z.1), (p.x.0, p.z.1)];
    let inner = [(i.x.0, i.z.0), (i.x.1, i.z.0), (i.x.1, i.z.1), (i.x.0, i.z.1)];
    let sides = [(w.low, parts.level), (w.end, parts.up), (w.high, parts.level), (w.start, parts.up)];
    for (k, (width, part)) in sides.into_iter().enumerate() {
        let n = (k + 1) % 4;
        let (Some(a), Some(c), Some(d), Some(e)) = (outer.get(k), outer.get(n), inner.get(n), inner.get(k)) else { continue };
        if width <= 1e-6 {
            continue;
        }
        let ring = |y: f64| [at(a.0, a.1, y), at(c.0, c.1, y), at(d.0, d.1, y), at(e.0, e.1, y)];
        // Seen from the right, y points away: the far ring is the "top" of the block.
        b.add(make::block(ring(y.1), ring(y.0)), part);
    }
}

pub(crate) fn fill(f: &Fill) -> Res<Body> {
    let mut b = Body { movers: f.movers(), ..Body::default() };
    if f.w < 0.01 || f.h < 0.01 {
        return Ok(b);
    }
    match f.kind {
        OpeningKind::Hole => {}
        OpeningKind::Door | OpeningKind::DoubleDoor => swing_door(&mut b, f)?,
        OpeningKind::SlidingDoor => pocket_door(&mut b, f)?,
        OpeningKind::GlassSlider | OpeningKind::SlidingWindow => slider(&mut b, f)?,
        OpeningKind::GarageDoor => garage(&mut b, f)?,
        OpeningKind::SwingDoor => doors::both_ways(&mut b, f)?,
        OpeningKind::WallSlidingDoor => doors::on_the_wall(&mut b, f)?,
        OpeningKind::BypassDoor => doors::bypass(&mut b, f)?,
        OpeningKind::FoldingDoor => doors::folding(&mut b, f)?,
        OpeningKind::AccordionDoor => doors::accordion(&mut b, f)?,
        OpeningKind::PivotDoor => doors::pivot(&mut b, f)?,
        OpeningKind::RollerDoor => doors::roller(&mut b, f)?,
        OpeningKind::Gate => doors::gate(&mut b, f)?,
        OpeningKind::HungWindow => windows::hung(&mut b, f)?,
        OpeningKind::LouvreWindow => windows::louvre(&mut b, f)?,
        OpeningKind::Window | OpeningKind::AwningWindow | OpeningKind::FixedWindow | OpeningKind::TiltTurnWindow | OpeningKind::HopperWindow => {
            window(&mut b, f)?
        }
    }
    Ok(b)
}

/// Lining over the full depth of the wall, a stop for the leaf and a casing on both faces.
/// Returns the clear opening.
fn door_frame(b: &mut Body, f: &Fill, stop: Option<(f64, f64)>) -> Pane {
    slotted_frame(b, f, stop, None)
}

/// A [`door_frame`] whose jamb at the start or the end of the opening has a slot this deep to both
/// sides of the middle of the wall, for a leaf that goes through it.
fn slotted_frame(b: &mut Body, f: &Fill, stop: Option<(f64, f64)>, slot: Option<(bool, f64)>) -> Pane {
    let parts = boards(b, "frame", DOOR_FRAME);
    let j = 0.032f64.min(f.w * 0.1).min(f.h * 0.05);
    let half = f.t / 2.0;
    let hole = Pane { x: (0.0, f.w), z: (0.0, f.h) };
    // A hair proud of the plaster, so the two never lie in one plane.
    let lip = 0.001;
    match slot {
        None => frame(b, hole, Widths::door(j), (-half - lip, half + lip), parts),
        Some((end, gap)) => {
            let all = Widths::door(j);
            let w = if end { Widths { end: 0.0, ..all } } else { Widths { start: 0.0, ..all } };
            frame(b, hole, w, (-half - lip, half + lip), parts);
            let jamb = Pane { x: if end { (f.w - j, f.w) } else { (0.0, j) }, z: (0.0, f.h - j) };
            if gap < half {
                b.add(jamb.block((-half - lip, -gap)), parts.up);
                b.add(jamb.block((gap, half + lip)), parts.up);
            }
        }
    }
    let c = 0.06f64.min(f.w * 0.15);
    let casing = Pane { x: (-c + j * 0.7, f.w + c - j * 0.7), z: (0.0, f.h + c - j * 0.7) };
    for s in [-1.0, 1.0] {
        let y = [s * (half + lip), s * (half + lip + 0.014)];
        frame(b, casing, Widths::door(c), (y[0].min(y[1]), y[0].max(y[1])), parts);
    }
    let clear = hole.inside(Widths::door(j));
    if let Some((from, to)) = stop {
        frame(b, clear, Widths::door(0.012f64.min(j)), (from.min(to), from.max(to)), parts);
    }
    clear
}

/// Stiles and rails around one or two sunk panels, in the place where the leaf is closed.
fn panel_leaf(b: &mut Body, p: Pane, y: (f64, f64)) {
    let parts = boards(b, "leaf", DOOR_LEAF);
    let s = 0.11f64.min(p.width() * 0.2);
    let low = (s * 1.7).min(p.height() * 0.2);
    let w = Widths { start: s, end: s, low, high: s.min(p.height() * 0.2) };
    frame(b, p, w, y, parts);
    let i = p.inside(w);
    // The lock rail is centred on the handle.
    let rail = (p.z.0 + 0.92, p.z.0 + 0.92 + s);
    let panels: Vec<Pane> = if i.z.1 - rail.1 > 0.4 {
        b.add(Pane { x: i.x, z: rail }.block(y), parts.level);
        vec![Pane { x: i.x, z: (i.z.0, rail.0) }, Pane { x: i.x, z: (rail.1, i.z.1) }]
    } else {
        vec![i]
    };
    let mid = y.0.midpoint(y.1);
    let d = (y.1 - y.0) * 0.2;
    for p in panels {
        b.add(p.block((mid - d, mid + d)), parts.up);
        // The raised field of the panel.
        let field = p.grown(-0.03f64.min(p.width() * 0.2).min(p.height() * 0.2));
        b.add(field.block((mid - d * 1.7, mid + d * 1.7)), parts.up);
    }
}

/// Lever handles on both sides of a leaf between the depths `y`. The levers point to `towards`.
fn levers(b: &mut Body, x: f64, z: f64, y: (f64, f64), towards: f64) {
    let part = b.part(Part::new("handle", HANDLE));
    for (y, s) in [(y.0, -1.0), (y.1, 1.0)] {
        let at = |x: f64, d: f64| Vec3::new(x, y + s * d, z);
        b.add(make::rod(at(x, 0.0), at(x, 0.008), 0.026, 20), part);
        b.add(make::rod(at(x, 0.008), at(x, 0.055), 0.0085, 12), part);
        b.add(make::rod(at(x - towards * 0.009, 0.05), at(x + towards * 0.12, 0.05), 0.0095, 12), part);
    }
}

fn swing_door(b: &mut Body, f: &Fill) -> Res<()> {
    let out = f.out();
    let half = f.t / 2.0;
    let thick = 0.04f64.min(f.t * 0.6);
    // The leaf is flush with the face it opens to.
    let y = (out * (half - thick), out * half);
    let clear = door_frame(b, f, Some((y.0 - out * 0.002, y.0 - out * 0.002 - out * (f.t - thick) * 0.5)));
    let double = f.kind == OpeningKind::DoubleDoor;
    let middle = clear.x.0.midpoint(clear.x.1);
    let leaves: Vec<(Pane, bool)> = if double {
        vec![(Pane { x: (clear.x.0, middle), ..clear }, false), (Pane { x: (middle, clear.x.1), ..clear }, true)]
    } else {
        vec![(clear, f.hinge_end)]
    };
    for (i, (p, hinge_end)) in leaves.into_iter().enumerate() {
        let leaf = Pane { x: (p.x.0 + PLAY, p.x.1 - PLAY), z: (p.z.0 + 0.006, p.z.1 - PLAY) };
        if leaf.width() < 0.02 || leaf.height() < 0.05 {
            continue;
        }
        let mut one = Body::default();
        let depth = (y.0.min(y.1), y.0.max(y.1));
        panel_leaf(&mut one, leaf, depth);
        let towards = if hinge_end { 1.0 } else { -1.0 };
        let edge = if hinge_end { leaf.x.0 } else { leaf.x.1 };
        let set = 0.06f64.min(leaf.width() * 0.12);
        if leaf.height() > 0.5 && leaf.width() > 0.25 {
            levers(&mut one, edge + towards * set, leaf.z.0 + 0.97f64.min(leaf.height() * 0.5), depth, towards);
        }
        let pin = Vec3::new(if hinge_end { p.x.1 } else { p.x.0 }, y.1, 0.0);
        if leaf.height() > 0.6 {
            let part = one.part(Part::new("handle", HANDLE));
            for z in [0.2, leaf.height() / 2.0, leaf.height() - 0.2] {
                let at = |z: f64| Vec3::new(pin.x, pin.y + out * 0.004, leaf.z.0 + z);
                one.add(make::rod(at(z - 0.045), at(z + 0.045), 0.007, 10), part);
            }
        }
        let to = FRAC_PI_2 * out * if hinge_end { -1.0 } else { 1.0 };
        b.hang(one, vec![Step::new(i as u32, Way::Turn { pin, axis: mat::Z, from: 0.0, to })])?;
    }
    Ok(())
}

/// A leaf that slides into the wall.
fn pocket_door(b: &mut Body, f: &Fill) -> Res<()> {
    let thick = 0.036f64.min(f.t * 0.4);
    let clear = slotted_frame(b, f, None, Some((f.hinge_end, thick / 2.0 + 0.004)));
    let mut leaf = Body::default();
    // It touches the jamb it closes against, and reaches into the slot of the other one.
    let tail = 0.002;
    let x = if f.hinge_end { (clear.x.0, clear.x.1 + tail) } else { (clear.x.0 - tail, clear.x.1) };
    let p = Pane { x, z: (0.006, clear.z.1) };
    panel_leaf(&mut leaf, p, (-thick / 2.0, thick / 2.0));
    // Flush pulls.
    let away = if f.hinge_end { 1.0 } else { -1.0 };
    let edge = if f.hinge_end { p.x.0 } else { p.x.1 };
    if p.height() > 1.0 && p.width() > 0.3 {
        let part = leaf.part(Part::new("handle", HANDLE));
        let x = edge + away * 0.055;
        let pull = Pane { x: (x - 0.018, x + 0.018), z: (0.92, 1.08) };
        leaf.add(pull.block((-thick / 2.0 - 0.002, thick / 2.0 + 0.002)), part);
    }
    let by = Vec3::new(away * (clear.width() - 0.03).max(0.0), 0.0, 0.0);
    b.hang(leaf, vec![Step::new(0, Way::Slide { by })])
}

/// A framed pane of glass. Returns the inner edge of the frame.
fn sash(b: &mut Body, p: Pane, w: f64, y: (f64, f64), finish: Finish) -> Pane {
    let parts = boards(b, "frame", finish);
    let w = w.min(p.width() * 0.3).min(p.height() * 0.3);
    frame(b, p, Widths::all(w), y, parts);
    let i = p.inside(Widths::all(w));
    glass(b, i, y.0.midpoint(y.1));
    i
}

fn glass(b: &mut Body, i: Pane, y: f64) {
    let part = b.part(Part::new("glass", GLASS));
    // The edge of the glass sits in the frame.
    b.add(i.grown(0.004).block((y - 0.006, y + 0.006)), part);
}

fn sill(b: &mut Body, f: &Fill) -> f64 {
    let thick = 0.025f64.min(f.h * 0.1);
    let part = b.part(Part::new("sill", SILL).uv(Uv::Along(mat::X)));
    let over = 0.03;
    let mid = f.t / 2.0;
    // Between the reveals, and a little wider where it stands in front of the wall.
    b.add(Pane { x: (0.0, f.w), z: (0.0, thick) }.block((-mid, mid)), part);
    for s in [-1.0, 1.0] {
        let y = (s * mid, s * (mid + over));
        b.add(Pane { x: (-over, f.w + over), z: (0.0, thick) }.block((y.0.min(y.1), y.0.max(y.1))), part);
    }
    thick
}

fn window(b: &mut Body, f: &Fill) -> Res<()> {
    let low = sill(b, f);
    let out = f.out();
    let depth = 0.07f64.min(f.t * 0.8);
    let y = (-depth / 2.0, depth / 2.0);
    let hole = Pane { x: (0.0, f.w), z: (low, f.h) };
    let n = f.count();
    let j = 0.045f64.min(f.w * 0.12 / f64::from(n)).min(f.h * 0.1);
    let parts = boards(b, "frame", WINDOW_FRAME);
    frame(b, hole, Widths::all(j), y, parts);
    let clear = hole.inside(Widths::all(j));
    if clear.width() <= 0.0 || clear.height() <= 0.0 {
        return Ok(());
    }
    let each = (clear.width() - j * f64::from(n - 1)) / f64::from(n);
    let mut mover = 0;
    for i in 0..n {
        let x = clear.x.0 + (each + j) * f64::from(i);
        let p = Pane { x: (x, x + each), ..clear };
        if i > 0 {
            b.add(Pane { x: (x - j, x), ..clear }.block(y), parts.up);
        }
        if f.fixed(i) {
            glass(b, p, 0.0);
            continue;
        }
        let p = p.grown(-PLAY.min(each * 0.05));
        // The sash stands a little proud of the frame on the side it opens to.
        let s = 0.055f64.min(f.t * 0.7);
        let face = out * (depth / 2.0 + 0.008f64.min(f.t * 0.05));
        let ys = (face - out * s, face);
        let mut one = Body::default();
        let i_ = sash(&mut one, p, 0.055, (ys.0.min(ys.1), ys.0.max(ys.1)), WINDOW_FRAME);
        let hinge_end = f.hinge_at_end(i);
        let handle = one.part(Part::new("handle", HANDLE));
        let low = Vec3::new(0.0, face, p.z.0);
        let lean = |to: f64| Way::Turn { pin: low, axis: mat::X, from: 0.0, to: -out * to };
        let steps = if f.kind == OpeningKind::HopperWindow {
            if p.height() > 0.3 {
                let x = p.x.0.midpoint(p.x.1);
                lever(&mut one, handle, Vec3::new(x, face, p.z.1.midpoint(i_.z.1)), out, mat::X);
            }
            vec![Step::new(mover, lean(f.lean()))]
        } else if f.kind == OpeningKind::AwningWindow {
            if p.height() > 0.3 {
                let x = p.x.0.midpoint(p.x.1);
                lever(&mut one, handle, Vec3::new(x, face, p.z.0.midpoint(i_.z.0)), out, mat::X);
            }
            let pin = Vec3::new(0.0, face, p.z.1);
            vec![Step::new(mover, Way::Turn { pin, axis: mat::X, from: 0.0, to: out * f.lean() })]
        } else {
            if p.height() > 0.3 {
                let x = if hinge_end { p.x.0.midpoint(i_.x.0) } else { p.x.1.midpoint(i_.x.1) };
                lever(&mut one, handle, Vec3::new(x, face, p.z.0 + p.height() * 0.45), out, -mat::Z);
            }
            let pin = Vec3::new(if hinge_end { p.x.1 } else { p.x.0 }, face, 0.0);
            let to = FRAC_PI_2 * out * if hinge_end { -1.0 } else { 1.0 };
            let turn = Step::new(mover, Way::Turn { pin, axis: mat::Z, from: 0.0, to });
            if f.kind == OpeningKind::TiltTurnWindow {
                vec![Step { span: [0.0, -1.0], ..Step::new(mover, lean(f.lean())) }, turn]
            } else {
                vec![turn]
            }
        };
        b.hang(one, steps)?;
        mover += 1;
    }
    Ok(())
}

/// A small window handle on the face at `p`, pointing along `d`.
fn lever(b: &mut Body, part: u16, p: Vec3, out: f64, d: Vec3) {
    let n = mat::Y * out;
    b.add(make::rod(p, p + n * 0.006, 0.014, 14), part);
    b.add(make::rod(p + n * 0.006, p + n * 0.036, 0.006, 10), part);
    b.add(make::rod(p + n * 0.032 - d * 0.006, p + n * 0.032 + d * 0.11, 0.007, 10), part);
}

/// Framed panes that slide past each other on two tracks.
fn slider(b: &mut Body, f: &Fill) -> Res<()> {
    let door = f.kind == OpeningKind::GlassSlider;
    let low = if door { 0.0 } else { sill(b, f) };
    let finish = if door { SLIDER_FRAME } else { WINDOW_FRAME };
    let depth = if door { 0.13f64 } else { 0.09 }.min(f.t * 0.95);
    let parts = boards(b, "frame", finish);
    let hole = Pane { x: (0.0, f.w), z: (low, f.h) };
    let j = f.between().0;
    let w = Widths { low: j * 0.6, ..Widths::all(j) };
    frame(b, hole, w, (-depth / 2.0, depth / 2.0), parts);
    let clear = hole.inside(w);
    let n = f.count();
    let stile = f.stile();
    let track = depth * 0.24;
    let thick = depth * 0.4;
    let mut mover = 0;
    for i in 0..n {
        // Neighbours overlap by one stile.
        let (x, each) = f.pane(i, clear.width(), stile);
        let x = clear.x.0 + x;
        let (to, moving) = f.slides(i);
        let side = f.out() * if moving { 1.0 } else { -1.0 };
        // A hair between the two that meet in the middle.
        let hair = if n > 2 && n.is_multiple_of(2) { 0.001f64.min(each * 0.01) } else { 0.0 };
        let (a, c) = (if i == n / 2 { hair } else { 0.0 }, if i + 1 == n / 2 { hair } else { 0.0 });
        let p = Pane { x: (x + a, x + each - c), z: (clear.z.0 + 0.002, clear.z.1 - 0.002) };
        let y = side * track;
        let mut one = Body::default();
        let i_ = sash(&mut one, p, stile, (y - thick / 2.0, y + thick / 2.0), finish);
        if moving && door && p.height() > 1.4 {
            let handle = one.part(Part::new("handle", HANDLE));
            // On the stile that closes against the frame or the other pane.
            let x = if to < 0.0 { i_.x.1.midpoint(p.x.1) } else { i_.x.0.midpoint(p.x.0) };
            for s in [-1.0, 1.0] {
                let face = y + s * thick / 2.0;
                let at = |z: f64, d: f64| Vec3::new(x, face + s * d, p.z.0 + z);
                if s == side.signum() {
                    one.add(make::rod(at(0.85, 0.035), at(1.2, 0.035), 0.009, 12), handle);
                    for z in [0.89, 1.16] {
                        one.add(make::rod(at(z, 0.0), at(z, 0.035), 0.006, 10), handle);
                    }
                }
            }
        }
        if moving {
            b.hang(one, vec![Step::new(mover, Way::Slide { by: Vec3::new(to * (each - stile), 0.0, 0.0) })])?;
            mover += 1;
        } else {
            b.append(one)?;
        }
    }
    Ok(())
}

/// Sections that roll up on tracks and under the ceiling.
fn garage(b: &mut Body, f: &Fill) -> Res<()> {
    let parts = boards(b, "frame", DOOR_FRAME);
    let out = f.out();
    let j = 0.03f64.min(f.w * 0.05).min(f.h * 0.05);
    let half = f.t / 2.0;
    frame(b, Pane { x: (0.0, f.w), z: (0.0, f.h) }, Widths::door(j), (-half - 0.001, half + 0.001), parts);
    // The door runs right behind the inner face of the wall and covers the frame. Its hinges are on
    // the side of the room, so that the sections open a gap in the bend and never meet in it.
    let thick = 0.042;
    let inner = half + 0.004 + thick;
    let (x0, x1) = (-0.02, f.w + 0.02);
    let top = f.h + 0.02;
    let radius = (0.3f64.min(top * 0.4) - thick).max(top * 0.1);
    let rows = ((top / 0.53).round() as u32).clamp(1, 60);
    let each = top / f64::from(rows);
    let columns = f.count();
    let way = Track { y: out * inner, out, top, radius, coil: false, low: 0.0, high: 0.0, lift: (top - 0.1).max(0.0) };
    for r in 0..rows {
        let way = Track { low: each * f64::from(r) + 0.002, high: each * f64::from(r + 1) - 0.002, ..way };
        let (o, up, h) = way.chord(0.0);
        // Away from the outside.
        let back = mat::unit(mat::X.cross(up)) * -out;
        let at = |x: f64, y: f64, z: f64| o + mat::X * x + back * y + up * z;
        let slab = |x0: f64, x1: f64, z0: f64, z1: f64, y0: f64, y1: f64, bevel: f64| {
            let ring = |y: f64, d: f64| [at(x0 + d, y, z0 + d), at(x1 - d, y, z0 + d), at(x1 - d, y, z1 - d), at(x0 + d, y, z1 - d)];
            let mut m = make::block(ring(y1, 0.0), ring(y0, bevel));
            if m.volume() < 0.0 {
                m.flip();
            }
            m
        };
        let mut one = Body::default();
        let leaf = one.part(Part::new("leaf", GARAGE_LEAF));
        one.add(slab(x0, x1, 0.0, h, -thick, 0.0, 0.004), leaf);
        let cell = (x1 - x0) / f64::from(columns);
        for i in 0..columns {
            let (l, m) = (cell * 0.1, h * 0.17);
            let x = x0 + cell * f64::from(i);
            // The raised field faces the outside, in front of the section.
            one.add(slab(x + l, x + cell - l, m, h - m, -thick - 0.008, -thick, 0.012f64.min(l)), leaf);
        }
        if r == 0 && f.w > 0.8 {
            let handle = one.part(Part::new("handle", HANDLE));
            let x = f.w / 2.0;
            let z = h * 0.08;
            let grip = -thick - 0.03;
            one.add(make::rod(at(x - 0.09, grip, z), at(x + 0.09, grip, z), 0.009, 12), handle);
            for x in [x - 0.075, x + 0.075] {
                one.add(make::rod(at(x, -thick, z), at(x, grip, z), 0.007, 10), handle);
            }
        }
        b.hang(one, vec![Step::new(0, Way::Track(way))])?;
    }
    let rail = b.part(Part::new("track", TRACK));
    let steps: Vec<f64> = (0..=8).map(|i| top + radius * FRAC_PI_2 * f64::from(i) / 8.0).collect();
    let length = top + radius * FRAC_PI_2 + top;
    let mut line = vec![0.0];
    line.extend(steps);
    line.push(length);
    for x in [x0 - 0.025, x1 + 0.025] {
        for w in line.windows(2) {
            let (Some(a), Some(c)) = (w.first(), w.get(1)) else { continue };
            let place = |s: f64| {
                let ((p, a), t) = (way.point(s), thick / 2.0);
                let p = p + Vec2::new(-t * a.cos(), t * a.sin());
                Vec3::new(x, out * (inner + p.x), p.y)
            };
            let (a, c) = (place(*a), place(*c));
            let d = mat::unit(c - a);
            let v = mat::unit(d.cross(mat::X));
            let ring = [Vec2::new(-0.018, -0.016), Vec2::new(0.018, -0.016), Vec2::new(0.018, 0.016), Vec2::new(-0.018, 0.016)];
            b.add(make::bar(a, c, mat::X, v * -1.0, &ring), rail);
        }
    }
    b.solids.iter_mut().filter(|m| m.volume() < 0.0).for_each(TriMesh::flip);
    Ok(())
}

/// A moving part from above, in the coordinates of its opening.
pub(crate) struct Above {
    pub mover: u32,
    pub corners: [Vec2; 4],
    /// The line it turns about.
    pub pin: Option<Vec2>,
    /// Along the wall when closed, from and to.
    pub closed: [f64; 2],
    /// In the middle of its depth when closed.
    pub y: f64,
}

/// The moving parts from above when the movers have these shares.
pub(crate) fn from_above(f: &Fill, shares: &[f64]) -> Vec<Above> {
    let Ok(b) = fill(&Fill { open: 0.0, each: Vec::new(), ..f.clone() }) else { return Vec::new() };
    let one = |l: &super::body::Loose| {
        let own = |m: &&TriMesh| {
            let n = usize::from(m.part.first().copied().unwrap_or(0));
            l.parts.contains(&n) && b.parts.get(n).is_some_and(|p| p.name != "handle")
        };
        let (lo, hi) = b.solids.iter().filter(own).filter_map(TriMesh::bounds).reduce(super::body::join)?;
        let zero = mat::inverse(&chain(&l.steps, &[]))?;
        let m = chain(&l.steps, shares).mul(&zero);
        let at = |x: f64, y: f64| m.apply(Vec3::new(x, y, 0.0)).xy();
        let pin = l.steps.iter().find_map(|s| if let Way::Turn { pin, .. } = s.way { Some(pin.xy()) } else { None });
        Some(Above {
            mover: l.steps.last()?.mover,
            corners: [at(lo.x, lo.y), at(hi.x, lo.y), at(hi.x, hi.y), at(lo.x, hi.y)],
            pin,
            closed: [lo.x, hi.x],
            y: lo.y.midpoint(hi.y),
        })
    };
    b.loose.iter().filter_map(one).collect()
}

#[cfg(test)]
mod tests;
