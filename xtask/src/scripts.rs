//! `cargo xtask scripts`: traces characters in older scripts from pictures of old works.
//!
//! `xtask/scripts-manifest.json` lists the works, their pictures and, for every character, the
//! rectangle of a picture that holds it. This command downloads the pictures, checks them,
//! separates ink from paper, follows the edge of the ink, turns it into curves and writes
//! `packs/scripts.json`. The same pictures always give the same file.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use ts_packs::{ScriptChar, ScriptForm, ScriptPack, ScriptWork, StrokeData};

type Res<T> = Result<T, String>;
type Pt = [f64; 2];
/// Start, two control points and end.
type Curve = [Pt; 4];

const MANIFEST: &str = "xtask/scripts-manifest.json";
/// The scripts in the order in which a character's forms are written.
const SCRIPTS: [&str; 4] = ["running", "cursive", "clerical", "seal"];
/// Largest size of the pack in bytes. An applet loads the whole file.
const LIMIT: usize = 150_000;

/// Largest distance between the edge of the ink and the curves, in stroke coordinates.
const TOLERANCE: f64 = 3.5;
/// An outline that turns by more than this many degrees within the window has a corner there.
const CORNER: f64 = 52.0;
/// Length of the window on each side of a point in which a corner is looked for: at least this
/// many pixels, because blur rounds every corner, and at least this far in stroke coordinates.
const WINDOW: (f64, f64) = (2.5, 22.0);
/// Pieces of ink and holes smaller than this share of the ink are left out.
const SPECK: f64 = 0.006;
/// A form may be this much longer than the regular form of the character.
const LONGEST: f64 = 1.12;
/// Left, bottom, right and top edge of the room for a form.
const ROOM: [f64; 4] = [32.0, -92.0, 992.0, 868.0];

// ---------------------------------------------------------------- manifest

#[derive(Deserialize)]
struct Manifest {
    works: Vec<Work>,
    images: Vec<Image>,
    glyphs: Vec<Glyph>,
}

/// A work as the pack describes it, and how its pictures have to be read.
#[derive(Deserialize)]
struct Work {
    #[serde(flatten)]
    about: ScriptWork,
    /// Rubbings show light characters on a dark ground.
    #[serde(default)]
    light: bool,
    /// Measure brightness in red light only. Red seals then look like paper.
    #[serde(default)]
    red: bool,
    /// Blur against grain in the picture, as the standard deviation in pixels.
    smooth: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    id: String,
    work: String,
    url: String,
    /// First byte and length of the picture when the address is a book of many pages. The PDF
    /// files used here hold complete JPEG and JPEG 2000 files, so a page can be taken alone.
    part: Option<[u64; 2]>,
    /// Of the picture, not of the book.
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Glyph {
    c: String,
    image: String,
    /// Left, top, right and bottom edge in the picture, in pixels.
    #[serde(rename = "box")]
    area: [usize; 4],
    /// Share of ink, 0 to 1, from which a pixel belongs to the character.
    #[serde(default = "half")]
    threshold: f64,
    /// Replaces the value of the work.
    smooth: Option<f64>,
    /// Replaces [`SPECK`].
    speck: Option<f64>,
    /// Polygons in picture pixels that are taken as paper: damage, seals and other strokes.
    #[serde(default)]
    cut: Vec<Vec<Pt>>,
    /// Polygons in picture pixels that are taken as ink, where damage has broken a stroke.
    #[serde(default)]
    add: Vec<Vec<Pt>>,
    /// The words around the character, which show that it is this one, and any repair.
    #[allow(dead_code)] // For readers of the manifest.
    note: String,
}

fn half() -> f64 {
    0.5
}

// ---------------------------------------------------------------- files

fn read(p: &Path) -> Res<String> {
    fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn run(cmd: &mut Command) -> Res<Vec<u8>> {
    let out = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if out.status.success() { Ok(out.stdout) } else { Err(format!("{cmd:?}: {}", String::from_utf8_lossy(&out.stderr))) }
}

/// Downloads a picture unless it is there already, and compares its checksum.
fn fetch(folder: &Path, image: &Image) -> Res<PathBuf> {
    let file = folder.join(&image.id);
    if !file.exists() {
        println!("downloading {}", image.id);
        // A download that stops halfway must not be taken for the file the next time.
        let part = folder.join(format!("{}.part", image.id));
        let mut curl = Command::new("curl");
        curl.args(["-sSfL", "--retry", "3", "-A", "Mozilla/5.0 (compatible; curl)", "-o"]).arg(&part);
        if let Some([first, length]) = image.part {
            curl.args(["-r", &format!("{first}-{}", first + length - 1)]);
        }
        run(curl.arg(&image.url))?;
        fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let out = run(Command::new("shasum").args(["-a", "256"]).arg(&file))?;
    if String::from_utf8_lossy(&out).starts_with(&image.sha256) {
        Ok(file)
    } else {
        Err(format!(
            "{} is not the picture that {MANIFEST} describes. Delete it to download it again. If the source has \
             a new picture, look at every character taken from it before you record the new checksum.",
            file.display()
        ))
    }
}

/// A decoded picture with 8 bits for each channel.
struct Picture {
    width: usize,
    height: usize,
    channels: usize,
    data: Vec<u8>,
}

impl Picture {
    fn open(path: &Path) -> Res<Picture> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let picture = if bytes.starts_with(&[0xff, 0xd8]) { Self::jpeg(&bytes) } else { Self::jpeg2000(&bytes) };
        let picture = picture.map_err(|e| format!("{}: {e}", path.display()))?;
        if picture.data.len() == picture.width * picture.height * picture.channels {
            Ok(picture)
        } else {
            Err(format!("{}: the size of the decoded picture is wrong", path.display()))
        }
    }

    fn jpeg(bytes: &[u8]) -> Res<Picture> {
        let mut decoder = jpeg_decoder::Decoder::new(bytes);
        let data = decoder.decode().map_err(|e| e.to_string())?;
        let info = decoder.info().ok_or("the picture has no size")?;
        let channels = match info.pixel_format {
            jpeg_decoder::PixelFormat::L8 => 1,
            jpeg_decoder::PixelFormat::RGB24 => 3,
            other => return Err(format!("the colours are stored as {other:?}")),
        };
        Ok(Picture { width: info.width.into(), height: info.height.into(), channels, data })
    }

    fn jpeg2000(bytes: &[u8]) -> Res<Picture> {
        use hayro_jpeg2000::{DecodeSettings, DecoderContext, Image};
        let image = Image::new(bytes, &DecodeSettings::default()).map_err(|e| e.to_string())?;
        let mut context = DecoderContext::default();
        let decoded = image.decode(&mut context).map_err(|e| e.to_string())?;
        let data = decoded.data_u8().map_err(|e| format!("{e:?}"))?;
        let channels = decoded.components().len();
        Ok(Picture { width: image.width() as usize, height: image.height() as usize, channels, data })
    }

    /// Brightness of a pixel, 0 to 255.
    fn brightness(&self, x: usize, y: usize, red: bool) -> f64 {
        let i = (y * self.width + x) * self.channels;
        let p = &self.data[i..i + self.channels];
        match p {
            [r, _, _, ..] if red => f64::from(*r),
            [r, g, b, ..] => 0.299 * f64::from(*r) + 0.587 * f64::from(*g) + 0.114 * f64::from(*b),
            _ => f64::from(p[0]),
        }
    }
}

// ---------------------------------------------------------------- ink

/// The part of a picture that holds one character: 0 is paper and 1 is ink.
struct Cutout {
    width: usize,
    height: usize,
    ink: Vec<f64>,
}

/// The mean brightness of the dark and of the light pixels. The line between the two groups is
/// where their difference accounts for most of the variation (Otsu's method).
fn two_levels(values: &[f64]) -> Res<(f64, f64)> {
    let mut count = [0.0_f64; 256];
    for v in values {
        count[v.round().clamp(0.0, 255.0) as usize] += 1.0;
    }
    let all: f64 = count.iter().sum();
    let sum: f64 = count.iter().enumerate().map(|(i, n)| i as f64 * n).sum();
    let (mut below, mut sum_below) = (0.0, 0.0);
    let (mut best, mut levels) = (-1.0, (0.0, 0.0));
    for (i, n) in count.iter().enumerate() {
        below += n;
        sum_below += i as f64 * n;
        if below == 0.0 || below == all {
            continue;
        }
        let (dark, light) = (sum_below / below, (sum - sum_below) / (all - below));
        let between = below * (all - below) * (light - dark).powi(2);
        if between > best {
            (best, levels) = (between, (dark, light));
        }
    }
    if levels.1 - levels.0 < 40.0 { Err("ink and paper have almost the same brightness".into()) } else { Ok(levels) }
}

fn inside(p: Pt, polygon: &[Pt]) -> bool {
    let mut odd = false;
    for (i, b) in polygon.iter().enumerate() {
        let a = polygon[(i + polygon.len() - 1) % polygon.len()];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

impl Cutout {
    fn new(picture: &Picture, glyph: &Glyph, work: &Work) -> Res<Cutout> {
        let [left, top, right, bottom] = glyph.area;
        if left >= right || top >= bottom || right > picture.width || bottom > picture.height {
            return Err(format!("the rectangle is not inside the picture of {} by {} pixels", picture.width, picture.height));
        }
        let (width, height) = (right - left, bottom - top);
        let pixels = || (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y)));
        let within = |(x, y): (usize, usize), list: &[Vec<Pt>]| list.iter().any(|p| inside([x as f64 + 0.5, y as f64 + 0.5], p));
        // What is cut away may be a bright paper edge, which must not count as ink of a rubbing.
        let seen: Vec<f64> = pixels().filter(|p| !within(*p, &glyph.cut)).map(|(x, y)| picture.brightness(x, y, work.red)).collect();
        let (dark, light) = two_levels(&seen)?;
        let (paper, full) = if work.light { (dark, light) } else { (light, dark) };
        let ink = pixels().map(|at| {
            if within(at, &glyph.cut) {
                0.0
            } else if within(at, &glyph.add) {
                1.0
            } else {
                ((picture.brightness(at.0, at.1, work.red) - paper) / (full - paper)).clamp(0.0, 1.0)
            }
        });
        let mut cutout = Cutout { width, height, ink: ink.collect() };
        cutout.blur(glyph.smooth.unwrap_or(work.smooth));
        Ok(cutout)
    }

    fn blur(&mut self, deviation: f64) {
        if deviation <= 0.0 {
            return;
        }
        let reach = (3.0 * deviation).ceil() as isize;
        let weights: Vec<f64> = (-reach..=reach).map(|i| (-0.5 * (i as f64 / deviation).powi(2)).exp()).collect();
        let total: f64 = weights.iter().sum();
        let (w, h) = (self.width, self.height);
        for (length, lines, step, next) in [(w, h, 1, w), (h, w, w, 1)] {
            for line in 0..lines {
                let at = |i: usize| line * next + i * step;
                let before: Vec<f64> = (0..length).map(|i| self.ink[at(i)]).collect();
                for i in 0..length {
                    let near = |k: usize| before[(i as isize + k as isize - reach).clamp(0, length as isize - 1) as usize];
                    self.ink[at(i)] = weights.iter().enumerate().map(|(k, w)| w * near(k)).sum::<f64>() / total;
                }
            }
        }
    }

    /// Groups of touching pixels that are ink, or that are paper. Pixels that touch at a corner
    /// belong together when they are ink and apart when they are paper, as in [`outlines`].
    fn pieces(&self, threshold: f64, ink: bool) -> Vec<Vec<usize>> {
        let (w, h) = (self.width as isize, self.height as isize);
        let wanted = |i: usize| (self.ink[i] >= threshold) == ink;
        let mut seen = vec![false; self.ink.len()];
        let mut out = Vec::new();
        for start in 0..self.ink.len() {
            if seen[start] || !wanted(start) {
                continue;
            }
            seen[start] = true;
            let (mut piece, mut next) = (vec![start], 0);
            while let Some(&i) = piece.get(next) {
                next += 1;
                let (x, y) = (i as isize % w, i as isize / w);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h || (!ink && dx != 0 && dy != 0) {
                        continue;
                    }
                    let n = (ny * w + nx) as usize;
                    if !seen[n] && wanted(n) {
                        seen[n] = true;
                        piece.push(n);
                    }
                }
            }
            out.push(piece);
        }
        out
    }

    /// Leaves out specks, small holes and what comes in over the edge of the rectangle, which
    /// belongs to a neighbour. Returns how many pieces and holes went.
    fn tidy(&mut self, threshold: f64, speck: f64) -> Res<[usize; 2]> {
        let (w, h) = (self.width, self.height);
        let at_edge = |piece: &[usize]| piece.iter().any(|i| i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1);
        let pieces = self.pieces(threshold, true);
        let largest = pieces.iter().max_by_key(|p| p.len()).ok_or("there is no ink in the rectangle")?;
        if at_edge(largest) {
            return Err("the largest piece of ink runs over the edge of the rectangle".into());
        }
        let ink: usize = pieces.iter().filter(|p| !at_edge(p)).map(Vec::len).sum();
        let small = |piece: &[usize]| (piece.len() as f64) < speck * ink as f64;
        let mut gone = [0, 0];
        for piece in pieces.iter().filter(|p| at_edge(p) || small(p)) {
            piece.iter().for_each(|i| self.ink[*i] = 0.0);
            gone[0] += 1;
        }
        for hole in self.pieces(threshold, false).iter().filter(|p| !at_edge(p) && small(p)) {
            hole.iter().for_each(|i| self.ink[*i] = 1.0);
            gone[1] += 1;
        }
        Ok(gone)
    }

    /// The edges of the ink as closed lines in pixels, measured from the corner of the cutout.
    /// Between two pixels the edge lies where the ink would reach the threshold. All lines have
    /// the ink on the same side, so a hole runs the other way round than the outline around it.
    fn outlines(&self, threshold: f64) -> Vec<Vec<Pt>> {
        // One row of paper all around closes every line.
        let (w, h) = (self.width + 2, self.height + 2);
        let ink = |x: usize, y: usize| if x == 0 || y == 0 || x == w - 1 || y == h - 1 { 0.0 } else { self.ink[(y - 1) * self.width + x - 1] };
        // An edge between two pixels has the number of its first pixel, doubled, and one more
        // when it goes down instead of to the right.
        let mut next = vec![usize::MAX; w * h * 2];
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let around = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(x, y)| ink(x, y) >= threshold);
                let edges = [2 * (y * w + x), 2 * (y * w + x + 1) + 1, 2 * ((y + 1) * w + x), 2 * (y * w + x) + 1];
                // Going round the four pixels, each place where ink ends is joined to the next
                // place where it begins. This also joins ink that touches at a corner only.
                for i in (0..4).filter(|i| around[*i] && !around[(i + 1) % 4]) {
                    let begins = (1..4).map(|k| (i + k) % 4).find(|k| !around[*k] && around[(k + 1) % 4]);
                    next[edges[i]] = begins.map_or(usize::MAX, |k| edges[k]);
                }
            }
        }
        let place = |edge: usize| {
            let (x, y) = ((edge / 2) % w, (edge / 2) / w);
            let (dx, dy) = if edge % 2 == 1 { (0, 1) } else { (1, 0) };
            let (a, b) = (ink(x, y), ink(x + dx, y + dy));
            let t = (threshold - a) / (b - a);
            // The middle of pixel 1 here is half a pixel from the corner of the cutout.
            [x as f64 - 0.5 + t * dx as f64, y as f64 - 0.5 + t * dy as f64]
        };
        let mut out = Vec::new();
        for start in 0..next.len() {
            let mut line = Vec::new();
            let mut edge = start;
            while next[edge] != usize::MAX {
                line.push(place(edge));
                edge = std::mem::replace(&mut next[edge], usize::MAX);
            }
            if line.len() > 2 {
                out.push(line);
            }
        }
        out
    }
}

// ---------------------------------------------------------------- curves

fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}

fn times(a: Pt, k: f64) -> Pt {
    [a[0] * k, a[1] * k]
}

fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(a: Pt) -> Pt {
    let length = a[0].hypot(a[1]);
    if length > 0.0 { times(a, 1.0 / length) } else { a }
}

fn distance(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The angle between two directions in degrees, 0 to 180.
fn angle(a: Pt, b: Pt) -> f64 {
    (a[0] * b[1] - a[1] * b[0]).atan2(dot(a, b)).abs().to_degrees()
}

/// The same closed line with points at equal distances of about `step`.
fn even(line: &[Pt], step: f64) -> Vec<Pt> {
    let ends = |i: usize| (line[i], line[(i + 1) % line.len()]);
    let length: f64 = (0..line.len()).map(|i| distance(ends(i).0, ends(i).1)).sum();
    let count = (length / step).round().max(8.0);
    let step = length / count;
    let mut out = Vec::with_capacity(count as usize);
    let mut due = 0.0;
    for i in 0..line.len() {
        let (a, b) = ends(i);
        let d = distance(a, b);
        while due < d && out.len() < count as usize {
            out.push(add(a, times(sub(b, a), due / d)));
            due += step;
        }
        due -= d;
    }
    out
}

/// The points at which a closed line has a corner, in order. `window` is a number of points.
fn corners(line: &[Pt], window: usize) -> Vec<usize> {
    let n = line.len();
    let turn: Vec<f64> = (0..n)
        .map(|i| {
            let (before, after) = (line[(i + n - window % n) % n], line[(i + window) % n]);
            angle(sub(line[i], before), sub(after, line[i]))
        })
        .collect();
    let highest = |i: usize| {
        (1..=window).all(|k| {
            // Of two equal points the first is taken.
            turn[i] >= turn[(i + k) % n] && turn[i] > turn[(i + n - k % n) % n]
        })
    };
    (0..n).filter(|i| turn[*i] > CORNER && highest(*i)).collect()
}

fn point_on(c: &Curve, t: f64) -> Pt {
    let u = 1.0 - t;
    let parts = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    c.iter().zip(parts).fold([0.0, 0.0], |sum, (p, k)| add(sum, times(*p, k)))
}

/// The curve with the given ends and end directions that is closest to the points `p`, when
/// each point belongs to the place `t` on the curve (least squares, after Schneider).
fn closest(p: &[Pt], t: &[f64], from: Pt, to: Pt) -> Curve {
    let (a, b) = (p[0], p[p.len() - 1]);
    let (mut c, mut x) = ([[0.0; 2]; 2], [0.0; 2]);
    for (p, t) in p.iter().zip(t) {
        let u = 1.0 - t;
        let (b1, b2) = (3.0 * u * u * t, 3.0 * u * t * t);
        let (h1, h2) = (times(from, b1), times(to, b2));
        c[0][0] += dot(h1, h1);
        c[0][1] += dot(h1, h2);
        c[1][1] += dot(h2, h2);
        let rest = sub(*p, add(times(a, u * u * u + b1), times(b, t * t * t + b2)));
        x[0] += dot(h1, rest);
        x[1] += dot(h2, rest);
    }
    c[1][0] = c[0][1];
    let chord = distance(a, b);
    let length: f64 = p.windows(2).map(|w| distance(w[0], w[1])).sum();
    let whole = c[0][0] * c[1][1] - c[0][1] * c[1][0];
    let reach = if whole.abs() > 1e-12 {
        [(x[0] * c[1][1] - x[1] * c[0][1]) / whole, (c[0][0] * x[1] - c[1][0] * x[0]) / whole]
    } else {
        [0.0, 0.0]
    };
    // A control point behind the end, or far away, would make a loop.
    let good = reach.iter().all(|r| *r > chord * 0.01 && *r < length);
    let [r, s] = if good { reach } else { [chord / 3.0; 2] };
    [a, add(a, times(from, r)), add(b, times(to, s)), b]
}

/// Moves each place towards the point of the curve that is nearest to its point (one step of
/// Newton's method).
fn closer(p: &[Pt], t: &mut [f64], c: &Curve) {
    let first: Vec<Pt> = c.windows(2).map(|w| times(sub(w[1], w[0]), 3.0)).collect();
    let second: Vec<Pt> = first.windows(2).map(|w| times(sub(w[1], w[0]), 2.0)).collect();
    for (p, t) in p.iter().zip(t.iter_mut()) {
        let u = 1.0 - *t;
        let d = sub(point_on(c, *t), *p);
        let v = add(add(times(first[0], u * u), times(first[1], 2.0 * u * *t)), times(first[2], *t * *t));
        let a = add(times(second[0], u), times(second[1], *t));
        let below = dot(v, v) + dot(d, a);
        if below.abs() > 1e-12 {
            *t = (*t - dot(d, v) / below).clamp(0.0, 1.0);
        }
    }
}

/// One curve along all the points `p`, with the largest distance from it, or the number of the
/// point where the line should be divided when no curve stays within `tolerance`.
fn one_curve(p: &[Pt], from: Pt, to: Pt, tolerance: f64) -> Result<(Curve, f64), usize> {
    let last = p.len() - 1;
    let length: f64 = p.windows(2).map(|w| distance(w[0], w[1])).sum();
    if last < 2 || length == 0.0 {
        let third = distance(p[0], p[last]) / 3.0;
        return Ok(([p[0], add(p[0], times(from, third)), add(p[last], times(to, third)), p[last]], 0.0));
    }
    let mut gone = 0.0;
    let mut t = vec![0.0];
    for w in p.windows(2) {
        gone += distance(w[0], w[1]);
        t.push(gone / length);
    }
    let mut split = last / 2;
    for _ in 0..16 {
        let curve = closest(p, &t, from, to);
        let far = p.iter().zip(&t).map(|(p, t)| distance(*p, point_on(&curve, *t)));
        let (at, worst) = far.enumerate().fold((0, -1.0), |best, (i, d)| if d > best.1 { (i, d) } else { best });
        if worst <= tolerance {
            return Ok((curve, worst));
        }
        split = at.clamp(1, last - 1);
        if worst > tolerance * 8.0 {
            break;
        }
        closer(p, &mut t, &curve);
    }
    Err(split)
}

/// A stretch of an outline between two corners.
struct Stretch<'a> {
    p: &'a [Pt],
    /// Direction into the stretch at its start and at its end.
    from: Pt,
    to: Pt,
    /// Number of points on each side that give the direction where two curves meet.
    reach: usize,
    tolerance: f64,
}

impl Stretch<'_> {
    fn curve(&self, a: usize, b: usize) -> Result<(Curve, f64), usize> {
        let last = self.p.len() - 1;
        let along = |i: usize| unit(sub(self.p[(i + self.reach).min(last)], self.p[i.saturating_sub(self.reach)]));
        let from = if a == 0 { self.from } else { along(a) };
        let to = if b == last { self.to } else { times(along(b), -1.0) };
        one_curve(&self.p[a..=b], from, to, self.tolerance).map_err(|i| a + i)
    }

    /// Divides the part from `a` to `b` until a curve fits every piece.
    fn divide(&self, a: usize, b: usize, ends: &mut Vec<usize>) {
        match self.curve(a, b) {
            Ok(_) => ends.push(b),
            Err(i) => {
                self.divide(a, i, ends);
                self.divide(i, b, ends);
            }
        }
    }

    /// As few curves as possible, without trying every division: the stretch is divided where
    /// a curve fits worst, and then neighbours are joined again wherever one curve is enough.
    fn curves(&self) -> Vec<Curve> {
        let mut ends = vec![0];
        self.divide(0, self.p.len() - 1, &mut ends);
        loop {
            let joined = (1..ends.len() - 1).filter_map(|i| Some((i, self.curve(ends[i - 1], ends[i + 1]).ok()?.1)));
            let Some((i, _)) = joined.min_by(|a, b| a.1.total_cmp(&b.1)) else { break };
            ends.remove(i);
        }
        ends.windows(2).filter_map(|w| Some(self.curve(w[0], w[1]).ok()?.0)).collect()
    }
}

/// The closed line as curves that meet smoothly everywhere except at its corners.
fn curves(line: &[Pt], window: usize, tolerance: f64) -> Vec<Curve> {
    let n = line.len();
    let window = window.clamp(2, (n / 4).max(2));
    let reach = (window / 2).max(2);
    let mut marks = corners(line, window);
    let smooth = marks.is_empty();
    if smooth {
        // The start may be anywhere. The highest point is the same in every run.
        let highest = (0..n).max_by(|a, b| line[*a][1].total_cmp(&line[*b][1]).then(b.cmp(a)));
        marks.extend(highest);
    }
    let mut out = Vec::new();
    for (i, start) in marks.iter().enumerate() {
        let end = marks.get(i + 1).map_or(marks[0] + n, |m| *m);
        let p: Vec<Pt> = (*start..=end).map(|k| line[k % n]).collect();
        let last = p.len() - 1;
        let (from, to) = if smooth {
            let along = unit(sub(line[(start + reach) % n], line[(start + n - reach) % n]));
            (along, times(along, -1.0))
        } else {
            (unit(sub(p[reach.min(last)], p[0])), unit(sub(p[last - reach.min(last)], p[last])))
        };
        out.extend(Stretch { p: &p, from, to, reach, tolerance }.curves());
    }
    out
}

// ---------------------------------------------------------------- path data

/// Path data with whole numbers, and the number of points in it, control points included.
fn path_data(shapes: &[Vec<Curve>]) -> (String, usize) {
    let whole = |p: Pt| [p[0].round() as i32, p[1].round() as i32];
    let mut d = String::new();
    let mut points = 0;
    for shape in shapes {
        let mut command = 'M';
        let mut put = |d: &mut String, name: char, list: &[[i32; 2]]| {
            // A command letter holds for all the numbers that follow it.
            let mut apart = command == name;
            if command != name || name == 'M' {
                d.push(name);
                apart = false;
            }
            command = name;
            for v in list.iter().flatten() {
                if apart && *v >= 0 {
                    d.push(' ');
                }
                d.push_str(&v.to_string());
                apart = true;
            }
            points += list.len();
        };
        let start = whole(shape[0][0]);
        put(&mut d, 'M', &[start]);
        let mut at = start;
        for (i, curve) in shape.iter().enumerate() {
            let [_, b, c, e] = curve.map(whole);
            let end = if i + 1 == shape.len() { start } else { e };
            if at == end {
                continue;
            }
            let side = |p: [i32; 2]| {
                let (x, y) = (f64::from(end[0] - at[0]), f64::from(end[1] - at[1]));
                let (u, v) = (f64::from(p[0] - at[0]), f64::from(p[1] - at[1]));
                (x * v - y * u).abs() / x.hypot(y)
            };
            if side(b) <= 1.0 && side(c) <= 1.0 {
                put(&mut d, 'L', &[end]);
            } else {
                put(&mut d, 'C', &[b, c, end]);
            }
            at = end;
        }
        d.push('Z');
    }
    (d, points)
}

// ---------------------------------------------------------------- size and place

/// Left, bottom, right and top edge of a set of points.
fn bounds(points: impl IntoIterator<Item = Pt>) -> [f64; 4] {
    points.into_iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

/// From picture pixels to stroke coordinates.
#[derive(Clone, Copy, Debug)]
struct Placement {
    scale: f64,
    /// This point of the cutout goes to `to`.
    from: Pt,
    to: Pt,
}

impl Placement {
    fn apply(&self, p: Pt) -> Pt {
        let d = times(sub(p, self.from), self.scale);
        [self.to[0] + d[0], self.to[1] - d[1]]
    }
}

/// Gives a form the visual size of the regular form and the same centre. Clerical forms are
/// wide and seal forms are tall, so neither the width nor the height alone can be made equal:
/// the scale lies between the one that makes the rectangles around both forms equal in area
/// and the one that makes their longer sides equal.
fn placement(form: [f64; 4], regular: [f64; 4]) -> Placement {
    let size = |b: [f64; 4]| (b[2] - b[0], b[3] - b[1]);
    let ((w, h), (rw, rh)) = (size(form), size(regular));
    let by_area = (rw * rh / (w * h)).sqrt();
    let by_side = rw.max(rh) / w.max(h);
    let scale = (by_area * by_side)
        .sqrt()
        .min(by_side * LONGEST)
        .min((ROOM[2] - ROOM[0]) / w)
        .min((ROOM[3] - ROOM[1]) / h);
    let middle = |i: usize, side: f64| {
        let half = side * scale / 2.0;
        ((regular[i] + regular[i + 2]) / 2.0).clamp(ROOM[i] + half, ROOM[i + 2] - half)
    };
    Placement { scale, from: [(form[0] + form[2]) / 2.0, (form[1] + form[3]) / 2.0], to: [middle(0, w), middle(1, h)] }
}

/// The rectangle around the regular form of a character.
fn regular_bounds(data: &StrokeData) -> Res<[f64; 4]> {
    let mut points = Vec::new();
    for d in &data.strokes {
        let lines = ts_ink::path::parse(d, 1.0).map_err(|e| e.to_string())?;
        points.extend(lines.into_iter().flatten().map(|p| p.map(f64::from)));
    }
    if points.is_empty() { Err("the regular form has no strokes".into()) } else { Ok(bounds(points)) }
}

fn stroke_data(root: &Path, c: &str) -> Res<StrokeData> {
    let packs = root.join("packs");
    let mut pack: BTreeMap<String, StrokeData> = serde_json::from_str(&read(&packs.join("strokes.json"))?).map_err(|e| format!("strokes.json: {e}"))?;
    if let Some(data) = pack.remove(c) {
        return Ok(data);
    }
    let code = c.chars().next().map_or(0, u32::from);
    let file = packs.join(format!("strokes/{code:x}.json"));
    serde_json::from_str(&read(&file)?).map_err(|e| format!("{}: {e}", file.display()))
}

// ---------------------------------------------------------------- command

/// Traces one character. Returns its path data and a line for the terminal.
fn trace(picture: &Picture, glyph: &Glyph, work: &Work, regular: [f64; 4]) -> Res<(String, String)> {
    let mut cutout = Cutout::new(picture, glyph, work)?;
    let gone = cutout.tidy(glyph.threshold, glyph.speck.unwrap_or(SPECK))?;
    let lines = cutout.outlines(glyph.threshold);
    let place = placement(bounds(lines.iter().flatten().copied()), regular);
    let step = place.scale * 0.5;
    let window = ((WINDOW.0 * place.scale).max(WINDOW.1) / step).round() as usize;
    let shapes: Vec<Vec<Curve>> = lines
        .iter()
        .map(|line| {
            let line: Vec<Pt> = line.iter().map(|p| place.apply(*p)).collect();
            curves(&even(&line, step), window, TOLERANCE)
        })
        .collect();
    let (d, points) = path_data(&shapes);
    let [left, top, ..] = glyph.area.map(|v| v as f64);
    let summary = format!(
        "{} {}: {points} points, {} outlines, {} bytes; left out {} pieces and {} holes; pixel {:.2} {:.2} at {:.2} {:.2}, scale {:.4}",
        glyph.c,
        work.about.script,
        shapes.len(),
        d.len(),
        gone[0],
        gone[1],
        place.from[0] + left,
        place.from[1] + top,
        place.to[0],
        place.to[1],
        place.scale
    );
    Ok((d, summary))
}

/// The pack with every work and every form on a line of its own.
fn by_line(pack: &ScriptPack) -> Res<String> {
    fn json(v: &impl Serialize) -> Res<String> {
        serde_json::to_string(v).map_err(|e| e.to_string())
    }
    let works = pack.works.iter().map(json).collect::<Res<Vec<_>>>()?.join(",\n");
    let mut chars = Vec::new();
    for c in &pack.chars {
        let forms = c.forms.iter().map(json).collect::<Res<Vec<_>>>()?.join(",\n");
        chars.push(format!("{{\"c\":{},\"forms\":[\n{forms}\n]}}", json(&c.c)?));
    }
    Ok(format!("{{\"version\":{},\n\"works\":[\n{works}\n],\n\"chars\":[\n{}\n]}}\n", pack.version, chars.join(",\n")))
}

/// Runs the command. `root` is the folder of the workspace.
pub fn scripts(root: &Path) -> Res<()> {
    let manifest: Manifest = serde_json::from_str(&read(&root.join(MANIFEST))?).map_err(|e| format!("{MANIFEST}: {e}"))?;
    let folder = root.join("target/sources/scripts");
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;

    let work = |id: &str| manifest.works.iter().find(|w| w.about.id == id).ok_or_else(|| format!("{MANIFEST}: no work has the id {id}"));
    let mut regular = BTreeMap::new();
    for glyph in &manifest.glyphs {
        if !manifest.images.iter().any(|i| i.id == glyph.image) {
            return Err(format!("{MANIFEST}: {} names the picture {}, which is not listed", glyph.c, glyph.image));
        }
        if !regular.contains_key(&glyph.c) {
            let bounds = stroke_data(root, &glyph.c).and_then(|d| regular_bounds(&d)).map_err(|e| format!("{}: {e}", glyph.c))?;
            regular.insert(glyph.c.clone(), bounds);
        }
    }
    let mut files = Vec::new();
    for image in &manifest.images {
        files.push((image, work(&image.work)?, fetch(&folder, image)?));
    }

    // Decoding takes most of the time, so the pictures are shared out between a few threads.
    let next = AtomicUsize::new(0);
    let one_thread = || {
        let mut out = Vec::new();
        while let Some((image, work, file)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            let picture = Picture::open(file);
            for (i, glyph) in manifest.glyphs.iter().enumerate().filter(|(_, g)| g.image == image.id) {
                let picture = picture.as_ref().map_err(String::clone);
                let traced = picture.and_then(|p| trace(p, glyph, work, regular[&glyph.c]));
                out.push((i, traced.map_err(|e| format!("{} in {}: {e}", glyph.c, image.id)), &work.about));
            }
        }
        out
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
    let mut traced: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads).map(|_| scope.spawn(one_thread)).collect();
        running.into_iter().map(|t| t.join().map_err(|_| "a thread stopped".to_string())).collect::<Res<Vec<_>>>()
    })?
    .into_iter()
    .flatten()
    .collect();
    traced.sort_by_key(|(i, ..)| *i);

    let mut errors = Vec::new();
    let mut chars: Vec<ScriptChar> = Vec::new();
    for (i, result, work) in traced {
        let d = match result {
            Ok((d, summary)) => {
                println!("{summary}");
                d
            }
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        let c = &manifest.glyphs[i].c;
        let form = ScriptForm { script: work.script.clone(), d, work: work.id.clone() };
        match chars.iter_mut().find(|e| e.c == *c) {
            Some(entry) => entry.forms.push(form),
            None => chars.push(ScriptChar { c: c.clone(), forms: vec![form] }),
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    for c in &mut chars {
        c.forms.sort_by_key(|f| SCRIPTS.iter().position(|s| *s == f.script));
    }
    let works = manifest.works.into_iter().map(|w| w.about).collect();
    let pack = by_line(&ScriptPack { version: 1, works, chars })?;
    if pack.len() > LIMIT {
        return Err(format!("packs/scripts.json would have {} bytes, and it must not have more than {LIMIT}", pack.len()));
    }
    let file = root.join("packs/scripts.json");
    fs::write(&file, &pack).map_err(|e| format!("{}: {e}", file.display()))?;
    println!("packs/scripts.json: {} bytes", pack.len());
    Ok(())
}
