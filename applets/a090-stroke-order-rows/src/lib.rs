use ts_kit::ink::sheet::{Align, Mark, Paper, Row, Shade, how_many};
use ts_kit::paper::{Choices, Kind, Look, One, Sheets, heading, sum, sum_width};
use ts_kit::prelude::*;

const GAP: f32 = 0.35;
const TOGETHER: f32 = 0.5;
const NAMED: f32 = 5.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Steps {
    pub under: u8,
}

impl Default for Steps {
    fn default() -> Self {
        Steps { under: 1 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under(pub u8);

struct Cell<'a> {
    x: f32,
    marks: Vec<Mark<'a>>,
}

#[derive(Default)]
struct Line<'a> {
    names: Vec<(f32, String)>,
    cells: Vec<Cell<'a>>,
}

fn steps<'a>(g: &'a Glyph, turns: &[std::ops::Range<usize>], x: f32, cell: f32) -> Vec<Cell<'a>> {
    let one = |(k, t): (usize, &std::ops::Range<usize>)| {
        let x = x + k as f32 * cell;
        let old = Mark::some(&g.data, 0..t.start, x, 0.0, cell, Shade::Soft);
        Cell { x, marks: vec![old, Mark::some(&g.data, t.clone(), x, 0.0, cell, Shade::Ink)] }
    };
    turns.iter().enumerate().map(one).collect()
}

fn lines<'a>(one: &'a One, cell: f32, wide: f32) -> Vec<Line<'a>> {
    let mut out: Vec<Line> = vec![Line::default()];
    let mut x = 0.0;
    let parts: Vec<(&Glyph, String)> = match (&one.glyph, one.pieces.len()) {
        (Some(g), 0 | 1) => vec![(g, String::new())],
        _ => one.pieces.iter().enumerate().map(|(i, g)| (&**g, format!("Component {}", i + 1))).collect(),
    };
    for (g, name) in parts {
        let mut left: Vec<_> = (0..g.count()).map(|s| s..s + 1).collect();
        if x > 0.0 {
            x += GAP * cell;
            if x + left.len() as f32 * cell > wide + 0.01 {
                out.push(Line::default());
                x = 0.0;
            }
        }
        let mut from = 0;
        while !left.is_empty() {
            let now: Vec<_> = left.drain(..left.len().min(how_many(wide - x, cell))).collect();
            let mut cells = steps(g, &now, x, cell);
            if let Some(l) = out.last_mut() {
                if from == 0 && !name.is_empty() {
                    l.names.push((x, name.clone()));
                }
                l.cells.append(&mut cells);
            }
            from += now.len();
            x += now.len() as f32 * cell;
            if !left.is_empty() {
                out.push(Line::default());
                x = 0.0;
            }
        }
    }
    out
}

fn together<'a>(one: &'a One, cell: f32, wide: f32) -> Line<'a> {
    let Some(g) = &one.glyph else { return Line::default() };
    let turns: Vec<_> = if g.make.many() { g.make.turns.iter().map(|t| t.strokes.clone()).collect() } else { vec![] };
    let mut cells = steps(g, &turns, 0.0, cell);
    let n = how_many(wide, cell);
    let from = cells.len();
    for k in from..n {
        let x = k as f32 * cell;
        let shade = match k - from {
            0 if from == 0 => Some(Shade::Ink),
            0..=2 => Some(Shade::Trace),
            _ => None,
        };
        cells.push(Cell { x, marks: shade.map(|s| Mark::whole(&g.data, x, 0.0, cell, s)).into_iter().collect() });
    }
    Line { names: vec![(0.0, if from > 0 { "Together".into() } else { String::new() })], cells }
}

impl Kind for Steps {
    type Set = Under;
    const META: Meta = Meta {
        no: 90,
        slug: "stroke-order-rows",
        title: "Stroke order rows",
        how: "Choose your characters and print the rows. Every row builds up one component, one stroke more in each square. Write the same thing in the empty square below it. Then put the components together.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "printed", "error"],
        keys: &[],
        note: "",
    };
    const LOOK: Look = Look::PLAIN;
    const BY_STROKES: bool = true;

    fn set(&mut self, s: Under) {
        self.under = s.0.clamp(1, 3);
    }

    fn choices(&self) -> Vec<Choices<Under>> {
        vec![("Empty rows to write in", (1..=3).map(|n: u8| (n.to_string().into(), self.under == n, Under(n))).collect())]
    }

    fn rows<'a>(&self, of: &'a [One], look: &Look) -> Vec<Row<'a>> {
        let ((wide, tall), cell) = (Paper::room(look.paper), look.cell());
        let mut out: Vec<Row> = vec![];
        for one in of.iter().filter(|o| o.glyph.is_some()) {
            let first = out.len();
            let mut head = heading(&one.said, wide - sum_width(one) - 3.0);
            sum(&mut head, one, wide);
            head.h = 8.5;
            out.push(head);
            let mut all = lines(one, cell, wide);
            all.push(together(one, cell, wide));
            for l in all {
                if l.names.iter().any(|n| !n.1.is_empty()) {
                    let mut names = Row::new(NAMED).with_next();
                    for (x, name) in l.names {
                        names.add(Mark::Text { at: [x, 3.4], size: 3.2, align: Align::Left, shade: Shade::Said, body: name });
                    }
                    out.push(names);
                }
                let at: Vec<f32> = l.cells.iter().map(|c| c.x).collect();
                let mut row = Row::new(cell).with_next();
                for c in l.cells {
                    row.add(look.square(c.x, 0.0));
                    row.marks.extend(c.marks);
                }
                out.push(row);
                for r in 1..=self.under {
                    let last = r == self.under;
                    let mut row = Row::new(cell + if last { 3.0 } else { 0.0 });
                    row.with_next = !last;
                    at.iter().for_each(|x| row.add(look.square(*x, 0.0)));
                    out.push(row);
                }
            }
            let whole = &mut out[first..];
            let short = whole.iter().map(|r| r.h).sum::<f32>() < tall * TOGETHER;
            if let Some((last, before)) = whole.split_last_mut() {
                last.h += 3.0;
                before.iter_mut().for_each(|r| r.with_next |= short);
            }
        }
        out
    }
}

pub type App = Sheets<Steps>;

ts_kit::applet!(App);
