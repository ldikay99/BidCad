//! Procedural surface patterns ([`Pattern3d`]), evaluated the same way by the 3D view, the path
//! tracer and the exporters, which bake them to images.
//!
//! Coordinates are **metres on the surface** (the UVs of a [`crate::SceneMesh`]). For planks,
//! tiles and bricks `pattern_size` is the size of one piece: `[0]` along u, `[1]` along v, so
//! planks run along v. Marble, concrete, plaster, grass, gravel and water take it as the scale of
//! their largest features and keep fine detail (grains, blades, stones) at its natural size.
//! Fabric takes it as one over-and-under repeat of the weave, or 8 mm when it is larger than
//! 5 cm. Every pattern repeats exactly after [`period`] metres.
//!
//! Only basic arithmetic and the functions of [`det`] are used, so a pattern has the same bits on
//! every platform.
//!
//! What runs for every pixel is `#[inline]`, so that the browser's engine compiles it for speed with
//! the crate that draws, although this crate is compiled for size.

use std::sync::LazyLock;

use bidcad_doc::{Material3d, Pattern3d};

/// Largest side of a baked image, in pixels.
pub const MAX_BAKE_PIXELS: u32 = 4096;

/// Elementary functions with identical results on every platform (the system's own differ in the
/// last bits between the browser, Linux and Windows). Accurate to about 1e-6.
pub mod det {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    /// Sine and cosine of `x` full turns.
    #[inline]
    pub fn sincos_turn(x: f32) -> (f32, f32) {
        let x4 = (x - x.floor()) * 4.0;
        let q = (x4 + 0.5).floor();
        let r = (x4 - q) * FRAC_PI_2;
        let r2 = r * r;
        let s = r * (1.0 - r2 * (1.0 / 6.0 - r2 * (1.0 / 120.0 - r2 * (1.0 / 5040.0))));
        let c = 1.0 - r2 * (0.5 - r2 * (1.0 / 24.0 - r2 * (1.0 / 720.0 - r2 * (1.0 / 40320.0))));
        match q as i32 & 3 {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        }
    }

    #[inline]
    pub fn exp(x: f32) -> f32 {
        if x.is_nan() {
            return x;
        }
        let x = f64::from(x.clamp(-100.0, 88.0));
        let k = (x * std::f64::consts::LOG2_E + 0.5).floor();
        let r = x - k * std::f64::consts::LN_2;
        let p = 1.0 + r * (1.0 + r * (0.5 + r * (1.0 / 6.0 + r * (1.0 / 24.0 + r * (1.0 / 120.0 + r / 720.0)))));
        let scale = f64::from_bits(((1023 + k as i64) as u64) << 52);
        (p * scale) as f32
    }

    /// Natural logarithm; very negative for zero and below.
    #[inline]
    pub fn ln(x: f32) -> f32 {
        ln64(x) as f32
    }

    #[inline]
    fn ln64(x: f32) -> f64 {
        if x.is_nan() || x <= 0.0 {
            return -103.0;
        }
        let bits = f64::from(x.min(f32::MAX)).to_bits();
        let mut e = (bits >> 52) as i64 - 1023;
        let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | (1023u64 << 52));
        if m > std::f64::consts::SQRT_2 {
            m *= 0.5;
            e += 1;
        }
        let s = (m - 1.0) / (m + 1.0);
        let s2 = s * s;
        2.0 * s * (1.0 + s2 * (1.0 / 3.0 + s2 * (0.2 + s2 * (1.0 / 7.0 + s2 * (1.0 / 9.0 + s2 / 11.0))))) + e as f64 * std::f64::consts::LN_2
    }

    /// `x` to the power `y`, for `x >= 0`.
    #[inline]
    pub fn pow(x: f32, y: f32) -> f32 {
        if x <= 0.0 { 0.0 } else { exp((ln64(x) * f64::from(y)) as f32) }
    }

    /// Angle of the vector (x, y), radians in -PI..=PI.
    #[inline]
    pub fn atan2(y: f32, x: f32) -> f32 {
        let (ax, ay) = (x.abs(), y.abs());
        let (lo, hi) = if ax < ay { (ax, ay) } else { (ay, ax) };
        if hi <= 0.0 || hi.is_nan() || lo.is_nan() {
            return 0.0;
        }
        let z = lo / hi;
        let (base, z) = if z > 0.414_213_57 { (FRAC_PI_4, (z - 1.0) / (z + 1.0)) } else { (0.0, z) };
        let z2 = z * z;
        let a = base + z * (1.0 - z2 * (1.0 / 3.0 - z2 * (0.2 - z2 * (1.0 / 7.0 - z2 * (1.0 / 9.0 - z2 * (1.0 / 11.0 - z2 / 13.0))))));
        let a = if ax < ay { FRAC_PI_2 - a } else { a };
        let a = if x < 0.0 { PI - a } else { a };
        if y < 0.0 { -a } else { a }
    }

    #[inline]
    pub fn acos(x: f32) -> f32 {
        let x = x.clamp(-1.0, 1.0);
        2.0 * atan2((1.0 - x).max(0.0).sqrt(), (1.0 + x).max(0.0).sqrt())
    }
}

/// One channel, sRGB 0..1 to linear.
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
    if c <= 0.040_45 { c / 12.92 } else { det::pow((c + 0.055) / 1.055, 2.4) }
}

/// One channel, linear to sRGB 0..1.
#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * det::pow(c, 1.0 / 2.4) - 0.055 }
}

/// The surface at one point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Linear RGB.
    pub color: [f32; 3],
    pub roughness: f32,
    /// Relief in metres, already scaled by the material's `bump`. 0 is the face of the piece;
    /// joints are lower.
    pub height: f32,
}

/// A pattern made into images for programs that only read textures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Baked {
    pub width: u32,
    pub height: u32,
    /// Metres covered by the image along u and v (one [`period`]). Dividing a mesh's UVs by it
    /// gives texture coordinates whose v = 0 is the first row of the images.
    pub size: [f64; 2],
    /// sRGB, alpha is the material's opacity.
    pub base_color: Vec<u8>,
    /// Linear: roughness in green, metallic in blue.
    pub roughness_metallic: Vec<u8>,
    /// Tangent-space normals; green points up in the image (towards smaller v).
    pub normal: Vec<u8>,
}

/// Metres after which the pattern repeats, along u and v.
pub fn period(m: &Material3d) -> [f64; 2] {
    let p = Sampler::new(m).period;
    [f64::from(p[0]), f64::from(p[1])]
}

/// The surface of `m` at `u`, `v` metres. For many points of one material use a [`Sampler`].
pub fn sample(m: &Material3d, u: f64, v: f64) -> Sample {
    Sampler::new(m).sample(u, v)
}

/// Bake one period of the pattern to square images of `pixels` (clamped to 1..=4096). A material
/// without a pattern gives a single pixel.
pub fn bake(m: &Material3d, pixels: u32) -> Baked {
    let mut b = Baking::new(m, pixels);
    while !b.rows(64) {
        crate::alive::alive();
    }
    b.finish()
}

/// [`bake`] a few rows at a time, for a thread that has other things to do.
#[derive(Clone, Debug)]
pub struct Baking {
    s: Sampler,
    memo: Memo,
    /// Next row.
    row: u32,
    opacity: u8,
    metal: u8,
    /// Row 0, and those before, at and after the current one; rows wrap.
    first: Vec<Sample>,
    before: Vec<Sample>,
    here: Vec<Sample>,
    after: Vec<Sample>,
    out: Baked,
}

#[inline]
fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl Baking {
    #[inline]
    pub fn new(m: &Material3d, pixels: u32) -> Baking {
        let s = Sampler::new(m);
        let n = if m.pattern == Pattern3d::None { 1 } else { pixels.clamp(1, MAX_BAKE_PIXELS) };
        let bytes = n as usize * n as usize * 4;
        let mut b = Baking {
            memo: Memo::default(),
            row: 0,
            opacity: byte(finite(m.opacity, 1.0)),
            metal: byte(finite(m.metallic, 0.0)),
            first: Vec::new(),
            before: Vec::new(),
            here: Vec::new(),
            after: Vec::new(),
            out: Baked {
                width: n,
                height: n,
                size: [f64::from(s.period[0]), f64::from(s.period[1])],
                base_color: vec![0; bytes],
                roughness_metallic: vec![0; bytes],
                normal: vec![0; bytes],
            },
            s,
        };
        let [mut first, mut before] = [Vec::new(), Vec::new()];
        b.sample(0, &mut first);
        b.sample(n - 1, &mut before);
        (b.here, b.first, b.before) = (first.clone(), first, before);
        b
    }

    #[inline]
    fn sample(&mut self, j: u32, out: &mut Vec<Sample>) {
        let n = f64::from(self.out.width);
        let (du, dv) = (self.out.size[0] / n, self.out.size[1] / n);
        let v = (f64::from(j) + 0.5) * dv;
        out.clear();
        for i in 0..self.out.width {
            out.push(self.s.at(&mut self.memo, (f64::from(i) + 0.5) * du, v));
        }
    }

    /// Rows made so far, of [`Baked::height`].
    #[inline]
    pub fn progress(&self) -> (u32, u32) {
        (self.row, self.out.height)
    }

    /// Make up to `count` more rows. True when the images are complete.
    #[inline]
    pub fn rows(&mut self, count: u32) -> bool {
        let n = self.out.height;
        let (du, dv) = (self.out.size[0] / f64::from(n), self.out.size[1] / f64::from(n));
        let curve = &*CURVE;
        for _ in 0..count.min(n - self.row) {
            let mut after = std::mem::take(&mut self.after);
            if self.row + 1 < n {
                self.sample(self.row + 1, &mut after);
            } else {
                after.clone_from(&self.first);
            }
            let w = self.here.len();
            let at = |r: &[Sample], k: usize| r.get(k).map_or(0.0, |s| s.height);
            let bytes = self.row as usize * w * 4..(self.row as usize + 1) * w * 4;
            let out = &mut self.out;
            let [color, rough, normal] = [&mut out.base_color, &mut out.roughness_metallic, &mut out.normal]
                .map(|v| v.get_mut(bytes.clone()).unwrap_or_default().as_chunks_mut::<4>().0);
            let pixels = color.iter_mut().zip(rough).zip(normal);
            for (i, (p, ((color, rough), normal))) in self.here.iter().zip(pixels).enumerate() {
                let next = if i + 1 < w { i + 1 } else { 0 };
                let last = if i > 0 { i } else { w } - 1;
                let hu = (at(&self.here, next) - at(&self.here, last)) / (2.0 * du as f32);
                let hv = (at(&after, i) - at(&self.before, i)) / (2.0 * dv as f32);
                let len = (1.0 + hu * hu + hv * hv).sqrt();
                let [r, g, b] = p.color.map(|c| curve.byte(c));
                *color = [r, g, b, self.opacity];
                *rough = [255, byte(p.roughness), self.metal, 255];
                *normal = [byte(0.5 - 0.5 * hu / len), byte(0.5 + 0.5 * hv / len), byte(0.5 + 0.5 / len), 255];
            }
            // The next row's turn; the oldest one gives its memory to the row after it.
            self.after = std::mem::replace(&mut self.before, std::mem::replace(&mut self.here, after));
            self.row += 1;
        }
        self.row >= n
    }

    /// The images; rows that were not made are black.
    #[inline]
    pub fn finish(self) -> Baked {
        self.out
    }
}

/// The sRGB curve without its power function.
struct Curve {
    /// The least linear value of each byte.
    steps: [f32; 256],
    /// The byte at evenly spaced linear values, from which the search in `steps` starts.
    starts: Vec<u8>,
}

static CURVE: LazyLock<Curve> = LazyLock::new(|| Curve {
    steps: std::array::from_fn(|i| if i == 0 { 0.0 } else { step(i as u8) }),
    starts: (0..=STARTS).map(|i| byte(linear_to_srgb(i as f32 / STARTS as f32))).collect(),
});
const STARTS: usize = 4096;

/// The least linear value that gives this byte.
fn step(b: u8) -> f32 {
    let reaches = |c: f32| byte(linear_to_srgb(c)) >= b;
    let mut c = srgb_to_linear((f32::from(b) - 0.5) / 255.0);
    // The two curves are each other's inverse but for a few of the last digits.
    for _ in 0..1000 {
        match (reaches(c), reaches(c.next_down())) {
            (true, false) => break,
            (true, true) => c = c.next_down(),
            (false, _) => c = c.next_up(),
        }
    }
    c
}

impl Curve {
    /// [`linear_to_srgb`] as a byte.
    #[inline]
    fn byte(&self, c: f32) -> u8 {
        let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
        let mut b = self.starts.get((c * STARTS as f32) as usize).copied().unwrap_or(255);
        while b > 0 && self.steps[usize::from(b)] > c {
            b -= 1;
        }
        while b < 255 && self.steps[usize::from(b) + 1] <= c {
            b += 1;
        }
        b
    }
}

#[inline]
fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

type Rgb = [f32; 3];

#[inline]
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

#[inline]
fn scale(a: Rgb, k: f32) -> Rgb {
    a.map(|c| (c * k).clamp(0.0, 1.0))
}

#[inline]
fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// 0..1
#[inline]
fn rnd(x: i32, y: i32, seed: u32) -> f32 {
    (hash(x, y, seed) >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// What the patterns need again and again at neighbouring points: worked out each time
/// ([`Plain`]), or remembered while an image is made ([`Memo`]). Both give the same bits.
trait Ground {
    /// Another point begins.
    fn begin(&mut self) {}
    /// Whole cells of about `feature` metres in a period of `p` metres.
    fn count(&mut self, p: [f32; 2], feature: [f32; 2]) -> [f32; 2];
    /// Slopes at the corners of a cell: (0, 0), (1, 0), (0, 1), (1, 1).
    fn slopes(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32) -> [[f32; 2]; 4];
    /// The feature points around a cell: place in it and cell, row by row.
    fn points(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32) -> [Point; 9];
    /// The blades of grass around a cell.
    fn blades(&mut self, x: i32, y: i32, n: [i32; 2]) -> [Blade; BLADES];
}

/// Where a feature point lies in its cell, and that cell.
#[derive(Clone, Copy, Debug, Default)]
struct Point {
    at: [f32; 2],
    cell: [i32; 2],
}

const BLADES: usize = 18;

#[derive(Clone, Copy, Debug, Default)]
struct Blade {
    at: [f32; 2],
    dir: [f32; 2],
    height: f32,
    tone: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Plain;

/// `i` in a lattice that repeats every `n` cells.
#[inline]
fn wrap(i: i32, n: i32) -> i32 {
    if i >= 0 && i < n { i } else { i.rem_euclid(n) }
}

/// `x.rem_euclid(p)` for numbers that are mostly inside already, or one period too far.
#[inline]
fn within(x: f32, p: f32) -> f32 {
    if x >= 0.0 && x < p {
        x
    } else if x >= p && x < p * 2.0 {
        x - p
    } else {
        x.rem_euclid(p)
    }
}

impl Ground for Plain {
    #[inline]
    fn count(&mut self, p: [f32; 2], feature: [f32; 2]) -> [f32; 2] {
        // At most 2^17 cells, so that the octaves of `fbm` stay exact in f32.
        std::array::from_fn(|i| (p[i] / feature[i]).round().clamp(1.0, 131_072.0))
    }

    #[inline]
    fn slopes(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32) -> [[f32; 2]; 4] {
        let (x0, y0) = (wrap(x, n[0]), wrap(y, n[1]));
        let (x1, y1) = (if x0 + 1 == n[0] { 0 } else { x0 + 1 }, if y0 + 1 == n[1] { 0 } else { y0 + 1 });
        // One of 256 evenly spread slopes per axis.
        let at = |x, y| {
            let h = hash(x, y, seed);
            [(h & 0xff) as f32 * (2.0 / 255.0) - 1.0, ((h >> 8) & 0xff) as f32 * (2.0 / 255.0) - 1.0]
        };
        [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)]
    }

    #[inline]
    fn points(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32) -> [Point; 9] {
        std::array::from_fn(|k| {
            let (i, j) = (k as i32 % 3 - 1, k as i32 / 3 - 1);
            let cell = [wrap(x + i, n[0]), wrap(y + j, n[1])];
            Point { at: [0.7 * rnd(cell[0], cell[1], seed), 0.7 * rnd(cell[0], cell[1], seed ^ 0x5bd1)], cell }
        })
    }

    #[inline]
    fn blades(&mut self, x: i32, y: i32, n: [i32; 2]) -> [Blade; BLADES] {
        std::array::from_fn(|k| {
            let (i, j, layer) = (k as i32 % 3 - 1, k as i32 / 3 % 3 - 1, k as u32 / 9 * 7);
            let (gx, gy) = (wrap(x + i, n[0]), wrap(y + j, n[1]));
            let r = |s: u32| rnd(gx, gy, 200 + s + layer);
            let (sin, cos) = det::sincos_turn(r(2));
            Blade { at: [r(0), r(1)], dir: [cos, sin], height: 0.35 + 0.65 * r(3), tone: r(4) }
        })
    }
}

/// Columns of cells remembered for each use of a lattice in a pattern.
const COLUMNS: usize = 256;
/// A cell no lattice has.
const NOWHERE: [i32; 2] = [i32::MIN; 2];

/// The last cells looked at with one lattice, by column.
#[derive(Clone, Debug)]
struct Cells<T> {
    of: ([i32; 2], u32),
    list: Vec<([i32; 2], T)>,
}

impl<T> Default for Cells<T> {
    fn default() -> Self {
        Cells { of: ([0; 2], 0), list: Vec::new() }
    }
}

impl<T: Copy + Default> Cells<T> {
    #[inline]
    fn get(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32, make: impl FnOnce() -> T) -> T {
        if self.of != (n, seed) || self.list.is_empty() {
            self.of = (n, seed);
            self.list.clear();
            self.list.resize(COLUMNS, (NOWHERE, T::default()));
        }
        match self.list.get_mut(x as usize % COLUMNS) {
            Some(c) if c.0 == [x, y] => c.1,
            Some(c) => {
                *c = ([x, y], make());
                c.1
            }
            None => make(),
        }
    }
}

/// A row of pixels crosses each cell of a wide lattice many times, and the next rows again. A
/// pattern looks at its lattices in the same order at every point, so each look has a place of its
/// own.
#[derive(Clone, Debug, Default)]
struct Memo {
    counts: Vec<([[f32; 2]; 2], [f32; 2])>,
    slopes: Vec<Cells<[[f32; 2]; 4]>>,
    points: Cells<[Point; 9]>,
    blades: Cells<[Blade; BLADES]>,
    /// Next in `counts` and `slopes`.
    at: [usize; 2],
}

impl Ground for Memo {
    #[inline]
    fn begin(&mut self) {
        self.at = [0; 2];
    }

    #[inline]
    fn count(&mut self, p: [f32; 2], feature: [f32; 2]) -> [f32; 2] {
        let i = self.at[0];
        self.at[0] += 1;
        match self.counts.get(i) {
            Some(c) if c.0 == [p, feature] => c.1,
            _ => {
                let n = Plain.count(p, feature);
                self.counts.truncate(i);
                self.counts.push(([p, feature], n));
                n
            }
        }
    }

    #[inline]
    fn slopes(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32) -> [[f32; 2]; 4] {
        let i = self.at[1];
        self.at[1] += 1;
        if i >= self.slopes.len() {
            self.slopes.resize_with(i + 1, Cells::default);
        }
        let make = || Plain.slopes(x, y, n, seed);
        match self.slopes.get_mut(i) {
            Some(c) => c.get(x, y, n, seed, make),
            None => make(),
        }
    }

    #[inline]
    fn points(&mut self, x: i32, y: i32, n: [i32; 2], seed: u32) -> [Point; 9] {
        self.points.get(x, y, n, seed, || Plain.points(x, y, n, seed))
    }

    #[inline]
    fn blades(&mut self, x: i32, y: i32, n: [i32; 2]) -> [Blade; BLADES] {
        self.blades.get(x, y, n, 0, || Plain.blades(x, y, n))
    }
}

/// Smooth noise in -1..1 on a lattice that repeats every `n` cells.
#[inline]
fn noise(g: &mut impl Ground, x: f32, y: f32, n: [i32; 2], seed: u32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = (x - fx, y - fy);
    let [a, b, c, d] = g.slopes(fx as i32, fy as i32, n, seed);
    let (sx, sy) = (tx * tx * tx * (tx * (tx * 6.0 - 15.0) + 10.0), ty * ty * ty * (ty * (ty * 6.0 - 15.0) + 10.0));
    let (g00, g10) = (a[0] * tx + a[1] * ty, b[0] * (tx - 1.0) + b[1] * ty);
    let (g01, g11) = (c[0] * tx + c[1] * (ty - 1.0), d[0] * (tx - 1.0) + d[1] * (ty - 1.0));
    let (a, b) = (g00 + (g10 - g00) * sx, g01 + (g11 - g01) * sx);
    ((a + (b - a) * sy) * 1.5).clamp(-1.0, 1.0)
}

/// Sum of `octaves` of noise, each twice as fine and half as strong, about -1..1.
#[inline]
fn fbm(g: &mut impl Ground, x: f32, y: f32, n: [i32; 2], octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut f) = (0.0, 0.5, 1);
    for o in 0..octaves {
        sum += amp * noise(g, x * f as f32, y * f as f32, [n[0] * f, n[1] * f], seed.wrapping_add(o * 101));
        amp *= 0.5;
        f *= 2;
    }
    sum * 1.6
}

/// Nearest and second nearest feature point of a jittered grid: distances and the cell's id.
#[inline]
fn cells(g: &mut impl Ground, x: f32, y: f32, n: [i32; 2], seed: u32) -> (f32, f32, i32, i32) {
    let (fx, fy) = (x.floor(), y.floor());
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, [0, 0]);
    for (k, p) in g.points(fx as i32, fy as i32, n, seed).iter().enumerate() {
        let (i, j) = ((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0);
        let (px, py) = (fx + i + 0.15 + p.at[0] - x, fy + j + 0.15 + p.at[1] - y);
        let d = (px * px + py * py).sqrt();
        if d < d1 {
            (d2, d1, id) = (d1, d, p.cell);
        } else if d < d2 {
            d2 = d;
        }
    }
    (d1, d2, id[0], id[1])
}

/// A material's pattern with its constants worked out once.
#[derive(Clone, Debug)]
pub struct Sampler {
    pattern: Pattern3d,
    a: Rgb,
    b: Rgb,
    roughness: f32,
    bump: f32,
    size: [f32; 2],
    period: [f32; 2],
}

impl Sampler {
    pub fn new(m: &Material3d) -> Self {
        let mut size = m.pattern_size.map(|s| if s.is_finite() && s > 0.0 { s.clamp(1e-3, 1e3) } else { 1.0 });
        if m.pattern == Pattern3d::Fabric {
            size = size.map(|s| if s > 0.05 { 0.008 } else { s });
        }
        let repeats = match m.pattern {
            Pattern3d::None => [1.0, 1.0],
            Pattern3d::WoodPlanks => [16.0, 4.0],
            Pattern3d::Tiles => [8.0, 8.0],
            Pattern3d::Bricks => [8.0, 24.0],
            Pattern3d::Fabric => [64.0, 64.0],
            Pattern3d::WoodGrain | Pattern3d::Brushed => [2.0, 2.0],
            _ => [3.0, 3.0],
        };
        Sampler {
            pattern: m.pattern,
            a: m.color.map(srgb_to_linear),
            b: m.color2.map(srgb_to_linear),
            roughness: finite(m.roughness, 0.6).clamp(0.0, 1.0),
            bump: finite(m.bump, 0.0).clamp(0.0, 20.0),
            size,
            period: [size[0] * repeats[0], size[1] * repeats[1]],
        }
    }

    /// Metres after which the pattern repeats, along u and v.
    pub fn period(&self) -> [f32; 2] {
        self.period
    }

    /// The pattern seen from far away.
    pub fn average(&self) -> Sample {
        if self.is_plain() {
            return self.sample(0.0, 0.0);
        }
        const N: u32 = 1024;
        let [w, h] = self.period();
        let (mut color, mut roughness) = ([0f32; 3], 0.0);
        for i in 0..N {
            // Evenly spread over one repeat.
            let (u, v) = ((f64::from(i) + 0.5) / f64::from(N), (f64::from(i) * 0.618_033_988_75).fract());
            let s = self.sample(u * f64::from(w), v * f64::from(h));
            color.iter_mut().zip(s.color).for_each(|(a, b)| *a += b / N as f32);
            roughness += s.roughness / N as f32;
        }
        Sample { color, roughness, height: 0.0 }
    }

    /// The colour, roughness and height do not depend on the point.
    pub fn is_plain(&self) -> bool {
        self.pattern == Pattern3d::None
    }

    pub fn has_relief(&self) -> bool {
        self.bump > 0.0 && self.pattern != Pattern3d::None
    }

    #[inline]
    pub fn sample(&self, u: f64, v: f64) -> Sample {
        self.at(&mut Plain, u, v)
    }

    #[inline]
    fn at(&self, g: &mut impl Ground, u: f64, v: f64) -> Sample {
        if self.is_plain() || !(u.is_finite() && v.is_finite()) {
            return Sample { color: self.a, roughness: self.roughness, height: 0.0 };
        }
        let p = self.period;
        // Into one period in f64, so that far from the origin nothing is lost.
        let wrap = |x: f64, p: f32| {
            let whole = f64::from(p);
            (if x >= 0.0 && x < whole { x } else { x.rem_euclid(whole) } as f32).min(p * 0.999_999_9)
        };
        g.begin();
        let (x, y) = (wrap(u, p[0]), wrap(v, p[1]));
        let (color, rough, height) = match self.pattern {
            Pattern3d::None => (self.a, 0.0, 0.0),
            Pattern3d::WoodPlanks => self.planks(g, x, y),
            Pattern3d::WoodGrain => self.grain(g, x, y, p, 0),
            Pattern3d::Tiles => self.tiles(g, x, y),
            Pattern3d::Bricks => self.bricks(g, x, y),
            Pattern3d::Marble => self.marble(g, x, y),
            Pattern3d::Concrete => self.concrete(g, x, y),
            Pattern3d::Plaster => self.plaster(g, x, y),
            Pattern3d::Fabric => self.fabric(g, x, y),
            Pattern3d::Grass => self.grass(g, x, y),
            Pattern3d::Gravel => self.gravel(g, x, y),
            Pattern3d::Water => self.water(g, x, y),
            Pattern3d::Brushed => self.brushed(g, x, y),
        };
        Sample { color, roughness: (self.roughness + rough).clamp(0.0, 1.0), height: height * self.bump }
    }

    /// Cells of about `feature` metres that fit the period a whole number of times, and the
    /// point in cells.
    #[inline]
    fn lattice(&self, g: &mut impl Ground, x: f32, y: f32, feature: [f32; 2]) -> (f32, f32, [i32; 2]) {
        lattice(g, x, y, self.period, feature)
    }

    /// Wood figure over a board that repeats after `p`, running along y.
    #[inline]
    fn grain(&self, g: &mut impl Ground, x: f32, y: f32, p: [f32; 2], seed: u32) -> (Rgb, f32, f32) {
        // Growth rings cut lengthwise: broad stripes bent by a slow warp.
        let (wx, wy, wn) = lattice(g, x, y, p, [0.11, 0.9]);
        let warp = fbm(g, wx, wy, wn, 3, 11 ^ seed);
        let rings = (p[0] / 0.022).round().max(1.0);
        let ring = det::sincos_turn(x / p[0] * rings + warp * 2.6).0 * 0.5 + 0.5;
        let ring = ring * ring * (0.6 + 0.4 * ring);
        // Fibres: hair-thin streaks along the board, and the dark pores between them.
        let (fx, fy, fnn) = lattice(g, x, y, p, [0.0022, 0.16]);
        let fibre = noise(g, fx, fy, fnn, 23 ^ seed);
        let (qx, qy, qn) = lattice(g, x, y, p, [0.0011, 0.030]);
        let pore = smooth(0.35, 0.75, noise(g, qx, qy, qn, 37 ^ seed));
        let (cx, cy, cn) = lattice(g, x, y, p, [0.25, 0.8]);
        let cloud = noise(g, cx, cy, cn, 51 ^ seed);
        let dark = (0.10 + 0.46 * ring + 0.13 * fibre + 0.22 * pore + 0.12 * cloud).clamp(0.0, 1.0);
        let relief = -0.000_10 * pore - 0.000_04 * ring + 0.000_03 * fibre;
        (mix(self.a, self.b, dark), 0.06 * ring + 0.08 * pore, relief)
    }

    #[inline]
    fn planks(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let [w, l] = self.size;
        let col = ((x / w).floor() as i32).clamp(0, 15);
        // Each strip starts at its own place; neighbours keep their end joints apart.
        let shift = (col as f32 * 0.381_966 + 0.12 * rnd(col, 0, 5)).fract() * l;
        let t = (y + shift) / l;
        let row = (t.floor() as i32).rem_euclid(4);
        let (lx, ly) = (x - col as f32 * w, (t - t.floor()) * l);
        let r = |k: u32| rnd(col, row, k);
        // Every board is cut from its own part of the figure.
        let board = [4.0 * w.max(0.12), 2.0 * l.max(0.8)];
        let (gx, gy) = (within(lx + r(1) * board[0], board[0]), within(ly + r(2) * board[1], board[1]));
        let (c, dr, h) = self.grain(g, gx, gy, board, 7);
        let tone = 0.80 + 0.36 * r(3);
        let c = mix(c, self.b, 0.22 * r(4) * r(4));
        let edge = lx.min(w - lx).min(ly.min(l - ly) * 1.2);
        let gap = (w * 0.02).min(0.0012);
        let joint = 1.0 - smooth(gap * 0.45, gap, edge);
        let bevel = 1.0 - smooth(gap, gap * 2.6, edge);
        let c = scale(c, tone * (1.0 - 0.78 * joint) * (1.0 - 0.10 * bevel));
        (c, dr + 0.3 * joint + 0.05 * (r(5) - 0.5), h - 0.000_25 * bevel - 0.001 * joint)
    }

    #[inline]
    fn tiles(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let [w, l] = self.size;
        let (i, j) = (((x / w).floor() as i32).clamp(0, 7), ((y / l).floor() as i32).clamp(0, 7));
        let (lx, ly) = (x - i as f32 * w, y - j as f32 * l);
        let half = (w.min(l) * 0.02).clamp(0.0004, 0.0016);
        let edge = lx.min(w - lx).min(ly.min(l - ly));
        let face = smooth(half * 0.8, half * 1.5, edge);
        let round = smooth(half, half * 3.5, edge);
        let (cx, cy, cn) = self.lattice(g, x, y, [0.09, 0.09]);
        let cloud = fbm(g, cx, cy, cn, 4, 3);
        let tone = 1.0 + 0.07 * (rnd(i, j, 9) - 0.5) + 0.05 * cloud;
        let (sx, sy, sn) = self.lattice(g, x, y, [0.0016, 0.0016]);
        let sand = noise(g, sx, sy, sn, 71);
        let grout = scale(self.b, 0.95 + 0.12 * sand);
        // A tile is never laid perfectly flat: each reflects slightly differently.
        let tilt = (lx / w - 0.5) * (rnd(i, j, 21) - 0.5) + (ly / l - 0.5) * (rnd(i, j, 22) - 0.5);
        let height = -0.0010 * (1.0 - face) - 0.000_25 * (1.0 - round) + 0.0006 * tilt * face + 0.000_08 * sand * (1.0 - face);
        (mix(grout, scale(self.a, tone), face), (0.85 - self.roughness).max(0.0) * (1.0 - face), height)
    }

    #[inline]
    fn bricks(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let [w, l] = self.size;
        let j = ((y / l).floor() as i32).clamp(0, 23);
        let sx = x / w + if j & 1 == 1 { 0.5 } else { 0.0 };
        let i = (sx.floor() as i32).rem_euclid(8);
        let (lx, ly) = ((sx - sx.floor()) * w, y - j as f32 * l);
        let (nx, ny, nn) = self.lattice(g, x, y, [0.012, 0.012]);
        let rough = fbm(g, nx, ny, nn, 3, 13);
        let (gx, gy, gn) = self.lattice(g, x, y, [0.0025, 0.0025]);
        let sand = noise(g, gx, gy, gn, 17);
        let half = (w.min(l) * 0.09).min(0.005);
        let edge = lx.min(w - lx).min(ly.min(l - ly)) + 0.0011 * rough;
        let face = smooth(half * 0.8, half * 1.35, edge);
        let r = |k: u32| rnd(i, j, k);
        // Firing leaves some bricks darker and some scorched.
        let tone = 0.78 + 0.40 * r(1) + 0.13 * rough + 0.08 * sand - 0.30 * smooth(0.86, 1.0, r(2));
        let tint = [1.0, 1.0 + 0.16 * (r(3) - 0.5), 1.0 + 0.22 * (r(3) - 0.5)];
        let brick: Rgb = std::array::from_fn(|k| (self.a[k] * tone * tint[k]).clamp(0.0, 1.0));
        let mortar = scale(self.b, 0.92 + 0.10 * rough + 0.12 * sand);
        let height = -0.006 * (1.0 - face) + 0.0009 * rough + 0.0003 * sand;
        (mix(mortar, brick, face), 0.08 * (1.0 - face), height)
    }

    #[inline]
    fn marble(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let s = self.size;
        let (wx, wy, wn) = self.lattice(g, x, y, [s[0] * 0.6, s[1] * 0.6]);
        let (dx, dy) = (fbm(g, wx, wy, wn, 4, 31), fbm(g, wx, wy, wn, 4, 32));
        let mut vein = |feature: f32, bend: f32, sharp: f32, seed: u32| {
            let (vx, vy, vn) = self.lattice(g, x, y, [s[0] * feature, s[1] * feature]);
            let d = noise(g, vx + dx * bend, vy + dy * bend, vn, seed).abs();
            // Thin dark core with a soft halo.
            0.75 * (1.0 - smooth(0.0, sharp, d)) + 0.25 * (1.0 - smooth(0.0, sharp * 6.0, d))
        };
        let fade = smooth(-0.45, 0.55, dx + 0.5 * dy);
        let big = vein(0.75, 1.5, 0.035, 33) * (0.25 + 0.75 * fade);
        let small = vein(0.28, 1.1, 0.03, 34) * 0.45 * (1.0 - 0.7 * fade);
        let cloud = 0.10 + 0.13 * dy;
        let k = (big + small + cloud).clamp(0.0, 1.0);
        (mix(self.a, self.b, k * 0.85), 0.03 * k, 0.0)
    }

    #[inline]
    fn concrete(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let s = self.size;
        let (bx, by, bn) = self.lattice(g, x, y, [s[0] * 0.7, s[1] * 0.7]);
        let cloud = fbm(g, bx, by, bn, 5, 41);
        let (mx, my, mn) = self.lattice(g, x, y, [0.035, 0.035]);
        let mott = fbm(g, mx, my, mn, 3, 42);
        let (gx, gy, gn) = self.lattice(g, x, y, [0.003, 0.003]);
        let grit = noise(g, gx, gy, gn, 43);
        let (px, py, pn) = self.lattice(g, x, y, [0.045, 0.045]);
        let (d, _, ci, cj) = cells(g, px, py, pn, 44);
        let radius = 0.02 + 0.07 * rnd(ci, cj, 45);
        let pit = if rnd(ci, cj, 46) < 0.35 { 1.0 - smooth(radius * 0.6, radius, d) } else { 0.0 };
        let k = (0.40 + 0.34 * cloud + 0.16 * mott).clamp(0.0, 1.0);
        let c = scale(mix(self.a, self.b, k), (1.0 + 0.05 * grit) * (1.0 - 0.45 * pit));
        (c, 0.10 * mott, 0.0005 * mott + 0.000_10 * grit - 0.0015 * pit)
    }

    #[inline]
    fn plaster(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let s = self.size;
        let (bx, by, bn) = self.lattice(g, x, y, [s[0] * 0.5, s[1] * 0.5]);
        let cloud = fbm(g, bx, by, bn, 3, 61);
        let (tx, ty, tn) = self.lattice(g, x, y, [0.05, 0.03]);
        let trowel = fbm(g, tx, ty, tn, 3, 62);
        let (gx, gy, gn) = self.lattice(g, x, y, [0.004, 0.004]);
        let grit = noise(g, gx, gy, gn, 63);
        let c = scale(mix(self.a, self.b, (0.05 + 0.10 * cloud).max(0.0)), 1.0 + 0.012 * trowel + 0.012 * grit);
        (c, 0.0, 0.000_45 * trowel + 0.000_10 * grit)
    }

    #[inline]
    fn fabric(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        // One repeat is two threads each way.
        let (tx, ty) = (x / self.size[0] * 2.0, y / self.size[1] * 2.0);
        let (i, j) = (tx.floor() as i32, ty.floor() as i32);
        let (fx, fy) = (tx - tx.floor() - 0.5, ty - ty.floor() - 0.5);
        let over = (i + j) & 1 == 0;
        // Across and along the thread on top; it bulges where it crosses over.
        let (across, along, id) = if over { (fx, fy, rnd(i, 0, 81)) } else { (fy, fx, rnd(0, j, 82)) };
        let bulge = (1.0 - 4.0 * across * across).max(0.0).sqrt() * (1.0 - 1.6 * along * along);
        let (nx, ny, nn) = self.lattice(g, x, y, [self.size[0] * 8.0, self.size[1] * 8.0]);
        let worn = noise(g, nx, ny, nn, 83);
        let twist = det::sincos_turn(along * 2.0 + across * 1.5).0;
        let shade = (0.62 + 0.40 * bulge + 0.05 * twist) * (0.93 + 0.14 * id) * (1.0 + 0.06 * worn);
        let c = scale(mix(self.a, self.b, if over { 0.0 } else { 0.35 } + 0.2 * (id - 0.5)), shade);
        (c, 0.0, self.size[0].min(self.size[1]) * 0.10 * bulge)
    }

    #[inline]
    fn grass(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let s = self.size;
        let (bx, by, bn) = self.lattice(g, x, y, [s[0] * 0.8, s[1] * 0.8]);
        let patch = fbm(g, bx, by, bn, 4, 91);
        // Blades lie every way over each other; the highest one is seen.
        let (cx, cy, cn) = self.lattice(g, x, y, [0.013, 0.013]);
        let (fx, fy) = (cx.floor(), cy.floor());
        let (mut top, mut tone, mut ridge) = (0.0f32, 0.0, 0.0);
        for (k, b) in g.blades(fx as i32, fy as i32, cn).iter().enumerate() {
            let (i, j) = ((k % 3) as f32 - 1.0, (k / 3 % 3) as f32 - 1.0);
            let (px, py) = (cx - fx - i - b.at[0], cy - fy - j - b.at[1]);
            let [cos, sin] = b.dir;
            let (along, across) = (px * cos + py * sin, py * cos - px * sin);
            let taper = 1.0 - along * along * 1.25;
            let width = 0.15 * taper;
            // Tips bend down, so blades weave through each other.
            let height = b.height + 0.25 * along;
            if across.abs() < width && height > top {
                (top, tone, ridge) = (height, b.tone, 1.0 - across.abs() / width);
            }
        }
        let (gx, gy, gn) = self.lattice(g, x, y, [0.11, 0.11]);
        let tuft = fbm(g, gx, gy, gn, 2, 94);
        let k = (0.55 * tone - 0.20 * tuft + 0.45 * patch + 0.15).clamp(0.0, 1.0);
        let c = scale(mix(self.a, self.b, k), 0.42 + 0.52 * top + 0.12 * ridge + 0.10 * tuft);
        (c, 0.0, 0.003 * top + 0.0008 * ridge + 0.010 * tuft)
    }

    #[inline]
    fn gravel(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let (gx, gy, gn) = self.lattice(g, x, y, [0.024, 0.024]);
        let (d1, d2, i, j) = cells(g, gx, gy, gn, 95);
        let stone = smooth(0.02, 0.22, d2 - d1);
        let (nx, ny, nn) = self.lattice(g, x, y, [0.005, 0.005]);
        let speck = noise(g, nx, ny, nn, 96);
        let r = |k: u32| rnd(i, j, k);
        let c = mix(self.a, self.b, r(97));
        let warm = [1.0 + 0.10 * (r(98) - 0.5), 1.0, 1.0 - 0.14 * (r(98) - 0.5)];
        let tone = (0.72 + 0.5 * r(99) + 0.10 * speck) * (0.22 + 0.78 * stone);
        let c: Rgb = std::array::from_fn(|k| (c[k] * warm[k] * tone).clamp(0.0, 1.0));
        (c, 0.0, 0.007 * stone * (1.0 - 0.8 * d1 * d1) + 0.004 * r(100) * stone + 0.0003 * speck)
    }

    #[inline]
    fn water(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let s = self.size;
        let (ax, ay, an) = self.lattice(g, x, y, [s[0] * 0.55, s[1] * 0.40]);
        let (dx, dy) = (noise(g, ax, ay, an, 111), noise(g, ax, ay, an, 112));
        let (bx, by, bn) = self.lattice(g, x, y, [s[0] * 0.16, s[1] * 0.12]);
        // Ripples have narrow crests: 1 - |noise|.
        let crest = 1.0 - noise(g, bx + dx, by + dy, bn, 113).abs();
        let (cx, cy, cn) = self.lattice(g, x, y, [s[0] * 0.05, s[1] * 0.045]);
        let fine = noise(g, cx + dy, cy + dx, cn, 114);
        let unit = s[0].min(s[1]);
        (self.a, 0.0, unit * (0.010 * dx + 0.0035 * crest * crest + 0.0006 * fine))
    }

    #[inline]
    fn brushed(&self, g: &mut impl Ground, x: f32, y: f32) -> (Rgb, f32, f32) {
        let (ax, ay, an) = self.lattice(g, x, y, [0.12, 0.0007]);
        let (bx, by, bn) = self.lattice(g, x, y, [0.35, 0.003]);
        let line = 0.65 * noise(g, ax, ay, an, 121) + 0.35 * noise(g, bx, by, bn, 122);
        let k = (0.5 + 0.8 * line).clamp(0.0, 1.0);
        (mix(self.a, self.b, k * 0.35), 0.10 * line, 0.000_006 * line)
    }
}

#[inline]
fn lattice(g: &mut impl Ground, x: f32, y: f32, p: [f32; 2], feature: [f32; 2]) -> (f32, f32, [i32; 2]) {
    let n = g.count(p, feature);
    (x / p[0] * n[0], y / p[1] * n[1], [n[0] as i32, n[1] as i32])
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Pattern3d; 13] = [
        Pattern3d::None,
        Pattern3d::WoodPlanks,
        Pattern3d::WoodGrain,
        Pattern3d::Tiles,
        Pattern3d::Bricks,
        Pattern3d::Marble,
        Pattern3d::Concrete,
        Pattern3d::Plaster,
        Pattern3d::Fabric,
        Pattern3d::Grass,
        Pattern3d::Gravel,
        Pattern3d::Water,
        Pattern3d::Brushed,
    ];

    fn material(pattern: Pattern3d) -> Material3d {
        Material3d { pattern, bump: 1.0, pattern_size: [0.2, 0.6], ..Material3d::default() }
    }

    #[test]
    fn pattern_math_matches_the_platform() {
        for i in -400..400 {
            let x = i as f32 * 0.037;
            let (s, c) = det::sincos_turn(x);
            let t = f64::from(x) * std::f64::consts::TAU;
            assert!((f64::from(s) - t.sin()).abs() < 3e-6 && (f64::from(c) - t.cos()).abs() < 3e-6, "sincos {x}");
            assert!((det::exp(x) / x.exp() - 1.0).abs() < 1e-6, "exp {x}");
            let p = x.abs() + 1e-3;
            assert!((det::ln(p) - p.ln()).abs() < 1e-5, "ln {p}");
            assert!((det::pow(p, 0.7) / p.powf(0.7) - 1.0).abs() < 1e-5, "pow {p}");
            let a = det::atan2(x, 1.0 - x * 0.3);
            assert!((a - x.atan2(1.0 - x * 0.3)).abs() < 2e-6, "atan2 {x}");
            let q = (i as f32) / 400.0;
            assert!((det::acos(q) - q.acos()).abs() < 2e-5, "acos {q}");
        }
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
            let _ = (det::sincos_turn(v), det::ln(v), det::pow(v, v), det::atan2(v, v), det::acos(v));
            assert!(det::exp(v).is_finite() || v.is_nan());
        }
        for i in 0..=255u8 {
            let c = f32::from(i) / 255.0;
            assert_eq!((linear_to_srgb(srgb_to_linear(c)) * 255.0).round() as u8, i);
        }
    }

    #[test]
    fn pattern_samples_are_in_range_and_repeat() {
        for pattern in ALL {
            let m = material(pattern);
            let s = Sampler::new(&m);
            let [pu, pv] = period(&m);
            let mut colors = std::collections::BTreeSet::new();
            for k in 0..2000 {
                let (u, v) = (f64::from(k) * 0.013_7 - 7.0, f64::from(k % 97) * 0.021 - 0.4);
                let a = s.sample(u, v);
                assert!(a.color.iter().all(|c| (0.0..=1.0).contains(c)), "{pattern:?} {a:?}");
                assert!((0.0..=1.0).contains(&a.roughness) && a.height.abs() < 0.05, "{pattern:?} {a:?}");
                colors.insert(a.color.map(f32::to_bits));
                // Two periods away, at a point that is not on a joint, the surface is the same.
                let b = s.sample(u + 2.0 * pu, v - 3.0 * pv);
                let close = (0..3).all(|i| (a.color[i] - b.color[i]).abs() < 0.08);
                assert!(close || pattern == Pattern3d::WoodPlanks, "{pattern:?} at {u},{v}: {a:?} {b:?}");
                assert_eq!(a, sample(&m, u, v), "deterministic");
            }
            assert_eq!(colors.len() > 1, !matches!(pattern, Pattern3d::None | Pattern3d::Water), "{pattern:?}");
        }
    }

    #[test]
    fn pattern_bakes_seamlessly() {
        for pattern in ALL {
            let b = bake(&material(pattern), 256);
            let n = b.width as usize;
            assert_eq!((b.base_color.len(), b.normal.len(), b.roughness_metallic.len()), (n * n * 4, n * n * 4, n * n * 4));
            if pattern == Pattern3d::None {
                assert_eq!(b.base_color, [204, 204, 204, 255]);
                assert_eq!(b.normal, [128, 128, 255, 255]);
                continue;
            }
            // The step across the seam is like the steps inside.
            let step = |i: usize, j: usize| -> f64 {
                (0..n).map(|r| f64::from(b.base_color[(r * n + i) * 4].abs_diff(b.base_color[(r * n + j) * 4]))).sum::<f64>() / n as f64
            };
            let inside = (0..n - 1).map(|i| step(i, i + 1)).fold(0.0, f64::max);
            assert!(step(n - 1, 0) <= inside * 1.5 + 2.0, "{pattern:?}: seam {} inside {inside}", step(n - 1, 0));
            assert!(b.normal.chunks(4).all(|c| c[2] > 100), "{pattern:?}: normals point out");
        }
    }

    /// What is remembered between pixels, and stopping between rows, changes nothing.
    #[test]
    fn pattern_baking_in_steps_gives_the_samples() {
        for pattern in ALL {
            for pattern_size in [[0.2, 0.6], [1.3, 0.004], [30.0, 7.0]] {
                let m = Material3d { pattern_size, color: [0.6, 0.3, 0.9], color2: [0.02, 0.5, 0.1], ..material(pattern) };
                let whole = bake(&m, 61);
                let mut b = Baking::new(&m, 61);
                let mut steps = 0;
                while !b.rows(1 + steps % 3) {
                    steps += 1;
                    assert_eq!(b.progress().1, whole.height);
                }
                assert!(b.rows(5), "nothing more to do");
                assert_eq!(b.finish(), whole, "{pattern:?}");
                let (s, n) = (Sampler::new(&m), whole.width as usize);
                for (i, c) in whole.base_color.chunks(4).enumerate() {
                    let at = |k: usize, size: f64| (k as f64 + 0.5) * (size / n as f64);
                    let p = s.sample(at(i % n, whole.size[0]), at(i / n, whole.size[1]));
                    assert_eq!(c[..3], p.color.map(|c| byte(linear_to_srgb(c))), "{pattern:?} pixel {i}");
                    assert_eq!(whole.roughness_metallic[i * 4 + 1], byte(p.roughness));
                }
            }
        }
    }

    #[test]
    fn pattern_srgb_bytes_follow_the_curve() {
        for i in 0..=1_000_000u32 {
            let c = i as f32 / 1e6;
            let (a, b) = (CURVE.byte(c), byte(linear_to_srgb(c)));
            // Exactly between two bytes either is right.
            let edge = (linear_to_srgb(c) * 255.0 + 0.5).fract();
            assert!(a == b || a.abs_diff(b) == 1 && !(1e-3..=0.999).contains(&edge), "{c}: {a} {b}");
        }
        for c in [f32::NAN, f32::INFINITY, -1.0, 0.0, -0.0] {
            assert_eq!(CURVE.byte(c), 0, "{c}");
        }
        assert_eq!((CURVE.byte(1.0), CURVE.byte(7.0), CURVE.byte(f32::MIN_POSITIVE)), (255, 255, 0));
    }

    #[test]
    fn pattern_accepts_hostile_values() {
        for pattern in ALL {
            for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30, 1e-30] {
                let m = Material3d {
                    pattern,
                    pattern_size: [bad, bad],
                    color: [bad; 3],
                    color2: [bad; 3],
                    roughness: bad,
                    bump: bad,
                    opacity: bad,
                    metallic: bad,
                    ..Material3d::default()
                };
                for uv in [0.0, -1e12, 1e300, f64::NAN, f64::INFINITY] {
                    let s = sample(&m, uv, -uv);
                    assert!(s.color.iter().all(|c| (0.0..=1.0).contains(c)) && s.height.is_finite() && s.roughness.is_finite());
                }
                assert!(!bake(&m, 0).base_color.is_empty());
            }
        }
    }

    #[test]
    fn pattern_tiles_have_grout_and_planks_have_tones() {
        let m = Material3d { pattern_size: [0.3, 0.3], color: [0.9; 3], color2: [0.2; 3], ..material(Pattern3d::Tiles) };
        let (joint, face) = (sample(&m, 0.3, 0.15), sample(&m, 0.15, 0.15));
        assert!(joint.color[0] < 0.1 && face.color[0] > 0.6 && joint.height < face.height);
        let m = Material3d { pattern_size: [0.15, 1.2], color: [0.7, 0.5, 0.3], color2: [0.3, 0.2, 0.1], ..material(Pattern3d::WoodPlanks) };
        let mean = |col: i32| {
            (0..400).map(|i| sample(&m, f64::from(col) * 0.15 + 0.02 + f64::from(i % 11) * 0.01, f64::from(i) * 0.001 + 0.3).color[0]).sum::<f32>()
        };
        let tones: Vec<f32> = (0..8).map(mean).collect();
        let (lo, hi) = tones.iter().fold((f32::MAX, 0f32), |(l, h), t| (l.min(*t), h.max(*t)));
        assert!(hi > lo * 1.08, "{tones:?}");
    }
}
