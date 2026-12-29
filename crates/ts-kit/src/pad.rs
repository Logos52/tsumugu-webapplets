use crate::component::{self, Fit, Make};
use crate::run::Mark;
use crate::screen::Told;
use serde_json::value::RawValue;
use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use ts_core::prelude::*;
use ts_ink::brush::{Dab, Style, along, ribbon, trail};
use ts_ink::geom;
use ts_ink::grid::{GridKind, Weight};
use ts_ink::matcher::{CharGrader, Opts, StrokeVerdict};
use ts_packs::StrokeData;

pub const SIDE: f32 = 1024.0;
const FACE: f32 = 44.0;
const SIGN: f32 = 24.0;

pub fn full() -> Xf {
    Xf::glyph(0.0, 0.0, SIDE)
}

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

#[derive(Debug)]
pub struct Glyph {
    pub c: String,
    pub data: StrokeData,
    outlines: Vec<Rc<str>>,
    medians: Vec<Rc<[Pt]>>,
    lengths: Vec<f32>,
    spots: OnceCell<Vec<Pt>>,
    fits: OnceCell<Vec<Fit>>,
    pub make: Make,
}

impl PartialEq for Glyph {
    fn eq(&self, o: &Self) -> bool {
        self.c == o.c && self.data == o.data
    }
}

impl Glyph {
    pub fn new(c: &str, data: StrokeData) -> Option<Rc<Glyph>> {
        Glyph::made(c, data, None)
    }

    pub fn made(c: &str, data: StrokeData, of: Option<&str>) -> Option<Rc<Glyph>> {
        let make = of.and_then(|t| Make::read(t, data.strokes.len())).unwrap_or_else(|| Make::one(c, data.strokes.len()));
        let fit = !data.strokes.is_empty() && data.strokes.len() == data.medians.len() && data.medians.iter().all(|m| m.len() > 1);
        fit.then(|| {
            Rc::new(Glyph {
                c: c.to_string(),
                outlines: data.strokes.iter().map(|s| Rc::from(s.as_str())).collect(),
                medians: data.medians.iter().map(|m| Rc::from(m.as_slice())).collect(),
                lengths: data.medians.iter().map(|m| geom::length(m)).collect(),
                data,
                spots: OnceCell::new(),
                fits: OnceCell::new(),
                make,
            })
        })
    }

    pub fn piece(&self, component: usize) -> Option<(Rc<Glyph>, Fit)> {
        let of = self.make.components.get(component)?;
        let (data, fit) = component::alone(&self.data, &of.strokes);
        Glyph::new(&of.name, data).map(|g| (g, fit))
    }

    pub fn in_place(&self, component: usize) -> Option<(Rc<Glyph>, Vec<Draw>)> {
        let of = self.make.components.get(component)?;
        let data = StrokeData {
            strokes: of.strokes.iter().filter_map(|i| self.data.strokes.get(*i).cloned()).collect(),
            medians: of.strokes.iter().filter_map(|i| self.data.medians.get(*i).cloned()).collect(),
        };
        let rest = (0..self.count()).filter(|i| !of.strokes.contains(i)).map(|i| self.stroke(i, full(), Ink::Muted)).collect();
        Glyph::new(&of.name, data).map(|g| (g, rest))
    }

    pub fn component(&self, component: usize, at: Xf, ink: Ink) -> impl Iterator<Item = Draw> + '_ {
        self.make.components[component].strokes.iter().map(move |i| self.stroke(*i, at, ink))
    }

    pub fn drawn<M>(&self, ink: impl Fn(usize) -> Ink) -> Node<M> {
        self.drawn_part(|i| Some(ink(i)))
    }

    pub fn drawn_part<M>(&self, ink: impl Fn(usize) -> Option<Ink>) -> Node<M> {
        let ops = (0..self.count()).filter_map(|i| Some(self.stroke(i, full(), ink(i)?))).collect();
        canvas(SIDE, SIDE, ops).class("drawn").hidden_from_readers()
    }

    pub fn to_review(&self, w: &Written) -> Vec<usize> {
        let slip = |i: &usize| w.steps.get(*i).is_some_and(|s| s.shown || !s.wrong.is_empty());
        (0..self.make.components.len()).filter(|c| self.make.components[*c].strokes.iter().any(slip)).collect()
    }

    pub fn reviewed<M>(&self, w: &Written, whole: bool) -> Node<M> {
        if !self.make.many() {
            return empty();
        }
        let again = self.to_review(w);
        let inks: Vec<Ink> =
            (0..self.make.components.len()).map(|i| if whole || again.contains(&i) { Ink::Accent } else { Ink::Fg }).collect();
        self.sum(&inks, Some(Ink::Fg), format!("{} is made of {} components", self.c, inks.len()))
    }

    fn fits(&self) -> &[Fit] {
        let outline = |i: &usize| self.outlines.get(*i).map(|o| &**o);
        let of = |c: &component::Component| Fit::of(component::area(c.strokes.iter().filter_map(outline)));
        self.fits.get_or_init(|| self.make.components.iter().map(of).collect())
    }

    pub fn sum<M>(&self, inks: &[Ink], whole: Option<Ink>, said: impl Into<Str>) -> Node<M> {
        let (mut ops, mut x) = (vec![], 0.0);
        let sign = |x: f32, s: &'static str| Draw::text([x + SIGN / 2.0, FACE / 2.0], s, 22.0, Ink::Muted);
        for (i, ink) in inks.iter().enumerate().take(self.make.components.len()) {
            if i > 0 {
                ops.push(sign(x, "+"));
                x += SIGN;
            }
            ops.extend(self.component(i, self.fits()[i].on(Xf::glyph(x, 0.0, FACE)), *ink));
            x += FACE;
        }
        if let Some(ink) = whole {
            ops.push(sign(x, "="));
            ops.extend(self.all(Xf::glyph(x + SIGN, 0.0, FACE), ink));
            x += SIGN + FACE;
        }
        canvas(x, FACE, ops).class("sum").style(format!("--w:{x}px")).aria(said)
    }

    pub fn count(&self) -> usize {
        self.outlines.len()
    }

    pub fn median(&self, i: usize) -> &[Pt] {
        self.medians.get(i).map_or(&[], |m| m)
    }
    pub fn length(&self, i: usize) -> f32 {
        self.lengths.get(i).copied().unwrap_or(0.0)
    }

    pub fn stroke(&self, i: usize, at: Xf, ink: Ink) -> Draw {
        Draw::path(self.outlines.get(i).cloned().unwrap_or_default(), at, ink)
    }

    pub fn part(&self, i: usize, part: f32, at: Xf, ink: Ink) -> Draw {
        match (self.outlines.get(i), self.medians.get(i)) {
            (Some(o), Some(m)) if part < 1.0 => Draw::Reveal { outline: o.clone(), median: m.clone(), at, ink, part: part.max(0.0) },
            _ => self.stroke(i, at, ink),
        }
    }

    pub fn strokes(&self, range: Range<usize>, at: Xf, ink: Ink) -> Vec<Draw> {
        (range.start..range.end.min(self.count())).map(|i| self.stroke(i, at, ink)).collect()
    }

    pub fn all(&self, at: Xf, ink: Ink) -> Vec<Draw> {
        self.strokes(0..self.count(), at, ink)
    }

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

    pub fn numbers(&self, range: Range<usize>, at: Xf, ink: Ink) -> Vec<Draw> {
        let k = at.sx.abs();
        let spots = self.spots();
        (range.start..range.end.min(self.count()))
            .flat_map(|i| {
                let p = at.apply(spots[i]);
                [Draw::dot(p, 36.0 * k, Ink::Surface).alpha(0.85), Draw::text(p, (self.make.spot(i).stroke + 1).to_string(), 54.0 * k, ink)]
            })
            .collect()
    }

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

pub struct Glyphs {
    raw: BTreeMap<String, Box<RawValue>>,
    makes: BTreeMap<String, String>,
    ready: RefCell<BTreeMap<String, Option<Rc<Glyph>>>>,
    others: String,
}

#[derive(Clone, Debug)]
pub struct Fetched {
    pub c: String,
    text: Result<String, Fault>,
}

impl Glyphs {
    pub fn new(env: &Env) -> Result<Glyphs, Fault> {
        let others = if env.has_pack("strokes/index") { env.pack("strokes/index")? } else { String::new() };
        let makes = if env.has_pack("strokes/parts") { env.pack("strokes/parts")? } else { BTreeMap::new() };
        Ok(Glyphs { raw: env.pack("strokes")?, makes, ready: RefCell::default(), others })
    }

    pub fn get(&self, c: &str) -> Option<Rc<Glyph>> {
        if let Some(g) = self.ready.borrow().get(c) {
            return g.clone();
        }
        let g = serde_json::from_str(self.raw.get(c)?.get()).ok().and_then(|d| Glyph::made(c, d, self.made_of(c)));
        self.ready.borrow_mut().insert(c.to_string(), g.clone());
        g
    }

    fn made_of(&self, c: &str) -> Option<&str> {
        self.makes.get(c).map(String::as_str)
    }

    pub fn has(&self, c: &str) -> bool {
        self.raw.contains_key(c) || matches!(self.ready.borrow().get(c), Some(Some(_)))
    }

    pub fn face<M>(&self, c: &str, ink: impl Fn(&Glyph, usize) -> Ink) -> Node<M> {
        let name = |class: &str| span().class(class).zh().text(c.to_string());
        match self.get(c) {
            Some(g) => span().class("written").kid(name("sr")).kid(g.drawn(|i| ink(&g, i))),
            None => span().class("written").kid(name("typed")),
        }
    }

    pub fn exists(&self, c: &str) -> bool {
        self.has(c) || !c.is_empty() && self.others.contains(c)
    }

    pub fn fetch<M: 'static>(&self, c: &str, cx: &mut Cx<M>, wrap: impl Fn(Fetched) -> M + 'static) {
        let Some(code) = c.chars().next() else { return };
        let c = c.to_string();
        cx.fetch_pack(&format!("strokes/{:x}.json", code as u32), move |text| Some(wrap(Fetched { c: c.clone(), text })));
    }

    pub fn want<M: 'static>(&self, c: &str, cx: &mut Cx<M>, wrap: impl Fn(Fetched) -> M + 'static) -> Option<Rc<Glyph>> {
        let g = self.get(c);
        if g.is_none() {
            self.fetch(c, cx, wrap);
        }
        g
    }

    pub fn gather<'a, M: 'static>(
        &self,
        all: impl Iterator<Item = &'a str>,
        cx: &mut Cx<M>,
        wrap: impl Fn(Fetched) -> M + Clone + 'static,
    ) {
        for c in all.filter(|c| !self.has(c)).collect::<BTreeSet<_>>() {
            self.fetch(c, cx, wrap.clone());
        }
    }

    pub fn take(&self, f: Fetched) -> Result<Rc<Glyph>, Fault> {
        let name = format!("strokes of {}", f.c);
        let data: StrokeData = serde_json::from_str(&f.text?).map_err(|e| Fault::pack(&name, e))?;
        let g = Glyph::made(&f.c, data, self.made_of(&f.c)).ok_or_else(|| Fault::pack(&name, "it has no strokes"))?;
        self.ready.borrow_mut().insert(f.c, Some(g.clone()));
        Ok(g)
    }

    pub fn why_none(env: &Env) -> Fault {
        if env.online() {
            Fault::pack("vocab", "none of its characters has stroke data")
        } else {
            Fault::new(ErrorCode::NetworkNeeded, "The strokes of these characters have not been loaded, and there is no connection.")
        }
    }

    pub fn practice(&self, env: &Env) -> Vec<Target> {
        self.of(&env.words, (env.config.vocab.is_some() || env.book.is_some()) && env.online())
    }

    pub fn of(&self, words: &[Word], can_fetch: bool) -> Vec<Target> {
        let mut out: Vec<Target> = vec![];
        let mut seen: BTreeMap<char, usize> = BTreeMap::new();
        for w in words {
            for (place, c) in w.w.chars().enumerate() {
                let t = || Target { c: c.to_string(), word: w.w.clone(), place };
                match seen.get(&c) {
                    Some(k) if out[*k].word.chars().count() > w.w.chars().count() => out[*k] = t(),
                    Some(_) => {}
                    None if self.has(c.encode_utf8(&mut [0; 4])) || can_fetch && self.exists(c.encode_utf8(&mut [0; 4])) => {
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

#[cfg(not(target_arch = "wasm32"))]
pub fn from_files(c: &str) -> Option<Rc<Glyph>> {
    let read = |p: &str| std::fs::read_to_string(ts_core::host::root().join("packs").join(p)).ok();
    let known: BTreeMap<String, StrokeData> = serde_json::from_str(&read("strokes.json")?).ok()?;
    let made: BTreeMap<String, String> = serde_json::from_str(&read("strokes/parts.json")?).ok()?;
    let more = || serde_json::from_str(&read(&format!("strokes/{:x}.json", c.chars().next()? as u32))?).ok();
    Glyph::made(c, known.get(c).cloned().or_else(more)?, made.get(c).map(String::as_str))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub c: String,

    pub word: String,

    pub place: usize,
}

impl Target {
    pub fn id(&self) -> String {
        format!("{}@{}", self.c, self.word)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub pts: Vec<Pt>,
    pub trail: Rc<[(Pt, f32)]>,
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

#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub strokes: Vec<Drawn>,

    pub taps: bool,
    pub style: Style,
    pub unseen: bool,
    now: Option<Now>,

    pen: Option<Pt>,
    pen_shown: bool,

    pen_used: bool,
}

impl Default for Pad {
    fn default() -> Self {
        let style = Style { size: 52.0, thinning: 0.45, smoothing: 0.5, taper_end: 34.0, ..Style::default() };
        Pad { strokes: vec![], taps: false, style, unseen: false, now: None, pen: None, pen_shown: false, pen_used: false }
    }
}

const MIDDLE: Pt = [SIDE / 2.0, SIDE / 2.0];

impl Pad {
    pub fn is_drawing(&self) -> bool {
        self.now.is_some()
    }

    pub fn trail(&self) -> Vec<(Pt, f32)> {
        self.now.as_ref().map_or(vec![], |n| trail(&n.dabs, &Style { taper_end: 0.0, lift: 0.0, ..self.style }))
    }

    pub fn ink(&self) -> Vec<Vec<Pt>> {
        self.strokes.iter().map(|s| s.pts.clone()).collect()
    }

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
        let trail = trail(&n.dabs, &self.style);
        let pts = n.dabs.iter().map(|d| at.invert(d.p)).collect();
        Drawn { pts, outline: along(&trail).into(), trail: trail.into(), ink: Ink::Fg }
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
        if let Some(n) = self.now.as_ref().filter(|_| !self.unseen) {
            ops.push(Draw::shape(ribbon(&n.dabs, &Style { taper_end: 0.0, lift: 0.0, ..self.style }), Ink::Fg));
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

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub glyph: Rc<Glyph>,
    pub playing: bool,

    pub speed: f32,

    at: f64,
    last: f64,

    spans: Vec<(f64, f64)>,
}

const PAUSE: f64 = 260.0;
const BETWEEN: f64 = 620.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayerMsg {
    Play,
    Pause,
    Next,
    Back,
    To(f32),
}

impl Player {
    pub fn new(glyph: Rc<Glyph>) -> Player {
        let mut t = 0.0;
        let spans = (0..glyph.count())
            .map(|i| {
                let from = t;
                let to = from + 180.0 + f64::from(glyph.length(i)) * 0.55;
                t = to + if glyph.make.turns.iter().any(|t| t.strokes.end == i + 1) { BETWEEN } else { PAUSE };
                (from, to)
            })
            .collect();
        Player { glyph, playing: false, speed: 1.0, at: 0.0, last: 0.0, spans }
    }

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

    pub fn show(&mut self, n: usize) {
        self.go_to(n as f32);
    }

    pub fn place(&self) -> f32 {
        let done = self.done();
        done as f32 + self.part(done)
    }

    pub fn go_to(&mut self, place: f32) {
        self.playing = false;
        let place = place.clamp(0.0, self.spans.len() as f32);
        let (whole, part) = (place as usize, f64::from(place.fract()));
        self.at = match (self.spans.get(whole), whole.checked_sub(1).and_then(|i| self.spans.get(i))) {
            (Some((a, b)), _) if part > 0.0 => a + (b - a) * part,
            (_, Some(last)) => last.1,
            _ => 0.0,
        };
    }

    pub fn update(&mut self, m: PlayerMsg, now: f64) {
        match m {
            PlayerMsg::Play => self.play(now),
            PlayerMsg::Pause => self.pause(),
            PlayerMsg::Next => self.go_to(self.place().floor() + 1.0),
            PlayerMsg::Back => self.go_to((self.place().ceil() - 1.0).max(0.0)),
            PlayerMsg::To(place) => self.go_to(place),
        }
    }

    pub fn bar<M: Clone + 'static>(&self, wrap: impl Fn(PlayerMsg) -> M + 'static) -> Node<M> {
        let wrap: Rc<dyn Fn(PlayerMsg) -> M> = Rc::new(wrap);
        let n = self.glyph.count();
        let press = |name: &'static str, face: &str, m| button().class("tool").aria(name).kid(icon(face)).on_click(wrap(m));
        let (play, m) = if self.playing { ("Pause", PlayerMsg::Pause) } else { ("Play", PlayerMsg::Play) };
        let (to, keys) = (wrap.clone(), wrap.clone());
        div()
            .class("player")
            .kid(press(play, if self.playing { "pause" } else { "play" }, m).id("player-play").hotkey(" "))
            .kid(press("Back one stroke", "back", PlayerMsg::Back).id("player-back"))
            .kid(
                el("input")
                    .attr("type", "range")
                    .attr("min", "0")
                    .attr("max", n.to_string())
                    .attr("step", "0.05")
                    .id("player-place")
                    .aria("Strokes")
                    .attr("aria-valuetext", format!("{} of {n} strokes", self.done()))
                    .value(((self.place() * 20.0).round() / 20.0).to_string())
                    .on_input(move |v| to(PlayerMsg::To(v.parse().unwrap_or(0.0))))
                    .on_key(move |e| match e.key.as_str() {
                        "ArrowLeft" | "ArrowDown" => Some(keys(PlayerMsg::Back)),
                        "ArrowRight" | "ArrowUp" => Some(keys(PlayerMsg::Next)),
                        _ => None,
                    }),
            )
            .kid(press("On one stroke", "next", PlayerMsg::Next).id("player-next"))
            .kid(span().class("num").hidden_from_readers().text(format!("{}/{n}", self.done())))
    }
    pub fn finished(&self) -> bool {
        self.spans.last().is_none_or(|s| self.at >= s.1)
    }

    pub fn done(&self) -> usize {
        self.spans.iter().take_while(|s| self.at >= s.1).count()
    }

    pub fn part(&self, i: usize) -> f32 {
        self.spans.get(i).map_or(0.0, |(a, b)| ((self.at - a) / (b - a)).clamp(0.0, 1.0) as f32)
    }

    pub fn tick(&mut self, now: f64) -> bool {
        if !self.playing {
            return false;
        }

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

    pub fn draw(&self, at: Xf, ink: Ink, now: Ink) -> Vec<Draw> {
        (0..self.glyph.count())
            .filter_map(|i| match self.part(i) {
                p if p <= 0.0 => None,
                p if p >= 1.0 => Some(self.glyph.stroke(i, at, ink)),
                p => Some(self.glyph.part(i, p, at, now)),
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrong: Vec<ErrorType>,

    #[serde(default)]
    pub shown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub steps: Vec<Step>,

    #[serde(default)]
    pub now: Step,
}

impl Written {
    fn all(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().chain([&self.now])
    }

    pub fn clean(&self) -> usize {
        self.steps.iter().filter(|s| s.wrong.is_empty() && !s.shown).count()
    }

    pub fn mark(&self) -> Mark {
        if self.all().any(|s| s.shown) {
            Mark::Wrong
        } else if self.all().any(|s| !s.wrong.is_empty()) {
            Mark::Half
        } else {
            Mark::Right
        }
    }
}

pub fn told(strokes: usize, clean: usize, mark: Mark) -> (Told, String) {
    let again = match strokes.saturating_sub(clean) {
        1 => "1 stroke".to_string(),
        some => format!("{some} strokes"),
    };
    match mark {
        Mark::Right => (Told::Ok, "Every stroke right".into()),
        Mark::Half => (Told::Ok, format!("Right, with a second try at {again}")),
        _ => (Told::Bad, format!("{again} to practice again")),
    }
}

pub fn told_by_component(g: &Glyph, w: &Written) -> (Told, String) {
    let mark = w.mark();
    let again: Vec<String> = g.to_review(w).iter().map(|i| (i + 1).to_string()).collect();
    let (Some((last, more)), true) = (again.split_last(), g.make.many()) else {
        return told(g.count(), w.clean(), mark);
    };
    let which = if more.is_empty() { format!("omponent {last}") } else { format!("omponents {} and {last}", more.join(", ")) };
    match mark {
        Mark::Wrong => (Told::Bad, format!("C{which} to practice again")),
        _ => (Told::Ok, format!("Right, with a second try in c{which}")),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Right { stroke: usize },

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
    Settle { stroke: usize, from: Vec<Pt> },

    Fade { outline: Rc<[Pt]> },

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    pub grid: GridKind,

    pub model: f32,

    pub ink: Ink,

    pub rest: f32,

    pub past: f32,

    pub arrow: bool,
    pub numbers: bool,
}

impl Default for Under {
    fn default() -> Self {
        Under { grid: GridKind::Tian, model: 0.0, ink: Ink::Accent, rest: 1.0, past: 0.0, arrow: false, numbers: false }
    }
}

const STUCK: usize = 3;

#[derive(Clone)]
pub struct Quiz {
    pub glyph: Rc<Glyph>,
    pub pad: Pad,
    grader: CharGrader,

    pub steps: Vec<Step>,

    pub now: Step,
    earlier: Vec<Step>,
    around: Vec<Draw>,
    help_after: u32,
    own: bool,
    motions: Vec<(f64, Motion)>,
}

impl Quiz {
    pub fn new(glyph: Rc<Glyph>, leniency: f32) -> Quiz {
        let grader = CharGrader::new(glyph.data.clone(), Opts { leniency, ..Opts::default() });
        Quiz {
            glyph,
            pad: Pad::default(),
            grader,
            steps: vec![],
            now: Step::default(),
            earlier: vec![],
            around: vec![],
            help_after: 3,
            own: false,
            motions: vec![],
        }
    }

    pub fn help_after(mut self, tries: u32) -> Quiz {
        self.help_after = tries;
        self
    }

    pub fn own_ink(mut self, pad: Pad, ink: &[Vec<[i16; 2]>]) -> Quiz {
        (self.own, self.pad) = (true, pad);
        self.pad.load(ink);
        self
    }

    pub fn after(mut self, earlier: Vec<Step>) -> Quiz {
        self.earlier = earlier;
        self
    }

    pub fn around(mut self, rest: Vec<Draw>) -> Quiz {
        self.around = rest;
        self
    }

    pub fn resume(mut self, w: Written) -> Quiz {
        for s in w.steps {
            if self.grader.force_next() {
                self.steps.push(s);
            }
        }
        self.now = w.now;
        self
    }

    pub fn keep_pen(&mut self, before: &Quiz) {
        let Pad { pen, pen_shown, pen_used, .. } = before.pad;
        self.pad = Pad { pen: pen.map(|_| MIDDLE), pen_shown, pen_used, ..std::mem::take(&mut self.pad) };
    }
    pub fn written(&self) -> Written {
        Written { steps: self.steps.clone(), now: self.now.clone() }
    }

    pub fn next(&self) -> usize {
        self.steps.len()
    }
    pub fn done(&self) -> bool {
        self.steps.len() >= self.glyph.count()
    }

    pub fn clean(&self) -> usize {
        self.steps.iter().filter(|s| s.wrong.is_empty() && !s.shown).count()
    }
    fn all(&self) -> impl Iterator<Item = &Step> {
        self.earlier.iter().chain(&self.steps).chain([&self.now])
    }

    pub fn mistakes(&self) -> u32 {
        self.all().map(|s| s.wrong.len() as u32).sum()
    }

    pub fn helped(&self) -> u32 {
        self.all().filter(|s| s.shown).count() as u32
    }

    pub fn error(&self) -> Option<ErrorType> {
        let of = |e: ErrorType| self.all().flat_map(|s| &s.wrong).filter(|w| **w == e).count();
        [ErrorType::Order, ErrorType::Direction, ErrorType::Shape].into_iter().filter(|e| of(*e) > 0).max_by_key(|e| of(*e))
    }

    pub fn mark(&self) -> Mark {
        match (self.helped(), self.mistakes()) {
            (0, 0) => Mark::Right,
            (0, _) => Mark::Half,
            _ => Mark::Wrong,
        }
    }

    pub fn report(&self, r: Scored) -> Scored {
        let mut r = r.right(self.helped() == 0).hints(self.helped()).skill(Skill::Write);
        if let Some(e) = self.error() {
            r = r.error(e);
        }
        r.with("mistakes", self.mistakes()).with("strokes", json!(self.steps))
    }

    pub fn show<M: 'static>(&mut self, cx: &mut Cx<M>) {
        if !self.done() {
            self.now.shown = true;
            self.motions.retain(|(_, m)| !matches!(m, Motion::Show { .. }));
            self.motions.push((cx.now, Motion::Show { stroke: self.next() }));
            cx.announce(format!("Showing {}", self.glyph.make.name_of(self.next())));
        }
    }

    pub fn stuck(&self) -> bool {
        !self.done() && self.now.wrong.len() >= STUCK
    }

    pub fn draw_it<M: 'static>(&mut self, cx: &mut Cx<M>) -> Option<Did> {
        let stroke = self.next();
        if !self.grader.force_next() {
            return None;
        }
        self.now.shown = true;
        self.steps.push(std::mem::take(&mut self.now));
        self.motions.retain(|(_, m)| !matches!(m, Motion::Show { .. }));
        cx.announce(format!("Written: {}", self.glyph.make.name_of(stroke)));
        Some(Did::Right { stroke })
    }

    pub fn update<M: 'static>(&mut self, m: PadMsg, cx: &mut Cx<M>) -> Option<Did> {
        if self.done() {
            return None;
        }
        let pts = self.pad.update(m, cx)?;
        let mut drawn = self.pad.strokes.pop();
        let stroke = self.next();
        match self.grader.stroke(&pts) {
            StrokeVerdict::Correct => {
                self.steps.push(std::mem::take(&mut self.now));
                self.motions.retain(|(_, m)| !matches!(m, Motion::Show { .. }));
                if self.own {
                    self.pad.strokes.extend(drawn.take());
                } else if !cx.still {
                    let at = full();
                    let from = geom::resample(&pts, 24).into_iter().map(|p| at.apply(p)).collect();
                    self.motions.push((cx.now, Motion::Settle { stroke, from }));
                }
                if !self.done() {
                    cx.sfx(Sfx::Tick);
                }
                cx.buzz(10);
                Some(Did::Right { stroke })
            }
            verdict => {
                self.now.wrong.push(kind(&verdict));
                if let Some(d) = drawn {
                    self.motions.push((cx.now, Motion::Fade { outline: d.outline }));
                }
                cx.sfx(Sfx::Wrong);
                let say = self.glyph.make.explain(&verdict, stroke);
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
        under.extend(self.around.iter().cloned());
        if u.model > 0.0 {
            let turn = g.make.turns.iter().find(|t| t.strokes.contains(&next)).map_or(g.count(), |t| t.strokes.end);
            under.extend(g.strokes(turn..g.count(), at, Ink::Line).into_iter().map(|d| d.alpha(u.rest)));
            under.extend(g.strokes(next..turn, at, u.ink).into_iter().map(|d| d.alpha(u.model)));
        }
        if u.past > 0.0 {
            under.extend(g.all(at, Ink::Fg).into_iter().map(|d| d.alpha(u.past)));
        }
        let settling =
            |i: usize| self.motions.iter().find_map(|(t, m)| matches!(m, Motion::Settle { stroke, .. } if *stroke == i).then_some((*t, m)));
        for i in (0..next.min(g.count())).filter(|i| !self.own || self.steps[*i].shown) {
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
        let open = open && !self.done();
        let pad = self.pad.view(open, label, under, over, wrap);
        if open { pad } else { pad.id("pad") }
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
    fn the_player_goes_to_any_place_and_steps_by_whole_strokes() {
        let mut p = Player::new(glyph("永"));
        for i in 0..=100 {
            let to = i as f32 * 0.05;
            p.go_to(to);
            assert!((p.place() - to).abs() < 0.001, "{} instead of {to}", p.place());
        }
        p.go_to(2.4);
        let steps =
            [(PlayerMsg::Next, 3.0), (PlayerMsg::Next, 4.0), (PlayerMsg::Back, 3.0), (PlayerMsg::To(0.5), 0.5), (PlayerMsg::Back, 0.0)];
        for (m, to) in steps.into_iter().chain([(PlayerMsg::Back, 0.0), (PlayerMsg::To(9.0), 5.0), (PlayerMsg::Next, 5.0)]) {
            p.update(m, 0.0);
            assert_eq!((p.place(), p.playing), (to, false), "{m:?}");
        }
        assert!(p.finished());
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
