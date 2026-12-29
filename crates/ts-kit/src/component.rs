use std::ops::Range;
use ts_core::prelude::*;
use ts_ink::matcher::{StrokeVerdict, explain};
use ts_packs::StrokeData;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    pub strokes: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub of: usize,
    pub strokes: Range<usize>,
    pub goes_on: bool,
    pub went_on: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Make {
    pub components: Vec<Component>,
    pub turns: Vec<Turn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub component: usize,
    pub stroke: usize,
    pub of: usize,
}

const BOXES: &str = "囗匚匸";

impl Make {
    pub fn one(c: &str, strokes: usize) -> Make {
        Make {
            components: vec![Component { name: c.to_string(), strokes: (0..strokes).collect() }],
            turns: vec![Turn { of: 0, strokes: 0..strokes, goes_on: false, went_on: false }],
        }
    }

    pub fn read(text: &str, strokes: usize) -> Option<Make> {
        let mut m = Make { components: vec![], turns: vec![] };
        let mut open: Vec<usize> = vec![];
        let mut at = 0;
        for word in text.split(' ') {
            let (went_on, rest) = word.strip_prefix('-').map_or((false, word), |r| (true, r));
            let (goes_on, rest) = rest.strip_suffix('-').map_or((false, rest), |r| (true, r));
            let digits = rest.find(|c: char| c.is_ascii_digit()).filter(|d| *d > 0)?;
            let (name, n) = (&rest[..digits], rest[digits..].parse::<usize>().ok().filter(|n| *n > 0)?);
            let of = if went_on {
                let k = open.iter().rposition(|i| m.components[*i].name == name)?;
                if goes_on { open[k] } else { open.remove(k) }
            } else {
                m.components.push(Component { name: name.to_string(), strokes: vec![] });
                let new = m.components.len() - 1;
                if goes_on {
                    open.push(new);
                }
                new
            };
            m.components[of].strokes.extend(at..at + n);
            m.turns.push(Turn { of, strokes: at..at + n, goes_on, went_on });
            at += n;
        }
        (at == strokes && open.is_empty() && m.components.len() > 1).then_some(m)
    }

    pub fn of(text: &str) -> Option<Make> {
        let count = |p: &str| p.trim_matches('-').trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().ok();
        Make::read(text, text.split(' ').filter_map(count).sum())
    }

    pub fn many(&self) -> bool {
        self.components.len() > 1
    }

    pub fn turn(&self, stroke: usize) -> usize {
        self.turns.iter().position(|t| t.strokes.contains(&stroke)).unwrap_or(self.turns.len().saturating_sub(1))
    }

    pub fn spot(&self, stroke: usize) -> Spot {
        let component = self.turns[self.turn(stroke)].of;
        let own = &self.components[component].strokes;
        Spot { component, stroke: own.iter().position(|s| *s == stroke).unwrap_or(0), of: own.len() }
    }

    pub fn boxed(&self, component: usize) -> bool {
        BOXES.contains(self.components[component].name.as_str())
    }

    pub fn has_box(&self) -> bool {
        self.turns.iter().any(|t| t.goes_on && self.boxed(t.of))
    }

    pub fn say(&self, stroke: usize) -> String {
        let (at, t) = (self.spot(stroke), &self.turns[self.turn(stroke)]);
        let count = format!("stroke {} of {}", at.stroke + 1, at.of);
        if !self.many() {
            return format!("S{}", &count[1..]);
        }
        let n = at.component + 1;
        let boxed = self.boxed(t.of);
        let around = self.turns[..self.turn(stroke)]
            .iter()
            .any(|o| o.goes_on && self.boxed(o.of) && self.components[o.of].strokes.last() > Some(&stroke));
        let what = match (t.goes_on, t.went_on) {
            (true, false) if boxed => "Start the box".to_string(),
            (false, true) if boxed => "Close the box".to_string(),
            (true, _) => format!("Start component {n}"),
            (false, true) => format!("Finish component {n}"),
            _ if around && self.components.len() == 2 => "Write the inside".to_string(),
            _ => format!("Component {n}"),
        };
        format!("{what}: {count}")
    }

    pub fn plain(&self, stroke: usize) -> String {
        let at = self.spot(stroke);
        if !self.many() {
            return self.say(stroke);
        }
        format!("Component {} of {}: stroke {} of {}", at.component + 1, self.components.len(), at.stroke + 1, at.of)
    }

    pub fn name_of(&self, stroke: usize) -> String {
        let at = self.spot(stroke);
        if self.many() {
            format!("stroke {} of component {}", at.stroke + 1, at.component + 1)
        } else {
            format!("stroke {}", at.stroke + 1)
        }
    }

    pub fn explain(&self, v: &StrokeVerdict, stroke: usize) -> String {
        if !self.many() {
            return explain(v, stroke + 1);
        }
        let here = self.name_of(stroke);
        match v {
            StrokeVerdict::Correct => format!("That is {here}."),
            StrokeVerdict::WrongDirection => format!("S{} goes the other way. Start at its other end.", &here[1..]),
            StrokeVerdict::WrongShape => format!("That is not {here}. Check its place, length and shape."),
            StrokeVerdict::WrongOrder { matches } => {
                let (now, drawn) = (&self.turns[self.turn(stroke)], &self.turns[self.turn(*matches)]);
                let boxed = |t: &Turn| self.boxed(t.of);
                if now == drawn {
                    let n = self.spot(*matches).stroke + 1;
                    format!("That is stroke {n} of this component. Write stroke {} first.", self.spot(stroke).stroke + 1)
                } else if drawn.went_on && boxed(drawn) {
                    "That closes the box. Write the inside first.".into()
                } else if now.goes_on && boxed(now) && self.components[now.of].strokes.last() > Some(matches) {
                    "That is the inside. Start the box first.".into()
                } else if drawn.went_on {
                    format!("That comes last in component {}. Write {here} first.", drawn.of + 1)
                } else {
                    let first = if now.goes_on { "Start" } else { "Finish" };
                    format!("That is component {}. {first} component {} first.", drawn.of + 1, now.of + 1)
                }
            }
        }
    }

    pub fn id(&self, component: usize) -> String {
        let c = &self.components[component];
        format!("{}{}", c.name, c.strokes.len())
    }
}

const ROOM: f32 = 780.0;
const MOST: f32 = 1.75;
const CENTER: Pt = [512.0, 388.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f32,
    pub shift: Pt,
}

impl Fit {
    pub const PLACE: Fit = Fit { scale: 1.0, shift: [0.0, 0.0] };

    pub fn of(area: [f32; 4]) -> Fit {
        let [x0, y0, x1, y1] = area;
        let scale = (ROOM / (x1 - x0).max(y1 - y0).max(1.0)).clamp(1.0, MOST);
        let mid = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        Fit { scale, shift: [CENTER[0] - mid[0] * scale, CENTER[1] - mid[1] * scale] }
    }

    pub fn apply(&self, p: Pt) -> Pt {
        [p[0] * self.scale + self.shift[0], p[1] * self.scale + self.shift[1]]
    }

    pub fn toward_place(&self, k: f32) -> Fit {
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Fit { scale: mix(self.scale, 1.0), shift: [mix(self.shift[0], 0.0), mix(self.shift[1], 0.0)] }
    }

    pub fn on(&self, at: Xf) -> Xf {
        Xf { sx: at.sx * self.scale, sy: at.sy * self.scale, tx: at.tx + at.sx * self.shift[0], ty: at.ty + at.sy * self.shift[1] }
    }
}

fn numbers(path: &str) -> impl Iterator<Item = f32> + '_ {
    path.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter_map(|n| n.parse().ok())
}

pub fn when_written(own: &[usize], all: &[Vec<usize>]) -> &'static str {
    let first = |s: &[usize]| s.iter().min().copied().unwrap_or(0);
    let last = |s: &[usize]| s.iter().max().copied().unwrap_or(0);
    let mut starts: Vec<usize> = all.iter().map(|s| first(s)).collect();
    starts.sort_unstable();
    let place = starts.iter().position(|s| *s == first(own)).unwrap_or(0);
    let ends = all.iter().all(|s| last(s) <= last(own));
    match (place, last(own) - first(own) >= own.len(), ends) {
        (_, true, true) => "starts first, closes last",
        (_, true, false) => "written in two steps",
        (0, ..) => "written first",
        (_, _, true) => "written last",
        (n, ..) if n + 1 == all.len() => "written in between",
        (1, ..) => "written second",
        (2, ..) => "written third",
        _ => "written next",
    }
}

pub fn area<'a>(outlines: impl Iterator<Item = &'a str>) -> [f32; 4] {
    let mut a = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for path in outlines {
        for (i, n) in numbers(path).enumerate() {
            let k = i % 2;
            a[k] = a[k].min(n);
            a[k + 2] = a[k + 2].max(n);
        }
    }
    a
}

fn moved(path: &str, fit: &Fit) -> String {
    let (mut out, mut number, mut i) = (String::with_capacity(path.len() + 8), String::new(), 0);
    let mut put = |number: &mut String, out: &mut String| {
        if let Ok(n) = number.parse::<f32>() {
            out.push_str(&format!("{}", (n * fit.scale + fit.shift[i % 2]).round() as i32));
            i += 1;
        }
        number.clear();
    };
    for c in path.chars() {
        if c.is_ascii_digit() || c == '.' || c == '-' {
            number.push(c);
        } else {
            put(&mut number, &mut out);
            out.push(c);
        }
    }
    put(&mut number, &mut out);
    out
}

pub fn alone(data: &StrokeData, strokes: &[usize]) -> (StrokeData, Fit) {
    let of = |i: &usize| data.strokes.get(*i).map(String::as_str);
    let fit = Fit::of(area(strokes.iter().filter_map(of)));
    let median = |m: &Vec<Pt>| m.iter().map(|p| fit.apply(*p)).collect();
    let own = StrokeData {
        strokes: strokes.iter().filter_map(of).map(|s| moved(s, &fit)).collect(),
        medians: strokes.iter().filter_map(|i| data.medians.get(*i)).map(median).collect(),
    };
    (own, fit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_started_filled_and_closed() {
        let m = Make::read("囗2- 或8 -囗1", 11).unwrap();
        assert_eq!(m.components.len(), 2);
        assert_eq!(m.components[0].strokes, [0, 1, 10]);
        assert_eq!(m.spot(10), Spot { component: 0, stroke: 2, of: 3 });
        assert_eq!(m.spot(2), Spot { component: 1, stroke: 0, of: 8 });
        assert!(m.has_box());
        assert_eq!(m.say(0), "Start the box: stroke 1 of 3");
        assert_eq!(m.say(4), "Write the inside: stroke 3 of 8");
        assert_eq!(m.say(10), "Close the box: stroke 3 of 3");
    }

    #[test]
    fn other_components_around_are_started_and_finished() {
        let m = Make::read("行3- 圭6 -行3", 12).unwrap();
        assert!(!m.has_box());
        assert_eq!(m.say(2), "Start component 1: stroke 3 of 6");
        assert_eq!(m.say(3), "Component 2: stroke 1 of 6");
        assert_eq!(m.say(9), "Finish component 1: stroke 4 of 6");
        assert_eq!(m.name_of(9), "stroke 4 of component 1");
    }

    #[test]
    fn the_same_component_twice_is_two_components() {
        let m = Make::read("月4 月4", 8).unwrap();
        assert_eq!((m.components.len(), m.turns.len()), (2, 2));
        assert_eq!(m.spot(5), Spot { component: 1, stroke: 1, of: 4 });
    }

    #[test]
    fn a_character_of_one_piece_counts_as_before() {
        let m = Make::one("我", 7);
        assert!(!m.many() && !m.has_box());
        assert_eq!((m.say(0).as_str(), m.name_of(6).as_str()), ("Stroke 1 of 7", "stroke 7"));
    }

    #[test]
    fn the_plain_line_does_not_say_that_there_is_a_box() {
        let m = Make::read("囗2- 或8 -囗1", 11).unwrap();
        assert_eq!(m.plain(0), "Component 1 of 2: stroke 1 of 3");
        assert_eq!(m.plain(10), "Component 1 of 2: stroke 3 of 3");
        assert_eq!(Make::one("我", 7).plain(2), "Stroke 3 of 7");
    }

    #[test]
    fn a_wrong_stroke_is_explained_by_its_component() {
        let order = |matches| StrokeVerdict::WrongOrder { matches };
        let m = Make::read("言7 吾7", 14).unwrap();
        assert_eq!(m.explain(&order(3), 1), "That is stroke 4 of this component. Write stroke 2 first.");
        assert_eq!(m.explain(&order(7), 2), "That is component 2. Finish component 1 first.");
        assert_eq!(m.explain(&StrokeVerdict::WrongShape, 8), "That is not stroke 2 of component 2. Check its place, length and shape.");
        assert_eq!(m.explain(&StrokeVerdict::WrongDirection, 0), "Stroke 1 of component 1 goes the other way. Start at its other end.");
        let m = Make::read("囗2- 或8 -囗1", 11).unwrap();
        assert_eq!(m.explain(&order(10), 4), "That closes the box. Write the inside first.");
        assert_eq!(m.explain(&order(2), 1), "That is the inside. Start the box first.");
        let m = Make::read("行3- 圭6 -行3", 12).unwrap();
        assert_eq!(m.explain(&order(9), 3), "That comes last in component 1. Write stroke 1 of component 2 first.");
        assert_eq!(Make::one("我", 7).explain(&order(3), 1), "That is stroke 4. Write stroke 2 first.");
    }

    #[test]
    fn a_line_that_does_not_fit_the_strokes_is_refused() {
        for (text, n) in [("女3 子3", 7), ("女3", 3), ("囗2- 或8", 10), ("或8 -囗1", 9), ("女x 子3", 6), ("", 0), ("女0 子3", 3)]
        {
            assert_eq!(Make::read(text, n), None, "{text}");
        }
    }

    #[test]
    fn it_says_when_a_component_is_written() {
        let walk = [vec![9, 10, 11, 12], (0..9).collect::<Vec<_>>()];
        assert_eq!((when_written(&walk[0], &walk), when_written(&walk[1], &walk)), ("written last", "written first"));
        let country = [vec![0, 1, 10], (2..10).collect::<Vec<_>>()];
        assert_eq!(
            (when_written(&country[0], &country), when_written(&country[1], &country)),
            ("starts first, closes last", "written in between")
        );
    }

    #[test]
    fn a_component_by_itself_is_larger_and_in_the_middle() {
        let data = StrokeData {
            strokes: vec!["M 100 700 L 300 700 Q 310 690 300 680 Z".into(), "M600,100C610,110 620,120 630,130Z".into()],
            medians: vec![vec![[100.0, 700.0], [300.0, 690.0]], vec![[600.0, 100.0], [630.0, 130.0]]],
        };
        let (own, fit) = alone(&data, &[0]);
        assert_eq!((own.strokes.len(), own.medians.len(), fit.scale), (1, 1, MOST));
        let a = area(own.strokes.iter().map(String::as_str));
        assert!(((a[0] + a[2]) / 2.0 - CENTER[0]).abs() < 2.0 && ((a[1] + a[3]) / 2.0 - CENTER[1]).abs() < 2.0, "{a:?}");
        assert_eq!(fit.toward_place(1.0), Fit::PLACE);
        let at = Xf::glyph(0.0, 0.0, 1024.0);
        let (p, q) = (fit.on(at).apply([100.0, 700.0]), at.apply(fit.apply([100.0, 700.0])));
        assert!((p[0] - q[0]).abs() < 0.01 && (p[1] - q[1]).abs() < 0.01, "{p:?} {q:?}");
    }
}
