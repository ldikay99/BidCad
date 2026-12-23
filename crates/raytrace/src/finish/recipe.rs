//! A grade as numbers for the pixels: the same for the processor and the card.
//!
//! In the order the light goes through them: balance of colour and exposure (a matrix); bright and
//! dark parts, by the light *around* a pixel, so that a view out of a window comes back with its
//! detail; clearer edges, glow and corners; and a cube of colours with everything that depends on
//! a colour alone: the brightest tones, the curve of the film, contrast, curves, strength of
//! colour and the colours of dark and bright parts.

use bidcad_doc::Grade3d;
use bidcad_scene::pattern::det;
use bidcad_scene::picture_looks::{Whole, whole};

use super::fast::{decode, encode, exp2, log2, pow, smooth};
use crate::math::{V3, v3};
use crate::tonemap;

/// Rows of numbers before the cube.
pub const HEAD: usize = 6;
/// Colours along a side of the cube.
pub const SIDE: usize = 33;
/// Where the cube puts a light: at `log2(1 + LIFT * x) / STOPS`, so that its colours lie closest
/// where the eye tells most apart. (Up to 64 times white.)
pub const LIFT: f32 = 64.0;
pub const STOPS: f32 = 12.0;

/// What a part of the work needs besides the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    /// The light around every pixel.
    pub around: bool,
    /// The small picture that glow and softness are made from.
    pub small: bool,
    pub glow: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub head: [[f32; 4]; HEAD],
    /// Colours for a screen, 0 to 1; red runs first.
    pub cube: Vec<[f32; 3]>,
}

impl Recipe {
    /// `None` when the grade changes nothing. `seed`: another one gives another grain.
    pub fn new(g: &Grade3d, seed: u32) -> Option<Recipe> {
        let w = whole(g);
        (!w.is_plain()).then(|| Recipe::of(&w, seed))
    }

    /// The same, for one that changes nothing too: then it is the film alone.
    pub fn always(g: &Grade3d, seed: u32) -> Recipe {
        Recipe::of(&whole(g), seed)
    }

    fn of(w: &Whole, seed: u32) -> Recipe {
        let g = &w.sum;
        let part = |v: f64| (v / 100.0) as f32;
        let m = balance(part(g.temperature), part(g.tint));
        let (stops, k) = (g.exposure as f32, det::exp(g.exposure as f32 * std::f32::consts::LN_2));
        let head = [
            [m[0][0] * k, m[0][1] * k, m[0][2] * k, stops],
            [m[1][0] * k, m[1][1] * k, m[1][2] * k, part(g.highlights)],
            [m[2][0] * k, m[2][1] * k, m[2][2] * k, part(g.shadows)],
            [part(g.sharpness), part(g.softness), part(g.glow), part(g.vignette)],
            [part(g.grain), f32::from((seed % 4096) as u16), 0.0, 0.0],
            [SIDE as f32, LIFT, STOPS, 0.0],
        ];
        let tone = Tone::new(w);
        let at: Vec<f32> = (0..SIDE).map(|i| (exp2(STOPS * i as f32 / (SIDE - 1) as f32) - 1.0) / LIFT).collect();
        let mut cube = Vec::with_capacity(SIDE * SIDE * SIDE);
        for b in &at {
            for g in &at {
                cube.extend(at.iter().map(|r| <[f32; 3]>::from(tone.of(v3(*r, *g, *b)))));
            }
        }
        Recipe { head, cube }
    }

    pub fn needs(&self) -> Needs {
        let [_, h, s, [sharp, soft, glow, _], ..] = self.head;
        Needs { around: h[3] != 0.0 || s[3] != 0.0 || sharp > 0.0, small: soft > 0.0 || glow > 0.0, glow: glow > 0.0 }
    }

    /// As the card reads it: pairs of words, first the rows, then the cube in steps of 1/65535.
    pub fn words(&self) -> Vec<u32> {
        let to = |x: f32| (x.clamp(0.0, 1.0) * 65535.0 + 0.5) as u32;
        let mut out: Vec<u32> = self.head.iter().flatten().map(|x| x.to_bits()).collect();
        out.extend(self.cube.iter().flat_map(|[r, g, b]| [to(*r) | (to(*g) << 16), to(*b)]));
        out
    }
}

type M3 = [[f32; 3]; 3];

fn mul(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
fn apply(a: &M3, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (0..3).map(|k| a[i][k] * v[k]).sum())
}

#[rustfmt::skip]
const TO_XYZ: M3 = [[0.412_456_4, 0.357_576_1, 0.180_437_5], [0.212_672_9, 0.715_152_2, 0.072_175], [0.019_333_9, 0.119_192, 0.950_304_1]];
#[rustfmt::skip]
const FROM_XYZ: M3 = [[3.240_454_2, -1.537_138_5, -0.498_531_4], [-0.969_266, 1.876_010_8, 0.041_556], [0.055_643_4, -0.204_025_9, 1.057_225_2]];
/// Sharpened answers of the eye's three receptors, and back.
#[rustfmt::skip]
const EYE: M3 = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];
#[rustfmt::skip]
const FROM_EYE: M3 = [[0.986_993, -0.147_054, 0.159_963], [0.432_305, 0.518_36, 0.049_291], [-0.008_529, 0.040_043, 0.968_487]];
/// How far the temperature goes, in millionths of an inverse kelvin: to warm, to cool.
const MIREDS: (f32, f32) = (110.0, 92.0);
/// How far the tint goes, in the even colour plane (u, v).
const TINT: f32 = 0.018;

/// The colour (x, y) of daylight and lamps by one million over their temperature.
fn white(mired: f32) -> (f32, f32) {
    let t = mired.clamp(42.0, 500.0) * 1e-3;
    // Cubics through the light of a glowing body (in thousands of kelvin, turned over).
    let x = if t >= 0.25 {
        -0.266_123_9 * t * t * t - 0.234_358 * t * t + 0.877_695_6 * t + 0.179_91
    } else {
        -3.025_847 * t * t * t + 2.107_037_9 * t * t + 0.222_634_7 * t + 0.240_39
    };
    let y = if t >= 0.25 {
        -0.954_947_6 * x * x * x - 1.374_185_9 * x * x + 2.091_37 * x - 0.167_488_7
    } else {
        3.081_758 * x * x * x - 5.873_387 * x * x + 3.751_13 * x - 0.370_014_83
    };
    (x, y)
}

/// What another white does to colours, both numbers -1 to 1. A white stays as bright as it was.
fn balance(temperature: f32, tint: f32) -> M3 {
    let mut m = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if temperature == 0.0 && tint == 0.0 {
        return m;
    }
    const DAY: f32 = 153.8;
    let uv = |(x, y): (f32, f32)| {
        let d = -2.0 * x + 12.0 * y + 3.0;
        (4.0 * x / d, 6.0 * y / d)
    };
    let from = uv(white(DAY));
    let mired = DAY + temperature * if temperature > 0.0 { MIREDS.0 } else { MIREDS.1 };
    let mut to = uv(white(mired));
    // Across the line of temperatures: that way is green, the other magenta.
    let (a, b) = (uv(white(mired - 5.0)), uv(white(mired + 5.0)));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    to = (to.0 + dy / l * tint * TINT, to.1 - dx / l * tint * TINT);
    let eye = |(u, v): (f32, f32)| {
        let d = (2.0 * u - 8.0 * v + 4.0).max(1e-3);
        let (x, y) = (3.0 * u / d, (2.0 * v / d).max(1e-3));
        apply(&EYE, [x / y, 1.0, (1.0 - x - y) / y])
    };
    let (f, t) = (eye(from), eye(to));
    let mut k = [[0.0; 3]; 3];
    for i in 0..3 {
        k[i][i] = (t[i] / f[i]).clamp(0.2, 5.0);
    }
    m = mul(&FROM_XYZ, &mul(&FROM_EYE, &mul(&k, &mul(&EYE, &TO_XYZ))));
    let bright = V3::from(apply(&m, [1.0; 3])).lum().max(0.1);
    m.map(|r| r.map(|x| x / bright))
}

/// Everything that depends on the colour alone.
struct Tone {
    /// Stops at the bright end, darkest tones, bend of the contrast.
    whites: f32,
    blacks: f32,
    contrast: f32,
    /// The curves, one after the other, in even steps.
    curve: Option<Vec<f32>>,
    saturation: f32,
    vibrance: f32,
    /// Direction and strength of the colours of dark and bright parts.
    dark: (f32, f32),
    light: (f32, f32),
}

impl Tone {
    fn new(w: &Whole) -> Tone {
        let g = &w.sum;
        let part = |v: f64| (v / 100.0) as f32;
        let sum = |colors: &[([f32; 3], f32)]| {
            colors.iter().fold((0.0, 0.0), |s, (c, k)| {
                let [_, a, b] = even(V3::from(c.map(decode)));
                (s.0 + a * k, s.1 + b * k)
            })
        };
        let curve = (!w.curves.is_empty()).then(|| {
            let mut all: Vec<f32> = (0..=256).map(|i| i as f32 / 256.0).collect();
            for points in &w.curves {
                let c = Curve::new(points);
                all.iter_mut().for_each(|v| *v = c.at(*v));
            }
            all
        });
        let c = part(g.contrast);
        Tone {
            whites: part(g.whites),
            blacks: part(g.blacks),
            contrast: if c >= 0.0 { 1.0 + 0.9 * c } else { 1.0 + 0.4 * c },
            curve,
            saturation: 1.0 + part(g.saturation) * if g.saturation > 0.0 { 0.7 } else { 1.0 },
            vibrance: part(g.vibrance),
            dark: sum(&w.shadows),
            light: sum(&w.lights),
        }
    }

    fn of(&self, c: V3) -> V3 {
        // The brightest tones, before the film loses them.
        let c = if self.whites == 0.0 { c } else { c * exp2(self.whites * smooth(-1.6, 1.4, log2(c.max_part().max(1e-9)))) };
        let mut c = tonemap::film(c, 1.0);
        // Dark tones and contrast, on the strongest channel: colours keep their hue, and nothing
        // that was below white gets there.
        let top = c.max_part();
        if top > 0.0 && (self.blacks != 0.0 || self.contrast != 1.0) {
            let mut v = encode(top);
            if self.blacks > 0.0 {
                let k = (1.0 - v) * (1.0 - v);
                v += 0.16 * self.blacks * k * k * k;
            } else if self.blacks < 0.0 {
                let e = -0.14 * self.blacks;
                v = v * v * (1.0 + e) / (v + e);
            }
            if self.contrast != 1.0 {
                let (a, b) = (pow(v, self.contrast), pow(1.0 - v, self.contrast));
                v = a / (a + b);
            }
            let to = decode(v);
            // (Lifted blacks are grey: there is no colour in them to make stronger.)
            let k = (to / top).min(6.0);
            c = c * k + V3::splat((to - top * k).max(0.0));
        } else if self.blacks > 0.0 {
            c = V3::splat(decode(0.16 * self.blacks));
        }
        if let Some(curve) = &self.curve {
            c = c.map(|x| {
                let t = encode(x) * 256.0;
                let i = (t as usize).min(255);
                let (a, b) = (curve.get(i).copied().unwrap_or(0.0), curve.get(i + 1).copied().unwrap_or(1.0));
                decode(a + (b - a) * (t - i as f32))
            });
        }
        let colored = self.saturation != 1.0 || self.vibrance != 0.0 || self.dark != (0.0, 0.0) || self.light != (0.0, 0.0);
        if colored {
            let [l, mut a, mut b] = even(c);
            let much = (a * a + b * b).sqrt();
            let mut k = self.saturation;
            if self.vibrance != 0.0 && much > 1e-6 {
                // Pale colours most; skin, wood and brick (orange) half as much.
                let pale = 1.0 - (much / 0.26).min(1.0);
                let skin = smooth(0.75, 0.97, (a * 0.64 + b * 0.77) / much);
                let v = self.vibrance * pale * if self.vibrance > 0.0 { 1.1 * (1.0 - 0.5 * skin) } else { 0.9 };
                k *= 1.0 + v;
            }
            (a, b) = (a * k, b * k);
            // Neither pure black nor pure white takes a colour.
            let dark = (1.0 - smooth(0.12, 0.62, l)) * smooth(0.0, 0.16, l);
            let light = smooth(0.45, 0.85, l) * (1.0 - 0.75 * smooth(0.9, 1.0, l)) * smooth(0.0, 0.03, 1.0 - l);
            a += self.dark.0 * dark + self.light.0 * light;
            b += self.dark.1 * dark + self.light.1 * light;
            // (No colour takes a channel to the end: skin and white walls keep their tones there.)
            c = within(from_even([l, a, b]), c.max_part().clamp(NEAR_WHITE, 1.0));
        }
        c.map(encode)
    }
}

/// Lightness and two colour axes in which equal steps look equal (OkLab), of a linear colour.
fn even(c: V3) -> [f32; 3] {
    let root = |x: f32| pow(x, 1.0 / 3.0);
    let l = root(0.412_221_46 * c.x + 0.536_332_55 * c.y + 0.051_445_995 * c.z);
    let m = root(0.211_903_5 * c.x + 0.680_699_5 * c.y + 0.107_396_96 * c.z);
    let s = root(0.088_302_46 * c.x + 0.281_718_85 * c.y + 0.629_978_7 * c.z);
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_even([l, a, b]: [f32; 3]) -> V3 {
    let cube = |x: f32| x * x * x;
    let (x, y, z) =
        (cube(l + 0.396_337_78 * a + 0.215_803_76 * b), cube(l - 0.105_561_346 * a - 0.063_854_17 * b), cube(l - 0.089_484_18 * a - 1.291_485_5 * b));
    v3(
        4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
        -1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z,
        -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z,
    )
}

/// How far a colour that is made stronger may take its strongest channel, linear.
const NEAR_WHITE: f32 = 0.96;

/// A colour with a channel over `top`, as strong as it can be: closer to the grey as bright as it.
fn within(c: V3, top: f32) -> V3 {
    let grey = c.lum().max(0.0).min(top);
    let room = |x: f32| {
        if x > top {
            (top - grey) / (x - grey)
        } else if x < 0.0 {
            grey / (grey - x)
        } else {
            1.0
        }
    };
    let k = room(c.x).min(room(c.y)).min(room(c.z)).clamp(0.0, 1.0);
    V3::splat(grey).lerp(c, k).map(|x| x.clamp(0.0, 1.0))
}

/// A smooth curve through points that never turns back between them.
struct Curve {
    at: Vec<[f32; 3]>,
}

impl Curve {
    fn new(points: &[[f64; 2]]) -> Curve {
        let mut p: Vec<[f32; 2]> = points.iter().map(|p| p.map(|v| v as f32)).filter(|p| p.iter().all(|v| v.is_finite())).collect();
        if p.first().is_none_or(|p| p[0] > 1e-3) {
            p.insert(0, [0.0, 0.0]);
        }
        if p.last().is_none_or(|p| p[0] < 1.0 - 1e-3) {
            p.push([1.0, 1.0]);
        }
        let step: Vec<f32> = p.windows(2).map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]).max(1e-4)).collect();
        let slope = |i: usize| match (i.checked_sub(1).and_then(|i| step.get(i)), step.get(i)) {
            (Some(a), Some(b)) if a * b > 0.0 => 2.0 * a * b / (a + b),
            (Some(_), Some(_)) | (None, None) => 0.0,
            (Some(a), None) | (None, Some(a)) => *a,
        };
        Curve { at: p.iter().enumerate().map(|(i, p)| [p[0], p[1], slope(i)]).collect() }
    }

    fn at(&self, x: f32) -> f32 {
        let i = self.at.partition_point(|p| p[0] <= x);
        let (Some(a), b) = (i.checked_sub(1).and_then(|i| self.at.get(i)), self.at.get(i)) else { return self.at.first().map_or(x, |p| p[1]) };
        let Some(b) = b else { return a[1] };
        let h = (b[0] - a[0]).max(1e-4);
        let t = (x - a[0]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * a[1] + (t3 - 2.0 * t2 + t) * h * a[2] + (3.0 * t2 - 2.0 * t3) * b[1] + (t3 - t2) * h * b[2];
        y.clamp(0.0, 1.0)
    }
}
