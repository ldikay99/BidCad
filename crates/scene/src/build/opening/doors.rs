//! Doors beyond the ordinary one: those that slide on the wall or past each other, fold, swing both
//! ways, turn on a pivot, roll up, and gates.

use std::f64::consts::FRAC_PI_2;

use bidcad_geom::{Vec2, Vec3};

use super::{Boards, DOOR_FRAME, DOOR_LEAF, Fill, GARAGE_LEAF, GLASS, HANDLE, PLAY, Pane, TRACK, Widths, boards, door_frame, frame, panel_leaf};
use crate::build::body::{Body, Finish, Part, Uv, make};
use crate::build::{Res, mat};
use crate::moving::{FOLDED, KNUCKLE, Step, Track, Way};

/// Iron of gates.
const IRON: Finish = Finish::Named("metal.black");
const FLAT_LEAF: Finish = Finish::Named("lacquer.white");

/// How far a pivot has to be from the end of its leaf so that the corner behind it stays clear of
/// the jamb: `play` is the gap there.
fn inset(thick: f64, play: f64) -> f64 {
    ((thick * thick / 4.0 - play * play) / (2.0 * play)).max(thick * 0.5) + 0.002
}

fn turn(mover: usize, pin: Vec3, to: f64) -> Step {
    Step::new(mover as u32, Way::Turn { pin, axis: mat::Z, from: 0.0, to })
}

/// A plate on both faces of a leaf.
fn plates(b: &mut Body, p: Pane, y: (f64, f64)) {
    let part = b.part(Part::new("handle", HANDLE));
    b.add(p.block((y.0 - 0.0015, y.0)), part);
    b.add(p.block((y.1, y.1 + 0.0015)), part);
}

/// A leaf of glass above and wood below, for doors that people push from both sides.
fn see_through(b: &mut Body, p: Pane, y: (f64, f64), parts: Boards) {
    let s = 0.1f64.min(p.width() * 0.2);
    let w = Widths { start: s, end: s, low: (s * 1.6).min(p.height() * 0.2), high: s.min(p.height() * 0.2) };
    frame(b, p, w, y, parts);
    let i = p.inside(w);
    let mid = y.0.midpoint(y.1);
    let rail = (p.z.0 + 0.92, p.z.0 + 1.06);
    let thin = (y.1 - y.0) * 0.2;
    let mut pane = i;
    if i.z.1 - rail.1 > 0.3 {
        b.add(Pane { x: i.x, z: rail }.block(y), parts.level);
        b.add(Pane { x: i.x, z: (i.z.0, rail.0) }.block((mid - thin, mid + thin)), parts.up);
        pane.z.0 = rail.1;
    }
    let glass = b.part(Part::new("glass", GLASS));
    b.add(pane.grown(0.004).block((mid - 0.004, mid + 0.004)), glass);
}

/// The opening between jambs, in halves for two leaves.
fn halves(clear: Pane, two: bool, end: bool) -> Vec<(Pane, bool)> {
    let middle = clear.x.0.midpoint(clear.x.1);
    if two { vec![(Pane { x: (clear.x.0, middle), ..clear }, false), (Pane { x: (middle, clear.x.1), ..clear }, true)] } else { vec![(clear, end)] }
}

/// Leaves in the middle of the wall that swing to both sides and come to rest in between.
pub(super) fn both_ways(b: &mut Body, f: &Fill) -> Res<()> {
    let clear = door_frame(b, f, None);
    let thick = 0.04f64.min(f.t * 0.6);
    let play = 0.004;
    let y = (-thick / 2.0, thick / 2.0);
    for (i, (p, end)) in halves(clear, f.count() == 2, f.hinge_end).into_iter().enumerate() {
        let leaf = Pane { x: (p.x.0 + play, p.x.1 - play), z: (p.z.0 + 0.008, p.z.1 - play) };
        if leaf.width() < 0.02 || leaf.height() < 0.05 {
            continue;
        }
        let mut one = Body::default();
        let parts = boards(&mut one, "leaf", DOOR_LEAF);
        see_through(&mut one, leaf, y, parts);
        let (hinge, away) = if end { (leaf.x.1, -1.0) } else { (leaf.x.0, 1.0) };
        if leaf.height() > 1.2 && leaf.width() > 0.3 {
            // A plate to push where the leaf ends, and one for feet.
            let edge = if end { leaf.x.0 } else { leaf.x.1 } - away * 0.055;
            plates(&mut one, Pane { x: (edge - 0.03, edge + 0.03), z: (0.98, 1.28) }, y);
            plates(&mut one, Pane { x: (leaf.x.0 + 0.03, leaf.x.1 - 0.03), z: (leaf.z.0 + 0.015, leaf.z.0 + 0.135) }, y);
        }
        let pin = Vec3::new(hinge + away * inset(thick, play).min(leaf.width() * 0.3), 0.0, 0.0);
        let to = FRAC_PI_2 * f.out() * away;
        let way = Way::Turn { pin, axis: mat::Z, from: -to, to };
        b.hang(one, vec![Step { span: [-1.0, 1.0], ..Step::new(i as u32, way) }])?;
    }
    Ok(())
}

/// A leaf that hangs from a rail on the face of the wall.
pub(super) fn on_the_wall(b: &mut Body, f: &Fill) -> Res<()> {
    door_frame(b, f, None);
    let out = f.out();
    let two = f.count() == 2;
    // In front of the casing.
    let near = f.t / 2.0 + 0.021;
    let thick = 0.036;
    let depth = |a: f64, c: f64| ((out * a).min(out * c), (out * a).max(out * c));
    let over = 0.05f64.min(f.w * 0.1);
    let whole = Pane { x: (-over, f.w + over), z: (0.012, f.h + over) };
    let mut far = (whole.x.0, whole.x.1);
    let high = f.h + over + 0.055;
    for (i, (p, end)) in halves(whole, two, f.hinge_end).into_iter().enumerate() {
        // Alone it goes away from its handle; two part in the middle.
        let away = if end { 1.0 } else { -1.0 };
        let leaf = if two { Pane { x: (p.x.0 + if end { 0.002 } else { 0.0 }, p.x.1 - if end { 0.0 } else { 0.002 }), ..p } } else { p };
        if leaf.height() < 0.05 {
            continue;
        }
        let mut one = Body::default();
        plank_leaf(&mut one, leaf, depth(near, near + thick), out);
        let iron = one.part(Part::new("handle", IRON));
        let strap = |x: f64| Pane { x: (x - 0.02, x + 0.02), z: (leaf.z.1 - 0.22f64.min(leaf.height() * 0.3), high + 0.012) };
        for x in [leaf.x.0 + leaf.width() * 0.16, leaf.x.1 - leaf.width() * 0.16] {
            one.add(strap(x).block(depth(near + thick, near + thick + 0.006)), iron);
            // The wheel runs on the rail.
            let y = |d: f64| Vec3::new(x, out * d, high + 0.022);
            one.add(make::rod(y(near + 0.004), y(near + thick + 0.001), 0.032, 20), iron);
        }
        if leaf.height() > 1.2 {
            let x = if end { leaf.x.0 } else { leaf.x.1 } + away * 0.07;
            let at = |z: f64, d: f64| Vec3::new(x, out * (near + thick + d), z);
            one.add(make::rod(at(0.88, 0.035), at(1.22, 0.035), 0.01, 12), iron);
            for z in [0.92, 1.18] {
                one.add(make::rod(at(z, 0.0), at(z, 0.035), 0.007, 10), iron);
            }
        }
        let by = away * (leaf.width() - over).max(0.0);
        far = (far.0.min(leaf.x.0 + by), far.1.max(leaf.x.1 + by));
        b.hang(one, vec![Step::new(i as u32, Way::Slide { by: Vec3::new(by, 0.0, 0.0) })])?;
    }
    let rail = b.part(Part::new("track", IRON));
    b.add(Pane { x: far, z: (high - 0.05, high - 0.012) }.block(depth(near + 0.012, near + 0.024)), rail);
    let n = ((far.1 - far.0) / 0.6).ceil().clamp(2.0, 60.0) as usize;
    for i in 0..n {
        let x = far.0 + 0.05 + (far.1 - far.0 - 0.1) * i as f64 / (n - 1) as f64;
        let y = |d: f64| Vec3::new(x, out * d, high - 0.031);
        b.add(make::rod(y(f.t / 2.0), y(near + 0.012), 0.008, 10), rail);
    }
    Ok(())
}

/// Upright boards with a rail across at the top, in the middle and below.
fn plank_leaf(b: &mut Body, p: Pane, y: (f64, f64), out: f64) {
    let parts = boards(b, "leaf", DOOR_LEAF);
    let n = (p.width() / 0.14).round().clamp(1.0, 60.0);
    let each = p.width() / n;
    let split = y.0 + (y.1 - y.0) * if out > 0.0 { 0.65 } else { 0.35 };
    let (back, front) = if out > 0.0 { ((y.0, split), (split, y.1)) } else { ((split, y.1), (y.0, split)) };
    for i in 0..n as usize {
        let x = p.x.0 + each * i as f64;
        b.add(Pane { x: (x, x + each - 0.002f64.min(each * 0.1)), ..p }.block(back), parts.up);
    }
    let s = 0.12f64.min(p.width() * 0.2);
    for z in [p.z.0, p.z.0.midpoint(p.z.1) - s / 2.0, p.z.1 - s] {
        b.add(Pane { x: (p.x.0 + s, p.x.1 - s), z: (z, z + s) }.block(front), parts.level);
    }
    for x in [p.x.0, p.x.1 - s] {
        b.add(Pane { x: (x, x + s), ..p }.block(front), parts.up);
    }
}

/// Two or three leaves on two tracks.
pub(super) fn bypass(b: &mut Body, f: &Fill) -> Res<()> {
    let clear = door_frame(b, f, None);
    let out = f.out();
    let n = f.count();
    let thick = 0.034f64.min(f.t * 0.36);
    let track = thick / 2.0 + 0.003f64.min(f.t * 0.05);
    let lap = 0.035f64.min(clear.width() * 0.05);
    let each = (clear.width() + lap * f64::from(n - 1)) / f64::from(n);
    // The rail they hang from hides their upper edge.
    let head = 0.045f64.min(clear.height() * 0.05);
    let rail = b.part(Part::new("track", TRACK));
    let deep = (track + thick / 2.0 + 0.004).min(f.t / 2.0);
    b.add(Pane { x: clear.x, z: (clear.z.1 - head * 0.4, clear.z.1) }.block((-deep, deep)), rail);
    b.add(Pane { x: clear.x, z: (0.0, 0.004) }.block((-deep, deep)), rail);
    for i in 0..n {
        let x = clear.x.0 + (each - lap) * f64::from(i);
        let p = Pane { x: (x + 0.001, x + each - 0.001), z: (0.01, clear.z.1 - head * 0.45) };
        let y = out * track * if i % 2 == 0 { 1.0 } else { -1.0 };
        let mut one = Body::default();
        let parts = boards(&mut one, "leaf", FLAT_LEAF);
        let ys = (y - thick / 2.0, y + thick / 2.0);
        let s = 0.03f64.min(p.width() * 0.1);
        frame(&mut one, p, Widths::all(s), ys, parts);
        one.add(p.inside(Widths::all(s)).block((y - thick * 0.3, y + thick * 0.3)), parts.up);
        if p.height() > 1.2 && p.width() > 0.3 {
            // Sunk pulls near both ends: a leaf goes over its neighbour.
            let part = one.part(Part::new("handle", HANDLE));
            for x in [p.x.0 + 0.055, p.x.1 - 0.055] {
                one.add(Pane { x: (x - 0.012, x + 0.012), z: (0.95, 1.13) }.block((y - thick * 0.42, y + thick * 0.42)), part);
            }
        }
        // Those of one track do not touch where they lap over the middle one.
        let by = if n == 3 && i != 1 { each - 2.0 * lap - 0.004 } else { each - lap };
        let slide = |by: f64| Way::Slide { by: Vec3::new(by, 0.0, 0.0) };
        let steps = if n == 3 && i == 1 {
            vec![Step { span: [-1.0, 1.0], ..Step::new(i, slide(2.0 * by)) }]
        } else {
            vec![Step::new(i, slide(if i == 0 { by } else { -by }))]
        };
        if n == 3 && i == 1 {
            // Its share of 0 is in the middle of the way.
            one.transform(&mat::translate(Vec3::new(-by, 0.0, 0.0)))?;
        }
        b.hang(one, steps)?;
    }
    Ok(())
}

/// Pairs of leaves that fold against the jambs.
pub(super) fn folding(b: &mut Body, f: &Fill) -> Res<()> {
    let clear = door_frame(b, f, None);
    let out = f.out();
    let n = f.count();
    let play = 0.005f64.min(clear.width() * 0.01);
    let head = 0.03f64.min(clear.height() * 0.03);
    let rail = b.part(Part::new("track", TRACK));
    b.add(Pane { x: clear.x, z: (clear.z.1 - head * 0.5, clear.z.1) }.block((-0.014f64.min(f.t / 2.0), 0.014f64.min(f.t / 2.0))), rail);
    let each = (clear.width() - 2.0 * play) / f64::from(n);
    let thick = 0.03f64.min(f.t * 0.5).min(each * 0.3);
    let set = inset(thick, play).min(each * 0.3);
    // Hinges stand a little off the faces: folded leaves do not touch.
    let knuckle = KNUCKLE.min(thick * 0.1);
    for (pack, (count, end)) in f.packs().into_iter().enumerate() {
        let (jamb, away) = if end { (clear.x.1 - play, -1.0) } else { (clear.x.0 + play, 1.0) };
        for i in 0..count {
            let (a, c) = (jamb + away * each * f64::from(i), jamb + away * each * f64::from(i + 1));
            // A hair between neighbours.
            let leaf = Pane { x: (a.min(c) + 0.001, a.max(c) - 0.001), z: (0.01, clear.z.1 - head * 0.55) };
            if leaf.width() < 0.01 || leaf.height() < 0.05 {
                continue;
            }
            let mut one = Body::default();
            panel_leaf(&mut one, leaf, (-thick / 2.0, thick / 2.0));
            // A knob on the last leaf, near its hinge: there the hand has the least to do.
            if i + 1 == count && leaf.height() > 1.2 {
                let part = one.part(Part::new("handle", HANDLE));
                let x = a + away * 0.045f64.min(each * 0.3);
                let y = |d: f64| Vec3::new(x, out * (thick / 2.0 + d), 1.0);
                one.add(make::rod(y(0.0), y(0.022), 0.006, 10), part);
                one.add(make::rod(y(0.022), y(0.032), 0.015, 16), part);
            }
            let fold = Way::Fold {
                first: Vec2::new(jamb + away * set, 0.0),
                inner: -out * (thick / 2.0 + knuckle),
                outer: out * (thick / 2.0 + knuckle),
                inset: set,
                each: away * each,
                nth: i,
                side: out,
                from: 0.0,
                to: FOLDED,
            };
            b.hang(one, vec![Step::new(pack as u32, fold)])?;
        }
    }
    Ok(())
}

/// Narrow leaves folded like a bellows, with a post that closes against the jamb.
pub(super) fn accordion(b: &mut Body, f: &Fill) -> Res<()> {
    let clear = door_frame(b, f, None);
    let out = f.out();
    let n = f.count();
    let (head, post) = (0.03f64.min(clear.height() * 0.03), 0.035f64.min(clear.width() * 0.1));
    let rail = b.part(Part::new("track", TRACK));
    b.add(Pane { x: clear.x, z: (clear.z.1 - head * 0.5, clear.z.1) }.block((-0.016f64.min(f.t / 2.0), 0.016f64.min(f.t / 2.0))), rail);
    let (closed, open) = (0.2f64, 1.48);
    let (jamb, away) = if f.hinge_end { (clear.x.1 - 0.004, -1.0) } else { (clear.x.0 + 0.004, 1.0) };
    let share = (clear.width() - post - 0.01).max(0.01) / f64::from(n);
    let thick = 0.007f64.min(share * 0.2);
    // The hinges are on both faces by turns, which makes the bellows longer by a little each.
    let each = (share - thick * closed.sin()) / closed.cos();
    let z = (0.012, clear.z.1 - head * 0.55);
    let fold = |nth: u32| Way::Fold {
        first: Vec2::new(jamb, out * thick / 2.0),
        inner: -out * thick / 2.0,
        outer: out * thick / 2.0,
        inset: 0.0,
        each: away * each,
        nth,
        side: out,
        from: closed,
        to: open,
    };
    let gap = 0.0015f64.min(each * 0.05);
    for i in 0..n {
        let (a, c) = (jamb + away * each * f64::from(i), jamb + away * each * f64::from(i + 1));
        let leaf = Pane { x: (a.min(c) + gap, a.max(c) - gap), z };
        let mut one = Body::default();
        let part = one.part(Part::new("leaf", FLAT_LEAF).uv(Uv::Along(mat::Z)));
        one.add(leaf.block((-thick / 2.0, thick / 2.0)), part);
        b.hang(one, vec![Step::new(0, fold(i))])?;
    }
    let from = jamb + away * each * f64::from(n);
    let pane = Pane { x: (from.min(from + away * post) + 0.0015, from.max(from + away * post)), z };
    let mut one = Body::default();
    let parts = boards(&mut one, "leaf", FLAT_LEAF);
    let deep = 0.02f64.min(f.t * 0.4);
    one.add(pane.block((-deep, deep)), parts.up);
    if clear.height() > 1.2 {
        let part = one.part(Part::new("handle", HANDLE));
        let x = pane.x.0.midpoint(pane.x.1);
        for s in [-1.0, 1.0] {
            let at = |z: f64, d: f64| Vec3::new(x, s * (deep + d), z);
            one.add(make::rod(at(0.95, 0.024), at(1.11, 0.024), 0.006, 10), part);
            for z in [0.965, 1.095] {
                one.add(make::rod(at(z, 0.0), at(z, 0.024), 0.004, 8), part);
            }
        }
    }
    // It goes with the last hinge and does not turn.
    let pin = Vec3::new(from, out * thick / 2.0, 0.0);
    let back = |a: f64| -a * out * away;
    let straight = Way::Turn { pin, axis: mat::Z, from: back(closed), to: back(open) };
    b.hang(one, vec![Step::new(0, fold(n)), Step::new(0, straight)])
}

/// One wide leaf that turns about a line a little inside the opening.
pub(super) fn pivot(b: &mut Body, f: &Fill) -> Res<()> {
    let clear = door_frame(b, f, None);
    let thick = 0.05f64.min(f.t * 0.6);
    let play = 0.005f64.min(clear.width() * 0.01);
    let leaf = Pane { x: (clear.x.0 + play, clear.x.1 - play), z: (0.008, clear.z.1 - 0.004) };
    if leaf.width() < 0.02 || leaf.height() < 0.05 {
        return Ok(());
    }
    let y = (-thick / 2.0, thick / 2.0);
    let mut one = Body::default();
    let parts = boards(&mut one, "leaf", DOOR_LEAF);
    // Level boards with a shadow between them.
    let n = (leaf.height() / 0.3).round().clamp(1.0, 40.0);
    let each = leaf.height() / n;
    let groove = 0.004f64.min(each * 0.1);
    one.add(leaf.grown(-0.004f64.min(leaf.width() * 0.05)).block((y.0 + thick * 0.15, y.1 - thick * 0.15)), parts.level);
    for i in 0..n as usize {
        let z = leaf.z.0 + each * i as f64;
        one.add(Pane { z: (z, z + each - groove), ..leaf }.block(y), parts.level);
    }
    let (hinge, away) = if f.hinge_end { (leaf.x.1, -1.0) } else { (leaf.x.0, 1.0) };
    if leaf.height() > 1.2 && leaf.width() > 0.4 {
        let part = one.part(Part::new("handle", HANDLE));
        let x = if f.hinge_end { leaf.x.0 } else { leaf.x.1 } - away * 0.09;
        let (low, high) = (0.55, (leaf.height() - 0.4).min(1.75));
        for (y, s) in [(y.0, -1.0), (y.1, 1.0)] {
            let at = |z: f64, d: f64| Vec3::new(x, y + s * d, z);
            one.add(make::rod(at(low, 0.045), at(high, 0.045), 0.013, 16), part);
            for z in [low + 0.12, high - 0.12] {
                one.add(make::rod(at(z, 0.0), at(z, 0.045), 0.008, 10), part);
            }
        }
    }
    let set = (leaf.width() * 0.15).max(inset(thick, play)).min(leaf.width() * 0.5);
    let pin = Vec3::new(hinge + away * set, 0.0, 0.0);
    b.hang(one, vec![turn(0, pin, FRAC_PI_2 * f.out() * away)])
}

/// Slats that run in guides and wind up in a box over the opening.
pub(super) fn roller(b: &mut Body, f: &Fill) -> Res<()> {
    let out = f.out();
    let half = f.t / 2.0;
    let parts = boards(b, "frame", DOOR_FRAME);
    let j = 0.03f64.min(f.w * 0.05).min(f.h * 0.05);
    frame(b, Pane { x: (0.0, f.w), z: (0.0, f.h) }, Widths::door(j), (-half - 0.001, half + 0.001), parts);
    let thick = 0.014;
    let y = half + 0.02;
    let depth = |a: f64, c: f64| ((out * a).min(out * c), (out * a).max(out * c));
    let rail = b.part(Part::new("track", TRACK));
    let radius = 0.11;
    let foot = f.h + 0.05;
    for x in [(-0.07, -0.008), (f.w + 0.008, f.w + 0.07)] {
        // A channel: its back, and a lip before and behind the slats.
        let side = if x.0 < 0.0 { (x.0, x.0 + 0.02) } else { (x.1 - 0.02, x.1) };
        b.add(Pane { x: side, z: (0.0, foot) }.block(depth(half, y + thick + 0.012)), rail);
        b.add(Pane { x, z: (0.0, foot) }.block(depth(half, half + 0.006)), rail);
        b.add(Pane { x, z: (0.0, foot) }.block(depth(y + thick + 0.006, y + thick + 0.012)), rail);
    }
    // The box: a front, a top, a bottom with a slot, and two ends.
    let (wide, deep, high) = ((-0.09, f.w + 0.09), half + 2.0 * radius + 0.06, foot + 2.0 * radius + 0.05);
    let sheet = b.part(Part::new("frame", GARAGE_LEAF));
    b.add(Pane { x: wide, z: (foot, high) }.block(depth(deep - 0.006, deep)), sheet);
    b.add(Pane { x: wide, z: (high - 0.006, high) }.block(depth(half, deep - 0.006)), sheet);
    b.add(Pane { x: wide, z: (foot, foot + 0.006) }.block(depth(y + thick + 0.012, deep - 0.006)), sheet);
    for x in [(wide.0, wide.0 + 0.006), (wide.1 - 0.006, wide.1)] {
        b.add(Pane { x, z: (foot + 0.006, high - 0.006) }.block(depth(half, deep - 0.006)), sheet);
    }
    let n = f.count();
    let each = (foot + 0.02) / f64::from(n);
    let way = Track { y: out * y, out, top: foot + radius + 0.02, radius, coil: true, low: 0.0, high: 0.0, lift: (f.h - 0.06).max(0.0) };
    for i in 0..n {
        let way = Track { low: each * f64::from(i), high: each * f64::from(i + 1), ..way };
        let z = (way.low + 0.003, way.high);
        let mut one = Body::default();
        let part = one.part(Part::new("leaf", GARAGE_LEAF));
        let x = (-0.045, f.w + 0.045);
        // A slat bulges a little to the outside.
        let (a, c, m) = (out * y, out * (y + thick), z.0.midpoint(z.1));
        let ring = |x: f64| {
            [(c, z.0), (c, z.1), (a + out * thick * 0.5, z.1), (a, m + each * 0.2), (a, m - each * 0.2), (a + out * thick * 0.5, z.0)]
                .map(|(y, z)| Vec3::new(x, y, z))
        };
        one.add(prism(&ring(x.0), &ring(x.1)), part);
        if i == 0 && f.w > 0.6 {
            let handle = one.part(Part::new("handle", HANDLE));
            let x = f.w / 2.0;
            one.add(Pane { x: (x - 0.09, x + 0.09), z: (0.02, 0.045) }.block(depth(y + thick, y + thick + 0.004)), handle);
        }
        b.hang(one, vec![Step::new(0, Way::Track(way))])?;
    }
    Ok(())
}

/// The solid between two outlines with the same number of points.
fn prism(a: &[Vec3], b: &[Vec3]) -> bidcad_mesh::TriMesh {
    let n = a.len().min(b.len()) as u32;
    let mut m = bidcad_mesh::TriMesh { points: a.iter().chain(b).copied().collect(), ..Default::default() };
    for i in 0..n {
        let j = (i + 1) % n;
        m.tris.extend([[i, j, n + j], [i, n + j, n + i]]);
    }
    for i in 1..n.saturating_sub(1) {
        m.tris.extend([[0, i + 1, i], [n, n + i, n + i + 1]]);
    }
    m.part = vec![0; m.tris.len()];
    if m.volume() < 0.0 {
        m.flip();
    }
    m
}

/// Upright bars in a frame, between posts that are the ends of the wall.
pub(super) fn gate(b: &mut Body, f: &Fill) -> Res<()> {
    let out = f.out();
    let hole = Pane { x: (0.0, f.w), z: (0.0, f.h) };
    let tube = 0.04f64.min(f.w * 0.05).min(f.h * 0.05).min(f.t * 0.8);
    let y = (-tube / 2.0, tube / 2.0);
    let play = 0.012f64.min(f.w * 0.02);
    for (i, (p, end)) in halves(hole, f.count() == 2, f.hinge_end).into_iter().enumerate() {
        let leaf = Pane { x: (p.x.0 + play, p.x.1 - play), z: (0.05f64.min(f.h * 0.05), f.h - 0.01f64.min(f.h * 0.01)) };
        if leaf.width() < 4.0 * tube {
            continue;
        }
        let mut one = Body::default();
        let iron = Finish::Named("metal.black");
        let parts = boards(&mut one, "leaf", iron);
        frame(&mut one, leaf, Widths::all(tube), y, parts);
        let i_ = leaf.inside(Widths::all(tube));
        let rail = (i_.z.0 + i_.height() * 0.5, i_.z.0 + i_.height() * 0.5 + tube * 0.7);
        one.add(Pane { x: i_.x, z: rail }.block((y.0 * 0.7, y.1 * 0.7)), parts.level);
        let n = (i_.width() / 0.11).round().clamp(1.0, 120.0) as usize;
        let part = one.part(Part::new("leaf", iron));
        for k in 1..n {
            let x = i_.x.0 + i_.width() * k as f64 / n as f64;
            for z in [(i_.z.0 - 0.001, rail.0 + 0.001), (rail.1 - 0.001, i_.z.1 + 0.001)] {
                one.add(make::rod(Vec3::new(x, 0.0, z.0), Vec3::new(x, 0.0, z.1), tube * 0.2, 8), part);
            }
        }
        let (hinge, edge, towards) = if end { (p.x.1, leaf.x.0, 1.0) } else { (p.x.0, leaf.x.1, -1.0) };
        let handle = one.part(Part::new("handle", HANDLE));
        if f.h > 0.7 {
            let x = edge + towards * tube / 2.0;
            for s in [-1.0, 1.0] {
                let at = |x: f64, d: f64| Vec3::new(x, s * (tube / 2.0 + d), (f.h * 0.55).min(1.0));
                one.add(make::rod(at(x, 0.0), at(x, 0.05), 0.008, 10), handle);
                one.add(make::rod(at(x - towards * 0.009, 0.045), at(x + towards * 0.11, 0.045), 0.009, 10), handle);
            }
        }
        let pin = Vec3::new(hinge, out * tube / 2.0, 0.0);
        for z in [f.h * 0.18, f.h * 0.82] {
            let at = |z: f64| Vec3::new(hinge + if end { -play / 2.0 } else { play / 2.0 }, pin.y, z);
            one.add(make::rod(at(z - 0.04), at(z + 0.04), (play * 0.5).max(PLAY), 10), handle);
        }
        b.hang(one, vec![turn(i, pin, FRAC_PI_2 * out * if end { -1.0 } else { 1.0 })])?;
    }
    Ok(())
}
