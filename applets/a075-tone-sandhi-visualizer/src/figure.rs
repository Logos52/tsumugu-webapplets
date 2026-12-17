//! The tones of a phrase as shapes over its characters.

use crate::Msg;
use ts_kit::audio::contour::{Position, tone};
use ts_kit::lang::sandhi::{Rule, Spoken};
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;

/// One word of the phrase with the tones of its syllables. A word without a reading has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub tok: Tok,
    pub syl: Vec<Syl>,
    pub tones: Vec<Spoken>,
}

pub fn pieces(env: &Env, toks: &[Tok]) -> Vec<Piece> {
    let mut tones = env.spoken(toks).into_iter();
    toks.iter()
        .map(|t| {
            let syl = if t.is_punct() { vec![] } else { env.lex.syllables(t) };
            Piece { tok: t.clone(), tones: tones.by_ref().take(syl.len()).collect(), syl }
        })
        .collect()
}

impl Piece {
    /// The character that the syllable at `i` belongs to, or the whole word when the two
    /// cannot be matched.
    pub fn char(&self, i: usize) -> String {
        let han: Vec<char> = self.tok.w.chars().filter(|c| is_han(*c)).collect();
        if han.len() == self.syl.len() { han[i].to_string() } else { self.tok.w.clone() }
    }
}

/// What a rule does, in one line. `to` is the tone after the change.
pub fn rule_line(rule: Rule, to: u8) -> Node<Msg> {
    let zh = |c: &'static str| span().zh().text(c);
    match (rule, to) {
        (Rule::ThirdThird, _) => p("A third tone before another third tone is spoken as a second tone."),
        (Rule::Bu, _) => p("").kid(zh("不")).text(" before a fourth tone is spoken as a second tone."),
        (Rule::Yi, 2) => p("").kid(zh("一")).text(" before a fourth tone is spoken as a second tone."),
        (Rule::Yi, 4) => p("").kid(zh("一")).text(" before a first, second or third tone is spoken as a fourth tone."),
        (Rule::Yi, _) => p("").kid(zh("一")).text(" between two equal words is spoken as a neutral tone."),
    }
}

pub fn name(t: u8) -> String {
    if t == 5 { "neutral".into() } else { t.to_string() }
}

const W: f32 = 100.0;
const H: f32 = 96.0;

/// The points of a tone in the box of the drawing. A neutral tone is short.
fn points(t: u8, at: Position) -> Vec<Pt> {
    let (from, wide) = if t == 5 { (0.3, 0.4) } else { (0.0, 1.0) };
    tone(t, at).into_iter().map(|[x, y]| [12.0 + (from + wide * x) * (W - 24.0), H - 12.0 - (y - 1.0) / 4.0 * (H - 24.0)]).collect()
}

fn path(pts: &[Pt]) -> String {
    pts.iter().enumerate().map(|(i, p)| format!("{}{:.1} {:.1}", if i == 0 { "M" } else { "L" }, p[0], p[1])).collect()
}

/// The shape of one syllable on five lines. `part` goes from 0, the dictionary tone, to 1, the
/// tone as it is spoken.
fn shape(t: &Spoken, around: Position, part: f32) -> Node<Msg> {
    let to = points(t.spoken, around);
    let from = points(t.citation, Position::ALONE);
    let changed = t.rule.is_some();
    let k = if changed { part * part * (3.0 - 2.0 * part) } else { 1.0 };
    let now: Vec<Pt> = from.iter().zip(&to).map(|(a, b)| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]).collect();
    let lines = (0..5).map(|i| {
        let y = format!("{:.1}", 12.0 + i as f32 * (H - 24.0) / 4.0);
        sv("line").attr("x1", "0").attr("x2", "100").attr("y1", y.clone()).attr("y2", y)
    });
    svg(W, H)
        .class("tv-shape")
        .hidden_from_readers()
        .kid(sv("g").class("staff").kids(lines))
        .kid(when(changed, || sv("path").class("old").attr("d", path(&from))))
        .kid(sv("path").class(if changed { "new" } else { "same" }).attr("d", path(&now)))
}

/// One word: the tones over its characters, and its meaning under them.
fn word(vx: &Vx, i: usize, p: &Piece, all: &[Spoken], at: usize, part: f32, first: bool) -> Node<Msg> {
    let en = vx.env.gloss(&p.tok);
    let tones = p.tones.iter().enumerate().map(|(k, t)| {
        let near = |n: Option<usize>| n.and_then(|n| all.get(n)).map(|s| s.spoken);
        let around = Position { prev: near((at + k).checked_sub(1)), next: near(Some(at + k + 1)) };
        let changed = t.rule.is_some();
        let num = match changed {
            true => span().class("tv-num changed").text(format!("{} → {}", name(t.citation), name(t.spoken))),
            false => span().class("tv-num").class_if(t.spoken == 5, "small").text(name(t.spoken)),
        };
        div().class("tv-tone").id(format!("tone-{}", at + k)).kid(num).kid(shape(t, around, part))
    });
    let label = if en.is_empty() { p.tok.w.clone() } else { format!("{}, {en}", p.tok.w) };
    let mut tap = zh::cells(&p.tok.w, &p.syl, vx.ruby).class("tv-tap").role("button").aria(label);
    tap = tap.id(format!("w-{i}")).attr("tabindex", if first { "0" } else { "-1" }).attr("data-word", p.tok.w.clone());
    for (n, v) in [("data-en", &p.tok.en), ("data-zy", &p.tok.zy), ("data-py", &p.tok.py)] {
        if let Some(v) = v {
            tap = tap.attr(n, v.clone());
        }
    }
    div().class("tv-word").kid(div().class("tv-tones").kids(tones)).kid(tap).kid(when(!en.is_empty(), || small(en)))
}

/// The whole phrase. The size of the cells follows the width of the page, the longest word and
/// the length of the phrase.
pub fn view(vx: &Vx, pieces: &[Piece], part: f32) -> Node<Msg> {
    let all: Vec<Spoken> = pieces.iter().flat_map(|p| p.tones.clone()).collect();
    let longest = pieces.iter().map(|p| p.tok.w.chars().count()).max().unwrap_or(1).max(1) as f32;
    let room = (vx.width.min(720.0) - 40.0) / longest / if vx.ruby == Ruby::Zhuyin { 1.46 } else { 1.0 };
    let most: f32 = match all.len() {
        0..=3 => 96.0,
        4..=6 => 72.0,
        _ => 52.0,
    };
    let mut at = 0;
    let mut first = true;
    let list: Vec<Node<Msg>> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if p.tok.is_punct() {
                return span().class("tv-punct zh").attr("lang", "zh-Hant-TW").text(p.tok.w.clone());
            }
            let n = word(vx, i, p, &all, at, part, std::mem::take(&mut first));
            at += p.tones.len();
            n
        })
        .collect();
    div()
        .class("tv-figure")
        .class_if(vx.ruby == Ruby::Zhuyin, "zy")
        .style(format!("--cell:{:.0}px", most.min(room).max(30.0)))
        .attr("data-roving", "")
        .kids(list)
}
