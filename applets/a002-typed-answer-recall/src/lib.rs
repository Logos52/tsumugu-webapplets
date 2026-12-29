pub mod answer;

use answer::{Ask, Outcome, correction, example, head, judge, meanings, read};
use ts_kit::lang::compare::compare;
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::{Script, join_pinyin};
use ts_kit::prelude::*;
use ts_kit::typed::Look;

pub const ROUND: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Errors {
    pub tone: u32,
    pub syllable: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    ask: Ask,
    run: Run,
    voice: usize,
    errors: Option<Errors>,
    text: String,
    keys: bool,
    gave_up: bool,
}

#[derive(Default)]
pub struct App {
    pub ask: Ask,
    pub run: Run,
    pub next: Vec<String>,
    voice: usize,
    next_voice: usize,
    errors: Option<Errors>,
    pub typed: Typed,
    not_counted: Option<Outcome>,
    gave_up: bool,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Ask(Ask),
    Start,
    OnlyMissed,
    Type(TypedMsg),
    Check,
    GiveUp,
    Play,
    Sound(Sound),
    Next,
}

fn find<'a>(env: &'a Env, id: &str) -> Option<&'a Word> {
    env.words.iter().find(|w| w.id == id)
}
fn can_be_asked(w: &Word) -> bool {
    !meanings(&w.en).is_empty()
}

impl App {
    pub fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        find(env, self.run.id())
    }
    fn clip(&self, env: &Env) -> Option<Clip> {
        env.say(Voice::turn(self.voice + self.run.at()), self.word(env)?)
    }
    fn load(cx: &mut Cx<Msg>, ids: &[String], voice: usize) {
        let env = cx.env.clone();
        cx.preload(ids.iter().enumerate().filter_map(|(i, id)| env.say(Voice::turn(voice + i), find(&env, id)?)));
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let mut words = pick::words(cx, ROUND, can_be_asked);
        words.sort_by_cached_key(|w| (w.syl.len(), w.level));
        self.next = words.into_iter().map(|w| w.id).collect();
        self.next_voice = cx.rng.below(Voice::COUNT);
        App::load(cx, &self.next, self.next_voice);
        App::load(cx, &self.missed(), self.voice);
    }
    fn missed(&self) -> Vec<String> {
        self.run.missed().into_iter().map(String::from).collect()
    }
    fn begin(&mut self, ids: Vec<String>, voice: usize, cx: &mut Cx<Msg>) {
        self.run = Run::start(ids, cx.now);
        self.voice = voice;
        self.errors = (self.ask == Ask::Sound).then(Errors::default);
        self.ask_next(cx);
    }
    fn ask_next(&mut self, cx: &mut Cx<Msg>) {
        self.typed.clear();
        self.gave_up = false;
        self.not_counted = None;
        self.speaker.reset();
        self.to_the_field(cx);
    }
    fn keys_are_open(&self) -> bool {
        self.ask == Ask::Sound && self.typed.keys
    }
    fn to_the_field(&self, cx: &mut Cx<Msg>) {
        if !self.keys_are_open() {
            cx.focus("answer");
        }
    }
    fn tell(&mut self, cx: &mut Cx<Msg>, out: Option<Outcome>) {
        let env = cx.env.clone();
        let Some(w) = self.word(&env).filter(|_| self.run.stage == Stage::Ask) else { return };
        let (right, error) = match out {
            Some(Outcome::Wrong(e)) => (false, Some(e)),
            out => (out.is_some(), None),
        };
        let typed = self.typed.text.trim();
        let expected = match (self.ask, read(typed, &w.syl)) {
            (Ask::Meaning, _) => &w.en,
            (_, Some((Script::Pinyin, _))) => &w.py,
            _ => &w.zy,
        };
        let r = Scored::new(&w.id).word(&w.w).skill(Skill::Recall).right(right).error(error).with("mode", json!(self.ask));
        let r = r.with("expected", expected.as_str());
        let r = if out.is_some() { r.with("chosen", typed) } else { r.hints(1) };
        if let Some(n) = &mut self.errors {
            n.tone += u32::from(error == Some(ErrorType::Tone));
            n.syllable += u32::from(error == Some(ErrorType::Syllable));
        }
        let ms = match out {
            None => self.run.record(Mark::Wrong, cx.now),
            Some(_) => self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, "told"),
        };
        cx.result(r.ms(ms));
        self.gave_up = out.is_none();
        self.not_counted = None;
        if let Some(clip) = self.clip(&env) {
            self.speaker.play(cx, Play::one(clip).after_the_answer(), Msg::Sound);
        }
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 2,
        slug: "typed-answer-recall",
        title: "Type it from memory",
        how: "Look at the word and type how it sounds or what it means, from memory. You can type the sound in pinyin with tone numbers, in pinyin with tone marks, or in Zhuyin. After you check, the right answer is shown, and what you typed stands under it with the wrong part crossed out.",
        packs: &["book1"],
        states: &["idle", "prompt", "typing", "correct", "wrong", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if !cx.env.words.iter().any(can_be_asked) {
            return Err(Fault::pack("vocab", "it has no word with a reading and a meaning"));
        }
        let mut app = App { ask: cx.env.option("ask", Ask::default()), ..App::default() };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.ask = s.ask;
            app.typed.keys = s.keys;
            if !s.run.ids.is_empty() && s.run.ids.iter().all(|id| find(&cx.env, id).is_some()) {
                (app.run, app.voice, app.errors, app.gave_up) = (s.run, s.voice, s.errors, s.gave_up);
                app.typed.update(TypedMsg::Text(s.text));
                app.run.resume(cx.now);
            }
        }
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => App::load(cx, &app.run.ids, app.voice),
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Ask(a) => self.ask = a,
            Msg::Start => {
                let ids = std::mem::take(&mut self.next);
                self.begin(ids, self.next_voice, cx);
            }
            Msg::OnlyMissed => {
                let ids = self.missed();
                self.begin(ids, self.voice, cx);
            }
            Msg::Type(m) => {
                if matches!(m, TypedMsg::Key(_) | TypedMsg::Back) {
                    cx.sfx(Sfx::Tap);
                }
                let keys_moved = m == TypedMsg::Keys;
                self.typed.update(m);
                self.not_counted = None;
                if keys_moved {
                    cx.focus("answer");
                }
            }
            Msg::Check => {
                let env = cx.env.clone();
                let Some(w) = self.word(&env) else { return };
                match judge(self.ask, w, &self.typed.text) {
                    out @ (Outcome::Unreadable | Outcome::NoTones) => {
                        self.not_counted = Some(out);
                        cx.fx(Fx::Shake { at: "answer".into() });
                        self.to_the_field(cx);
                    }
                    out => self.tell(cx, Some(out)),
                }
            }
            Msg::GiveUp => self.tell(cx, None),
            Msg::Play => {
                if let Some(clip) = self.clip(&cx.env) {
                    self.speaker.play(cx, Play::one(clip), Msg::Sound);
                }
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                self.speaker.stop(cx);
                let errors = self.errors.map(|n| json!({ "toneErrors": n.tone, "syllableErrors": n.syllable }));
                let mut sum = errors.unwrap_or_else(|| json!({}));
                sum["mode"] = json!(self.ask);
                if self.run.next(cx, sum) {
                    self.typed.clear();
                    self.gave_up = false;
                    self.prepare(cx);
                } else {
                    self.ask_next(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You see a word. Type its sound or its meaning from memory.", Msg::Start)
                .sign("keyboard")
                .kid(book::chooser(vx.env, Msg::From))
                .kid(self.what())
                .view(),
            Stage::Done => {
                let missed = self.run.missed().into_iter().filter_map(|id| find(vx.env, id));
                end(&self.run, Msg::Start)
                    .review("Look at these again", missed.map(|w| screen::word_row(vx, &w.w, &w.en)).collect())
                    .kid(book::chooser(vx.env, Msg::From))
                    .kid(self.what())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => match self.word(vx.env) {
                Some(w) => self.question(vx, w, stage == Stage::Told),
                None => empty(),
            },
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, self.run.told()) {
            (Stage::Idle, _) => "idle",
            (Stage::Ask, _) if self.typed.is_empty() => "prompt",
            (Stage::Ask, _) => "typing",
            (Stage::Told, Some(Mark::Right)) => "correct",
            (Stage::Told, _) => "wrong",
            (Stage::Done, _) => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            ask: self.ask,
            run: self.run.clone(),
            voice: self.voice,
            errors: self.errors,
            text: self.typed.text.clone(),
            keys: self.typed.keys,
            gave_up: self.gave_up,
        })
    }
}

impl App {
    fn what(&self) -> Node<Msg> {
        let of = |label: &'static str, a: Ask| (label.into(), self.ask == a, Msg::Ask(a));
        choice("What you type", vec![of("The sound", Ask::Sound), of("The meaning", Ask::Meaning)])
    }

    fn question(&self, vx: &Vx, w: &Word, told: bool) -> Node<Msg> {
        let sound = self.ask == Ask::Sound;
        let look = match self.ask {
            Ask::Sound => Look::new("How does it sound?").hint(example(&w.syl, self.run.at())).keys(),
            Ask::Meaning => Look::new("What does it mean in English?").hint("One meaning is enough"),
        };
        let cells = if sound { self.book(vx, w, told) } else { zh::cells(&w.w, &w.syl, vx.ruby_for(&w.w)) };
        let cells = match told {
            true => cells
                .role("button")
                .attr("tabindex", "0")
                .attr("data-word", w.w.clone())
                .attr("data-zy", w.zy.clone())
                .attr("data-en", w.en.clone())
                .aria(format!("{}, {}", w.w, w.en)),
            false => cells,
        };
        let keyed = !told && self.keys_are_open();
        let long = w.w.chars().count();
        let word = div()
            .class("word")
            .class_if(keyed && long < 3, "beside")
            .class_if(!sound && self.clip(vx.env).is_some(), "heard")
            .kid(cells)
            .kid(if sound { p(w.en.clone()).class("en") } else { self.play_button(vx) });
        let answer = if told { self.answer(vx, w) } else { self.typed.view(vx, look, Msg::Type) };
        let body =
            div().class("scene").class_if(sound, "sound").style(format!("--n:{long}")).kid(word).kid(answer).kid(self.speaker.problem());
        let dock = if told { self.verdict(w) } else { self.help() };
        screen::scene(self.run.strip(), body, dock).class_if(keyed, "keyed")
    }

    fn play_button(&self, vx: &Vx) -> Node<Msg> {
        self.speaker.small("Play the word", self.clip(vx.env).map(|_| Msg::Play)).id("play").hotkey("p")
    }

    fn book(&self, vx: &Vx, w: &Word, told: bool) -> Node<Msg> {
        let ruby = vx.ruby_for(&w.w).always();
        if w.w.chars().filter(|c| is_han(*c)).count() != w.syl.len() {
            return zh::cells(&w.w, &w.syl, Ruby::None);
        }
        let read = if told { w.syl.clone() } else { self.so_far(&w.syl) };
        let open = !told && self.typed.text.ends_with(|c: char| c.is_ascii_alphabetic());
        let mut at = 0;
        span().class("cells book").zh().kids(w.w.chars().map(|c| {
            let cell = span().class("cell").kid(span().class("h").text(c.to_string()));
            if !is_han(c) {
                return span().class("cellbox").kid(cell);
            }
            let s = read.get(at);
            at += 1;
            let key = s.map(|s| format!("{}{told}", s.pinyin_number())).unwrap_or_default();
            let shown = match s {
                Some(s) if ruby == Ruby::Pinyin => span().class("r").hidden_from_readers().text(s.pinyin()),
                Some(s) if open && at == read.len() && s.tone == 5 => zh::zhuyin(&Syl { tone: 1, ..s.clone() }),
                Some(s) => zh::zhuyin(s),
                None => span().class("r").hidden_from_readers().text("\u{a0}"),
            };
            let shown = shown.key(key).class_if(s.is_some(), "in");
            if ruby == Ruby::Pinyin {
                span().class("cellbox pin").kid(shown).kid(cell)
            } else {
                span().class("cellbox zy").kid(cell).kid(span().class("col").kid(shown))
            }
        }))
    }

    fn so_far(&self, want: &[Syl]) -> Vec<Syl> {
        let text = &self.typed.text;
        let ends = text.char_indices().map(|(i, c)| i + c.len_utf8()).rev();
        ends.take(8).find_map(|n| read(&text[..n], want)).map(|(_, s)| s).unwrap_or_default()
    }

    fn help(&self) -> Node<Msg> {
        let some = self.typed.text.chars().any(char::is_alphanumeric);
        let check = btn("Check").class("go").id("check").hotkey("Enter").disabled(!some).on_click(Msg::Check);
        let give = btn("Show the answer").class("btn").id("give").on_click(Msg::GiveUp);
        let (why, text) = match self.not_counted {
            None => return dock("", vec![give, check]),
            Some(Outcome::NoTones) => ("Add the tones", "Type a number after each syllable, or use tone marks. 5 is the neutral tone."),
            Some(_) => ("This is not pinyin or Zhuyin", "Check the spelling. Nothing has been counted yet."),
        };
        verdict(Told::Info, why).text(text).button(give).button(check).view()
    }

    fn answer(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let right = self.run.told() == Some(Mark::Right);
        let told = div().class("told").id("told");
        let gloss = p(w.en.clone()).class("en");
        if self.ask == Ask::Meaning {
            if right || self.gave_up {
                return told.kid(gloss);
            }
            let (want, got) = correction(&w.en, &self.typed.text);
            return told.kid(diff::words(&want, &got)).kid(when(want.join(" ") != w.en, || gloss));
        }
        let typed = read(&self.typed.text, &w.syl).filter(|_| !self.gave_up);
        let (script, got) = typed.unwrap_or_else(|| {
            let beside = vx.ruby_for(&w.w).always();
            (if beside == Ruby::Pinyin { Script::Pinyin } else { Script::Zhuyin }, w.syl.clone())
        });
        let line = diff::syllables(&compare(if right { &got } else { &w.syl }, &got), script == Script::Zhuyin);
        let above = got == w.syl && w.w.chars().filter(|c| is_han(*c)).count() == w.syl.len();
        told.kid(if above { span().class("sr").kid(line) } else { line }).kid(self.play_button(vx))
    }

    fn verdict(&self, w: &Word) -> Node<Msg> {
        let next = if self.run.is_last() { "See the result" } else { "Next" };
        if self.gave_up {
            return verdict(Told::Info, "This is the answer").next(next, Msg::Next).view();
        }
        let out = judge(self.ask, w, &self.typed.text);
        let v = verdict(!matches!(out, Outcome::Wrong(_)), head(self.ask, w, &self.typed.text));
        let v = match out {
            Outcome::AsSpoken => {
                v.kid(p("You typed the tones as they change in speech. The dictionary writes ").kid(self.reading(w)).text("."))
            }
            Outcome::AlsoSaid => {
                v.kid(p("People in Taiwan also say it this way. The reading taught in Taiwan is ").kid(self.reading(w)).text("."))
            }
            _ => v,
        };
        v.next(next, Msg::Next).view()
    }

    fn reading(&self, w: &Word) -> Node<Msg> {
        match read(&self.typed.text, &w.syl) {
            Some((Script::Zhuyin, _)) => span().zh().text(w.zy.clone()),
            _ => span().text(join_pinyin(&w.syl)),
        }
    }
}

ts_kit::applet!(App);
