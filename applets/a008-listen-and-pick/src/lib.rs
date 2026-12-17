//! Listen and pick: hear a word and find it among four that sound alike.

use ts_kit::prelude::*;

const ROUND: usize = 10;

/// What the four options show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    #[default]
    Characters,
    Meanings,
}

/// The question on the screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub options: Vec<Choice>,
    pub answer: usize,
    pub chosen: Option<usize>,
}

/// One option. It is kept whole, because a wrong answer can come from the dictionary.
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

fn recorded(w: &Word) -> bool {
    !w.audio.is_empty()
}

#[derive(Serialize, Deserialize)]
struct Saved {
    show: Show,
    run: Run,
    item: Item,
    replays: u32,
}

pub struct App {
    pub show: Show,
    pub run: Run,
    pub item: Item,
    pub speaker: Speaker,
    /// Which of the two words sounds while the learner compares them.
    comparing: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Show(Show),
    Start,
    Play,
    Slow,
    Sound(Sound),
    Pick(usize),
    Compare,
    Next,
}

impl App {
    fn clip(&self, env: &Env, option: usize) -> Option<Clip> {
        env.clip_word(env.word(&self.item.options.get(option)?.w)?)
    }
    fn say(&mut self, cx: &mut Cx<Msg>, rate: f32) {
        let Some(clip) = self.clip(&cx.env, self.item.answer) else { return };
        self.comparing = false;
        self.speaker.play(cx, Play::one(clip).rate(rate), Msg::Sound);
    }
    /// Sets up the question for the word the round has reached, and plays it.
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(w) = env.words.iter().find(|w| w.id == self.run.id()) else { return };
        let wrong = pick::confusable(&mut cx.rng, &env, w, 3);
        let (options, answer) = pick::mix(&mut cx.rng, w.clone(), wrong);
        let options = options.into_iter().map(|w| Choice { w: w.w, zy: w.zy, en: w.en }).collect();
        self.item = Item { options, answer, chosen: None };
        self.speaker.reset();
        self.say(cx, 1.0);
    }
    /// A different tone, or a different syllable?
    fn error(&self, i: usize) -> ErrorType {
        let (a, b) = (self.item.options[self.item.answer].syl(), self.item.options[i].syl());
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
        packs: &[],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        note: "",
    };

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            show: cx.env.option("show", Show::default()),
            run: Run::default(),
            item: Item::default(),
            speaker: Speaker::default(),
            comparing: false,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            (app.show, app.run, app.item) = (s.show, s.run, s.item);
            app.speaker.plays = s.replays;
            app.run.resume(cx.now);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Show(s) => self.show = s,
            Msg::Start => {
                let words = pick::words(cx, ROUND, recorded);
                if words.is_empty() {
                    return;
                }
                self.run = Run::start(words.into_iter().map(|w| w.id).collect(), cx.now);
                self.ask(cx);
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
                self.item.chosen = Some(i);
                let right = i == self.item.answer;
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
                let (word, other) = (&self.item.options[self.item.answer].w, &self.item.options[i].w);
                let mut r = Scored::new(self.run.id()).right(right).ms(ms).word(word).skill(Skill::Listen);
                r = r.with("replays", self.speaker.replays()).with("show", json!(self.show));
                if !right {
                    r = r.error(self.error(i)).with("chosen", other.as_str());
                }
                cx.result(r);
                cx.hush();
                self.speaker.on = false;
            }
            Msg::Compare => {
                let both = [Some(self.item.answer), self.item.chosen].map(|i| self.clip(&cx.env, i?));
                if let [Some(a), Some(b)] = both {
                    self.speaker.play(cx, Play::many(vec![a, b]), Msg::Sound);
                    self.comparing = true;
                }
            }
            Msg::Next => {
                if !self.run.next(cx, json!({ "show": self.show })) {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                let first =
                    start("You hear a word. Find it among four words that sound alike.", Msg::Start).mark(vx, "聽", "ㄊㄧㄥ", "listen");
                if !vx.env.words.iter().any(recorded) {
                    return first.closed("No word of this list has a recording of a person yet, so there is nothing to listen to.").view();
                }
                first
                    .kid(choice(
                        "The options show",
                        vec![
                            ("Characters".into(), self.show == Show::Characters, Msg::Show(Show::Characters)),
                            ("Meanings".into(), self.show == Show::Meanings, Msg::Show(Show::Meanings)),
                        ],
                    ))
                    .view()
            }
            Stage::Done => {
                let rows = self.run.missed().into_iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == id));
                end(&self.run, Msg::Start).review("Listen to these again", rows.map(|w| screen::word_row(vx, &w.w, &w.en)).collect()).view()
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
        json!(Saved { show: self.show, run: self.run.clone(), item: self.item.clone(), replays: self.speaker.plays })
    }
}

impl App {
    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let of = &self.item.options;
        let mut list = options("Which word did you hear?", Msg::Pick).chosen(self.item.chosen);
        for c in of {
            list = match (self.show, told) {
                (Show::Characters, false) => list.word(&c.w, &[], Ruby::None),
                (Show::Meanings, false) => list.words(c.en.clone()),
                // Now the learner sees what every option sounds like and means.
                (_, true) => list.add(
                    format!("{}, {}", c.w, c.en),
                    span().class("col").kid(zh::chars(&c.w, &c.syl(), vx.ruby).zh()).kid(small(c.en.clone())),
                ),
            };
        }
        if told {
            list = list.reveal(&[self.item.answer]);
        }
        let body = div()
            .class("scene")
            .kid(h2("Which word did you hear?").class("ask"))
            .kid(self.speaker.button("Play the word", Msg::Play))
            .kid(self.speaker.problem())
            .kid(list.view());
        screen::scene(self.run.strip(), body, if told { self.verdict(vx) } else { self.help() })
    }

    fn help(&self) -> Node<Msg> {
        dock("Play it as often as you like.", vec![btn("Play slowly").class("btn").id("slow").hotkey("s").on_click(Msg::Slow)])
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let a = &self.item.options[self.item.answer];
        let chosen = self.item.chosen.unwrap_or(self.item.answer);
        let right = chosen == self.item.answer;
        let head = if right { "Right" } else { "Not this one" };
        let mut v = verdict(right, head).kid(screen::word_row(vx, &a.w, &a.en));
        if !right {
            let what = match self.error(chosen) {
                ErrorType::Tone => "The syllables are the same. The tones are different.",
                _ => "Listen for the part that sounds different.",
            };
            v = v.text(what);
            if self.clip(vx.env, chosen).is_some() {
                v = v.button(btn("Hear both words").class("btn").id("both").hotkey("b").on_click(Msg::Compare));
            }
        }
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
