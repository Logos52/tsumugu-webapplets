use ts_kit::ink::sheet::{Paper, Row, Shade, how_many};
use ts_kit::paper::{Choices, Kind, Look, One, Sheets, heading, sum, sum_width};
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    #[default]
    Fading,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Practice {
    pub model: Model,
    pub rows: u8,
}

impl Default for Practice {
    fn default() -> Self {
        Practice { model: Model::Fading, rows: 2 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    Model(Model),
    Rows(u8),
}

impl Practice {
    pub fn shade(&self, i: usize, all: usize) -> Option<Shade> {
        if i == 0 {
            return Some(Shade::Ink);
        }
        match self.model {
            Model::One => None,
            Model::All => Some(Shade::Trace),
            Model::Fading => Shade::FADING.get(i * 6 / all.max(1)).copied(),
        }
    }
}

impl Kind for Practice {
    type Set = Set;
    const META: Meta = Meta {
        no: 88,
        slug: "worksheet-export",
        title: "Make a practice sheet",
        how: "Choose your characters and how the sheet should look, then print it. The first one shows you the shape. Write over the gray ones, then write on your own.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "printed", "error"],
        keys: &[],
        note: "",
    };
    const LOOK: Look = Look::PLAIN;
    const BY_STROKES: bool = false;

    fn set(&mut self, s: Set) {
        match s {
            Set::Model(m) => self.model = m,
            Set::Rows(n) => self.rows = n.clamp(1, 4),
        }
    }

    fn choices(&self) -> Vec<Choices<Set>> {
        let model = |label: &'static str, m: Model| (label.into(), self.model == m, Set::Model(m));
        let rows = (1..=3).map(|n: u8| (n.to_string().into(), self.rows == n, Set::Rows(n))).collect();
        vec![
            (
                "Gray characters to trace",
                vec![model("Fading", Model::Fading), model("Every square", Model::All), model("None", Model::One)],
            ),
            ("Rows for each character", rows),
        ]
    }

    fn rows<'a>(&self, of: &'a [One], look: &Look) -> Vec<Row<'a>> {
        let (wide, cell) = (Paper::room(look.paper).0, look.cell());
        let n = how_many(wide, cell);
        let all = n * usize::from(self.rows);
        let mut out = vec![];
        for one in of {
            let mut head = heading(&one.said, wide - sum_width(one) - 3.0);
            sum(&mut head, one, wide);
            head.h = 8.5;
            out.push(head);
            for r in 0..usize::from(self.rows) {
                let last = r + 1 == usize::from(self.rows);
                let mut row = Row::new(cell + if last { 4.0 } else { 0.0 });
                row.with_next = !last;
                for k in 0..n {
                    let x = k as f32 * cell;
                    row.add(look.square(x, 0.0));
                    if let Some(shade) = self.shade(r * n + k, all) {
                        row.add(one.mark(x, 0.0, cell, shade));
                    }
                }
                out.push(row);
            }
        }
        out
    }
}

pub type App = Sheets<Practice>;

ts_kit::applet!(App);
