//! A small repeatable random generator (SplitMix64).

#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// 0 up to but not including `n`. Returns 0 when `n` is 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u64() % n as u64) as usize }
    }
    /// 0.0 up to but not including 1.0.
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.f64() < p
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> Option<&'a T> {
        if v.is_empty() { None } else { v.get(self.below(v.len())) }
    }
    /// `k` different items in random order, or all of them when there are fewer.
    pub fn sample<T: Clone>(&mut self, v: &[T], k: usize) -> Vec<T> {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        self.shuffle(&mut idx);
        idx.into_iter().take(k).map(|i| v[i].clone()).collect()
    }
    /// Shuffles until the order differs from the one given, when that is possible.
    pub fn scramble<T: Clone + PartialEq>(&mut self, v: &[T]) -> Vec<T> {
        let mut out = v.to_vec();
        if v.iter().all(|x| *x == v[0]) {
            return out;
        }
        while out == v {
            self.shuffle(&mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_order() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        assert_eq!((0..5).map(|_| a.next_u64()).collect::<Vec<_>>(), (0..5).map(|_| b.next_u64()).collect::<Vec<_>>());
    }

    #[test]
    fn scramble_changes_the_order() {
        for s in 0..200 {
            let mut r = Rng::new(s);
            assert_ne!(r.scramble(&[1, 2, 3]), vec![1, 2, 3]);
            assert_eq!(r.scramble(&[4, 4]), vec![4, 4]);
            assert_eq!(r.scramble::<i32>(&[]), Vec::<i32>::new());
        }
    }

    #[test]
    fn sample_has_no_repeats() {
        let mut r = Rng::new(3);
        let mut s = r.sample(&(0..20).collect::<Vec<_>>(), 8);
        s.sort();
        s.dedup();
        assert_eq!(s.len(), 8);
    }
}
