pub mod order;

use order::Ask;
use ts_kit::ink::grid::GridKind;
use ts_kit::pad::{Fetched, SIDE, full, grid};
use ts_kit::prelude::*;

const ROUND: usize = 5;
const WRITE: f64 = 420.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Target>,
    turn: usize,
    voice: usize,
    at: usize,
    missed: Vec<usize>,
    given: Option<Vec<usize>>,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Target>,
    pub next: Vec<Target>,
    turn: usize,
    voice: usize,
    next_voice: usize,

    pub glyph: Option<Rc<Glyph>>,
    pub asks: Vec<Ask>,
    pub at: usize,
    pub missed: Vec<usize>,
    pub given: Option<Vec<usize>>,
    marked: Option<usize>,
    wrote: Option<(f64, usize)>,
    pub speaker: Speaker,
    glyphs: Glyphs,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Start,
    Strokes(Fetched),
    Press(Pt),
    Mark(i32),
    Take,
    Play,
    Sound(Sound),
    Next,
    OnlyMissed,
}

fn spoken(env: &Env, voice: usize, of: &[Target], at: usize) -> Option<Clip> {
    env.say(Voice::turn(voice + at), env.word(&of.get(at)?.word)?)
}

impl App {
    pub fn item(&self) -> &Target {
        &self.items[self.run.at()]
    }
    fn clip(&self, env: &Env) -> Option<Clip> {
        spoken(env, self.voice, &self.items, self.run.at())
    }
    pub fn ask(&self) -> Option<Ask> {
        self.asks.get(self.at).copied()
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let mut all = self.glyphs.practice(&env);
        cx.rng.shuffle(&mut all);
        let one = |t: &Target| self.glyphs.get(&t.c).is_some_and(|g| g.count() == 1);
        all.retain(|t| !one(t));
        all.sort_by_cached_key(|t| (past.get(&t.c).copied().unwrap_or(0), env.word(&t.word).map_or(9, |w| w.level)));
        all.truncate(ROUND);
        cx.rng.shuffle(&mut all);
        self.next = all;
        self.next_voice = cx.rng.below(Voice::COUNT);
        self.load(cx, &self.next, self.next_voice);
        self.load(cx, &self.left(), self.voice);
    }
    fn left(&self) -> Vec<Target> {
        let missed = self.run.missed();
        self.items.iter().filter(|t| missed.contains(&t.id().as_str())).cloned().collect()
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &[Target], voice: usize) {
        let env = cx.env.clone();
        self.glyphs.gather(of.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
        cx.preload((0..of.len()).filter_map(|i| spoken(&env, voice, of, i)));
    }
    fn begin(&mut self, items: Vec<Target>, voice: usize, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(Target::id).collect(), cx.now);
        (self.items, self.voice) = (items, voice);
        self.turn = cx.rng.below(6);
        self.open_next(cx);
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        if let Some(clip) = self.clip(&cx.env) {
            self.speaker.play(cx, Play::one(clip), Msg::Sound);
        }
    }
    fn open_next(&mut self, cx: &mut Cx<Msg>) {
        (self.at, self.given, self.marked, self.wrote) = (0, None, None, None);
        self.missed.clear();
        self.open(cx);
        self.speaker.reset();
        self.say(cx);
        cx.focus("pad");
    }
    fn open(&mut self, cx: &mut Cx<Msg>) {
        let c = self.item().c.clone();
        let g = self.glyphs.want(&c, cx, Msg::Strokes);
        self.set_up(g);
    }
    fn set_up(&mut self, g: Option<Rc<Glyph>>) {
        self.asks = g.as_ref().map_or_else(Vec::new, |g| order::questions(g, order::asked(g, self.turn + self.run.at())));
        self.glyph = g;
    }

    fn take(&mut self, strokes: Vec<usize>, cx: &mut Cx<Msg>) {
        let (Some(ask), Some(g)) = (self.ask(), self.glyph.clone()) else { return };
        if strokes != ask.answer(&g) {
            if self.given.is_none() {
                self.missed.push(self.at);
            }
            cx.announce(ask.why(&g, &strokes));
            (self.given, self.marked) = (Some(strokes), None);
            feel::wrong(cx, "pad");
            return;
        }
        let from = ask.written(&g);
        (self.given, self.marked) = (None, None);
        self.at += 1;
        self.wrote = (!cx.still).then_some((cx.now, from));
        if let Some(next) = self.ask() {
            cx.sfx(Sfx::Pick);
            cx.buzz(10);
            cx.announce(next.title(&g));
            return;
        }
        let mark = match self.missed.len() {
            0 => Mark::Right,
            1 if self.asks.len() > 2 => Mark::Half,
            _ => Mark::Wrong,
        };
        let ms = self.run.judge(cx, mark, "pad");
        let t = &self.items[self.run.at()];
        let mut r = Scored::new(self.run.id()).right(self.missed.is_empty()).skill(Skill::Write).ms(ms).word(&t.c);
        if !self.missed.is_empty() {
            r = r.error(ErrorType::Order);
        }
        cx.result(r.with("in", t.word.as_str()).with("asked", self.asks.len() as u32).with("missed", json!(self.missed)));
        cx.focus("next");
    }
    fn written(&self, g: &Glyph) -> usize {
        self.ask().map_or(g.count(), |a| a.written(g))
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 80,
        slug: "next-stroke-prediction",
        title: "Which stroke comes next?",
        how: "The character is gray at first. Press the component that comes next, anywhere on it. For one of the components, you also press its strokes one by one. With the keyboard, the left and right arrows go through the choices, and Enter takes one.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "asking", "mistake", "complete", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = ".pad.press { cursor: pointer; } .scene ~ .dock > .say { flex-basis: 130px; text-wrap: balance; }";

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            turn: 0,
            voice: 0,
            next_voice: 0,
            glyph: None,
            asks: vec![],
            at: 0,
            missed: vec![],
            given: None,
            marked: None,
            wrote: None,
            speaker: Speaker::default(),
            glyphs: Glyphs::new(&cx.env)?,
        };
        if app.glyphs.practice(&cx.env).is_empty() {
            return Err(Glyphs::why_none(&cx.env));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.items.iter().all(|t| cx.env.word(&t.word).is_some())
        {
            (app.run, app.items, app.voice, app.turn) = (s.run, s.items, s.voice, s.turn);
            (app.at, app.missed, app.given) = (s.at, s.missed, s.given);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                app.open(cx);
                app.load(cx, &app.items, app.voice);
            }
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, self.next_voice, cx);
            }
            Msg::OnlyMissed => {
                let items = self.left();
                self.begin(items, self.voice, cx);
            }
            Msg::Strokes(f) => {
                let here = f.c == self.items.get(self.run.at()).map_or("", |t| t.c.as_str());
                match self.glyphs.take(f) {
                    Ok(g) if here && self.glyph.is_none() => self.set_up(Some(g)),
                    Ok(_) => {}
                    Err(e) if here => cx.fail(e),
                    Err(_) => {}
                }
            }
            Msg::Press(p) => {
                self.marked = None;
                if let Some(s) = self.ask().zip(self.glyph.as_ref()).and_then(|(a, g)| a.nearest(g, p)) {
                    self.take(s, cx);
                }
            }
            Msg::Mark(by) => {
                let Some(n) = self.ask().zip(self.glyph.as_ref()).map(|(a, g)| a.choices(g).len()) else { return };
                let to = self.marked.map_or(if by > 0 { 0 } else { n - 1 }, |m| (m as i32 + by).rem_euclid(n as i32) as usize);
                self.marked = Some(to);
                cx.announce(format!("Choice {} of {n}, from the left", to + 1));
            }
            Msg::Take => {
                let all = self.ask().zip(self.glyph.as_ref()).map(|(a, g)| a.choices(g));
                if let Some(s) = self.marked.and_then(|m| all?.into_iter().nth(m)) {
                    self.take(s, cx);
                }
            }
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.glyph = None;
                    self.prepare(cx);
                } else {
                    self.open_next(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                start("A character is written in front of you. Press what comes next: the component first, then its strokes.", Msg::Start)
                    .sign("pen")
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            Stage::Done => {
                let again = self.run.missed().into_iter().filter_map(|id| self.items.iter().find(|t| t.id() == id));
                let row = |t: &Target| screen::word_row(vx, &t.word, vx.env.word(&t.word).map_or("", |w| &w.en));
                end(&self.run, Msg::Start)
                    .review("Look at these again", again.map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            stage => self.order(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Told => "complete",
            Stage::Done => "done",
            Stage::Ask if self.given.is_some() => "mistake",
            Stage::Ask => "asking",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            run: self.run.clone(),
            items: self.items.clone(),
            turn: self.turn,
            voice: self.voice,
            at: self.at,
            missed: self.missed.clone(),
            given: self.given.clone(),
        })
    }

    fn animating(&self) -> bool {
        self.wrote.is_some()
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.wrote = self.wrote.filter(|(t, _)| cx.now - t < WRITE);
    }
}

impl App {
    fn order(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let t = self.item();
        let Some(w) = vx.env.word(&t.word) else { return empty() };
        let prompt = div()
            .class("prompt")
            .kid(zh::cells(&w.w, &w.syl, vx.ruby.always()).class("small"))
            .kid(span().class("en").text(w.en.clone()))
            .kid(match self.clip(vx.env) {
                Some(_) => self.speaker.small("Play the word", Some(Msg::Play)).hotkey("p"),
                None => empty(),
            });
        let title = match (&self.glyph, self.ask()) {
            (Some(g), Some(a)) => a.title(g),
            _ if told => "The whole character",
            _ => "Which stroke comes first?",
        };
        let sheet = self.glyph.as_ref().map_or_else(|| p("Loading the strokes.").class("muted"), |g| self.sheet(vx, g));
        let body = div().class("scene").kid(h2(title).class("ask")).kid(prompt).kid(sheet);
        screen::scene(self.run.strip(), body, self.foot(told))
    }

    fn sheet(&self, vx: &Vx, g: &Glyph) -> Node<Msg> {
        let (at, written) = (full(), self.written(g));
        let mut ops = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        let choices = self.ask().map_or_else(Vec::new, |a| a.choices(g));
        let open: BTreeSet<usize> = choices.iter().flatten().copied().collect();
        ops.extend((written..g.count()).filter(|i| !open.contains(i)).map(|i| g.stroke(i, at, Ink::Line)));
        ops.extend(open.iter().map(|i| g.stroke(*i, at, Ink::Field)));
        let (since, from) = self.wrote.unwrap_or((vx.now, written));
        let k = ((vx.now - since) / WRITE).clamp(0.0, 1.0) as f32 * (written - from) as f32;
        let part = |i: usize| if i < from || self.wrote.is_none() { 1.0 } else { (k - (i - from) as f32).clamp(0.0, 1.0) };
        ops.extend((from..written).filter(|i| part(*i) < 1.0).map(|i| g.stroke(i, at, Ink::Line)));
        ops.extend((0..written).filter(|i| part(*i) > 0.0).map(|i| g.part(i, part(i), at, Ink::Fg)));
        if let (Some(given), Some(a)) = (&self.given, self.ask()) {
            ops.extend(given.iter().map(|i| g.stroke(*i, at, Ink::Bad).alpha(0.75)));
            ops.extend(a.answer(g).into_iter().map(|i| g.stroke(i, at, Ink::Accent)));
        }
        if let Some(s) = self.marked.and_then(|m| choices.get(m)) {
            ops.extend(s.iter().map(|i| g.stroke(*i, at, Ink::Accent).alpha(0.6)));
        }
        if self.ask().is_none() && self.wrote.is_none() {
            ops.extend(g.numbers(0..g.count(), at, Ink::Muted));
        }
        let said = format!("{written} of {} strokes written", g.count());
        let Some(ask) = self.ask() else {
            return div().class("pad").kid(canvas(SIDE, SIDE, ops).role("img").aria(said)).id("pad");
        };
        let key = |e: &Event| match e.key.as_str() {
            _ if e.command => None,
            "ArrowRight" | "ArrowDown" => Some(Msg::Mark(1)),
            "ArrowLeft" | "ArrowUp" => Some(Msg::Mark(-1)),
            "Enter" | " " if !e.repeat => Some(Msg::Take),
            _ => None,
        };
        let spot = self.marked.and_then(|m| ask.spot(g, choices.get(m)?));
        let mut c = canvas(SIDE, SIDE, ops)
            .id("pad")
            .role("application")
            .aria(format!(
                "{} {said}, {} choices. Left and right arrow keys go through them, Enter takes one.",
                ask.title(g),
                choices.len()
            ))
            .attr("tabindex", "0")
            .on(On::Down, |e| Some(Msg::Press(e.last().pt())))
            .on_key(key);
        if let Some(p) = spot {
            c = c.attr("data-spot", format!("{},{}", p[0], p[1]));
        }
        div().class("pad press").kid(c)
    }

    fn foot(&self, told: bool) -> Node<Msg> {
        let Some(g) = &self.glyph else { return dock("", vec![]) };
        if told {
            return self.verdict(g);
        }
        let Some(ask) = self.ask() else { return dock("", vec![]) };
        match (&self.given, ask) {
            (Some(s), _) => verdict(Told::Bad, ask.why(g, s)).text("Press the blue one to go on.").view(),
            (None, Ask::Component(_)) => dock("Press any part of the component.", vec![]),
            (None, Ask::Stroke(s)) => dock(format!("{}.", g.make.plain(s)), vec![]),
        }
    }

    fn verdict(&self, g: &Glyph) -> Node<Msg> {
        let (kind, head) = match self.missed.len() {
            0 => (Told::Ok, "Every one right".to_string()),
            1 => (Told::Info, "1 slip in the order".to_string()),
            bad => (Told::Info, format!("{bad} slips in the order")),
        };
        let slips: BTreeSet<usize> = self.missed.iter().map(|i| g.make.spot(self.asks[*i].written(g)).component).collect();
        let inks: Vec<Ink> = (0..g.make.components.len()).map(|i| if slips.contains(&i) { Ink::Accent } else { Ink::Fg }).collect();
        let sum = when(g.make.many(), || g.sum(&inks, Some(Ink::Fg), format!("{} is made of {} components", g.c, inks.len())));
        verdict(kind, head)
            .kid(when(g.make.has_box(), || p("With a box: start the box, write the inside, close the box.")))
            .kid(sum)
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
