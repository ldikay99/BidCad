//! Doors and windows in the plan. The start of the opening is at the origin, in the middle of
//! the wall, which runs along +X.

use std::f64::consts::{FRAC_PI_2, PI};

use bidcad_doc::OpeningKind;
use bidcad_geom::Vec2;

use super::draw::arc;
use super::{PlanPen, PlanSymbol};
use crate::build::opening::{Above, Fill, from_above};
use crate::moving::SAME;

/// The share to draw for a leaf. Plans show closed doors a usual share open, so that one sees how
/// they go; what is open in the model is as open in the plan.
fn shown(share: f64, usual: f64) -> f64 {
    if share.abs() > SAME { share } else { usual }
}

/// A leaf seen from above that turns from the direction `into` (1 or -1 along the wall) to `out`:
/// it stands at the pin, `long` and `thick`.
fn leaf(s: &mut PlanSymbol, pin: Vec2, (into, out): (f64, f64), (long, thick): (f64, f64), share: f64) {
    let (sin, cos) = if share >= 1.0 { (1.0, 0.0) } else { (share * FRAC_PI_2).sin_cos() };
    let (along, across) = (Vec2::new(into * cos, out * sin), Vec2::new(into * sin, -out * cos));
    s.ring(PlanPen::Main, &[pin, pin + across * thick, pin + across * thick + along * long, pin + along * long]);
}

/// The way of the end of a leaf, from closed to a right angle.
fn swing(s: &mut PlanSymbol, pin: Vec2, (into, out): (f64, f64), long: f64) {
    let closed = if into < 0.0 { PI } else { 0.0 };
    let open = if into < 0.0 && out < 0.0 { 1.5 * PI } else { out * FRAC_PI_2 };
    s.line(PlanPen::Fine, arc(pin, long, open, closed));
}

/// `sill` and `wall`: height of the lower edge of the opening and of the wall, metres.
pub(super) fn symbol(f: &Fill, sill: f64, wall: f64) -> PlanSymbol {
    let mut s = PlanSymbol::default();
    let half = f.t / 2.0;
    let v = Vec2::new;
    let faces = |s: &mut PlanSymbol, pen: PlanPen| {
        for y in [-half, half] {
            s.line(pen, [v(0.0, y), v(f.w, y)]);
        }
    };
    let out = f.out();
    let shares: Vec<f64> = f.movers().iter().map(|m| m.share).collect();
    let share = |i: usize| shares.get(i).copied().unwrap_or(0.0);
    match f.kind {
        // A passage: the wall goes on above it. A gap as high as the wall has nothing above.
        OpeningKind::Hole if sill > 0.0 => faces(&mut s, PlanPen::Fine),
        OpeningKind::Hole if f.h < wall - 0.001 => faces(&mut s, PlanPen::Dashed),
        OpeningKind::Hole => {}
        OpeningKind::Door | OpeningKind::DoubleDoor => {
            let j = jambs(&mut s, f);
            let (a, b) = (j, f.w - j);
            let double = f.kind == OpeningKind::DoubleDoor;
            let long = if double { (b - a) / 2.0 } else { b - a };
            let thick = 0.04f64.min(long * 0.2);
            for end in [false, true] {
                if !double && end != f.hinge_end {
                    continue;
                }
                let (x, into) = if end { (b, -1.0) } else { (a, 1.0) };
                let pin = v(x, out * half);
                leaf(&mut s, pin, (into, out), (long, thick), shown(share(usize::from(double && end)), 1.0));
                swing(&mut s, pin, (into, out), long);
            }
        }
        OpeningKind::SlidingDoor => {
            let j = jambs(&mut s, f);
            let (a, b, thick) = (j, f.w - j, 0.02f64.min(f.t * 0.2));
            let away = if f.hinge_end { 1.0 } else { -1.0 };
            let long = b - a;
            let shift = away * long * shown(share(0), 0.5);
            s.rect(PlanPen::Main, v(a + shift, -thick), v(b + shift, thick));
            let pocket = if f.hinge_end { (b, b + long) } else { (a - long, a) };
            let wide = thick * 2.0;
            for y in [-wide, wide] {
                s.line(PlanPen::Dashed, [v(pocket.0, y), v(pocket.1, y)]);
            }
        }
        OpeningKind::GarageDoor => {
            faces(&mut s, PlanPen::Fine);
            let y = out * (half + 0.004);
            s.rect(PlanPen::Main, v(-0.02, y), v(f.w + 0.02, y + out * 0.042));
            // Where the door is when it is open.
            let far = y + out * (0.3 + f.h);
            s.line(PlanPen::Dashed, [v(0.0, y + out * 0.042), v(0.0, far), v(f.w, far), v(f.w, y + out * 0.042)]);
        }
        OpeningKind::GlassSlider | OpeningKind::SlidingWindow => {
            faces(&mut s, PlanPen::Fine);
            let n = f.count();
            let depth = if f.kind == OpeningKind::GlassSlider { 0.13f64 } else { 0.09 }.min(f.t * 0.95);
            let lap = 0.06f64.min(f.w / f64::from(n) * 0.2);
            let mut mover = 0;
            for i in 0..n {
                let (mut x, each) = f.pane(i, f.w, lap);
                let (to, moves) = f.slides(i);
                if moves {
                    x += to * share(mover) * (each - lap);
                    mover += 1;
                }
                let y = depth * 0.24 * if moves { 1.0 } else { -1.0 } * out;
                let thick = depth * 0.2;
                s.rect(PlanPen::Main, v(x, y - thick), v(x + each, y + thick));
                s.line(PlanPen::Fine, [v(x, y), v(x + each, y)]);
            }
        }
        OpeningKind::Window | OpeningKind::AwningWindow | OpeningKind::FixedWindow | OpeningKind::TiltTurnWindow | OpeningKind::HopperWindow => {
            faces(&mut s, PlanPen::Fine);
            let n = f.count();
            let depth = 0.07f64.min(f.t * 0.8) / 2.0;
            s.rect(PlanPen::Main, v(0.0, -depth), v(f.w, depth));
            s.line(PlanPen::Fine, [v(0.0, 0.0), v(f.w, 0.0)]);
            for i in 1..n {
                let x = f.w * f64::from(i) / f64::from(n);
                s.line(PlanPen::Fine, [v(x, -depth), v(x, depth)]);
            }
            // Sashes that stand open.
            let each = f.w / f64::from(n);
            let turns = matches!(f.kind, OpeningKind::Window | OpeningKind::TiltTurnWindow);
            for (mover, i) in (0..n).filter(|i| !f.fixed(*i)).enumerate() {
                let (open, x) = (share(mover), each * f64::from(i));
                if open.abs() <= SAME {
                } else if turns && open > 0.0 {
                    let end = f.hinge_at_end(i);
                    let (pin, dir) = (v(if end { x + each } else { x }, out * depth), (if end { -1.0 } else { 1.0 }, out));
                    leaf(&mut s, pin, dir, (each, 0.03f64.min(each * 0.2)), open);
                    swing(&mut s, pin, dir, each);
                } else {
                    // It leans: how far it reaches.
                    let far = out * (depth + (f.h * (open.abs() * f.lean()).sin()));
                    s.line(PlanPen::Dashed, [v(x, out * depth), v(x, far), v(x + each, far), v(x + each, out * depth)]);
                }
            }
        }
        OpeningKind::HungWindow => {
            faces(&mut s, PlanPen::Fine);
            let depth = 0.1f64.min(f.t * 0.95);
            // Both sashes are as wide as the window; at the cut one sees the lower one.
            s.rect(PlanPen::Main, v(0.0, -depth / 2.0), v(f.w, depth / 2.0));
            for y in [-depth * 0.235, depth * 0.235] {
                s.line(PlanPen::Fine, [v(0.0, y), v(f.w, y)]);
            }
        }
        OpeningKind::LouvreWindow => {
            faces(&mut s, PlanPen::Fine);
            let depth = 0.08f64.min(f.t * 0.95) / 2.0;
            s.rect(PlanPen::Main, v(0.0, -depth), v(f.w, depth));
            // The blades from above: narrow when closed, broad when open.
            let wide = 0.004 + (f.h / f64::from(f.count()) * 0.5) * (share(0) * 1.35).sin();
            s.rect(PlanPen::Fine, v(0.0, -wide), v(f.w, wide));
        }
        OpeningKind::SwingDoor | OpeningKind::PivotDoor | OpeningKind::Gate => {
            if f.kind == OpeningKind::Gate {
                faces(&mut s, PlanPen::Dashed);
            } else {
                jambs(&mut s, f);
            }
            for l in leaves(&mut s, f, &shares, 1.0) {
                let Some(pin) = l.pin else { continue };
                // The ends of the closed leaf to both sides of its pin.
                for x in l.closed {
                    let (long, into) = ((x - pin.x).abs(), (x - pin.x).signum());
                    if long < 0.05 {
                        continue;
                    }
                    let far = if (l.closed[0] + l.closed[1]) / 2.0 > pin.x { 1.0 } else { -1.0 };
                    swing(&mut s, pin, (into, out * into * far), long);
                    if f.kind == OpeningKind::SwingDoor {
                        swing(&mut s, pin, (into, -out * into * far), long);
                    }
                }
            }
        }
        OpeningKind::WallSlidingDoor => {
            jambs(&mut s, f);
            let all = leaves(&mut s, f, &shares, 0.5);
            let half = f.w / f64::from(f.count().max(1));
            for l in &all {
                // The rail goes on as far as the leaf does.
                let end = if all.len() == 2 { l.mover == 1 } else { f.hinge_end };
                let (a, b) = (if end { f.w } else { 0.0 }, if end { f.w + half } else { -half });
                s.line(PlanPen::Dashed, [v(a, l.y), v(b, l.y)]);
            }
        }
        OpeningKind::BypassDoor => {
            jambs(&mut s, f);
            leaves(&mut s, f, &shares, 0.0);
        }
        OpeningKind::FoldingDoor | OpeningKind::AccordionDoor => {
            jambs(&mut s, f);
            leaves(&mut s, f, &shares, 0.6);
        }
        OpeningKind::RollerDoor => {
            faces(&mut s, PlanPen::Fine);
            let y = out * (half + 0.02);
            s.rect(PlanPen::Main, v(-0.045, y), v(f.w + 0.045, y + out * 0.014));
            // The box over it.
            let far = out * (half + 0.28);
            s.line(PlanPen::Dashed, [v(-0.09, out * half), v(-0.09, far), v(f.w + 0.09, far), v(f.w + 0.09, out * half)]);
        }
    }
    s
}

/// Draws the leaves as they are made.
fn leaves(s: &mut PlanSymbol, f: &Fill, shares: &[f64], usual: f64) -> Vec<Above> {
    let shares: Vec<f64> = shares.iter().map(|v| shown(*v, usual)).collect();
    let all = from_above(f, &shares);
    all.iter().for_each(|l| s.ring(PlanPen::Main, &l.corners));
    all
}

/// The frame of a door in section. Returns its width.
fn jambs(s: &mut PlanSymbol, f: &Fill) -> f64 {
    let j = 0.032f64.min(f.w * 0.1);
    let half = f.t / 2.0;
    s.rect(PlanPen::Fine, Vec2::new(0.0, -half), Vec2::new(j, half));
    s.rect(PlanPen::Fine, Vec2::new(f.w - j, -half), Vec2::new(f.w, half));
    j
}
