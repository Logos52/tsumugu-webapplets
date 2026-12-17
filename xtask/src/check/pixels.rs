//! Reads the browser's pictures and compares colours.

use std::collections::HashMap;
use std::io::Read;

/// A colour with its opacity, each part from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colour(pub [f64; 4]);

impl Colour {
    /// Reads the forms a browser gives for a computed colour.
    pub fn read(css: &str) -> Option<Colour> {
        let (kind, rest) = css.trim().strip_suffix(')')?.split_once('(')?;
        let (rest, scale) = match kind {
            "rgb" | "rgba" => (rest, 255.0),
            "color" => (rest.trim().strip_prefix("srgb ")?, 1.0),
            _ => return None,
        };
        let n: Vec<f64> = rest
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty())
            .map(|p| if p == "none" { Some(0.0) } else { p.parse().ok() })
            .collect::<Option<_>>()?;
        match n[..] {
            [r, g, b] => Some(Colour([r / scale, g / scale, b / scale, 1.0])),
            [r, g, b, a] => Some(Colour([r / scale, g / scale, b / scale, a])),
            _ => None,
        }
    }
    /// This colour at an opacity over another one.
    pub fn over(self, under: Colour, opacity: f64) -> Colour {
        let a = self.0[3] * opacity;
        let mix = |i: usize| self.0[i] * a + under.0[i] * (1.0 - a);
        Colour([mix(0), mix(1), mix(2), 1.0])
    }
    /// How light the colour is, as WCAG 2 defines it.
    fn light(self) -> f64 {
        let f = |v: f64| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.0[0]) + 0.7152 * f(self.0[1]) + 0.0722 * f(self.0[2])
    }
    /// The contrast of two colours, from 1 to 21.
    pub fn contrast(self, other: Colour) -> f64 {
        let (a, b) = (self.light(), other.light());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    /// The colour as `#rrggbb`.
    pub fn hex(self) -> String {
        let b = |i: usize| (self.0[i].clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", b(0), b(1), b(2))
    }
}

/// A rectangle: left, top, right, bottom.
pub type Area = [f64; 4];

/// A picture of the window.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    /// Three bytes for each pixel.
    rgb: Vec<u8>,
}

impl Picture {
    /// Reads a PNG file with 8 bits for each part and no interlacing, as the browser writes it.
    pub fn read(png: &[u8]) -> Result<Picture, String> {
        let bad = || "the browser gave a picture that cannot be read".to_string();
        let mut at = png.strip_prefix(b"\x89PNG\r\n\x1a\n").ok_or_else(bad)?;
        let (mut head, mut data) = (None, Vec::new());
        while let Some((len, rest)) = at.split_first_chunk::<4>() {
            let len = u32::from_be_bytes(*len) as usize;
            let (kind, rest) = rest.split_first_chunk::<4>().ok_or_else(bad)?;
            let body = rest.get(..len).ok_or_else(bad)?;
            match kind {
                b"IHDR" => head = body.first_chunk::<13>().copied(),
                b"IDAT" => data.extend_from_slice(body),
                _ => {}
            }
            at = rest.get(len + 4..).ok_or_else(bad)?;
        }
        let head = head.ok_or_else(bad)?;
        let size = |i: usize| u32::from_be_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as usize;
        let (w, h) = (size(0), size(4));
        let n = match (head[8], head[9], head[12]) {
            (8, 2, 0) => 3,
            (8, 6, 0) => 4,
            _ => return Err(bad()),
        };
        let mut raw = Vec::with_capacity((w * n + 1) * h);
        flate2::read::ZlibDecoder::new(&data[..]).read_to_end(&mut raw).map_err(|_| bad())?;
        if w == 0 || raw.len() != (w * n + 1) * h {
            return Err(bad());
        }
        let mut rgb = Vec::with_capacity(w * h * 3);
        let mut old = vec![0u8; w * n];
        for line in raw.chunks_exact(w * n + 1) {
            let mut new = line[1..].to_vec();
            for i in 0..new.len() {
                let a = if i >= n { new[i - n] } else { 0 };
                let b = old[i];
                let c = if i >= n { old[i - n] } else { 0 };
                new[i] = new[i].wrapping_add(match line[0] {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                    4 => {
                        let p = i16::from(a) + i16::from(b) - i16::from(c);
                        let d = |v: u8| (p - i16::from(v)).abs();
                        if d(a) <= d(b) && d(a) <= d(c) {
                            a
                        } else if d(b) <= d(c) {
                            b
                        } else {
                            c
                        }
                    }
                    _ => return Err(bad()),
                });
            }
            rgb.extend(new.chunks_exact(n).flat_map(|p| [p[0], p[1], p[2]]));
            old = new;
        }
        Ok(Picture { w, h, rgb })
    }

    fn raw(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }
    /// The colour at a point, or of the nearest pixel when the point is outside.
    pub fn at(&self, x: f64, y: f64) -> Colour {
        let clamp = |v: f64, n: usize| (v.max(0.0) as usize).min(n - 1);
        let [r, g, b] = self.raw(clamp(x, self.w), clamp(y, self.h)).map(|v| f64::from(v) / 255.0);
        Colour([r, g, b, 1.0])
    }
    /// The colours that fill at least `share` of an area. Nearly equal ones count as one.
    pub fn colours(&self, a: Area, share: f64) -> Vec<Colour> {
        let x = a[0].max(0.0) as usize..(a[2].ceil().max(0.0) as usize).min(self.w);
        let y = a[1].max(0.0) as usize..(a[3].ceil().max(0.0) as usize).min(self.h);
        let mut seen: HashMap<[u8; 3], (u32, [f64; 3])> = HashMap::new();
        let mut all = 0u32;
        for y in y {
            for x in x.clone() {
                let p = self.raw(x, y);
                let s = seen.entry(p.map(|v| v >> 3)).or_default();
                s.0 += 1;
                (0..3).for_each(|i| s.1[i] += f64::from(p[i]));
                all += 1;
            }
        }
        seen.into_values()
            .filter(|(n, _)| f64::from(*n) >= share * f64::from(all))
            .map(|(n, s)| {
                let [r, g, b] = s.map(|v| v / f64::from(n) / 255.0);
                Colour([r, g, b, 1.0])
            })
            .collect()
    }
    /// The smallest area that holds every pixel that differs from another picture, and how
    /// many differ. Pixels inside `skip` do not count.
    pub fn differs(&self, other: &Picture, skip: &[Area]) -> Option<(Area, usize)> {
        let mut found: Option<(Area, usize)> = None;
        for y in 0..self.h.min(other.h) {
            for x in 0..self.w.min(other.w) {
                let (p, q) = (self.raw(x, y), other.raw(x, y));
                if (0..3).all(|i| p[i].abs_diff(q[i]) < 12) {
                    continue;
                }
                let (x, y) = (x as f64, y as f64);
                if skip.iter().any(|a| x >= a[0] - 1.0 && x <= a[2] && y >= a[1] - 1.0 && y <= a[3]) {
                    continue;
                }
                let (a, n) = found.get_or_insert(([x, y, x, y], 0));
                *a = [a[0].min(x), a[1].min(y), a[2].max(x + 1.0), a[3].max(y + 1.0)];
                *n += 1;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    /// A PNG file made of lines that already have their filter byte.
    fn png(w: u32, h: u32, lines: &[u8]) -> Vec<u8> {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(lines).expect("memory");
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut part = |kind: &[u8], body: &[u8]| {
            out.extend((body.len() as u32).to_be_bytes());
            out.extend(kind);
            out.extend(body);
            out.extend([0; 4]);
        };
        let mut head = [w.to_be_bytes(), h.to_be_bytes()].concat();
        head.extend([8, 2, 0, 0, 0]);
        part(b"IHDR", &head);
        part(b"IDAT", &z.finish().expect("memory"));
        part(b"IEND", &[]);
        out
    }

    #[test]
    fn every_filter_of_png_is_undone() {
        // Each line is 10,20,30 then 40,50,60.
        let p = png(
            2,
            5,
            &[
                0, 10, 20, 30, 40, 50, 60, // as it is
                1, 10, 20, 30, 30, 30, 30, // from the left
                2, 0, 0, 0, 0, 0, 0, // from above
                3, 5, 10, 15, 15, 15, 15, // from the mean of both
                4, 0, 0, 0, 0, 0, 0, // from the nearest
            ],
        );
        let p = Picture::read(&p).expect("a good file");
        for y in 0..5 {
            assert_eq!((p.raw(0, y), p.raw(1, y)), ([10, 20, 30], [40, 50, 60]), "line {y}");
        }
        assert!(Picture::read(b"no picture").is_err());
    }

    #[test]
    fn contrast_is_that_of_wcag() {
        let c = |s: &str| Colour::read(s).expect("a colour");
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(near(c("rgb(0, 0, 0)").contrast(c("rgb(255, 255, 255)")), 21.0));
        assert!(near(c("rgb(118, 118, 118)").contrast(c("color(srgb 1 1 1)")), 4.54));
        assert!(near(c("rgba(0, 0, 0, 0.5)").over(c("rgb(255, 255, 255)"), 1.0).0[0], 0.5));
        assert_eq!(c("color(srgb 0 0.5 1 / 0.25)").0, [0.0, 0.5, 1.0, 0.25]);
        assert_eq!(c("rgb(11, 115, 145)").hex(), "#0b7391");
        assert!(Colour::read("oklch(0.5 0.1 200)").is_none());
    }

    #[test]
    fn colours_and_differences_are_found() {
        let a = Picture::read(&png(2, 1, &[0, 0, 0, 0, 255, 255, 255])).expect("a good file");
        let b = Picture::read(&png(2, 1, &[0, 0, 0, 0, 0, 0, 0])).expect("a good file");
        assert_eq!(a.colours([0.0, 0.0, 2.0, 1.0], 0.4).len(), 2);
        assert_eq!(a.colours([0.0, 0.0, 1.0, 1.0], 0.4), vec![Colour([0.0, 0.0, 0.0, 1.0])]);
        assert_eq!(a.differs(&b, &[]), Some(([1.0, 0.0, 2.0, 1.0], 1)));
        assert_eq!(a.differs(&b, &[[1.0, 0.0, 2.0, 1.0]]), None);
    }
}
