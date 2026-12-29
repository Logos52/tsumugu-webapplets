use crate::parts::{Piece, Section, Verse};
use ts_kit::ink::sheet::{Align, Mark, Row, Shade, how_many, width, wrap};
use ts_kit::paper::{Look, Said, heading, trimmed};
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    #[default]
    Across,
    Down,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lines {
    #[default]
    Both,
    Trace,
    Copy,
}

const RUBY: f32 = 4.4;
const SMALL: f32 = 3.2;
const NAMED: f32 = 9.0;

impl Lines {
    fn copies(self) -> bool {
        self != Lines::Trace
    }
    fn model(self) -> Shade {
        if self == Lines::Copy { Shade::Ink } else { Shade::Trace }
    }
    fn again(self, k: usize, all: usize) -> Option<Shade> {
        match (self, k) {
            (_, 0) => Some(Shade::Ink),
            (Lines::Copy, _) => None,
            (Lines::Trace, _) => Some(Shade::Trace),
            (Lines::Both, _) => (k <= (all / 2).max(1)).then_some(Shade::Trace),
        }
    }
}

fn closes(p: &Piece) -> bool {
    p.punct && !"「『（《〈".contains(p.c.as_str())
}

pub fn cut(of: &[Piece], n: usize) -> Vec<&[Piece]> {
    let (mut out, mut from) = (vec![], 0);
    while from < of.len() {
        let mut to = (from + n).min(of.len());
        while to < of.len() && to > from + 1 && closes(&of[to]) {
            to -= 1;
        }
        out.push(&of[from..to]);
        from = to;
    }
    out
}

fn upright(c: &str) -> &str {
    match c {
        "「" => "﹁",
        "」" => "﹂",
        "『" => "﹃",
        "』" => "﹄",
        "（" => "︵",
        "）" => "︶",
        "…" => "︙",
        c => c,
    }
}

fn mark(p: &Piece, x: f32, y: f32, cell: f32, shade: Shade, way: Way) -> Mark<'_> {
    match &p.glyph {
        Some(g) => Mark::whole(&g.data, x, y, cell, shade),
        None if way == Way::Down => Mark::typed(upright(&p.c), x, y, cell, shade),
        None => Mark::typed(&p.c, x, y, cell, shade),
    }
}

fn small(at: [f32; 2], align: Align, body: &str) -> Mark<'static> {
    Mark::Text { at, size: SMALL, align, shade: Shade::Said, body: body.into() }
}

fn named(title: &str) -> Row<'static> {
    let mut row = Row::new(NAMED).with_next();
    row.add(Mark::text(0.0, 5.5, 4.6, title));
    row
}

pub fn rows<'a>(s: &'a Section, look: &Look, way: Way, lines: Lines) -> Vec<Row<'a>> {
    match (way, s.words) {
        (Way::Across, true) => std::iter::once(named(&s.title)).chain(s.verses.iter().flat_map(|v| word_across(v, look, lines))).collect(),
        (Way::Across, false) => std::iter::once(named(&s.title)).chain(s.verses.iter().flat_map(|v| text_across(v, look, lines))).collect(),
        (Way::Down, _) => down(s, look, lines),
    }
}

fn word_across<'a>(v: &'a Verse, look: &Look, lines: Lines) -> Vec<Row<'a>> {
    let (wide, cell) = (look.paper.room().0, look.cell());
    let n = how_many(wide, cell);
    let reading = v.of.iter().map(|p| p.reading.as_str()).collect::<Vec<_>>().join(" ");
    let mut out = vec![heading(&Said { reading, en: v.en.clone() }, wide)];
    let all = n / v.of.len().max(1);
    if all < 2 {
        out.extend(written(&v.of, look, lines));
        return out;
    }
    let mut row = Row::new(cell + 3.0);
    for k in 0..n {
        let x = k as f32 * cell;
        row.add(look.square(x, 0.0));
        let (copy, at) = (k / v.of.len(), k % v.of.len());
        if let Some(shade) = lines.again(copy, all).filter(|_| copy < all) {
            row.add(mark(&v.of[at], x, 0.0, cell, shade, Way::Across));
        }
    }
    out.push(row);
    out
}

fn written<'a>(of: &'a [Piece], look: &Look, lines: Lines) -> Vec<Row<'a>> {
    let cell = look.cell();
    let n = how_many(look.paper.room().0, cell);
    let mut out = vec![];
    for line in cut(of, n) {
        let mut ruby = Row::new(RUBY).with_next();
        let mut row = Row::new(cell + if lines.copies() { 0.0 } else { 2.0 });
        row.with_next = lines.copies();
        for k in 0..n {
            row.add(look.square(k as f32 * cell, 0.0));
        }
        for (k, p) in line.iter().enumerate() {
            let x = k as f32 * cell;
            if !p.reading.is_empty() {
                ruby.add(small([x + cell / 2.0, 3.3], Align::Middle, &p.reading));
            }
            row.add(mark(p, x, 0.0, cell, lines.model(), Way::Across));
        }
        out.extend([ruby, row]);
        if lines.copies() {
            let mut own = Row::new(cell + 2.0);
            (0..n).for_each(|k| own.add(look.square(k as f32 * cell, 0.0)));
            out.push(own);
        }
    }
    out
}

fn said(en: &str, wide: f32) -> Vec<Row<'static>> {
    let all = wrap(en, wide, SMALL + 0.3);
    let last = all.len();
    let row = |(i, line): (usize, String)| {
        let mut row = Row::new(if i + 1 == last { 8.0 } else { 4.6 });
        row.with_next = i + 1 < last;
        row.add(Mark::Text { at: [0.0, 3.4], size: SMALL + 0.3, align: Align::Left, shade: Shade::Said, body: line });
        row
    };
    all.into_iter().enumerate().map(row).collect()
}

fn text_across<'a>(v: &'a Verse, look: &Look, lines: Lines) -> Vec<Row<'a>> {
    let mut out = written(&v.of, look, lines);
    let en = said(&v.en, look.paper.room().0);
    if let (Some(last), false) = (out.last_mut(), en.is_empty()) {
        last.with_next = true;
    }
    out.extend(en);
    out
}

struct Column<'a> {
    of: &'a [Piece],
    again: bool,
    en: &'a str,
}

fn down<'a>(s: &'a Section, look: &Look, lines: Lines) -> Vec<Row<'a>> {
    let ((wide, tall), cell) = (look.paper.room(), look.cell());
    let gutter = cell * 0.5;
    let widest = s.verses.iter().flat_map(|v| &v.of).map(|p| width(&p.reading, 1.0)).fold(1.0, f32::max);
    let size = ((gutter - 1.0) / widest).min(SMALL);
    let own = if lines.copies() && !s.words { cell } else { 0.0 };
    let step = cell + gutter + own + 2.0;
    let per = how_many(wide + 2.0, step);
    let head = NAMED + if s.words { 5.0 } else { 0.0 };
    let n = how_many(tall - head - 26.0, cell);
    let columns: Vec<Column> = if s.words {
        s.verses.iter().map(|v| Column { of: &v.of, again: true, en: &v.en }).collect()
    } else {
        s.verses.iter().flat_map(|v| cut(&v.of, n)).map(|of| Column { of, again: false, en: "" }).collect()
    };
    let mut out = vec![];
    for (page, of) in columns.chunks(per).enumerate() {
        out.push(if page == 0 { named(&s.title) } else { Row::new(1.0).with_next() });
        let mut row = Row::new(n as f32 * cell + 4.0 + if s.words { 5.0 } else { 0.0 });
        let top = if s.words { 5.0 } else { 0.0 };
        for (i, c) in of.iter().enumerate() {
            let x = wide - gutter - cell - i as f32 * step;
            if s.words {
                row.add(small([x, 3.4], Align::Left, &trimmed(c.en, step - 1.0, SMALL)));
            }
            let all = if c.again { n / c.of.len().max(1) } else { 1 };
            for k in 0..n {
                let y = top + k as f32 * cell;
                row.add(look.square(x, y));
                if own > 0.0 {
                    row.add(look.square(x - own, y));
                }
                let (copy, at) = if c.again { (k / c.of.len().max(1), k % c.of.len().max(1)) } else { (0, k) };
                let shade = if c.again { lines.again(copy, all) } else { Some(lines.model()) };
                if let (Some(p), Some(shade), true) = (c.of.get(at), shade, copy < all) {
                    row.add(mark(p, x, y, cell, shade, Way::Down));
                    if copy == 0 && !p.reading.is_empty() {
                        let at = [x + cell + 0.6, y + cell * 0.55];
                        row.add(Mark::Text { at, size, align: Align::Left, shade: Shade::Said, body: p.reading.clone() });
                    }
                }
            }
        }
        out.push(row);
    }
    if !s.words {
        let en = s.verses.iter().map(|v| v.en.trim()).filter(|e| !e.is_empty()).collect::<Vec<_>>().join(" ");
        out.extend(said(&en, wide));
    }
    out
}
