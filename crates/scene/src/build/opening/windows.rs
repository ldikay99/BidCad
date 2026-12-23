//! Windows that slide up and down, and windows of blades.

use bidcad_geom::Vec3;

use super::{Fill, GLASS, HANDLE, Pane, WINDOW_FRAME, Widths, boards, frame, sash, sill};
use crate::build::body::{Body, Finish, Part, make};
use crate::build::{Res, mat};
use crate::moving::{Step, Way};

/// Two sashes, one over the other, each in its own track.
pub(super) fn hung(b: &mut Body, f: &Fill) -> Res<()> {
    let low = sill(b, f);
    let out = f.out();
    let depth = 0.1f64.min(f.t * 0.95);
    let parts = boards(b, "frame", WINDOW_FRAME);
    let hole = Pane { x: (0.0, f.w), z: (low, f.h) };
    let j = 0.04f64.min(f.w * 0.08).min(f.h * 0.08);
    frame(b, hole, Widths::all(j), (-depth / 2.0, depth / 2.0), parts);
    let clear = hole.inside(Widths::all(j));
    if clear.width() < 0.02 || clear.height() < 0.04 {
        return Ok(());
    }
    let stile = 0.045f64.min(clear.width() * 0.15).min(clear.height() * 0.1);
    let mid = clear.z.0.midpoint(clear.z.1);
    let gap = 0.002f64.min(clear.width() * 0.01);
    let x = (clear.x.0 + gap, clear.x.1 - gap);
    let thick = depth * 0.42;
    let lower = Pane { x, z: (clear.z.0 + gap, mid + stile / 2.0) };
    let upper = Pane { x, z: (mid - stile / 2.0, clear.z.1 - gap) };
    // The lower one is on the side of the room.
    for (i, (p, side, way)) in [(lower, out, 1.0), (upper, -out, -1.0)].into_iter().enumerate() {
        let y = side * depth * 0.235;
        let mut one = Body::default();
        sash(&mut one, p, stile, (y - thick / 2.0, y + thick / 2.0), WINDOW_FRAME);
        if i == 0 && p.height() > 0.25 {
            let part = one.part(Part::new("handle", HANDLE));
            let face = y + out * thick / 2.0;
            for x in [p.x.0 + p.width() * 0.25, p.x.0 + p.width() * 0.75] {
                let at = |d: f64| face + out * d;
                let block = Pane { x: (x - 0.03, x + 0.03), z: (p.z.0 + stile * 0.35, p.z.0 + stile * 0.6) };
                one.add(block.block((at(0.0).min(at(0.018)), at(0.0).max(at(0.018)))), part);
            }
        }
        if i == 1 && f.panels == 1 {
            b.append(one)?;
            continue;
        }
        let by = Vec3::new(0.0, 0.0, way * (p.height() - stile));
        b.hang(one, vec![Step::new(i as u32, Way::Slide { by })])?;
    }
    Ok(())
}

/// Blades of glass that turn together.
pub(super) fn louvre(b: &mut Body, f: &Fill) -> Res<()> {
    let low = sill(b, f);
    let out = f.out();
    let depth = 0.08f64.min(f.t * 0.95);
    let parts = boards(b, "frame", WINDOW_FRAME);
    let hole = Pane { x: (0.0, f.w), z: (low, f.h) };
    let j = 0.04f64.min(f.w * 0.1).min(f.h * 0.1);
    frame(b, hole, Widths::all(j), (-depth / 2.0, depth / 2.0), parts);
    let clear = hole.inside(Widths::all(j));
    let n = f.count();
    let thick = 0.006f64.min(clear.height() / f64::from(n) * 0.1);
    if clear.width() < 0.02 || clear.height() < 0.04 {
        return Ok(());
    }
    let pitch = clear.height() / f64::from(n);
    // They lap over each other, so when closed they lean by more than the thickness of their clips.
    let (long, shut) = (pitch * 1.12, (thick * 1.8 / pitch).min(1.0).asin());
    // The lowest and the highest one stay clear of the frame.
    let half = long / 2.0;
    let clip = 0.012f64.min(clear.width() * 0.05);
    for i in 0..n {
        let z = clear.z.0 + pitch * (f64::from(i) + 0.5);
        let end = |edge: bool| if edge { (pitch / 2.0 - thick).max(thick) } else { half };
        let p = Pane { x: (clear.x.0 + 0.002, clear.x.1 - 0.002), z: (z - end(i == 0), z + end(i + 1 == n)) };
        let mut one = Body::default();
        let glass = one.part(Part::new("glass", GLASS));
        one.add(Pane { x: (p.x.0 + clip, p.x.1 - clip), ..p }.block((-thick / 2.0, thick / 2.0)), glass);
        let clips = one.part(Part::new("frame", Finish::Named("aluminium")));
        for x in [(p.x.0, p.x.0 + clip), (p.x.1 - clip, p.x.1)] {
            one.add(Pane { x, ..p }.block((-thick * 0.8, thick * 0.8)), clips);
        }
        let turn = Way::Turn { pin: Vec3::new(0.0, 0.0, z), axis: mat::X, from: out * shut, to: out * 1.35 };
        b.hang(one, vec![Step::new(0, turn)])?;
    }
    // The lever that turns them.
    if clear.height() > 0.3 {
        let part = b.part(Part::new("handle", HANDLE));
        let x = clear.x.0 - j / 2.0;
        let at = |z: f64, d: f64| Vec3::new(x, out * (depth / 2.0 + d), clear.z.0 + clear.height() * 0.4 + z);
        b.add(make::rod(at(0.0, 0.0), at(0.0, 0.02), 0.006, 10), part);
        b.add(make::rod(at(-0.01, 0.02), at(0.09, 0.02), 0.006, 10), part);
    }
    Ok(())
}
