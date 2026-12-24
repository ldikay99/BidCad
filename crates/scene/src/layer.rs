//! The layers of a living material ([`bidcad_doc::Layer3d`]), evaluated at a point.
//!
//! One fixed evaluator reads a short list of numbers; nothing is built or compiled for a material.
//! It exists twice, line for line: here for the processor, and in [`WGSL`] for the path tracer of
//! the graphics card and the 3D view. A change to one is a change to the other;
//! `render-gpu`'s test `layers_agree` compares them at many points.
//!
//! Rules that keep pictures calm and equal everywhere:
//! * Everything hangs on the object or on the world, never on the camera.
//! * What is finer than [`Spot::size`] fades to its mean, which the same formula gives: far away a
//!   layer is an even tone, and bounced light uses that tone for almost nothing.
//! * Time enters as [`Spot::time`] only, so the same moment gives the same picture.
//! * Only arithmetic, square roots and [`det::sincos_turn`] are used: the same bits on every processor.

use std::sync::Arc;

use bidcad_doc::{Blend3d, Layer3d, LayerKind3d as Kind, LayerSpace3d, MAX_LAYERS, MaskBy3d, Material3d, Pixels3d};

use crate::pattern::{det, srgb_to_linear};

mod room;

/// The same evaluator for graphics cards. The host gives it
/// `fn layer_row(at: u32, row: u32) -> vec4<f32>`, with the rows of [`Layer::rows`] one layer after
/// the other from `at` on, `fn sincos_turn(x: f32) -> vec2<f32>`, and the picture of the material:
/// `fn layer_texel(image: u32, size: vec2<u32>, uv: vec2<f32>, level: f32) -> vec4<f32>`, light times
/// opacity and opacity at a place counted from its upper left corner, over and over. `image` is the third
/// number of the layer, for hosts that keep several in one place ([`Layer::image_at`]).
pub const WGSL: &str = concat!(include_str!("layer.wgsl"), include_str!("layer/room.wgsl"));

/// Rows of four numbers per layer.
pub const ROWS: usize = 5;
/// Steepest relief, metres per metre.
const STEEPEST: f32 = 2.0;
/// Of a layer that is not near an edge.
pub const NO_EDGE: f32 = 1e3;

/// A direction, place or colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct F3(f32, f32, f32);

const fn f3(x: f32, y: f32, z: f32) -> F3 {
    F3(x, y, z)
}

impl std::ops::Add for F3 {
    type Output = F3;
    #[inline]
    fn add(self, o: F3) -> F3 {
        F3(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
}
impl std::ops::AddAssign for F3 {
    #[inline]
    fn add_assign(&mut self, o: F3) {
        *self = *self + o;
    }
}
impl std::ops::Sub for F3 {
    type Output = F3;
    #[inline]
    fn sub(self, o: F3) -> F3 {
        F3(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
}
impl std::ops::Mul<f32> for F3 {
    type Output = F3;
    #[inline]
    fn mul(self, k: f32) -> F3 {
        F3(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl std::ops::Mul for F3 {
    type Output = F3;
    #[inline]
    fn mul(self, o: F3) -> F3 {
        F3(self.0 * o.0, self.1 * o.1, self.2 * o.2)
    }
}
impl From<[f32; 3]> for F3 {
    #[inline]
    fn from(a: [f32; 3]) -> F3 {
        F3(a[0], a[1], a[2])
    }
}
impl From<F3> for [f32; 3] {
    #[inline]
    fn from(a: F3) -> [f32; 3] {
        [a.0, a.1, a.2]
    }
}

impl F3 {
    #[inline]
    fn dot(self, o: F3) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    #[inline]
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    #[inline]
    fn mix(self, o: F3, t: f32) -> F3 {
        self + (o - self) * t
    }
}

/// A layer with everything worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub kind: Kind,
    pub blend: Blend3d,
    pub world: bool,
    pub by: MaskBy3d,
    pub amount: f32,
    pub scale: f32,
    pub seed: u32,
    /// Linear light.
    pub color: [f32; 3],
    /// 0: the colour of the material stays.
    pub tints: f32,
    /// Below zero: that of the material stays.
    pub roughness: f32,
    pub metallic: f32,
    pub height: f32,
    pub speed: f32,
    pub from: f32,
    pub to: f32,
    pub picture: Placed,
}

/// Where a picture lies on the surface, and its light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub(crate) at: [f32; 2],
    pub(crate) height: f32,
    /// Of a full turn.
    pub(crate) turn: f32,
    repeat: bool,
    /// It shines by itself: around it there is no light.
    pub(crate) own: bool,
    /// What brings [`light`] back to the light of the material.
    light: [f32; 3],
    texels: [u32; 2],
    /// Where a graphics card keeps it.
    image: u32,
}

fn finite(x: Option<f32>, or: f32) -> f32 {
    x.filter(|x| x.is_finite()).unwrap_or(or)
}

impl Layer {
    fn new(l: &Layer3d) -> Layer {
        let i = l.kind.info();
        let color = l.color.or(i.color);
        let (from, to) = l.mask.range();
        Layer {
            kind: l.kind,
            blend: l.blend.unwrap_or(i.blend),
            world: l.space.unwrap_or(i.space) == LayerSpace3d::World,
            by: l.mask.by,
            amount: finite(l.amount, i.amount).clamp(0.0, 1.0),
            scale: finite(l.scale, i.scale).clamp(1e-4, 1e4),
            seed: l.seed & 0xffff,
            color: color.unwrap_or([1.0; 3]).map(srgb_to_linear),
            tints: if color.is_some() { 1.0 } else { 0.0 },
            roughness: l.roughness.or(i.roughness).filter(|r| r.is_finite()).map_or(-1.0, |r| r.clamp(0.0, 1.0)),
            metallic: l.metallic.or(i.metallic).filter(|r| r.is_finite()).map_or(-1.0, |r| r.clamp(0.0, 1.0)),
            height: finite(l.height, i.height).clamp(-1.0, 1.0),
            speed: finite(l.speed, i.speed).clamp(-100.0, 100.0),
            from: finite(Some(from), 0.0).clamp(-1e6, 1e6),
            to: finite(Some(to), 0.0).clamp(-1e6, 1e6),
            picture: Placed::default(),
        }
    }

    /// A layer that shows a picture.
    fn showing(l: &Layer3d, p: &Pixels3d) -> Layer {
        let size = |v: f32, or: f32| if v.is_finite() { v.clamp(1e-3, 1e4) } else { or };
        let mut o = Layer::new(l);
        let texels = [p.width(), p.height()];
        let [w, h] = l.size.unwrap_or([o.scale, o.scale * texels[1] as f32 / texels[0] as f32]);
        o.scale = size(w, 1.0);
        (o.seed, o.height) = (0, 0.0);
        o.picture = Placed {
            at: l.at.unwrap_or_default().map(|v| finite(Some(v), 0.0).clamp(-1e5, 1e5)),
            height: size(h, 1.0),
            turn: finite(l.turn, 0.0).clamp(-1e4, 1e4) / 360.0,
            repeat: l.repeat,
            own: shines(l) > 0.0,
            light: lit(l, p).map(|v| 1.0 / v),
            texels,
            image: 0,
        };
        o
    }

    /// For the graphics card.
    pub fn rows(&self) -> [[f32; 4]; ROWS] {
        let what = self.kind as u32 | (self.blend as u32) << 5 | u32::from(self.world) << 7 | (self.by as u32) << 8;
        let p = &self.picture;
        let what = what | u32::from(p.repeat) << 11 | u32::from(p.own) << 12;
        let [r, g, b] = self.color;
        // A picture has no relief and always its own colours.
        let (tints, height, seed) = if self.kind == Kind::Picture {
            (p.turn, (p.texels[0] * 4096 + p.texels[1]) as f32, p.image)
        } else {
            (self.tints, self.height, self.seed)
        };
        [
            [self.amount, self.scale, seed as f32, what as f32],
            [r, g, b, tints],
            [self.roughness, self.metallic, height, self.speed],
            [self.from, self.to, p.at[0], p.at[1]],
            [p.height, p.light[0], p.light[1], p.light[2]],
        ]
    }

    /// The rows of a layer whose picture is kept at `at`, with this size.
    pub fn image_at(&self, at: u32, width: u32, height: u32) -> [[f32; 4]; ROWS] {
        Layer { picture: Placed { image: at, texels: [width, height], ..self.picture }, ..*self }.rows()
    }

    /// The picture changes from one moment to the next.
    pub fn moves(&self) -> bool {
        self.speed != 0.0 && self.amount > 0.0 && !self.kind.info().moves.is_empty()
    }
}

/// The layers of a material that do anything, from the bottom up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers(Vec<Layer>, Option<Arc<Pixels3d>>);

/// How strongly the picture of a layer shines by itself.
fn shines(l: &Layer3d) -> f32 {
    finite(l.glow, 0.0).clamp(0.0, 1e4)
}

/// The mean colour of a picture as this layer tints it, never quite black.
fn lit(l: &Layer3d, p: &Pixels3d) -> [f32; 3] {
    let tint = l.color.map_or([1.0; 3], |c| c.map(srgb_to_linear));
    std::array::from_fn(|k| (p.mean[k] * tint[k]).max(1e-3))
}

/// The light of a material, linear and with its strength, before [`Layers::pulse`] and
/// [`Surf::glow`]: with a picture it is that of the whole picture, so that what it lights gets its colour.
pub fn light(m: &Material3d) -> [f32; 3] {
    let k = finite(Some(m.emission_strength), 0.0).clamp(0.0, 1e6);
    let own = m.emission.map(|c| srgb_to_linear(c) * k);
    let Some((l, p)) = crate::picture::shown(m) else { return own };
    let (own, mean) = (if shines(l) > 0.0 { [shines(l); 3] } else { own }, lit(l, p));
    std::array::from_fn(|k| own[k] * mean[k])
}

/// Where the surface is looked at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spot {
    /// Metres, the same for every renderer: see [`world`].
    pub world: [f32; 3],
    /// Metres from the foot of the object, in its own directions.
    pub object: [f32; 3],
    /// Those directions in the world.
    pub axes: [[f32; 3]; 3],
    /// Shading normal in the world, to the outside.
    pub n: [f32; 3],
    /// Metres on the surface, and the unit directions in which they grow.
    pub uv: [f32; 2],
    pub tangents: [[f32; 3]; 2],
    /// How many metres of the surface one of `uv` is: 1 unless whoever made it had a reason ([`bidcad_doc::ROOM`]).
    pub grow: [f32; 2],
    /// The way one looks, a unit direction to the surface.
    pub eye: [f32; 3],
    /// Metres to the nearest outer edge, [`NO_EDGE`] when there is none.
    pub edge: f32,
    /// Metres above the ground.
    pub ground: f32,
    /// What the viewer cannot tell apart, metres. [`FAR`] gives the mean.
    pub size: f32,
    /// Seconds.
    pub time: f32,
}

/// [`Spot::size`] of what is only seen as a tone.
pub const FAR: f32 = 1e9;

/// The surface that the layers change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surf {
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub coat: f32,
    pub coat_roughness: f32,
    pub anisotropy: f32,
    /// Slope of the relief of the layers, in the world.
    pub tilt: [f32; 3],
    /// Slope of the coat, and how much it goes its own way instead of following what is under it.
    pub film_tilt: [f32; 3],
    pub film: f32,
    /// Share of glass that is covered.
    pub cover: f32,
    /// The emission of the material times this.
    pub glow: [f32; 3],
}

impl Surf {
    /// The surface of a material without its pattern.
    pub fn of(m: &Material3d) -> Surf {
        let unit = |x: f32, or: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { or };
        Surf {
            color: m.color.map(srgb_to_linear),
            roughness: unit(m.roughness, 0.6),
            metallic: unit(m.metallic, 0.0),
            coat: unit(m.clearcoat, 0.0),
            coat_roughness: unit(m.coat_roughness, bidcad_doc::COAT_ROUGHNESS),
            anisotropy: if m.anisotropy.is_finite() { m.anisotropy.clamp(-1.0, 1.0) } else { 0.0 },
            glow: [1.0; 3],
            ..Surf::default()
        }
    }
}

/// What to add to a place counted from `origin` (metres) for [`Spot::world`]. Far from zero the numbers
/// stay small enough to be exact; whoever draws the scene, they are the same.
pub fn world(scene: &crate::Scene, origin: [f64; 3]) -> [f32; 3] {
    const STEP: f64 = 4096.0;
    let [lo, hi] = scene.bounds.map_or([[0.0; 3]; 2], |b| [b.0, b.1].map(|p| [p.x, p.y, p.z]));
    std::array::from_fn(|k| {
        let x = origin[k] - ((lo[k] + hi[k]) * 0.5 / STEP).round() * STEP;
        if x.is_finite() { x as f32 } else { 0.0 }
    })
}

#[inline]
fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Its slope.
#[inline]
fn smooth_slope(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    6.0 * t * (1.0 - t) / (hi - lo)
}
#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    mixed((x as u32).wrapping_mul(ALONG[0]) ^ (y as u32).wrapping_mul(ALONG[1]) ^ (z as u32).wrapping_mul(ALONG[2]) ^ seed.wrapping_mul(ALONG[3]))
}
const ALONG: [u32; 4] = [0x9E37_79B1, 0x85EB_CA77, 0x27D4_EB2F, 0xC2B2_AE3D];
#[inline]
fn mixed(mut h: u32) -> u32 {
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}
/// The next number of a series, 0..1; `h` is left at it.
#[inline]
fn rnd(h: &mut u32) -> f32 {
    *h = (*h ^ (*h >> 13)).wrapping_mul(0x5BD1_E995);
    *h ^= *h >> 15;
    (*h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// 1 where `x` is less than `a`, 0 where it is more, with an edge `w` wide.
#[inline]
fn below(x: f32, a: f32, w: f32) -> f32 {
    ((a - x) / w + 0.5).clamp(0.0, 1.0)
}

/// How much of something that repeats `z` times within the footprint is still told apart.
#[inline]
fn seen(z: f32) -> f32 {
    1.0 - smooth(0.35, 0.9, z)
}

/// The twelve slopes the noise can have at a corner of its lattice (four of them twice), after a number for
/// its value. A table: which one it is cannot be foreseen, so branches would cost more than the noise.
#[rustfmt::skip]
const LEAN: [[f32; 4]; 16] = [
    [0.0, 1.0, 1.0, 0.0], [0.0, -1.0, 1.0, 0.0], [0.0, 1.0, -1.0, 0.0], [0.0, -1.0, -1.0, 0.0],
    [0.0, 1.0, 0.0, 1.0], [0.0, -1.0, 0.0, 1.0], [0.0, 1.0, 0.0, -1.0], [0.0, -1.0, 0.0, -1.0],
    [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, -1.0, 1.0], [0.0, 0.0, 1.0, -1.0], [0.0, 0.0, -1.0, -1.0],
    [0.0, 1.0, 1.0, 0.0], [0.0, 1.0, -1.0, 0.0], [0.0, -1.0, 1.0, 0.0], [0.0, -1.0, -1.0, 0.0],
];

/// Smooth noise around 0, and its slope: `[value, x, y, z]`.
#[inline]
fn noise(p: F3, seed: u32) -> [f32; 4] {
    let (ix, iy, iz) = (p.0.floor(), p.1.floor(), p.2.floor());
    let (x, y, z) = (p.0 - ix, p.1 - iy, p.2 - iz);
    let (i, j, k) = (ix as i32, iy as i32, iz as i32);
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let slope = |t: f32| 30.0 * t * t * (t * (t - 2.0) + 1.0);
    let (u, v, w) = (fade(x), fade(y), fade(z));
    // As `hash` of the eight corners, which share most of its work.
    let side = |i: i32, k: u32| {
        let h = (i as u32).wrapping_mul(k);
        [h, h.wrapping_add(k)]
    };
    let ([i0, i1], [j0, j1], [k0, k1], own) = (side(i, ALONG[0]), side(j, ALONG[1]), side(k, ALONG[2]), seed.wrapping_mul(ALONG[3]));
    let (x1, y1, z1) = (x - 1.0, y - 1.0, z - 1.0);
    let c = |h: u32, x: f32, y: f32, z: f32| {
        let [_, a, b, c] = LEAN[(mixed(h ^ own) & 15) as usize];
        [a * x + b * y + c * z, a, b, c]
    };
    let (n000, n100, n010, n110) = (c(i0 ^ j0 ^ k0, x, y, z), c(i1 ^ j0 ^ k0, x1, y, z), c(i0 ^ j1 ^ k0, x, y1, z), c(i1 ^ j1 ^ k0, x1, y1, z));
    let (n001, n101, n011, n111) = (c(i0 ^ j0 ^ k1, x, y, z1), c(i1 ^ j0 ^ k1, x1, y, z1), c(i0 ^ j1 ^ k1, x, y1, z1), c(i1 ^ j1 ^ k1, x1, y1, z1));
    let l = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
    let (x00, x10, x01, x11) = (l(n000, n100, u), l(n010, n110, u), l(n001, n101, u), l(n011, n111, u));
    let (y0, y1) = (l(x00, x10, v), l(x01, x11, v));
    let mut r = l(y0, y1, w);
    // The slope also comes from the blend moving from corner to corner.
    let across_x = mix(mix(n100[0] - n000[0], n110[0] - n010[0], v), mix(n101[0] - n001[0], n111[0] - n011[0], v), w);
    let across_y = mix(x10[0] - x00[0], x11[0] - x01[0], w);
    r[1] += across_x * slope(x);
    r[2] += across_y * slope(y);
    r[3] += (y1[0] - y0[0]) * slope(z);
    r
}

/// Noise of several sizes.
#[derive(Clone, Copy, Default)]
struct Fbm {
    v: f32,
    g: F3,
    /// The part without the largest size.
    fine: f32,
    /// How much of the largest size is still told apart.
    seen: f32,
}

/// `z`: footprint in the units of `p`.
#[inline]
fn fbm(p: F3, z: f32, octaves: u32, seed: u32) -> Fbm {
    let mut out = Fbm { seen: seen(z), ..Fbm::default() };
    let (mut amp, mut freq) = (1.0f32, 1.0f32);
    for i in 0..octaves {
        let w = seen(z * freq) * amp;
        if w <= 0.0 {
            break;
        }
        let shift = i as f32 * 17.31;
        let n = noise(p * freq + f3(shift, shift * 0.37, shift * 0.73), seed.wrapping_add(i));
        out.v += n[0] * w;
        out.g += f3(n[1], n[2], n[3]) * (w * freq);
        if i > 0 {
            out.fine += n[0] * w;
        }
        amp *= 0.5;
        freq *= 2.03;
    }
    out
}

/// What a sign or screen shows to the eye stays below this ([`Layers::eyed`]).
const MILD: f32 = 1.4;

/// Half the width over which [`fbm`] is spread out.
const REACH: f32 = 0.62;

/// [`Fbm::v`] as a number that takes every value from 0 to 1 about as often.
#[inline]
fn even(v: f32) -> f32 {
    smooth(-REACH, REACH, v)
}
#[inline]
fn even_slope(v: f32) -> f32 {
    smooth_slope(-REACH, REACH, v)
}

/// Patches that cover the share `a` of the surface, with an edge `w` soft: how much, and its slope
/// by `u`.
#[inline]
fn spread(u: f32, a: f32, w: f32) -> (f32, f32) {
    let lo = 1.0 - a * (1.0 + w);
    (smooth(lo, lo + w, u), smooth_slope(lo, lo + w, u))
}
/// Its mean.
#[inline]
fn spread_mean(a: f32, w: f32) -> f32 {
    let lo = 1.0 - a * (1.0 + w);
    // The part of the soft edge that lies within 0..1.
    let t = ((1.0 - lo) / w).clamp(0.0, 1.0);
    let edge = w * t * t * t * (1.0 - 0.5 * t);
    edge + (1.0 - lo - w).max(0.0) - (-lo).max(0.0) * 0.5
}

/// The two nearest of points strewn one to a cell.
struct Near {
    /// How much farther the second is than the first, and its slope.
    gap: f32,
    g: F3,
    /// A random number of the first.
    id: u32,
}

#[inline]
fn nearest(p: F3, seed: u32) -> Near {
    let q = p - f3(0.5, 0.5, 0.5);
    let (ix, iy, iz) = (q.0.floor(), q.1.floor(), q.2.floor());
    let (i, j, k) = (ix as i32, iy as i32, iz as i32);
    let far = f3(9.0, 9.0, 9.0);
    let (mut d1, mut d2, mut v1, mut v2, mut id) = (81.0f32, 81.0f32, far, far, 0);
    for c in 0..8i32 {
        let (a, b, e) = (c & 1, c >> 1 & 1, c >> 2);
        let h = hash(i.wrapping_add(a), j.wrapping_add(b), k.wrapping_add(e), seed);
        let mut r = h;
        let at = f3(ix + a as f32 + 0.2 + 0.6 * rnd(&mut r), iy + b as f32 + 0.2 + 0.6 * rnd(&mut r), iz + e as f32 + 0.2 + 0.6 * rnd(&mut r));
        let v = p - at;
        let d = v.dot(v);
        if d < d1 {
            (d2, v2) = (d1, v1);
            (d1, v1, id) = (d, v, h);
        } else if d < d2 {
            (d2, v2) = (d, v);
        }
    }
    let (l1, l2) = (d1.sqrt().max(1e-6), d2.sqrt().max(1e-6));
    Near { gap: l2 - l1, g: v2 * (1.0 / l2) - v1 * (1.0 / l1), id }
}

/// A picture at a place counted from its upper left corner, over and over; `px`: how many of its
/// texels are not told apart.
#[inline]
fn texel(p: &Pixels3d, u: f32, v: f32, px: f32) -> [f32; 4] {
    let (mut level, mut px) = (0, px);
    while px > std::f32::consts::SQRT_2 && level + 1 < p.levels.len() {
        px *= 0.5;
        level += 1;
    }
    let Some(l) = p.levels.get(level) else { return [0.0; 4] };
    let (w, h) = (l.width as f32, l.height as f32);
    let (x, y) = ((u - u.floor()) * w - 0.5, (v - v.floor()) * h - 0.5);
    let (ix, iy) = (x.floor(), y.floor());
    let at = |a: i32, b: i32| {
        let (i, j) = ((ix as i32 + a).rem_euclid(l.width as i32), (iy as i32 + b).rem_euclid(l.height as i32));
        let [r, g, b, a] = l.texels.get(j as usize * l.width as usize + i as usize).copied().unwrap_or_default();
        [crate::picture::linear(r), crate::picture::linear(g), crate::picture::linear(b), f32::from(a) / 255.0]
    };
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    std::array::from_fn(|k| mix(mix(a[k], b[k], x - ix), mix(c[k], d[k], x - ix), y - iy))
}

/// What a layer is at a point.
#[derive(Clone, Copy, Default)]
struct Shape {
    /// How much of it there is, 0..1.
    k: f32,
    /// Slope of its relief (0..1) per metre, in the directions of its space.
    g: F3,
    /// The same on the surface, along u and v.
    guv: [f32; 2],
    /// Lighter or darker than its colour.
    tone: f32,
}

impl Layers {
    /// Those that do something: a `glow` that does not pulse still says that it is a sign.
    pub fn new(m: &Material3d) -> Layers {
        // One picture for each material: the first that is there.
        let shown = crate::picture::shown(m);
        let one = |l: &Layer3d| match (l.kind, shown) {
            (Kind::Picture, Some((which, p))) => std::ptr::eq(which, l).then(|| Layer::showing(l, p)),
            (Kind::Picture, None) => None,
            _ => Some(Layer::new(l)),
        };
        let list = m.layers.iter().filter(|l| l.on).take(MAX_LAYERS).filter_map(one).filter(|l| l.amount > 0.0 || l.kind == Kind::Glow).collect();
        Layers(list, shown.map(|s| s.1.clone()))
    }

    /// The picture that one of the layers shows.
    pub fn picture(&self) -> Option<&Arc<Pixels3d>> {
        self.1.as_ref()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Layer> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// A layer lies along the outer edges.
    pub fn need_edges(&self) -> bool {
        self.0.iter().any(|l| l.kind == Kind::Wear || l.by == MaskBy3d::Edge)
    }

    /// The picture changes from one moment to the next.
    pub fn moving(&self) -> bool {
        self.0.iter().any(Layer::moves)
    }

    /// Its light goes up and down as a whole.
    pub fn pulses(&self) -> bool {
        self.0.iter().any(|l| l.kind == Kind::Glow && l.moves())
    }

    /// The light of the material is not the same all over.
    pub fn glows(&self) -> bool {
        self.0.iter().any(|l| matches!(l.kind, Kind::Glow | Kind::Screen | Kind::Room | Kind::Picture))
    }

    /// How much of the light of a sign or screen the eye takes in when it looks at it: a bright one
    /// would burn out to white, and it is its colour that is meant. What it lights gets all of it.
    #[inline]
    pub fn eyed(light: [f32; 3]) -> f32 {
        1.0 / (1.0 + light[0].max(light[1]).max(light[2]) * (1.0 / MILD))
    }

    /// Brightness and colour of the whole lamp at a moment; [`Surf::glow`] is around this.
    pub fn pulse(&self, time: f64) -> [f32; 3] {
        let mut out = [1.0f32; 3];
        for l in self.0.iter().filter(|l| l.kind == Kind::Glow) {
            // Whole pulses are left out while the numbers are still exact.
            let turns = if time.is_finite() { (time * f64::from(l.speed)).rem_euclid(1.0) as f32 } else { 0.0 };
            let dim = 1.0 - l.amount * (0.5 - 0.5 * det::sincos_turn(turns).1);
            for (o, c) in out.iter_mut().zip(l.color) {
                *o *= mix(1.0, c, l.tints) * dim;
            }
        }
        out
    }

    /// The surface with the layers on it.
    #[inline]
    pub fn dress(&self, mut b: Surf, s: &Spot) -> Surf {
        for l in &self.0 {
            l.lay(&mut b, s, self.1.as_deref());
        }
        let steep = F3::from(b.tilt).len();
        if steep > STEEPEST {
            b.tilt = (F3::from(b.tilt) * (STEEPEST / steep)).into();
        }
        b
    }
}

impl Layer {
    fn mask(&self, s: &Spot, at: F3, z: f32) -> f32 {
        let x = match self.by {
            MaskBy3d::None => return 1.0,
            MaskBy3d::Height => at.2,
            MaskBy3d::Slope => s.n[2],
            MaskBy3d::Edge => s.edge.max(0.0),
            MaskBy3d::Noise => even(noise(at * (0.6 / self.scale), self.seed.wrapping_add(77))[0] * 1.4 * seen(z * 0.6)),
            MaskBy3d::Ground => s.ground,
        };
        if self.from == self.to {
            return if x >= self.to { 1.0 } else { 0.0 };
        }
        if self.from < self.to { smooth(self.from, self.to, x) } else { 1.0 - smooth(self.to, self.from, x) }
    }

    fn lay(&self, b: &mut Surf, s: &Spot, picture: Option<&Pixels3d>) {
        let at = F3::from(if self.world { s.world } else { s.object });
        let inv = 1.0 / self.scale;
        // The footprint in features of the layer.
        let z = s.size * inv;
        let a = self.amount * self.mask(s, at, z);
        if a <= 0.0 {
            if self.picture.own {
                b.glow = [0.0; 3];
            }
            return;
        }
        let seed = self.seed.wrapping_mul(31).wrapping_add(self.kind as u32 * 1009);
        let t = self.speed * s.time;
        let p = at * inv;
        let up = s.n[2];
        let mut o = Shape::default();
        let height = self.height;
        let mut cover = 0.0;
        match self.kind {
            Kind::Noise => {
                let f = fbm(p - f3(t * inv, 0.0, 0.0), z, 4, seed);
                o.k = a * even(f.v);
                o.g = f.g * (a * even_slope(f.v) * inv);
            }
            Kind::Clouds => {
                let q = p - f3(t * inv, 0.0, 0.0);
                let w = seen(z);
                let q = if w > 0.0 {
                    let n = noise(q * 0.7, seed ^ 5);
                    q + f3(n[1], n[2], n[3]) * (0.1 * w)
                } else {
                    q
                };
                let f = fbm(q, z, 3, seed);
                o.k = a * even(f.v);
                o.g = f.g * (a * even_slope(f.v) * inv);
            }
            Kind::Cells => {
                let w = seen(z * 1.5);
                o.k = a * 0.24;
                if w > 0.0 {
                    let c = nearest(p, seed);
                    let mut h = c.id;
                    let joint = 1.0 - smooth(0.03, 0.16, c.gap);
                    o.k = a * mix(0.24, joint, w);
                    o.g = c.g * (a * w * smooth_slope(0.0, 0.35, c.gap) * inv);
                    let tone = 1.0 + a * w * 0.5 * (rnd(&mut h) - 0.5);
                    b.color = b.color.map(|c| c * tone);
                }
            }
            Kind::Scratches => self.scratches(&mut o, s, a, inv, seed),
            Kind::Fingerprints => self.fingerprints(&mut o, s, a, inv, seed),
            Kind::Dust => {
                let f = fbm(p, z, 3, seed);
                o.k = a * smooth(0.2, 0.95, up) * (0.5 + 0.5 * even(f.v));
                o.tone = f.fine * 0.3;
                cover = o.k * 0.8;
            }
            Kind::Wear => {
                // This also takes a distance that is no number for none.
                let edge = s.edge.max(0.0) * inv;
                if edge > 3.0 {
                    return;
                }
                let f = fbm(p * 0.35, z * 0.35, 4, seed);
                let d = edge / (0.15 + 0.85 * a) + f.v * 1.5;
                o.k = (1.0 - smooth(0.25, 1.0, d)) * smooth(0.0, 0.2, a);
                o.tone = f.fine * 0.6;
                o.g = f.g * (-smooth_slope(0.25, 1.0, d) * 0.5 * inv);
            }
            Kind::Stains => {
                let f = fbm(p, z, 4, seed);
                // What lies on top covers; what has soaked in fades out and left most at its rim.
                let soft = if self.blend == Blend3d::Mix { 0.3 } else { 0.6 };
                let (k, dk) = spread(even(f.v), a, soft);
                let (near, far) = if self.blend == Blend3d::Mix {
                    (k, spread_mean(a, soft))
                } else {
                    let rims = 0.15 * (2.67 * (1.0 - a)).min(1.0);
                    ((0.35 * k + 1.3 * k * (1.0 - k)) * (0.85 + f.fine), 0.3 * spread_mean(a, soft) + 0.57 * rims)
                };
                o.k = mix(far, near, f.seen).clamp(0.0, 1.0);
                o.g = f.g * (f.seen * dk * even_slope(f.v) * inv);
                o.tone = f.fine * 0.9;
                cover = o.k * 0.7;
            }
            Kind::RainStreaks => {
                let wall = 1.0 - smooth(0.25, 0.85, up.abs());
                if wall <= 0.0 {
                    return;
                }
                let long = f3(p.0, p.1, (p.2 + t * inv) * 0.05);
                let f = fbm(long, z, 3, seed);
                let u = even(f.v);
                // Runs begin and end.
                o.k = a * wall * mix(0.5, smooth(0.3, 0.95, u), f.seen);
                o.g = f3(f.g.0, f.g.1, f.g.2 * 0.05) * (a * wall * smooth_slope(0.3, 0.95, u) * even_slope(f.v) * inv);
                cover = o.k * 0.4;
            }
            Kind::Wet => {
                self.wet(b, s, p, z, a, seed, t);
                return;
            }
            Kind::Ripples => {
                let level = smooth(0.3, 0.8, up.abs());
                let w = seen(z * 0.5);
                if level * w <= 0.0 {
                    b.roughness = b.roughness.max(0.12 * a * level);
                    return;
                }
                let calm = noise(p * 0.4 + f3(0.0, 0.0, t * 0.1), seed);
                let g = waves(p, z, t, self.scale, seed);
                let k = a * level * self.height * inv * (1.0 + 1.2 * calm[0]);
                let g = [g[0] * k, g[1] * k];
                let tilt = if self.world { f3(g[0], g[1], 0.0) } else { F3::from(s.axes[0]) * g[0] + F3::from(s.axes[1]) * g[1] };
                b.tilt = (F3::from(b.tilt) + tilt).into();
                b.film_tilt = (F3::from(b.film_tilt) + tilt).into();
                // Waves too small to see make the reflection wider.
                b.roughness = b.roughness.max(0.12 * a * level * (1.0 - w));
                return;
            }
            Kind::Moss => {
                let f = fbm(p, z, 5, seed);
                let low = 1.0 - smooth(0.0, 1.5, s.ground);
                let grows = (a * (0.55 + 0.45 * smooth(-0.3, 0.8, up) + 0.3 * low)).min(1.0);
                let (k, dk) = spread(even(f.v), grows, 0.22);
                o.k = mix(spread_mean(grows, 0.22), k, f.seen);
                // Cushions: fine relief on what is covered.
                let d = fbm(p * 9.0, z * 9.0, 2, seed ^ 3);
                o.g = f.g * (f.seen * dk * even_slope(f.v) * 0.6 * inv) + d.g * (o.k * 0.35 * 9.0 * inv);
                o.tone = d.v * 0.7 + f.fine * 0.8;
                cover = o.k;
            }
            Kind::Snow => {
                let f = fbm(p, z, 4, seed);
                let lies = (a * smooth(0.1, 0.75, up)).min(1.0);
                let (k, dk) = spread(even(f.v), lies, 0.25);
                o.k = mix(spread_mean(lies, 0.25), k, f.seen);
                o.g = f.g * ((f.seen * dk * even_slope(f.v) * 0.5 + 0.25 * o.k) * inv);
                cover = o.k;
            }
            Kind::Weave => {
                let (x, y) = (s.uv[0] * inv, s.uv[1] * inv);
                let w = seen(z);
                o.k = a * 0.5;
                if w > 0.0 {
                    let (ix, iy) = (x.floor(), y.floor());
                    let (fx, fy) = (x - ix - 0.5, y - iy - 0.5);
                    let weft = (ix as i32).wrapping_add(iy as i32) & 1 == 1;
                    let (across, along) = if weft { (fy, fx) } else { (fx, fy) };
                    let mut h = if weft { hash(iy as i32, 1, 0, seed) } else { hash(ix as i32, 0, 0, seed) };
                    let round = 1.0 - 4.0 * across * across;
                    o.k = a * mix(0.5, if weft { 1.0 } else { 0.0 }, w);
                    let shade = 1.0 - a * w * (0.45 * (1.0 - round) + 0.3 * 4.0 * along * along) + a * w * 0.25 * (rnd(&mut h) - 0.5) + a * w * 0.22;
                    b.color = b.color.map(|c| c * shade);
                    let g = [across * -5.0 * w * a * inv, along * -3.0 * w * a * inv];
                    o.guv = if weft { [g[1], g[0]] } else { g };
                }
            }
            Kind::Brushed => {
                let q = f3(s.uv[0] * inv, s.uv[1] * inv * 0.008, 0.5);
                let f = fbm(q, z, 3, seed);
                o.k = a * even(f.v);
                o.guv = [f.g.0 * a * inv, 0.0];
                let tone = 1.0 + 0.35 * a * f.v;
                b.color = b.color.map(|c| c * tone);
                b.anisotropy = b.anisotropy.max(0.75 * a);
            }
            Kind::Flakes => {
                let w = seen(z * 0.8);
                o.k = a * 0.5;
                if w > 0.0 {
                    let mut h = nearest(p, seed).id;
                    o.k = a * mix(0.5, rnd(&mut h), w);
                    let g = f3(rnd(&mut h) - 0.5, rnd(&mut h) - 0.5, rnd(&mut h) - 0.5) * (0.55 * a * w);
                    let g = if self.world { g } else { turned(s, g) };
                    b.tilt = (F3::from(b.tilt) + g).into();
                }
                // Flakes too small to see scatter the light as a rough metal.
                b.roughness = mix(b.roughness, self.roughness.max(0.0) + 0.12 * (1.0 - w), a * 0.8);
                b.metallic = mix(b.metallic, self.metallic.max(0.0), o.k * 0.7);
                let c = F3::from(b.color).mix(F3::from(self.color), o.k * 0.45 * self.tints);
                b.color = c.into();
                b.film = b.film.max(a.min(0.05) * 20.0);
                return;
            }
            Kind::Gradient => o.k = a * smooth(0.0, 1.0, p.2),
            Kind::Glow => {
                // The pulse itself is in `Layers::pulse`; here the tube is a little uneven.
                let f = fbm(p, z, 2, seed);
                let k = 1.0 + 0.5 * a * f.v;
                b.glow = b.glow.map(|c| c * k);
                return;
            }
            Kind::Screen => {
                let e = self.screen(s, z, t, seed);
                for (g, e) in b.glow.iter_mut().zip(e) {
                    *g *= mix(1.0, e, a);
                }
                return;
            }
            Kind::Room => {
                self.room(b, s, a, seed);
                return;
            }
            Kind::Drops => {
                self.drops(&mut o, s, z, a, seed, t);
                let tilt = F3::from(s.tangents[0]) * (o.guv[0] * height) + F3::from(s.tangents[1]) * (o.guv[1] * height);
                b.film_tilt = (F3::from(b.film_tilt) + tilt).into();
                b.film = b.film.max(o.k);
                b.coat = b.coat.max(o.k);
                b.coat_roughness = mix(b.coat_roughness, 0.03, o.k);
            }
            Kind::Picture => {
                let Some((c, inside)) = picture.and_then(|p| self.picture_at(s, t, p)) else {
                    if self.picture.own {
                        b.glow = [0.0; 3];
                    }
                    return;
                };
                o.k = a * inside * c[3];
                let whole = 1.0 / c[3].max(1e-4);
                let light = self.picture.light;
                for (k, g) in b.glow.iter_mut().enumerate() {
                    let tinted = c[k] * whole * self.color[k];
                    *g *= mix(if self.picture.own { 0.0 } else { light[k] }, tinted * light[k], o.k);
                }
                b.cover = 1.0 - (1.0 - b.cover) * (1.0 - o.k);
                let color = std::array::from_fn(|k| c[k] * whole * self.color[k]);
                Layer { color, tints: 1.0, ..*self }.put(b, s, &o, 0.0, 0.0);
                return;
            }
        }
        self.put(b, s, &o, height, cover);
    }

    /// The picture at a place, light times opacity and opacity; and how much of the place it takes.
    fn picture_at(&self, s: &Spot, t: f32, p: &Pixels3d) -> Option<([f32; 4], f32)> {
        let (w, h) = (self.scale, self.picture.height);
        let (sin, cos) = det::sincos_turn(self.picture.turn);
        let (dx, dy) = (s.uv[0] - self.picture.at[0], s.uv[1] - self.picture.at[1]);
        let (mut x, mut y) = ((dx * cos + dy * sin) / w, (dy * cos - dx * sin) / h);
        let [tw, th] = self.picture.texels.map(|v| v as f32);
        // Texels within the footprint.
        let px = (s.size / w * tw).max(s.size / h * th).max(1.0);
        let mut inside = 1.0;
        if !self.picture.repeat {
            let soft = s.size.max(1e-6).min(0.01 * w.min(h));
            let near = |x: f32, l: f32| ((0.5 - (x - 0.5).abs()) * l / soft + 0.5).clamp(0.0, 1.0);
            inside = near(x, w) * near(y, h);
            if inside <= 0.0 {
                return None;
            }
            // Its other side does not show at an edge.
            let (ex, ey) = (((px - 0.5) / tw).min(0.5), ((px - 0.5) / th).min(0.5));
            if self.speed == 0.0 {
                x = x.clamp(ex, 1.0 - ex);
            }
            y = y.clamp(ey, 1.0 - ey);
        }
        Some((texel(p, x + t / w, 1.0 - y, px), inside))
    }

    /// Colour, polish and relief of a layer over what is below.
    fn put(&self, b: &mut Surf, s: &Spot, o: &Shape, height: f32, cover: f32) {
        let base = F3::from(b.color);
        let c = F3::from(self.color) * (1.0 + o.tone).clamp(0.2, 2.0);
        let k = o.k * self.tints;
        let one = f3(1.0, 1.0, 1.0);
        let color = match self.blend {
            Blend3d::Mix => base.mix(c, k),
            Blend3d::Multiply => base * one.mix(c, k),
            Blend3d::Screen => one - (one - base) * (one - c * k),
            Blend3d::Add => base + c * k,
        };
        b.color = [color.0.clamp(0.0, 1.0), color.1.clamp(0.0, 1.0), color.2.clamp(0.0, 1.0)];
        if self.roughness >= 0.0 {
            b.roughness = mix(b.roughness, self.roughness, o.k);
        }
        if self.metallic >= 0.0 {
            b.metallic = mix(b.metallic, self.metallic, o.k);
        }
        b.cover = 1.0 - (1.0 - b.cover) * (1.0 - cover);
        if cover > 0.0 {
            // What lies on top hides the varnish.
            b.coat *= 1.0 - cover;
        }
        let g = o.g * height;
        let g = if self.world { g } else { turned(s, g) };
        let g = g + F3::from(s.tangents[0]) * (o.guv[0] * height) + F3::from(s.tangents[1]) * (o.guv[1] * height);
        b.tilt = (F3::from(b.tilt) + g).into();
    }

    fn scratches(&self, o: &mut Shape, s: &Spot, a: f32, inv: f32, seed: u32) {
        // The line is as wide as a hair; seen from farther it is wider and fainter.
        let wide = (0.0011 * self.scale).max(0.000_02);
        let w = (s.size * 0.8).max(wide);
        let strong = wide / w;
        if strong < 0.02 {
            o.k = a * 0.02;
            return;
        }
        for i in 0..3 {
            let (sn, cs) = det::sincos_turn(0.13 + i as f32 * 0.381 + self.seed as f32 * 0.17);
            let (x, y) = ((s.uv[0] * cs + s.uv[1] * sn) * inv, (s.uv[1] * cs - s.uv[0] * sn) * inv * 9.0);
            let (ix, iy) = (x.floor(), y.floor());
            let mut h = hash(ix as i32, iy as i32, i, seed);
            if rnd(&mut h) > 0.25 + 0.75 * a {
                continue;
            }
            let (fx, fy) = (x - ix, y - iy);
            let middle = 0.3 + 0.4 * rnd(&mut h) + (fx - 0.5) * (rnd(&mut h) - 0.5) * 0.5;
            let d = (fy - middle) * self.scale * (1.0 / 9.0);
            let ends = smooth(0.0, 0.3, fx) * (1.0 - smooth(0.6, 1.0, fx));
            let line = (1.0 - smooth(0.0, w, d.abs())) * ends * strong * (0.35 + 0.65 * rnd(&mut h));
            o.k = o.k.max(line * a.sqrt());
            let g = smooth_slope(0.0, w, d.abs()) * ends * strong * if d > 0.0 { -1.0 } else { 1.0 };
            o.guv = [o.guv[0] - sn * g, o.guv[1] + cs * g];
        }
    }

    fn fingerprints(&self, o: &mut Shape, s: &Spot, a: f32, inv: f32, seed: u32) {
        let (x, y) = (s.uv[0] * inv, s.uv[1] * inv);
        let (ix, iy) = (x.floor(), y.floor());
        let mut h = hash(ix as i32, iy as i32, 0, seed);
        if rnd(&mut h) > a {
            return;
        }
        let (cx, cy) = (ix + 0.3 + 0.4 * rnd(&mut h), iy + 0.3 + 0.4 * rnd(&mut h));
        let (sn, cs) = det::sincos_turn(rnd(&mut h));
        let (dx, dy) = ((x - cx) * self.scale, (y - cy) * self.scale);
        // Metres from the middle, along and across the finger.
        let (dx, dy) = (dx * cs + dy * sn, dy * cs - dx * sn);
        let r = (dx * dx * (1.0 / (0.0085 * 0.0085)) + dy * dy * (1.0 / (0.012 * 0.012))).sqrt();
        if r > 1.15 {
            return;
        }
        let n = noise(f3(dx * 160.0, dy * 160.0, h as f32 * 1e-7), seed);
        let inside = 1.0 - smooth(0.7, 1.15, r + n[0] * 0.5);
        // Loops around a core that is a little below the middle.
        let ring = (dx * dx * 1.6 + (dy + 0.003) * (dy + 0.003)).sqrt() + n[0] * 0.0012;
        let ridge = 0.5 + 0.5 * det::sincos_turn(ring * (1.0 / 0.0009)).0 * seen(s.size * (1.0 / 0.0009));
        o.k = inside * (0.2 + 0.8 * ridge) * smooth(-0.35, 0.2, n[0] + 0.1) * (0.5 + 0.5 * a);
    }

    /// Water soaks in, lies as a film and gathers in the low places.
    #[allow(clippy::too_many_arguments)]
    fn wet(&self, b: &mut Surf, s: &Spot, p: F3, z: f32, a: f32, seed: u32, t: f32) {
        let level = smooth(0.95, 0.995, s.n[2]);
        let q = f3(p.0, p.1, if level > 0.0 { 0.37 } else { p.2 });
        let f = fbm(q, z, 4, seed);
        let much = smooth(0.2, 1.0, a) * 0.72;
        let pool = level * mix(spread_mean(much, 0.12), spread(even(f.v), much, 0.12).0, f.seen);
        let damp = smooth(0.0, 0.45, a) * mix(0.75 + 0.25 * even(f.v), 1.0, pool);
        // What is rough and porous gets darker and deeper in colour.
        let deep = damp * (0.35 + 0.65 * b.roughness) * (1.0 - b.metallic);
        b.color = b.color.map(|c| c * mix(1.0, 0.35 + 0.45 * c, deep));
        b.roughness = mix(b.roughness, b.roughness * 0.72, damp);
        let film = pool + (1.0 - pool) * damp * 0.55 * smooth(-0.6, 0.2, s.n[2]);
        b.coat_roughness = mix(b.coat_roughness, mix(0.3, self.roughness.max(0.0), pool), film);
        b.coat = b.coat.max(film);
        b.film = b.film.max(pool);
        let calm = pool * self.height;
        if calm <= 0.0 || self.speed == 0.0 {
            return;
        }
        // Rings of falling drops, on two lattices so that they cross.
        for i in 0..2 {
            let size = 0.32 + 0.17 * i as f32;
            let w = seen(s.size * (1.0 / 0.03));
            if w <= 0.0 {
                break;
            }
            let (x, y) = (s.world[0] * (1.0 / size) + 0.4 * i as f32, s.world[1] * (1.0 / size) + 0.7 * i as f32);
            let (ix, iy) = (x.floor(), y.floor());
            let mut h = hash(ix as i32, iy as i32, 9 + i, seed);
            let when = t.abs() + rnd(&mut h);
            let turn = when.floor();
            let age = when - turn;
            let mut h = hash(ix as i32, iy as i32, turn as i32, seed ^ 0x55);
            let (dx, dy) = ((x - ix - 0.35 - 0.3 * rnd(&mut h)) * size, (y - iy - 0.35 - 0.3 * rnd(&mut h)) * size);
            let d = (dx * dx + dy * dy).sqrt().max(1e-4);
            let front = age * 0.32 * size;
            let off = (d - front) * (1.0 / 0.012);
            let there = (1.0 - smooth(0.0, 2.2, off.abs())) * (1.0 - age) * (1.0 - smooth(0.25 * size, 0.34 * size, d));
            let g = det::sincos_turn(off * 0.5).1 * there * w * calm * (std::f32::consts::PI / 0.012) / d;
            b.film_tilt[0] += dx * g;
            b.film_tilt[1] += dy * g;
        }
    }

    /// Lines of text and coloured panels, about 1 on average.
    fn screen(&self, s: &Spot, z: f32, t: f32, seed: u32) -> [f32; 3] {
        let w = seen(z * 2.0);
        if w <= 0.0 {
            return [1.0; 3];
        }
        let inv = 1.0 / self.scale;
        let (x, y) = (s.uv[0] * inv, (s.uv[1] - t) * inv);
        let iy = y.floor();
        // Panels eight lines high, between texts of eight lines; sixteen lines wide.
        let (px, py) = ((x * (1.0 / 16.0)).floor(), (iy * 0.125).floor());
        let mut h = hash(px as i32, py as i32, 1, seed);
        let kind = rnd(&mut h);
        let tint = [0.55 + 0.45 * rnd(&mut h), 0.55 + 0.45 * rnd(&mut h), 0.55 + 0.45 * rnd(&mut h)];
        let (inx, iny) = (x * (1.0 / 16.0) - px, (y * 0.125) - (y * 0.125).floor());
        let frame = smooth(0.02, 0.05, inx) * (1.0 - smooth(0.95, 0.98, inx)) * smooth(0.03, 0.09, iny) * (1.0 - smooth(0.91, 0.97, iny));
        let mut e = [0.22, 0.26, 0.34];
        if kind < 0.4 {
            let shade = (0.7 + 1.9 * iny) * frame;
            for (e, t) in e.iter_mut().zip(tint) {
                *e = mix(*e, shade * t * t * 1.9, frame);
            }
        } else {
            let mut row = hash(px as i32, iy as i32, 2, seed);
            let long = 0.35 + 0.6 * rnd(&mut row);
            let bold = rnd(&mut row) < 0.2;
            let ix = (x * 1.7).floor();
            let mut c = hash(ix as i32, iy as i32, 3, seed);
            let letter = if rnd(&mut c) > 0.2 { 1.0 } else { 0.0 };
            let (fx, fy) = (x * 1.7 - ix, y - iy);
            let ink = letter * smooth(0.08, 0.2, fx) * (1.0 - smooth(0.8, 0.92, fx)) * smooth(0.2, 0.32, fy) * (1.0 - smooth(0.68, 0.8, fy));
            let ink = if inx > 0.05 && inx < long { ink } else { 0.0 };
            for (e, t) in e.iter_mut().zip(tint) {
                *e = mix(*e, if bold { 4.5 * t } else { 3.4 }, ink);
            }
        }
        let c = self.color;
        [mix(1.0, e[0] * c[0], w), mix(1.0, e[1] * c[1], w), mix(1.0, e[2] * c[2], w)]
    }

    fn drops(&self, o: &mut Shape, s: &Spot, z: f32, a: f32, seed: u32, t: f32) {
        let w = seen(z * 2.0);
        o.k = a * 0.27 * (1.0 - w);
        if w <= 0.0 {
            return;
        }
        let inv = 1.0 / self.scale;
        // Small ones that stick, and larger ones that run down in lanes.
        for i in 0..3 {
            let lane = i == 2;
            let k = if lane { 0.4 } else { 1.0 + i as f32 * 1.3 };
            let (x, mut y) = (s.uv[0] * inv * k + i as f32 * 0.43, s.uv[1] * inv * k + i as f32 * 0.21);
            let ix = x.floor();
            let tall = if lane { 0.22 } else { 1.0 };
            // Each column begins at a height of its own, so that no rows show.
            let mut h = hash(ix as i32, 7, i, seed);
            let run = if lane { t * inv * k * tall } else { 0.0 };
            y = y * tall + run * (0.5 + rnd(&mut h)) + rnd(&mut h);
            let iy = y.floor();
            let mut h = hash(ix as i32, iy as i32, i, seed);
            if rnd(&mut h) > a * if lane { 0.4 } else { 0.6 } {
                continue;
            }
            let r = 0.16 + 0.2 * rnd(&mut h);
            let (from, room) = if lane { (0.4, 0.2) } else { (r, 1.0 - 2.0 * r) };
            let (dx, dy) = (x - ix - r - (1.0 - 2.0 * r) * rnd(&mut h), (y - iy - from - room * rnd(&mut h)) / tall);
            // Heavy drops hang: longer above, round below.
            let dy = if lane && dy > 0.0 { dy * 0.45 } else { dy };
            let d2 = (dx * dx + dy * dy) / (r * r);
            if d2 >= 1.0 {
                continue;
            }
            let there = 1.0 - smooth(0.75, 1.0, d2);
            if there > o.k {
                o.k = there * w;
                let g = -2.0 * w * k * inv / r;
                o.guv = [dx / r * g, dy / r * g];
            }
        }
    }
}

/// A direction of the object in the world.
#[inline]
fn turned(s: &Spot, g: F3) -> F3 {
    F3::from(s.axes[0]) * g.0 + F3::from(s.axes[1]) * g.1 + F3::from(s.axes[2]) * g.2
}

/// Slope of small waves that run each at the speed of its length. `p` and `z` are in wavelengths.
#[inline]
fn waves(p: F3, z: f32, t: f32, scale: f32, seed: u32) -> [f32; 2] {
    let mut g = [0.0f32; 2];
    let (mut freq, mut amp) = (1.0f32, 1.0f32);
    // Deep water: a wave of one metre runs 1.25 m in a second.
    let pace = 1.25 / scale.sqrt();
    for i in 0..7 {
        let w = seen(z * freq) * amp;
        if w <= 0.0 {
            break;
        }
        let mut h = hash(i, 0, 0, seed);
        let (sn, cs) = det::sincos_turn(0.06 + 0.34 * (rnd(&mut h) - 0.5) + if i & 1 == 0 { 0.0 } else { 0.22 });
        let turns = (p.0 * cs + p.1 * sn) * freq - t * pace * freq.sqrt() + rnd(&mut h);
        let d = det::sincos_turn(turns).1 * w * freq * std::f32::consts::TAU;
        g[0] += cs * d;
        g[1] += sn * d;
        freq *= 1.63;
        amp *= 0.47;
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use bidcad_doc::{LAYER_KINDS, LayerMask3d};

    fn with(l: Layer3d) -> Layers {
        Layers::new(&Material3d { layers: vec![l], ..Material3d::default() })
    }

    /// A point of a level floor or of a wall that looks to -y.
    fn spot(x: f32, y: f32, wall: bool, size: f32) -> Spot {
        let world = if wall { [x, 0.0, y] } else { [x, y, 0.0] };
        Spot {
            world,
            object: world,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            n: if wall { [0.0, -1.0, 0.0] } else { [0.0, 0.0, 1.0] },
            uv: [x, y],
            tangents: [[1.0, 0.0, 0.0], if wall { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }],
            grow: [1.0; 2],
            eye: if wall { [0.0, 1.0, 0.0] } else { [0.0, 0.0, -1.0] },
            edge: NO_EDGE,
            ground: if wall { y } else { 0.0 },
            size,
            time: 0.0,
        }
    }

    fn base() -> Surf {
        Surf::of(&Material3d { color: [0.6, 0.5, 0.4], roughness: 0.7, ..Material3d::default() })
    }

    /// Everything that shows, except slopes.
    fn seen_values(s: &Surf) -> [f32; 11] {
        let ([r, g, b], [x, y, z]) = (s.color, s.glow);
        [r, g, b, s.roughness, s.metallic, s.coat, s.film, s.cover, x, y, z]
    }

    #[test]
    fn from_far_away_every_kind_is_the_mean_of_what_is_seen_close_by() {
        for i in &LAYER_KINDS {
            for (wall, amount) in [(false, 0.3), (false, 0.9), (true, 0.5)] {
                // Wear is asked for near its edge only, a gradient at one height only. A room depends on the way
                // one looks: `rooms_are_as_bright_as_their_lamps` asks for all of them.
                if matches!(i.kind, Kind::Wear | Kind::Gradient | Kind::Room) {
                    continue;
                }
                let l = with(Layer3d { amount: Some(amount), ..Layer3d::new(i.kind) });
                let mut mean = [0.0f64; 11];
                let n = 90;
                for k in 0..n * n {
                    // Many features, and no step in common with them.
                    // The panels of a screen are many lines wide.
                    let step = if i.kind == Kind::Screen { i.scale * 9.0 } else { i.scale };
                    let (x, y) = ((k % n) as f32 * step * 0.437, (k / n) as f32 * step * 0.391 + 2.0);
                    let s = l.dress(base(), &spot(x, y, wall, 0.0));
                    mean.iter_mut().zip(seen_values(&s)).for_each(|(m, v)| *m += f64::from(v) / f64::from(n * n));
                }
                let far = seen_values(&l.dress(base(), &spot(0.3, 2.0, wall, FAR)));
                for (what, (near, far)) in mean.iter().zip(far).enumerate() {
                    // Flakes too small to see are a rougher metal instead.
                    let room = match what {
                        8.. => 0.25,
                        3 if i.kind == Kind::Flakes => 0.13,
                        _ => 0.07,
                    };
                    assert!(
                        (near - f64::from(far)).abs() < room,
                        "{} {amount} wall {wall}: value {what} is {near:.3} on average and {far:.3} far away",
                        i.name
                    );
                }
            }
        }
    }

    /// A place in a window of a building, `k` of many, with the light that comes from it.
    fn window(l: &Layers, used: i32, k: usize, size: f32, side: f32) -> Surf {
        let t = |m: f32| (k as f32 * m).fract();
        // Glass from the breast up, as buildings have it for each use.
        let [wide, high, glass, low, top] =
            [[1.6, 3.9, 1.0, 0.2, 1.0], [2.7, 3.4, 0.52, 0.26, 0.8], [3.2, 3.6, 0.84, 0.2, 1.0], [5.6, 4.5, 0.9, 0.1, 0.76]][used as usize];
        let (across, up) = (side + t(0.419) * 1.6 - 0.8, t(0.871) * 1.4 - 0.5);
        let long = (1.0 + across * across + up * up).sqrt();
        let cell = [(t(0.327) * 256.0).floor(), 256.0 + (t(0.713) * 64.0).floor() * 4.0 + used as f32];
        let at = [cell[0] + 0.5 + glass * (t(0.618_034) - 0.5), cell[1] + low + (top - low) * t(0.754_878)];
        let s = Spot {
            uv: at.map(|v| v * bidcad_doc::ROOM),
            grow: [wide, high].map(|v| v / bidcad_doc::ROOM),
            eye: [across / long, 1.0 / long, up / long],
            ..spot(0.0, 1.0, true, size)
        };
        l.dress(Surf { glow: [1.0; 3], ..Surf::default() }, &s)
    }

    #[test]
    fn rooms_are_as_bright_as_their_lamps() {
        let l = with(Layer3d::new(Kind::Room));
        let mut wrong = Vec::new();
        for used in 0..4 {
            let n = 40_000;
            let (mut light, mut day) = ([0.0f64; 3], [0.0f64; 3]);
            for k in 0..n {
                let s = window(&l, used, k, 0.01, 0.0);
                light.iter_mut().zip(s.glow).for_each(|(m, v)| *m += f64::from(v) / n as f64);
                day.iter_mut().zip(s.color).for_each(|(m, v)| *m += f64::from(v) / n as f64);
            }
            let far = f64::from(window(&l, used, 1, FAR, 0.0).color[1]);
            let shown = light.map(|m| m / f64::from(room::SHOWN[used as usize]));
            println!("use {used}: light {shown:.3?}, by day {:.4}", day[1]);
            if shown.iter().any(|m| !(0.88..1.12).contains(m)) || (day[1] - far).abs() > 0.02 {
                wrong.push(format!("{used}: light {shown:.3?}, by day {day:.3?} and {far:.3} from far away"));
            }
            let one = window(&l, used, 1, FAR, 0.0).glow;
            assert!(one.iter().all(|m| (m - room::SHOWN[used as usize]).abs() < 1e-5), "{used}: {one:?} from far away");
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn rooms_move_behind_their_windows_and_no_pane_stands_like_the_next() {
        let l = with(Layer3d::new(Kind::Room));
        // The same places, seen from one side and from the other.
        let apart = (0..400).filter(|k| window(&l, 1, *k, 0.01, 0.8).color != window(&l, 1, *k, 0.01, -0.8).color).count();
        assert!(apart > 300, "{apart}");
        let tilts: Vec<[f32; 3]> = (0..400).map(|k| window(&l, 0, k, 0.01, 0.0).tilt).collect();
        assert!(tilts.iter().all(|t| F3::from(*t).len() < 0.04), "a pane hardly leans");
        assert!(tilts.windows(2).filter(|w| w[0] != w[1]).count() > 390);
        // A tinted glass tints the room by day and at night, and what is mirrored keeps the colour of its metal.
        let tinted = with(Layer3d { color: Some([1.0, 0.0, 0.0]), ..Layer3d::new(Kind::Room) });
        let s = window(&tinted, 0, 7, 0.01, 0.0);
        assert!(s.color[1] == 0.0 && s.glow[1] == 0.0 && s.color[0] > 0.0 && s.glow[0] > 0.0, "{s:?}");
        // On a wall of a drawing that nobody made for it, there is one every `scale` metres.
        let own: Vec<f32> = (0..60).map(|k| l.dress(base(), &spot(k as f32 * 3.0 + 1.5, 1.5, true, 0.01)).color[0]).collect();
        assert!(own.windows(2).filter(|w| w[0] != w[1]).count() > 50);
    }

    #[test]
    fn slopes_are_those_of_the_relief() {
        // The noise says how it rises: compare with steps.
        for k in 0..200 {
            let p = f3(k as f32 * 0.317, k as f32 * 0.173 - 9.0, k as f32 * 0.071);
            let e = 1e-2;
            let n = noise(p, 7);
            for (axis, d) in [f3(e, 0.0, 0.0), f3(0.0, e, 0.0), f3(0.0, 0.0, e)].into_iter().enumerate() {
                let step = (noise(p + d, 7)[0] - noise(p - d, 7)[0]) / (2.0 * e);
                assert!((step - n[axis + 1]).abs() < 0.02, "{axis} at {k}: {step} and {}", n[axis + 1]);
            }
        }
    }

    #[test]
    fn the_same_moment_is_the_same_surface_and_another_is_not() {
        for i in LAYER_KINDS.iter().filter(|i| !i.moves.is_empty()) {
            let texels = (0..64u8).map(|k| [k * 3, 255 - k, k, 255]).collect();
            let picture = (i.kind == Kind::Picture).then(|| Arc::new(crate::picture::from_texels(1, 8, 8, texels)));
            let shown = Layer3d { picture: "p".into(), pixels: picture, repeat: true, ..Layer3d::new(i.kind) };
            let l = with(Layer3d { amount: Some(0.8), speed: Some(0.5), ..shown });
            assert!(l.moving(), "{}", i.name);
            let at = |time: f32| -> Vec<Surf> {
                (0..400)
                    .map(|k| {
                        l.dress(
                            base(),
                            &Spot {
                                time,
                                ..spot((k % 20) as f32 * i.scale * 0.37, (k / 20) as f32 * i.scale * 0.41, i.kind == Kind::RainStreaks, 0.0)
                            },
                        )
                    })
                    .collect()
            };
            assert_eq!(at(1.7), at(1.7), "{}", i.name);
            assert!(at(1.7) != at(2.9) || l.pulse(1.7) != l.pulse(2.9), "{} stands still", i.name);
        }
        assert!(!with(Layer3d::new(Kind::Moss)).moving());
    }

    #[test]
    fn hostile_numbers_give_a_surface_all_the_same() {
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0, 1e30, f32::MIN_POSITIVE];
        for i in &LAYER_KINDS {
            for (k, v) in odd.iter().enumerate() {
                let w = odd[(k + 3) % odd.len()];
                let l = with(Layer3d {
                    amount: if k % 2 == 0 { Some(*v) } else { None },
                    scale: Some(w),
                    height: Some(*v),
                    speed: Some(w),
                    roughness: Some(*v),
                    color: Some([*v, w, *v]),
                    seed: u32::MAX,
                    mask: LayerMask3d { by: MaskBy3d::ALL[k % 6].0, from: Some(*v), to: Some(w) },
                    ..Layer3d::new(i.kind)
                });
                for s in [spot(1.0, 2.0, false, 0.001), Spot { edge: *v, size: w, ..spot(1e8, -1e8, true, FAR) }] {
                    let out = l.dress(base(), &s);
                    let fine = seen_values(&out).iter().take(8).all(|v| v.is_finite() && (0.0..=1.0).contains(v));
                    assert!(fine, "{} with {v}: {out:?}", i.name);
                }
                assert!(l.pulse(f64::from(*v)).iter().all(|v| v.is_finite()), "{}", i.name);
            }
        }
    }

    #[test]
    fn masks_and_switches_keep_a_layer_where_it_belongs() {
        let moss = |by, from, to| Layer3d { amount: Some(1.0), mask: LayerMask3d { by, from: Some(from), to: Some(to) }, ..Layer3d::new(Kind::Dust) };
        let covered = |l: Layer3d, s: Spot| with(l).dress(base(), &s).cover > 0.0;
        assert!(covered(moss(MaskBy3d::Ground, 1.0, 0.0), Spot { ground: 0.2, ..spot(0.0, 0.0, false, 0.0) }));
        assert!(!covered(moss(MaskBy3d::Ground, 1.0, 0.0), Spot { ground: 1.2, ..spot(0.0, 0.0, false, 0.0) }));
        assert!(!covered(Layer3d::new(Kind::Dust), spot(0.0, 0.0, true, 0.0)), "dust does not lie on a wall");
        assert!(with(Layer3d { on: false, ..Layer3d::new(Kind::Dust) }).is_empty());
        assert!(with(Layer3d { amount: Some(0.0), ..Layer3d::new(Kind::Dust) }).is_empty());
        let sign = with(Layer3d { amount: Some(0.0), ..Layer3d::new(Kind::Glow) });
        assert!(sign.glows() && !sign.moving() && sign.pulse(0.3) == [1.0; 3]);
        let many = Material3d { layers: vec![Layer3d::new(Kind::Dust); 40], ..Material3d::default() };
        assert_eq!(Layers::new(&many).len(), MAX_LAYERS);
    }

    #[test]
    fn far_from_zero_a_place_keeps_its_digits() {
        let at = |x: f64| bidcad_geom::Vec3::new(x, 4_000_000.0, 0.0);
        let scene = crate::Scene { bounds: Some((at(500_000.0), at(500_020.0))), ..crate::Scene::default() };
        let a = world(&scene, [500_000.25, 4_000_000.5, 12.0]);
        assert_eq!(a[0].fract().abs(), 0.25);
        assert!(a.iter().all(|x| x.abs() <= 2060.0));
        // Counted from elsewhere, a place has the same numbers.
        let b = world(&scene, [502_000.25, 4_000_000.5, 12.0]);
        assert_eq!(b[0] - a[0], 2000.0);
        assert_eq!(world(&scene, [f64::NAN, f64::INFINITY, 0.0]), [0.0; 3]);
    }
}
