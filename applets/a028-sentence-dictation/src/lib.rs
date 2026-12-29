use ts_kit::marking::{self, Count, Got, Kind, Readings};
use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::prelude::*;
use ts_kit::typed::Look;

const ROUND: usize = 5;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    text: String,
    keys: bool,
    gave_up: bool,
    plays: u32,
}

pub struct App {
    pub pack: BTreeMap<String, Sentence>,
    pub run: Run,
    pub typed: Typed,
    pub marks: Vec<marking::Mark>,
    next: Vec<String>,
    known: Readings,
    unreadable: Option<String>,
    gave_up: bool,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Play,
    Slow,
    Sound(Sound),
    Type(TypedMsg),
    Check,
    GiveUp,
    LeaveOut,
    Next,
}

fn clip(env: &Env, s: &Sentence) -> Option<Clip> {
    env.say(Voice::default(), s)
}

impl App {
    pub fn sentence(&self) -> &Sentence {
        &self.pack[self.run.id()]
    }

    fn load(&self, cx: &mut Cx<Msg>, ids: &[String]) {
        let env = cx.env.clone();
        cx.letters(ids.iter().map(|id| ts_kit::packs::text(&self.pack[id].t)).collect::<String>());
        cx.preload(ids.iter().filter_map(|id| clip(&env, &self.pack[id])));
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let mut all: Vec<&Sentence> = self.pack.values().filter(|s| clip(&env, s).is_some()).collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|s| match past.get(&s.id) {
            Some(n) if *n < 0 => (*n, 0),
            None => (0, s.level),
            Some(n) => (1 + *n, 0),
        });
        all.truncate(ROUND);
        all.sort_by_cached_key(|s| marking::wants(&env, &s.t).len());
        self.next = all.into_iter().map(|s| s.id.clone()).collect();
        self.load(cx, &self.next);
        self.load(cx, &self.missed());
    }
    fn missed(&self) -> Vec<String> {
        self.run.missed().into_iter().map(String::from).collect()
    }
    fn begin(&mut self, ids: Vec<String>, cx: &mut Cx<Msg>) {
        self.run = Run::start(ids, cx.now);
        self.ask(cx);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.clean();
        self.speaker.reset();
        self.say(cx, 1.0);
        self.to_the_field(cx);
    }
    fn clean(&mut self) {
        self.typed.clear();
        self.marks.clear();
        self.unreadable = None;
        self.gave_up = false;
    }
    fn to_the_field(&self, cx: &mut Cx<Msg>) {
        if !self.typed.keys {
            cx.focus("answer");
        }
    }
    fn say(&mut self, cx: &mut Cx<Msg>, rate: f32) {
        if let Some(clip) = clip(&cx.env, self.sentence()) {
            self.speaker.play(cx, Play::one(clip).rate(rate), Msg::Sound);
        }
    }

    fn mark(&self, env: &Env) -> Vec<marking::Mark> {
        let want = marking::wants(env, &self.sentence().t);
        marking::mark(&want, &marking::gots(&self.typed.text, &want), &self.known)
    }
    fn check(&mut self, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask || self.typed.is_empty() {
            return;
        }
        let marks = self.mark(&cx.env.clone());
        if marks.iter().all(|m| m.got.is_none()) {
            return;
        }
        self.unreadable = marks.iter().find_map(|m| match &m.got {
            Some(Got::Other(what)) => Some(what.clone()),
            _ => None,
        });
        if self.unreadable.is_some() {
            cx.fx(Fx::Shake { at: "answer".into() });
            return self.to_the_field(cx);
        }
        self.marks = marks;
        self.tell(cx);
    }
    fn tell(&mut self, cx: &mut Cx<Msg>) {
        let n = Count::new(&self.marks);
        let mark = match n {
            _ if self.gave_up => Mark::Wrong,
            n if n.mistakes() == 0 => Mark::Right,
            n if n.characters + n.tones == 0 => Mark::Half,
            _ => Mark::Wrong,
        };
        let error = match n {
            _ if self.gave_up => None,
            n if n.characters > 0 => Some(ErrorType::Syllable),
            n if n.tones > 0 => Some(ErrorType::Tone),
            n if n.homophones > 0 => Some(ErrorType::Form),
            _ => None,
        };
        let s = self.sentence();
        let missed: Vec<&str> = self.wrong_words().into_iter().map(|i| s.t[i].w.as_str()).collect();
        let r = Scored::new(s.id.as_str())
            .right(mark == Mark::Right)
            .error(error)
            .skill(Skill::Listen)
            .with("sentence", s.id.as_str())
            .with("expected", ts_kit::packs::text(&s.t))
            .with("replays", self.speaker.replays());
        let r = match self.gave_up {
            true => r.hints(1),
            false => r.with("chosen", self.typed.text.trim()).with("missed", json!(missed)),
        };
        let ms = if self.gave_up { self.run.record(mark, cx.now) } else { self.run.judge(cx, mark, "told") };
        cx.result(r.ms(ms));
        let replays = self.speaker.plays;
        if let Some(clip) = clip(&cx.env, self.sentence()) {
            self.speaker.play(cx, Play::one(clip).after_the_answer(), Msg::Sound);
        }
        self.speaker.plays = replays;
        cx.focus("next");
    }

    fn wrong_words(&self) -> BTreeSet<usize> {
        self.marks.iter().filter(|m| m.kind != Kind::Right).filter_map(|m| m.want.as_ref()).map(|w| w.word).collect()
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 28,
        slug: "sentence-dictation",
        title: "Sentence dictation",
        how: "Listen to the sentence and type what you hear, in characters, pinyin or Zhuyin. Play it as often as you like. Then you see which characters were right.",
        packs: &["sentences"],
        states: &["idle", "playing", "typing", "told", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: SentencePack = cx.env.pack("sentences")?;
        let of = |s: &Sentence| s.tags.iter().any(|t| t == "dictation");
        let pack: BTreeMap<String, Sentence> = pack.sentences.into_iter().filter(of).map(|s| (s.id.clone(), s)).collect();
        if pack.is_empty() {
            return Err(Fault::pack("sentences", "it has no sentences for dictation"));
        }
        let mut app = App {
            pack,
            run: Run::default(),
            typed: Typed::default(),
            marks: vec![],
            next: vec![],
            known: marking::readings(&cx.env),
            unreadable: None,
            gave_up: false,
            speaker: Speaker::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.typed.keys = s.keys;
            if s.run.ids.iter().all(|id| app.pack.contains_key(id)) {
                (app.run, app.gave_up, app.speaker.plays) = (s.run, s.gave_up, s.plays);
                app.typed.update(TypedMsg::Text(s.text));
                app.run.resume(cx.now);
            }
        }
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => app.load(cx, &app.run.ids[app.run.at()..]),
        }
        if app.run.stage == Stage::Told && !app.gave_up {
            app.marks = app.mark(&cx.env);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let ids = std::mem::take(&mut self.next);
                self.begin(ids, cx);
            }
            Msg::OnlyMissed => self.begin(self.missed(), cx),
            Msg::Play => self.say(cx, 1.0),
            Msg::Slow => self.say(cx, 0.65),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Type(m) => {
                if self.run.stage != Stage::Ask {
                    return;
                }
                if matches!(m, TypedMsg::Key(_) | TypedMsg::Back) {
                    cx.sfx(Sfx::Tap);
                }
                let keys_moved = m == TypedMsg::Keys;
                self.typed.update(m);
                self.unreadable = None;
                if keys_moved {
                    self.to_the_field(cx);
                }
            }
            Msg::Check => self.check(cx),
            Msg::GiveUp => {
                if self.run.stage == Stage::Ask {
                    self.gave_up = true;
                    self.tell(cx);
                }
            }
            Msg::LeaveOut => {
                self.run.record(Mark::Skip, cx.now);
                self.go_on(cx);
            }
            Msg::Next => self.go_on(cx),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You hear a sentence. Type it in characters, pinyin or Zhuyin.", Msg::Start)
                .sign("dictation")
                .needs_recordings(vx, !self.next.is_empty() || self.pack.values().any(|s| clip(vx.env, s).is_some()))
                .view(),
            Stage::Done => {
                let row = |id: &str| {
                    let s = &self.pack[id];
                    div().kid(zh::line(&s.t).view(vx).class("small")).kid(p(s.en.clone()).class("muted"))
                };
                end(&self.run, Msg::Start)
                    .review("Look at these again", self.run.missed().into_iter().map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            Stage::Ask => self.writing(vx),
            Stage::Told => self.told(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask if self.speaker.on => "playing",
            Stage::Ask => "typing",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            run: self.run.clone(),
            text: self.typed.text.clone(),
            keys: self.typed.keys,
            gave_up: self.gave_up,
            plays: self.speaker.plays,
        })
    }
}

impl App {
    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        self.speaker.stop(cx);
        if self.run.next(cx, json!({})) {
            self.clean();
            self.prepare(cx);
        } else {
            self.ask(cx);
        }
    }

    fn sound(&self, vx: &Vx) -> Node<Msg> {
        let s = self.sentence();
        let can = clip(vx.env, s).is_some();
        let n = marking::wants(vx.env, &s.t).len();
        div().class("sound").kid(self.speaker.button("Play the sentence", can.then_some(Msg::Play))).kid(when(can, || {
            div()
                .class("about")
                .kid(p(format!("{n} characters")).class("muted"))
                .kid(btn("Play slowly").class("btn").id("slow").on_click(Msg::Slow))
        }))
    }

    fn writing(&self, vx: &Vx) -> Node<Msg> {
        if clip(vx.env, self.sentence()).is_none() {
            return screen::out_of_reach(vx, self.run.strip(), Msg::LeaveOut);
        }
        let look = Look::new("What do you hear?").hint("Characters, pinyin, Zhuyin").keys();
        let look = if self.typed.text.chars().any(ts_kit::lang::script::is_han) { look.zh() } else { look };
        let body = div().class("scene").kid(self.sound(vx)).kid(self.speaker.problem()).kid(self.typed.view(vx, look, Msg::Type));
        let give = btn("Show the sentence").class("btn").id("give").on_click(Msg::GiveUp);
        let some = self.typed.text.chars().any(char::is_alphanumeric);
        let check = btn("Check").class("go").id("check").hotkey("Enter").disabled(!some).on_click(Msg::Check);
        let dock = match &self.unreadable {
            None => dock("", vec![give, check]),
            Some(what) => verdict(Told::Info, "This can’t be read yet")
                .text(format!("“{what}” is not pinyin or Zhuyin. Nothing has been counted."))
                .button(give)
                .button(check)
                .view(),
        };
        screen::scene(self.run.strip(), body, dock).class_if(self.typed.keys, "keyed")
    }

    fn told(&self, vx: &Vx) -> Node<Msg> {
        let s = self.sentence();
        let wrong = self.wrong_words();
        let mark = |k: usize| if self.gave_up || wrong.contains(&k) { "" } else { "hit" };
        let yours = (!wrong.is_empty() || self.marks.iter().any(|m| m.kind != Kind::Right)).then(|| self.yours());
        let body = div().class("scene").kid(self.sound(vx)).kid(self.speaker.problem()).kid(
            div()
                .class("told")
                .id("told")
                .kid(zh::line(&s.t).mark(&mark).view(vx))
                .kid(el("p").class("means").text(s.en.clone()))
                .kid(yours.unwrap_or_else(empty)),
        );
        screen::scene(self.run.strip(), body, self.verdict(vx))
    }

    fn yours(&self) -> Node<Msg> {
        let parts = self.marks.iter().map(|m| match &m.got {
            None => span().class("none").kid(span().class("sr").attr("lang", "en").text("missing")),
            Some(g) => {
                let syllable = matches!(g, Got::Syl { .. });
                span().class_if(syllable, "syl").class_if(m.kind != Kind::Right, "bad").text(g.text())
            }
        });
        div().class("yours").id("yours").kid(span().class("muted").text("You typed:")).kid(span().class("typed").zh().kids(parts))
    }

    fn reasons(&self, vx: &Vx) -> Vec<Node<Msg>> {
        let s = self.sentence();
        let read = |s: &Syl| if vx.ruby.always() == Ruby::Zhuyin { s.zhuyin() } else { s.pinyin() };
        let why = |m: &marking::Mark| {
            let (w, g) = (m.want.as_ref()?, m.got.as_ref()?);
            let is = w.syl.as_ref()?;
            let t = &s.t[w.word];
            let text = match (m.kind, g) {
                (Kind::Homophone, Got::Char(c)) => {
                    format!("{c} sounds the same. The word here is {} ({}).", t.w, vx.env.gloss(t))
                }
                (Kind::Tone, Got::Char(c)) => {
                    let other = self.known.get(c)?.iter().find(|s| s.base == is.base)?;
                    format!("{c} is {}. {} is {}.", read(other), w.c, read(is))
                }
                (Kind::Tone, Got::Syl { .. }) => format!("{} is {}.", w.c, read(is)),
                _ => return None,
            };
            Some(el("p").kid(zh::mixed(&text)))
        };
        self.marks.iter().filter_map(why).take(2).collect()
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let next = if self.run.is_last() { "See the result" } else { "Next" };
        if self.gave_up {
            return verdict(Told::Info, "This is the sentence").next(next, Msg::Next).view();
        }
        let n = Count::new(&self.marks);
        let (kind, head) = match self.run.told() {
            Some(Mark::Right) => (Told::Ok, "Right".to_string()),
            Some(Mark::Half) => (Told::Ok, "You heard it right".to_string()),
            _ => (Told::Bad, format!("{} of {} characters right", n.right, n.of)),
        };
        let no_tones = n.mistakes() == 0 && self.marks.iter().any(|m| matches!((&m.got, &m.want), (Some(Got::Syl { toned: false, .. }), Some(w)) if w.syl.as_ref().is_some_and(|s| s.tone != 5)));
        let mut v = verdict(kind, head);
        for why in self.reasons(vx) {
            v = v.kid(why);
        }
        v.kid(when(no_tones, || p("You typed no tones, so they were not checked."))).next(next, Msg::Next).view()
    }
}

ts_kit::applet!(App);
