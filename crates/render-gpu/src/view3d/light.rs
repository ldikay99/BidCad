//! The light of a scene, the way the path tracer has it (`bidcad_raytrace`): its sky as a small
//! image, what falls on surfaces that face each way, the light of the rooms, and how bright the
//! picture of a place in the open and of a room is made.
//!
//! Everything is on the scale of the tracer divided by pi: a white surface shows the number itself.

use bidcad_engine::doc::{LightKind, Scene3d};
use bidcad_engine::geom::Vec2;
use bidcad_raytrace::{Daylight, LAMPS_BY_DAY};
use bidcad_scene::Scene;

/// Light in the open at which the exposure of the picture needs no correction.
const DAY: f32 = 1.3;
/// The exposure of a sunny day in the open: what the automatic one of the pictures comes to for a house on a lawn.
const OPEN: f32 = 0.85;
/// Share of the light outside that daylight brings to an average place in a room.
const THROUGH_WINDOWS: f32 = 0.12;
/// The light a room with one watt of lamps per square metre has.
const PER_WATT: f32 = 0.13;
/// The light in a room that needs no correction, and the exposure it gets (as `tonemap::for_a_room`).
const LAMPLIGHT: f32 = 0.4;
const ROOM: f32 = 0.76 / LAMPLIGHT;

pub(super) struct Light {
    /// Columns, rows and half floats, four per pixel ([`Daylight::table`]).
    pub sky: (u32, u32, Vec<u8>),
    /// On a surface facing east, west, north, south, up and down.
    pub around: [[f32; 3]; 6],
    /// Horizontal direction of the sun.
    pub side: [f32; 2],
    /// Seen below the horizon.
    pub ground: [f32; 3],
    /// On a surface facing the sun of the settings.
    pub sun: Option<[f32; 3]>,
    /// In rooms.
    pub room: [f32; 3],
    /// Exposure for a place in the open, and for a room.
    pub outside: f32,
    pub inside: f32,
}

fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// A number as a half float; not a number becomes zero.
fn half(v: f32) -> u16 {
    let v = if v.is_nan() { 0.0 } else { v.clamp(-65504.0, 65504.0) };
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 112;
    if e <= 0 {
        // Smaller than the smallest normal half: a multiple of 2^-24.
        return sign | (v.abs() * 16_777_216.0).round() as u16;
    }
    sign | ((((e as u32) << 10) | ((b >> 13) & 0x3ff)) + ((b >> 12) & 1)).min(0x7bff) as u16
}

/// Skies worked out for heights of the sun, a step from each other, for a sun that moves.
#[derive(Default)]
pub(super) struct Skies(Vec<(i64, Daylight)>);

impl Skies {
    /// Between two skies the colours change evenly.
    const STEP: f64 = 0.5 * std::f64::consts::PI / 180.0;

    /// The light of a scene; what it needs again and again is kept.
    pub fn light(&mut self, scene: &Scene) -> Light {
        let s = &scene.settings;
        let at = s.sun_altitude / Self::STEP;
        if !s.sun || !at.is_finite() || at.abs() > 1e4 {
            return Light::of(scene);
        }
        let low = at.floor() as i64;
        for k in [low, low + 1] {
            if self.0.iter().all(|d| d.0 != k) {
                if self.0.len() > 3 {
                    self.0.remove(0);
                }
                self.0.push((k, Daylight::of(&Scene3d { sun_altitude: k as f64 * Self::STEP, ..s.clone() })));
            }
        }
        let of = |k: i64| self.0.iter().find(|d| d.0 == k).map(|d| &d.1);
        match (of(low), of(low + 1)) {
            (Some(a), Some(b)) => Light::with(scene, &a.towards(b, (at - low as f64) as f32, s)),
            _ => Light::of(scene),
        }
    }
}

/// Mean light of the lamps in the rooms they stand in.
fn lamps(scene: &Scene) -> [f32; 3] {
    let (mut sum, mut lo, mut hi) = ([0f64; 3], Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for l in scene.lights.iter().filter(|l| l.kind != LightKind::Sun && l.power.is_finite() && l.power > 0.0) {
        let m = &l.transform.m;
        let p = Vec2::new(m[0][3], m[1][3]);
        if !p.is_finite() {
            continue;
        }
        (lo, hi) = (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)));
        for (s, c) in sum.iter_mut().zip(l.color) {
            *s += l.power.min(1e5) * f64::from(if c.is_finite() { c.clamp(0.0, 1.0) } else { 1.0 });
        }
    }
    // Lamps light the rooms around them too: two metres on every side.
    let area = (hi.x - lo.x + 4.0).max(4.0) * (hi.y - lo.y + 4.0).max(4.0);
    let c = sum.map(|s| (s / area) as f32 * PER_WATT);
    let k = 1.0 / (1.0 + lum(c) / 0.8);
    // The eye takes back half of their colour.
    c.map(|v| (0.5 * v + 0.5 * lum(c)) * k)
}

impl Light {
    pub fn of(scene: &Scene) -> Light {
        Light::with(scene, &Daylight::of(&scene.settings))
    }

    /// The light of a scene whose sun and sky are known.
    pub fn with(scene: &Scene, day: &Daylight) -> Light {
        const PI: f32 = std::f32::consts::PI;
        let ((w, h), colors) = (Daylight::SIZE, day.table());
        let sky = colors.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).flat_map(|v| half(v).to_le_bytes()).collect();
        // Light on the six sides of a cube. (A plane through them would take the glow of an evening away on the far side.)
        const N: usize = 14;
        // `turn`: a direction around x as one around another axis.
        let on = |turn: fn([f32; 3]) -> [f32; 3], sign: f32| {
            let mut e = [0f32; 3];
            for i in 0..N {
                for j in 0..N {
                    let (z, t) = (((i as f32 + 0.5) / N as f32).sqrt(), (j as f32 + 0.5) / N as f32 * 2.0 * PI);
                    let r = (1.0 - z * z).sqrt();
                    for (e, c) in e.iter_mut().zip(day.radiance(turn([z * sign, r * t.cos(), r * t.sin()]))) {
                        *e += c / (N * N) as f32;
                    }
                }
            }
            e
        };
        let (x, y, z): (fn([f32; 3]) -> _, fn([f32; 3]) -> _, fn([f32; 3]) -> _) = (|d| d, |[a, b, c]| [c, a, b], |[a, b, c]| [b, c, a]);
        let up = on(z, 1.0);
        let around = [on(x, 1.0), on(x, -1.0), on(y, 1.0), on(y, -1.0), up, on(z, -1.0)];
        let sun = day.sun();
        let level = lum(up) + sun.map_or(0.0, |(d, e)| lum(e) * d[2].max(0.0) / PI);
        let bright = (level / 0.3).clamp(0.0, 1.0);
        let dim = 1.0 + (LAMPS_BY_DAY - 1.0) * bright;
        let lamp = lamps(scene);
        let mut room = [1.02f32, 0.99, 0.95].map(|warm| warm * level * THROUGH_WINDOWS);
        room.iter_mut().zip(lamp).for_each(|(r, l)| *r += l * dim);
        let fix = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { hi };
        Light {
            sky: (w, h, sky),
            around,
            side: day.side(),
            ground: day.radiance([0.0, 0.0, -1.0]),
            sun: sun.map(|s| s.1.map(|v| v / PI)),
            room,
            outside: OPEN * fix((DAY / level).powf(0.58), 1.0, 11.0),
            inside: ROOM * fix((LAMPLIGHT / lum(room)).powf(0.88), 0.2, 20.0),
        }
    }

    /// For an eye that is used to rooms by `k` (0 in the open, 1 in a room): the exposure, and what
    /// it is multiplied by in rooms and in the open. Windows keep some of both: a sunny garden
    /// is not white, a lit room at night not either.
    pub fn exposure(&self, k: f32) -> [f32; 3] {
        let e = self.outside.powf(1.0 - k) * self.inside.powf(k);
        [e, (self.inside / e).powf(0.4), (self.outside / e).powf(0.5)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(altitude: f64) -> Light {
        Light::of(&Scene { settings: Scene3d { sun_altitude: altitude, ..Scene3d::default() }, ..Scene::default() })
    }

    #[test]
    fn half_floats() {
        for (v, h) in [(0.0, 0), (1.0, 0x3c00), (-2.0, 0xc000), (0.5, 0x3800), (65504.0, 0x7bff), (1e9, 0x7bff), (f32::NAN, 0), (2f32.powi(-24), 1)] {
            assert_eq!(half(v), h, "{v}");
        }
        assert_eq!(half(0.1), 0x2e66);
    }

    #[test]
    fn a_day_is_blue_above_and_an_evening_is_darker_but_seen() {
        let (day, evening, night) = (of(0.8), of(0.03), of(-0.5));
        let up = |l: &Light| l.around[4];
        assert!(up(&day)[2] > up(&day)[0] && day.sun.is_some() && night.sun.is_none());
        assert_eq!(day.sky.2.len(), (day.sky.0 * day.sky.1 * 8) as usize);
        assert!((day.outside - OPEN).abs() < 0.2, "{}", day.outside);
        // A white terrace on the picture.
        let white = |l: &Light| lum(up(l)) * l.outside;
        assert!(evening.outside > 1.5 * day.outside && white(&evening) > 0.1 && white(&night) < white(&evening), "{}", white(&evening));
        for l in [day, evening, night] {
            let all = l.around.iter().flatten().chain(&l.room).chain(&l.ground);
            assert!(all.copied().all(f32::is_finite) && l.inside.is_finite());
            for k in [0.0, 0.4, 1.0] {
                assert!(l.exposure(k).iter().all(|e| e.is_finite() && *e > 0.0));
            }
        }
    }

    #[test]
    fn broken_settings_give_light_all_the_same() {
        let bad =
            Scene3d { sun_altitude: f64::NAN, sun_strength: f64::INFINITY, sky_strength: f64::NAN, north: f64::NEG_INFINITY, ..Scene3d::default() };
        let l = Light::of(&Scene { settings: bad, ..Scene::default() });
        assert!(l.exposure(0.5).iter().chain(&l.room).chain(l.around.iter().flatten()).all(|v| v.is_finite()));
    }
}
