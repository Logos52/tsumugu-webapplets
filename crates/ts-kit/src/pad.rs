//! Writing and drawing characters.
//!
//! - [`Glyph`] is one character with its strokes, ready to draw.
//! - [`Glyphs`] finds glyphs by character.
//! - [`Pad`] takes what the learner draws, by finger, mouse, pen or keyboard.
//! - [`Player`] shows how a character is written.
//! - [`Quiz`] checks stroke by stroke while the learner writes.
//!
//! A pad is a square of 1024 units, whatever its size on the screen, with y pointing down.
//! Stroke data has y pointing up. [`full`] places stroke data over the whole pad, and every
//! stroke that leaves this module is already in the units of the stroke data.

use crate::run::Mark;
use serde_json::value::RawValue;
use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use ts_core::prelude::*;
use ts_ink::brush::{Dab, Style, ribbon};
use ts_ink::geom;
use ts_ink::grid::{GridKind, Weight};
use ts_ink::matcher::{CharGrader, Opts, StrokeVerdict, explain};
use ts_packs::StrokeData;

/// Width and height of a pad in its own units.
pub const SIDE: f32 = 1024.0;

/// Places stroke data over the whole pad.
pub fn full() -> Xf {
    Xf::glyph(0.0, 0.0, SIDE)
}

/// The lines of a practice cell whose top left corner is at `x, y`.
pub fn grid(kind: GridKind, x: f32, y: f32, side: f32) -> Vec<Draw> {
    let k = side / SIDE;
    ts_ink::grid::lines(kind, side)
        .into_iter()
        .map(|l| {
            let pts = vec![[l.a[0] + x, l.a[1] + y], [l.b[0] + x, l.b[1] + y]];
            match l.weight {
                Weight::Main => Draw::line(pts, Ink::Grid, (6.0 * k).max(2.0)),
                Weight::Guide => Draw::dashed(pts, Ink::Grid, (4.0 * k).max(1.5), 22.0 * k, 18.0 * k).alpha(0.75),
            }
        })
        .collect()
}

// ---------------------------------------------------------------- one character

/// A character with its strokes. Outlines are kept ready, so drawing it costs little.
#[derive(Debug)]
pub struct Glyph {
    pub c: String,
    pub data: StrokeData,
    outlines: Vec<Rc<str>>,
    medians: Vec<Rc<[Pt]>>,
    lengths: Vec<f32>,
    spots: OnceCell<Vec<Pt>>,
}

impl PartialEq for Glyph {
    fn eq(&self, o: &Self) -> bool {
        self.c == o.c && self.data == o.data
    }
}

impl Glyph {
    /// `None` when the data is damaged.
    pub fn new(c: &str, data: StrokeData) -> Option<Rc<Glyph>> {
        let fit = !data.strokes.is_empty() && data.strokes.len() == data.medians.len() && data.medians.iter().all(|m| m.len() > 1);
        fit.then(|| {
            Rc::new(Glyph {
                c: c.to_string(),
                outlines: data.strokes.iter().map(|s| Rc::from(s.as_str())).collect(),
                medians: data.medians.iter().map(|m| Rc::from(m.as_slice())).collect(),
                lengths: data.medians.iter().map(|m| geom::length(m)).collect(),
                data,
                spots: OnceCell::new(),
            })
        })
    }
    /// How many strokes it has.
    pub fn count(&self) -> usize {
        self.outlines.len()
    }
    /// The centre line of a stroke, in the units of the stroke data.
    pub fn median(&self, i: usize) -> &[Pt] {
        self.medians.get(i).map_or(&[], |m| m)
    }
    pub fn length(&self, i: usize) -> f32 {
        self.lengths.get(i).copied().unwrap_or(0.0)
    }
    /// One stroke, counted from 0.
    pub fn stroke(&self, i: usize, at: Xf, ink: Ink) -> Draw {
        Draw::path(self.outlines.get(i).cloned().unwrap_or_default(), at, ink)
    }
    /// The first `part` (0 to 1) of a stroke, as a brush would write it.
    pub fn part(&self, i: usize, part: f32, at: Xf, ink: Ink) -> Draw {
        match (self.outlines.get(i), self.medians.get(i)) {
            (Some(o), Some(m)) if part < 1.0 => Draw::Reveal { outline: o.clone(), median: m.clone(), at, ink, part: part.max(0.0) },
            _ => self.stroke(i, at, ink),
        }
    }
    /// Several strokes in one colour. Indexes beyond the last stroke are left out.
    pub fn strokes(&self, range: Range<usize>, at: Xf, ink: Ink) -> Vec<Draw> {
        (range.start..range.end.min(self.count())).map(|i| self.stroke(i, at, ink)).collect()
    }
    /// The whole character.
    pub fn all(&self, at: Xf, ink: Ink) -> Vec<Draw> {
        self.strokes(0..self.count(), at, ink)
    }

    /// Where the number of each stroke goes: beside its start, away from other numbers.
    fn spots(&self) -> &[Pt] {
        self.spots.get_or_init(|| {
            let mut out: Vec<Pt> = vec![];
            for (i, m) in self.medians.iter().enumerate() {
                let ahead = geom::unit(geom::sub(geom::resample(m, 8)[1], m[0]));
                let best = (0..16)
                    .map(|k| {
                        let (s, c) = (k as f32 * std::f32::consts::TAU / 16.0).sin_cos();
                        let p = [(m[0][0] + c * 62.0).clamp(34.0, 990.0), (m[0][1] + s * 62.0).clamp(-90.0, 866.0)];
                        let on_itself = geom::dot([c, s], ahead) * 40.0;
                        let on_numbers: f32 = out.iter().map(|q| (84.0 - geom::distance(*q, p)).max(0.0) * 5.0).sum();
                        let on_ink: f32 = self
                            .medians
                            .iter()
                            .enumerate()
                            .filter(|(j, _)| *j != i)
                            .map(|(_, o)| (64.0 - geom::polyline_distance(p, o)).max(0.0))
                            .sum();
                        (on_itself + on_numbers + on_ink, p)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                out.push(best.map_or(m[0], |b| b.1));
            }
            out
        })
    }
    /// The stroke numbers, from 1, beside the start of each stroke.
    pub fn numbers(&self, range: Range<usize>, at: Xf, ink: Ink) -> Vec<Draw> {
        let k = at.sx.abs();
        let spots = self.spots();
        (range.start..range.end.min(self.count()))
            .flat_map(|i| {
                let p = at.apply(spots[i]);
                [Draw::dot(p, 36.0 * k, Ink::Surface).alpha(0.85), Draw::text(p, (i + 1).to_string(), 54.0 * k, ink)]
            })
            .collect()
    }
    /// A dot where a stroke starts, and an arrow along it to where it ends.
    pub fn arrow(&self, i: usize, at: Xf, ink: Ink) -> Vec<Draw> {
        let Some(m) = self.medians.get(i) else { return vec![] };
        let k = at.sx.abs();
        let pts: Vec<Pt> = geom::resample(m, 33).into_iter().map(|p| at.apply(p)).collect();
        let (tip, before) = (pts[32], pts[29]);
        let d = geom::unit(geom::sub(tip, before));
        let (back, side) = (geom::sub(tip, geom::scale(d, 44.0 * k)), [-d[1] * 27.0 * k, d[0] * 27.0 * k]);
        vec![
            Draw::dashed(pts[..31].to_vec(), ink, 9.0 * k, 26.0 * k, 20.0 * k),
            Draw::shape(vec![tip, geom::add(back, side), geom::sub(back, side)], ink),
            Draw::dot(pts[0], 25.0 * k, ink),
        ]
    }
}

// ---------------------------------------------------------------- finding characters

/// Stroke data by character. The practice set is in the pack "strokes"; other characters have
/// a file each, which is fetched when it is needed (list the pack "strokes/index" for that).
pub struct Glyphs {
    raw: BTreeMap<String, Box<RawValue>>,
    ready: RefCell<BTreeMap<String, Option<Rc<Glyph>>>>,
    others: String,
}

/// The answer to [`Glyphs::fetch`].
#[derive(Clone, Debug)]
pub struct Fetched {
    pub c: String,
    text: Result<String, Fault>,
}

impl Glyphs {
    pub fn new(env: &Env) -> Result<Glyphs, Fault> {
        let others = if env.has_pack("strokes/index") { env.pack("strokes/index")? } else { String::new() };
        Ok(Glyphs { raw: env.pack("strokes")?, ready: RefCell::default(), others })
    }
    /// A character that is here already.
    pub fn get(&self, c: &str) -> Option<Rc<Glyph>> {
        if let Some(g) = self.ready.borrow().get(c) {
            return g.clone();
        }
        let g = serde_json::from_str(self.raw.get(c)?.get()).ok().and_then(|d| Glyph::new(c, d));
        self.ready.borrow_mut().insert(c.to_string(), g.clone());
        g
    }
    /// True when the character belongs to the practice set.
    pub fn has(&self, c: &str) -> bool {
        self.raw.contains_key(c) || matches!(self.ready.borrow().get(c), Some(Some(_)))
    }
    /// True when there is stroke data for it somewhere, here or in a file of its own.
    pub fn exists(&self, c: &str) -> bool {
        self.has(c) || !c.is_empty() && self.others.contains(c)
    }
    /// Asks for the file of a character that is not in the practice set.
    pub fn fetch<M: 'static>(&self, c: &str, cx: &mut Cx<M>, wrap: impl Fn(Fetched) -> M + 'static) {
        let Some(code) = c.chars().next() else { return };
        let c = c.to_string();
        cx.fetch_pack(&format!("strokes/{:x}.json", code as u32), move |text| Some(wrap(Fetched { c: c.clone(), text })));
    }
    /// Gives the character when it is here. Otherwise asks for its file, and the answer comes
    /// as a message for [`Glyphs::take`].
    pub fn want<M: 'static>(&self, c: &str, cx: &mut Cx<M>, wrap: impl Fn(Fetched) -> M + 'static) -> Option<Rc<Glyph>> {
        let g = self.get(c);
        if g.is_none() {
            self.fetch(c, cx, wrap);
        }
        g
    }
    /// Asks for every character of a round that is not here yet, so that the rest of the
    /// round also works without a network.
    pub fn gather<'a, M: 'static>(
        &self,
        all: impl Iterator<Item = &'a str>,
        cx: &mut Cx<M>,
        wrap: impl Fn(Fetched) -> M + Clone + 'static,
    ) {
        for c in all.filter(|c| !self.has(c)) {
            self.fetch(c, cx, wrap.clone());
        }
    }
    /// Keeps a character that has arrived.
    pub fn take(&self, f: Fetched) -> Result<Rc<Glyph>, Fault> {
        let name = format!("strokes of {}", f.c);
        let data: StrokeData = serde_json::from_str(&f.text?).map_err(|e| Fault::pack(&name, e))?;
        let g = Glyph::new(&f.c, data).ok_or_else(|| Fault::pack(&name, "it has no strokes"))?;
        self.ready.borrow_mut().insert(f.c, Some(g.clone()));
        Ok(g)
    }
    /// Characters of the learner's words that can be written here, each in the shortest word
    /// it occurs in. From the default list only the practice set is used, which is always
    /// loaded; the learner's own list also gives characters whose strokes have to be fetched.
    pub fn practice(&self, env: &Env) -> Vec<Target> {
        let own = env.config.vocab.is_some();
        let mut out: Vec<Target> = vec![];
        let mut seen: BTreeMap<char, usize> = BTreeMap::new();
        for w in &env.words {
            for (place, c) in w.w.chars().enumerate() {
                let t = || Target { c: c.to_string(), word: w.w.clone(), place };
                match seen.get(&c) {
                    Some(k) if out[*k].word.chars().count() > w.w.chars().count() => out[*k] = t(),
                    Some(_) => {}
                    None if self.has(c.encode_utf8(&mut [0; 4])) || own && self.exists(c.encode_utf8(&mut [0; 4])) => {
                        seen.insert(c, out.len());
                        out.push(t());
                    }
                    None => {}
                }
            }
        }
        out
    }
}

/// A character to write, in a word that gives its meaning and sound.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub c: String,
    /// A word of the learner's list: `env.word(&t.word)`.
    pub word: String,
    /// Place of the character in the word, counted from 0.
    pub place: usize,
}

impl Target {
    /// Names the item in results and reviews, for example "館@圖書館".
    pub fn id(&self) -> String {
        format!("{}@{}", self.c, self.word)
    }
}

// ---------------------------------------------------------------- the pad

/// A finished stroke of the learner.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// In the units of the stroke data.
    pub pts: Vec<Pt>,
    outline: Rc<[Pt]>,
    pub ink: Ink,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PenKey {
    Go(f32, f32),
    Point,
    End,
    Drop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PadMsg {
    Down(i32, PointerKind, Sample),
    Move(i32, Rc<[Sample]>),
    Up(i32, Sample),
    Cancel(i32),
    Key(PenKey),
    Focus(bool),
}

#[derive(Clone, Debug, PartialEq)]
struct Now {
    /// The pointer that draws, or `None` for the keyboard.
    pointer: Option<i32>,
    pen: bool,
    dabs: Vec<Dab>,
}

impl Now {
    fn add(&mut self, s: &Sample) {
        if self.dabs.last().is_none_or(|l| geom::distance(l.p, s.pt()) > 2.5) {
            self.dabs.push(Dab { p: s.pt(), t: s.t, pressure: s.pressure, pen: self.pen });
        }
    }
    /// A straight line to this point, at an even speed.
    fn line_to(&mut self, p: Pt) {
        let Some(l) = self.dabs.last().copied() else {
            self.dabs.push(Dab { p, t: 0.0, pressure: 0.5, pen: false });
            return;
        };
        let n = (geom::distance(l.p, p) / 14.0).ceil() as usize;
        for i in 1..=n {
            self.dabs.push(Dab { p: geom::lerp(l.p, p, i as f32 / n as f32), t: l.t + i as f64 * 12.0, ..l });
        }
    }
}

/// What the learner writes on. Everything works with a finger, a mouse, a pen and the
/// keyboard: the arrow keys move the pen, Space sets a point, Enter ends the stroke and
/// Escape drops it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub strokes: Vec<Drawn>,
    /// Report taps too. Otherwise a mark shorter than a dot is taken for a slip.
    pub taps: bool,
    pub style: Style,
    now: Option<Now>,
    /// Where the keyboard pen is while the pad has the focus.
    pen: Option<Pt>,
    pen_shown: bool,
    /// A pen has been used, so a touch is the hand resting on the screen.
    pen_used: bool,
}

impl Default for Pad {
    fn default() -> Self {
        let style = Style { size: 52.0, thinning: 0.45, smoothing: 0.5, taper_start: 0.0, taper_end: 34.0 };
        Pad { strokes: vec![], taps: false, style, now: None, pen: None, pen_shown: false, pen_used: false }
    }
}

const MIDDLE: Pt = [SIDE / 2.0, SIDE / 2.0];

impl Pad {
    /// True while a stroke is being drawn.
    pub fn is_drawing(&self) -> bool {
        self.now.is_some()
    }
    /// All finished strokes, in the units of the stroke data.
    pub fn ink(&self) -> Vec<Vec<Pt>> {
        self.strokes.iter().map(|s| s.pts.clone()).collect()
    }
    /// Strokes to keep with the applet's state.
    pub fn save(&self) -> Vec<Vec<[i16; 2]>> {
        self.strokes
            .iter()
            .map(|s| geom::simplify(&s.pts, 1.5).iter().map(|p| [p[0].round() as i16, p[1].round() as i16]).collect())
            .collect()
    }
    pub fn load(&mut self, strokes: &[Vec<[i16; 2]>]) {
        self.strokes = strokes
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| {
                let mut n = Now { pointer: None, pen: false, dabs: vec![] };
                for p in s {
                    n.line_to(full().apply([f32::from(p[0]), f32::from(p[1])]));
                }
                self.finished(&n)
            })
            .collect();
    }
    pub fn undo(&mut self) -> Option<Drawn> {
        self.now = None;
        self.strokes.pop()
    }
    pub fn clear(&mut self) {
        self.now = None;
        self.strokes.clear();
    }

    fn finished(&self, n: &Now) -> Drawn {
        let at = full();
        Drawn { pts: n.dabs.iter().map(|d| at.invert(d.p)).collect(), outline: ribbon(&n.dabs, &self.style).into(), ink: Ink::Fg }
    }
    fn end(&mut self) -> Option<Vec<Pt>> {
        let n = self.now.take()?;
        let d = self.finished(&n);
        if geom::length(&d.pts) < 14.0 {
            return self.taps.then_some(d.pts);
        }
        let pts = d.pts.clone();
        self.strokes.push(d);
        Some(pts)
    }

    /// Returns a stroke when one is finished. It has then been added to `strokes`.
    pub fn update<M: 'static>(&mut self, m: PadMsg, cx: &mut Cx<M>) -> Option<Vec<Pt>> {
        match m {
            PadMsg::Down(id, kind, s) => {
                self.pen_shown = false;
                self.pen_used |= kind == PointerKind::Pen;
                let palm = self.pen_used && kind == PointerKind::Touch;
                if palm || self.now.as_ref().is_some_and(|n| n.pointer.is_some()) {
                    return None;
                }
                let mut n = Now { pointer: Some(id), pen: kind == PointerKind::Pen, dabs: vec![] };
                n.add(&s);
                self.now = Some(n);
            }
            PadMsg::Move(id, at) => {
                if let Some(n) = self.now.as_mut().filter(|n| n.pointer == Some(id)) {
                    at.iter().for_each(|s| n.add(s));
                }
            }
            PadMsg::Up(id, s) => {
                let n = self.now.as_mut().filter(|n| n.pointer == Some(id))?;
                n.add(&s);
                return self.end();
            }
            PadMsg::Cancel(id) => {
                if self.now.as_ref().is_some_and(|n| n.pointer == Some(id)) {
                    self.now = None;
                }
            }
            PadMsg::Focus(true) => {
                self.pen = Some(MIDDLE);
                self.pen_shown = self.now.is_none();
            }
            PadMsg::Focus(false) => {
                self.pen = None;
                if self.now.as_ref().is_some_and(|n| n.pointer.is_none()) {
                    self.now = None;
                }
            }
            PadMsg::Key(k) => {
                let p = self.pen.unwrap_or(MIDDLE);
                self.pen = Some(p);
                self.pen_shown = true;
                match k {
                    PenKey::Go(x, y) => self.pen = Some([(p[0] + x).clamp(0.0, SIDE), (p[1] + y).clamp(0.0, SIDE)]),
                    PenKey::Point => {
                        self.now.get_or_insert_with(|| Now { pointer: None, pen: false, dabs: vec![] }).line_to(p);
                        cx.sfx(Sfx::Tick);
                    }
                    PenKey::End => {
                        self.now.as_mut()?.line_to(p);
                        return self.end();
                    }
                    PenKey::Drop => self.now = None,
                }
            }
        }
        None
    }

    /// The pad. `under` is drawn below the ink and `over` above it.
    pub fn view<M: Clone + 'static>(
        &self,
        open: bool,
        label: impl Into<Str>,
        under: Vec<Draw>,
        over: Vec<Draw>,
        wrap: impl Fn(PadMsg) -> M + Clone + 'static,
    ) -> Node<M> {
        let mut ops = under;
        ops.extend(self.strokes.iter().map(|s| Draw::shape(s.outline.clone(), s.ink)));
        if let Some(n) = &self.now {
            ops.push(Draw::shape(ribbon(&n.dabs, &Style { taper_end: 0.0, ..self.style }), Ink::Fg));
        }
        ops.extend(over);
        if let Some(p) = self.pen.filter(|_| open && self.pen_shown) {
            if let Some(l) = self.now.as_ref().and_then(|n| n.dabs.last()) {
                ops.push(Draw::dashed(vec![l.p, p], Ink::Accent, 8.0, 18.0, 16.0));
            }
            ops.push(Draw::dot(p, 17.0, Ink::Accent));
            for (a, b) in
                [([-46.0, 0.0], [-26.0, 0.0]), ([26.0, 0.0], [46.0, 0.0]), ([0.0, -46.0], [0.0, -26.0]), ([0.0, 26.0], [0.0, 46.0])]
            {
                ops.push(Draw::line(vec![geom::add(p, a), geom::add(p, b)], Ink::Accent, 7.0));
            }
        }
        let label = label.into();
        if !open {
            return div().class("pad").kid(canvas(SIDE, SIDE, ops).role("img").aria(label));
        }
        let drawing = self.now.is_some();
        let at = |f: fn(&Event) -> PadMsg| {
            let w = wrap.clone();
            move |e: &Event| Some(w(f(e)))
        };
        let w = wrap.clone();
        let key = move |e: &Event| {
            if e.command {
                return None;
            }
            let step = if e.shift { 8.0 } else { 32.0 };
            Some(w(PadMsg::Key(match e.key.as_str() {
                "ArrowLeft" => PenKey::Go(-step, 0.0),
                "ArrowRight" => PenKey::Go(step, 0.0),
                "ArrowUp" => PenKey::Go(0.0, -step),
                "ArrowDown" => PenKey::Go(0.0, step),
                " " if !e.repeat => PenKey::Point,
                "Enter" if drawing => PenKey::End,
                "Escape" if drawing => PenKey::Drop,
                _ => return None,
            })))
        };
        let mut c = canvas(SIDE, SIDE, ops)
            .id("pad")
            .role("application")
            .aria(format!("{label}. Arrow keys move the pen, Space sets a point, Enter ends the stroke, Escape drops it."))
            .attr("tabindex", "0")
            .on(On::Down, at(|e| PadMsg::Down(e.pointer, e.kind, e.last())))
            .on(On::Move, at(|e| PadMsg::Move(e.pointer, e.at.as_slice().into())))
            .on(On::Up, at(|e| PadMsg::Up(e.pointer, e.last())))
            .on(On::Cancel, at(|e| PadMsg::Cancel(e.pointer)))
            .on(On::Focus, at(|_| PadMsg::Focus(true)))
            .on(On::Blur, at(|_| PadMsg::Focus(false)))
            .on_key(key);
        if let Some(p) = self.pen {
            c = c.attr("data-pen", format!("{},{}", p[0], p[1]));
        }
        div().class("pad").kid(c)
    }
}

// ---------------------------------------------------------------- showing how it is written

/// Plays the strokes of a character in order. The learner sets the speed, so it also plays
/// when the device asks for less motion.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub glyph: Rc<Glyph>,
    pub playing: bool,
    /// 1 is normal speed.
    pub speed: f32,
    /// Position in milliseconds at normal speed.
    at: f64,
    last: f64,
    /// Start and end of every stroke.
    spans: Vec<(f64, f64)>,
}

/// Time between two strokes at normal speed, in milliseconds.
const PAUSE: f64 = 260.0;

impl Player {
    pub fn new(glyph: Rc<Glyph>) -> Player {
        let mut t = 0.0;
        let spans = (0..glyph.count())
            .map(|i| {
                let from = t;
                let to = from + 180.0 + f64::from(glyph.length(i)) * 0.55;
                t = to + PAUSE;
                (from, to)
            })
            .collect();
        Player { glyph, playing: false, speed: 1.0, at: 0.0, last: 0.0, spans }
    }
    /// Plays on from here, or from the start when it was at the end.
    pub fn play(&mut self, now: f64) {
        if self.finished() {
            self.at = 0.0;
        }
        self.last = now;
        self.playing = true;
    }
    pub fn pause(&mut self) {
        self.playing = false;
    }
    /// Shows the first `n` strokes and stops.
    pub fn show(&mut self, n: usize) {
        self.playing = false;
        self.at = match n {
            0 => 0.0,
            n => self.spans.get(n - 1).or(self.spans.last()).map_or(0.0, |s| s.1),
        };
    }
    pub fn finished(&self) -> bool {
        self.spans.last().is_none_or(|s| self.at >= s.1)
    }
    /// How many strokes are complete.
    pub fn done(&self) -> usize {
        self.spans.iter().take_while(|s| self.at >= s.1).count()
    }
    /// How much of a stroke is drawn, 0 to 1.
    pub fn part(&self, i: usize) -> f32 {
        self.spans.get(i).map_or(0.0, |(a, b)| ((self.at - a) / (b - a)).clamp(0.0, 1.0) as f32)
    }
    /// Returns true when it has just reached the end.
    pub fn tick(&mut self, now: f64) -> bool {
        if !self.playing {
            return false;
        }
        // After a pause of the page, go on where it was.
        let dt = (now - self.last).clamp(0.0, 100.0);
        self.last = now;
        self.at += dt * f64::from(self.speed);
        if self.finished() {
            self.at = self.spans.last().map_or(0.0, |s| s.1);
            self.playing = false;
            return true;
        }
        false
    }
    /// The strokes as far as they are drawn. `now` is the colour of the stroke being written.
    pub fn draw(&self, at: Xf, ink: Ink, now: Ink) -> Vec<Draw> {
        (0..self.glyph.count())
            .filter_map(|i| match self.part(i) {
                p if p <= 0.0 => None,
                p if p >= 1.0 => Some(self.glyph.stroke(i, at, if self.playing && i + 1 == self.done() { now } else { ink })),
                p => Some(self.glyph.part(i, p, at, now)),
            })
            .collect()
    }
}

// ---------------------------------------------------------------- writing with a check of every stroke

/// How one stroke went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// What was wrong with each try before the stroke was right.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrong: Vec<ErrorType>,
    /// The learner asked to see it, or it was shown after several wrong tries.
    #[serde(default)]
    pub shown: bool,
}

/// The strokes written so far, to keep with the applet's state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub steps: Vec<Step>,
    /// The stroke that comes next.
    #[serde(default)]
    pub now: Step,
}

/// What the learner's stroke was.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// The stroke with this index is right.
    Right { stroke: usize },
    /// The stroke with this index was expected. `say` tells the learner what is wrong.
    Wrong { stroke: usize, verdict: StrokeVerdict, say: String },
}

fn kind(v: &StrokeVerdict) -> ErrorType {
    match v {
        StrokeVerdict::WrongOrder { .. } => ErrorType::Order,
        StrokeVerdict::WrongDirection => ErrorType::Direction,
        _ => ErrorType::Shape,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Motion {
    /// A right stroke moves into its place.
    Settle { stroke: usize, from: Vec<Pt> },
    /// A wrong stroke fades.
    Fade { outline: Rc<[Pt]> },
    /// The next stroke is shown.
    Show { stroke: usize },
}

impl Motion {
    fn lasts(&self) -> f64 {
        match self {
            Motion::Settle { .. } => 150.0,
            Motion::Fade { .. } => 420.0,
            Motion::Show { .. } => 1000.0,
        }
    }
}

/// What lies under the ink while the learner writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    pub grid: GridKind,
    /// How strong the character to trace is, from 0 (hidden) to 1.
    pub model: f32,
    /// Colour of the character to trace.
    pub ink: Ink,
    /// Show where the next stroke starts and where it goes.
    pub arrow: bool,
    pub numbers: bool,
}

impl Default for Under {
    fn default() -> Self {
        Under { grid: GridKind::Tian, model: 0.0, ink: Ink::Seal, arrow: false, numbers: false }
    }
}

/// Writing one character with a check of every stroke. A right stroke moves into its place;
/// a wrong one fades, and after `help_after` wrong tries the stroke is shown.
#[derive(Clone)]
pub struct Quiz {
    pub glyph: Rc<Glyph>,
    pub pad: Pad,
    grader: CharGrader,
    /// The strokes that are written.
    pub steps: Vec<Step>,
    /// The stroke that comes next: its wrong tries, and whether it has been shown.
    pub now: Step,
    help_after: u32,
    motions: Vec<(f64, Motion)>,
}

impl Quiz {
    /// `leniency` above 1 forgives more, below 1 less.
    pub fn new(glyph: Rc<Glyph>, leniency: f32) -> Quiz {
        let grader = CharGrader::new(glyph.data.clone(), Opts { leniency, ..Opts::default() });
        Quiz { glyph, pad: Pad::default(), grader, steps: vec![], now: Step::default(), help_after: 3, motions: vec![] }
    }
    /// A stroke is shown by itself after this many wrong tries. 0 never shows it. The
    /// default is 3.
    pub fn help_after(mut self, tries: u32) -> Quiz {
        self.help_after = tries;
        self
    }
    /// Goes on with a character of which some strokes were already written.
    pub fn resume(mut self, w: Written) -> Quiz {
        for s in w.steps {
            if self.grader.force_next() {
                self.steps.push(s);
            }
        }
        self.now = w.now;
        self
    }
    pub fn written(&self) -> Written {
        Written { steps: self.steps.clone(), now: self.now.clone() }
    }
    /// The index of the stroke that comes next.
    pub fn next(&self) -> usize {
        self.steps.len()
    }
    pub fn done(&self) -> bool {
        self.steps.len() >= self.glyph.count()
    }
    /// Strokes that were right at once and without help.
    pub fn clean(&self) -> usize {
        self.steps.iter().filter(|s| s.wrong.is_empty() && !s.shown).count()
    }
    fn all(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().chain([&self.now])
    }
    /// Wrong tries, all strokes together.
    pub fn mistakes(&self) -> u32 {
        self.all().map(|s| s.wrong.len() as u32).sum()
    }
    /// Strokes that had to be shown.
    pub fn helped(&self) -> u32 {
        self.all().filter(|s| s.shown).count() as u32
    }
    /// What went wrong most often.
    pub fn error(&self) -> Option<ErrorType> {
        let of = |e: ErrorType| self.all().flat_map(|s| &s.wrong).filter(|w| **w == e).count();
        [ErrorType::Order, ErrorType::Direction, ErrorType::Shape].into_iter().filter(|e| of(*e) > 0).max_by_key(|e| of(*e))
    }
    /// How the character went as a whole: right at once, right after mistakes, or only with help.
    pub fn mark(&self) -> Mark {
        match (self.helped(), self.mistakes()) {
            (0, 0) => Mark::Right,
            (0, _) => Mark::Half,
            _ => Mark::Wrong,
        }
    }
    /// Fills in a result for the whole character: right when no stroke had to be shown, the
    /// most frequent mistake, and the grade of every stroke.
    pub fn report(&self, r: Scored) -> Scored {
        let mut r = r.right(self.helped() == 0).hints(self.helped()).skill(Skill::Write);
        if let Some(e) = self.error() {
            r = r.error(e);
        }
        r.with("mistakes", self.mistakes()).with("strokes", json!(self.steps))
    }
    /// Shows the next stroke.
    pub fn show<M: 'static>(&mut self, cx: &mut Cx<M>) {
        if !self.done() {
            self.now.shown = true;
            self.motions.retain(|(_, m)| !matches!(m, Motion::Show { .. }));
            self.motions.push((cx.now, Motion::Show { stroke: self.next() }));
            cx.announce(format!("Showing stroke {}", self.next() + 1));
        }
    }

    pub fn update<M: 'static>(&mut self, m: PadMsg, cx: &mut Cx<M>) -> Option<Did> {
        if self.done() {
            return None;
        }
        let pts = self.pad.update(m, cx)?;
        let drawn = self.pad.strokes.pop();
        let stroke = self.next();
        match self.grader.stroke(&pts) {
            StrokeVerdict::Correct => {
                self.steps.push(std::mem::take(&mut self.now));
                self.motions.retain(|(_, m)| !matches!(m, Motion::Show { .. }));
                if !cx.still {
                    let at = full();
                    let from = geom::resample(&pts, 24).into_iter().map(|p| at.apply(p)).collect();
                    self.motions.push((cx.now, Motion::Settle { stroke, from }));
                }
                let row = self.steps.iter().rev().take_while(|s| s.wrong.is_empty()).count();
                cx.sfx(Sfx::Combo(row.min(8) as u8));
                cx.buzz(10);
                Some(Did::Right { stroke })
            }
            verdict => {
                self.now.wrong.push(kind(&verdict));
                if let Some(d) = drawn {
                    self.motions.push((cx.now, Motion::Fade { outline: d.outline }));
                }
                cx.sfx(Sfx::Wrong);
                let say = explain(&verdict, stroke + 1);
                cx.announce(say.clone());
                if self.help_after > 0 && self.now.wrong.len() as u32 >= self.help_after {
                    self.show(cx);
                }
                Some(Did::Wrong { stroke, verdict, say })
            }
        }
    }

    pub fn animating(&self) -> bool {
        !self.motions.is_empty()
    }
    pub fn tick(&mut self, now: f64) {
        self.motions.retain(|(from, m)| now - from < m.lasts());
    }

    /// The pad with the strokes written so far.
    pub fn view<M: Clone + 'static>(
        &self,
        vx: &Vx,
        open: bool,
        label: impl Into<Str>,
        u: &Under,
        wrap: impl Fn(PadMsg) -> M + Clone + 'static,
    ) -> Node<M> {
        let at = full();
        let g = &self.glyph;
        let next = self.next();
        let mut under = grid(u.grid, 0.0, 0.0, SIDE);
        if u.model > 0.0 {
            under.extend(g.strokes(next..g.count(), at, u.ink).into_iter().map(|d| d.alpha(u.model)));
        }
        let settling =
            |i: usize| self.motions.iter().find_map(|(t, m)| matches!(m, Motion::Settle { stroke, .. } if *stroke == i).then_some((*t, m)));
        for i in 0..next.min(g.count()) {
            match settling(i) {
                Some((t, Motion::Settle { from, .. })) => {
                    let k = ((vx.now - t) / 150.0).clamp(0.0, 1.0) as f32;
                    let k = 1.0 - (1.0 - k).powi(3);
                    let to = geom::resample(g.median(i), 24);
                    let dabs: Vec<Dab> = from
                        .iter()
                        .zip(&to)
                        .enumerate()
                        .map(|(n, (a, b))| Dab { p: geom::lerp(*a, at.apply(*b), k), t: n as f64 * 12.0, pressure: 0.5, pen: false })
                        .collect();
                    under.push(Draw::shape(ribbon(&dabs, &Style { size: 52.0 + 12.0 * k, ..self.pad.style }), Ink::Fg));
                }
                _ => under.push(g.stroke(i, at, Ink::Fg)),
            }
        }
        for (t, m) in &self.motions {
            let k = ((vx.now - t) / m.lasts()).clamp(0.0, 1.0) as f32;
            match m {
                Motion::Fade { outline } => {
                    under.push(Draw::shape(outline.clone(), Ink::Bad).alpha(if vx.still { 1.0 } else { 1.0 - k * k }))
                }
                Motion::Show { stroke } => {
                    under.push(g.stroke(*stroke, at, Ink::Line));
                    under.push(g.part(*stroke, if vx.still { 1.0 } else { (k * 1.4).min(1.0) }, at, Ink::Accent));
                }
                Motion::Settle { .. } => {}
            }
        }
        let mut over = vec![];
        if open && u.arrow && !self.done() && !self.pad.is_drawing() {
            over.extend(g.arrow(next, at, Ink::Accent));
        }
        if u.numbers {
            over.extend(g.numbers(next..g.count(), at, Ink::Accent));
        }
        let label = format!("{}. {} of {} strokes written", label.into(), next, g.count());
        self.pad.view(open && !self.done(), label, under, over, wrap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(c: &str) -> Rc<Glyph> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/strokes.json");
        let all: ts_packs::StrokePack = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        Glyph::new(c, all[c].clone()).unwrap()
    }

    #[test]
    fn numbers_do_not_cover_each_other() {
        for c in ["我", "是", "聽", "書", "寫"] {
            let g = glyph(c);
            let s = g.spots();
            for i in 0..s.len() {
                for j in 0..i {
                    assert!(geom::distance(s[i], s[j]) > 45.0, "{c}: numbers {} and {} overlap", j + 1, i + 1);
                }
            }
        }
    }

    #[test]
    fn the_player_draws_every_stroke_in_order() {
        let g = glyph("永");
        let mut p = Player::new(g.clone());
        p.play(0.0);
        let (mut now, mut seen) = (0.0, 0);
        while p.playing {
            now += 16.0;
            p.tick(now);
            assert!(p.done() >= seen);
            seen = p.done();
        }
        assert_eq!(seen, g.count());
        assert_eq!(p.draw(full(), Ink::Fg, Ink::Accent).len(), g.count());
        p.show(2);
        assert_eq!(p.done(), 2);
        p.play(now);
        assert!(p.playing && p.done() == 2);
    }

    #[test]
    fn damaged_data_is_refused() {
        assert!(Glyph::new("永", StrokeData::default()).is_none());
        assert!(Glyph::new("永", StrokeData { strokes: vec!["M0 0".into()], medians: vec![vec![]] }).is_none());
    }
}
