//! From light to a picture: exposure and a filmic curve.
//!
//! **Automatic exposure** measures the picture's log-average brightness without its darkest and
//! brightest parts (a window or a lamp must not darken the room around it) and brings it to a
//! mid tone. Very dark scenes are lifted less than they would need, so a night stays a night.
//! With it a sunlit house and a room lit by lamps both come out right; the exposure in stops of
//! the scene and the factor of the camera are applied on top.
//!
//! In a **room** the light on things is measured instead of their brightness, and what is seen
//! through the windows is left out.
//!
//! **Fixed exposure** multiplies light by [`FIXED`] and the same corrections: comparable pictures
//! of one scene, bright for sunlit exteriors at 0 stops.
//!
//! The curve keeps mid tones as they are, bends only the brightest third, and works on the
//! strongest channel so that colours keep their hue; far beyond white they fade to white as film
//! does.

use bidcad_scene::pattern::{det, linear_to_srgb};

use crate::math::V3;

/// What is measured of a pixel: its light, what it is of (`None` for the sky), and how much of it looks out of
/// a window. Where that is known for none, the bright parts are taken for it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Seen {
    pub light: V3,
    pub surface: Option<V3>,
    pub outside: f32,
}

/// Brightness the measured average is brought to.
const KEY: f32 = 0.34;
/// How bright a white wall in the average light of a room becomes, before the curve.
const ROOM: f32 = 0.76;
/// The light in a room that needs no correction.
const LAMPLIGHT: f32 = 0.4;
/// Linear multiplier of a fixed exposure at 0 stops: white in full sun is just below white.
pub const FIXED: f32 = 0.62;
/// How strongly brightness differences between scenes are evened out; 1 would make night day.
const ADAPT: f32 = 0.88;
/// Average brightness that needs no correction.
const NORMAL: f32 = 0.5;
/// Where the curve starts to bend, and the light that becomes pure white.
const BEND: f32 = 0.70;
const WHITE: f32 = 9.0;

/// Multiplier for `light` measured from the picture itself.
pub(crate) fn automatic(light: &[V3]) -> f32 {
    let mut l: Vec<f32> = light.iter().map(|c| c.lum()).filter(|l| l.is_finite() && *l > 0.0).collect();
    if l.is_empty() {
        return FIXED;
    }
    l.sort_unstable_by(f32::total_cmp);
    let (a, b) = (l.len() / 10, l.len() - l.len() / 8);
    let mid = l.get(a..b.max(a + 1)).unwrap_or(&l);
    let sum: f64 = mid.iter().map(|x| f64::from(det::ln(x.max(1e-7)))).sum();
    let mean = det::exp((sum / mid.len() as f64) as f32);
    (KEY / NORMAL) * det::pow(NORMAL / mean, ADAPT)
}

/// Multiplier for the picture of a room, as a light meter held into the room finds it: from the
/// light on things and not from how bright they are, so that a white room is white and a dark one
/// dark. `light`: the corrected one of the pixels `seen`. `None` when there is little to
/// measure.
pub(crate) fn for_a_room(light: &[V3], seen: &[Seen]) -> Option<f32> {
    let mut l: Vec<f32> = light
        .iter()
        .zip(seen)
        .filter(|(_, p)| p.outside < 0.5)
        // (Dark surfaces show reflections rather than the light on them.)
        .filter_map(|(c, p)| p.surface.filter(|s| s.lum() > 0.08).map(|s| c.lum() / s.lum()))
        .filter(|l| l.is_finite() && *l > 0.0)
        .collect();
    if l.len() * 20 < light.len() {
        return None;
    }
    l.sort_unstable_by(f32::total_cmp);
    let mid = l.get(l.len() / 10..l.len() - l.len() / 8)?;
    let mean = det::exp((mid.iter().map(|x| f64::from(det::ln(x.max(1e-7)))).sum::<f64>() / mid.len().max(1) as f64) as f32);
    Some((ROOM / LAMPLIGHT) * det::pow(LAMPLIGHT / mean, ADAPT))
}

/// The film: light times `exposure` as a linear colour from 0 to 1.
pub(crate) fn film(c: V3, exposure: f32) -> V3 {
    let c = c.map(|x| if x.is_finite() { (x * exposure).max(0.0) } else { 0.0 });
    let peak = c.max_part();
    if peak <= 0.0 {
        return V3::ZERO;
    }
    let bend = |x: f32| {
        if x <= BEND {
            return x;
        }
        let r = 1.0 - BEND;
        let (t, w) = ((x - BEND) / r, (WHITE - BEND) / r);
        (BEND + r * t * (1.0 + t / (w * w)) / (1.0 + t)).min(1.0)
    };
    let top = bend(peak);
    let c = c * (top / peak);
    // Over-bright colours lose their colour gradually.
    let over = (peak - top).max(0.0);
    let fade = 1.0 - 1.0 / (1.0 + 0.30 * over);
    c.lerp(V3::splat(top), fade)
}

pub(crate) fn curve(c: V3, exposure: f32) -> [u8; 4] {
    let [r, g, b] = <[f32; 3]>::from(film(c, exposure)).map(|x| (linear_to_srgb(x) * 255.0 + 0.5) as u8);
    [r, g, b, 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whites_stay_white_and_wood_keeps_its_hue() {
        let at = |c: V3| curve(c, 1.0);
        assert_eq!(at(V3::ZERO), [0, 0, 0, 255]);
        let wall = at(V3::splat(0.85));
        assert!(wall[0] >= 228 && wall[0] == wall[2], "{wall:?}");
        assert_eq!(at(V3::splat(20.0)), [255, 255, 255, 255]);
        let wood = at(V3::from([0.5, 0.25, 0.1]));
        assert!(wood[0] > wood[1] + 40 && wood[1] > wood[2] + 40, "{wood:?}");
        let mut last = 0;
        for i in 0..400 {
            let v = at(V3::splat(i as f32 * 0.03))[0];
            assert!(v >= last);
            last = v;
        }
        let _ = (at(V3::splat(f32::NAN)), at(V3::splat(f32::INFINITY)));
    }

    #[test]
    fn exposure_ignores_windows_and_keeps_nights_dark() {
        let mut room = vec![V3::splat(0.1); 900];
        let plain = automatic(&room);
        room.extend([V3::splat(50.0); 100]);
        assert!((automatic(&room) / plain - 1.0).abs() < 0.05);
        let night = automatic(&[V3::splat(0.001); 100]) * 0.001;
        assert!(night < automatic(&[V3::splat(0.5); 100]) * 0.5 * 0.7);
        assert!(automatic(&[]).is_finite());
    }

    #[test]
    fn a_white_room_is_white_and_a_dark_one_dark() {
        let of = |surface, outside| Seen { surface, outside, ..Seen::default() };
        let room = |own: f32| {
            let mut light = vec![V3::splat(own * 0.3); 700];
            // A window.
            light.extend([V3::splat(6.0); 300]);
            let seen: Vec<Seen> = (0..1000).map(|i| of(Some(V3::splat(own)), if i < 700 { 0.0 } else { 1.0 })).collect();
            let k = for_a_room(&light, &seen).unwrap();
            curve(light[0], k)[0]
        };
        assert!((195..=235).contains(&room(0.8)), "{}", room(0.8));
        assert!(room(0.2) < 135 && room(0.2) > 80, "{}", room(0.2));
        assert!(for_a_room(&[V3::ONE; 100], &[of(None, 0.0); 100]).is_none() && for_a_room(&[], &[]).is_none_or(f32::is_finite));
        assert!(for_a_room(&[V3::splat(f32::NAN); 100], &[of(Some(V3::ONE), f32::NAN); 100]).is_none());
    }
}
