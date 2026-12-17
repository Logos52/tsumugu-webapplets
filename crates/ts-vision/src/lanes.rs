//! Four sums and sixteen bytes that are worked on together: with the vector instructions of
//! WebAssembly when the build switches them on (`simd128`), and with plain loops otherwise.
//! Both give the same numbers.

pub use wide::*;

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wide {
    use core::arch::wasm32::*;

    /// Four numbers of 32 bits.
    pub type Four = v128;
    /// Sixteen numbers of 8 bits.
    pub type Sixteen = v128;

    #[inline(always)]
    pub fn four(v: &[i32; 4]) -> Four {
        // SAFETY: the array holds the 16 bytes that are read. Any address is allowed.
        unsafe { v128_load(v.as_ptr().cast()) }
    }

    #[inline(always)]
    pub fn sixteen(v: &[u8; 16]) -> Sixteen {
        // SAFETY: as above.
        unsafe { v128_load(v.as_ptr().cast()) }
    }

    pub fn numbers(x: Four) -> [i32; 4] {
        [i32x4_extract_lane::<0>(x), i32x4_extract_lane::<1>(x), i32x4_extract_lane::<2>(x), i32x4_extract_lane::<3>(x)]
    }

    #[inline(always)]
    pub fn all(v: i32) -> Four {
        i32x4_splat(v)
    }

    #[inline(always)]
    pub fn add(a: Four, b: Four) -> Four {
        i32x4_add(a, b)
    }

    /// Adds the products of `x` and the weights `w` to the sums. Which product goes to which of
    /// the four sums is not specified: only [`totals`] makes sense afterwards.
    #[inline(always)]
    pub fn add_products(sums: Four, x: Sixteen, w: Sixteen) -> Four {
        // Two products fit in 16 bits, because TFLite has no weights of -128.
        let pairs = i16x8_add(i16x8_extmul_low_i8x16(x, w), i16x8_extmul_high_i8x16(x, w));
        i32x4_add(sums, i32x4_extadd_pairwise_i16x8(pairs))
    }

    /// The sum of each group of four.
    #[inline(always)]
    pub fn totals([a, b, c, d]: [Four; 4]) -> Four {
        let ab = i32x4_add(i32x4_shuffle::<0, 4, 1, 5>(a, b), i32x4_shuffle::<2, 6, 3, 7>(a, b));
        let cd = i32x4_add(i32x4_shuffle::<0, 4, 1, 5>(c, d), i32x4_shuffle::<2, 6, 3, 7>(c, d));
        i32x4_add(i64x2_shuffle::<0, 2>(ab, cd), i64x2_shuffle::<1, 3>(ab, cd))
    }

    /// Adds `x * w + y * v` to sixteen sums, one for each place.
    #[inline(always)]
    pub fn add_each(sums: &mut [Four; 4], [x, w, y, v]: [Sixteen; 4]) {
        let low = i16x8_add(i16x8_extmul_low_i8x16(x, w), i16x8_extmul_low_i8x16(y, v));
        let high = i16x8_add(i16x8_extmul_high_i8x16(x, w), i16x8_extmul_high_i8x16(y, v));
        sums[0] = i32x4_add(sums[0], i32x4_extend_low_i16x8(low));
        sums[1] = i32x4_add(sums[1], i32x4_extend_high_i16x8(low));
        sums[2] = i32x4_add(sums[2], i32x4_extend_low_i16x8(high));
        sums[3] = i32x4_add(sums[3], i32x4_extend_high_i16x8(high));
    }

    /// [`crate::graph::times`] for four numbers. The second factor has to be below 1.
    #[inline(always)]
    pub fn times(x: Four, by: Four, pow: Four) -> Four {
        // Shifting left and keeping the upper halves is a shift right by 31, and below by 30.
        let half = i64x2_splat(1 << 30);
        let low = i64x2_add(i64x2_extmul_low_i32x4(x, by), half);
        let high = i64x2_add(i64x2_extmul_high_i32x4(x, by), half);
        let x = i32x4_shuffle::<1, 3, 5, 7>(i64x2_shl(low, 1), i64x2_shl(high, 1));
        // One less for negative numbers takes their halves away from zero.
        let x = i32x4_add(x, i32x4_shr(x, 31));
        let half = i64x2_splat(1 << 29);
        let low = i64x2_add(i64x2_extmul_low_i32x4(x, pow), half);
        let high = i64x2_add(i64x2_extmul_high_i32x4(x, pow), half);
        i32x4_shuffle::<1, 3, 5, 7>(i64x2_shl(low, 2), i64x2_shl(high, 2))
    }

    /// Four numbers as bytes, limited to what a byte can hold.
    #[inline(always)]
    pub fn bytes(x: Four) -> [u8; 4] {
        let x = i16x8_narrow_i32x4(x, x);
        i32x4_extract_lane::<0>(i8x16_narrow_i16x8(x, x)).to_le_bytes()
    }
}

#[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
mod wide {
    use std::array::from_fn;

    /// Four numbers of 32 bits.
    pub type Four = [i32; 4];
    /// Sixteen numbers of 8 bits.
    pub type Sixteen = [u8; 16];

    #[inline(always)]
    pub fn four(v: &[i32; 4]) -> Four {
        *v
    }

    #[inline(always)]
    pub fn sixteen(v: &[u8; 16]) -> Sixteen {
        *v
    }

    pub fn numbers(x: Four) -> [i32; 4] {
        x
    }

    #[inline(always)]
    pub fn all(v: i32) -> Four {
        [v; 4]
    }

    #[inline(always)]
    pub fn add(a: Four, b: Four) -> Four {
        from_fn(|i| a[i].wrapping_add(b[i]))
    }

    #[inline(always)]
    fn product(x: u8, w: u8) -> i32 {
        i32::from(x as i8) * i32::from(w as i8)
    }

    /// Adds the products of `x` and the weights `w` to the sums. Which product goes to which of
    /// the four sums is not specified: only [`totals`] makes sense afterwards.
    #[inline(always)]
    pub fn add_products(mut sums: Four, x: Sixteen, w: Sixteen) -> Four {
        for i in 0..16 {
            sums[0] = sums[0].wrapping_add(product(x[i], w[i]));
        }
        sums
    }

    /// The sum of each group of four.
    #[inline(always)]
    pub fn totals(sums: [Four; 4]) -> Four {
        sums.map(|s| s[0].wrapping_add(s[1]).wrapping_add(s[2]).wrapping_add(s[3]))
    }

    /// Adds `x * w + y * v` to sixteen sums, one for each place.
    #[inline(always)]
    pub fn add_each(sums: &mut [Four; 4], [x, w, y, v]: [Sixteen; 4]) {
        for i in 0..16 {
            sums[i / 4][i % 4] = sums[i / 4][i % 4].wrapping_add(product(x[i], w[i]) + product(y[i], v[i]));
        }
    }

    /// [`crate::graph::times`] for four numbers. The second factor has to be below 1.
    #[inline(always)]
    pub fn times(x: Four, by: Four, pow: Four) -> Four {
        from_fn(|i| crate::graph::times(x[i], by[i], pow[i]))
    }

    /// Four numbers as bytes, limited to what a byte can hold.
    #[inline(always)]
    pub fn bytes(x: Four) -> [u8; 4] {
        x.map(|x| x.clamp(-128, 127) as u8)
    }
}
