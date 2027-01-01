use ts_kit::lang::script::is_han;
use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::pad::{Did, Fetched, Written, told_by_component};
use ts_kit::prelude::*;

const ROUND: usize = 5;
const HELP_AFTER: u32 = 2;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub sentence: String,
    pub at: usize,
    pub place: usize,
    pub c: String,
}

impl Item {
    fn id(&self) -> String {
        format!("{}@{}-{}-{}", self.c, self.sentence, self.at, self.place)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
    written: Written,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Item>,
    pub next: Vec<Item>,
    pub sentences: Vec<Sentence>,

    pub quiz: Option<Quiz>,
    written: Written,
    pub said: Option<String>,
    pub speaker: Speaker,
    glyphs: Glyphs,
    leniency: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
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

pub fn possible(env: &Env, all: &[Sentence], glyphs: &Glyphs) -> Vec<Item> {
    let mut out = vec![];
    for s in all {
        let whole: String = s.t.iter().map(|t| t.w.as_str()).collect();
        for at in &s.blank {
            let Some(t) = s.t.get(*at).filter(|t| !env.lex.syllables(t).is_empty()) else { continue };
            for (place, c) in t.w.chars().enumerate() {
                let once = whole.matches(c).count() == 1;
                let c = c.to_string();
                let known = glyphs.has(&c) || env.online() && glyphs.exists(&c);
                if once && c.chars().all(is_han) && known && glyphs.get(&c).is_none_or(|g| g.count() > 2) {
                    out.push(Item { sentence: s.id.clone(), at: *at, place, c });
                }
            }
        }
    }
    out
}

impl App {
    pub fn item(&self) -> &Item {
        &self.items[self.run.at()]
    }
    fn sentence(&self, i: &Item) -> Option<(&Sentence, &Tok)> {
        let s = self.sentences.iter().find(|s| s.id == i.sentence)?;
        Some((s, s.t.get(i.at)?))
    }
    fn clip(&self, env: &Env, i: &Item) -> Option<Clip> {
        env.say(Voice::default(), self.sentence(i)?.0)
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let own: BTreeSet<char> = env.words.iter().flat_map(|w| w.w.chars()).collect();
        let mut all: Vec<(i32, f64, u8, Item)> = possible(&env, &self.sentences, &self.glyphs)
            .into_iter()
            .map(|i| {
                let level = self.sentence(&i).map_or(9, |(s, _)| s.level);
                let mine = if i.c.chars().all(|c| own.contains(&c)) { 1.5 } else { 0.0 };
                let rank = past.get(&i.c).map_or(0, |s| if *s < 0 { *s } else { 1 + s });
                (rank, f64::from(level) - mine + cx.rng.f64() * 1.6, level, i)
            })
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut out: Vec<(u8, Item)> = vec![];
        for (_, _, level, i) in all {
            if out.len() < ROUND && out.iter().all(|(_, o)| o.c != i.c && o.sentence != i.sentence) {
                out.push((level, i));
            }
        }
        out.sort_by_cached_key(|(level, _)| *level);
        self.next = out.into_iter().map(|(_, i)| i).collect();
        let more = self.next.iter().cloned().chain(self.missed()).collect::<Vec<_>>();
        self.load(cx, &more);
    }
    fn missed(&self) -> Vec<Item> {
        let missed = self.run.missed();
        self.items.iter().filter(|i| missed.contains(&i.id().as_str())).cloned().collect()
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &[Item]) {
        let env = cx.env.clone();
        self.glyphs.gather(of.iter().map(|i| i.c.as_str()), cx, Msg::Strokes);
        cx.preload(of.iter().filter_map(|i| self.clip(&env, i)));
        of.iter().filter_map(|i| self.sentence(i)).for_each(|(s, _)| cx.letters(s.text()));
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(Item::id).collect(), cx.now);
        self.items = items;
        self.ask(cx);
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
        self.said = None;
        self.speaker.reset();
        self.open(Written::default(), cx);
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        if let Some(clip) = self.clip(&cx.env, self.item()) {
            self.speaker.play(cx, Play::one(clip), Msg::Sound);
        }
    }
    fn wrote(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        let ms = self.run.judge(cx, q.mark(), "pad");
        let i = &self.items[self.run.at()];
        let word = self.sentence(i).map(|(_, t)| t.w.clone()).unwrap_or_default();
        cx.result(q.report(Scored::new(self.run.id())).ms(ms).word(&i.c).with("in", word).with("sentence", i.sentence.as_str()));
        self.say(cx);
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 100,
        slug: "missing-character",
        title: "Write the missing character",
        how: "Read the sentence and its English meaning, and write the character that is missing. Its reading stands above the gap. After two wrong tries you see the next stroke. Then you hear the whole sentence.",
        packs: &["sentences", "book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "writing", "mistake", "hint", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let env = cx.env.clone();
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            sentences: env.pack::<SentencePack>("sentences")?.sentences,
            quiz: None,
            written: Written::default(),
            said: None,
            speaker: Speaker::default(),
            glyphs: Glyphs::new(&env)?,
            leniency: env.option("leniency", 1.0),
        };
        let all = possible(&env, &app.sentences, &app.glyphs);
        if all.is_empty() {
            return Err(Glyphs::why_none(&env));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.items.iter().all(|i| all.contains(i))
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                app.open(s.written, cx);
                app.load(cx, &app.items);
            }
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let items = self.missed();
                self.begin(items, cx);
            }
            Msg::Strokes(f) => {
                let here = f.c == self.items.get(self.run.at()).map_or("", |i| i.c.as_str());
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
            Stage::Idle => start(
                "One character is missing from each sentence. The English sentence and the reading tell you which. Write it.",
                Msg::Start,
            )
            .sign("pen")
            .view(),
            Stage::Done => {
                let again = self.missed();
                let rows = again.iter().filter_map(|i| {
                    let (s, _) = self.sentence(i)?;
                    let mark = move |k: usize| if k == i.at { "mark" } else { "" };
                    let line = zh::line(&s.t).mark(&mark).view(vx).class("small");
                    Some(div().class("again").kid(line).kid(p(s.en.clone()).class("muted")))
                });
                end(&self.run, Msg::Start).review("Write these again", rows.collect()).only_missed(Msg::OnlyMissed).view()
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
        json!(Saved { run: self.run.clone(), items: self.items.clone(), written })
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
        let i = self.item();
        let Some((s, t)) = self.sentence(i) else { return empty() };
        let marks = s.t[i.at + 1..].iter().take_while(|t| t.is_punct()).count();
        let after = s.t[i.at + 1..].iter().take(marks).map(|t| span().class("pu").text(t.w.clone()));
        let gap = if told { usize::MAX } else { i.place };
        let word = zh::cells_gap(&t.w, &zh::in_line(vx.env, &s.t, |_| true)[i.at], vx.ruby.always(), gap).class_if(told, "whole");
        let around = div()
            .class("around")
            .class_if(s.t.iter().filter(|t| !t.is_punct()).count() > 8, "long")
            .kid(zh::line(&s.t[..i.at]).within(&s.t, 0).view(vx))
            .kid(span().class("g").zh().kid(word).kids(after))
            .kid(zh::line(&s.t[i.at + 1 + marks..]).within(&s.t, i.at + 1 + marks).view(vx));
        let pad = match &self.quiz {
            Some(q) => q.view(vx, !told, "Write the missing character", &Under::default(), Msg::Pad),
            None => p("Loading the strokes.").class("muted"),
        };
        let body = div()
            .class("scene")
            .kid(h2("Write the missing character").class("ask"))
            .kid(around)
            .kid(p(s.en.clone()).class("means"))
            .kid(pad);
        screen::scene(self.run.strip(), body, if told { self.verdict() } else { self.help() })
    }

    fn help(&self) -> Node<Msg> {
        let stuck = self.quiz.as_ref().is_some_and(Quiz::stuck);
        let draw = when(stuck, || btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt));
        let hint = btn("Show the next stroke").class("btn").id("hint").hotkey("h").disabled(self.quiz.is_none()).on_click(Msg::Hint);
        match (&self.said, &self.quiz) {
            (Some(say), _) => verdict(Told::Bad, say.clone()).button(hint).button(draw).view(),
            (None, Some(q)) => dock(format!("{}.", q.glyph.make.plain(q.next())), vec![hint, draw]),
            _ => dock("", vec![hint]),
        }
    }

    fn verdict(&self) -> Node<Msg> {
        let Some(q) = &self.quiz else { return empty() };
        let written = q.written();
        let (kind, head) = told_by_component(&q.glyph, &written);
        verdict(kind, head)
            .kid(q.glyph.reviewed(&written, false))
            .button(self.speaker.small("Play the sentence", Some(Msg::Play)).id("play").hotkey("p"))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
