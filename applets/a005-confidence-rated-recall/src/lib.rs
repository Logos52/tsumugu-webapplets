//! Confidence-rated recall: pick the reading of a word, say how sure you are, then check.
//! Over time the learner sees how well the two agree.

mod calibration;
pub mod readings;

pub use calibration::{Counts, SureTone, counts, sure_tones};
use readings::Reading;
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::prelude::*;

const ROUND: usize = 10;
/// The word sounds after the check, once the sound of right or wrong is over.
const THEN_PLAY_MS: f64 = 420.0;

/// The question on the screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Readings in zhuyin, syllables separated by a space.
    pub options: Vec<String>,
    pub answer: usize,
    pub chosen: Option<usize>,
    pub sure: Option<Confidence>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    item: Item,
    /// Answers of this round, for the last screen.
    round: Counts,
    looking_back: bool,
}

#[derive(Default)]
pub struct App {
    pub run: Run,
    pub item: Item,
    pub round: Counts,
    /// The calibration view is open, over the first or the last screen.
    pub looking_back: bool,
    speaker: Speaker,
    later: Option<u32>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Pick(usize),
    Sure(Confidence),
    Check,
    Play,
    Sound(Sound),
    Next,
    LookBack(bool),
}

pub fn zy(r: &[Syl]) -> String {
    r.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ")
}
pub fn syl(zy: &str) -> Reading {
    parse_zhuyin(zy).unwrap_or_default()
}

/// A reading on one line, in the script the learner reads. The zhuyin tone marks are larger
/// than in running text, because the options often differ in nothing else.
pub fn reading<M>(r: &[Syl], ruby: Ruby) -> Node<M> {
    let one = |s: &Syl| {
        if ruby == Ruby::Pinyin {
            return span().class("syl").text(s.pinyin());
        }
        let (letters, mark) = s.zhuyin_parts();
        let dot = mark == Some('˙');
        let mark = || span().class("mark-of-tone").text(mark.map(String::from).unwrap_or_default());
        span().class("syl").kid(when(dot, mark)).kid(text(letters)).kid(when(!dot, mark))
    };
    span().class("reading").zh().kids(r.iter().flat_map(|s| [one(s), text(" ")]))
}

/// The word with empty places for its reading.
fn blank(w: &str, ruby: Ruby) -> Node<Msg> {
    span().class("cells").zh().kids(w.chars().map(|c| {
        let cell = span().class("cell").kid(span().class("h").text(c.to_string()));
        if ruby == Ruby::Pinyin {
            return span().class("cellbox pin").kid(span().class("r").hidden_from_readers().text("\u{a0}")).kid(cell);
        }
        span().class("cellbox zy").kid(cell).kid(span().class("col"))
    }))
}

impl App {
    pub fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        env.words.iter().find(|w| w.id == self.run.id())
    }
    pub fn ready(&self) -> bool {
        self.run.stage == Stage::Ask && self.item.chosen.is_some() && self.item.sure.is_some()
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(w) = self.word(&env) else { return };
        let wrong = readings::wrong(&mut cx.rng, w);
        let (all, answer) = pick::mix(&mut cx.rng, w.syl.clone(), wrong);
        self.item = Item { options: all.iter().map(|r| zy(r)).collect(), answer, chosen: None, sure: None };
        self.speaker.reset();
    }
    /// Once both choices are made, Enter checks them.
    fn offer_check(&self, cx: &mut Cx<Msg>) {
        if self.ready() {
            cx.focus("check");
        }
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = self.word(&env) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
        }
    }
    /// The same syllables with another tone, or another syllable?
    fn error(&self, i: usize) -> ErrorType {
        let (a, b) = (syl(&self.item.options[self.item.answer]), syl(&self.item.options[i]));
        let same = a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.base == y.base);
        if same { ErrorType::Tone } else { ErrorType::Syllable }
    }
    fn check(&mut self, cx: &mut Cx<Msg>) {
        let (true, Some(i), Some(sure)) = (self.ready(), self.item.chosen, self.item.sure) else { return };
        let env = cx.env.clone();
        let Some(w) = self.word(&env) else { return };
        let right = i == self.item.answer;
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
        self.round.add(sure, right);
        let of = &self.item.options;
        let mut r = Scored::new(self.run.id()).right(right).confidence(sure).ms(ms).word(&w.w).skill(Skill::Recognise);
        r = r.with("chosen", of[i].as_str()).with("expected", of[self.item.answer].as_str());
        if !right {
            r = r.error(self.error(i));
        }
        cx.result(r);
        self.later = Some(cx.after(THEN_PLAY_MS, Msg::Play));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 5,
        slug: "confidence-rated-recall",
        title: "Confidence-rated recall",
        how: "Pick how the word is read, then say whether you are sure or unsure, and press Check. The table of your answers shows how often you were right when you were sure, and which tones you were sure of but had wrong.",
        packs: &[],
        states: &["idle", "answering", "confidence-set", "checked", "calibration-view", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App::default();
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            let known = |id: &String| cx.env.words.iter().any(|w| w.id == *id);
            let item = s.item.options.get(s.item.answer).is_some() && s.item.chosen.is_none_or(|i| i < s.item.options.len());
            if s.run.ids.iter().all(known) && (item || matches!(s.run.stage, Stage::Idle | Stage::Done)) {
                app = App { run: s.run, item: s.item, round: s.round, looking_back: s.looking_back, ..App::default() };
                app.run.resume(cx.now);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let mut words = pick::words(cx, ROUND, |_| true);
                words.sort_by_key(|w| (w.syl.len(), w.level));
                self.run = Run::start(words.into_iter().map(|w| w.id).collect(), cx.now);
                self.round = Counts::default();
                self.ask(cx);
            }
            Msg::Pick(i) => {
                if self.run.stage == Stage::Ask {
                    self.item.chosen = Some(i);
                    cx.sfx(Sfx::Pick);
                    self.offer_check(cx);
                }
            }
            Msg::Sure(s) => {
                if self.run.stage == Stage::Ask {
                    self.item.sure = Some(s);
                    cx.sfx(Sfx::Tap);
                    self.offer_check(cx);
                }
            }
            Msg::Check => self.check(cx),
            Msg::Play => {
                self.later = None;
                self.say(cx);
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                if let Some(id) = self.later.take() {
                    cx.cancel(id);
                }
                self.speaker.stop(cx);
                if self.run.next(cx, json!({ "calibration": self.round })) {
                    self.item = Item::default();
                } else {
                    self.ask(cx);
                }
            }
            Msg::LookBack(yes) => {
                self.looking_back = yes;
                // The focus also brings the top of the view onto the screen.
                cx.focus(if yes { "counts" } else { "table" });
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        if self.looking_back {
            return calibration::view(vx, Msg::LookBack(false));
        }
        let table = || btn("See your sure and unsure answers").class("btn").id("table").on_click(Msg::LookBack(true));
        match self.run.stage {
            Stage::Idle => start("Pick how a word is read. Then say whether you are sure, before you see the answer.", Msg::Start)
                .mark(vx, "信", "ㄒㄧㄣˋ", "believe")
                .kid(table())
                .view(),
            Stage::Done => {
                let rows = self.run.missed().into_iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == id));
                end(&self.run, Msg::Start)
                    .kid(calibration::summary(&self.round))
                    .review("Read these again", rows.map(|w| screen::word_row(vx, &w.w, &w.en)).collect())
                    .kid(table())
                    .view()
            }
            stage => match self.word(vx.env) {
                Some(w) => self.question(vx, w, stage == Stage::Told),
                None => empty(),
            },
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            _ if self.looking_back => "calibration-view",
            Stage::Idle => "idle",
            Stage::Ask if self.item.sure.is_some() => "confidence-set",
            Stage::Ask => "answering",
            Stage::Told => "checked",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), item: self.item.clone(), round: self.round, looking_back: self.looking_back })
    }
}

impl App {
    fn question(&self, vx: &Vx, w: &Word, told: bool) -> Node<Msg> {
        let ruby = vx.ruby.always();
        let mut list = options("How is this word read?", Msg::Pick).chosen(self.item.chosen);
        for o in &self.item.options {
            let r = syl(o);
            let name = if ruby == Ruby::Pinyin { r.iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ") } else { o.clone() };
            list = list.add(name, reading(&r, ruby));
        }
        if told {
            list = list.reveal(&[self.item.answer]);
        }
        let prompt = div()
            .class("word")
            .style(format!("--n:{}", w.w.chars().count()))
            .kid(self.book(w, ruby, told))
            .kid(when(told, || self.speaker.small("Play the word", Msg::Play).id("play").hotkey("p")))
            .kid(p(w.en.clone()).class("en"));
        let body = div().class("scene").kid(h2("How is this word read?").class("ask")).kid(prompt).kid(list.view());
        screen::scene(self.run.strip(), body, if told { self.verdict(vx, w) } else { self.rate() })
    }

    /// The word in practice cells. The chosen reading is written beside it: pale at first,
    /// dark when the learner is sure. After the check the right reading stands there.
    fn book(&self, w: &Word, ruby: Ruby, told: bool) -> Node<Msg> {
        let at = if told { Some(self.item.answer) } else { self.item.chosen };
        let Some(o) = at.and_then(|i| self.item.options.get(i)) else {
            return blank(&w.w, ruby);
        };
        let sure = told || self.item.sure == Some(Confidence::Sure);
        zh::cells(&w.w, &syl(o), ruby).key(format!("{o}{sure}{told}")).class(if sure { "dark" } else { "pale" })
    }

    fn rate(&self) -> Node<Msg> {
        let one = |label: &'static str, id: &'static str, key: &'static str, c: Confidence| {
            btn(label).id(id).hotkey(key).pressed(self.item.sure == Some(c)).on_click(Msg::Sure(c))
        };
        let seg = div().class("seg rate").role("group").aria("How sure are you?").kid(one("Sure", "sure", "s", Confidence::Sure)).kid(one(
            "Unsure",
            "unsure",
            "u",
            Confidence::Unsure,
        ));
        let check = btn("Check").class("go").id("check").hotkey("Enter").disabled(!self.ready()).on_click(Msg::Check);
        dock("How sure are you?", vec![seg, check])
    }

    fn verdict(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let chosen = self.item.chosen.unwrap_or(self.item.answer);
        let right = chosen == self.item.answer;
        let head = match (right, self.item.sure) {
            (true, Some(Confidence::Sure)) => "Right, and you were sure",
            (true, _) => "Right, but you were unsure",
            (false, Some(Confidence::Sure)) => "Not this one, and you were sure",
            (false, _) => "Not this one, and you were unsure",
        };
        let mut v = verdict(right, head);
        if !right {
            v = v.text(match (self.error(chosen), w.syl.len()) {
                (ErrorType::Tone, 1) => "The syllable is the same. The tone is different.",
                (ErrorType::Tone, _) => "The syllables are the same. A tone is different.",
                _ => "A syllable is different.",
            });
        }
        v.kid(screen::word_row(vx, &w.w, &w.en)).next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
