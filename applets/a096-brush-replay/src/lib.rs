use ts_kit::brushwork::{self, Brush, HOW};
use ts_kit::pad::{Did, Fetched, Written, told_by_component};
use ts_kit::prelude::*;

const ROUND: usize = 4;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Target>,
    written: Written,
    ink: Vec<Vec<[i16; 2]>>,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Target>,
    pub next: Vec<Target>,
    pub quiz: Option<Quiz>,
    pub brush: Option<Brush>,
    pub said: Option<String>,
    glyphs: Glyphs,
    leniency: f32,
    left: (Written, Vec<Vec<[i16; 2]>>),
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Start,
    OnlyMissed,
    Strokes(Fetched),
    Pad(PadMsg),
    Again,
    DrawIt,
    Next,
}

impl App {
    pub fn item(&self) -> &Target {
        &self.items[self.run.at()]
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let mut all = self.glyphs.practice(&env);
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|t| (past.get(&t.c).copied().unwrap_or(0), env.word(&t.word).map_or(9, |w| w.level)));
        all.truncate(ROUND);
        self.glyphs.gather(all.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
        cx.letters(all.iter().map(|t| t.word.as_str()).collect::<String>());
        self.next = all;
    }
    fn begin(&mut self, mut items: Vec<Target>, cx: &mut Cx<Msg>) {
        items.sort_by_cached_key(|t| self.glyphs.get(&t.c).map_or(usize::MAX, |g| g.count()));
        self.run = Run::start(items.iter().map(Target::id).collect(), cx.now);
        self.items = items;
        self.open(cx);
    }
    fn open(&mut self, cx: &mut Cx<Msg>) {
        (self.quiz, self.brush, self.said) = (None, None, None);
        let c = self.item().c.clone();
        if let Some(g) = self.glyphs.want(&c, cx, Msg::Strokes) {
            self.set_up(g, cx);
        }
    }
    fn set_up(&mut self, g: Rc<Glyph>, cx: &mut Cx<Msg>) {
        let (written, ink) = std::mem::take(&mut self.left);
        self.brush = Some(Brush::new(g.clone()));
        self.quiz = Some(Quiz::new(g, self.leniency).help_after(0).own_ink(brushwork::pad(), &ink).resume(written));
        self.show(cx);
    }
    fn show(&mut self, cx: &mut Cx<Msg>) {
        if let (Some(b), Some(q)) = (&mut self.brush, &self.quiz) {
            b.play(q.next(), cx.now, cx.still);
        }
    }
    fn wrote(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        self.show(cx);
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        let ms = self.run.judge(cx, q.mark(), "pad");
        let t = &self.items[self.run.at()];
        cx.result(q.report(Scored::new(self.run.id())).skill(Skill::Trace).ms(ms).word(&t.c).with("in", t.word.as_str()));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 96,
        slug: "brush-replay",
        title: "Follow the brush",
        how: "The brush writes one stroke of the model: see where it presses and where it lifts. Then write the same stroke in the empty square, and the brush goes on with the next one.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "writing", "mistake", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = brushwork::CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            quiz: None,
            brush: None,
            said: None,
            glyphs: Glyphs::new(&cx.env)?,
            leniency: cx.env.option("leniency", 1.0) * 1.15,
            left: Default::default(),
        };
        if app.glyphs.practice(&cx.env).is_empty() {
            return Err(Glyphs::why_none(&cx.env));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.items.iter().all(|t| cx.env.word(&t.word).is_some())
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                app.left = (s.written, s.ink);
                app.open(cx);
                app.glyphs.gather(app.items.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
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
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let missed = self.run.missed();
                let items = self.items.iter().filter(|t| missed.contains(&t.id().as_str())).cloned().collect();
                self.begin(items, cx);
            }
            Msg::Strokes(f) => {
                let open = matches!(self.run.stage, Stage::Ask | Stage::Told);
                let here = open && self.items.get(self.run.at()).is_some_and(|t| t.c == f.c);
                match self.glyphs.take(f) {
                    Ok(g) if here && self.quiz.is_none() => self.set_up(g, cx),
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
            Msg::Again => {
                self.said = None;
                self.show(cx);
            }
            Msg::DrawIt => {
                if let Some(did) = self.quiz.as_mut().and_then(|q| q.draw_it(cx)) {
                    self.wrote(did, cx);
                }
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    (self.quiz, self.brush) = (None, None);
                    self.prepare(cx);
                } else {
                    self.open(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Watch how the brush presses and lifts. Then write the same stroke beside it.", Msg::Start)
                .sign("pen")
                .kid(book::chooser(vx.env, Msg::From))
                .kid(p(HOW).class("muted"))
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
        match (self.run.stage, &self.said) {
            (Stage::Idle, _) => "idle",
            (Stage::Told, _) => "complete",
            (Stage::Done, _) => "done",
            (Stage::Ask, Some(_)) => "mistake",
            (Stage::Ask, _) => "writing",
        }
    }

    fn save(&self) -> Value {
        let (written, ink) = self.quiz.as_ref().map_or_else(|| self.left.clone(), |q| (q.written(), q.pad.save()));
        json!(Saved { run: self.run.clone(), items: self.items.clone(), written, ink })
    }

    fn animating(&self) -> bool {
        self.quiz.as_ref().is_some_and(Quiz::animating) || self.brush.as_ref().is_some_and(Brush::playing)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
        if let Some(b) = &mut self.brush {
            b.tick(cx.now);
        }
    }
}

impl App {
    fn write(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let t = self.item();
        let Some(w) = vx.env.word(&t.word) else { return empty() };
        let (Some(q), Some(b)) = (&self.quiz, &self.brush) else {
            return screen::scene(self.run.strip(), div().class("scene").kid(p("Loading the strokes.").class("muted")), empty());
        };
        let turn = if b.playing() { "Watch the brush" } else { "Now you write it" };
        let about = div()
            .class("about")
            .kid(when(!told, || h2(turn).class("ask")))
            .kid(zh::cells_gap(&w.w, &w.syl, vx.ruby, usize::MAX).class("small"))
            .kid(span().class("en").text(w.en.clone()))
            .kid(when(w.w.chars().count() > 1, || p("").class("muted").kid(zh::mixed(&format!("You write {}.", t.c)))));
        let cap = |s: &'static str| span().class("cap").hidden_from_readers().text(s);
        let model = b.view(vx, if told { format!("The model: {}", t.c) } else { format!("The model: {}", q.glyph.make.plain(q.next())) });
        let yours = q.view(vx, !told, format!("Write {} beside the model", t.c), &Under::default(), Msg::Pad);
        let pair = div()
            .class("pair")
            .kid(about)
            .kid(div().class("model").kid(model.id("model")).kid(cap("The model")))
            .kid(div().class("yours").kid(yours).kid(cap("Yours")));
        screen::scene(self.run.strip(), div().class("scene top").kid(pair), if told { self.verdict(q) } else { self.help(q) })
    }

    fn help(&self, q: &Quiz) -> Node<Msg> {
        let again = btn("Show it again").class("btn").id("again").hotkey("h").on_click(Msg::Again);
        let draw = when(q.stuck(), || btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt));
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(again).button(draw).view(),
            None => dock(q.glyph.make.plain(q.next()), vec![again, draw]),
        }
    }

    fn verdict(&self, q: &Quiz) -> Node<Msg> {
        let written = q.written();
        let (kind, head) = told_by_component(&q.glyph, &written);
        verdict(kind, head)
            .kid(p("Compare the two: where is the model thick, and where is yours?"))
            .kid(q.glyph.reviewed(&written, false))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
