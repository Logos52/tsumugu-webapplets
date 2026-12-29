use std::collections::BTreeSet;
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use ts_packs::StrokeData;

use crate::grid::{GridKind, Weight, lines};
use crate::path::number;
use crate::{BOX, TOP};

pub const MARGIN: f32 = 12.0;

const FOOTER: f32 = 7.0;
const TITLE_SIZE: f32 = 6.0;
const TITLE_LINE: f32 = 8.0;
const GAP: f32 = 4.0;
const MAX_LINES: usize = 4;
const INSET: f32 = 0.06;
const FONT: &str = "'Noto Sans TC Variable','Noto Sans TC','PingFang TC','Microsoft JhengHei',sans-serif";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    #[default]
    A4,

    Letter,
}

impl Paper {
    pub fn size(self) -> (f32, f32) {
        match self {
            Paper::A4 => (210.0, 297.0),
            Paper::Letter => (215.9, 279.4),
        }
    }

    pub fn room(self) -> (f32, f32) {
        let (w, h) = self.size();
        (w - 2.0 * MARGIN, h - 2.0 * MARGIN - FOOTER)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    Ink,
    Soft,
    Trace,
    Pale,
    Said,
}

impl Shade {
    pub const FADING: [Shade; 3] = [Shade::Soft, Shade::Trace, Shade::Pale];

    pub fn color(self) -> &'static str {
        match self {
            Shade::Ink => "#1d1e21",
            Shade::Soft => "#a9a9ad",
            Shade::Trace => "#cbcbcf",
            Shade::Pale => "#e3e3e6",
            Shade::Said => "#5d5f66",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark<'a> {
    Grid { kind: GridKind, at: [f32; 2], cell: f32 },
    Strokes { of: &'a StrokeData, which: Option<Vec<usize>>, at: [f32; 2], cell: f32, shade: Shade },
    Text { at: [f32; 2], size: f32, align: Align, shade: Shade, body: String },
    Rule { from: [f32; 2], to: [f32; 2] },
}

impl<'a> Mark<'a> {
    pub fn text(x: f32, y: f32, size: f32, body: impl Into<String>) -> Mark<'a> {
        Mark::Text { at: [x, y], size, align: Align::Left, shade: Shade::Ink, body: body.into() }
    }
    pub fn typed(c: &str, x: f32, y: f32, cell: f32, shade: Shade) -> Mark<'a> {
        let size = cell * 0.8;
        Mark::Text { at: [x + cell / 2.0, y + cell * 0.5 + size * 0.36], size, align: Align::Middle, shade, body: c.into() }
    }
    pub fn whole(of: &'a StrokeData, x: f32, y: f32, cell: f32, shade: Shade) -> Mark<'a> {
        Mark::Strokes { of, which: None, at: [x, y], cell, shade }
    }
    pub fn some(of: &'a StrokeData, which: impl IntoIterator<Item = usize>, x: f32, y: f32, cell: f32, shade: Shade) -> Mark<'a> {
        Mark::Strokes { of, which: Some(which.into_iter().collect()), at: [x, y], cell, shade }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row<'a> {
    pub h: f32,
    pub with_next: bool,
    pub marks: Vec<Mark<'a>>,
}

impl<'a> Row<'a> {
    pub fn new(h: f32) -> Row<'a> {
        Row { h, ..Row::default() }
    }
    pub fn with_next(mut self) -> Row<'a> {
        self.with_next = true;
        self
    }
    pub fn add(&mut self, m: Mark<'a>) {
        self.marks.push(m);
    }
}

pub fn how_many(width: f32, cell: f32) -> usize {
    ((width / cell + 1e-3) as usize).max(1)
}

pub fn title(text: &str, width: f32) -> Vec<Row<'static>> {
    let lines = wrap(text, width, TITLE_SIZE);
    let last = lines.len();
    let row = |(i, line): (usize, String)| Row {
        h: TITLE_LINE + if i + 1 == last { GAP } else { 0.0 },
        with_next: true,
        marks: vec![Mark::text(0.0, TITLE_SIZE, TITLE_SIZE, line)],
    };
    lines.into_iter().enumerate().map(row).collect()
}

fn broken(rows: &[Row], tall: f32) -> Vec<Vec<(usize, f32)>> {
    let fits = |y: f32, h: f32| y + h <= tall + 1e-2;
    let (mut pages, mut y): (Vec<Vec<(usize, f32)>>, f32) = (vec![], f32::MAX);
    let mut i = 0;
    while i < rows.len() {
        let end = (i..rows.len()).find(|k| !rows[*k].with_next).unwrap_or(rows.len() - 1);
        let whole: f32 = rows[i..=end].iter().map(|r| r.h).sum();
        if pages.is_empty() || !fits(y, whole) && y > 0.0 {
            pages.push(vec![]);
            y = 0.0;
        }
        for (k, row) in rows.iter().enumerate().take(end + 1).skip(i) {
            if !fits(y, row.h) && y > 0.0 {
                pages.push(vec![]);
                y = 0.0;
            }
            if let Some(page) = pages.last_mut() {
                page.push((k, y));
            }
            y += row.h;
        }
        i = end + 1;
    }
    pages
}

pub fn pages(paper: Paper, rows: &[Row]) -> Vec<String> {
    let plan = broken(rows, paper.room().1);
    let count = plan.len();
    plan.iter().enumerate().map(|(i, of)| page(paper, rows, of, i, count)).collect()
}

pub fn one(paper: Paper, rows: &[Row], at: usize) -> Option<Leaf> {
    let plan = broken(rows, paper.room().1);
    let of = plan.len();
    let at = at.min(of.checked_sub(1)?);
    Some(Leaf { svg: page(paper, rows, &plan[at], at, of), at, of })
}

pub struct Leaf {
    pub svg: String,
    pub at: usize,
    pub of: usize,
}

fn page(paper: Paper, rows: &[Row], of: &[(usize, f32)], index: usize, count: usize) -> String {
    let (w, h) = paper.size();
    let (mut defs, mut body) = (String::new(), String::new());
    let mut seen = BTreeSet::new();
    for (row, top) in of {
        for m in &rows[*row].marks {
            mark(&mut defs, &mut body, &mut seen, m, MARGIN, MARGIN + top);
        }
    }
    if count > 1 {
        let number = format!("{} / {count}", index + 1);
        text(&mut body, [w / 2.0, h - MARGIN - 1.0], 3.2, Align::Middle, Shade::Said, &number);
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#ffffff"/><defs>{defs}</defs>{body}</svg>"##
    )
}

fn mark(defs: &mut String, body: &mut String, seen: &mut BTreeSet<String>, m: &Mark, dx: f32, dy: f32) {
    match m {
        Mark::Grid { kind, at, cell } => {
            let id = format!("grid{kind:?}{}", (cell * 100.0).round());
            if seen.insert(id.clone()) {
                define_grid(defs, &id, *kind, *cell);
            }
            let _ = write!(body, r##"<use href="#{id}" x="{}" y="{}"/>"##, number(at[0] + dx), number(at[1] + dy));
        }
        Mark::Strokes { of, which, at, cell, shade } => {
            if of.strokes.is_empty() || which.as_ref().is_some_and(Vec::is_empty) {
                return;
            }
            let id = model_id(of);
            if seen.insert(id.clone()) {
                define_strokes(defs, &id, of);
            }
            let (place, fill) = (fit(at[0] + dx, at[1] + dy, *cell), shade.color());
            match which {
                None => {
                    let _ = write!(body, r##"<use href="#{id}" transform="{place}" fill="{fill}"/>"##);
                }
                Some(some) => {
                    let _ = write!(body, r##"<g transform="{place}" fill="{fill}">"##);
                    for s in some.iter().filter(|s| **s < of.strokes.len()) {
                        let _ = write!(body, r##"<use href="#{id}-{s}"/>"##);
                    }
                    body.push_str("</g>");
                }
            }
        }
        Mark::Text { at, size, align, shade, body: said } => text(body, [at[0] + dx, at[1] + dy], *size, *align, *shade, said),
        Mark::Rule { from, to } => {
            let [a, b, c, d] = [from[0] + dx, from[1] + dy, to[0] + dx, to[1] + dy].map(number);
            let _ = write!(body, r##"<path fill="none" stroke="#c4c4c8" stroke-width="0.25" d="M{a} {b}L{c} {d}"/>"##);
        }
    }
}

fn char_width(c: char) -> f32 {
    match c {
        '\u{2c0}'..='\u{2df}' | '\u{2e80}'.. => 1.0,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '—' | '…' => 1.0,
        'A'..='Z' => 0.78,
        'i' | 'l' | 'j' | 't' | 'f' | 'r' | ' ' | '.' | ',' | ';' | ':' | '\'' | '|' => 0.4,
        _ => 0.6,
    }
}

pub fn width(text: &str, size: f32) -> f32 {
    text.chars().map(char_width).sum::<f32>() * size
}

pub fn wrap(text: &str, room: f32, size: f32) -> Vec<String> {
    let measure = |s: &str| width(s, 1.0);
    let room = room / size;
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

fn model_id(data: &StrokeData) -> String {
    let bytes = data.strokes.iter().flat_map(|s| s.bytes().chain([0]));
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("ink{hash:x}")
}

fn define_strokes(out: &mut String, id: &str, data: &StrokeData) {
    let mut whole = format!(r#"<g id="{id}">"#);
    for (i, d) in data.strokes.iter().enumerate() {
        let _ = write!(out, r#"<path id="{id}-{i}" d="{}"/>"#, escape(d));
        let _ = write!(whole, r##"<use href="#{id}-{i}"/>"##);
    }
    out.push_str(&whole);
    out.push_str("</g>");
}

fn text(out: &mut String, at: [f32; 2], size: f32, align: Align, shade: Shade, body: &str) {
    let anchor = match align {
        Align::Left => "start",
        Align::Middle => "middle",
        Align::Right => "end",
    };
    let _ = write!(
        out,
        r#"<text{} x="{}" y="{}" lang="zh-Hant-TW" font-family="{FONT}" font-size="{size}" fill="{}" text-anchor="{anchor}" xml:space="preserve">{}</text>"#,
        if Shade::FADING.contains(&shade) { r#" class="trace""# } else { "" },
        number(at[0]),
        number(at[1]),
        shade.color(),
        escape(body)
    );
}

fn fit(x: f32, y: f32, cell: f32) -> String {
    let s = cell * (1.0 - 2.0 * INSET) / BOX;
    let (x, y) = (x + cell * INSET, y + cell * INSET);
    format!("translate({} {}) scale({s:.6} -{s:.6}) translate(0 -{TOP})", number(x), number(y))
}

fn define_grid(out: &mut String, id: &str, kind: GridKind, cell: f32) {
    let _ = write!(out, r#"<g id="{id}" fill="none" stroke-linecap="square">"#);
    for (weight, style) in [
        (Weight::Guide, r##"stroke="#c4c4c8" stroke-width="0.15" stroke-dasharray="1 0.8""##),
        (Weight::Main, r##"stroke="#8d8d92" stroke-width="0.25""##),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one() -> StrokeData {
        StrokeData { strokes: vec!["M100 350H900V420H100Z".into(); 2], medians: vec![vec![[100.0, 385.0], [900.0, 385.0]]; 2] }
    }

    #[test]
    fn rows_that_belong_together_stay_on_one_page() {
        let row = |h, with_next| Row { h, with_next, marks: vec![] };
        let tall = 100.0;
        let rows = [row(60.0, false), row(10.0, true), row(40.0, false), row(20.0, false)];
        assert_eq!(broken(&rows, tall), [vec![(0, 0.0)], vec![(1, 0.0), (2, 10.0), (3, 50.0)]]);
        let long: Vec<Row> = (0..7).map(|i| row(30.0, i < 6)).collect();
        let plan = broken(&long, tall);
        assert_eq!(plan.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3, 1]);
        assert!(broken(&[], tall).is_empty());
        assert_eq!(broken(&[row(500.0, false), row(1.0, false)], tall).len(), 2);
    }

    #[test]
    fn a_page_holds_its_marks_once_defined() {
        let data = one();
        let mut r = Row::new(20.0);
        for i in 0..3 {
            r.add(Mark::Grid { kind: GridKind::Tian, at: [i as f32 * 20.0, 0.0], cell: 20.0 });
            r.add(Mark::whole(&data, i as f32 * 20.0, 0.0, 20.0, Shade::Trace));
        }
        r.add(Mark::some(&data, [1], 60.0, 0.0, 20.0, Shade::Ink));
        r.add(Mark::text(0.0, 5.0, 4.0, "to write <b>&\"one\"</b>"));
        let svg = &pages(Paper::A4, &[r])[0];
        let n = |s: &str| svg.matches(s).count();
        assert_eq!((n("<path id=\"ink"), n("id=\"grid"), n(Shade::Trace.color()), n(Shade::Ink.color())), (2, 1, 3, 2));
        assert!(!svg.contains("<b>") && svg.contains("&lt;b&gt;&amp;&quot;one"));
        assert!(!svg.contains(" / 1"));
    }

    #[test]
    fn text_is_wrapped() {
        assert_eq!(wrap("one two", 1000.0, 4.0), vec!["one two"]);
        assert_eq!(wrap("one two", 10.0, 4.0), vec!["one", "two"]);
        assert_eq!(wrap("永永永", 8.0, 4.0), vec!["永永", "永"]);
        assert_eq!(wrap("aaaaaa", 8.0, 4.0), vec!["aaa", "aaa"]);
        assert!(wrap("  ", 10.0, 4.0).is_empty());
        let long = title(&"寫".repeat(200), 186.0);
        assert_eq!(long.len(), MAX_LINES);
        assert!(long.iter().all(|r| r.with_next));
    }
}
