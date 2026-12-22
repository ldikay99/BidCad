//! Well-spread random numbers: a two-dimensional low-discrepancy sequence, shuffled and scrambled
//! by hashing, so that sample `i` of a pixel is the same whoever computes it and in any order.

/// Mixes the bits of `x`.
#[inline]
pub fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[inline]
pub fn combine(a: u32, b: u32) -> u32 {
    mix(a ^ b.wrapping_mul(0x9e37_79b9).wrapping_add(0x7f4a_7c15).wrapping_add(a << 6))
}

/// Scramble so that every bit depends only on the bits above it (on reversed bits).
#[inline]
fn scramble_reversed(mut x: u32, seed: u32) -> u32 {
    x ^= x.wrapping_mul(0x3d20_adea);
    x = x.wrapping_add(seed);
    x = x.wrapping_mul((seed >> 16) | 1);
    x ^= x.wrapping_mul(0x0552_6c56);
    x ^ x.wrapping_mul(0x53a2_2864)
}

#[inline]
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Second dimension of the sequence with its bits reversed: the index as a polynomial over bits,
/// shifted by one.
#[inline]
fn second_reversed(mut i: u32) -> u32 {
    i ^= i >> 16;
    i ^= (i >> 8) & 0x00ff_00ff;
    i ^= (i >> 4) & 0x0f0f_0f0f;
    i ^= (i >> 2) & 0x3333_3333;
    i ^ ((i >> 1) & 0x5555_5555)
}

/// The random numbers of one sample of one pixel.
#[derive(Clone, Debug)]
pub struct Sampler {
    seed: u32,
    index: u32,
    dim: u32,
    loose: u32,
}

impl Sampler {
    pub fn new(x: u32, y: u32, index: u32, seed: u32) -> Sampler {
        Sampler { seed: combine(combine(mix(seed ^ 0x5bf0_3635), x), y), index, dim: 0, loose: 0 }
    }

    /// A point of the unit square.
    #[inline]
    pub fn pair(&mut self) -> (f32, f32) {
        let h = combine(self.seed, self.dim);
        self.dim += 1;
        let i = scramble_reversed(self.index.reverse_bits(), h).reverse_bits();
        let x = scramble_reversed(i, mix(h ^ 0xa511_e9b3)).reverse_bits();
        let y = scramble_reversed(second_reversed(i), mix(h ^ 0x63d8_3595)).reverse_bits();
        (unit(x), unit(y))
    }

    #[inline]
    pub fn one(&mut self) -> f32 {
        self.pair().0
    }

    /// A number that is not spread evenly over the samples, for decisions of little weight.
    #[inline]
    pub fn loose(&mut self) -> f32 {
        self.loose += 1;
        unit(combine(combine(self.seed ^ 0x3c6e_f372, self.index), self.loose))
    }

    /// The numbers of one of `n` branches of the path, spread evenly over them as well.
    pub fn branch(&self, i: u32, n: u32) -> Sampler {
        Sampler { index: self.index.wrapping_mul(n).wrapping_add(i), ..*self }
    }

    /// Leave out the next `n` numbers.
    #[inline]
    pub fn skip(&mut self, n: u32) {
        self.dim += n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_evenly_spread() {
        for dim in 0..6 {
            let mut grid = [0u32; 64];
            for i in 0..64 {
                let mut s = Sampler::new(3, 9, i, 1);
                let mut p = (0.0, 0.0);
                for _ in 0..=dim {
                    p = s.pair();
                }
                assert!((0.0..1.0).contains(&p.0) && (0.0..1.0).contains(&p.1));
                grid[(p.0 * 8.0) as usize + 8 * (p.1 * 8.0) as usize] += 1;
            }
            assert!(grid.iter().all(|c| *c == 1), "dimension {dim}: {grid:?}");
        }
    }
}
