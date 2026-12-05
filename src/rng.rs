// SPDX-License-Identifier: GPL-3.0-or-later
//! A small deterministic random number generator.
//!
//! The crate uses its own generator so that a seed gives the same results across
//! dependency updates. SplitMix64 is described by Steele, Lea and Flood, "Fast
//! splittable pseudorandom number generators" (OOPSLA 2014).

/// SplitMix64 pseudo-random number generator.
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a generator from a seed.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the next 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.state)
    }

    /// Returns a value in `[0, 1)` with 24 bits of precision.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Returns a value in `[-1, 1)`.
    pub fn next_signed_f32(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

/// The SplitMix64 output function, usable as a 64-bit hash.
pub fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A value in `[0, 1)` derived from a seed and an index, independent of call order.
pub fn hash_unit(seed: u64, index: u64) -> f32 {
    let h = mix64(seed ^ mix64(index.wrapping_add(0x632B_E59B_D9B4_E019)));
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Draws a random unit vector in `D` dimensions.
pub fn unit_vector<const D: usize>(rng: &mut SplitMix64) -> [f32; D] {
    loop {
        let mut v = [0.0f32; D];
        for c in &mut v {
            *c = rng.next_signed_f32();
        }
        let norm = v.iter().map(|c| c * c).sum::<f32>().sqrt();
        // Rejection sampling inside the unit ball gives uniformly distributed directions.
        if norm > 1e-3 && norm <= 1.0 {
            return v.map(|c| c / norm);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_seed_gives_fixed_sequence() {
        let mut rng = SplitMix64::new(1234567);
        let values: Vec<u64> = (0..3).map(|_| rng.next_u64()).collect();
        assert_eq!(
            values,
            [
                6457827717110365317,
                3203168211198807973,
                9817491932198370423
            ]
        );
    }

    #[test]
    fn floats_are_in_range() {
        let mut rng = SplitMix64::new(7);
        for _ in 0..10_000 {
            let f = rng.next_f32();
            assert!((0.0..1.0).contains(&f));
            let h = hash_unit(3, rng.next_u64());
            assert!((0.0..1.0).contains(&h));
        }
    }

    #[test]
    fn unit_vectors_have_length_one() {
        let mut rng = SplitMix64::new(9);
        for _ in 0..1000 {
            let v: [f32; 5] = unit_vector(&mut rng);
            let n = v.iter().map(|c| c * c).sum::<f32>().sqrt();
            assert!((n - 1.0).abs() < 1e-5);
        }
    }
}
