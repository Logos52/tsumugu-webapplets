//! SVG path data as polylines, and conversion between glyph coordinates and pixels.

use std::fmt;

use crate::geom::{add, distance, scale, sub};
use crate::{BOX, Pt, TOP};

/// Most segments used for one curve, so that bad input cannot use unbounded memory.
const MAX_SEGMENTS: f32 = 256.0;
/// Largest number accepted. Beyond this the squares used for arcs would not fit in an `f32`.
const MAX_NUMBER: f32 = 1e9;

/// Where and why path data could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathError {
    /// Byte position in the path data.
    pub at: usize,
    pub reason: &'static str,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "path data at byte {}: {}", self.at, self.reason)
    }
}

impl std::error::Error for PathError {}

/// Reads path data into one polyline per subpath. Curves are split so that they stay within
/// `tolerance` of the true curve. A subpath closed with `Z` ends at its start point.
pub fn parse(d: &str, tolerance: f32) -> Result<Vec<Vec<Pt>>, PathError> {
    let (lines, error) = read(d, tolerance);
    match error {
        Some(e) => Err(e),
        None => Ok(lines),
    }
}

/// Like [`parse`], but when the data has an error it returns everything before the error,
/// which is what the SVG specification asks of a renderer.
pub fn flatten(d: &str, tolerance: f32) -> Vec<Vec<Pt>> {
    read(d, tolerance).0
}

/// Path data for a polyline, with at most two decimals.
pub fn to_svg(points: &[Pt], closed: bool) -> String {
    let mut out = String::with_capacity(points.len() * 12);
    for (i, p) in points.iter().enumerate() {
        out.push(if i == 0 { 'M' } else { 'L' });
        out.push_str(&number(p[0]));
        out.push(' ');
        out.push_str(&number(p[1]));
    }
    if closed && !points.is_empty() {
        out.push('Z');
    }
    out
}

/// A number with at most two decimals and no trailing zeros. `-0` becomes `0`.
pub(crate) fn number(v: f32) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { "0".to_string() } else { format!("{r}") }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.bytes.get(self.at).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.bytes.get(self.at).copied()
    }

    fn fail(&self, reason: &'static str) -> PathError {
        PathError { at: self.at, reason }
    }

    fn digits(&mut self) -> usize {
        let from = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        self.at - from
    }

    fn number(&mut self) -> Result<f32, PathError> {
        self.skip();
        let from = self.at;
        if matches!(self.bytes.get(self.at), Some(b'+' | b'-')) {
            self.at += 1;
        }
        let mut digits = self.digits();
        if self.bytes.get(self.at) == Some(&b'.') {
            self.at += 1;
            digits += self.digits();
        }
        if digits == 0 {
            self.at = from;
            return Err(self.fail("a number was expected"));
        }
        if matches!(self.bytes.get(self.at), Some(b'e' | b'E')) {
            let mark = self.at;
            self.at += 1;
            if matches!(self.bytes.get(self.at), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                self.at = mark;
            }
        }
        std::str::from_utf8(&self.bytes[from..self.at])
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|v| v.abs() <= MAX_NUMBER)
            .ok_or(PathError { at: from, reason: "the number is out of range" })
    }

    /// Arc flags are one character and may touch the next number, as in `a1 1 0 01 5 5`.
    fn flag(&mut self) -> Result<bool, PathError> {
        let value = match self.peek() {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(self.fail("an arc flag must be 0 or 1")),
        };
        self.at += 1;
        Ok(value)
    }

    fn point(&mut self, base: Pt) -> Result<Pt, PathError> {
        Ok([base[0] + self.number()?, base[1] + self.number()?])
    }
}

struct Pen {
    lines: Vec<Vec<Pt>>,
    line: Vec<Pt>,
    start: Pt,
    at: Pt,
    tolerance: f32,
}

impl Pen {
    fn finish(&mut self) {
        if self.line.len() > 1 {
            self.lines.push(std::mem::take(&mut self.line));
        } else {
            self.line.clear();
        }
    }

    fn line_to(&mut self, p: Pt) {
        if self.line.is_empty() {
            self.line.push(self.at);
        }
        self.line.push(p);
        self.at = p;
    }

    fn curve(&mut self, bend: f32, end: Pt, f: impl Fn(f32) -> Pt) {
        let n = (bend / self.tolerance).sqrt().ceil().clamp(1.0, MAX_SEGMENTS);
        for i in 1..n as usize {
            self.line_to(f(i as f32 / n));
        }
        self.line_to(end);
    }

    /// The distance between a curve and `n` equal steps along it is at most an eighth of
    /// the largest second derivative divided by n squared.
    fn quad(&mut self, c: Pt, end: Pt) {
        let a = self.at;
        let bend = second(a, c, end) / 4.0;
        self.curve(bend, end, |t| {
            let u = 1.0 - t;
            add(add(scale(a, u * u), scale(c, 2.0 * u * t)), scale(end, t * t))
        });
    }

    fn cubic(&mut self, c: Pt, d: Pt, end: Pt) {
        let a = self.at;
        let bend = second(a, c, d).max(second(c, d, end)) * 0.75;
        self.curve(bend, end, |t| {
            let u = 1.0 - t;
            add(add(scale(a, u * u * u), scale(c, 3.0 * u * u * t)), add(scale(d, 3.0 * u * t * t), scale(end, t * t * t)))
        });
    }

    /// Follows the conversion from end points to a centre in the SVG specification (F.6.5).
    fn arc(&mut self, radii: Pt, turn: f32, large: bool, sweep: bool, end: Pt) {
        let a = self.at;
        let (mut rx, mut ry) = (radii[0].abs(), radii[1].abs());
        if rx == 0.0 || ry == 0.0 || a == end {
            if a != end {
                self.line_to(end);
            }
            return;
        }
        let (sin, cos) = turn.to_radians().sin_cos();
        let half = scale(sub(a, end), 0.5);
        let x = cos * half[0] + sin * half[1];
        let y = -sin * half[0] + cos * half[1];
        let stretch = (x / rx).powi(2) + (y / ry).powi(2);
        if stretch > 1.0 {
            rx *= stretch.sqrt();
            ry *= stretch.sqrt();
        }
        let den = (rx * y).powi(2) + (ry * x).powi(2);
        let mut k = (((rx * ry).powi(2) - den) / den).max(0.0).sqrt();
        if large == sweep {
            k = -k;
        }
        let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
        let middle = scale(add(a, end), 0.5);
        let centre = [cos * cx - sin * cy + middle[0], sin * cx + cos * cy + middle[1]];
        let from = ((y - cy) / ry).atan2((x - cx) / rx);
        let to = ((-y - cy) / ry).atan2((-x - cx) / rx);
        let mut delta = to - from;
        let full = std::f32::consts::TAU;
        if sweep && delta < 0.0 {
            delta += full;
        } else if !sweep && delta > 0.0 {
            delta -= full;
        }
        let bend = rx.max(ry) * delta * delta / 8.0;
        self.curve(bend, end, |t| {
            let (s, c) = (from + delta * t).sin_cos();
            let (px, py) = (rx * c, ry * s);
            [centre[0] + cos * px - sin * py, centre[1] + sin * px + cos * py]
        });
    }
}

fn second(a: Pt, b: Pt, c: Pt) -> f32 {
    distance(add(a, c), scale(b, 2.0))
}

fn read(d: &str, tolerance: f32) -> (Vec<Vec<Pt>>, Option<PathError>) {
    let tolerance = if tolerance.is_finite() { tolerance.max(0.001) } else { 1.0 };
    let mut pen = Pen { lines: Vec::new(), line: Vec::new(), start: [0.0, 0.0], at: [0.0, 0.0], tolerance };
    let mut r = Reader { bytes: d.as_bytes(), at: 0 };
    let error = run(&mut r, &mut pen).err();
    pen.finish();
    (pen.lines, error)
}

fn run(r: &mut Reader<'_>, pen: &mut Pen) -> Result<(), PathError> {
    // The last control point, kept only when the last command was a curve of the same family.
    let mut last_cubic: Option<Pt> = None;
    let mut last_quad: Option<Pt> = None;
    let mut first = true;
    while let Some(b) = r.peek() {
        if !b.is_ascii_alphabetic() {
            return Err(r.fail("a command letter was expected"));
        }
        if first && !matches!(b, b'M' | b'm') {
            return Err(r.fail("path data must start with M"));
        }
        first = false;
        r.at += 1;
        let relative = b.is_ascii_lowercase();
        let mut command = b.to_ascii_uppercase();
        if command == b'Z' {
            if !pen.line.is_empty() && pen.at != pen.start {
                pen.line_to(pen.start);
            }
            pen.finish();
            pen.at = pen.start;
            last_cubic = None;
            last_quad = None;
            continue;
        }
        loop {
            let base = if relative { pen.at } else { [0.0, 0.0] };
            let (mut cubic, mut quad) = (None, None);
            match command {
                b'M' => {
                    let p = r.point(base)?;
                    pen.finish();
                    pen.start = p;
                    pen.at = p;
                    // Further pairs after a move are lines.
                    command = b'L';
                }
                b'L' => {
                    let p = r.point(base)?;
                    pen.line_to(p);
                }
                b'H' => {
                    let x = base[0] + r.number()?;
                    pen.line_to([x, pen.at[1]]);
                }
                b'V' => {
                    let y = base[1] + r.number()?;
                    pen.line_to([pen.at[0], y]);
                }
                b'Q' => {
                    let (c, p) = (r.point(base)?, r.point(base)?);
                    pen.quad(c, p);
                    quad = Some(c);
                }
                b'T' => {
                    let c = mirror(last_quad, pen.at);
                    let p = r.point(base)?;
                    pen.quad(c, p);
                    quad = Some(c);
                }
                b'C' => {
                    let (c, e, p) = (r.point(base)?, r.point(base)?, r.point(base)?);
                    pen.cubic(c, e, p);
                    cubic = Some(e);
                }
                b'S' => {
                    let c = mirror(last_cubic, pen.at);
                    let (e, p) = (r.point(base)?, r.point(base)?);
                    pen.cubic(c, e, p);
                    cubic = Some(e);
                }
                b'A' => {
                    let radii = [r.number()?, r.number()?];
                    let turn = r.number()?;
                    let (large, sweep) = (r.flag()?, r.flag()?);
                    let p = r.point(base)?;
                    pen.arc(radii, turn, large, sweep, p);
                }
                _ => {
                    r.at -= 1;
                    return Err(r.fail("unknown command"));
                }
            }
            last_cubic = cubic;
            last_quad = quad;
            match r.peek() {
                Some(b'0'..=b'9' | b'+' | b'-' | b'.') => {}
                _ => break,
            }
        }
    }
    Ok(())
}

fn mirror(control: Option<Pt>, at: Pt) -> Pt {
    control.map_or(at, |c| sub(scale(at, 2.0), c))
}

/// A square canvas showing the glyph square. `size` is the width of the canvas in pixels and
/// `pad` is the empty space on each side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub size: f32,
    pub pad: f32,
}

impl View {
    /// Pixels per glyph unit.
    pub fn scale(&self) -> f32 {
        // A padding larger than the canvas would give a negative scale and mirror the glyph.
        ((self.size - 2.0 * self.pad) / BOX).max(1e-6)
    }

    /// Glyph coordinates to canvas pixels, where y points down.
    pub fn glyph_to_px(&self, p: Pt) -> Pt {
        let s = self.scale();
        [self.pad + p[0] * s, self.pad + (TOP - p[1]) * s]
    }

    /// Canvas pixels to glyph coordinates.
    pub fn px_to_glyph(&self, p: Pt) -> Pt {
        let s = self.scale();
        [(p[0] - self.pad) / s, TOP - (p[1] - self.pad) / s]
    }
}

/// Every point from glyph coordinates to pixels.
pub fn to_screen(points: &[Pt], view: &View) -> Vec<Pt> {
    points.iter().map(|p| view.glyph_to_px(*p)).collect()
}

/// Every point from pixels to glyph coordinates.
pub fn to_glyph(points: &[Pt], view: &View) -> Vec<Pt> {
    points.iter().map(|p| view.px_to_glyph(*p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::bbox;

    fn one(d: &str) -> Vec<Pt> {
        let mut lines = parse(d, 0.1).expect("valid path");
        assert_eq!(lines.len(), 1, "{d}");
        lines.remove(0)
    }

    fn near(a: Pt, b: Pt) -> bool {
        distance(a, b) < 0.15
    }

    #[test]
    fn lines_in_both_cases_and_repeated() {
        let want = vec![[10.0, 10.0], [20.0, 10.0], [20.0, 30.0], [5.0, 30.0], [10.0, 10.0]];
        assert_eq!(one("M10 10L20,10 20 30 5 30Z"), want);
        assert_eq!(one("m10,10 10,0 0,20-15 0z"), want);
        assert_eq!(one("M10 10H20V30H5Z"), want);
        assert_eq!(one("M10 10h10v20h-15z"), want);
        assert_eq!(one("M.5.5 1.5-2e1"), vec![[0.5, 0.5], [1.5, -20.0]]);
    }

    #[test]
    fn several_subpaths_and_drawing_after_close() {
        let lines = parse("M0 0H10V10Z M20 20h5v5z l1 1", 1.0).expect("valid");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2], vec![[20.0, 20.0], [21.0, 21.0]]);
    }

    #[test]
    fn curves_pass_through_known_points() {
        let q = one("M0 0Q50 100 100 0");
        assert!(q.iter().any(|p| near(*p, [50.0, 50.0])) || near_line(&q, [50.0, 50.0]));
        let c = one("M0 0C0 100 100 100 100 0");
        assert!(near_line(&c, [50.0, 75.0]));
        // S and T mirror the last control point.
        let s = one("M0 0C0 100 100 100 100 0S200-100 200 0");
        assert!(near_line(&s, [150.0, -75.0]));
        let t = one("M0 0q50 100 100 0t100 0");
        assert!(near_line(&t, [150.0, -50.0]));
        // Without a curve before it, T uses the current point and is a straight line.
        let flat = one("M0 0L100 0T200 0");
        assert!(flat.iter().all(|p| p[1] == 0.0));
    }

    fn near_line(line: &[Pt], p: Pt) -> bool {
        crate::geom::polyline_distance(p, line) < 0.15
    }

    #[test]
    fn arcs_follow_the_circle() {
        for d in ["M0 0A50 50 0 0 1 100 0", "m0 0a50 50 0 01100 0"] {
            let a = one(d);
            assert!(a.iter().all(|p| (distance(*p, [50.0, 0.0]) - 50.0).abs() < 0.1));
            assert!(near_line(&a, [50.0, -50.0]), "{d}");
        }
        assert!(near_line(&one("M0 0A50 50 0 0 0 100 0"), [50.0, 50.0]));
        // Three quarters of a circle.
        let big = one("M50 0A50 50 0 1 1 0-50");
        let b = bbox(&big).expect("points");
        assert!((b.width() - 100.0).abs() < 0.5 && (b.height() - 100.0).abs() < 0.5);
        // Radii that are too small grow to fit.
        assert!(near_line(&one("M0 0A1 1 0 0 1 100 0"), [50.0, -50.0]));
    }

    #[test]
    fn tolerance_changes_the_number_of_points() {
        let d = "M0 0C0 1000 1000 1000 1000 0";
        let fine = parse(d, 0.1).expect("valid")[0].len();
        let coarse = parse(d, 10.0).expect("valid")[0].len();
        assert!(fine > coarse * 3, "{fine} {coarse}");
    }

    #[test]
    fn errors_name_the_place() {
        assert_eq!(parse("L1 1", 1.0).expect_err("no move").at, 0);
        assert_eq!(parse("M0 0L5", 1.0).expect_err("half a point").at, 6);
        assert_eq!(parse("M0 0X5 5", 1.0).expect_err("bad letter").at, 4);
        assert!(parse("M0 0 1e99 0", 1.0).is_err());
        assert!(parse("M0 0A5 5 0 2 0 9 9", 1.0).is_err());
        assert_eq!(flatten("M0 0L5 5L6", 1.0), vec![vec![[0.0, 0.0], [5.0, 5.0]]]);
        assert_eq!(parse("", 1.0), Ok(vec![]));
        assert!(parse("M0 0字", 1.0).is_err());
    }

    #[test]
    fn view_maps_the_box_to_the_canvas() {
        let v = View { size: 300.0, pad: 22.0 };
        assert_eq!(v.glyph_to_px([0.0, 900.0]), [22.0, 22.0]);
        assert_eq!(v.glyph_to_px([1024.0, -124.0]), [278.0, 278.0]);
        let p = [188.0, 475.0];
        assert!(near(v.px_to_glyph(v.glyph_to_px(p)), p));
        assert!(near(to_glyph(&to_screen(&[p], &v), &v)[0], p));
    }

    #[test]
    fn svg_text_reads_back() {
        let pts = vec![[1.0, 2.5], [-3.25, 4.0], [1.0, 2.5]];
        assert_eq!(to_svg(&pts, false), "M1 2.5L-3.25 4L1 2.5");
        assert_eq!(one(&to_svg(&pts, true)), pts);
        assert_eq!(number(-0.001), "0");
    }
}
