use ts_kit::pad::{Did, Fetched, Written, told_by_component};
use ts_kit::prelude::*;

const ROUND: usize = 3;
pub const PASSES: usize = 3;
const MODEL: [f32; PASSES] = [0.34, 0.13, 0.0];
const REST: [f32; PASSES] = [1.0, 0.45, 0.0];
const TOO_MANY: u32 = 2;
const BACK: u32 = 2;
const HELP_AFTER: u32 = 2;
const FADE: f64 = 700.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Target>,
    voice: usize,
    pass: usize,
    back: u32,
    written: Written,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Target>,
    pub next: Vec<Target>,
    voice: usize,
    next_voice: usize,

    pub pass: usize,
    pub back: u32,
    since: Option<f64>,
    pub quiz: Option<Quiz>,
    written: Written,
    pub said: Option<String>,
    pub speaker: Speaker,
    glyphs: Glyphs,
    leniency: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Start,
    Strokes(Fetched),
    Pad(PadMsg),
    Hint,
    DrawIt,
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
    fn last_pass(&self) -> bool {
        self.pass + 1 >= PASSES
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let mut all = self.glyphs.practice(&env);
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|t| (past.get(&t.c).copied().unwrap_or(0), env.word(&t.word).map_or(9, |w| w.level)));
        all.truncate(ROUND);
        cx.rng.shuffle(&mut all);
        self.next = all;
        self.next_voice = cx.rng.below(Voice::COUNT);
        self.load(cx, &self.next, self.next_voice);
        self.load(cx, &self.missed(), self.voice);
    }
    fn missed(&self) -> Vec<Target> {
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
        self.ask(cx);
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        if let Some(clip) = self.clip(&cx.env) {
            self.speaker.play(cx, Play::one(clip), Msg::Sound);
        }
    }
    fn open(&mut self, written: Written, cx: &mut Cx<Msg>) {
        let c = self.item().c.clone();
        (self.quiz, self.written) = (None, written);
        if let Some(g) = self.glyphs.want(&c, cx, Msg::Strokes) {
            self.set_up(g);
        }
    }
    fn set_up(&mut self, g: Rc<Glyph>) {
        let written = std::mem::take(&mut self.written);
        self.quiz = Some(Quiz::new(g, self.leniency).help_after(HELP_AFTER).resume(written));
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        (self.pass, self.back, self.since) = (0, 0, None);
        self.open(Written::default(), cx);
        self.said = None;
        self.speaker.reset();
        self.say(cx);
    }
    fn wrote(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        let slips = q.mistakes() + q.helped();
        let too_many = slips >= TOO_MANY && self.back < BACK && self.pass > 0;
        if self.last_pass() && !too_many {
            let ms = self.run.judge(cx, q.mark(), "pad");
            let t = &self.items[self.run.at()];
            let passes = PASSES as u32 + self.back * 2;
            cx.result(q.report(Scored::new(self.run.id())).ms(ms).word(&t.c).with("in", t.word.as_str()).with("passes", passes));
            cx.focus("next");
            return;
        }
        if too_many {
            self.back += 1;
            self.pass -= 1;
        } else {
            self.pass += 1;
        }
        let mut new = Quiz::new(q.glyph.clone(), self.leniency).help_after(HELP_AFTER);
        new.keep_pen(q);
        self.quiz = Some(new);
        self.since = (!cx.still).then_some(cx.now);
        cx.sfx(Sfx::Whoosh);
        cx.announce(self.ask_line());
    }
    fn ask_line(&self) -> &'static str {
        match self.pass {
            0 => "Pass 1 of 3: trace it",
            1 => "Pass 2 of 3: a fainter model",
            _ => "Pass 3 of 3: no model",
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 85,
        slug: "fading-trace",
        title: "Trace as it fades",
        how: "Trace the character three times. The model under your pen gets fainter each time, and the third time it is gone. If a pass goes badly, the model comes back for one more pass.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "tracing", "faint", "alone", "mistake", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = ".scene ~ .dock > .say { flex-basis: 130px; text-wrap: balance; }";

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            voice: 0,
            next_voice: 0,
            pass: 0,
            back: 0,
            since: None,
            quiz: None,
            written: Written::default(),
            said: None,
            speaker: Speaker::default(),
            glyphs: Glyphs::new(&cx.env)?,
            leniency: cx.env.option("leniency", 1.0),
        };
        if app.glyphs.practice(&cx.env).is_empty() {
            return Err(Glyphs::why_none(&cx.env));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.pass < PASSES
            && s.items.iter().all(|t| cx.env.word(&t.word).is_some())
        {
            (app.run, app.items, app.voice, app.pass, app.back) = (s.run, s.items, s.voice, s.pass, s.back);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                app.open(s.written, cx);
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
                let items = self.missed();
                self.begin(items, self.voice, cx);
            }
            Msg::Strokes(f) => {
                let here = f.c == self.items.get(self.run.at()).map_or("", |t| t.c.as_str());
                match self.glyphs.take(f) {
                    Ok(g) if here && self.quiz.is_none() => self.set_up(g),
                    Ok(_) => {}
                    Err(e) if here => cx.fail(e),
                    Err(_) => {}
                }
            }
            Msg::Pad(m) => {
                if let Some(did) = self.quiz.as_mut().and_then(|q| q.update(m, cx)) {
                    self.wrote(did, cx);
                }
            }
            Msg::DrawIt => {
                if let Some(did) = self.quiz.as_mut().and_then(|q| q.draw_it(cx)) {
                    self.wrote(did, cx);
                }
            }
            Msg::Hint => {
                if let Some(q) = &mut self.quiz {
                    q.show(cx);
                }
            }
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.quiz = None;
                    self.prepare(cx);
                } else {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Trace each character three times. The model fades each time, until only the grid is left.", Msg::Start)
                .sign("pen")
                .kid(book::chooser(vx.env, Msg::From))
                .view(),
            Stage::Done => {
                let again = self.run.missed().into_iter().filter_map(|id| self.items.iter().find(|t| t.id() == id));
                let row = |t: &Target| screen::word_row(vx, &t.word, vx.env.word(&t.word).map_or("", |w| &w.en));
                end(&self.run, Msg::Start)
                    .review("Trace these again", again.map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            stage => self.trace(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, &self.quiz) {
            (Stage::Idle, _) => "idle",
            (Stage::Told, _) => "complete",
            (Stage::Done, _) => "done",
            (Stage::Ask, Some(q)) if !q.now.wrong.is_empty() => "mistake",
            (Stage::Ask, _) => ["tracing", "faint", "alone"][self.pass.min(PASSES - 1)],
        }
    }

    fn save(&self) -> Value {
        let written = self.quiz.as_ref().map_or_else(|| self.written.clone(), Quiz::written);
        json!(Saved { run: self.run.clone(), items: self.items.clone(), voice: self.voice, pass: self.pass, back: self.back, written })
    }

    fn animating(&self) -> bool {
        self.since.is_some() || self.quiz.as_ref().is_some_and(Quiz::animating)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.since = self.since.filter(|t| cx.now - t < FADE);
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
    }
}

impl App {
    fn under(&self, vx: &Vx) -> Under {
        let k = self.since.map_or(1.0, |t| ((vx.now - t) / FADE).clamp(0.0, 1.0) as f32);
        Under { model: MODEL[self.pass], rest: REST[self.pass], past: (1.0 - k).powi(2), arrow: self.pass == 0, ..Under::default() }
    }

    fn trace(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let t = self.item();
        let Some(w) = vx.env.word(&t.word) else { return empty() };
        let gap = if self.last_pass() && !told { t.place } else { usize::MAX };
        let prompt = div()
            .class("prompt")
            .kid(zh::cells_gap(&w.w, &w.syl, vx.ruby.always(), gap).class("small"))
            .kid(span().class("en").text(w.en.clone()))
            .kid(match self.clip(vx.env) {
                Some(_) => self.speaker.small("Play the word", Some(Msg::Play)).hotkey("p"),
                None => empty(),
            });
        let pad = match &self.quiz {
            Some(q) => q.view(vx, !told, self.ask_line(), &self.under(vx), Msg::Pad),
            None => p("Loading the strokes.").class("muted"),
        };
        let body = div()
            .class("scene")
            .kid(h2(if told { "Written without the model" } else { self.ask_line() }).class("ask"))
            .kid(prompt)
            .kid(pad);
        screen::scene(self.run.strip(), body, if told { self.verdict(vx, w) } else { self.help() })
    }

    fn help(&self) -> Node<Msg> {
        let Some(q) = &self.quiz else { return dock("", vec![]) };
        let draw = when(q.stuck(), || btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt));
        let hint = when(self.pass > 0, || btn("Show the next stroke").class("btn").id("hint").hotkey("h").on_click(Msg::Hint));
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(hint).button(draw).view(),
            None if self.back > 0 && q.next() == 0 && self.pass + 1 < PASSES => {
                dock("The model is back for one more pass.", vec![hint, draw])
            }
            None => dock(format!("{}.", q.glyph.make.plain(q.next())), vec![hint, draw]),
        }
    }

    fn verdict(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let Some(q) = &self.quiz else { return empty() };
        let written = q.written();
        let (kind, head) = told_by_component(&q.glyph, &written);
        verdict(kind, head)
            .kid(when(!q.glyph.make.many(), || screen::word_row(vx, &w.w, &w.en)))
            .kid(q.glyph.reviewed(&written, false))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
