//! How the handle looks: thin, in the colours of its axes, with a band of the background around it.

use bidcad_engine::geom::Vec3;

use super::{Axis, END, Eye, Handle, MIDDLE, Part, Px, RING, Shape, add, away, sub};
use crate::marks::letters;
use crate::mesh::MeshData;
use crate::theme::Rgba;

const X: Rgba = Rgba::rgb(0xf0, 0x52, 0x4f);
const Y: Rgba = Rgba::rgb(0x3f, 0xb9, 0x50);
const Z: Rgba = Rgba::rgb(0x4c, 0x8d, 0xff);
const MID: Rgba = Rgba::rgb(0xf2, 0xf4, 0xf8);
/// Under the pointer, and in the hand.
const LIT: Rgba = Rgba::rgb(0xff, 0xc4, 0x3d);
/// Around everything: it is seen on white walls and on dark ground.
const DARK: Rgba = Rgba::rgb(0x12, 0x16, 0x1d);
/// Length and half the width of an arrow's head.
const HEAD: (f64, f64) = (15.0, 5.5);

/// Lines, faces and letters on screen, CSS pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figure {
    lines: Vec<(Px, Px, Rgba, f32)>,
    faces: Vec<([Px; 3], Rgba)>,
    letters: Vec<(Px, &'static str, Rgba)>,
}

fn color(part: Part) -> Rgba {
    match part {
        Part::Free => MID,
        Part::Move(a) | Part::Plane(a) | Part::Turn(a) | Part::Size(a, _) => a.of(&[X, Y, Z]),
    }
}

impl Figure {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.faces.is_empty()
    }

    /// The handle as it is seen from here; `lit`: the part under the pointer.
    pub fn of(h: &Handle, eye: &impl Eye, lit: Option<Part>) -> Figure {
        let mut f = Figure::default();
        for (part, shape) in h.shapes(eye) {
            f.shape(part, &shape, lit == Some(part));
        }
        f
    }

    /// The part in the hand alone, with what it moves along or how far it turned (`from`, `by`:
    /// radians on its ring).
    pub fn held(h: &Handle, eye: &impl Eye, part: Part, turned: Option<(f64, f64)>) -> Figure {
        let mut f = Figure::default();
        let Some(seat) = h.seat(eye) else { return f };
        let unit = eye.pixel(seat) * h.scale;
        let long = |a: Axis, f: &mut Figure| {
            let v = a.of(&h.axes) * (unit * 4000.0);
            // From the seat outwards, as far as it is in front of the eye.
            for v in [v, -v] {
                let far = [1.0, 0.5, 0.2, 0.05, 0.02].iter().find_map(|k| eye.show(seat + v * *k));
                if let (Some(a0), Some(b)) = (eye.show(seat), far) {
                    f.lines.push((a0, b, color(Part::Move(a)).alpha(0.75), 1.2));
                }
            }
        };
        match part {
            Part::Move(a) => long(a, &mut f),
            Part::Plane(a) => a.others().into_iter().for_each(|a| long(a, &mut f)),
            Part::Size(a, far) => {
                // From one side to the other, as that is what changes.
                if let Some(e) = &h.ends
                    && let (Some(p), Some(q)) = (eye.show(e.side(a, far).0), eye.show(e.side(a, !far).0))
                {
                    f.lines.push((p, q, color(part), 1.6));
                }
            }
            Part::Free | Part::Turn(_) => {}
        }
        if let (Part::Turn(a), Some((from, by))) = (part, turned) {
            let ([u, v], n) = (a.others().map(|a| a.of(&h.about)), ((by.abs() / 0.08).ceil() as usize).clamp(1, 160));
            let on = |t: f64| eye.show(seat + (u * t.cos() + v * t.sin()) * (RING * unit));
            let c = color(part);
            if let Some(o) = eye.show(seat) {
                for i in 0..n {
                    let t = |i: usize| from + by * i as f64 / n as f64;
                    if let (Some(a), Some(b)) = (on(t(i)), on(t(i + 1))) {
                        f.faces.push(([o, a, b], c.alpha(0.3)));
                    }
                }
                f.lines.extend([from, from + by].into_iter().filter_map(|t| on(t).map(|q| (o, q, c, 1.6))));
            }
        }
        let whole = Handle { parts: super::Parts { whole_rings: matches!(part, Part::Turn(_)), ..h.parts }, ..*h };
        if let Some((_, shape)) = whole.shapes(eye).into_iter().find(|s| s.0 == part) {
            f.shape(part, &shape, true);
        }
        f
    }

    /// Another one beside it.
    pub fn join(&mut self, o: Figure) {
        self.lines.extend(o.lines);
        self.faces.extend(o.faces);
        self.letters.extend(o.letters);
    }

    /// An edge of what is in the hand, as it is not drawn otherwise.
    pub fn frame(&mut self, a: Px, b: Px) {
        self.lines.push((a, b, MID, 1.6));
    }

    /// The edge of something the things came to.
    pub fn catch(&mut self, a: Px, b: Px) {
        self.lines.push((a, b, LIT, 2.0));
    }

    fn shape(&mut self, part: Part, shape: &Shape, lit: bool) {
        let c = if lit { LIT } else { color(part) };
        match shape {
            Shape::Arrow(a, b) => {
                let (d, long) = (sub(*b, *a), away(*a, *b).max(1e-6));
                let (u, head) = ([d[0] / long, d[1] / long], HEAD.0.min(long * 0.6));
                let side = [-u[1], u[0]];
                let neck = add(*b, u, -head);
                self.lines.push((*a, neck, c, if lit { 4.0 } else { 2.8 }));
                let half = HEAD.1 + if lit { 1.0 } else { 0.0 };
                self.faces.push(([add(*b, u, 2.0), add(add(neck, u, -1.6), side, half + 2.0), add(add(neck, u, -1.6), side, -half - 2.0)], DARK));
                self.faces.push(([*b, add(neck, side, half), add(neck, side, -half)], c));
                if let Part::Move(axis) = part {
                    self.letters.push((add(*b, u, 11.0), axis.letter(), c));
                }
            }
            Shape::Patch([a, b, k, d]) => {
                let fill = c.alpha(if lit { 0.75 } else { 0.45 });
                self.faces.extend([([*a, *b, *k], fill), ([*a, *k, *d], fill)]);
                self.lines.extend([(*a, *b), (*b, *k), (*k, *d), (*d, *a)].map(|(p, q)| (p, q, c, 1.4)));
            }
            Shape::Ring(r) => {
                let main = part == Part::Turn(Axis::Z);
                let wide = if main { 3.4 } else { 2.4 } + if lit { 1.2 } else { 0.0 };
                self.lines.extend(r.iter().zip(r.iter().skip(1)).map(|(a, b)| (*a, *b, c, wide)));
            }
            Shape::End(o) => {
                for (r, c) in [(END + 1.8, DARK), (END + if lit { 1.2 } else { 0.0 }, c)] {
                    let [a, b, k, d] = [[-r, -r], [r, -r], [r, r], [-r, r]].map(|v| add(*o, v, 1.0));
                    self.faces.extend([([a, b, k], c), ([a, k, d], c)]);
                }
            }
            Shape::Middle(o) => {
                for (r, c) in [(MIDDLE + 1.6, DARK), (MIDDLE, c)] {
                    let on = |i: usize| {
                        let (s, k) = (i as f64 / 16.0 * std::f64::consts::TAU).sin_cos();
                        [o[0] + k * r, o[1] + s * r]
                    };
                    self.faces.extend((0..16).map(|i| ([*o, on(i), on(i + 1)], c)));
                }
            }
        }
    }

    /// Put it into a mesh, device pixels.
    pub(crate) fn draw(&self, m: &mut MeshData, ppp: f32) {
        let px = |p: Px| p.map(|c| (c as f32 * ppp).clamp(-1e6, 1e6));
        for ([a, b, c], color) in &self.faces {
            m.tri(px(*a), px(*b), px(*c), color.premul());
        }
        let dark = DARK.alpha(0.7).premul();
        for (a, b, _, wide) in &self.lines {
            m.wide(px(*a), px(*b), dark, wide + 2.0, 0.0);
        }
        for (a, b, color, wide) in &self.lines {
            m.wide(px(*a), px(*b), color.premul(), *wide, 0.0);
        }
        for (at, text, color) in &self.letters {
            let strokes = letters(text);
            for (color, wide) in [(DARK.premul(), 4.2), (color.premul(), 1.8)] {
                for [a, b] in &strokes {
                    // The middle of the letter is at its place.
                    let on = |q: &[f32; 2]| px([at[0] + f64::from(q[0]) - 3.4, at[1] - f64::from(q[1]) + 4.5]);
                    m.wide(on(a), on(b), color, wide, 0.0);
                }
            }
        }
    }
}

/// The angle of a direction on the ring of an axis.
pub(super) fn angle_on(h: &Handle, a: Axis, v: Vec3) -> f64 {
    let [u, w] = a.others().map(|a| a.of(&h.about));
    v.dot(w).atan2(v.dot(u))
}
