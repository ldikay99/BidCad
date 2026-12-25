//! Marks of things that are no part of the drawing: the ways of cameras, their bodies and names.
//! The same ones show over the plan and over the 3D view, and never in anything that is plotted,
//! exported or rendered.

use bidcad_engine::geom::Vec3;

use crate::mesh::MeshData;
use crate::theme::{Rgba, Theme};

/// Most lines, dots and names drawn.
pub const MAX_LINES: usize = 40_000;
pub const MAX_DOTS: usize = 8_000;
pub const MAX_NAMES: usize = 400;

/// What a mark says by its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// The way of the camera, its keys and bodies.
    #[default]
    Way,
    /// A camera that is not the one in use.
    Quiet,
    /// Under the pointer.
    Hover,
    /// Chosen, or where the camera is now.
    Hot,
    /// It goes through something.
    Warning,
}

impl Tone {
    pub fn color(self, t: &Theme) -> Rgba {
        match self {
            Tone::Way => t.grip,
            Tone::Quiet => t.crosshair.alpha(0.55),
            Tone::Hover => t.hover,
            Tone::Hot => Rgba::rgb(0xff, 0xc4, 0x3d),
            Tone::Warning => t.grip_hot,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    pub a: Vec3,
    pub b: Vec3,
    pub tone: Tone,
    /// CSS pixels.
    pub width: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dot {
    pub at: Vec3,
    pub tone: Tone,
    /// Half its side, CSS pixels.
    pub half: f32,
    /// A square is a handle; the round ones only show something.
    pub handle: bool,
}

/// Metres in the 3D view, drawing units in the plan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub lines: Vec<Line>,
    pub dots: Vec<Dot>,
    /// Beside a point.
    pub names: Vec<(Vec3, String, Tone)>,
}

impl Marks {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.dots.is_empty() && self.names.is_empty()
    }

    /// Everything `k` times as large.
    pub fn scaled(&self, k: f64) -> Marks {
        Marks {
            lines: self.lines.iter().map(|l| Line { a: l.a * k, b: l.b * k, ..*l }).collect(),
            dots: self.dots.iter().map(|d| Dot { at: d.at * k, ..*d }).collect(),
            names: self.names.iter().map(|(p, n, t)| (*p * k, n.clone(), *t)).collect(),
        }
    }

    /// The names that show, where, and their strokes: none over another, and each once in one place. Those
    /// in hand come first and always show.
    fn legible(&self, ppp: f32, point: impl Fn(Vec3) -> Option<[f32; 2]>) -> Vec<Shown> {
        let mut out = Vec::new();
        // Where they begin, and their boxes: left, top, right, bottom.
        let mut taken: Vec<(&str, [f32; 2], [f32; 4])> = Vec::new();
        let (first, then): (Vec<_>, Vec<_>) = self.names.iter().take(MAX_NAMES).partition(|n| in_hand(n.2));
        for (at, name, tone) in first.into_iter().chain(then) {
            let Some(p) = point(*at) else { continue };
            let from = [p[0] / ppp + NAME_AT[0], p[1] / ppp - NAME_AT[1]];
            let again = |q: &(&str, [f32; 2], [f32; 4])| q.0 == name && (q.1[0] - from[0]).hypot(q.1[1] - from[1]) < NAME_AGAIN;
            if !in_hand(*tone) && taken.iter().any(again) {
                continue;
            }
            let strokes = letters(name);
            let mut b = [from[0], from[1], from[0], from[1]];
            for q in strokes.iter().flatten() {
                let (x, y) = (from[0] + q[0], from[1] - q[1]);
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
            let over = |q: &(&str, [f32; 2], [f32; 4])| {
                let o = q.2;
                b[0] < o[2] + NAME_FREE && o[0] < b[2] + NAME_FREE && b[1] < o[3] + NAME_FREE && o[1] < b[3] + NAME_FREE
            };
            if !in_hand(*tone) && taken.iter().any(over) {
                continue;
            }
            taken.push((name, from, b));
            out.push((p, *tone, strokes));
        }
        out
    }

    /// Draw them. `segment` and `point` say where things are on screen, device pixels; `None` where
    /// they do not show. `ppp`: device pixels per CSS pixel.
    pub fn draw(
        &self,
        m: &mut MeshData,
        theme: &Theme,
        ppp: f32,
        segment: impl Fn(Vec3, Vec3) -> Option<[[f32; 2]; 2]>,
        point: impl Fn(Vec3) -> Option<[f32; 2]>,
    ) {
        let halo = theme.background.premul();
        let lines: Vec<([[f32; 2]; 2], &Line)> = self.lines.iter().take(MAX_LINES).filter_map(|l| Some((segment(l.a, l.b)?, l))).collect();
        // A band of the background under them keeps them legible over any material.
        for (s, l) in &lines {
            m.wide(s[0], s[1], halo, l.width + 2.0, 0.0);
        }
        for (s, l) in &lines {
            m.wide(s[0], s[1], l.tone.color(theme).premul(), l.width, 0.0);
        }
        for d in self.dots.iter().take(MAX_DOTS) {
            let Some(p) = point(d.at) else { continue };
            let color = d.tone.color(theme);
            let half = |r: f32| ([p[0] - r * ppp, p[1] - r * ppp], [p[0] + r * ppp, p[1] + r * ppp]);
            if d.handle {
                let ((a, b), (c, e)) = (half(d.half + 1.0), half(d.half));
                m.rect_fill(a, b, halo);
                m.rect_fill(c, e, color.premul());
            } else {
                disc(m, p, (d.half + 1.0) * ppp, halo);
                disc(m, p, d.half * ppp, color.premul());
            }
        }
        for (p, tone, strokes) in self.legible(ppp, point) {
            let place = |q: &[f32; 2]| [p[0] + (q[0] + NAME_AT[0]) * ppp, p[1] - (q[1] + NAME_AT[1]) * ppp];
            // Names help and are not the subject: only the one in hand has the colour of its camera.
            let (color, width, around) = if in_hand(tone) { (tone.color(theme), 1.3, 4.0) } else { (theme.crosshair.alpha(0.85), 1.0, 3.0) };
            for (color, width) in [(halo, around), (color.premul(), width)] {
                for [a, b] in &strokes {
                    m.wide(place(a), place(b), color, width, 0.0);
                }
            }
        }
    }
}

/// Chosen or under the pointer.
fn in_hand(tone: Tone) -> bool {
    matches!(tone, Tone::Hot | Tone::Hover)
}

/// Where a name begins beside its point, CSS pixels, y up.
const NAME_AT: [f32; 2] = [10.0, 6.0];
/// Free space around a name, and how near the same name is not said again, CSS pixels.
const NAME_FREE: f32 = 3.0;
const NAME_AGAIN: f32 = 160.0;

/// A name on screen: its point, device pixels, its tone and its strokes, CSS pixels.
type Shown = ([f32; 2], Tone, Vec<[[f32; 2]; 2]>);

fn disc(m: &mut MeshData, at: [f32; 2], r: f32, color: [u8; 4]) {
    const N: usize = 10;
    let on = |i: usize| {
        let (s, c) = (i as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
        [at[0] + c * r, at[1] + s * r]
    };
    for i in 0..N {
        m.tri(at, on(i), on(i + 1), color);
    }
}

/// A name in the stroke font, CSS pixels, y up.
pub(crate) fn letters(name: &str) -> Vec<[[f32; 2]; 2]> {
    let short: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    // What stands between two % signs would be a code.
    let run = bidcad_engine::fonts::layout_line(&short.replace("%%", "%"), 9.0, 1.0, 0.0);
    let points = |s: &Vec<bidcad_engine::geom::Vec2>| s.iter().map(|p| [p.x as f32, p.y as f32]).collect::<Vec<_>>();
    run.strokes.iter().map(points).flat_map(|s| s.windows(2).filter_map(|w| Some([*w.first()?, *w.last()?])).collect::<Vec<_>>()).take(2000).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_drawn_where_they_are_and_nowhere_else() {
        let p = Vec3::new(1.0, 2.0, 0.0);
        let marks = Marks {
            lines: vec![Line { a: p, b: p * 2.0, tone: Tone::Warning, width: 2.0 }],
            dots: vec![Dot { at: p, tone: Tone::Way, half: 4.0, handle: true }, Dot { at: p, tone: Tone::Hot, half: 2.0, handle: false }],
            names: vec![(p, "Kitchen %%c".into(), Tone::Quiet)],
        };
        let screen = |v: Vec3| Some([v.x as f32 * 100.0, v.y as f32 * 100.0]);
        let mut m = MeshData::default();
        marks.draw(&mut m, &Theme::dark(), 1.0, |a, b| Some([screen(a)?, screen(b)?]), screen);
        assert!(m.quad_instances() > 10, "the line and the letters");
        assert!(m.tri_vertices() >= 60);
        let mut none = MeshData::default();
        marks.draw(&mut none, &Theme::dark(), 1.0, |_, _| None, |_| None);
        assert!(none.is_empty());
        assert_eq!(marks.scaled(2.0).dots[0].at, p * 2.0);
        assert!(Marks::default().is_empty() && !marks.is_empty());
        assert!(letters(&"x".repeat(1000)).len() <= 2000 && letters("").is_empty());
    }

    #[test]
    fn names_are_said_once_in_a_place_and_never_over_another() {
        let screen = |v: Vec3| Some([v.x as f32 * 2.0, v.y as f32 * 2.0]);
        let shown = |names: &[(f64, f64, &str, Tone)]| {
            let names = names.iter().map(|(x, y, n, t)| (Vec3::new(*x, *y, 0.0), (*n).to_string(), *t)).collect();
            let list = Marks { names, ..Marks::default() }.legible(2.0, screen);
            list.iter().map(|q| (f64::from(q.0[0]) / 2.0, f64::from(q.0[1]) / 2.0)).collect::<Vec<_>>()
        };
        // The same room four times, another name on it, and one with room of its own.
        let living = "LIVING, DINING AND KITCHEN";
        let four = [(0.0, 0.0, living, Tone::Way), (5.0, 3.0, living, Tone::Way), (0.0, 60.0, living, Tone::Way), (90.0, 4.0, "BATH", Tone::Way)];
        assert_eq!(shown(&four), [(0.0, 0.0)]);
        assert_eq!(shown(&[four[0], (0.0, 40.0, "BATH", Tone::Way), (900.0, 0.0, living, Tone::Way)]), [(0.0, 0.0), (0.0, 40.0), (900.0, 0.0)]);
        // The one under the pointer and the chosen ones show whatever is there, and the others make room.
        let mut hand = four;
        (hand[1].3, hand[3].3) = (Tone::Hover, Tone::Hot);
        assert_eq!(shown(&hand), [(5.0, 3.0), (90.0, 4.0)]);
    }
}
