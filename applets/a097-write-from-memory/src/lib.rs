use ts_kit::pad::{Did, Fetched, Written};
use ts_kit::prelude::*;

const ROUND: usize = 6;

const HELP_AFTER: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Target>,
    voice: usize,
    written: Written,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Target>,
    pub next: Vec<Target>,
    voice: usize,
    next_voice: usize,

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
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let mut all = self.glyphs.practice(&env);
        cx.rng.shuffle(&mut all);
        all.sort_by_key(|t| (past.get(&t.c).copied().unwrap_or(0), env.word(&t.word).map_or(9, |w| w.level)));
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
        let ms = self.run.judge(cx, q.mark(), "pad");
        let t = &self.items[self.run.at()];
        cx.result(q.report(Scored::new(self.run.id())).ms(ms).word(&t.c).with("in", t.word.as_str()));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 97,
        slug: "write-from-memory",
        title: "Write from memory",
        how: "Read the meaning and the reading, then write the missing character in the square, stroke by stroke. After two wrong tries you see the next stroke.",
        packs: &["book1", "strokes", "strokes/index"],
        states: &["idle", "writing", "mistake", "hint", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            voice: 0,
            next_voice: 0,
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
            && s.items.iter().all(|t| cx.env.word(&t.word).is_some())
        {
            (app.run, app.items, app.voice) = (s.run, s.items, s.voice);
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
            Stage::Idle => start("You get the meaning and the reading of a word. Write the missing character from memory.", Msg::Start)
                .sign("pen")
                .kid(book::chooser(vx.env, Msg::From))
                .view(),
            Stage::Done => {
                let again = self.run.missed().into_iter().filter_map(|id| self.items.iter().find(|t| t.id() == id));
                let row = |t: &Target| screen::word_row(vx, &t.word, vx.env.word(&t.word).map_or("", |w| &w.en));
                end(&self.run, Msg::Start)
                    .review("Write these again", again.map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            stage => self.write(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, &self.quiz) {
            (Stage::Idle, _) => "idle",
            (Stage::Told, _) => "complete",
            (Stage::Done, _) => "done",
            (Stage::Ask, Some(q)) if q.now.shown => "hint",
            (Stage::Ask, Some(q)) if !q.now.wrong.is_empty() => "mistake",
            (Stage::Ask, _) => "writing",
        }
    }

    fn save(&self) -> Value {
        let written = self.quiz.as_ref().map_or_else(|| self.written.clone(), Quiz::written);
        json!(Saved { run: self.run.clone(), items: self.items.clone(), voice: self.voice, written })
    }

    fn animating(&self) -> bool {
        self.quiz.as_ref().is_some_and(Quiz::animating)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
    }
}

impl App {
    fn write(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let t = self.item();
        let Some(w) = vx.env.word(&t.word) else { return empty() };
        let gap = if told { usize::MAX } else { t.place };
        let ruby = if told || self.clip(vx.env).is_none() { vx.ruby.always() } else { vx.ruby };
        let alone = w.w.chars().count() == 1;
        let ask = if alone { "Write the character" } else { "Write the missing character" };
        let prompt = div()
            .class("prompt")
            .kid(zh::cells_gap(&w.w, &w.syl, ruby, gap).class("small"))
            .kid(span().class("en").text(w.en.clone()))
            .kid(match self.clip(vx.env) {
                Some(_) => self.speaker.small("Play the word", Some(Msg::Play)).hotkey("p"),
                None => empty(),
            });
        let pad = match &self.quiz {
            Some(q) => q.view(
                vx,
                !told,
                if alone { format!("Write the character for {}", w.en) } else { format!("Write the missing character of {}", w.en) },
                &Under::default(),
                Msg::Pad,
            ),
            None => p("Loading the strokes.").class("muted"),
        };
        let body = div().class("scene").kid(h2(ask).class("ask")).kid(prompt).kid(pad);
        screen::scene(self.run.strip(), body, if told { self.verdict(vx, w) } else { self.help() })
    }

    fn help(&self) -> Node<Msg> {
        let stuck = self.quiz.as_ref().is_some_and(Quiz::stuck);
        let draw = when(stuck, || btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt));
        let hint = btn("Show the next stroke").class("btn").id("hint").hotkey("h").disabled(self.quiz.is_none()).on_click(Msg::Hint);
        match (&self.said, &self.quiz) {
            (Some(say), _) => verdict(Told::Bad, say.clone()).button(hint).button(draw).view(),
            (None, Some(q)) => dock(format!("Stroke {} of {}", q.next() + 1, q.glyph.count()), vec![hint, draw]),
            _ => dock("", vec![hint]),
        }
    }

    fn verdict(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let Some(q) = &self.quiz else { return empty() };
        let (n, clean) = (q.glyph.count(), q.clean());
        let again = match n - clean {
            1 => "1 stroke".to_string(),
            some => format!("{some} strokes"),
        };
        let (kind, head) = match q.mark() {
            Mark::Right => (Told::Ok, "Every stroke right".to_string()),
            Mark::Half => (Told::Ok, format!("Right, with a second try at {again}")),
            _ => (Told::Bad, format!("{again} to practice again")),
        };
        verdict(kind, head)
            .kid(screen::word_row(vx, &w.w, &w.en))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
