//! Doors and windows in the plan. The start of the opening is at the origin, in the middle of
//! the wall, which runs along +X.

use std::f64::consts::{FRAC_PI_2, PI};

use bidcad_doc::OpeningKind;
use bidcad_geom::Vec2;

use super::draw::arc;
use super::{PlanPen, PlanSymbol};
use crate::build::opening::Fill;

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
                // Drawn open at a right angle, whatever the door does in the model.
                let (x, into) = if end { (b, -1.0) } else { (a, 1.0) };
                let pin = v(x, out * half);
                s.rect(PlanPen::Main, pin, pin + v(into * thick, out * long));
                let closed = if end { PI } else { 0.0 };
                let open = out * FRAC_PI_2;
                let open = if end && out < 0.0 { 1.5 * PI } else { open };
                s.line(PlanPen::Fine, arc(pin, long, open, closed));
            }
        }
        OpeningKind::SlidingDoor => {
            let j = jambs(&mut s, f);
            let (a, b, thick) = (j, f.w - j, 0.02f64.min(f.t * 0.2));
            let away = if f.hinge_end { 1.0 } else { -1.0 };
            let long = b - a;
            let shift = away * long / 2.0;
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
            let each = (f.w + lap * f64::from(n - 1)) / f64::from(n);
            for i in 0..n {
                let x = (each - lap) * f64::from(i);
                let y = depth * 0.24 * if i % 2 == 0 { -1.0 } else { 1.0 } * out;
                let thick = depth * 0.2;
                s.rect(PlanPen::Main, v(x, y - thick), v(x + each, y + thick));
                s.line(PlanPen::Fine, [v(x, y), v(x + each, y)]);
            }
        }
        OpeningKind::Window | OpeningKind::AwningWindow | OpeningKind::FixedWindow => {
            faces(&mut s, PlanPen::Fine);
            let n = f.count();
            let depth = 0.07f64.min(f.t * 0.8) / 2.0;
            s.rect(PlanPen::Main, v(0.0, -depth), v(f.w, depth));
            s.line(PlanPen::Fine, [v(0.0, 0.0), v(f.w, 0.0)]);
            for i in 1..n {
                let x = f.w * f64::from(i) / f64::from(n);
                s.line(PlanPen::Fine, [v(x, -depth), v(x, depth)]);
            }
        }
    }
    s
}

/// The frame of a door in section. Returns its width.
fn jambs(s: &mut PlanSymbol, f: &Fill) -> f64 {
    let j = 0.032f64.min(f.w * 0.1);
    let half = f.t / 2.0;
    s.rect(PlanPen::Fine, Vec2::new(0.0, -half), Vec2::new(j, half));
    s.rect(PlanPen::Fine, Vec2::new(f.w - j, -half), Vec2::new(f.w, half));
    j
}
