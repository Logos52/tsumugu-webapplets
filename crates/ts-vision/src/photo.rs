//! Brings a photo to the input size of the model.

/// The middle square of a photo, and how to make the small picture from it.
pub struct Photo {
    /// Pixels of the square, four bytes each.
    rgba: Vec<u8>,
    side: usize,
    /// For each row (and column) of the small picture: the first row of the photo that it covers,
    /// and the share of that row and of each one after it.
    shares: Vec<(usize, Vec<f32>)>,
}

impl Photo {
    /// Copies the middle square. Pixels that `rgba` lacks are black.
    pub fn new(rgba: &[u8], w: u32, h: u32, small: usize) -> Photo {
        let (w, h) = (w as usize, h as usize);
        let side = w.min(h).max(1);
        let (left, top) = (w.saturating_sub(side) / 2, h.saturating_sub(side) / 2);
        let mut square = Vec::with_capacity(side * side * 4);
        for y in top..top + side {
            let at = (y * w + left) * 4;
            let row = rgba.get(at..at + side * 4).unwrap_or(&[]);
            square.extend_from_slice(row);
            square.resize((y - top + 1) * side * 4, 0);
        }
        Photo { rgba: square, side, shares: shares(side, small) }
    }

    /// What one row of the small picture costs, counted in multiplications.
    pub fn cost(&self) -> usize {
        let covered = self.shares.iter().map(|s| s.1.len()).max().unwrap_or(0);
        covered * (self.side + self.shares.len()) * 4
    }

    /// Writes row `y` of the small picture: red, green and blue, each replaced by its entry in
    /// `levels`.
    pub fn row(&self, y: usize, levels: &[[u8; 256]; 3], out: &mut [u8]) {
        let (first, shares) = &self.shares[y];
        let mut mixed = vec![0f32; self.side * 4];
        for (share, row) in shares.iter().zip(self.rgba.chunks_exact(self.side * 4).skip(*first)) {
            for (m, p) in mixed.iter_mut().zip(row) {
                *m += share * f32::from(*p);
            }
        }
        for ((first, shares), out) in self.shares.iter().zip(out.as_chunks_mut::<3>().0) {
            let mut sum = [0f32; 3];
            for (share, pixel) in shares.iter().zip(mixed.as_chunks::<4>().0.iter().skip(*first)) {
                for (s, m) in sum.iter_mut().zip(pixel) {
                    *s += share * m;
                }
            }
            for ((out, s), levels) in out.iter_mut().zip(sum).zip(levels) {
                *out = levels[usize::from((s + 0.5) as u8)];
            }
        }
    }
}

/// Splits `from` rows between `to` rows. A row of the photo counts less the further it is from the
/// centre of the new row, down to nothing at the centre of the next one. When the picture shrinks,
/// the new rows are far apart and so every row of the photo is counted.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f32 / to as f32;
    let reach = scale.max(1.0);
    (0..to)
        .map(|n| {
            let centre = (n as f32 + 0.5) * scale;
            let first = ((centre - reach + 0.5) as usize).min(from.saturating_sub(1));
            let end = ((centre + reach + 0.5) as usize).clamp(first + 1, from.max(1));
            let shares: Vec<f32> = (first..end).map(|r| (1.0 - ((r as f32 + 0.5 - centre) / reach).abs()).max(0.0)).collect();
            let sum: f32 = shares.iter().sum();
            (first, shares.iter().map(|s| s / sum).collect())
        })
        .collect()
}
