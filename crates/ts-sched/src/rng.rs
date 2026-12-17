//! SplitMix64 random numbers.
//!
//! The generator uses integer arithmetic only, so the same seed gives the same
//! numbers on every platform, including 32-bit wasm. It is not suitable for
//! anything that must be hard to predict.

/// A seeded random number generator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng(u64);

impl Rng {
    /// A generator that always produces the same numbers for the same seed.
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from 0 up to but not including `n`. Returns 0 when `n` is 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let n = n as u64;
        // 2^64 is rarely a multiple of n. Rejecting the first (2^64 mod n) low
        // products makes every result equally likely.
        let reject = n.wrapping_neg() % n;
        loop {
            let wide = u128::from(self.next_u64()) * u128::from(n);
            if (wide as u64) >= reject {
                return (wide >> 64) as usize;
            }
        }
    }

    /// A number from 0 up to but not including 1.
    pub fn f64(&mut self) -> f64 {
        // An f64 holds 53 significant bits.
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Puts the items in random order.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }

    /// One item at random, or `None` when there are none.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        items.get(self.below(items.len()))
    }

    /// `k` different indexes below `n`, in random order. Returns all `n` when `k` is larger.
    pub fn sample(&mut self, n: usize, k: usize) -> Vec<usize> {
        let mut all: Vec<usize> = (0..n).collect();
        let k = k.min(n);
        for i in 0..k {
            let j = i + self.below(n - i);
            all.swap(i, j);
        }
        all.truncate(k);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_published_splitmix64_numbers() {
        // Test values given for SplitMix64 with seed 1234567 on rosettacode.org.
        let mut rng = Rng::new(1_234_567);
        let got: Vec<u64> = (0..5).map(|_| rng.next_u64()).collect();
        assert_eq!(
            got,
            [
                6_457_827_717_110_365_317,
                3_203_168_211_198_807_973,
                9_817_491_932_198_370_423,
                4_593_380_528_125_082_431,
                16_408_922_859_458_223_821,
            ]
        );
    }

    #[test]
    fn derived_values_are_fixed_for_a_seed() {
        let mut rng = Rng::new(1_234_567);
        // These values were worked out by a separate program in another language.
        assert_eq!(rng.below(10), 3);
        assert_eq!(rng.f64(), 0.173_644_096_670_912_63);

        let mut words = ["我", "你", "他", "她", "它"];
        Rng::new(7).shuffle(&mut words);
        assert_eq!(words, ["她", "它", "他", "我", "你"]);
        assert_eq!(Rng::new(7).sample(60, 5), [23, 1, 54, 36, 29]);
    }

    #[test]
    fn below_stays_in_range_and_is_even() {
        let mut rng = Rng::new(1);
        let mut counts = [0u32; 6];
        for _ in 0..60_000 {
            counts[rng.below(6)] += 1;
        }
        assert!(counts.iter().all(|c| (9_600..=10_400).contains(c)), "{counts:?}");
        assert_eq!(rng.below(0), 0);
        assert_eq!(rng.below(1), 0);
    }

    #[test]
    fn f64_is_at_least_zero_and_below_one() {
        let mut rng = Rng::new(2);
        let values: Vec<f64> = (0..10_000).map(|_| rng.f64()).collect();
        assert!(values.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }

    #[test]
    fn sample_gives_different_indexes() {
        for seed in 0..50 {
            let mut got = Rng::new(seed).sample(8, 5);
            assert_eq!(got.len(), 5);
            got.sort_unstable();
            got.dedup();
            assert_eq!(got.len(), 5);
            assert!(got.iter().all(|&i| i < 8));
        }
        assert_eq!(Rng::new(3).sample(4, 9).len(), 4);
        assert!(Rng::new(3).sample(0, 3).is_empty());
    }

    #[test]
    fn pick_handles_empty_and_reaches_every_item() {
        let mut rng = Rng::new(4);
        assert_eq!(rng.pick::<&str>(&[]), None);
        let tones = ["ˉ", "ˊ", "ˇ", "ˋ", "˙"];
        let seen: std::collections::BTreeSet<_> = (0..200).filter_map(|_| rng.pick(&tones)).collect();
        assert_eq!(seen.len(), 5);
    }
}
