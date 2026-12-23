//! Sun and daylight sky.
//!
//! The sky's colours come from integrating how air and haze scatter sunlight along each view
//! ray (once, into a table); its brightness is set so that a clear day has the balance of sun and
//! sky a photographer finds. With the sun below the horizon come the blue hour and the night. A
//! drawing whose sun is switched off has an overcast sky.

use bidcad_doc::Scene3d;
use bidcad_scene::pattern::det;

use crate::math::{Frame, V3, v3};

/// Sunlight on a surface facing the sun at noon, `sun_strength` 1, in watts per square metre.
/// The scale is the photographic one lamps are given in (a 40 W lamp lights a room), not that of
/// full solar radiation.
pub const SUN_IRRADIANCE: f32 = 4.5;
/// Light of the whole clear sky on level ground, `sky_strength` 1, sun high.
pub const SKY_IRRADIANCE: f32 = 1.1;
/// Angular radius of the sun.
const SUN_RADIUS: f32 = 0.004_65;
const ROWS: usize = 48;
const COLS: usize = 32;

/// Light from very far away in a small cone.
#[derive(Clone, Copy, Debug)]
pub struct Sun {
    /// Towards the sun.
    pub dir: V3,
    /// On a surface facing it.
    pub irradiance: V3,
    /// One minus the cosine of the angular radius.
    pub cone: f32,
}

impl Sun {
    pub fn new(dir: V3, irradiance: V3, radius: f32) -> Sun {
        let s = det::sincos_turn(radius.clamp(1e-4, 1.5) / std::f32::consts::TAU * 0.5).0;
        Sun { dir, irradiance, cone: 2.0 * s * s }
    }
    pub fn pdf(&self) -> f32 {
        1.0 / (std::f32::consts::TAU * self.cone)
    }
    /// Brightness of the disc.
    pub fn radiance(&self) -> V3 {
        // The mean cosine over the cone is 1 - cone / 2.
        self.irradiance * (self.pdf() / (1.0 - 0.5 * self.cone))
    }
    pub fn sees(&self, d: V3) -> bool {
        // |d - dir|^2 = 2 (1 - cos), exact for small angles.
        (d - self.dir).len2() <= 2.0 * self.cone
    }
    pub fn sample(&self, (u, v): (f32, f32)) -> V3 {
        let down = v * self.cone;
        let r = (down * (2.0 - down)).max(0.0).sqrt();
        let (s, c) = det::sincos_turn(u);
        Frame::new(self.dir).world(v3(r * c, r * s, 1.0 - down)).unit_or(self.dir)
    }
}

pub struct Sky {
    /// `None` when the light is the same everywhere (`uniform`).
    table: Option<Vec<V3>>,
    uniform: V3,
    /// Seen below the horizon where there is no ground.
    ground: V3,
    /// Horizontal direction of the sun.
    side: V3,
}

/// Direction towards the sun of the settings: x east when north is up.
pub fn sun_direction(s: &Scene3d) -> Option<V3> {
    let a = s.north - s.sun_azimuth;
    let (h, alt) = (a.is_finite() && s.sun_altitude.is_finite()).then_some((a, s.sun_altitude))?;
    let turn = |x: f64| det::sincos_turn((x / std::f64::consts::TAU).rem_euclid(1.0) as f32);
    let ((sa, ca), (sz, cz)) = (turn(h), turn(alt));
    Some(v3(ca * cz, sa * cz, sz))
}

fn strength(x: f64) -> f32 {
    if x.is_finite() { x.clamp(0.0, 1e6) as f32 } else { 0.0 }
}

const RAYLEIGH: V3 = v3(5.8e-6, 13.5e-6, 33.1e-6);
const OZONE: V3 = v3(0.65e-6, 1.88e-6, 0.085e-6);
const HAZE: f32 = 9e-6;
const EARTH: f32 = 6_360_000.0;
const TOP: f32 = 60_000.0;

/// Air and haze between a height and space along a direction `mu` above the horizon: column
/// lengths of each, metres at sea-level density.
fn column(height: f32, mu: f32) -> (f32, f32) {
    let r = EARTH + height;
    let far = distance_to_top(r, mu);
    let (mut air, mut haze) = (0.0, 0.0);
    const N: usize = 8;
    for i in 0..N {
        // Steps grow with the distance, where the air is thinner.
        let (a, b) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
        let (a, b) = (a * a * far, b * b * far);
        let t = 0.5 * (a + b);
        let h = ((r * r + t * t + 2.0 * r * t * mu).max(0.0).sqrt() - EARTH).max(0.0);
        air += det::exp(-h / 8000.0) * (b - a);
        haze += det::exp(-h / 1200.0) * (b - a);
    }
    (air, haze)
}

fn distance_to_top(r: f32, mu: f32) -> f32 {
    let top = EARTH + TOP;
    // (top - r)(top + r) keeps the precision that top^2 - r^2 would lose.
    let c = (top - r) * (top + r);
    let b = r * mu;
    c / (b + (b * b + c).max(0.0).sqrt()).max(1.0)
}

fn extinction(air: f32, haze: f32) -> V3 {
    ((RAYLEIGH + OZONE) * air + V3::splat(HAZE * 1.1 * haze)).map(|x| det::exp(-x))
}

/// Colour of sunlight at the ground for a sun at this sine of altitude, 1 at the zenith.
fn sunlight(mu: f32) -> V3 {
    let (a, h) = column(0.0, mu.max(0.0));
    let (a1, h1) = column(0.0, 1.0);
    let (t, top) = (extinction(a, h), extinction(a1, h1));
    v3(t.x / top.x, t.y / top.y, t.z / top.z)
}

fn scattered(view: V3, sun: V3) -> V3 {
    const N: usize = 16;
    let far = distance_to_top(EARTH, view.z);
    let cos = view.dot(sun);
    let phase_air = 0.0597 * (1.0 + cos * cos);
    let g = 0.74f32;
    let d = 1.0 + g * g - 2.0 * g * cos;
    let phase_haze = 0.119 * (1.0 - g * g) * (1.0 + cos * cos) / ((2.0 + g * g) * d * d.sqrt());
    let (mut sum, mut air, mut haze) = (V3::ZERO, 0.0, 0.0);
    for i in 0..N {
        let (a, b) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
        let (a, b) = (a * a * far, b * b * far);
        let (t, dt) = (0.5 * (a + b), b - a);
        let r = (EARTH * EARTH + t * t + 2.0 * EARTH * t * view.z).sqrt();
        let h = (r - EARTH).max(0.0);
        let (da, dh) = (det::exp(-h / 8000.0) * dt, det::exp(-h / 1200.0) * dt);
        let up = (EARTH * sun.z + t * cos) / r;
        let (sa, sh) = column(h, up.max(0.0));
        let light = extinction(sa + air + 0.5 * da, sh + haze + 0.5 * dh);
        sum += light * (RAYLEIGH * (da * phase_air) + V3::splat(HAZE * dh * phase_haze));
        // Light scattered more than once, the same from everywhere.
        let again = extinction(0.5 * (air + da), 0.5 * (haze + dh)) * (RAYLEIGH * da + V3::splat(HAZE * dh)) * 0.022;
        sum += again * (0.35 + 0.65 * sun.z.max(0.0));
        air += da;
        haze += dh;
    }
    sum
}

/// Turns the colours of a sunset into those after it. `below`: the sine of how far the sun is under
/// the horizon. What is left of the evening glows low on its side, everything else is blue.
fn blue_hour(table: &mut [V3], below: f32) {
    const ZENITH: V3 = v3(0.10, 0.19, 0.50);
    const HORIZON: V3 = v3(0.27, 0.34, 0.58);
    const GLOW: V3 = v3(1.05, 0.50, 0.24);
    // All of it when the sun is six degrees down.
    let t = (below / 0.105).min(1.0);
    let much = t * (2.0 - t);
    let mean = table.iter().map(|c| c.lum()).sum::<f32>() / table.len().max(1) as f32;
    let left = det::exp(-below * 9.0);
    for (i, row) in table.as_chunks_mut::<COLS>().0.iter_mut().enumerate() {
        let y = i as f32 / (ROWS - 1) as f32;
        for (j, c) in row.iter_mut().enumerate() {
            let away = j as f32 / (COLS - 1) as f32;
            let glow = left * (1.0 - away) * (1.0 - away) * det::exp(-7.0 * y * y);
            *c = c.lerp(HORIZON.lerp(ZENITH, y).lerp(GLOW, glow) * (mean / 0.25), much);
        }
    }
}

/// Cameras balance white between sun and sky, so neither is as coloured as measured.
fn calm(c: V3, keep: f32) -> V3 {
    V3::splat(c.lum()).lerp(c, keep)
}

/// The sun in this direction, of this strength; `None` below the horizon.
fn sun_at(dir: V3, strength: f32) -> Option<Sun> {
    let light = calm(sunlight(dir.z), 0.85) * (SUN_IRRADIANCE * strength);
    // Fades in as the disc clears the horizon.
    (dir.z > 0.0 && strength > 0.0).then(|| Sun::new(dir, light * (dir.z / 0.01).min(1.0), SUN_RADIUS))
}

impl Sky {
    pub fn uniform(light: V3) -> Sky {
        Sky { table: None, uniform: light, ground: light, side: v3(1.0, 0.0, 0.0) }
    }

    /// Sky and sun of a drawing. The sun is `None` at night or when it is switched off.
    pub fn daylight(s: &Scene3d) -> (Sky, Option<Sun>) {
        let (sky, sun) = (strength(s.sky_strength), strength(s.sun_strength));
        let dir = if s.sun { sun_direction(s) } else { None };
        let Some(dir) = dir else {
            let mut table = Vec::with_capacity(ROWS * COLS);
            for i in 0..ROWS {
                let y = i as f32 / (ROWS - 1) as f32;
                let l = (1.0 + 2.0 * y * y) * SKY_IRRADIANCE * sky * 0.75 * (3.0 / (7.0 * std::f32::consts::PI));
                table.extend([v3(0.95, 0.99, 1.06) * l; COLS]);
            }
            let ground = V3::splat(SKY_IRRADIANCE * sky * 0.07);
            return (Sky { table: Some(table), uniform: V3::ZERO, ground, side: v3(1.0, 0.0, 0.0) }, None);
        };
        // After sunset the sky passes from the colours of a sun on the horizon to those of the blue
        // hour, and quickly darkens.
        let low = dir.z.max(0.01);
        let flat = (1.0 - low * low).max(0.0).sqrt();
        let side = v3(dir.x, dir.y, 0.0).unit_or(v3(1.0, 0.0, 0.0));
        let (sun_x, sun_z) = (flat, low);
        let mut table = Vec::with_capacity(ROWS * COLS);
        for i in 0..ROWS {
            let y = i as f32 / (ROWS - 1) as f32;
            let z = (y * y).max(0.0015);
            let r = (1.0 - z * z).max(0.0).sqrt();
            for j in 0..COLS {
                let (s, c) = det::sincos_turn(j as f32 / (COLS - 1) as f32 * 0.5);
                table.push(scattered(v3(r * c, r * s, z), v3(sun_x, 0.0, sun_z)));
            }
        }
        if dir.z < 0.0 {
            blue_hour(&mut table, -dir.z);
        }
        let mut out = Sky { table: Some(table), uniform: V3::ZERO, ground: V3::ZERO, side };
        // Light on level ground, summed over the sky.
        let mut e = V3::ZERO;
        const N: usize = 32;
        for i in 0..N {
            let z = ((i as f32 + 0.5) / N as f32).sqrt();
            for j in 0..N {
                let (s, c) = det::sincos_turn((j as f32 + 0.5) / N as f32 * 0.5);
                let r = (1.0 - z * z).sqrt();
                let d = side * (r * c) + v3(-side.y, side.x, 0.0) * (r * s) + v3(0.0, 0.0, z);
                e += out.radiance(d) * (std::f32::consts::PI / (N * N) as f32);
            }
        }
        let dusk = if dir.z < 0.0 { det::exp(dir.z * 45.0).max(3e-4) } else { 1.0 };
        let want = SKY_IRRADIANCE * sky * (0.22 + 0.78 * low.sqrt()) * dusk;
        let k = want / e.lum().max(1e-12);
        if let Some(t) = &mut out.table {
            t.iter_mut().for_each(|c| *c = calm(*c * k, 0.72));
        }
        let sun = sun_at(dir, sun);
        let level = calm(e * k, 0.4) + sun.map_or(V3::ZERO, |s| s.irradiance * dir.z);
        out.ground = level * (0.25 * std::f32::consts::FRAC_1_PI);
        (out, sun)
    }

    pub fn radiance(&self, d: V3) -> V3 {
        let Some(t) = &self.table else { return self.uniform };
        let y = d.z.max(0.0).sqrt() * (ROWS - 1) as f32;
        let flat = v3(d.x, d.y, 0.0).unit_or(self.side);
        let x = det::acos(flat.dot(self.side)) * std::f32::consts::FRAC_1_PI * (COLS - 1) as f32;
        let (i, j) = ((y as usize).min(ROWS - 2), (x as usize).min(COLS - 2));
        let (fy, fx) = ((y - i as f32).clamp(0.0, 1.0), (x - j as f32).clamp(0.0, 1.0));
        let at = |i: usize, j: usize| t.get(i * COLS + j).copied().unwrap_or_default();
        let c = at(i, j).lerp(at(i, j + 1), fx).lerp(at(i + 1, j).lerp(at(i + 1, j + 1), fx), fy);
        if d.z >= 0.0 {
            return c;
        }
        let k = (-d.z * 14.0).min(1.0);
        c.lerp(self.ground, k * k * (3.0 - 2.0 * k))
    }
}

/// The sun and sky a picture of a drawing has, for views that want to look like it.
pub struct Daylight {
    sky: Sky,
    sun: Option<Sun>,
}

impl Daylight {
    /// Columns and rows of [`Daylight::table`].
    pub const SIZE: (u32, u32) = (COLS as u32, ROWS as u32);

    pub fn of(s: &Scene3d) -> Daylight {
        let (sky, sun) = Sky::daylight(s);
        Daylight { sky, sun }
    }

    /// The light of `s`, whose sun stands `t` of the way (0 to 1) from the height it has here to that in `to`: the
    /// colours of a sky take long to work out, and change little within a degree. The sun itself is exact.
    pub fn towards(&self, to: &Daylight, t: f32, s: &Scene3d) -> Daylight {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let (Some(a), Some(b), Some(dir)) = (&self.sky.table, &to.sky.table, sun_direction(s).filter(|_| s.sun)) else { return Daylight::of(s) };
        let sky = Sky {
            table: Some(a.iter().zip(b).map(|(a, b)| a.lerp(*b, t)).collect()),
            uniform: V3::ZERO,
            ground: self.sky.ground.lerp(to.sky.ground, t),
            side: v3(dir.x, dir.y, 0.0).unit_or(v3(1.0, 0.0, 0.0)),
        };
        Daylight { sky, sun: sun_at(dir, strength(s.sun_strength)) }
    }

    /// Light of the sky along rays that rise from the horizon: columns, rows and the colours, row
    /// by row. The row is the root of the ray's height (0 on the horizon, 1 straight up), the
    /// column how far it turns away from [`Daylight::side`] (0 towards it, 1 opposite).
    pub fn table(&self) -> Vec<[f32; 3]> {
        self.sky.table.iter().flatten().map(|c| <[f32; 3]>::from(*c)).collect()
    }

    /// Horizontal direction of the sun.
    pub fn side(&self) -> [f32; 2] {
        [self.sky.side.x, self.sky.side.y]
    }

    /// Light from a direction, the ground of the scene below the horizon.
    pub fn radiance(&self, d: [f32; 3]) -> [f32; 3] {
        self.sky.radiance(V3::from(d)).into()
    }

    /// The direction to the sun and its light on a surface that faces it.
    pub fn sun(&self) -> Option<([f32; 3], [f32; 3])> {
        self.sun.map(|s| (s.dir.into(), s.irradiance.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sky_between_two_is_as_good_as_its_own() {
        let of = |altitude: f64| Scene3d { sun_altitude: altitude, sun_azimuth: 4.0, ..Scene3d::default() };
        for low in [-0.06, 0.0, 0.05, 0.3, 0.9] {
            let s = of(low + 0.004);
            // The sun of the two that are known stands elsewhere.
            let at = |a: f64| Daylight::of(&Scene3d { sun_azimuth: 1.0, ..of(a) });
            let (near, own) = (at(low).towards(&at(low + 0.008), 0.5, &s), Daylight::of(&s));
            assert_eq!((near.side(), near.sun()), (own.side(), own.sun()));
            let off = near.table().iter().flatten().zip(own.table().iter().flatten()).map(|(a, b)| (a - b).abs() / (b + 0.01)).fold(0f32, f32::max);
            assert!(off < 0.04, "{low}: {off}");
        }
        // Without a sun nothing is between.
        let night = Scene3d { sun: false, ..Scene3d::default() };
        assert_eq!(Daylight::of(&of(0.3)).towards(&Daylight::of(&of(0.4)), f32::NAN, &night).table(), Daylight::of(&night).table());
    }

    #[test]
    fn the_table_for_views_is_the_sky_of_the_picture() {
        let light = Daylight::of(&Scene3d::default());
        let ((w, h), t) = (Daylight::SIZE, light.table());
        assert_eq!(t.len(), (w * h) as usize);
        let [x, y] = light.side();
        let (dir, power) = light.sun().unwrap();
        assert!(dir[0] * x + dir[1] * y > 0.0 && power[0] > 1.0);
        // Straight up, and on the horizon towards the sun.
        for (d, at) in [([0.0, 0.0, 1.0], (h - 1) * w), ([x, y, 0.0], 0)] {
            let (a, b) = (light.radiance(d), t[at as usize]);
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02 * b), "{a:?} {b:?}");
        }
    }

    #[test]
    fn sun_follows_the_compass() {
        let s = |az: f64, alt: f64, north: f64| {
            let set = Scene3d { sun_azimuth: az.to_radians(), sun_altitude: alt.to_radians(), north: north.to_radians(), ..Scene3d::default() };
            sun_direction(&set).unwrap()
        };
        let near = |a: V3, b: V3| (a - b).len() < 1e-4;
        assert!(near(s(90.0, 0.0, 90.0), v3(1.0, 0.0, 0.0)), "east");
        assert!(near(s(180.0, 0.0, 90.0), v3(0.0, -1.0, 0.0)), "south");
        assert!(near(s(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)), "north along +X");
        assert!(near(s(123.0, 90.0, 90.0), v3(0.0, 0.0, 1.0)), "zenith");
        assert!(sun_direction(&Scene3d { north: f64::NAN, ..Scene3d::default() }).is_none());
    }

    #[test]
    fn sky_is_blue_by_day_and_warm_near_a_low_sun() {
        let (sky, sun) = Sky::daylight(&Scene3d::default());
        let up = sky.radiance(v3(0.0, 0.0, 1.0));
        assert!(up.z > up.x * 1.3, "{up:?}");
        let noon = sun.unwrap().irradiance;
        assert!(noon.x >= noon.z && noon.z > 0.6 * noon.x, "{noon:?}");
        let low = Scene3d { sun_altitude: 4f64.to_radians(), ..Scene3d::default() };
        let (_, sun) = Sky::daylight(&low);
        let c = sun.unwrap().irradiance;
        assert!(c.x > 1.8 * c.z && c.lum() < 0.6 * noon.lum(), "{c:?}");
        let night = Scene3d { sun_altitude: -0.4, ..Scene3d::default() };
        let (sky, sun) = Sky::daylight(&night);
        assert!(sun.is_none() && sky.radiance(v3(0.0, 0.0, 1.0)).lum() < 0.01 * up.lum());
    }

    #[test]
    fn after_sunset_the_sky_is_blue_with_a_glow_where_the_sun_went() {
        let at = |altitude: f64| Sky::daylight(&Scene3d { sun_altitude: altitude.to_radians(), ..Scene3d::default() });
        let mut last = f32::MAX;
        for altitude in [2.0, 0.0, -1.0, -3.0, -6.0, -10.0] {
            let (sky, _) = at(altitude);
            let l = sky.radiance(v3(0.0, 0.0, 1.0)).lum();
            assert!(l < last, "darker and darker: {altitude} {l} {last}");
            last = l;
        }
        let (sky, sun) = at(-4.0);
        let up = sky.radiance(v3(0.0, 0.0, 1.0));
        assert!(sun.is_none() && up.z > 1.8 * up.x, "{up:?}");
        let (west, east) = (sky.radiance(sky.side), sky.radiance(-sky.side));
        assert!(west.x > west.z && east.z > east.x, "{west:?} {east:?}");
        // Switched off is something else: a grey day.
        let (off, _) = Sky::daylight(&Scene3d { sun: false, ..Scene3d::default() });
        assert!(off.radiance(v3(0.0, 0.0, 1.0)).lum() > 20.0 * up.lum());
    }
}
