use ts_kit::lang::script::is_han;
use ts_kit::pad::{Did, Fetched, Written, told};
use ts_kit::prelude::*;

const ROUND: usize = 5;

const LONGEST: usize = 3;

const HELP_AFTER: u32 = 2;

const MODEL: f32 = 0.3;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub w: String,
    pub voice: Voice,
}

impl Item {
    fn chars(&self) -> Vec<String> {
        self.w.chars().map(String::from).collect()
    }
    fn clip(&self, env: &Env) -> Option<Clip> {
        env.say(self.voice, env.word(&self.w)?)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    written: Written,

    pub seen: bool,
}

impl Part {
    fn mark(&self) -> Mark {
        if self.seen { Mark::Wrong } else { self.written.mark() }
    }
    fn clean(&self) -> usize {
        if self.seen { 0 } else { self.written.clean() }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
    parts: Vec<Part>,
    now: Part,
    meaning: bool,
    replays: u32,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Item>,
    pub next: Vec<Item>,

    pub parts: Vec<Part>,
    pub quiz: Option<Quiz>,
    waiting: Written,

    pub seen: bool,

    pub meaning: bool,
    since: f64,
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
    Meaning,
    Show,
    DrawIt,
    Play,
    Slow,
    Sound(Sound),
    Next,
    LeaveOut,
    OnlyMissed,
}

impl App {
    pub fn item(&self) -> &Item {
        &self.items[self.run.at()]
    }

    pub fn place(&self) -> usize {
        self.parts.len().min(self.item().w.chars().count().saturating_sub(1))
    }
    fn char(&self) -> String {
        self.item().chars().swap_remove(self.place())
    }

    fn fits(&self, env: &Env, w: &Word) -> bool {
        let n = w.w.chars().count();
        let ready = |c: char| {
            let mut buf = [0; 4];
            let c: &str = c.encode_utf8(&mut buf);
            self.glyphs.has(c) || env.online() && self.glyphs.exists(c)
        };
        (1..=LONGEST).contains(&n) && w.w.chars().all(|c| is_han(c) && ready(c)) && env.clip_word(w).is_some()
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record_of_items(&cx.store, env.meta.slug);
        let mut words: Vec<&Word> = env.words.iter().filter(|w| self.fits(&env, w)).collect();
        cx.rng.shuffle(&mut words);
        words.sort_by_cached_key(|w| (past.get(&w.w).copied().unwrap_or(0), w.level));
        words.truncate(ROUND);
        cx.rng.shuffle(&mut words);
        words.sort_by_cached_key(|w| w.w.chars().count());
        let first = cx.rng.below(Voice::COUNT);
        self.next = words.iter().enumerate().map(|(i, w)| Item { w: w.w.clone(), voice: Voice::turn(first + i) }).collect();
        self.load(cx, &self.next);
        self.load(cx, &self.missed());
    }
    fn missed(&self) -> Vec<Item> {
        let missed = self.run.missed();
        self.items.iter().filter(|i| missed.contains(&i.w.as_str())).cloned().collect()
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &[Item]) {
        let env = cx.env.clone();
        let chars: Vec<String> = of.iter().flat_map(Item::chars).collect();
        self.glyphs.gather(chars.iter().map(String::as_str), cx, Msg::Strokes);
        cx.preload(of.iter().filter_map(|i| i.clip(&env)));
    }

    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.w.clone()).collect(), cx.now);
        self.items = items;
        self.ask(cx);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.parts.clear();
        self.meaning = is_unclear(&cx.env, &self.item().w);
        self.open(Part::default(), cx);
        self.speaker.reset();
        self.say(cx, 1.0);
    }
    fn say(&mut self, cx: &mut Cx<Msg>, rate: f32) {
        if let Some(clip) = self.item().clip(&cx.env) {
            self.speaker.play(cx, Play::one(clip).rate(rate), Msg::Sound);
        }
    }

    fn open(&mut self, part: Part, cx: &mut Cx<Msg>) {
        let before = self.quiz.take();
        (self.waiting, self.seen, self.said, self.since) = (part.written, part.seen, None, cx.now);
        if let Some(g) = self.glyphs.want(&self.char(), cx, Msg::Strokes) {
            self.set_up(g);
        }
        if let (Some(q), Some(before)) = (&mut self.quiz, before) {
            q.keep_pen(&before);
        }
    }
    fn set_up(&mut self, g: Rc<Glyph>) {
        let written = std::mem::take(&mut self.waiting);
        self.quiz = Some(Quiz::new(g, self.leniency).help_after(HELP_AFTER).resume(written));
    }

    fn wrote(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        let (c, item) = (self.char(), self.item().clone());
        let part = Part { written: q.written(), seen: self.seen };
        let mut r = q.report(Scored::new(item.w.as_str())).ms(cx.now - self.since).word(&c).with("in", item.w.as_str());
        if self.seen {
            r = r.right(false).hints(1);
        }
        cx.result(r.with("replays", self.speaker.replays()));
        self.parts.push(part);
        let n = item.w.chars().count();
        if self.parts.len() < n {
            cx.sfx(Sfx::Tick);
            cx.announce(format!("Written. Now character {} of {n}", self.parts.len() + 1));
            self.open(Part::default(), cx);
        } else {
            self.run.judge(cx, self.mark(), "pad");
            cx.focus("next");
        }
    }
    fn mark(&self) -> Mark {
        let of = |m: Mark| self.parts.iter().any(|p| p.mark() == m);
        [Mark::Wrong, Mark::Half].into_iter().find(|m| of(*m)).unwrap_or(Mark::Right)
    }

    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        if self.run.next(cx, json!({})) {
            (self.quiz, self.said, self.seen, self.meaning) = (None, None, false, false);
            self.parts.clear();
            self.speaker.reset();
            self.prepare(cx);
        } else {
            self.ask(cx);
        }
    }
}

pub fn is_unclear(env: &Env, w: &str) -> bool {
    let Some(word) = env.word(w) else { return true };
    w.chars().count() == 1 || env.met_words().iter().any(|o| o.w != w && o.syl == word.syl)
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 98,
        slug: "listen-and-write",
        title: "Listen and write",
        how: "Listen to the word and write its characters in the square, one after another. After two wrong tries you see the next stroke. If you can’t remember a character, let it be shown and trace it.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "writing", "mistake", "hint", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };

    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            parts: vec![],
            quiz: None,
            waiting: Written::default(),
            seen: false,
            meaning: false,
            since: cx.now,
            said: None,
            speaker: Speaker::default(),
            glyphs: Glyphs::new(&cx.env)?,
            leniency: cx.env.option("leniency", 1.0),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.items.iter().all(|i| !i.w.is_empty() && cx.env.word(&i.w).is_some())
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                let n = app.item().w.chars().count();
                let told = app.run.stage == Stage::Told;
                app.parts = s.parts;
                app.parts.truncate(if told { n } else { n - 1 });
                (app.meaning, app.speaker.plays) = (s.meaning, s.replays);
                let part = if told { app.parts.last().cloned().unwrap_or_default() } else { s.now };
                app.open(part, cx);
                app.load(cx, &app.items[app.run.at()..]);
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
                if self.next.is_empty() {
                    self.prepare(cx);
                }
                let items = std::mem::take(&mut self.next);
                if items.is_empty() {
                    self.run = Run::default();
                } else {
                    self.begin(items, cx);
                }
            }
            Msg::OnlyMissed => {
                let items = self.missed();
                self.begin(items, cx);
            }
            Msg::Strokes(f) => {
                let here = matches!(self.run.stage, Stage::Ask | Stage::Told) && f.c == self.char();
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
            Msg::Show => {
                self.seen = true;
                cx.announce("The character is shown. Trace it.");
            }
            Msg::Meaning => self.meaning = true,
            Msg::Play => self.say(cx, 1.0),
            Msg::Slow => self.say(cx, 0.65),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => self.go_on(cx),
            Msg::LeaveOut => {
                self.run.record(Mark::Skip, cx.now);
                self.go_on(cx);
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                let there_are = !self.next.is_empty() || vx.env.words.iter().any(|w| self.fits(vx.env, w));
                start("You hear a word. Write its characters by hand.", Msg::Start)
                    .sign("ear")
                    .kid(book::chooser(vx.env, Msg::From))
                    .needs_recordings(vx, there_are)
                    .view()
            }
            Stage::Done => {
                let row = |i: Item| screen::word_row(vx, &i.w, vx.env.word(&i.w).map_or("", |w| &w.en));
                end(&self.run, Msg::Start)
                    .review("Write these again", self.missed().into_iter().map(row).collect())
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
            (Stage::Ask, _) if self.seen => "hint",
            (Stage::Ask, Some(q)) if q.now.shown => "hint",
            (Stage::Ask, Some(q)) if !q.now.wrong.is_empty() => "mistake",
            (Stage::Ask, _) => "writing",
        }
    }

    fn save(&self) -> Value {
        let written = self.quiz.as_ref().map_or_else(|| self.waiting.clone(), Quiz::written);
        json!(Saved {
            run: self.run.clone(),
            items: self.items.clone(),
            parts: self.parts.clone(),
            now: if self.run.stage == Stage::Ask { Part { written, seen: self.seen } } else { Part::default() },
            meaning: self.meaning,
            replays: self.speaker.plays,
        })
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
        let item = self.item();
        let Some(w) = vx.env.word(&item.w) else { return empty() };
        let clip = item.clip(vx.env);
        if clip.is_none() && !told {
            return screen::out_of_reach(vx, self.run.strip(), Msg::LeaveOut);
        }
        let n = w.w.chars().count();
        let ask = if n == 1 { "Write the character that you hear" } else { "Write the word that you hear" };
        let en = match told || self.meaning {
            true => span().class("en").text(w.en.clone()),
            false => btn("Show the meaning").class("btn").id("meaning").hotkey("m").on_click(Msg::Meaning),
        };
        let prompt = div()
            .class("prompt heard")
            .kid(self.speaker.small("Play the word", clip.map(|_| Msg::Play)).hotkey("p"))
            .kid(if told { zh::cells(&w.w, &w.syl, vx.ruby.always()).class("small") } else { self.so_far() })
            .kid(en);
        let label = format!("Write character {} of {n}", self.place() + 1);
        let under = Under { model: if self.seen { MODEL } else { 0.0 }, ..Under::default() };
        let pad = match &self.quiz {
            Some(q) => q.view(vx, !told, label, &under, Msg::Pad),
            None => p("Loading the strokes.").class("muted"),
        };
        let body = div().class("scene").kid(h2(ask).class("ask")).kid(prompt).kid(self.speaker.problem()).kid(pad);
        screen::scene(self.run.strip(), body, if told { self.verdict(w) } else { self.help() })
    }

    fn so_far(&self) -> Node<Msg> {
        let at = self.parts.len();
        let cells = self.item().chars().into_iter().enumerate().map(|(i, c)| {
            let cell = span().class("cell").class_if(i == at, "gap");
            span().class("cellbox").kid(if i < at { cell.kid(span().class("h").text(c)) } else { cell })
        });
        span().class("cells small").kids(cells).zh()
    }

    fn help(&self) -> Node<Msg> {
        let stuck = self.quiz.as_ref().is_some_and(Quiz::stuck);
        let slow = btn("Play slowly").class("btn").id("slow").hotkey("s").on_click(Msg::Slow);
        let show = if stuck {
            btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt)
        } else {
            btn("Show the character").class("btn").id("show").hotkey("h").disabled(self.quiz.is_none()).on_click(Msg::Show)
        };
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(when(stuck || !self.seen, || show)).view(),
            None if self.seen && !stuck => dock(self.tracing(), vec![slow]),
            None => dock("", vec![slow, show]),
        }
    }

    fn tracing(&self) -> String {
        match self.quiz.as_ref().filter(|q| q.glyph.make.many() && q.next() > 0 && !q.done()) {
            Some(q) => format!("{}.", q.glyph.make.say(q.next())),
            None => "Trace the character.".into(),
        }
    }

    fn verdict(&self, w: &Word) -> Node<Msg> {
        let sum = |of: fn(&Part) -> usize| self.parts.iter().map(of).sum::<usize>();
        let (kind, head) = told(sum(|p| p.written.steps.len()), sum(Part::clean), self.mark());
        let slips = self.parts.iter().filter(|p| p.mark() != Mark::Right);
        let again: Vec<String> =
            w.w.chars().zip(&self.parts).filter(|(_, p)| p.mark() != Mark::Right).map(|(c, _)| c.to_string()).collect();
        let which = again.len() < self.parts.len() && !again.is_empty();
        verdict(kind, head)
            .kid(when(which, || p("").kid(zh::mixed(&format!("Look again at {}.", again.join(" and "))))))
            .kid(
                div()
                    .class("sums")
                    .kids(again.iter().zip(slips).filter_map(|(c, p)| Some(self.glyphs.get(c)?.reviewed(&p.written, p.seen)))),
            )
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
