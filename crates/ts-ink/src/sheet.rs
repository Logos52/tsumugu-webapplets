//! Printable practice sheets, one SVG document for each page, with sizes in millimetres.

use std::collections::BTreeSet;
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use ts_packs::StrokeData;

use crate::grid::{GridKind, Weight, lines};
use crate::path::number;
use crate::{BOX, TOP};

/// Empty space on every side of the paper, in millimetres.
pub const MARGIN: f32 = 12.0;
/// Space kept at the bottom, inside the margin, for the page number.
const FOOTER: f32 = 7.0;
const TITLE_SIZE: f32 = 6.0;
const TITLE_LINE: f32 = 8.0;
const LABEL_SIZE: f32 = 4.0;
const LABEL_LINE: f32 = 5.5;
/// Space below the title and below each character.
const GAP: f32 = 4.0;
/// Text longer than this many lines ends in an ellipsis, so that it cannot push the cells off
/// the page.
const MAX_LINES: usize = 4;
const CELL: (f32, f32) = (8.0, 100.0);
const MAX_ROWS: u32 = 100;
/// Share of a cell left empty on each side of a character.
const INSET: f32 = 0.06;

const FONT: &str = "'TS Kai','BiauKai','DFKai-SB',serif";
const INK: &str = "#222222";
const FAINT: &str = "#d4d4d4";
const STEP_OLD: &str = "#bcbcbc";
const STEP_NEW: &str = "#6a6a6a";

/// Paper size, always upright.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    /// 210 x 297 mm.
    #[default]
    A4,
    /// 215.9 x 279.4 mm.
    Letter,
}

impl Paper {
    /// Width and height in millimetres.
    pub fn size(self) -> (f32, f32) {
        match self {
            Paper::A4 => (210.0, 297.0),
            Paper::Letter => (215.9, 279.4),
        }
    }
}

/// What the practice cells show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    /// The first cell shows the character and the others are empty.
    Solid,
    /// The first cell shows the character and the others show it in light grey, for tracing.
    #[default]
    Faint,
    /// Every cell is empty, for writing from memory.
    None,
}

/// The reading printed above each character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    #[default]
    Zhuyin,
    Pinyin,
    None,
}

/// Settings for a set of sheets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetOpts {
    pub paper: Paper,
    pub grid: GridKind,
    /// Width of a practice cell in millimetres, kept between 8 and 100.
    pub cell_mm: f32,
    /// Rows of practice cells for each character, at least 1 and at most 100.
    pub rows: u32,
    pub model: Model,
    /// Adds small boxes that show the character growing stroke by stroke, in grey.
    pub steps: bool,
    /// Colours the solid character and its reading by tone. See [`tone_colour`].
    pub tone_colours: bool,
    /// Printed at the top of every page. May be empty.
    pub title: String,
    pub reading: Reading,
}

impl Default for SheetOpts {
    fn default() -> Self {
        SheetOpts {
            paper: Paper::A4,
            grid: GridKind::Tian,
            cell_mm: 18.0,
            rows: 2,
            model: Model::Faint,
            steps: true,
            tone_colours: false,
            title: String::new(),
            reading: Reading::Zhuyin,
        }
    }
}

/// One character to practise.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetItem {
    pub c: String,
    pub data: StrokeData,
    pub zy: String,
    pub py: String,
    pub en: String,
    /// 1 to 4, and 5 for the neutral tone.
    pub tone: u8,
}

/// The colour for a tone: 1 red, 2 orange, 3 green, 4 blue, and grey for the neutral tone. All
/// are dark enough to read on white paper.
pub fn tone_colour(tone: u8) -> &'static str {
    match tone {
        1 => "#c62828",
        2 => "#b35900",
        3 => "#2e7d32",
        4 => "#1e56b0",
        _ => "#5f5f5f",
    }
}

/// One horizontal strip of a page.
#[derive(Clone, Debug)]
enum Band {
    Label(Vec<String>),
    /// Strokes `from..to`, one box for each step.
    Steps(usize, usize),
    /// A row of practice cells; true for the first row of the character.
    Cells(bool),
}

struct Placed {
    item: usize,
    y: f32,
    band: Band,
}

struct Layout {
    title: Vec<String>,
    cell: f32,
    per_row: usize,
    step: f32,
    steps_per_row: usize,
    pages: Vec<Vec<Placed>>,
}

fn band_height(band: &Band, cell: f32, step: f32) -> f32 {
    match band {
        Band::Label(text) => text.len() as f32 * LABEL_LINE,
        Band::Steps(..) => step + 1.0,
        Band::Cells(_) => cell,
    }
}

fn how_many(width: f32, cell: f32) -> usize {
    // The small addition keeps rounding from losing a cell that fits exactly.
    ((width / cell + 1e-3) as usize).max(1)
}

fn layout(items: &[SheetItem], opts: &SheetOpts) -> Layout {
    let (paper_w, paper_h) = opts.paper.size();
    let width = paper_w - 2.0 * MARGIN;
    let cell = if opts.cell_mm.is_finite() { opts.cell_mm.clamp(CELL.0, CELL.1) } else { SheetOpts::default().cell_mm };
    let step = (cell * 0.6).clamp(8.0, 14.0);
    let steps_per_row = how_many(width, step);
    let title = wrap(&opts.title, width, TITLE_SIZE);
    let top = if title.is_empty() { MARGIN } else { MARGIN + title.len() as f32 * TITLE_LINE + GAP };
    let bottom = paper_h - MARGIN - FOOTER;

    let mut pages: Vec<Vec<Placed>> = Vec::new();
    let mut y = bottom;
    for (item, it) in items.iter().enumerate() {
        let mut bands = Vec::new();
        let label = wrap(&label_text(it, opts.reading), width, LABEL_SIZE);
        if !label.is_empty() {
            bands.push(Band::Label(label));
        }
        if opts.steps {
            let n = it.data.strokes.len();
            for from in (0..n).step_by(steps_per_row) {
                bands.push(Band::Steps(from, (from + steps_per_row).min(n)));
            }
        }
        for row in 0..opts.rows.clamp(1, MAX_ROWS) {
            bands.push(Band::Cells(row == 0));
        }

        let tall = |b: &Band| band_height(b, cell, step);
        let whole: f32 = bands.iter().map(tall).sum();
        let fits = |y: f32, h: f32| y + h <= bottom + 1e-2;
        // A character stays on one page when a page is tall enough for it.
        let mut fresh = !fits(y, whole) && (fits(top, whole) || pages.is_empty());
        for i in 0..bands.len() {
            let mut need = tall(&bands[i]);
            if let (Band::Label(_), Some(next)) = (&bands[i], bands.get(i + 1)) {
                // A label alone at the bottom of a page would be separated from its cells.
                need += tall(next);
            }
            if fresh || !fits(y, need) {
                pages.push(Vec::new());
                y = top;
                fresh = false;
            }
            let h = tall(&bands[i]);
            if let Some(page) = pages.last_mut() {
                page.push(Placed { item, y, band: bands[i].clone() });
            }
            y += h;
        }
        y += GAP;
    }
    Layout { title, cell, per_row: how_many(width, cell), step, steps_per_row, pages }
}

fn label_text(item: &SheetItem, reading: Reading) -> String {
    let sound = reading_text(item, reading);
    match (sound.is_empty(), item.en.trim().is_empty()) {
        (false, false) => format!("{sound}  {}", item.en.trim()),
        (false, true) => sound.to_string(),
        (true, _) => item.en.trim().to_string(),
    }
}

fn reading_text(item: &SheetItem, reading: Reading) -> &str {
    match reading {
        Reading::Zhuyin => item.zy.trim(),
        Reading::Pinyin => item.py.trim(),
        Reading::None => "",
    }
}

/// A width for a character that is a little larger than in common fonts, because the font on
/// the printing machine is not known.
fn char_width(c: char) -> f32 {
    match c {
        '\u{2c0}'..='\u{2df}' | '\u{2e80}'.. => 1.0,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '—' | '…' => 1.0,
        'A'..='Z' => 0.78,
        'i' | 'l' | 'j' | 't' | 'f' | 'r' | ' ' | '.' | ',' | ';' | ':' | '\'' | '|' => 0.4,
        _ => 0.6,
    }
}

/// Splits text into lines that fit a width. Lines break at spaces and between Chinese
/// characters; a longer word is split.
fn wrap(text: &str, width: f32, size: f32) -> Vec<String> {
    let room = width / size;
    let measure = |s: &str| s.chars().map(char_width).sum::<f32>();
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut used = 0.0;
    let mut word = String::new();
    let mut push_word = |word: &mut String, out: &mut Vec<String>| {
        let w = measure(word);
        if used + w > room && !line.trim().is_empty() {
            out.push(line.trim().to_string());
            line.clear();
            used = 0.0;
        }
        for c in word.drain(..) {
            if used + char_width(c) > room {
                out.push(line.trim().to_string());
                line.clear();
                used = 0.0;
            }
            line.push(c);
            used += char_width(c);
        }
        line.trim().to_string()
    };
    let mut rest = String::new();
    for c in text.trim().chars() {
        let c = if c.is_control() { ' ' } else { c };
        word.push(c);
        if c == ' ' || c >= '\u{2e80}' {
            rest = push_word(&mut word, &mut out);
        }
    }
    if !word.is_empty() {
        rest = push_word(&mut word, &mut out);
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    if out.len() > MAX_LINES {
        out.truncate(MAX_LINES);
        if let Some(last) = out.last_mut() {
            while !last.is_empty() && measure(last) + char_width('…') > room {
                last.pop();
            }
            last.push('…');
        }
    }
    out
}

/// Text that is safe inside an SVG element or attribute.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{fffe}' | '\u{ffff}' => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// An id made from the outlines (FNV-1a), so that pages shown in one HTML document can repeat
/// an id only for the same drawing.
fn model_id(data: &StrokeData) -> String {
    let bytes = data.strokes.iter().flat_map(|s| s.bytes().chain([0]));
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("ink{hash:x}")
}

/// The pages of a set of sheets, each a complete SVG document. No items give no pages.
///
/// Each character has a label with its reading and meaning, then the steps when they are on,
/// then its rows of cells. A character moves to the next page when it does not fit, and is
/// split between rows only when it is taller than a page. Characters are drawn from their
/// stroke outlines; `c` itself is never printed. A character without outlines has empty cells.
pub fn pages(items: &[SheetItem], opts: &SheetOpts) -> Vec<String> {
    let plan = layout(items, opts);
    let count = plan.pages.len();
    (0..count).map(|i| page(items, opts, &plan, i, count)).collect()
}

// Writing to a String cannot fail, so the results of write! are ignored below.
fn page(items: &[SheetItem], opts: &SheetOpts, plan: &Layout, index: usize, count: usize) -> String {
    let (w, h) = opts.paper.size();
    let mut out = String::new();
    let _ = write!(
        out,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#ffffff"/><defs>"##
    );
    let cell_grid = define_grid(&mut out, opts.grid, plan.cell);
    // Blank cells as small as the step boxes are the same drawing, which needs only one id.
    let same = opts.grid == GridKind::Blank && plan.step == plan.cell;
    let step_grid = opts.steps.then(|| if same { cell_grid.clone() } else { define_grid(&mut out, GridKind::Blank, plan.step) });
    let mut seen = BTreeSet::new();
    for placed in &plan.pages[index] {
        let data = &items[placed.item].data;
        let id = model_id(data);
        if data.strokes.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let mut whole = format!(r#"<g id="{id}">"#);
        for (i, d) in data.strokes.iter().enumerate() {
            let _ = write!(out, r#"<path id="{id}-{i}" d="{}"/>"#, escape(d));
            let _ = write!(whole, r##"<use href="#{id}-{i}"/>"##);
        }
        out.push_str(&whole);
        out.push_str("</g>");
    }
    out.push_str("</defs>");

    for (i, line) in plan.title.iter().enumerate() {
        let y = MARGIN + i as f32 * TITLE_LINE + TITLE_SIZE;
        text(&mut out, MARGIN, y, TITLE_SIZE, INK, "start", &escape(line));
    }
    for placed in &plan.pages[index] {
        let item = &items[placed.item];
        let solid = if opts.tone_colours { tone_colour(item.tone) } else { INK };
        match &placed.band {
            Band::Label(label) => write_label(&mut out, label, placed.y, item, opts, solid),
            Band::Steps(from, to) => {
                let id = model_id(&item.data);
                for k in *from..*to {
                    let x = MARGIN + (k % plan.steps_per_row) as f32 * plan.step;
                    if let Some(grid) = &step_grid {
                        use_grid(&mut out, grid, x, placed.y);
                    }
                    let _ = write!(out, r#"<g transform="{}" fill="{STEP_OLD}">"#, fit(x, placed.y, plan.step));
                    for s in 0..k {
                        let _ = write!(out, r##"<use href="#{id}-{s}"/>"##);
                    }
                    let _ = write!(out, r##"<use href="#{id}-{k}" fill="{STEP_NEW}"/></g>"##);
                }
            }
            Band::Cells(first) => {
                for k in 0..plan.per_row {
                    let x = MARGIN + k as f32 * plan.cell;
                    use_grid(&mut out, &cell_grid, x, placed.y);
                    let fill = match opts.model {
                        Model::None => None,
                        _ if *first && k == 0 => Some(solid),
                        Model::Faint => Some(FAINT),
                        Model::Solid => None,
                    };
                    if let Some(fill) = fill.filter(|_| !item.data.strokes.is_empty()) {
                        let _ = write!(
                            out,
                            r##"<use href="#{}" transform="{}" fill="{fill}"/>"##,
                            model_id(&item.data),
                            fit(x, placed.y, plan.cell)
                        );
                    }
                }
            }
        }
    }
    let number = format!("{} / {count}", index + 1);
    text(&mut out, w / 2.0, h - MARGIN - 1.0, 3.2, "#5f5f5f", "middle", &number);
    out.push_str("</svg>");
    out
}

fn write_label(out: &mut String, label: &[String], top: f32, item: &SheetItem, opts: &SheetOpts, colour: &str) {
    let sound = reading_text(item, opts.reading);
    for (i, line) in label.iter().enumerate() {
        let y = top + i as f32 * LABEL_LINE + LABEL_SIZE;
        // Only the reading is coloured. It is always at the start of the first line.
        let body = match line.strip_prefix(sound) {
            Some(rest) if i == 0 && !sound.is_empty() => format!(r#"<tspan fill="{colour}">{}</tspan>{}"#, escape(sound), escape(rest)),
            _ => escape(line),
        };
        text(out, MARGIN, y, LABEL_SIZE, INK, "start", &body);
    }
}

fn text(out: &mut String, x: f32, y: f32, size: f32, fill: &str, anchor: &str, body: &str) {
    let _ = write!(
        out,
        r#"<text x="{}" y="{}" font-family="{FONT}" font-size="{size}" fill="{fill}" text-anchor="{anchor}" xml:space="preserve">{body}</text>"#,
        number(x),
        number(y)
    );
}

/// The transform from glyph coordinates to a cell, turning y to point down.
fn fit(x: f32, y: f32, cell: f32) -> String {
    let s = cell * (1.0 - 2.0 * INSET) / BOX;
    let (x, y) = (x + cell * INSET, y + cell * INSET);
    format!("translate({} {}) scale({s:.6} -{s:.6}) translate(0 -{TOP})", number(x), number(y))
}

fn define_grid(out: &mut String, kind: GridKind, cell: f32) -> String {
    let id = format!("grid{kind:?}{}", (cell * 100.0).round());
    let _ = write!(out, r#"<g id="{id}" fill="none" stroke-linecap="square">"#);
    for (weight, style) in [
        (Weight::Guide, r##"stroke="#c9b8b8" stroke-width="0.15" stroke-dasharray="1 0.8""##),
        (Weight::Main, r##"stroke="#8a8a8a" stroke-width="0.25""##),
    ] {
        let mut d = String::new();
        for l in lines(kind, cell).iter().filter(|l| l.weight == weight) {
            let [a, b, c, e] = [l.a[0], l.a[1], l.b[0], l.b[1]].map(number);
            let _ = write!(d, "M{a} {b}L{c} {e}");
        }
        if !d.is_empty() {
            let _ = write!(out, r#"<path {style} d="{d}"/>"#);
        }
    }
    out.push_str("</g>");
    id
}

fn use_grid(out: &mut String, id: &str, x: f32, y: f32) {
    let _ = write!(out, r##"<use href="#{id}" x="{}" y="{}"/>"##, number(x), number(y));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(strokes: usize) -> SheetItem {
        SheetItem {
            c: "一".into(),
            data: StrokeData {
                strokes: vec!["M100 350H900V420H100Z".into(); strokes],
                medians: vec![vec![[100.0, 385.0], [900.0, 385.0]]; strokes],
            },
            zy: "ㄧ".into(),
            py: "yī".into(),
            en: "one".into(),
            tone: 1,
        }
    }

    /// Every band must be inside the area between the title and the page number, and bands on
    /// a page must not overlap.
    fn check(items: &[SheetItem], opts: &SheetOpts) -> Layout {
        let plan = layout(items, opts);
        let (w, h) = opts.paper.size();
        assert!(plan.per_row as f32 * plan.cell <= w - 2.0 * MARGIN + 0.01);
        assert!(plan.steps_per_row as f32 * plan.step <= w - 2.0 * MARGIN + 0.01);
        for page in &plan.pages {
            assert!(!page.is_empty());
            let mut y = MARGIN;
            for p in page {
                assert!(p.y >= y - 0.01, "overlap");
                y = p.y + band_height(&p.band, plan.cell, plan.step);
            }
            assert!(y <= h - MARGIN - FOOTER + 0.02, "{y} is past the bottom");
            assert!(!matches!(page[page.len() - 1].band, Band::Label(_)));
        }
        plan
    }

    #[test]
    fn every_combination_stays_on_the_page() {
        for paper in [Paper::A4, Paper::Letter] {
            for cell_mm in [-3.0, 8.0, 15.0, 18.6, 25.0, 62.0, 400.0, f32::NAN] {
                for rows in [0, 1, 3, 40] {
                    for strokes in [0, 1, 10, 33] {
                        let opts = SheetOpts { paper, cell_mm, rows, title: "練習 Practice".into(), ..SheetOpts::default() };
                        let items = vec![item(strokes); 7];
                        let plan = check(&items, &opts);
                        let cells = plan.pages.iter().flatten();
                        let cells = cells.filter(|p| matches!(p.band, Band::Cells(_)));
                        assert_eq!(cells.count(), 7 * rows.max(1) as usize);
                        assert_eq!(pages(&items, &opts).len(), plan.pages.len());
                    }
                }
            }
        }
    }

    #[test]
    fn page_count_by_hand() {
        // A4 has 297 - 24 - 7 = 266 mm. One character takes 5.5 + 2 * 20 = 45.5 mm, and 4 mm
        // between characters: five take 243.5 mm, and a sixth needs 293 mm.
        let opts = SheetOpts { cell_mm: 20.0, steps: false, ..SheetOpts::default() };
        for (n, want) in [(0, 0), (1, 1), (5, 1), (6, 2), (10, 2), (11, 3)] {
            assert_eq!(pages(&vec![item(1); n], &opts).len(), want, "{n} characters");
        }
        // The first page is never empty, also when a character is taller than a page.
        let tall = SheetOpts { rows: 30, ..opts };
        assert_eq!(layout(&[item(1)], &tall).pages[0].len(), 14);
        assert_eq!(pages(&[item(1)], &tall).len(), 3);
    }

    #[test]
    fn text_is_wrapped_and_escaped() {
        let mut it = item(1);
        it.en = "to write <b>&\"one\"</b> ".repeat(12);
        let opts = SheetOpts { title: "寫".repeat(200), ..SheetOpts::default() };
        let plan = check(std::slice::from_ref(&it), &opts);
        assert_eq!(plan.title.len(), MAX_LINES);
        assert!(plan.title[3].ends_with('…'));
        let svg = &pages(&[it], &opts)[0];
        assert!(!svg.contains("<b>") && svg.contains("&lt;b&gt;&amp;&quot;one"));
        assert_eq!(wrap("one two", 1000.0, 4.0), vec!["one two"]);
        assert_eq!(wrap("one two", 10.0, 4.0), vec!["one", "two"]);
        assert_eq!(wrap("永永永", 8.0, 4.0), vec!["永永", "永"]);
        assert_eq!(wrap("aaaaaa", 8.0, 4.0), vec!["aaa", "aaa"]);
        assert!(wrap("  ", 10.0, 4.0).is_empty());
    }

    #[test]
    fn model_choices() {
        let base = SheetOpts { cell_mm: 18.0, rows: 2, steps: false, ..SheetOpts::default() };
        let count = |model, colours| {
            let opts = SheetOpts { model, tone_colours: colours, ..base.clone() };
            let svg = pages(&[item(1)], &opts).remove(0);
            let n = |fill: &str| svg.matches(&format!(r#"(0 -900)" fill="{fill}"/>"#)).count();
            let uses = svg.matches("translate(0 -900)").count();
            (uses, n(INK), n(FAINT), n(tone_colour(1)))
        };
        // 186 mm holds ten cells of 18 mm.
        assert_eq!(count(Model::Faint, false), (20, 1, 19, 0));
        assert_eq!(count(Model::Solid, false), (1, 1, 0, 0));
        assert_eq!(count(Model::Solid, true), (1, 0, 0, 1));
        assert_eq!(count(Model::None, false), (0, 0, 0, 0));
    }

    #[test]
    fn labels_follow_the_reading_choice() {
        let svg = |reading| {
            let opts = SheetOpts { reading, ..SheetOpts::default() };
            pages(&[item(1)], &opts).remove(0)
        };
        assert!(svg(Reading::Zhuyin).contains("ㄧ</tspan>  one"));
        assert!(svg(Reading::Pinyin).contains("yī</tspan>  one"));
        let none = svg(Reading::None);
        assert!(!none.contains("ㄧ<") && !none.contains("yī") && none.contains(">one<"));
        // The character itself is drawn, never printed from a font.
        assert!(!none.contains('一'));
    }
}
