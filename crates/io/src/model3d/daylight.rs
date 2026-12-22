//! The daylight of a scene for other renderers: the same sun and sky as the pictures BidCad makes
//! itself (`bidcad-raytrace`, `sky.rs`), in the same units. The sky's colours come from
//! integrating how air and haze scatter sunlight along each view ray; its brightness gives a clear
//! day the balance of sun and sky a photographer finds.

use bidcad_doc::Scene3d;
use bidcad_geom::Vec3;

use super::sun_direction;

/// Sunlight on a surface facing a high sun, W/m², in the scale lamps of a scene are given in.
/// Much less than the real sun, as renderers expect: a sunlit room and its lamps are both visible
/// at one exposure.
pub const SUN: f64 = 4.5;
/// Light of the whole clear sky on level ground.
const SKY: f64 = 1.1;
/// Share of their light that lamps keep under a bright sky, and the radiance from which on a sky
/// is bright.
const LAMPS_BY_DAY: f64 = 0.4;
const DAY_SKY: f64 = 0.12;
/// Rows of the table from the horizon (the square root of the height), columns from the sun's
/// side to the opposite one.
pub(super) const ROWS: usize = 48;
pub(super) const COLUMNS: usize = 32;

const RAYLEIGH: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const OZONE: Vec3 = Vec3::new(0.65e-6, 1.88e-6, 0.085e-6);
const HAZE: f64 = 9e-6;
const EARTH: f64 = 6_360_000.0;
const TOP: f64 = 60_000.0;

/// Light by direction and the sun of a scene.
pub(super) struct Daylight {
    /// Brightness of the sky, W/m² per steradian, row by row.
    pub sky: Vec<[f64; 3]>,
    /// Seen below the horizon where there is no ground.
    pub ground: [f64; 3],
    /// On a surface facing the sun, linear RGB in W/m²; `None` at night or with the sun off.
    pub sun: Option<[f64; 3]>,
    /// The share of their watts that lamps have.
    pub lamps: f64,
}

fn luminance(c: Vec3) -> f64 {
    0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
}

/// A colour with part of its strength: cameras balance white between sun and sky.
fn calm(c: Vec3, keep: f64) -> Vec3 {
    let l = luminance(c);
    Vec3::new(l, l, l) * (1.0 - keep) + c * keep
}

fn times(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

fn grey(v: f64) -> Vec3 {
    Vec3::new(v, v, v)
}

/// Air and haze from a height to space along a direction `mu` above the horizon: metres of each
/// at sea-level density.
fn column(height: f64, mu: f64) -> (f64, f64) {
    const N: u32 = 8;
    let r = EARTH + height;
    let far = distance_to_top(r, mu);
    let (mut air, mut haze) = (0.0, 0.0);
    for i in 0..N {
        let (t, dt) = step(i, N, far);
        let h = ((r * r + t * t + 2.0 * r * t * mu).max(0.0).sqrt() - EARTH).max(0.0);
        air += (-h / 8000.0).exp() * dt;
        haze += (-h / 1200.0).exp() * dt;
    }
    (air, haze)
}

/// Middle and length of a step along a ray; they grow with the distance, where the air is thinner.
fn step(i: u32, n: u32, far: f64) -> (f64, f64) {
    let (a, b) = (f64::from(i) / f64::from(n), f64::from(i + 1) / f64::from(n));
    let (a, b) = (a * a * far, b * b * far);
    (0.5 * (a + b), b - a)
}

fn distance_to_top(r: f64, mu: f64) -> f64 {
    let top = EARTH + TOP;
    let c = (top - r) * (top + r);
    let b = r * mu;
    c / (b + (b * b + c).max(0.0).sqrt()).max(1.0)
}

fn left_over(air: f64, haze: f64) -> Vec3 {
    let e = (RAYLEIGH + OZONE) * air + grey(HAZE * 1.1 * haze);
    Vec3::new((-e.x).exp(), (-e.y).exp(), (-e.z).exp())
}

/// Colour of sunlight at the ground for the sine of the sun's height, white at the zenith.
fn sunlight(mu: f64) -> Vec3 {
    let (a, h) = column(0.0, mu.max(0.0));
    let (a1, h1) = column(0.0, 1.0);
    let (t, top) = (left_over(a, h), left_over(a1, h1));
    Vec3::new(t.x / top.x, t.y / top.y, t.z / top.z)
}

fn scattered(view: Vec3, sun: Vec3) -> Vec3 {
    const N: u32 = 16;
    let far = distance_to_top(EARTH, view.z);
    let cos = view.dot(sun);
    let phase_air = 0.0597 * (1.0 + cos * cos);
    let g = 0.74f64;
    let d = 1.0 + g * g - 2.0 * g * cos;
    let phase_haze = 0.119 * (1.0 - g * g) * (1.0 + cos * cos) / ((2.0 + g * g) * d * d.sqrt());
    let (mut sum, mut air, mut haze) = (Vec3::ZERO, 0.0, 0.0);
    for i in 0..N {
        let (t, dt) = step(i, N, far);
        let r = (EARTH * EARTH + t * t + 2.0 * EARTH * t * view.z).sqrt();
        let h = (r - EARTH).max(0.0);
        let (da, dh) = ((-h / 8000.0).exp() * dt, (-h / 1200.0).exp() * dt);
        let up = (EARTH * sun.z + t * cos) / r;
        let (sa, sh) = column(h, up.max(0.0));
        let light = left_over(sa + air + 0.5 * da, sh + haze + 0.5 * dh);
        sum = sum + times(light, RAYLEIGH * (da * phase_air) + grey(HAZE * dh * phase_haze));
        // Light scattered more than once, the same from everywhere.
        let again = times(left_over(0.5 * (air + da), 0.5 * (haze + dh)), RAYLEIGH * da + grey(HAZE * dh)) * 0.022;
        sum = sum + again * (0.35 + 0.65 * sun.z.max(0.0));
        air += da;
        haze += dh;
    }
    sum
}

fn array(c: Vec3) -> [f64; 3] {
    [c.x, c.y, c.z].map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 })
}

/// The share of their watts that lamps have under this sky, as a photographer dims them by day.
fn lamps(sky: &[[f64; 3]]) -> f64 {
    // Three fifths of the way up.
    let row = (0.6f64.sqrt() * (ROWS - 1) as f64).round() as usize;
    let around: Vec<f64> = sky.iter().skip(row * COLUMNS).take(COLUMNS).map(|c| luminance(Vec3::new(c[0], c[1], c[2]))).collect();
    let level = around.iter().sum::<f64>() / around.len().max(1) as f64;
    1.0 - (1.0 - LAMPS_BY_DAY) * (level / DAY_SKY).clamp(0.0, 1.0)
}

/// Sky and sun of a drawing.
pub(super) fn daylight(s: &Scene3d) -> Daylight {
    let strength = |v: f64| if v.is_finite() { v.clamp(0.0, 1e6) } else { 0.0 };
    let (sky, power) = (strength(s.sky_strength), strength(s.sun_strength));
    let known = s.sun && (s.north - s.sun_azimuth).is_finite() && s.sun_altitude.is_finite();
    if !known {
        // Overcast: three times as bright overhead as at the horizon.
        let row = |i: usize| {
            let y = i as f64 / (ROWS - 1) as f64;
            Vec3::new(0.95, 0.99, 1.06) * ((1.0 + 2.0 * y * y) * SKY * sky * 0.75 * (3.0 / (7.0 * std::f64::consts::PI)))
        };
        let table: Vec<[f64; 3]> = (0..ROWS * COLUMNS).map(|i| array(row(i / COLUMNS))).collect();
        return Daylight { lamps: lamps(&table), sky: table, ground: [SKY * sky * 0.07; 3], sun: None };
    }
    let height = sun_direction(s).z;
    // After sunset the sky keeps the colours of a sun on the horizon and quickly darkens.
    let low = height.max(0.01);
    let sun = Vec3::new((1.0 - low * low).max(0.0).sqrt(), 0.0, low);
    let mut table: Vec<Vec3> = Vec::with_capacity(ROWS * COLUMNS);
    let mut level = Vec3::ZERO;
    for i in 0..ROWS {
        let y = i as f64 / (ROWS - 1) as f64;
        let z = (y * y).max(0.0015);
        let r = (1.0 - z * z).max(0.0).sqrt();
        for j in 0..COLUMNS {
            let (sin, cos) = (j as f64 / (COLUMNS - 1) as f64 * std::f64::consts::PI).sin_cos();
            let c = scattered(Vec3::new(r * cos, r * sin, z), sun);
            // Light on level ground: half the sky by symmetry, dz = 2 y dy, trapezoids.
            let edge = |k: usize, n: usize| if k == 0 || k + 1 == n { 0.5 } else { 1.0 };
            let solid = 2.0 * y / (ROWS - 1) as f64 * std::f64::consts::PI / (COLUMNS - 1) as f64;
            level = level + c * (2.0 * z * solid * edge(i, ROWS) * edge(j, COLUMNS));
            table.push(c);
        }
    }
    let dusk = if height < 0.0 { (height * 45.0).exp().max(3e-4) } else { 1.0 };
    let k = SKY * sky * (0.22 + 0.78 * low.sqrt()) * dusk / luminance(level).max(1e-12);
    let light = (height > 0.0 && power > 0.0).then(|| calm(sunlight(height), 0.85) * (SUN * power * (height / 0.01).min(1.0)));
    let around = calm(level * k, 0.4) + light.map_or(Vec3::ZERO, |l| l * height);
    let sky: Vec<[f64; 3]> = table.into_iter().map(|c| array(calm(c * k, 0.72))).collect();
    Daylight { lamps: lamps(&sky), sky, ground: array(around * (0.25 / std::f64::consts::PI)), sun: light.map(array) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The light of a table on level ground.
    fn on_ground(d: &Daylight) -> f64 {
        let n = 200;
        let mut sum = 0.0;
        for i in 0..n {
            let z = ((i as f64 + 0.5) / n as f64).sqrt();
            let row = (z.sqrt() * (ROWS - 1) as f64).round() as usize;
            for j in 0..COLUMNS {
                let [x, y, z] = d.sky[row * COLUMNS + j];
                sum += luminance(Vec3::new(x, y, z)) * std::f64::consts::PI / (n * COLUMNS) as f64;
            }
        }
        sum
    }

    #[test]
    fn a_clear_day_has_the_light_of_the_renderer() {
        let s = Scene3d::default();
        let d = daylight(&s);
        let want = SKY * (0.22 + 0.78 * s.sun_altitude.sin().sqrt());
        assert!((on_ground(&d) / want - 1.0).abs() < 0.04, "{} {want}", on_ground(&d));
        let up = d.sky[(ROWS - 1) * COLUMNS];
        assert!(up[2] > up[0] * 1.3, "a blue sky: {up:?}");
        assert!((d.lamps - LAMPS_BY_DAY).abs() < 1e-9, "lamps by day: {}", d.lamps);
        let sun = d.sun.unwrap();
        assert!(sun[0] >= sun[2] && sun[2] > 0.6 * sun[0] && sun[1] > 3.0 && sun[1] < 4.6, "{sun:?}");
    }

    #[test]
    fn nights_and_strange_settings_have_no_sun() {
        for s in [
            Scene3d { sun: false, ..Scene3d::default() },
            Scene3d { sun_altitude: -0.4, ..Scene3d::default() },
            Scene3d { sun_altitude: f64::NAN, sky_strength: f64::NAN, ..Scene3d::default() },
            Scene3d { sun_strength: f64::INFINITY, sky_strength: -4.0, ..Scene3d::default() },
        ] {
            let d = daylight(&s);
            assert!(d.sun.is_none());
            assert!((LAMPS_BY_DAY..=1.0).contains(&d.lamps));
            assert!(d.sky.len() == ROWS * COLUMNS && d.sky.iter().flatten().chain(&d.ground).all(|v| v.is_finite() && *v >= 0.0));
        }
        let night = daylight(&Scene3d { sun_altitude: -0.4, ..Scene3d::default() });
        assert!(night.lamps > 0.99, "lamps at night: {}", night.lamps);
        let overcast = daylight(&Scene3d { sun: false, ..Scene3d::default() });
        assert!((on_ground(&overcast) / (SKY * 0.75) - 1.0).abs() < 0.04, "{}", on_ground(&overcast));
    }
}
