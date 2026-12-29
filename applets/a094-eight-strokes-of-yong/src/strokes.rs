use ts_kit::ink::{geom, path};
use ts_kit::packs::StrokeData;
use ts_kit::pad::Glyph;
use ts_kit::prelude::*;

pub struct Named {
    pub id: &'static str,
    pub name: &'static str,
    pub tip: &'static str,
    pub zh: (&'static str, &'static str),
    pub old: (&'static str, &'static str, &'static str),
}

pub const EIGHT: [Named; 8] = [
    Named {
        id: "dot",
        name: "Dot",
        tip: "Press from the upper left to the lower right. It starts thin and ends round.",
        zh: ("點", "ㄉㄧㄢˇ"),
        old: ("側", "ㄘㄜˋ", "side"),
    },
    Named {
        id: "horizontal",
        name: "Horizontal",
        tip: "Go from left to right, and press a little at the end.",
        zh: ("橫", "ㄏㄥˊ"),
        old: ("勒", "ㄌㄜˋ", "bridle"),
    },
    Named {
        id: "vertical",
        name: "Vertical",
        tip: "Go straight down and keep the same weight on the brush.",
        zh: ("豎", "ㄕㄨˋ"),
        old: ("努", "ㄋㄨˇ", "strive"),
    },
    Named {
        id: "hook",
        name: "Hook",
        tip: "Stop for a moment at the bottom, then turn to the left and lift into a point.",
        zh: ("鉤", "ㄍㄡ"),
        old: ("趯", "ㄊㄧˋ", "jump"),
    },
    Named {
        id: "rising",
        name: "Rising",
        tip: "Press on the left, then go up to the right.",
        zh: ("挑", "ㄊㄧㄠˇ"),
        old: ("策", "ㄘㄜˋ", "horsewhip"),
    },
    Named {
        id: "long-falling",
        name: "Long left-falling",
        tip: "Curve down to the left. The brush lifts little by little, so the line ends in a point.",
        zh: ("撇", "ㄆㄧㄝˇ"),
        old: ("掠", "ㄌㄩㄝˋ", "skim"),
    },
    Named {
        id: "short-falling",
        name: "Short left-falling",
        tip: "Short and quick, down to the left, like a bird that pecks.",
        zh: ("短撇", "ㄉㄨㄢˇ ㄆㄧㄝˇ"),
        old: ("啄", "ㄓㄨㄛˊ", "peck"),
    },
    Named {
        id: "right-falling",
        name: "Right-falling",
        tip: "Start light, press harder on the way down to the right, then lift at the end.",
        zh: ("捺", "ㄋㄚˋ"),
        old: ("磔", "ㄓㄜˊ", "tear apart"),
    },
];

pub const WHOLE: &str = "whole";

const CUTS: [&[Pt]; 5] = [&[], &[[511.0, 582.0], [481.0, 28.0]], &[[375.0, 399.0]], &[], &[]];
const FINE: usize = 160;

fn nearest(line: &[Pt], p: Pt) -> usize {
    (0..line.len()).min_by(|a, b| geom::distance(line[*a], p).total_cmp(&geom::distance(line[*b], p))).unwrap_or(0)
}

pub fn eight(whole: &Glyph) -> Option<Rc<Glyph>> {
    let mut out = StrokeData { strokes: vec![], medians: vec![] };
    for (i, cuts) in CUTS.iter().enumerate() {
        let line = geom::resample(whole.median(i), FINE);
        let shape: Vec<Vec<Pt>> = path::flatten(whole.data.strokes.get(i)?, 1.0);
        let mut ends: Vec<usize> = cuts.iter().map(|p| nearest(&line, *p)).collect();
        ends.push(line.len() - 1);
        let mut from = 0;
        for to in ends {
            let here = |p: &Pt| {
                let k = nearest(&line, *p);
                (from == 0 || k >= from) && (to == line.len() - 1 || k <= to)
            };
            let part: Vec<String> = shape
                .iter()
                .map(|poly| poly.iter().copied().filter(here).collect::<Vec<Pt>>())
                .filter(|poly| poly.len() > 2)
                .map(|poly| path::to_svg(&poly, true))
                .collect();
            out.strokes.push(part.concat());
            out.medians.push(geom::resample(&line[from..=to], 9));
            from = to;
        }
    }
    (out.strokes.len() == EIGHT.len()).then(|| Glyph::new(&whole.c, out)).flatten()
}
