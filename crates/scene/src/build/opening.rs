//! What fills the openings of walls: doors, windows, sliding panels and garage doors.
//!
//! Everything is made in the coordinates of the opening, in metres: x along the wall from the
//! start of the opening, y from the middle of the wall to its left, z up from the sill. Sizes of
//! profiles are those of ordinary joinery and shrink when the opening is too small for them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use bidcad_doc::OpeningKind;
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::TriMesh;

use super::body::{Baked, Body, Finish, Part, Uv, bake, make};
use super::{Res, mat};

/// An opening that fits in its wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fill {
    pub kind: OpeningKind,
    pub w: f64,
    pub h: f64,
    /// Thickness of the wall.
    pub t: f64,
    pub hinge_end: bool,
    pub swing_right: bool,
    /// 0 to 1.
    pub open: f64,
    pub panels: u32,
}

/// Joinery ready to be drawn, by its definition: most doors of a house are alike.
#[derive(Default)]
pub(crate) struct Store(RefCell<HashMap<[u64; 7], (Arc<Baked>, bool)>>);

impl Store {
    pub fn get(&self, f: &Fill) -> Res<Arc<Baked>> {
        let flags = u64::from(f.hinge_end) | u64::from(f.swing_right) << 1;
        let n = [f.w, f.h, f.t, f.open].map(f64::to_bits);
        let key = [f.kind as u64, n[0], n[1], n[2], n[3], flags, u64::from(f.panels)];
        if let Some((b, used)) = self.0.borrow_mut().get_mut(&key) {
            *used = true;
            return Ok(b.clone());
        }
        let made = Arc::new(bake(&fill(f)?)?);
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
    /// How many leaves or panes there are side by side.
    pub fn count(&self) -> u32 {
        let by = |size: f64, least: u32| ((self.w / size).round() as u32).max(least);
        let n = match self.kind {
            OpeningKind::Hole | OpeningKind::SlidingDoor => return 1,
            OpeningKind::Door => return 1,
            OpeningKind::DoubleDoor => return 2,
            _ if self.panels > 0 => self.panels,
            OpeningKind::GlassSlider => by(1.3, 2),
            OpeningKind::GarageDoor => by(0.65, 1),
            OpeningKind::Window => by(0.75, 1),
            OpeningKind::SlidingWindow => by(1.0, 2),
            OpeningKind::AwningWindow => by(1.2, 1),
            OpeningKind::FixedWindow => by(1.6, 1),
        };
        n.clamp(1, MAX_PANELS)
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
    let mut b = Body::default();
    if f.w < 0.01 || f.h < 0.01 {
        return Ok(b);
    }
    match f.kind {
        OpeningKind::Hole => {}
        OpeningKind::Door | OpeningKind::DoubleDoor => swing_door(&mut b, f)?,
        OpeningKind::SlidingDoor => pocket_door(&mut b, f)?,
        OpeningKind::GlassSlider | OpeningKind::SlidingWindow => slider(&mut b, f)?,
        OpeningKind::GarageDoor => garage(&mut b, f)?,
        OpeningKind::Window | OpeningKind::AwningWindow | OpeningKind::FixedWindow => window(&mut b, f)?,
    }
    Ok(b)
}

/// Lining over the full depth of the wall, a stop for the leaf and a casing on both faces.
/// Returns the clear opening.
fn door_frame(b: &mut Body, f: &Fill, stop: Option<(f64, f64)>) -> Pane {
    let parts = boards(b, "frame", DOOR_FRAME);
    let j = 0.032f64.min(f.w * 0.1).min(f.h * 0.05);
    let half = f.t / 2.0;
    let hole = Pane { x: (0.0, f.w), z: (0.0, f.h) };
    // A hair proud of the plaster, so the two never lie in one plane.
    let lip = 0.001;
    frame(b, hole, Widths::door(j), (-half - lip, half + lip), parts);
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
    for (p, hinge_end) in leaves {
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
        let turn = f.open * FRAC_PI_2 * out * if hinge_end { -1.0 } else { 1.0 };
        one.transform(&mat::turn_z(turn, pin))?;
        b.append(one)?;
    }
    Ok(())
}

/// A leaf that slides into the wall.
fn pocket_door(b: &mut Body, f: &Fill) -> Res<()> {
    let clear = door_frame(b, f, None);
    let thick = 0.036f64.min(f.t * 0.4);
    let mut leaf = Body::default();
    let p = Pane { x: (clear.x.0 - 0.002, clear.x.1 + 0.002), z: (0.006, clear.z.1 + 0.002) };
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
    leaf.transform(&mat::translate(Vec3::new(away * f.open * (clear.width() - 0.03).max(0.0), 0.0, 0.0)))?;
    b.append(leaf)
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
    for i in 0..n {
        let x = clear.x.0 + (each + j) * f64::from(i);
        let p = Pane { x: (x, x + each), ..clear };
        if i > 0 {
            b.add(Pane { x: (x - j, x), ..clear }.block(y), parts.up);
        }
        // Middle panes of a wide window are fixed.
        let fixed = f.kind == OpeningKind::FixedWindow || (f.kind == OpeningKind::Window && n > 2 && i > 0 && i + 1 < n);
        if fixed {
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
        let hinge_end = if n == 1 { f.hinge_end } else { i > 0 };
        let handle = one.part(Part::new("handle", HANDLE));
        let turn = if f.kind == OpeningKind::AwningWindow {
            if p.height() > 0.3 {
                let x = p.x.0.midpoint(p.x.1);
                lever(&mut one, handle, Vec3::new(x, face, p.z.0.midpoint(i_.z.0)), out, mat::X);
            }
            mat::turn_x(out * f.open * 0.8, Vec3::new(0.0, face, p.z.1))
        } else {
            if p.height() > 0.3 {
                let x = if hinge_end { p.x.0.midpoint(i_.x.0) } else { p.x.1.midpoint(i_.x.1) };
                lever(&mut one, handle, Vec3::new(x, face, p.z.0 + p.height() * 0.45), out, -mat::Z);
            }
            let pin = Vec3::new(if hinge_end { p.x.1 } else { p.x.0 }, face, 0.0);
            mat::turn_z(f.open * FRAC_PI_2 * out * if hinge_end { -1.0 } else { 1.0 }, pin)
        };
        one.transform(&turn)?;
        b.append(one)?;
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
    let j = if door { 0.045f64 } else { 0.035 }.min(f.w * 0.05).min(f.h * 0.06);
    let w = Widths { low: j * 0.6, ..Widths::all(j) };
    frame(b, hole, w, (-depth / 2.0, depth / 2.0), parts);
    let clear = hole.inside(w);
    let n = f.count();
    let stile = if door { 0.06f64 } else { 0.045 }.min(clear.width() / f64::from(n) * 0.2);
    // Neighbours overlap by one stile.
    let each = (clear.width() + stile * f64::from(n - 1)) / f64::from(n);
    let track = depth * 0.24;
    let thick = depth * 0.4;
    for i in 0..n {
        let x = clear.x.0 + (each - stile) * f64::from(i);
        // An even row opens in its middle, any other at the side without the hinge.
        let half = n / 2;
        let (to, moving) = if n > 2 && n.is_multiple_of(2) {
            if i < half { (-1.0, (half - 1 - i).is_multiple_of(2)) } else { (1.0, (i - half).is_multiple_of(2)) }
        } else if f.hinge_end {
            (1.0, (n - 1 - i) % 2 == 1)
        } else {
            (-1.0, i % 2 == 1)
        };
        let side = f.out() * if moving { 1.0 } else { -1.0 };
        let shift = if moving { to * f.open * (each - stile) } else { 0.0 };
        let p = Pane { x: (x + shift, x + each + shift), z: (clear.z.0 + 0.002, clear.z.1 - 0.002) };
        let y = side * track;
        let i_ = sash(b, p, stile, (y - thick / 2.0, y + thick / 2.0), finish);
        if moving && door && p.height() > 1.4 {
            let handle = b.part(Part::new("handle", HANDLE));
            // On the stile that closes against the frame or the other pane.
            let x = if to < 0.0 { i_.x.1.midpoint(p.x.1) } else { i_.x.0.midpoint(p.x.0) };
            for s in [-1.0, 1.0] {
                let face = y + s * thick / 2.0;
                let at = |z: f64, d: f64| Vec3::new(x, face + s * d, p.z.0 + z);
                if s == side.signum() {
                    b.add(make::rod(at(0.85, 0.035), at(1.2, 0.035), 0.009, 12), handle);
                    for z in [0.89, 1.16] {
                        b.add(make::rod(at(z, 0.0), at(z, 0.035), 0.006, 10), handle);
                    }
                }
            }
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
    let leaf = b.part(Part::new("leaf", GARAGE_LEAF));
    // The door runs right behind the inner face of the wall and covers the frame.
    let thick = 0.042;
    let inner = half + 0.004;
    let (x0, x1) = (-0.02, f.w + 0.02);
    let top = f.h + 0.02;
    let radius = 0.3f64.min(top * 0.4);
    let track = |s: f64| -> (Vec2, f64) {
        // Along the track: up, round a quarter circle, and level away from the wall.
        let quarter = radius * FRAC_PI_2;
        let rise = top;
        if s <= rise {
            (Vec2::new(0.0, s), 0.0)
        } else if s <= rise + quarter {
            let a = (s - rise) / radius;
            (Vec2::new(radius * (1.0 - a.cos()), rise + radius * a.sin()), a)
        } else {
            (Vec2::new(radius + s - rise - quarter, rise + radius), FRAC_PI_2)
        }
    };
    let rows = ((top / 0.53).round() as u32).clamp(1, 60);
    let each = top / f64::from(rows);
    let columns = f.count();
    let lift = f.open * (top - 0.1).max(0.0);
    let bow = |p: Vec2| Vec3::new(0.0, out * (inner + p.x), p.y);
    for r in 0..rows {
        let (s0, s1) = (lift + each * f64::from(r) + 0.002, lift + each * f64::from(r + 1) - 0.002);
        let (a, c) = (track(s0).0, track(s1).0);
        let up = mat::unit(bow(c) - bow(a));
        let h = (bow(c) - bow(a)).len();
        // Away from the outside.
        let back = mat::unit(mat::X.cross(up)) * -out;
        let o = bow(a);
        let at = |x: f64, y: f64, z: f64| o + mat::X * x + back * y + up * z;
        let slab = |x0: f64, x1: f64, z0: f64, z1: f64, y0: f64, y1: f64, bevel: f64| {
            let ring = |y: f64, d: f64| [at(x0 + d, y, z0 + d), at(x1 - d, y, z0 + d), at(x1 - d, y, z1 - d), at(x0 + d, y, z1 - d)];
            let mut m = make::block(ring(y1, 0.0), ring(y0, bevel));
            if m.volume() < 0.0 {
                m.flip();
            }
            m
        };
        b.add(slab(x0, x1, 0.0, h, 0.0, thick, 0.004), leaf);
        let cell = (x1 - x0) / f64::from(columns);
        for i in 0..columns {
            let (l, m) = (cell * 0.1, h * 0.17);
            let x = x0 + cell * f64::from(i);
            // The raised field faces the outside, in front of the section.
            b.add(slab(x + l, x + cell - l, m, h - m, -0.008, 0.0, 0.012f64.min(l)), leaf);
        }
        if r == 0 && f.w > 0.8 {
            let handle = b.part(Part::new("handle", HANDLE));
            let x = f.w / 2.0;
            let z = h * 0.08;
            b.add(make::rod(at(x - 0.09, -0.03, z), at(x + 0.09, -0.03, z), 0.009, 12), handle);
            for x in [x - 0.075, x + 0.075] {
                b.add(make::rod(at(x, 0.0, z), at(x, -0.03, z), 0.007, 10), handle);
            }
        }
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
            let place = |s: f64| bow(track(s).0 + Vec2::new(thick / 2.0 * track(s).1.cos(), -thick / 2.0 * track(s).1.sin())) + mat::X * x;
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

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [OpeningKind; 10] = [
        OpeningKind::Hole,
        OpeningKind::Door,
        OpeningKind::DoubleDoor,
        OpeningKind::SlidingDoor,
        OpeningKind::GlassSlider,
        OpeningKind::GarageDoor,
        OpeningKind::Window,
        OpeningKind::SlidingWindow,
        OpeningKind::AwningWindow,
        OpeningKind::FixedWindow,
    ];

    #[test]
    fn every_solid_is_closed_and_outward_at_any_size() {
        for kind in KINDS {
            for (w, h, t) in [(0.9, 2.1, 0.15), (1.8, 1.2, 0.3), (0.02, 0.02, 0.02), (0.3, 0.2, 0.05), (12.0, 6.0, 1.0), (0.05, 4.0, 0.1)] {
                for (hinge_end, swing_right, open) in [(false, false, 0.0), (true, false, 0.4), (false, true, 1.0), (true, true, 0.7)] {
                    let f = Fill { kind, w, h, t, hinge_end, swing_right, open, panels: 0 };
                    let b = fill(&f).unwrap();
                    for s in &b.solids {
                        assert!(s.check().is_manifold() && s.volume() > 0.0, "{f:?}: {:?} {}", s.check(), s.volume());
                    }
                }
            }
        }
    }

    #[test]
    fn a_closed_door_fits_in_its_opening_and_an_open_one_does_not() {
        let f = Fill { kind: OpeningKind::Door, w: 0.9, h: 2.1, t: 0.15, hinge_end: false, swing_right: false, open: 0.0, panels: 0 };
        let (lo, hi) = fill(&f).unwrap().bounds().unwrap();
        assert!(lo.y > -0.2 && hi.y < 0.2 && lo.z >= 0.0 && hi.z < 2.2, "{lo:?} {hi:?}");
        let (_, hi) = fill(&Fill { open: 1.0, ..f }).unwrap().bounds().unwrap();
        assert!(hi.y > 0.8, "{hi:?}");
        let (lo, _) = fill(&Fill { open: 1.0, swing_right: true, ..f }).unwrap().bounds().unwrap();
        assert!(lo.y < -0.8);
    }
}
