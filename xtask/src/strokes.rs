//! `cargo xtask strokes`: builds the stroke, radical and writing packs.
//!
//! The outlines come from AnimCJK. Their order is checked against the stroke
//! sequences of Taiwan's CNS11643 data, stroke by stroke: the shape of each centre
//! line has to agree with the type CNS gives for that position. A character that
//! does not agree is left out, unless it is listed in [`REORDER`] or [`MINISTRY`]
//! with the order that was confirmed for it.
//!
//! `packs/writing.json` and the radical names in `packs/radicals.json` are written
//! by hand. This command fills in their computed fields and refuses to write when a
//! stroke index, a reading or a component does not match the data.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Res<T> = Result<T, String>;
/// A point in stroke coordinates.
pub type Pt = [f64; 2];

/// The day the extracted files were last changed. The Arphic licence asks for it.
const CHANGED: &str = "2026-12-17";

/// Downloads, with the checksum of the copy the packs were built from.
const SOURCES: &[(&str, &str, &str)] = &[
    (
        "animcjk-graphicsZhHant.txt",
        "https://raw.githubusercontent.com/parsimonhi/animCJK/5bcfadee2ecdea8f87bea22fef6985017b116191/graphicsZhHant.txt",
        "0ef2ff93d3b9724b6bb12d2d8c805bf075e911bd0c11e69b774339808e02c7c8",
    ),
    (
        "Properties.zip",
        "https://data.cns11643.gov.tw/opendata/Properties.zip",
        "dd5275cbb7a75a4f3211623f47c2e5f90c0bc9f312d0513711a8cc00bdfc62bb",
    ),
    (
        "MapingTables.zip",
        "https://data.cns11643.gov.tw/opendata/MapingTables.zip",
        "605cadc2074cb5399bf03a268ab1f66a52384f08acb27021178c13d041cb87d2",
    ),
    (
        "mmah-graphics.txt",
        "https://raw.githubusercontent.com/skishore/makemeahanzi/bddc96d41bef78427ed0e034e9f7e31d71fd1b92/graphics.txt",
        "a28c478b5178e98f67f510b2d52fde08a69dc664654ef43498253b9b764d46ee",
    ),
    (
        "Unihan.zip",
        "https://www.unicode.org/Public/18.0.0/ucd/Unihan.zip",
        "4c93ea9c1f636451729a840978f1667a53886af37ba854fdcce109721c63d43e",
    ),
];

/// Characters whose outlines are right but whose order in AnimCJK is not the Taiwan
/// order. The list gives the old stroke numbers, counted from 1, in their new order.
/// Every new order is the one shown by the Ministry of Education. It also agrees with
/// the CNS sequence, except for 聯, which is in [`MINISTRY`] too.
const REORDER: &[(char, &[usize])] = &[
    ('來', &[1, 6, 2, 3, 4, 5, 7, 8]),
    ('儀', &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 14]),
    ('圍', &[1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11, 12]),
    ('婆', &[1, 2, 3, 5, 4, 6, 7, 8, 9, 10, 11]),
    ('感', &[1, 2, 3, 4, 5, 6, 10, 11, 12, 13, 7, 8, 9]),
    ('房', &[1, 4, 2, 3, 5, 6, 7, 8]),
    ('昇', &[1, 2, 3, 4, 5, 7, 6, 8]),
    ('獻', &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 19]),
    ('皮', &[2, 1, 3, 4, 5]),
    ('聯', &[1, 2, 6, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]),
    ('衛', &[1, 2, 3, 5, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]),
    ('訊', &[1, 2, 3, 4, 5, 6, 7, 10, 8, 9]),
    ('識', &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 19, 18]),
    ('過', &[1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
    ('違', &[2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
    ('遍', &[1, 4, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
    ('邁', &[1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]),
    ('顧', &[1, 4, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21]),
];

/// Characters for which the CNS sequence and the order shown by the Ministry of
/// Education differ. The ministry sets the standard, so its order is kept.
const MINISTRY: &[char] = &['幣', '聯', '關'];

/// Characters of AnimCJK that are the mainland or Japanese form of a character Taiwan
/// writes 內, 嘆, 呂 or 啟.
const NOT_TAIWAN: &[char] = &['内', '叹', '吕', '启'];

/// Characters of the practice set that are parts of other characters and are not
/// used as words on their own.
const NOT_WORDS: &str = "川士石父母兒足目耳言們什麼可必末己已巳方今昨明時星期春夏秋冬夕晴青清情森竹虫貝出起語知飲食豆皿衣立休安同力工示戈戶隹糸習房師友朋永現作";

// ---------------------------------------------------------------- geometry

/// Distance between two points.
fn dist(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Direction from `a` to `b` in degrees, 0 to the right and 90 upward.
fn direction(a: Pt, b: Pt) -> f64 {
    (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees()
}

/// Smallest angle between two directions, 0 to 180.
fn between(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

/// What the centre line of a stroke looks like.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub length: f64,
    /// Direction from start to end, between -200 and 160 degrees.
    pub angle: f64,
    /// Direction of the longest straight piece, on the same scale.
    pub main: f64,
    /// Share of the length taken by that piece.
    pub main_share: f64,
    /// Distance from start to end divided by the length.
    pub straight: f64,
    /// Largest change of direction between two pieces.
    pub turn: f64,
}

fn scale_angle(a: f64) -> f64 {
    if a > 160.0 { a - 360.0 } else { a }
}

/// Measures a centre line. The brush enters many strokes with one or two short pieces
/// that slant down to the right; they are ignored, because they say nothing about the
/// stroke's type.
pub fn measure(median: &[Pt]) -> Shape {
    let whole: f64 = median.windows(2).map(|w| dist(w[0], w[1])).sum();
    let mut m = median;
    for _ in 0..2 {
        let [a, b, _, ..] = m else { break };
        let d = dist(*a, *b);
        let slant = direction(*a, *b);
        let speck = d < 50.0 && d < whole * 0.4 && (-74.0..=35.0).contains(&slant);
        let longest = if d < 75.0 { whole * 0.36 } else { f64::min(100.0, whole * 0.27) };
        if speck || (d < longest && (-74.0..=-20.0).contains(&slant)) {
            m = &m[1..];
        }
    }
    let pieces: Vec<(f64, f64)> = m.windows(2).map(|w| (dist(w[0], w[1]), direction(w[0], w[1]))).collect();
    let length: f64 = pieces.iter().map(|p| p.0).sum();
    let long = pieces.iter().copied().fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
    let mut turn = 0.0f64;
    let big: Vec<f64> = pieces.iter().filter(|p| p.0 >= 25.0).map(|p| p.1).collect();
    for (i, a) in big.iter().enumerate() {
        for b in &big[i + 1..] {
            turn = turn.max(between(*a, *b));
        }
    }
    let (first, last) = (m.first().copied().unwrap_or_default(), m.last().copied().unwrap_or_default());
    let safe = length.max(1.0);
    Shape {
        length,
        angle: scale_angle(direction(first, last)),
        main: scale_angle(long.1),
        main_share: long.0 / safe,
        straight: dist(first, last) / safe,
        turn,
    }
}

/// The stroke types of the CNS sequence, by their code.
pub const HORIZONTAL: u8 = 1;
pub const VERTICAL: u8 = 2;
pub const LEFT_FALLING: u8 = 3;
pub const DOT: u8 = 4;
pub const BEND: u8 = 5;

/// The CNS type a shape has when nothing but the shape is known.
pub fn implied(s: &Shape) -> u8 {
    if s.turn >= 60.0 && s.straight < 0.9 {
        return BEND;
    }
    match s.angle {
        a if a >= -20.0 => HORIZONTAL,
        a if a >= -62.0 => DOT,
        a if a >= -100.0 => VERTICAL,
        _ => LEFT_FALLING,
    }
}

/// Why a shape may carry a CNS type other than the one its shape implies, or `None`
/// when it may not.
pub fn exception(s: &Shape, code: u8) -> Option<&'static str> {
    let a = s.angle;
    let plain = s.straight >= 0.88;
    match code {
        HORIZONTAL if plain && (-15.0..=50.0).contains(&a) => Some("rising horizontal"),
        HORIZONTAL if s.main_share > 0.65 && (-15.0..=30.0).contains(&s.main) => Some("horizontal with a short turn at its end"),
        VERTICAL if plain && (-124.0..=-55.0).contains(&a) => Some("slanting vertical"),
        VERTICAL if s.main_share > 0.55 && (-100.0..=-80.0).contains(&s.main) => Some("drawn with a hook that CNS does not count"),
        LEFT_FALLING if s.straight >= 0.8 && (-172.0..=-75.0).contains(&a) => Some("steep, flat or curved left-falling"),
        // CNS codes the rising stroke of 氵 and 冫 as a dot.
        DOT if plain && s.length < 480.0 && (2.0..=78.0).contains(&a) => Some("rising stroke coded as a dot"),
        DOT if plain && s.length < 265.0 && (-128.0..=-62.0).contains(&a) => Some("dot leaning to the left"),
        DOT if plain && s.length < 200.0 && (-142.0..=-62.0).contains(&a) => Some("dot leaning to the left"),
        // The long right-falling stroke ends almost level.
        DOT if s.straight >= 0.85 && (-75.0..=2.0).contains(&a) => Some("long right-falling stroke"),
        BEND if s.straight > 0.94 && (-97.0..=-83.0).contains(&a) => Some("drawn without the hook that CNS counts"),
        BEND if s.turn >= 30.0 => Some("shallow bend"),
        BEND if s.length < 230.0 && (-80.0..=-60.0).contains(&a) => Some("lower bend of 辶 drawn almost straight"),
        _ => None,
    }
}

/// True when the shape can be the stroke type `code`.
pub fn fits(s: &Shape, code: u8) -> bool {
    implied(s) == code || exception(s, code).is_some()
}

/// `n + 1` points at equal distances along a line.
fn resample(m: &[Pt], n: usize) -> Vec<Pt> {
    let Some(last) = m.last().copied() else {
        return Vec::new();
    };
    let total: f64 = m.windows(2).map(|w| dist(w[0], w[1])).sum();
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let mut left = total * i as f64 / n as f64;
        let mut p = last;
        for w in m.windows(2) {
            let d = dist(w[0], w[1]);
            if left <= d && d > 0.0 {
                let f = left / d;
                p = [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f];
                break;
            }
            left -= d;
        }
        out.push(p);
    }
    out
}

/// Mean distance between two lines, compared point by point.
fn gap(a: &[Pt], b: &[Pt]) -> f64 {
    a.iter().zip(b).map(|(p, q)| dist(*p, *q)).sum::<f64>() / a.len().max(1) as f64
}

/// Lines moved and scaled so that together they fill a square of side 1.
fn normal(lines: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let all = || lines.iter().flatten();
    let low = |k: usize| all().map(|p| p[k]).fold(f64::INFINITY, f64::min);
    let high = |k: usize| all().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (low(0), low(1));
    let (w, h) = ((high(0) - x).max(1.0), (high(1) - y).max(1.0));
    lines.iter().map(|l| resample(&l.iter().map(|p| [(p[0] - x) / w, (p[1] - y) / h]).collect::<Vec<_>>(), 8)).collect()
}

/// For every stroke of `a`, the index of the stroke of `b` that lies nearest to it,
/// each used once. `None` when the two do not have the same number of strokes.
fn pair_up(a: &[Vec<Pt>], b: &[Vec<Pt>]) -> Option<Vec<usize>> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let cut = |v: &[Vec<Pt>]| v.iter().map(|m| resample(m, 8)).collect::<Vec<_>>();
    let (a, b) = (cut(a), cut(b));
    let mut pairs: Vec<(f64, usize, usize)> =
        a.iter().enumerate().flat_map(|(i, x)| b.iter().enumerate().map(move |(j, y)| (gap(x, y), i, j))).collect();
    pairs.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out = vec![usize::MAX; a.len()];
    let mut used = vec![false; b.len()];
    for (_, i, j) in pairs {
        if out[i] == usize::MAX && !used[j] {
            out[i] = j;
            used[j] = true;
        }
    }
    Some(out)
}

// ---------------------------------------------------------------- sources

struct Paths {
    root: PathBuf,
}

impl Paths {
    fn source(&self, name: &str) -> PathBuf {
        self.root.join("target/sources").join(name)
    }
    fn pack(&self, name: &str) -> PathBuf {
        self.root.join("packs").join(name)
    }
}

fn read(p: &Path) -> Res<String> {
    fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn write(p: &Path, text: &str) -> Res<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(p, text).map_err(|e| format!("{}: {e}", p.display()))
}

fn run(cmd: &mut Command) -> Res<Vec<u8>> {
    let out = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if out.status.success() { Ok(out.stdout) } else { Err(format!("{cmd:?}: {}", String::from_utf8_lossy(&out.stderr))) }
}

/// Downloads what is missing and checks every file against its recorded checksum.
fn fetch(paths: &Paths) -> Res<()> {
    let dir = paths.source("");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, url, sum) in SOURCES {
        let file = paths.source(name);
        if !file.exists() {
            println!("downloading {url}");
            // A download that stops halfway must not be taken for the file the next time.
            let part = paths.source(&format!("{name}.part"));
            run(Command::new("curl").args(["-sSfL", "-o"]).arg(&part).arg(url))?;
            fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        let out = run(Command::new("shasum").args(["-a", "256"]).arg(&file))?;
        if !String::from_utf8_lossy(&out).starts_with(sum) {
            return Err(format!(
                "{} is not the file these packs were built from. If the source has a new release, \
                 check the result again and record the new checksum here and in licenses/SOURCES.md.",
                file.display()
            ));
        }
    }
    Ok(())
}

/// One text file out of a zip archive.
fn member(paths: &Paths, zip: &str, name: &str) -> Res<String> {
    let out = run(Command::new("unzip").arg("-p").arg(paths.source(zip)).arg(name))?;
    let text = String::from_utf8(out).map_err(|e| format!("{name}: {e}"))?;
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

/// What CNS11643 says about one character.
#[derive(Clone, Debug, Default)]
struct Cns {
    seq: Vec<u8>,
    count: u8,
    radical: u8,
    zhuyin: Vec<String>,
}

struct CnsData {
    chars: BTreeMap<char, Cns>,
    /// Zhuyin syllable to pinyin with tone marks.
    pinyin: BTreeMap<String, String>,
}

fn load_cns(paths: &Paths) -> Res<CnsData> {
    let table = |zip: &str, name: &str| -> Res<Vec<(String, String)>> {
        Ok(member(paths, zip, name)?
            .lines()
            .filter_map(|l| {
                let mut f = l.trim_end().split('\t');
                Some((f.next()?.to_string(), f.next()?.to_string()))
            })
            .collect())
    };
    let mut code_to_char = BTreeMap::new();
    for plane in ["BMP", "2"] {
        for (code, hex) in table("MapingTables.zip", &format!("Unicode/CNS2UNICODE_Unicode {plane}.txt"))? {
            if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                code_to_char.insert(code, c);
            }
        }
    }
    let mut chars: BTreeMap<char, Cns> = BTreeMap::new();
    for (code, v) in table("Properties.zip", "CNS_strokes_sequence.txt")? {
        if let Some(c) = code_to_char.get(&code) {
            chars.entry(*c).or_default().seq = v.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
        }
    }
    for (code, v) in table("Properties.zip", "CNS_stroke.txt")? {
        if let (Some(c), Ok(n)) = (code_to_char.get(&code), v.parse()) {
            chars.entry(*c).or_default().count = n;
        }
    }
    for (code, v) in table("Properties.zip", "CNS_radical.txt")? {
        if let (Some(c), Ok(n)) = (code_to_char.get(&code), v.parse()) {
            chars.entry(*c).or_default().radical = n;
        }
    }
    for (code, v) in table("Properties.zip", "CNS_phonetic.txt")? {
        if let Some(c) = code_to_char.get(&code) {
            chars.entry(*c).or_default().zhuyin.push(v);
        }
    }
    let pinyin = table("Properties.zip", "CNS_pinyin_2.txt")?.into_iter().collect();
    Ok(CnsData { chars, pinyin })
}

/// Outlines and centre lines of one character.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyph {
    pub strokes: Vec<String>,
    pub medians: Vec<Vec<Pt>>,
}

impl Glyph {
    fn from_json(v: &Value) -> Option<Glyph> {
        let strokes = v["strokes"].as_array()?.iter().map(|s| s.as_str().map(String::from)).collect::<Option<_>>()?;
        let point = |p: &Value| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]);
        let medians =
            v["medians"].as_array()?.iter().map(|m| m.as_array()?.iter().map(point).collect::<Option<Vec<Pt>>>()).collect::<Option<_>>()?;
        Some(Glyph { strokes, medians })
    }

    /// The glyph as `StrokeData`, with whole numbers as coordinates.
    fn to_json(&self) -> Value {
        json!({ "strokes": self.strokes, "medians": self.medians.iter().map(|m| whole(m)).collect::<Vec<_>>() })
    }

    /// The same strokes in another order, given as old numbers counted from 1.
    fn reordered(&self, order: &[usize]) -> Option<Glyph> {
        let mut seen: Vec<usize> = order.to_vec();
        seen.sort_unstable();
        if seen != (1..=self.strokes.len()).collect::<Vec<_>>() || self.medians.len() != self.strokes.len() {
            return None;
        }
        Some(Glyph {
            strokes: order.iter().map(|i| self.strokes[i - 1].clone()).collect(),
            medians: order.iter().map(|i| self.medians[i - 1].clone()).collect(),
        })
    }

    /// Numbers, counted from 1, of the strokes whose shape cannot have its CNS type.
    /// `None` when the number of strokes differs.
    fn misfits(&self, seq: &[u8]) -> Option<Vec<usize>> {
        if self.strokes.len() != seq.len() || self.medians.len() != seq.len() {
            return None;
        }
        let bad = |(i, (m, code)): (usize, (&Vec<Pt>, &u8))| (!fits(&measure(m), *code)).then_some(i + 1);
        Some(self.medians.iter().zip(seq).enumerate().filter_map(bad).collect())
    }
}

fn whole(m: &[Pt]) -> Vec<[i64; 2]> {
    m.iter().map(|p| [p[0].round() as i64, p[1].round() as i64]).collect()
}

/// Reads a file with one JSON object per line, keyed by `character`.
fn load_glyphs(p: &Path) -> Res<BTreeMap<char, Glyph>> {
    let mut out = BTreeMap::new();
    for (n, line) in read(p)?.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).map_err(|e| format!("{} line {}: {e}", p.display(), n + 1))?;
        let c = v["character"].as_str().and_then(|s| s.chars().next());
        match (c, Glyph::from_json(&v)) {
            (Some(c), Some(g)) => out.insert(c, g),
            _ => return Err(format!("{} line {}: unexpected shape", p.display(), n + 1)),
        };
    }
    Ok(out)
}

/// 巳, which AnimCJK does not have, made from its 已. The two differ only in where the
/// last stroke begins: level with the first stroke in 巳, level with the second in 已.
fn make_si(yi: &Glyph) -> Res<Glyph> {
    const RAISE: f64 = 128.0;
    /// Everything of the last stroke above this height is its head.
    const HEAD: f64 = 430.0;
    let mut g = yi.clone();
    let [_, _, outline] = &mut g.strokes[..] else {
        return Err("已 does not have 3 strokes".into());
    };
    let raise = |y: f64| if y > HEAD { y + RAISE } else { y };
    *outline = map_path(outline, |p| [p[0], raise(p[1])]);
    for p in &mut g.medians[2] {
        p[1] = raise(p[1]);
    }
    Ok(g)
}

/// Applies `f` to every point of an SVG path with absolute M, L, C, Q and Z commands.
fn map_path(d: &str, f: impl Fn(Pt) -> Pt) -> String {
    let mut out = String::new();
    for (cmd, pts) in path_commands(d) {
        out.push(cmd);
        let text: Vec<String> = pts.iter().map(|p| f(*p)).map(|p| format!("{},{}", p[0].round(), p[1].round())).collect();
        out.push_str(&text.join(" "));
    }
    out
}

/// Splits an SVG path into commands with their points.
fn path_commands(d: &str) -> Vec<(char, Vec<Pt>)> {
    let mut out = Vec::new();
    for part in d.split_inclusive(|c: char| c.is_ascii_alphabetic()).collect::<Vec<_>>().windows(2) {
        // `split_inclusive` leaves each command letter at the end of the piece before its numbers.
        let Some(cmd) = part[0].chars().last() else {
            continue;
        };
        let nums: Vec<f64> =
            part[1].trim_end_matches(|c: char| c.is_ascii_alphabetic()).split([' ', ',']).filter_map(|s| s.parse().ok()).collect();
        out.push((cmd, nums.as_chunks::<2>().0.to_vec()));
    }
    if d.ends_with(['Z', 'z']) {
        out.push(('Z', Vec::new()));
    }
    out
}

/// A path as a polygon, curves replaced by short lines.
fn flatten(d: &str) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for (cmd, pts) in path_commands(d) {
        match cmd {
            'Q' => {
                for c in pts.as_chunks::<2>().0 {
                    let a = out.last().copied().unwrap_or(c[0]);
                    for i in 1..=5 {
                        let t = f64::from(i) / 5.0;
                        let u = 1.0 - t;
                        let at = |k: usize| u * u * a[k] + 2.0 * u * t * c[0][k] + t * t * c[1][k];
                        out.push([at(0), at(1)]);
                    }
                }
            }
            'C' => {
                for c in pts.as_chunks::<3>().0 {
                    let a = out.last().copied().unwrap_or(c[0]);
                    for i in 1..=6 {
                        let t = f64::from(i) / 6.0;
                        let u = 1.0 - t;
                        let at = |k: usize| u * u * u * a[k] + 3.0 * u * u * t * c[0][k] + 3.0 * u * t * t * c[1][k] + t * t * t * c[2][k];
                        out.push([at(0), at(1)]);
                    }
                }
            }
            _ => out.extend(pts),
        }
    }
    out
}

/// The part of a polygon on the left side of the line from `a` to `b`.
fn clip(poly: &[Pt], a: Pt, b: Pt) -> Vec<Pt> {
    let side = |p: Pt| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let mut out = Vec::new();
    for (i, &p) in poly.iter().enumerate() {
        let q = poly[(i + 1) % poly.len()];
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            let t = sp / (sp - sq);
            out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    out
}

fn polygon_path(poly: &[Pt]) -> String {
    let pts: Vec<String> = poly.iter().map(|p| format!("{},{}", p[0].round(), p[1].round())).collect();
    format!("M{}Z", pts.join("L"))
}

// ---------------------------------------------------------------- checking

#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    Kept,
    /// Listed in [`NOT_TAIWAN`].
    OtherForm,
    NoCnsSequence,
    WrongCount,
    WrongType(Vec<usize>),
    /// The mainland order differs but has the same types, so CNS cannot tell which is meant.
    Undecided,
}

#[derive(Default)]
struct Checked {
    kept: BTreeMap<char, Glyph>,
    outcomes: BTreeMap<char, Outcome>,
    /// Exceptions used, with the characters that needed them.
    exceptions: BTreeMap<&'static str, BTreeSet<char>>,
}

/// True when swapping to the mainland order would leave the types as they are.
fn same_types_in_mainland_order(g: &Glyph, seq: &[u8], mainland: Option<&Glyph>) -> bool {
    let Some(at) = mainland.and_then(|m| pair_up(&g.medians, &m.medians)) else {
        return false;
    };
    if at.windows(2).all(|w| w[0] < w[1]) {
        return false;
    }
    let mut moved = vec![0; seq.len()];
    for (i, j) in at.iter().enumerate() {
        moved[*j] = seq[i];
    }
    moved == seq
}

fn check(anim: &BTreeMap<char, Glyph>, mainland: &BTreeMap<char, Glyph>, cns: &CnsData) -> Res<Checked> {
    let mut out = Checked::default();
    for (&c, g) in anim {
        // Only characters of the basic block; the rest of the file is components and strokes.
        if !('\u{4e00}'..='\u{9fff}').contains(&c) {
            continue;
        }
        let g = match REORDER.iter().find(|r| r.0 == c) {
            Some((_, order)) => g.reordered(order).ok_or_else(|| format!("{c}: the new order does not fit its strokes"))?,
            None => g.clone(),
        };
        let seq = cns.chars.get(&c).map(|x| x.seq.as_slice()).unwrap_or_default();
        let outcome = if NOT_TAIWAN.contains(&c) {
            Outcome::OtherForm
        } else if seq.is_empty() {
            Outcome::NoCnsSequence
        } else {
            match g.misfits(seq) {
                None => Outcome::WrongCount,
                Some(_) if MINISTRY.contains(&c) => Outcome::Kept,
                Some(bad) if !bad.is_empty() => Outcome::WrongType(bad),
                Some(_) if same_types_in_mainland_order(&g, seq, mainland.get(&c)) => Outcome::Undecided,
                Some(_) => Outcome::Kept,
            }
        };
        if outcome == Outcome::Kept {
            for (m, code) in g.medians.iter().zip(seq) {
                let s = measure(m);
                if implied(&s) != *code
                    && let Some(why) = exception(&s, *code)
                {
                    out.exceptions.entry(why).or_default().insert(c);
                }
            }
            out.kept.insert(c, g);
        }
        out.outcomes.insert(c, outcome);
    }
    Ok(out)
}

/// How many swaps of two neighbouring strokes of different types the test can see: the
/// number it rejects and the number tried.
fn swap_test(checked: &Checked, cns: &CnsData) -> (usize, usize) {
    let (mut seen, mut tried) = (0, 0);
    for (c, g) in &checked.kept {
        let Some(info) = cns.chars.get(c) else {
            continue;
        };
        if MINISTRY.contains(c) {
            continue;
        }
        let shapes: Vec<Shape> = g.medians.iter().map(|m| measure(m)).collect();
        for (s, q) in shapes.windows(2).zip(info.seq.windows(2)) {
            if q[0] == q[1] {
                continue;
            }
            tried += 1;
            seen += usize::from(!(fits(&s[0], q[1]) && fits(&s[1], q[0])));
        }
    }
    (seen, tried)
}

// ---------------------------------------------------------------- packs

/// Writes a JSON object with every array or object entry on a line of its own, so that
/// a change to one entry is one changed line.
fn by_line(v: &Value) -> String {
    let Some(top) = v.as_object() else {
        return v.to_string();
    };
    let parts: Vec<String> = top
        .iter()
        .map(|(k, v)| {
            let body = match v {
                Value::Array(a) if a.iter().any(Value::is_object) => {
                    format!("[\n{}\n]", a.iter().map(Value::to_string).collect::<Vec<_>>().join(",\n"))
                }
                _ => v.to_string(),
            };
            format!("{}:{body}", Value::from(k.as_str()))
        })
        .collect();
    format!("{{\n{}\n}}\n", parts.join(",\n"))
}

fn one_char(v: &Value) -> Res<char> {
    let mut cs = v.as_str().unwrap_or_default().chars();
    match (cs.next(), cs.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("{v} is not a single character")),
    }
}

fn items<'a>(v: &'a Value, key: &str) -> Res<&'a [Value]> {
    v[key].as_array().map(Vec::as_slice).ok_or_else(|| format!("\"{key}\" is missing"))
}

fn indexes(v: &Value) -> Vec<usize> {
    v.as_array().into_iter().flatten().filter_map(|n| usize::try_from(n.as_u64()?).ok()).collect()
}

/// The parts of 永 that hold two or three of the eight strokes in one written stroke:
/// id, stroke, centre line, and the lines that cut the outline. The part lies to the
/// left of each line, seen from its first point to its second.
type Part = (&'static str, usize, &'static [Pt], &'static [(Pt, Pt)]);
const PARTS: &[Part] = &[
    ("le", 1, &[[303.0, 584.0], [460.0, 614.0], [505.0, 596.0]], &[([467.0, 575.0], [530.0, 625.0])]),
    ("nu", 1, &[[511.0, 582.0], [496.0, 48.0]], &[([530.0, 625.0], [467.0, 575.0]), ([470.0, 112.0], [520.0, -20.0])]),
    ("ti", 1, &[[496.0, 48.0], [466.0, 13.0], [350.0, 80.0]], &[([520.0, -20.0], [470.0, 112.0])]),
    ("ce-rise", 2, &[[111.0, 393.0], [183.0, 385.0], [324.0, 419.0], [370.0, 405.0]], &[([318.0, 378.0], [400.0, 440.0])]),
    ("lue", 2, &[[375.0, 399.0], [272.0, 206.0], [126.0, 79.0]], &[([400.0, 440.0], [318.0, 378.0])]),
];

/// Checks `writing.json` against the stroke data and fills in the models.
fn finish_writing(w: &mut Value, kept: &BTreeMap<char, Glyph>, cns: &CnsData, mainland: &BTreeMap<char, Glyph>) -> Res<()> {
    let mut set = BTreeSet::new();
    for e in items(w, "chars")? {
        let c = one_char(&e["w"])?;
        if !set.insert(c) {
            return Err(format!("{c} is listed twice in \"chars\""));
        }
        let zy = e["zy"].as_str().unwrap_or_default();
        if !cns.chars.get(&c).is_some_and(|i| i.zhuyin.iter().any(|z| z == zy)) {
            return Err(format!("{c}: CNS does not list the reading {zy}"));
        }
        if cns.pinyin.get(zy).map(String::as_str) != e["py"].as_str() {
            return Err(format!("{c}: the pinyin does not match {zy}"));
        }
    }
    let glyph = |c: char| kept.get(&c).filter(|_| set.contains(&c)).ok_or_else(|| format!("{c} is not in the practice set"));
    let seq = |c: char| cns.chars.get(&c).map(|i| i.seq.as_slice()).unwrap_or_default();
    for c in &set {
        glyph(*c)?;
    }

    for r in items(w, "rules")? {
        let (ex, tests) = (items(r, "examples")?, items(r, "tests")?);
        if ex.len() < 3 || tests.len() < 4 {
            return Err(format!("rule {} needs 3 examples and 4 tests", r["id"]));
        }
        for e in ex.iter().chain(tests) {
            let c = one_char(&e["c"])?;
            let at = indexes(&e["strokes"]);
            if at.len() < 2 || !at.is_sorted_by(|a, b| a < b) || at.iter().any(|i| *i >= seq(c).len()) {
                return Err(format!("rule {}: the strokes of {c} are wrong", r["id"]));
            }
            glyph(c)?;
        }
    }

    for list in ["types", "eight"] {
        for t in w[list].as_array_mut().ok_or_else(|| format!("\"{list}\" is missing"))? {
            let mut first = None;
            for s in items(t, "seen")? {
                let g = glyph(one_char(&s[0])?)?;
                let i = s[1].as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < g.strokes.len());
                let i = i.ok_or_else(|| format!("{}: {s} is not a stroke", t["id"]))?;
                first = first.or(Some((g, i)));
            }
            let (g, i) = first.ok_or_else(|| format!("{}: nothing to see it in", t["id"]))?;
            let part = PARTS.iter().find(|p| Some(p.0) == t["id"].as_str());
            t["model"] = match part {
                Some((id, stroke, _, _)) if *stroke != i => {
                    return Err(format!("{id} is not stroke {i}"));
                }
                Some((_, _, median, cuts)) => {
                    let poly = cuts.iter().fold(flatten(&g.strokes[i]), |p, (a, b)| clip(&p, *a, *b));
                    json!({ "outline": polygon_path(&poly), "median": whole(median) })
                }
                None => json!({ "outline": g.strokes[i], "median": whole(&g.medians[i]) }),
            };
        }
    }

    for r in items(w, "region")? {
        let c = one_char(&r["c"])?;
        let ours = glyph(c)?;
        let theirs = mainland.get(&c).ok_or_else(|| format!("{c}: no mainland order to compare with"))?;
        let differs = match pair_up(&ours.medians, &theirs.medians) {
            None => true,
            Some(at) => !at.is_sorted() && !same_types_in_mainland_order(ours, seq(c), Some(theirs)),
        };
        if !differs || !r["checked"].as_str().is_some_and(|t| t.contains(&codes(seq(c)))) {
            return Err(format!("{c}: the difference between Taiwan and the mainland is not shown by the data"));
        }
    }

    for part in items(w, "carry")? {
        let p = one_char(&part["part"])?;
        let alone = normal(&glyph(p)?.medians);
        for inside in items(part, "inside")? {
            let c = one_char(&inside[0])?;
            let g = glyph(c)?;
            let at = indexes(&inside[1]);
            let lines: Option<Vec<Vec<Pt>>> = at.iter().map(|i| g.medians.get(*i).cloned()).collect();
            let same_types = at.iter().filter_map(|i| seq(c).get(*i)).eq(seq(p));
            let near = lines.is_some_and(|l| normal(&l).iter().zip(&alone).all(|(a, b)| gap(a, b) < 0.32));
            if at.len() != alone.len() || !at.is_sorted_by(|a, b| a < b) || !same_types || !near {
                return Err(format!("{p} in {c}: the strokes do not match the part"));
            }
        }
    }
    Ok(())
}

fn codes(seq: &[u8]) -> String {
    seq.iter().map(|n| char::from(b'0' + n)).collect()
}

/// Characters whose count of remaining strokes differs between CNS and Unihan, with the
/// shape of the radical they contain. The CNS total minus that shape is used.
const BY_SHAPE: &[(char, char)] = &[
    ('些', '二'),
    ('儲', '亻'),
    ('充', '儿'),
    ('嘴', '口'),
    ('導', '寸'),
    ('政', '攵'),
    ('整', '攵'),
    ('朗', '月'),
    ('梳', '木'),
    ('王', '王'),
    ('統', '糸'),
    ('育', '⺼'),
    ('誕', '言'),
    ('豬', '豕'),
    ('郵', '阝'),
    ('都', '阝'),
    ('露', '雨'),
    ('響', '音'),
];

/// Fills in stroke counts and the character table of `radicals.json`. Returns the
/// characters that could not be settled.
fn finish_radicals(r: &mut Value, wanted: &BTreeSet<char>, cns: &CnsData, unihan: &Radicals) -> Res<String> {
    let count = |c: char| cns.chars.get(&c).map(|i| i.count).filter(|n| *n > 0);
    let mut shapes: Vec<Vec<u8>> = Vec::new();
    let list = r["radicals"].as_array_mut().ok_or("\"radicals\" is missing")?;
    for (i, x) in list.iter_mut().enumerate() {
        let c = one_char(&x["c"])?;
        let n = count(c).ok_or_else(|| format!("{c}: no stroke count"))?;
        if x["n"].as_u64() != Some(i as u64 + 1) {
            return Err(format!("{c} is not radical {}", i + 1));
        }
        x["strokes"] = n.into();
        let mut all = vec![n];
        for f in x["forms"].as_array().into_iter().flatten() {
            let f = one_char(f)?;
            all.push(count(f).ok_or_else(|| format!("{f}: no stroke count"))?);
        }
        shapes.push(all);
    }
    if shapes.len() != 214 {
        return Err(format!("{} radicals instead of 214", shapes.len()));
    }
    let mut table = BTreeMap::new();
    let mut unsettled = String::new();
    for &c in wanted {
        // Unihan files some characters under two radicals, for example 視 under 示 and 見.
        // CNS says which of the two Taiwan uses.
        let found = cns.chars.get(&c).and_then(|info| {
            let all = unihan.get(&c)?;
            Some((info, *all.iter().find(|r| r.0 == info.radical)?))
        });
        let Some((info, (radical, rest))) = found else {
            unsettled.push(c);
            continue;
        };
        // For a few characters, such as 嘴, the count in CNS is not the length of its own
        // sequence. The sequence is right: the outlines agree with it.
        let total = match u8::try_from(info.seq.len()) {
            Ok(n) if n > 0 => n,
            _ => info.count,
        };
        let known = shapes.get(usize::from(radical).wrapping_sub(1));
        let agrees = known.is_some_and(|s| s.iter().any(|n| n + rest == total));
        let by_shape = BY_SHAPE.iter().find(|b| b.0 == c).and_then(|b| total.checked_sub(count(b.1)?));
        match by_shape {
            Some(left) => table.insert(c.to_string(), (radical, left)),
            _ if agrees => table.insert(c.to_string(), (radical, rest)),
            _ => {
                unsettled.push(c);
                None
            }
        };
    }
    r["chars"] = json!(table);
    Ok(unsettled)
}

/// Radical numbers and remaining strokes of each character, in the order of Unihan.
type Radicals = BTreeMap<char, Vec<(u8, u8)>>;

/// Radical and remaining strokes from Unihan, and the characters of the first three
/// school grades, used only to choose common characters.
fn load_unihan(paths: &Paths) -> Res<(Radicals, BTreeSet<char>)> {
    let code = |s: &str| u32::from_str_radix(s.strip_prefix("U+")?, 16).ok().and_then(char::from_u32);
    let mut radicals = BTreeMap::new();
    for l in member(paths, "Unihan.zip", "Unihan_IRGSources.txt")?.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if let [c, "kRSUnicode", v] = f[..]
            && let Some(c) = code(c)
        {
            let all = v.split(' ').filter_map(|v| {
                let (r, n) = v.split_once('.')?;
                // 王 is "96.-1": one stroke fewer than its radical 玉, and nothing beside it.
                Some((r.parse().ok()?, n.parse::<i8>().ok()?.max(0).unsigned_abs()))
            });
            radicals.insert(c, all.collect());
        }
    }
    let mut common = BTreeSet::new();
    for l in member(paths, "Unihan.zip", "Unihan_DictionaryLikeData.txt")?.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if let [c, "kGradeLevel", "1" | "2" | "3"] = f[..] {
            common.extend(code(c));
        }
    }
    Ok((radicals, common))
}

/// Every character of the words in `packs/lexicon`, which are the words the applets show.
fn lexicon_chars(paths: &Paths) -> Res<BTreeSet<char>> {
    let folder = paths.pack("lexicon");
    let mut out = BTreeSet::new();
    for f in fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?.flatten() {
        if f.path().extension().is_none_or(|x| x != "json") {
            continue;
        }
        let words: Vec<Value> = serde_json::from_str(&read(&f.path())?).map_err(|e| format!("{}: {e}", f.path().display()))?;
        out.extend(words.iter().filter_map(|e| e["w"].as_str()).flat_map(str::chars).filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)));
    }
    Ok(out)
}

/// The change notice that the Arphic licence asks for, kept beside the files.
fn readme(checked: &Checked, set: &BTreeSet<char>) -> String {
    let of = |f: fn(&Outcome) -> bool| -> String { checked.outcomes.iter().filter(|o| f(o.1)).map(|o| *o.0).collect() };
    let mut reordered = String::new();
    for (c, order) in REORDER {
        let order: Vec<String> = order.iter().map(usize::to_string).collect();
        reordered.push_str(&format!("- {c}: {}\n", order.join(" ")));
    }
    let mut exceptions = String::new();
    for (why, cs) in &checked.exceptions {
        exceptions.push_str(&format!("- {why}: {} characters\n", cs.len()));
    }
    format!(
        "# Stroke data\n\n\
         This folder and `../strokes.json` hold stroke outlines and centre lines of {total} characters in Taiwan \
         stroke order. They come from AnimCJK, which is derived from fonts by Arphic Technology Co., Ltd. They are \
         under the Arphic Public License. The licence text is in `../../licenses/arphic/ARPHICPL.TXT`, and \
         `../../licenses/arphic/NOTICE` says where the data comes from.\n\n\
         `../strokes.json` holds the {own} characters of the practice set. Every other character has its own file, \
         named after its code point. `index.json` is one string with every available character. The format is that of \
         Hanzi Writer: 1024 units wide, y pointing up, baseline at 124.\n\n\
         This file is written by `cargo xtask strokes`.\n\n\
         ## Changes to the AnimCJK data, made on {CHANGED}\n\n\
         - The one file `graphicsZhHant.txt` was split into these files. The field with the character became the key \
         or the field `c`. Everything outside the Unicode block U+4E00 to U+9FFF was left out, such as \
         kana, single strokes and rare characters.\n\
         - Outlines were not changed, except for 巳. AnimCJK does not have 巳. It was made from 已 by raising the \
         head of the last stroke to the height of the first stroke.\n\
         - The strokes of the characters below were put into the Taiwan order. The numbers are the stroke numbers of \
         AnimCJK in their new order.\n\n{reordered}\n\
         ## How the order was checked\n\n\
         The number of strokes and the type of every stroke were compared with the stroke sequence that Taiwan's \
         CNS11643 data gives for the character (1 horizontal, 2 vertical, 3 left-falling, 4 dot or right-falling, \
         5 bend). The type was read from the shape of the centre line. Where a shape and its CNS type differ in a \
         known way, the character was kept:\n\n{exceptions}\n\
         For these characters CNS11643 and the order shown by the Ministry of Education differ, and the ministry's \
         order is used: {ministry}\n\n\
         Two swapped strokes of the same type cannot be found this way. The practice set was looked at stroke by \
         stroke for that reason. The other characters were compared by program: with CNS11643, and with the \
         mainland order of Make Me a Hanzi to find doubtful cases.\n\n\
         ## Characters of AnimCJK that were left out\n\n\
         - The number of strokes is not the Taiwan number: {count}\n\
         - A stroke does not have the type that CNS11643 gives: {types}\n\
         - The order could not be decided: {open}\n\
         - CNS11643 has no stroke sequence: {none}\n\
         - Taiwan writes the character in another form: {other}\n",
        total = checked.kept.len(),
        own = set.len(),
        ministry = MINISTRY.iter().collect::<String>(),
        count = of(|o| *o == Outcome::WrongCount),
        types = of(|o| matches!(o, Outcome::WrongType(_))),
        open = of(|o| *o == Outcome::Undecided),
        none = of(|o| *o == Outcome::NoCnsSequence),
        other = of(|o| *o == Outcome::OtherForm),
    )
}

/// Runs the command. `root` is the folder of the workspace.
pub fn strokes(root: &Path) -> Res<()> {
    let paths = Paths { root: root.to_path_buf() };
    fetch(&paths)?;
    let cns = load_cns(&paths)?;
    let mut anim = load_glyphs(&paths.source("animcjk-graphicsZhHant.txt"))?;
    let mainland = load_glyphs(&paths.source("mmah-graphics.txt"))?;
    let si = make_si(anim.get(&'已').ok_or("已 is missing from AnimCJK")?)?;
    anim.insert('巳', si);
    let checked = check(&anim, &mainland, &cns)?;

    let parse = |name: &str| -> Res<Value> { serde_json::from_str(&read(&paths.pack(name))?).map_err(|e| format!("{name}: {e}")) };
    let mut writing = parse("writing.json")?;
    finish_writing(&mut writing, &checked.kept, &cns, &mainland).map_err(|e| format!("writing.json: {e}"))?;
    let set: BTreeSet<char> = items(&writing, "chars")?.iter().map(|e| one_char(&e["w"])).collect::<Res<_>>()?;

    let (unihan, common) = load_unihan(&paths)?;
    let mut radicals = parse("radicals.json")?;
    let wanted = set
        .iter()
        // Characters without usable outlines have a radical all the same.
        .chain(common.iter().filter(|c| checked.outcomes.contains_key(c)))
        .copied()
        .chain(lexicon_chars(&paths)?)
        .collect();
    let unsettled = finish_radicals(&mut radicals, &wanted, &cns, &unihan)?;

    let words: Vec<&Value> = items(&writing, "chars")?.iter().filter(|e| e["w"].as_str().is_some_and(|w| !NOT_WORDS.contains(w))).collect();
    let lines: Vec<String> = words.iter().map(|e| e.to_string()).collect();
    write(&paths.pack("lexicon/writing.json"), &format!("[\n{}\n]\n", lines.join(",\n")))?;
    write(&paths.pack("writing.json"), &by_line(&writing))?;
    write(&paths.pack("radicals.json"), &by_line(&radicals))?;

    let folder = paths.pack("strokes");
    if folder.exists() {
        for f in fs::read_dir(&folder).map_err(|e| e.to_string())?.flatten() {
            if f.path().extension().is_some_and(|x| x == "json") {
                fs::remove_file(f.path()).map_err(|e| e.to_string())?;
            }
        }
    }
    let mut practice = Vec::new();
    for (c, g) in &checked.kept {
        let mut v = g.to_json();
        if set.contains(c) {
            practice.push(format!("{}:{v}", Value::from(c.to_string())));
        } else {
            v["c"] = c.to_string().into();
            write(&folder.join(format!("{:x}.json", u32::from(*c))), &v.to_string())?;
        }
    }
    write(&paths.pack("strokes.json"), &format!("{{\n{}\n}}\n", practice.join(",\n")))?;
    let index: String = checked.kept.keys().collect();
    write(&folder.join("index.json"), &format!("{}\n", Value::from(index)))?;
    write(&folder.join("README.md"), &readme(&checked, &set))?;

    let (seen, tried) = swap_test(&checked, &cns);
    println!("{} characters kept, {} of them in the practice set", checked.kept.len(), set.len());
    for (c, o) in checked.outcomes.iter().filter(|(_, o)| **o != Outcome::Kept) {
        println!("  left out {c}: {o:?}");
    }
    println!("{seen} of {tried} swaps of neighbouring strokes of different types would be noticed");
    println!("{} characters have a radical; not settled: {unsettled}", radicals["chars"].as_object().map_or(0, |m| m.len()));
    println!("{} single-character words", words.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(name: &str) -> Value {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs").join(name);
        serde_json::from_str(&read(&p).unwrap()).unwrap()
    }

    fn glyph(c: &str) -> Glyph {
        Glyph::from_json(&pack("strokes.json")[c]).unwrap()
    }

    fn seq(s: &str) -> Vec<u8> {
        s.bytes().map(|b| b - b'0').collect()
    }

    #[test]
    fn simple_shapes_have_their_type() {
        let t = |m: &[Pt]| implied(&measure(m));
        assert_eq!(t(&[[100.0, 400.0], [900.0, 450.0]]), HORIZONTAL);
        assert_eq!(t(&[[500.0, 800.0], [505.0, 10.0]]), VERTICAL);
        assert_eq!(t(&[[600.0, 800.0], [450.0, 400.0], [100.0, 100.0]]), LEFT_FALLING);
        assert_eq!(t(&[[300.0, 700.0], [420.0, 600.0]]), DOT);
        assert_eq!(t(&[[200.0, 600.0], [700.0, 650.0], [650.0, 200.0]]), BEND);
    }

    #[test]
    fn the_entry_of_the_brush_is_ignored() {
        // The first stroke of 手: a short slanted entry, then a flat left-falling stroke.
        let s = measure(&[[605.0, 843.0], [647.0, 778.0], [311.0, 690.0]]);
        assert_eq!(implied(&s), LEFT_FALLING);
        assert!(!fits(&s, BEND) && !fits(&s, HORIZONTAL) && !fits(&s, DOT));
        // The third stroke of 沒 rises. CNS codes it as a dot.
        let s = measure(&[[145.0, 161.0], [171.0, 165.0], [205.0, 100.0], [340.0, 404.0]]);
        assert_eq!(exception(&s, DOT), Some("rising stroke coded as a dot"));
        assert!(!fits(&s, LEFT_FALLING) && !fits(&s, BEND) && !fits(&s, VERTICAL));
    }

    #[test]
    fn a_wrong_order_is_noticed() {
        for (c, s, order) in [
            ("必", "45443", vec![1, 2, 3, 5, 4]),
            ("馬", "2111254444", vec![2, 1, 3, 4, 5, 6, 7, 8, 9, 10]),
            ("成", "135543", vec![1, 2, 3, 4, 6, 5]),
            ("里", "2511121", vec![1, 2, 3, 4, 6, 5, 7]),
        ] {
            let g = glyph(c);
            assert_eq!(g.misfits(&seq(s)), Some(vec![]), "{c}");
            assert_ne!(g.reordered(&order).unwrap().misfits(&seq(s)), Some(vec![]), "{c} in mainland order");
        }
        assert_eq!(glyph("必").misfits(&seq("4544")), None);
    }

    #[test]
    fn bi_ends_with_the_long_left_falling_stroke() {
        let g = glyph("必");
        let last = measure(g.medians.last().unwrap());
        assert_eq!(implied(&last), LEFT_FALLING);
        assert!(g.medians.iter().take(4).all(|m| measure(m).angle > -125.0 && measure(m).length < last.length));
    }

    #[test]
    fn ma_starts_with_the_left_vertical() {
        let g = glyph("馬");
        assert_eq!(implied(&measure(&g.medians[0])), VERTICAL);
        assert_eq!(implied(&measure(&g.medians[1])), HORIZONTAL);
        assert!(g.medians[0][0][0] < g.medians[4][0][0], "the first stroke is the left one");
    }

    #[test]
    fn ji_has_four_strokes_as_cns_says() {
        assert_eq!(glyph("及").misfits(&seq("3554")), Some(vec![]));
    }

    #[test]
    fn lai_and_fang_are_in_taiwan_order() {
        assert_eq!(glyph("來").misfits(&seq("12343434")), Some(vec![]));
        assert_eq!(glyph("房").misfits(&seq("33514153")), Some(vec![]));
    }

    #[test]
    fn si_begins_its_last_stroke_higher_than_yi() {
        let (si, yi) = (glyph("巳"), glyph("已"));
        assert_eq!(si.strokes[..2], yi.strokes[..2]);
        assert!(si.medians[2][0][1] > si.medians[0][0][1], "level with the first stroke");
        assert!(yi.medians[2][0][1] < yi.medians[0][0][1], "below the first stroke");
        assert_eq!(si.medians[2].last(), yi.medians[2].last());
    }

    #[test]
    fn characters_with_a_wrong_count_are_not_offered() {
        let index = pack("strokes/index.json");
        let index = index.as_str().unwrap();
        for c in "初徹社祇祕祖祝神禍福禮緻衫被裙補裡複褲襪襯視".chars() {
            assert!(!index.contains(c), "{c}");
        }
        for c in NOT_TAIWAN {
            assert!(!index.contains(*c), "{c} is not the Taiwan form");
        }
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs/strokes");
        let set = pack("strokes.json");
        for c in index.chars() {
            let own = folder.join(format!("{:x}.json", u32::from(c))).exists();
            assert_ne!(own, set.get(c.to_string()).is_some(), "{c} is in exactly one place");
        }
    }

    #[test]
    fn every_outline_has_a_centre_line() {
        for (c, v) in pack("strokes.json").as_object().unwrap() {
            let g = Glyph::from_json(v).unwrap();
            assert_eq!(g.strokes.len(), g.medians.len(), "{c}");
            assert!(g.strokes.iter().all(|s| flatten(s).len() > 3), "{c}");
        }
    }

    /// The rules and the region notes are shown together, so a rule must name the practice
    /// characters that break it in Taiwan.
    #[test]
    fn rules_name_their_exceptions() {
        let w = pack("writing.json");
        let text = |id: &str| -> String {
            let r = w["rules"].as_array().unwrap().iter().find(|r| r["id"] == id);
            r.unwrap()["text"].as_str().unwrap().to_string()
        };
        for (id, chars) in [
            ("horizontal-first", "馬長花"),
            ("left-first", "這道"),
            ("outside-first", "這道"),
            ("middle-first", "火快"),
            ("dots-last", "我成找母"),
        ] {
            for c in chars.chars() {
                assert!(text(id).contains(c), "{id} does not mention {c}");
            }
        }
        // The exceptions are what the data shows.
        let last = |c: &str| implied(&measure(glyph(c).medians.last().unwrap()));
        for c in ["我", "成", "找"] {
            assert_eq!(last(c), LEFT_FALLING, "{c}");
        }
        assert_eq!(last("母"), HORIZONTAL);
        for c in ["馬", "長", "花"] {
            assert_eq!(implied(&measure(&glyph(c).medians[0])), VERTICAL, "{c}");
        }
        for (c, inside) in [("這", 7), ("道", 9)] {
            let g = glyph(c);
            assert_eq!(g.medians.len(), inside + 4, "{c}");
            assert!(g.medians[inside][0][0] < g.medians[0][0][0], "{c}: 辶 begins after the part to its right");
        }
    }

    /// The region notes state both orders as codes and stroke numbers.
    #[test]
    fn region_notes_agree_with_the_strokes() {
        let w = pack("writing.json");
        let notes = w["region"].as_array().unwrap();
        assert!(notes.len() >= 8);
        for r in notes {
            let c = r["c"].as_str().unwrap();
            let checked = r["checked"].as_str().unwrap();
            let runs: Vec<&str> =
                checked.split(|x: char| !x.is_ascii_digit() && x != '-').filter(|x| x.len() > 3 && *x != "11643").collect();
            let order = runs.iter().find(|x| x.contains('-'));
            let codes: Vec<&&str> = runs.iter().filter(|x| !x.contains('-')).collect();
            let taiwan = seq(codes[0]);
            let g = glyph(c);
            assert_eq!(g.misfits(&taiwan), Some(vec![]), "{c}");
            let Some(order) = order else {
                assert_eq!(c, "及", "only 及 has another number of strokes");
                continue;
            };
            let order: Vec<usize> = order.split('-').map(|n| n.parse().unwrap()).collect();
            let mainland = g.reordered(&order).unwrap();
            assert_ne!(mainland.misfits(&taiwan), Some(vec![]), "{c}");
            assert_eq!(mainland.misfits(&seq(codes[1])), Some(vec![]), "{c}");
        }
    }

    #[test]
    fn the_eight_strokes_cover_yong() {
        let w = pack("writing.json");
        let names: String = w["eight"].as_array().unwrap().iter().filter_map(|t| t["w"].as_str()).collect();
        assert_eq!(names, "側勒努趯策掠啄磔");
        let hook = w["eight"][3]["model"]["outline"].as_str().unwrap();
        assert!(flatten(hook).iter().all(|p| p[1] < 200.0), "the hook is only the bottom of its stroke");
    }

    #[test]
    fn paths_are_cut_and_moved() {
        let square = "M0,0L10,0L10,10L0,10Z";
        assert_eq!(map_path(square, |p| [p[0] + 1.0, p[1]]), "M1,0L11,0L11,10L1,10Z");
        // The left side of the upward line x = 4.
        let half = clip(&flatten(square), [4.0, 0.0], [4.0, 10.0]);
        assert!(half.len() == 4 && half.iter().all(|p| p[0] <= 4.0));
        assert_eq!(flatten("M0,0Q5,10 10,0Z").len(), 6);
    }

    #[test]
    fn radicals_count_strokes_as_written_in_taiwan() {
        let r = pack("radicals.json");
        assert_eq!(r["radicals"].as_array().unwrap().len(), 214);
        for (c, radical, rest) in [
            ("花", 140, 4),
            ("好", 38, 3),
            ("都", 163, 8),
            ("這", 162, 7),
            ("水", 85, 0),
            // One stroke fewer than its radical 玉.
            ("王", 96, 0),
            // Unihan lists 示 first; Taiwan uses 見.
            ("視", 147, 5),
            ("嘴", 30, 13),
            ("初", 145, 2),
            ("神", 113, 5),
            ("裡", 145, 7),
            ("台", 30, 2),
            ("著", 140, 8),
        ] {
            assert_eq!(r["chars"][c], json!([radical, rest]), "{c}");
        }
    }
}
