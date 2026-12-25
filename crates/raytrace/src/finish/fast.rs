//! Logarithms, powers and half floats, quick enough for every channel of every pixel.

/// Largest light kept: brighter than any lamp needs to be, far below what a half float holds.
pub(super) const MOST: f32 = 4096.0;

/// Base 2, for numbers above zero; right to five digits.
#[inline(always)]
pub(super) fn log2(x: f32) -> f32 {
    let bits = x.max(1e-30).to_bits();
    let m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    let k = m - 1.5;
    let p = 1.169_925_9 + k * (-0.416_205_34 + k * (0.191_114_64 + k * (-0.098_876_61 + k * (0.056_992_086 - k * 0.025_792_345))));
    (bits >> 23) as i32 as f32 - 127.0 + p * (m - 1.0)
}

/// Two to a power between -120 and 120; right to six digits.
#[inline(always)]
pub(super) fn exp2(x: f32) -> f32 {
    let x = x.clamp(-120.0, 120.0);
    let k = (x + 0.5).floor();
    let f = x - k;
    let p = 1.0 + f * (0.693_146_95 + f * (0.240_221_22 + f * (0.055_507_426 + f * (0.009_675_46 + f * 0.001_326_697))));
    p * f32::from_bits(((k as i32 + 127) as u32) << 23)
}

/// For numbers from zero.
#[inline(always)]
pub(super) fn pow(x: f32, y: f32) -> f32 {
    if x <= 0.0 { 0.0 } else { exp2(log2(x) * y) }
}

/// To a half float; what is no light is none.
#[inline(always)]
pub(crate) fn half(x: f32) -> u16 {
    let x = if x > 0.0 { x.min(MOST) } else { 0.0 };
    (((x * f32::from_bits(0x0780_0000)).to_bits() + 0x1000) >> 13) as u16
}

/// From a half float that [`half`] made; from any other bits still a number of light.
#[inline(always)]
pub(super) fn full(h: u16) -> f32 {
    let x = f32::from_bits(u32::from(h & 0x7fff) << 13) * f32::from_bits(0x7780_0000);
    x.min(MOST)
}

#[inline(always)]
pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Linear light to the numbers of a screen, 0 to 1.
#[inline(always)]
pub(super) fn encode(x: f32) -> f32 {
    if x <= 0.003_130_8 { x.max(0.0) * 12.92 } else { (1.055 * pow(x, 1.0 / 2.4) - 0.055).min(1.0) }
}

#[inline(always)]
pub(super) fn decode(x: f32) -> f32 {
    if x <= 0.040_45 { x.max(0.0) / 12.92 } else { pow((x + 0.055) / 1.055, 2.4) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_and_right() {
        for i in -4000..4000 {
            let x = (i as f32 * 0.01).exp2();
            assert!((log2(x) - i as f32 * 0.01).abs() < 2e-5, "{x}");
            let y = i as f32 * 0.005;
            assert!((exp2(y) / y.exp2() - 1.0).abs() < 2e-6, "{y}");
        }
        for i in 0..=1000 {
            let v = i as f32 / 1000.0;
            assert!((encode(decode(v)) - v).abs() < 2e-5, "{v}");
        }
    }

    #[test]
    fn halves_keep_light_and_let_nothing_else_in() {
        for x in [0.0, 1e-7, 1e-5, 0.001, 0.2, 1.0, 1.7, 999.0, 4096.0] {
            assert!((full(half(x)) - x).abs() <= x * 5e-4 + 6e-8, "{x}: {}", full(half(x)));
        }
        assert_eq!([f32::NAN, f32::INFINITY, -3.0, f32::NEG_INFINITY].map(|x| full(half(x))), [0.0, MOST, 0.0, 0.0]);
        assert_eq!(half(1.0), 0x3c00);
        assert!((0..=u16::MAX).all(|h| (0.0..=MOST).contains(&full(h))));
    }
}
