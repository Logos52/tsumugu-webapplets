use ts_kit::component::area;
use ts_kit::ink::geom;
use ts_kit::prelude::*;

const NEAR: f32 = 190.0;
const FAR: f32 = 180.0;
const MOST: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Component(usize),
    Stroke(usize),
}

pub fn asked(g: &Glyph, turn: usize) -> usize {
    let m = &g.make;
    let once = |c: &usize| m.turns.iter().filter(|t| t.of == *c).count() == 1 && m.components[*c].strokes.len() <= MOST;
    let mut fit: Vec<usize> = (0..m.components.len()).filter(once).collect();
    let most = fit.iter().map(|c| m.components[*c].strokes.len()).max().unwrap_or(0);
    fit.retain(|c| m.components[*c].strokes.len() + 1 >= most);
    fit.get(turn % fit.len().max(1)).copied().unwrap_or(usize::MAX)
}

pub fn questions(g: &Glyph, asked: usize) -> Vec<Ask> {
    let m = &g.make;
    let mut out = vec![];
    for (i, t) in m.turns.iter().enumerate() {
        if m.turns[i..].iter().any(|o| o.of != t.of) {
            out.push(Ask::Component(i));
        }
        if t.of == asked || !m.many() {
            out.extend((t.strokes.start..t.strokes.end.saturating_sub(1)).map(Ask::Stroke));
        }
    }
    out
}

impl Ask {
    pub fn written(self, g: &Glyph) -> usize {
        match self {
            Ask::Component(t) => g.make.turns[t].strokes.start,
            Ask::Stroke(s) => s,
        }
    }

    pub fn choices(self, g: &Glyph) -> Vec<Vec<usize>> {
        let m = &g.make;
        let mut all: Vec<Vec<usize>> = match self {
            Ask::Component(t) => {
                let left = |c: usize| m.turns[t..].iter().filter(|t| t.of == c).flat_map(|t| t.strokes.clone()).collect::<Vec<_>>();
                (0..m.components.len()).map(left).filter(|s| !s.is_empty()).collect()
            }
            Ask::Stroke(s) => (s..m.turns[m.turn(s)].strokes.end).map(|s| vec![s]).collect(),
        };
        let across = |s: &[usize]| s.iter().map(|i| geom::mean(g.median(*i))[0]).sum::<f32>() / s.len() as f32;
        all.sort_by(|a, b| across(a).total_cmp(&across(b)));
        all
    }

    pub fn answer(self, g: &Glyph) -> Vec<usize> {
        let first = self.written(g);
        self.choices(g).into_iter().find(|s| s.contains(&first)).unwrap_or_default()
    }

    pub fn nearest(self, g: &Glyph, p: Pt) -> Option<Vec<usize>> {
        let p = ts_kit::pad::full().invert(p);
        let far = |s: &Vec<usize>| s.iter().map(|i| geom::polyline_distance(p, g.median(*i))).fold(f32::MAX, f32::min);
        self.choices(g).into_iter().map(|s| (far(&s), s)).filter(|(d, _)| *d < NEAR).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
    }

    pub fn spot(self, g: &Glyph, s: &[usize]) -> Option<Pt> {
        let mut on = s.iter().flat_map(|i| geom::resample(g.median(*i), 24)).map(|p| ts_kit::pad::full().apply(p));
        on.find(|p| self.nearest(g, *p).as_deref() == Some(s))
    }

    pub fn title(self, g: &Glyph) -> &'static str {
        let m = &g.make;
        match self {
            Ask::Component(0) => "Which component comes first?",
            Ask::Component(_) => "Which component comes next?",
            Ask::Stroke(s) if s > m.turns[m.turn(s)].strokes.start => "Which stroke comes next?",
            Ask::Stroke(_) if m.many() => "Which of its strokes comes first?",
            Ask::Stroke(_) => "Which stroke comes first?",
        }
    }

    pub fn why(self, g: &Glyph, given: &[usize]) -> &'static str {
        let Ask::Component(t) = self else { return "That stroke comes later. The blue one is next." };
        let (turn, all) = (&g.make.turns[t], self.answer(g));
        let boxed = |c: usize| g.make.boxed(c);
        if boxed(turn.of) && turn.goes_on && !turn.went_on {
            return "A box comes first: you start it, fill it, then close it.";
        }
        if given.first().is_some_and(|s| boxed(g.make.spot(*s).component)) {
            return "The box closes last. Fill it first.";
        }
        let center = |s: &[usize]| {
            let a = area(s.iter().map(|i| g.data.strokes[*i].as_str()));
            [(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0]
        };
        let [right, down] = geom::sub(center(given), center(&all));
        if right > FAR && right > 1.5 * down.abs() {
            "That one comes later. The left one goes first."
        } else if -down > FAR && -down > 1.5 * right.abs() {
            "That one comes later. The upper one goes first."
        } else {
            "That one comes later. The blue one is next."
        }
    }
}
