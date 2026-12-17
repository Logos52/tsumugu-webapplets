//! Write from memory: the meaning and the reading are given, and the learner writes the
//! character without a model. Every stroke is checked as it is written.

use ts_kit::pad::{Did, Fetched, Written};
use ts_kit::prelude::*;

const ROUND: usize = 6;
/// Wrong tries at one stroke before it is shown.
const HELP_AFTER: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Target>,
    written: Written,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Target>,
    /// `None` while the strokes are on their way.
    pub quiz: Option<Quiz>,
    /// What was wrong with the last stroke.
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
    Play,
    Sound(Sound),
    Next,
}

impl App {
    pub fn item(&self) -> &Target {
        &self.items[self.run.at()]
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let clip = cx.env.word(&self.item().word).and_then(|w| cx.env.clip_word(w));
        if let Some(clip) = clip {
            self.speaker.play(cx, Play::one(clip), Msg::Sound);
        }
    }
    fn quiz(&self, g: Rc<Glyph>) -> Quiz {
        Quiz::new(g, self.leniency).help_after(HELP_AFTER)
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        let c = self.item().c.clone();
        self.quiz = self.glyphs.want(&c, cx, Msg::Strokes).map(|g| self.quiz(g));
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
        packs: &["strokes", "strokes/index"],
        states: &["idle", "writing", "mistake", "hint", "complete", "done", "error"],
        note: "",
    };

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            items: vec![],
            quiz: None,
            said: None,
            speaker: Speaker::default(),
            glyphs: Glyphs::new(&cx.env)?,
            leniency: cx.env.option("leniency", 1.0),
        };
        if app.glyphs.practice(&cx.env).is_empty() {
            return Err(Fault::pack("vocab", "none of its characters has stroke data"));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.items.iter().all(|t| cx.env.word(&t.word).is_some())
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                let c = app.item().c.clone();
                app.quiz = app.glyphs.want(&c, cx, Msg::Strokes).map(|g| app.quiz(g).resume(s.written));
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let env = cx.env.clone();
                // Characters that went badly come first, then new ones from easy to hard.
                let past = pick::record(&cx.store, env.meta.slug);
                let mut all = self.glyphs.practice(&env);
                cx.rng.shuffle(&mut all);
                all.sort_by_key(|t| (past.get(&t.c).copied().unwrap_or(0), env.word(&t.word).map_or(9, |w| w.level)));
                all.truncate(ROUND);
                cx.rng.shuffle(&mut all);
                self.run = Run::start(all.iter().map(Target::id).collect(), cx.now);
                self.glyphs.gather(all.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
                self.items = all;
                self.ask(cx);
            }
            Msg::Strokes(f) => {
                let here = f.c == self.items.get(self.run.at()).map_or("", |t| t.c.as_str());
                match self.glyphs.take(f) {
                    Ok(g) if here && self.quiz.is_none() => self.quiz = Some(self.quiz(g)),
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
                } else {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You get the meaning and the reading of a word. Write the missing character from memory.", Msg::Start)
                .mark(vx, "默", "ㄇㄛˋ", "from memory")
                .view(),
            Stage::Done => {
                let again = self.run.missed().into_iter().filter_map(|id| self.items.iter().find(|t| t.id() == id));
                let row = |t: &Target| screen::word_row(vx, &t.word, vx.env.word(&t.word).map_or("", |w| &w.en));
                end(&self.run, Msg::Start).review("Write these again", again.map(row).collect()).view()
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
        let written = self.quiz.as_ref().map(Quiz::written).unwrap_or_default();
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
        let t = self.item();
        let Some(w) = vx.env.word(&t.word) else { return empty() };
        let gap = if told { usize::MAX } else { t.place };
        let prompt = div()
            .class("prompt")
            .kid(zh::cells_gap(&w.w, &w.syl, vx.ruby.always(), gap).class("small"))
            .kid(span().class("en").text(w.en.clone()))
            .kid(when(!w.audio.is_empty(), || self.speaker.small("Play the word", Msg::Play).hotkey("p")));
        let pad = match &self.quiz {
            Some(q) => q.view(vx, !told, format!("Write the missing character of {}", w.en), &Under::default(), Msg::Pad),
            None => p("Loading the strokes.").class("muted"),
        };
        let body = div().class("scene").kid(h2("Write the missing character").class("ask")).kid(prompt).kid(pad);
        screen::scene(self.run.strip(), body, if told { self.verdict(vx, w) } else { self.help() })
    }

    fn help(&self) -> Node<Msg> {
        let hint = btn("Show the next stroke").class("btn").id("hint").hotkey("h").disabled(self.quiz.is_none()).on_click(Msg::Hint);
        match (&self.said, &self.quiz) {
            (Some(say), _) => verdict(Told::Bad, say.clone()).button(hint).view(),
            (None, Some(q)) => dock(format!("Stroke {} of {}", q.next() + 1, q.glyph.count()), vec![hint]),
            _ => dock("", vec![hint]),
        }
    }

    fn verdict(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let Some(q) = &self.quiz else { return empty() };
        let (n, clean) = (q.glyph.count(), q.clean());
        let (kind, head) = match q.mark() {
            Mark::Right => (Told::Ok, "Every stroke right".to_string()),
            Mark::Half => (Told::Ok, format!("Written, with {clean} of {n} strokes right at once")),
            _ => (Told::Bad, format!("{clean} of {n} strokes right without help")),
        };
        verdict(kind, head)
            .kid(screen::word_row(vx, &w.w, &w.en))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
