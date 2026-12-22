//! Four numbers at once: vector instructions in the browser's module, plain loops that compilers
//! turn into them elsewhere. Every lane does exactly what a single `f32` would, so both give the
//! same bits (the browser's *relaxed* instructions, which do not, are never used).

use std::ops::{Add, BitAnd, Div, Mul, Sub};

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod lanes {
    use core::arch::wasm32::*;

    pub type Four = v128;

    #[inline(always)]
    pub fn load(a: &[f32; 4]) -> Four {
        f32x4(a[0], a[1], a[2], a[3])
    }
    #[inline(always)]
    pub fn store(a: Four) -> [f32; 4] {
        [f32x4_extract_lane::<0>(a), f32x4_extract_lane::<1>(a), f32x4_extract_lane::<2>(a), f32x4_extract_lane::<3>(a)]
    }
    #[inline(always)]
    pub fn splat(x: f32) -> Four {
        f32x4_splat(x)
    }
    macro_rules! two { ($($name:ident = $f:ident),*) => { $(
        #[inline(always)]
        pub fn $name(a: Four, b: Four) -> Four { $f(a, b) }
    )* } }
    two!(add = f32x4_add, sub = f32x4_sub, mul = f32x4_mul, div = f32x4_div, min = f32x4_pmin, max = f32x4_pmax);
    two!(lt = f32x4_lt, le = f32x4_le, and = v128_and);
    #[inline(always)]
    pub fn sqrt(a: Four) -> Four {
        f32x4_sqrt(a)
    }
    #[inline(always)]
    pub fn abs(a: Four) -> Four {
        f32x4_abs(a)
    }
    #[inline(always)]
    pub fn pick(m: Four, a: Four, b: Four) -> Four {
        v128_bitselect(a, b, m)
    }
    #[inline(always)]
    pub fn bits(m: Four) -> u32 {
        u32::from(i32x4_bitmask(m))
    }
    /// 2 to the power of whole numbers.
    #[inline(always)]
    pub fn power(k: Four) -> Four {
        i32x4_shl(i32x4_add(i32x4_trunc_sat_f32x4(k), i32x4_splat(127)), 23)
    }
    #[inline(always)]
    pub fn floor(a: Four) -> Four {
        f32x4_floor(a)
    }
}

#[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
mod lanes {
    /// Masks are numbers whose bits are all set or all clear.
    pub type Four = [f32; 4];

    #[inline(always)]
    fn each(a: Four, b: Four, f: impl Fn(f32, f32) -> f32) -> Four {
        [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
    }
    #[inline(always)]
    fn mask(b: bool) -> f32 {
        f32::from_bits(if b { u32::MAX } else { 0 })
    }
    #[inline(always)]
    pub fn load(a: &[f32; 4]) -> Four {
        *a
    }
    #[inline(always)]
    pub fn store(a: Four) -> [f32; 4] {
        a
    }
    #[inline(always)]
    pub fn splat(x: f32) -> Four {
        [x; 4]
    }
    macro_rules! two { ($($name:ident = $f:expr),*) => { $(
        #[inline(always)]
        pub fn $name(a: Four, b: Four) -> Four { each(a, b, $f) }
    )* } }
    two!(add = |a, b| a + b, sub = |a, b| a - b, mul = |a, b| a * b, div = |a, b| a / b);
    two!(min = |a, b| if b < a { b } else { a }, max = |a, b| if a < b { b } else { a });
    two!(lt = |a, b| mask(a < b), le = |a, b| mask(a <= b), and = |a, b| f32::from_bits(a.to_bits() & b.to_bits()));
    #[inline(always)]
    pub fn sqrt(a: Four) -> Four {
        a.map(f32::sqrt)
    }
    #[inline(always)]
    pub fn abs(a: Four) -> Four {
        a.map(f32::abs)
    }
    #[inline(always)]
    pub fn pick(m: Four, a: Four, b: Four) -> Four {
        std::array::from_fn(|i| f32::from_bits((a[i].to_bits() & m[i].to_bits()) | (b[i].to_bits() & !m[i].to_bits())))
    }
    #[inline(always)]
    pub fn bits(m: Four) -> u32 {
        (m[0].to_bits() >> 31) | (m[1].to_bits() >> 31) << 1 | (m[2].to_bits() >> 31) << 2 | (m[3].to_bits() >> 31) << 3
    }
    #[inline(always)]
    pub fn power(k: Four) -> Four {
        k.map(|k| f32::from_bits(((k as i32).wrapping_add(127) as u32) << 23))
    }
    #[inline(always)]
    pub fn floor(a: Four) -> Four {
        a.map(f32::floor)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct F4(lanes::Four);

/// The answers of four comparisons.
#[derive(Clone, Copy)]
pub struct M4(lanes::Four);

impl F4 {
    #[inline(always)]
    pub fn splat(x: f32) -> F4 {
        F4(lanes::splat(x))
    }
    #[inline(always)]
    pub fn new(a: [f32; 4]) -> F4 {
        F4(lanes::load(&a))
    }
    #[inline(always)]
    pub fn array(self) -> [f32; 4] {
        lanes::store(self.0)
    }
    /// The smaller: this one when they are equal or not comparable.
    #[inline(always)]
    pub fn min(self, o: F4) -> F4 {
        F4(lanes::min(self.0, o.0))
    }
    /// The larger: this one when they are equal or not comparable.
    #[inline(always)]
    pub fn max(self, o: F4) -> F4 {
        F4(lanes::max(self.0, o.0))
    }
    #[inline(always)]
    pub fn lt(self, o: F4) -> M4 {
        M4(lanes::lt(self.0, o.0))
    }
    #[inline(always)]
    pub fn le(self, o: F4) -> M4 {
        M4(lanes::le(self.0, o.0))
    }
    #[inline(always)]
    pub fn sqrt(self) -> F4 {
        F4(lanes::sqrt(self.0))
    }
    #[inline(always)]
    pub fn abs(self) -> F4 {
        F4(lanes::abs(self.0))
    }
    /// Exponential of numbers up to 0, to about six digits; what is below -80 counts as that.
    #[inline(always)]
    pub fn exp(self) -> F4 {
        let x = self.max(F4::splat(-80.0)).min(F4::splat(0.0));
        let k = F4(lanes::floor((x * F4::splat(std::f32::consts::LOG2_E) + F4::splat(0.5)).0));
        // The logarithm of 2 in two parts, the first exact in few bits.
        let r = x - k * F4::splat(0.693_359_4) + k * F4::splat(2.121_944_4e-4);
        let c = |v: f32| F4::splat(v);
        let p = c(1.0) + r * (c(1.0) + r * (c(0.5) + r * (c(1.0 / 6.0) + r * (c(1.0 / 24.0) + r * c(1.0 / 120.0)))));
        p * F4(lanes::power(k.0))
    }
}

impl Default for F4 {
    fn default() -> F4 {
        F4::splat(0.0)
    }
}

impl M4 {
    /// `a` where the answer is yes, else `b`.
    #[inline(always)]
    pub fn pick(self, a: F4, b: F4) -> F4 {
        F4(lanes::pick(self.0, a.0, b.0))
    }
    /// One bit per answer, the first lowest.
    #[inline(always)]
    pub fn bits(self) -> u32 {
        lanes::bits(self.0)
    }
}

impl BitAnd for M4 {
    type Output = M4;
    #[inline(always)]
    fn bitand(self, o: M4) -> M4 {
        M4(lanes::and(self.0, o.0))
    }
}
impl Add for F4 {
    type Output = F4;
    #[inline(always)]
    fn add(self, o: F4) -> F4 {
        F4(lanes::add(self.0, o.0))
    }
}
impl Sub for F4 {
    type Output = F4;
    #[inline(always)]
    fn sub(self, o: F4) -> F4 {
        F4(lanes::sub(self.0, o.0))
    }
}
impl Mul for F4 {
    type Output = F4;
    #[inline(always)]
    fn mul(self, o: F4) -> F4 {
        F4(lanes::mul(self.0, o.0))
    }
}
impl Div for F4 {
    type Output = F4;
    #[inline(always)]
    fn div(self, o: F4) -> F4 {
        F4(lanes::div(self.0, o.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_behave_like_single_numbers() {
        let (a, b) = ([1.0, -2.0, f32::NAN, 7.5], [3.0, -5.0, 1.0, 7.5]);
        let (x, y) = (F4::new(a), F4::new(b));
        assert_eq!((x + y).array()[..2], [4.0, -7.0]);
        assert_eq!((x.lt(y).bits(), x.le(y).bits()), (0b0001, 0b1001));
        assert_eq!((x.lt(y) & x.le(y)).pick(x, y).array(), [1.0, -5.0, 1.0, 7.5]);
        assert_eq!(x.min(y).array()[..2], [1.0, -5.0]);
        assert_eq!(x.max(y).array()[..2], [3.0, -2.0]);
        // What cannot be compared leaves the first.
        assert!(x.max(y).array()[2].is_nan() && y.max(x).array()[2] == 1.0);
        for i in 0..4000 {
            let v = -(i as f32) * 0.02;
            let e = F4::splat(v).exp().array()[1];
            assert!((e - v.exp()).abs() <= 1e-5 * v.exp() + 1e-34, "{v}: {e} {}", v.exp());
        }
        assert_eq!(F4::splat(0.0).exp().array(), [1.0; 4]);
    }
}
