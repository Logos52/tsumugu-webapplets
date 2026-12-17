//! Typed-answer recall: the learner types the reading or the meaning of a word and sees
//! which part was different.

pub mod answer;

use answer::{Ask, Outcome, judge, meaning_parts, read, show, sound_parts};
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::Script;
use ts_kit::prelude::*;
use ts_kit::typed::Look;

const ROUND: usize = 8;
/// The word sounds after the answer, once the sound of right or wrong is over.
const THEN_PLAY_MS: f64 = 420.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    ask: Ask,
    run: Run,
    text: String,
    keys: bool,
    gave_up: bool,
    tones: u32,
    syllables: u32,
}

#[derive(Default)]
pub struct App {
    pub ask: Ask,
    pub run: Run,
    pub typed: Typed,
    /// The learner asked for the answer.
    gave_up: bool,
    /// Why the typed text could not be checked yet.
    wait: Option<Outcome>,
    /// Answers of this round with a wrong tone, and with a wrong syllable.
    tones: u32,
    syllables: u32,
    speaker: Speaker,
    later: Option<u32>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Ask(Ask),
    Start,
    Type(TypedMsg),
    Check,
    GiveUp,
    Play,
    Sound(Sound),
    Next,
}

impl App {
    pub fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        env.words.iter().find(|w| w.id == self.run.id())
    }
    fn item(&mut self, cx: &mut Cx<Msg>) {
        self.typed.clear();
        self.gave_up = false;
        self.wait = None;
        self.speaker.reset();
        cx.focus("answer");
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = self.word(&env) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
        }
    }
    fn quiet(&mut self, cx: &mut Cx<Msg>) {
        if let Some(id) = self.later.take() {
            cx.cancel(id);
        }
        self.speaker.stop(cx);
    }
    fn tell(&mut self, out: Option<Outcome>, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(w) = self.word(&env) else { return };
        let right = matches!(out, Some(Outcome::Right | Outcome::AsSpoken));
        let error = match out {
            Some(Outcome::Wrong(e)) => Some(e),
            _ => None,
        };
        self.tones += u32::from(error == Some(ErrorType::Tone));
        self.syllables += u32::from(error == Some(ErrorType::Syllable));
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, "answer");
        let want = if self.ask == Ask::Sound { &w.zy } else { &w.en };
        let mut r = Scored::new(self.run.id()).right(right).error(error).ms(ms).word(&w.w).skill(Skill::Recall);
        r = r.with("mode", json!(self.ask)).with("expected", want.as_str());
        r = if out.is_some() { r.with("chosen", self.typed.text.trim()) } else { r.hints(1) };
        cx.result(r);
        self.wait = None;
        self.later = Some(cx.after(THEN_PLAY_MS, Msg::Play));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 2,
        slug: "typed-answer-recall",
        title: "Typed-answer recall",
        how: "Look at the word and type how it sounds or what it means. For the sound you can type pinyin with tone numbers (ma3), pinyin with tone marks (mǎ) or zhuyin (ㄇㄚˇ). After you check, the part that was different is marked.",
        packs: &[],
        states: &["idle", "prompt", "typing", "correct", "wrong", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App { ask: cx.env.option("ask", Ask::default()), ..App::default() };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.ask = s.ask;
            app.typed.keys = s.keys;
            if s.run.ids.iter().all(|id| cx.env.words.iter().any(|w| w.id == *id)) {
                (app.run, app.gave_up, app.tones, app.syllables) = (s.run, s.gave_up, s.tones, s.syllables);
                app.typed.update(TypedMsg::Text(s.text));
                app.run.resume(cx.now);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Ask(a) => self.ask = a,
            Msg::Start => {
                let mut words = pick::words(cx, ROUND, |_| true);
                // Short words first, so the round gets harder.
                words.sort_by_key(|w| (w.syl.len(), w.level));
                self.run = Run::start(words.into_iter().map(|w| w.id).collect(), cx.now);
                (self.tones, self.syllables) = (0, 0);
                self.item(cx);
            }
            Msg::Type(m) => {
                if self.run.stage == Stage::Ask {
                    if matches!(m, TypedMsg::Key(_)) {
                        cx.sfx(Sfx::Tap);
                    }
                    self.typed.update(m);
                    self.wait = None;
                }
            }
            Msg::Check => {
                if self.run.stage != Stage::Ask || !self.ready() {
                    return;
                }
                let env = cx.env.clone();
                let Some(w) = self.word(&env) else { return };
                match judge(self.ask, w, &self.typed.text) {
                    o @ (Outcome::Unreadable | Outcome::NoTones) => {
                        cx.fx(Fx::Shake { at: "answer".into() });
                        self.wait = Some(o);
                        cx.focus("answer");
                    }
                    o => self.tell(Some(o), cx),
                }
            }
            Msg::GiveUp => {
                if self.run.stage == Stage::Ask {
                    self.gave_up = true;
                    self.tell(None, cx);
                }
            }
            Msg::Play => {
                self.later = None;
                self.say(cx);
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                self.quiet(cx);
                if self.run.next(cx, json!({ "mode": self.ask, "toneErrors": self.tones, "syllableErrors": self.syllables })) {
                    self.typed.clear();
                    self.gave_up = false;
                } else {
                    self.item(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You see a word. Type it from memory, then see which part was different.", Msg::Start)
                .mark(vx, "打", "ㄉㄚˇ", "type")
                .kid(self.what())
                .view(),
            Stage::Done => {
                let rows = self.run.missed().into_iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == id));
                let mut e = end(&self.run, Msg::Start);
                if self.ask == Ask::Sound {
                    e = e.fact("wrong tone", self.tones.to_string()).fact("wrong syllable", self.syllables.to_string());
                }
                e.review("Type these again", rows.map(|w| screen::word_row(vx, &w.w, &w.en)).collect()).kid(self.what()).view()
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
            text: self.typed.text.clone(),
            keys: self.typed.keys,
            gave_up: self.gave_up,
            tones: self.tones,
            syllables: self.syllables,
        })
    }
}

impl App {
    fn ready(&self) -> bool {
        self.typed.text.chars().any(char::is_alphanumeric)
    }
    fn what(&self) -> Node<Msg> {
        let of = |label: &'static str, a: Ask| (label.into(), self.ask == a, Msg::Ask(a));
        choice("What you type", vec![of("The sound", Ask::Sound), of("The meaning", Ask::Meaning)])
    }

    fn question(&self, vx: &Vx, w: &Word, told: bool) -> Node<Msg> {
        let sound = self.ask == Ask::Sound;
        let right = self.run.told() == Some(Mark::Right);
        let look = match self.ask {
            Ask::Sound => Look::new("How does it sound?").keys(),
            Ask::Meaning => Look::new("What does it mean in English?"),
        };
        let hint = if sound { "ma3, mǎ or ㄇㄚˇ" } else { "One meaning is enough" };
        let look = look.hint(if told { "" } else { hint });
        let cells = if sound { self.book(vx, w, told) } else { zh::cells(&w.w, &w.syl, vx.ruby) };
        let prompt = div()
            .class("word")
            .style(format!("--n:{}", w.w.chars().count()))
            .kid(cells)
            .kid(when(told || !sound, || self.speaker.small("Play the word", Msg::Play).attr_if(told, "data-hotkey", "p").id("play")))
            .kid(when(sound, || p(w.en.clone()).class("en")));
        let field = self.typed.view(vx, look.off(told).mark(told.then_some(right)), Msg::Type);
        let body = div().class("scene").kid(prompt).kid(field);
        screen::scene(self.run.strip(), body, if told { self.verdict(vx, w) } else { self.help() })
    }

    /// The word in practice cells. The narrow columns fill with what the learner types, and
    /// hold the right reading after the check.
    fn book(&self, vx: &Vx, w: &Word, told: bool) -> Node<Msg> {
        let ruby = vx.ruby.always();
        if w.w.chars().filter(|c| is_han(*c)).count() != w.syl.len() {
            return zh::cells(&w.w, &w.syl, if told { ruby } else { Ruby::None });
        }
        let typed = if told { w.syl.clone() } else { self.so_far(&w.syl) };
        // The last syllable may still get its tone.
        let open = !told && self.typed.text.ends_with(|c: char| c.is_ascii_alphabetic());
        let mut at = 0;
        span().class("cells book").zh().kids(w.w.chars().map(|c| {
            let cell = span().class("cell").kid(span().class("h").text(c.to_string()));
            if !is_han(c) {
                return span().class("cellbox").kid(cell);
            }
            let s = typed.get(at);
            let last = open && at + 1 == typed.len();
            at += 1;
            let key = s.map(|s| format!("{}{told}", s.pinyin_number())).unwrap_or_default();
            let read = match s {
                Some(s) if ruby == Ruby::Pinyin => span().class("r").hidden_from_readers().text(s.pinyin()),
                Some(s) if last && s.tone == 5 => zh::zhuyin(&Syl { tone: 1, ..s.clone() }),
                Some(s) => zh::zhuyin(s),
                None => span().class("r").hidden_from_readers().text("\u{a0}"),
            };
            let read = read.key(key).class_if(s.is_some(), "in");
            if ruby == Ruby::Pinyin {
                span().class("cellbox pin").kid(read).kid(cell)
            } else {
                span().class("cellbox zy").kid(cell).kid(span().class("col").kid(read))
            }
        }))
    }

    /// The syllables that can be read in the text so far.
    fn so_far(&self, want: &[Syl]) -> Vec<Syl> {
        let text = &self.typed.text;
        let ends = text.char_indices().map(|(i, c)| i + c.len_utf8()).rev();
        ends.take(8).find_map(|n| read(&text[..n], want)).map(|(_, s)| s).unwrap_or_default()
    }

    fn help(&self) -> Node<Msg> {
        let check = btn("Check").class("go").id("check").hotkey("Enter").disabled(!self.ready()).on_click(Msg::Check);
        let give = btn("Show the answer").class("btn").id("give").on_click(Msg::GiveUp);
        let say = match &self.wait {
            Some(Outcome::NoTones) => ("Add the tones", "Type a number after each syllable, or use tone marks. 5 is the neutral tone."),
            Some(_) => ("This is not pinyin or zhuyin", "Check the spelling. Nothing has been counted yet."),
            None => return dock("", vec![give, check]),
        };
        verdict(Told::Info, say.0).text(say.1).button(give).button(check).view()
    }

    fn verdict(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let text = &self.typed.text;
        let out = if self.gave_up { None } else { Some(judge(self.ask, w, text)) };
        let typed = if self.ask == Ask::Sound { read(text, &w.syl) } else { None };
        let (right, head) = match out {
            Some(Outcome::Right | Outcome::AsSpoken) => (true, "Right"),
            Some(Outcome::Wrong(ErrorType::Tone)) => {
                (false, if w.syl.len() == 1 { "Right syllable, wrong tone" } else { "Right syllables, wrong tone" })
            }
            Some(Outcome::Wrong(ErrorType::Syllable)) => (false, "Wrong syllable"),
            Some(_) => (false, "Another meaning"),
            None => (false, "This is the answer"),
        };
        // The right reading stands in the script the learner typed, so the two can be compared.
        let ruby = match (&typed, self.ask) {
            (Some((Script::Pinyin, _)), _) => Ruby::Pinyin,
            (Some(_), _) => Ruby::Zhuyin,
            (None, Ask::Sound) => vx.ruby.always(),
            (None, Ask::Meaning) => vx.ruby_for(&w.w),
        };
        let mut v = verdict(right, head);
        if !right && out.is_some() {
            let parts = match &typed {
                Some((script, got)) => sound_parts(&w.syl, *script, got),
                None => meaning_parts(&w.en, text),
            };
            v = v.kid(div().class("compare").kid(span().class("muted").text("You typed")).kid(show(&parts, self.ask)));
        }
        let sound = self.ask == Ask::Sound;
        let reading = w.syl.iter().map(|s| if ruby == Ruby::Pinyin { s.pinyin() } else { s.zhuyin() }).collect::<Vec<_>>().join(" ");
        let tok = Tok { zy: Some(w.zy.clone()), ..Tok::new(&w.w) };
        let row = div()
            .class("compare")
            .kid(span().class("muted").text(if right { "The word" } else { "The answer" }))
            .kid(when(sound, || span().class("typed sound").attr("lang", "zh-Hant-TW").text(reading)))
            .kid(zh::line(&[tok]).ruby(if sound { Ruby::None } else { ruby }).view(vx).class("small"))
            .kid(when(!sound, || span().class("grow").text(w.en.clone())));
        v = v.kid(row);
        if out == Some(Outcome::AsSpoken) {
            v = v.text("You typed the tones as they change in speech. The dictionary writes the tones shown here.");
        }
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
