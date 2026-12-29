use ts_kit::prelude::*;

const ROUND: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    #[default]
    Characters,
    Meanings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub options: Vec<Choice>,
    pub answer: usize,
    pub chosen: Option<usize>,
    pub voice: Voice,
}

impl Item {
    fn new(rng: &mut Rng, env: &Env, w: &Word, voice: Voice) -> Item {
        let choice = |w: Word| Choice { w: w.w, zy: w.zy, en: w.en };
        let wrong = pick::confusable(rng, env, w, 3).into_iter().map(choice).collect();
        let (options, answer) = pick::mix(rng, choice(w.clone()), wrong);
        Item { id: w.id.clone(), options, answer, chosen: None, voice }
    }
    fn again(&self, rng: &mut Rng) -> Item {
        let mut wrong = self.options.clone();
        let right = wrong.remove(self.answer);
        let (options, answer) = pick::mix(rng, right, wrong);
        Item { options, answer, chosen: None, ..self.clone() }
    }
    fn clip(&self, env: &Env, option: usize) -> Option<Clip> {
        env.say(self.voice, env.word(&self.options.get(option)?.w)?)
    }
    fn clips(&self, env: &Env) -> Vec<Clip> {
        (0..self.options.len()).filter_map(|i| self.clip(env, i)).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub w: String,
    pub zy: String,
    pub en: String,
}

impl Choice {
    fn syl(&self) -> Vec<Syl> {
        ts_kit::lang::syllable::parse_zhuyin(&self.zy).unwrap_or_default()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    show: Show,
    run: Run,
    items: Vec<Item>,
    replays: u32,
}

pub struct App {
    pub show: Show,
    pub run: Run,
    pub items: Vec<Item>,
    pub next: Vec<Item>,
    pub speaker: Speaker,

    comparing: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Show(Show),
    Start,
    Play,
    Slow,
    Sound(Sound),
    Pick(usize),
    Compare,
    Next,
    LeaveOut,
    OnlyMissed,
}

impl App {
    pub fn item(&self) -> &Item {
        &self.items[self.run.at()]
    }
    fn say(&mut self, cx: &mut Cx<Msg>, rate: f32) {
        let Some(clip) = self.item().clip(&cx.env, self.item().answer) else { return };
        self.comparing = false;
        self.speaker.play(cx, Play::one(clip).rate(rate), Msg::Sound);
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let first = cx.rng.below(Voice::COUNT);
        let words = pick::words(cx, ROUND, |w| env.clip_word(w).is_some());
        self.next = words.iter().enumerate().map(|(i, w)| Item::new(&mut cx.rng, &env, w, Voice::turn(first + i))).collect();
        cx.preload(self.next.iter().flat_map(|i| i.clips(&env)));
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.id.clone()).collect(), cx.now);
        self.items = items;
        self.ask(cx);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.speaker.reset();
        self.say(cx, 1.0);
    }
    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        if self.run.next(cx, json!({ "show": self.show })) {
            self.prepare(cx);
        } else {
            self.ask(cx);
        }
    }

    fn error(&self, i: usize) -> ErrorType {
        let of = self.item();
        let (a, b) = (of.options[of.answer].syl(), of.options[i].syl());
        let same = a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.base == y.base);
        if same { ErrorType::Tone } else { ErrorType::Syllable }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 8,
        slug: "listen-and-pick",
        title: "Listen and pick",
        how: "Listen to the word and press the option you heard. The four options sound alike, so listen to the tone and to the first sound.",
        packs: &["book1"],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };

    const CSS: &'static str = ".opt { min-height: 94px; }";

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            show: cx.env.option("show", Show::default()),
            run: Run::default(),
            items: vec![],
            next: vec![],
            speaker: Speaker::default(),
            comparing: false,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.show = s.show;
            if s.items.len() == s.run.ids.len() {
                (app.run, app.items) = (s.run, s.items);
                app.speaker.plays = s.replays;
                app.run.resume(cx.now);
            }
        }
        let env = cx.env.clone();
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => cx.preload(app.items[app.run.at()..].iter().flat_map(|i| i.clips(&env))),
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Show(s) => self.show = s,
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
                let missed: Vec<String> = self.run.missed().into_iter().map(String::from).collect();
                let mut items: Vec<Item> = self.items.iter().filter(|i| missed.contains(&i.id)).map(|i| i.again(&mut cx.rng)).collect();
                cx.rng.shuffle(&mut items);
                self.begin(items, cx);
            }
            Msg::Play => self.say(cx, 1.0),
            Msg::Slow => self.say(cx, 0.65),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Pick(i) => {
                if self.run.stage != Stage::Ask {
                    return;
                }
                let at = self.run.at();
                self.items[at].chosen = Some(i);
                let of = self.items[at].clone();
                let right = i == of.answer;
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
                let (word, other) = (&of.options[of.answer].w, &of.options[i].w);
                let mut r = Scored::new(of.id.as_str()).right(right).ms(ms).word(word).skill(Skill::Listen);
                r = r.with("replays", self.speaker.replays()).with("show", json!(self.show));
                if !right {
                    r = r.error(self.error(i)).with("chosen", other.as_str());
                }
                cx.result(r);
                cx.hush();
                self.speaker.on = false;
            }
            Msg::Compare => {
                let of = self.item();
                let both = [Some(of.answer), of.chosen].map(|i| of.clip(&cx.env, i?));
                if let [Some(a), Some(b)] = both {
                    self.speaker.play(cx, Play::many(vec![a, b]), Msg::Sound);
                    self.comparing = true;
                }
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
                let there_are = vx.env.words.iter().any(|w| vx.env.clip_word(w).is_some());
                let shows = vec![
                    ("Characters".into(), self.show == Show::Characters, Msg::Show(Show::Characters)),
                    ("Meanings".into(), self.show == Show::Meanings, Msg::Show(Show::Meanings)),
                ];
                start("You hear a word. Find it among four words that sound alike.", Msg::Start)
                    .sign("headphones")
                    .kid(book::chooser(vx.env, Msg::From))
                    .kid(when(there_are, || choice("The options show", shows)))
                    .needs_recordings(vx, there_are)
                    .view()
            }
            Stage::Done => {
                let rows = self.run.missed().into_iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == id));
                end(&self.run, Msg::Start)
                    .review("Listen to these again", rows.map(|w| screen::word_row(vx, &w.w, &w.en)).collect())
                    .only_missed(Msg::OnlyMissed)
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            stage => self.question(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask if self.speaker.on => "playing",
            Stage::Ask => "choosing",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { show: self.show, run: self.run.clone(), items: self.items.clone(), replays: self.speaker.plays })
    }
}

impl App {
    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let of = self.item();
        let clip = of.clip(vx.env, of.answer);
        if clip.is_none() && !told {
            return screen::out_of_reach(vx, self.run.strip(), Msg::LeaveOut);
        }
        let mut list = options("Which word did you hear?", Msg::Pick).chosen(of.chosen);
        for c in &of.options {
            list = match (self.show, told) {
                (Show::Characters, false) => list.word(&c.w, &[], Ruby::None),
                (Show::Meanings, false) => list.words(c.en.clone()),

                (_, true) => list.add(
                    format!("{}, {}", c.w, c.en),
                    span().class("col").kid(zh::chars(&c.w, &c.syl(), vx.ruby).zh()).kid(small(c.en.clone())),
                ),
            };
        }
        if told {
            list = list.reveal(&[of.answer]);
        }
        let body = div()
            .class("scene")
            .kid(h2("Which word did you hear?").class("ask"))
            .kid(self.speaker.button("Play the word", clip.map(|_| Msg::Play)))
            .kid(self.speaker.problem())
            .kid(list.view());
        screen::scene(self.run.strip(), body, if told { self.verdict(vx) } else { self.help() })
    }

    fn help(&self) -> Node<Msg> {
        dock("Play it as often as you like.", vec![btn("Play slowly").class("btn").id("slow").hotkey("s").on_click(Msg::Slow)])
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let of = self.item();
        let a = &of.options[of.answer];
        let chosen = of.chosen.unwrap_or(of.answer);
        let right = chosen == of.answer;
        let head = if right { "Right" } else { "Not this one" };
        let mut v = verdict(right, head).kid(screen::word_row(vx, &a.w, &a.en));
        if !right {
            let what = match self.error(chosen) {
                ErrorType::Tone => "The syllables are the same. The tones are different.",
                _ => "Listen for the part that sounds different.",
            };
            v = v.text(what);
            if of.clip(vx.env, chosen).is_some() {
                v = v.button(btn("Hear both words").class("btn").id("both").hotkey("b").on_click(Msg::Compare));
            }
        }
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
