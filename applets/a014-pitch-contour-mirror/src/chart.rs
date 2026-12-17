//! The chart: the line of the model, the learner's line on the same axis, and the characters
//! under the part of the line that belongs to them.

use ts_kit::audio::contour::{self, Segment};
use ts_kit::audio::pitch::Contour;
use ts_kit::prelude::*;
use ts_kit::sound;

const ORDINAL: [&str; 6] = ["first", "second", "third", "fourth", "fifth", "sixth"];

/// The shape of a tone in words.
pub fn shape(tone: u8) -> &'static str {
    match tone {
        1 => "high and level",
        2 => "rising",
        3 => "low",
        4 => "falling",
        _ => "short and light",
    }
}

/// What differs most between the two lines, as a fact about the lines. It never calls a tone
/// right or wrong, because the line shows pitch and nothing else.
pub fn hint(learner: &Contour, model: &[Segment]) -> String {
    let s = contour::describe(learner, model);
    if s.contains("right shape") {
        return "The two lines have nearly the same shape.".into();
    }
    let Some((yours, model)) = s.split_once("; it should ") else { return s };
    let yours = yours
        .replace("is too high", "is higher than the model")
        .replace("is too low", "is lower than the model")
        .replace("is too long", "is longer than the model")
        .replace("falls from too high", "starts high and falls");
    let model = match model.trim_end_matches('.') {
        "be short and light, with no tone of its own" => "is short and light, with no tone of its own",
        "rise from the middle to high" => "rises from the middle to high",
        "fall from high to low" => "falls from high to low",
        "go down low first and then rise" => "goes down low first and then rises",
        "stay high and level" => "stays high and level",
        "stay low and not rise" => "stays low and does not rise",
        other => return format!("{yours}. In the model it should {other}."),
    };
    format!("{yours}; the model {model}.")
}

/// Says where a tone changes when the word is spoken, so the line does not seem to contradict
/// the tone marks above it.
pub fn change(spoken: &[ts_kit::lang::sandhi::Spoken]) -> Option<String> {
    let (i, s) = spoken.iter().enumerate().find(|(_, s)| s.spoken != s.citation)?;
    Some(format!("The {} syllable is written with tone {} and spoken with tone {}.", ORDINAL.get(i)?, s.citation, s.spoken))
}

/// The learner's line on the axis of the model.
pub fn learner(c: &Contour, model: &[Segment]) -> Vec<[f32; 2]> {
    // A little room is kept, so that the line is never cut by the edge.
    contour::normalise_to(c, model).into_iter().map(|[x, y]| [x, y.clamp(0.7, 5.3)]).collect()
}

/// Height of the model at `x`.
fn model_at(model: &[Segment], x: f32) -> Option<f32> {
    height(&model.iter().find(|s| x <= s.end).or(model.last())?.pts, x)
}
fn height(pts: &[[f32; 2]], x: f32) -> Option<f32> {
    let near = |a: &&[f32; 2], b: &&[f32; 2]| (a[0] - x).abs().total_cmp(&(b[0] - x).abs());
    pts.iter().min_by(near).map(|p| p[1])
}

/// What moves on the chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moving {
    Nothing,
    /// A dot runs along the model.
    Model(f32),
    /// A dot runs along the learner's line.
    Mine(f32),
    /// The learner's line has been drawn up to here.
    Drawn(f32),
}

pub struct Chart<'a> {
    pub word: &'a str,
    pub tones: &'a [u8],
    pub heard: Option<&'a Contour>,
    pub moving: Moving,
}

impl Chart<'_> {
    pub fn view<M>(&self) -> Node<M> {
        const W: f32 = 640.0;
        const BAND: f32 = 64.0;
        let model = contour::word(self.tones);
        let mut pts = self.heard.map(|c| learner(c, &model));
        if let (Moving::Drawn(x), Some(p)) = (self.moving, &mut pts) {
            p.retain(|q| q[0] <= x);
        }
        let mut n = sound::pitch(&model, pts.as_deref().map(|p| (p, self.gaps())), self.label(&model));
        let Node::El(e) = &mut n else { return n };
        let Some(c) = &mut e.canvas else { return n };
        let top = c.h;
        let at = |x: f32, y: f32| [28.0 + x * (W - 56.0), top - 30.0 - (y - 1.0) / 4.0 * (top - 60.0)];
        let mut ops = c.ops.to_vec();
        let han: Vec<char> = self.word.chars().filter(|c| ts_kit::lang::script::is_han(*c)).collect();
        for (i, s) in model.iter().enumerate() {
            if i > 0 {
                let x = at(s.start, 1.0)[0];
                ops.push(Draw::dashed(vec![[x, 14.0], [x, top + BAND - 14.0]], Ink::Grid, 1.5, 6.0, 6.0));
            }
            if han.len() == model.len() {
                let x = at((s.start + s.end) / 2.0, 1.0)[0];
                ops.push(Draw::text([x, top + BAND / 2.0 - 4.0], han[i].to_string(), 46.0, Ink::Fg).font(Font::Zh));
            }
        }
        let dot = match self.moving {
            Moving::Model(x) => model_at(&model, x).map(|y| (x, y)),
            Moving::Mine(x) => pts.as_deref().and_then(|p| height(p, x)).map(|y| (x, y)),
            _ => None,
        };
        if let Some((x, y)) = dot {
            ops.push(Draw::dot(at(x, y), 15.0, Ink::Surface));
            ops.push(Draw::dot(at(x, y), 11.0, Ink::Seal));
        }
        c.h = top + BAND;
        c.ops = Rc::new(ops);
        n.id("chart")
    }
    fn gaps(&self) -> &[[f32; 2]] {
        self.heard.map_or(&[], |c| &c.gaps)
    }
    fn label(&self, model: &[Segment]) -> String {
        let each: Vec<String> = self
            .tones
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let name = if (1..=4).contains(t) { format!("tone {t}") } else { "neutral tone".into() };
                format!("{} syllable {name}, {}", ORDINAL.get(i).unwrap_or(&"next"), shape(*t))
            })
            .collect();
        let mut s = format!("Pitch of the model: {}.", each.join("; "));
        if let Some(c) = self.heard {
            s.push_str(" Your voice is drawn over it. ");
            s.push_str(&hint(c, model));
        }
        s
    }
}
