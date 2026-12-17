//! Keyboard trainer: words come one after another, and the learner types them key by key in
//! zhuyin or in pinyin. At the end come speed, accuracy and the keys that were slow.

pub mod keys;

use keys::{Layout, Part, spoken};
use ts_kit::prelude::*;
use ts_kit::typed::Keys;

const ROUND: usize = 10;
/// After this pause the next key is shown.
const HINT_MS: f64 = 3000.0;
/// How long a word that went well stays before the next one comes.
const ON_MS: f64 = 700.0;
/// Slow keys on the last screen.
const SLOW: usize = 4;

/// The word on the screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Keys typed so far.
    pub at: usize,
    /// The wrong key that was pressed last, until the right one follows.
    pub bad: Option<char>,
    /// Every wrong press: the key that was due, and the one pressed.
    pub miss: Vec<(char, char)>,
    pub presses: u32,
    pub hints: u32,
    /// Milliseconds so far, and how many of them had passed at the last right key.
    pub ms: f64,
    pub before: f64,
}

/// What one key took in this round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stat {
    /// Presses that were timed. The first key of a word is not, because the learner reads
    /// the word in that time.
    pub n: u32,
    pub ms: f64,
    pub wrong: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    layout: Layout,
    always: bool,
    run: Run,
    item: Item,
    stats: BTreeMap<char, Stat>,
    presses: u32,
    chars: u32,
    best: BTreeMap<String, u32>,
}

pub struct App {
    s: Saved,
    speaker: Speaker,
    finals: bool,
    hint: bool,
    down: Option<char>,
    timer: Option<u32>,
    /// When the last key was pressed.
    last: f64,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Layout(Layout),
    Always(bool),
    Start,
    /// A key on the screen.
    Press(char),
    /// The same from the zhuyin keyboard of the kit.
    Board(TypedMsg),
    /// A key of the real keyboard.
    Real(char),
    Back,
    /// A key that is held down. It types nothing and must not scroll the page.
    Held,
    /// The pause at this press is over.
    Hint(u32),
    Up,
    Say,
    Sound(Sound),
    Next,
    /// Goes on by itself after this many words.
    On(usize),
}

impl Msg {
    /// What a key of the real keyboard does in this layout.
    fn from_key(layout: Layout, e: &Event) -> Option<Msg> {
        let m = match e.key.as_str() {
            "Backspace" => Msg::Back,
            _ => Msg::Real(layout.read(e)?),
        };
        Some(if e.repeat { Msg::Held } else { m })
    }
}

impl App {
    pub fn layout(&self) -> Layout {
        self.s.layout
    }
    pub fn run(&self) -> &Run {
        &self.s.run
    }
    pub fn item(&self) -> &Item {
        &self.s.item
    }
    pub fn stats(&self) -> &BTreeMap<char, Stat> {
        &self.s.stats
    }
    fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        env.words.iter().find(|w| w.id == self.s.run.id())
    }
    pub fn parts(&self, env: &Env) -> Vec<Part> {
        self.word(env).map(|w| self.s.layout.parts(&w.w, &w.syl)).unwrap_or_default()
    }
    /// Every key of the word, in order.
    pub fn line(&self, env: &Env) -> Vec<char> {
        self.parts(env).into_iter().flat_map(|p| p.keys).collect()
    }
    /// Right presses out of all presses, 0 to 1.
    pub fn accuracy(&self) -> f32 {
        let wrong: u32 = self.s.stats.values().map(|s| s.wrong).sum();
        if self.s.presses == 0 { 0.0 } else { (self.s.presses - wrong.min(self.s.presses)) as f32 / self.s.presses as f32 }
    }
    /// Chinese characters per minute of typing.
    pub fn speed(&self) -> u32 {
        let minutes = self.s.run.spent / 60_000.0;
        if minutes <= 0.0 { 0 } else { (f64::from(self.s.chars) / minutes).round() as u32 }
    }
    /// Keys that took clearly longer than the average or were missed, the worst first.
    pub fn slow(&self) -> Vec<(char, Stat)> {
        let (ms, n) = self.s.stats.values().fold((0.0, 0), |(ms, n), s| (ms + s.ms, n + s.n));
        let usual = ms / f64::from(n.max(1));
        let mean = |s: &Stat| if s.n == 0 { 0.0 } else { s.ms / f64::from(s.n) };
        let mut all: Vec<(char, Stat)> =
            self.s.stats.iter().filter(|(_, s)| s.wrong > 0 || mean(s) > usual * 1.3).map(|(c, s)| (*c, *s)).collect();
        all.sort_by(|a, b| mean(&b.1).total_cmp(&mean(&a.1)));
        all.truncate(SLOW);
        all
    }

    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = self.word(&env) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
        }
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.s.item = Item::default();
        self.last = cx.now;
        self.down = None;
        self.speaker.reset();
        self.say(cx);
        self.wait(cx);
    }
    /// Gets ready for the next key: the right page of the keyboard, and the key itself after
    /// a pause.
    fn wait(&mut self, cx: &mut Cx<Msg>) {
        if let Some(t) = self.timer.take() {
            cx.cancel(t);
        }
        self.hint = self.s.always || self.s.item.bad.is_some();
        self.turn(&cx.env);
        if !self.hint {
            self.timer = Some(cx.after(HINT_MS, Msg::Hint(self.s.item.presses)));
        }
    }
    fn turn(&mut self, env: &Env) {
        if let Some(p) = self.line(env).get(self.s.item.at).and_then(|c| keys::page(*c)) {
            self.finals = p;
        }
    }
    fn press(&mut self, c: char, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let line = self.line(&env);
        if self.s.run.stage != Stage::Ask || self.s.item.at >= line.len() {
            return;
        }
        let want = line[self.s.item.at];
        let it = &mut self.s.item;
        it.ms += (cx.now - self.last).max(0.0);
        self.last = cx.now;
        it.presses += 1;
        self.s.presses += 1;
        let stat = self.s.stats.entry(want).or_default();
        if c != want {
            stat.wrong += 1;
            it.bad = Some(c);
            it.miss.push((want, c));
            cx.sfx(Sfx::Wrong);
            cx.buzz(30);
            cx.fx(Fx::Shake { at: format!("slot-{}", it.at) });
            self.wait(cx);
            return;
        }
        if it.at > 0 {
            stat.n += 1;
            stat.ms += it.ms - it.before;
        }
        it.before = it.ms;
        it.bad = None;
        it.at += 1;
        if it.at == line.len() {
            self.finish(cx);
            return;
        }
        // The character is filled in when its last key is typed.
        let mut end = 0;
        let done = self.parts(&env).iter().position(|p| {
            end += p.keys.len();
            end == self.s.item.at && !p.keys.is_empty()
        });
        cx.sfx(if done.is_some() { Sfx::Pick } else { Sfx::Tap });
        if let Some(i) = done {
            cx.fx(Fx::Pop { at: format!("ch-{i}") });
        }
        self.wait(cx);
    }
    fn finish(&mut self, cx: &mut Cx<Msg>) {
        if let Some(t) = self.timer.take() {
            cx.cancel(t);
        }
        self.hint = false;
        let env = cx.env.clone();
        let Some(w) = self.word(&env) else { return };
        let it = self.s.item.clone();
        let mark = match (it.miss.is_empty(), it.hints) {
            (false, _) => Mark::Wrong,
            (true, 0) => Mark::Right,
            _ => Mark::Half,
        };
        // After a reload the round does not know the time before it, but the word does.
        let ms = self.s.run.judge(cx, mark, "word");
        self.s.run.spent += it.ms - ms;
        self.s.chars += w.w.chars().filter(|c| ts_kit::lang::script::is_han(*c)).count() as u32;
        let mut r = Scored::new(&w.id).right(it.miss.is_empty()).ms(it.ms).hints(it.hints).word(&w.w).skill(Skill::Type);
        r = r.with("mode", json!(self.s.layout)).with("presses", it.presses);
        if !it.miss.is_empty() {
            let tones = it.miss.iter().all(|(a, b)| keys::is_tone(*a) && keys::is_tone(*b));
            let list: Vec<Value> = it.miss.iter().map(|(a, b)| json!({ "key": a, "pressed": b })).collect();
            r = r.error(if tones { ErrorType::Tone } else { ErrorType::Syllable }).with("wrongKeys", list);
        }
        cx.result(r);
        if it.miss.is_empty() && !cx.still {
            cx.after(ON_MS, Msg::On(self.s.run.marks.len()));
        }
    }
    fn next(&mut self, cx: &mut Cx<Msg>) {
        if self.s.run.stage != Stage::Told {
            return;
        }
        let (speed, accuracy) = (self.speed(), (self.accuracy() * 100.0).round());
        if !self.s.run.next(cx, json!({ "charactersPerMinute": speed, "accuracy": accuracy, "mode": self.s.layout })) {
            self.ask(cx);
            return;
        }
        self.s.item = Item::default();
        let best = self.s.best.entry(format!("{:?}", self.s.layout).to_lowercase()).or_default();
        *best = speed.max(*best);
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 16,
        slug: "keyboard-trainer",
        title: "Zhuyin and pinyin keyboard trainer",
        how: "Type each word one key at a time, on the keys on the screen or on your own keyboard. A tone ends every syllable: the space bar is the first tone in zhuyin, and the numbers 1 to 5 are the tones in pinyin. When you pause, the next key is marked.",
        packs: &[],
        states: &["idle", "typing", "word-right", "word-wrong", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut s: Saved = saved
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_else(|| Saved { layout: cx.env.option("layout", Layout::default()), ..Saved::default() });
        // The word list may have changed since the last visit.
        if !s.run.ids.iter().all(|id| cx.env.words.iter().any(|w| w.id == *id)) {
            (s.run, s.item) = Default::default();
        }
        s.run.resume(cx.now);
        let mut app = App { s, speaker: Speaker::default(), finals: false, hint: false, down: None, timer: None, last: cx.now };
        if app.s.item.at > app.line(&cx.env).len() {
            app.s.item = Item::default();
        }
        if app.s.run.stage == Stage::Ask {
            app.wait(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Layout(l) => self.s.layout = l,
            Msg::Always(yes) => self.s.always = yes,
            Msg::Start => {
                let n = cx.env.option("rounds", ROUND);
                let mut words = pick::words(cx, n, |w| !w.syl.is_empty());
                let keys = |w: &Word| self.s.layout.parts(&w.w, &w.syl).iter().map(|p| p.keys.len()).sum::<usize>();
                words.sort_by_key(|w| keys(w));
                self.s.run = Run::start(words.into_iter().map(|w| w.id).collect(), cx.now);
                (self.s.stats, self.s.presses, self.s.chars) = Default::default();
                self.ask(cx);
            }
            Msg::Press(c) | Msg::Board(TypedMsg::Key(c)) => self.press(c, cx),
            Msg::Real(c) => {
                self.press(c, cx);
                self.down = Some(c);
                cx.after(130.0, Msg::Up);
            }
            Msg::Back | Msg::Board(TypedMsg::Back) => {
                if self.s.run.stage == Stage::Ask {
                    let it = &mut self.s.item;
                    if it.bad.take().is_none() {
                        it.at = it.at.saturating_sub(1);
                    }
                    cx.sfx(Sfx::Drop);
                    self.wait(cx);
                }
            }
            Msg::Board(TypedMsg::Page) => self.finals = !self.finals,
            Msg::Board(_) | Msg::Held => {}
            Msg::Hint(at) => {
                if self.s.run.stage == Stage::Ask && at == self.s.item.presses && !self.hint {
                    self.timer = None;
                    self.hint = true;
                    self.s.item.hints += 1;
                    self.turn(&cx.env.clone());
                }
            }
            Msg::Up => self.down = None,
            Msg::Say => {
                self.say(cx);
                // Otherwise Space would press this button again and not type the first tone.
                if self.s.run.stage == Stage::Ask {
                    cx.focus("typing");
                }
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => self.next(cx),
            Msg::On(n) => {
                if n == self.s.run.marks.len() {
                    self.next(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.s.run.stage {
            Stage::Idle => self.first(vx),
            Stage::Done => self.last(vx),
            _ => self.typing(vx),
        }
    }

    fn state(&self) -> &'static str {
        match (self.s.run.stage, self.s.run.told()) {
            (Stage::Idle, _) => "idle",
            (Stage::Ask, _) => "typing",
            (Stage::Told, Some(Mark::Wrong)) => "word-wrong",
            (Stage::Told, _) => "word-right",
            (Stage::Done, _) => "done",
        }
    }

    fn save(&self) -> Value {
        json!(self.s)
    }
}

impl App {
    fn first(&self, vx: &Vx) -> Node<Msg> {
        let l = self.s.layout;
        start("Words come one after another. Type each one key by key.", Msg::Start)
            .mark(vx, "鍵", "ㄐㄧㄢˋ", "key")
            .kid(choice(
                "Type in",
                vec![
                    ("Zhuyin".into(), l == Layout::Zhuyin, Msg::Layout(Layout::Zhuyin)),
                    ("Pinyin".into(), l == Layout::Pinyin, Msg::Layout(Layout::Pinyin)),
                ],
            ))
            .kid(choice(
                "Mark the next key",
                vec![("After a pause".into(), !self.s.always, Msg::Always(false)), ("Always".into(), self.s.always, Msg::Always(true))],
            ))
            .view()
    }

    fn typing(&self, vx: &Vx) -> Node<Msg> {
        let layout = self.s.layout;
        let (parts, line) = (self.parts(vx.env), self.line(vx.env));
        let en = self.word(vx.env).map(|w| w.en.clone()).unwrap_or_default();
        let it = &self.s.item;
        let told = self.s.run.stage == Stage::Told;
        let want = line.get(it.at).copied();
        let line_parts = parts.len();
        let mut k = 0;
        let row = parts.into_iter().enumerate().map(|(i, p)| {
            let end = k + p.keys.len();
            let slots = p.keys.iter().map(|c| {
                let s = span()
                    .class("kt-slot")
                    .id(format!("slot-{k}"))
                    .class_if(k < it.at, "done")
                    .class_if(k == it.at, "at")
                    .class_if(k == it.at && it.bad.is_some(), "bad")
                    .kid(keys::symbol(*c));
                k += 1;
                s
            });
            let slots: Vec<Node<Msg>> = slots.collect();
            div()
                .class("kt-part")
                .kid(span().class("cell").id(format!("ch-{i}")).class_if(end <= it.at, "inked").kid(span().class("h").text(p.w)))
                .kid(div().class("kt-slots").kids(slots))
        });
        let name = match want {
            Some(c) => format!("Typing line. Next key: {}", spoken(c)),
            None => "Typing line. The word is complete.".into(),
        };
        let size = match line_parts {
            0..=2 => "large",
            3 => "",
            _ => "small",
        };
        let typing = div().class("kt-line").class(size).zh().id("typing").attr("tabindex", "0").role("group").aria(name).kids(row);
        let body = div()
            .class("scene kt")
            .class_if(self.state() == "word-wrong", "read")
            .kid(div().class("kt-word").id("word").kid(if told { typing } else { typing.focus_here() }).kid(p(en).class("big")))
            .kid(keys::board(
                vx,
                layout,
                &Keys { finals: self.finals, hint: want.filter(|_| self.hint), down: self.down },
                self.state() == "word-wrong",
            ));
        let dock = if told { self.verdict(vx) } else { self.help(vx, want) };
        // A click beside the keys keeps the focus in here, so the real keyboard goes on working.
        screen::scene(self.s.run.strip(), body, dock).attr("tabindex", "-1").class("kt-play").on_key(move |e| Msg::from_key(layout, e))
    }

    fn help(&self, vx: &Vx, want: Option<char>) -> Node<Msg> {
        let standard = vx.width >= 560.0;
        let say = match (self.s.item.bad, want) {
            (Some(bad), Some(want)) => {
                let on = format!(", the {} key.", self.s.layout.cap(want).replace("space bar", "space"));
                p("You pressed ")
                    .class("badc")
                    .kid(keys::named(bad))
                    .text(". Next is ")
                    .kid(keys::named(want))
                    .text(if standard && self.s.layout == Layout::Zhuyin { on } else { ".".into() })
            }
            _ => self.speaker.voice(),
        };
        div()
            .class("dock kt-dock")
            .kid(div().class("say").role("status").kid(say))
            .kid(self.speaker.small("Play the word", Msg::Say).id("say"))
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = self.word(vx.env) else { return empty() };
        let it = &self.s.item;
        let right = it.miss.is_empty();
        let n = it.miss.len();
        let head = match n {
            0 => "Right".to_string(),
            1 => "1 wrong key".into(),
            n => format!("{n} wrong keys"),
        };
        // The reading is shown in the script that was typed.
        let ruby = if self.s.layout == Layout::Pinyin { Ruby::Pinyin } else { Ruby::Zhuyin };
        let toks = [Tok::new(&w.w)];
        let word = zh::line(&toks).ruby(ruby).view(vx).class("small");
        let mut v = verdict(right, head).kid(span().class("row grow").kid(word).kid(span().class("grow").text(w.en.clone())));
        for (want, got) in it.miss.iter().take(2) {
            v = v.kid(p("You pressed ").kid(keys::named(*got)).text(" for ").kid(keys::named(*want)).text("."));
        }
        v.next(if self.s.run.is_last() { "See the result" } else { "Next word" }, Msg::Next).view()
    }

    fn last(&self, _vx: &Vx) -> Node<Msg> {
        let slow = self.slow();
        let marked: Vec<char> = slow.iter().map(|s| s.0).collect();
        let mut e = end(&self.s.run, Msg::Start)
            .share(self.accuracy())
            .score(format!("{} characters per minute", self.speed()))
            .fact("accuracy", format!("{:.0}%", self.accuracy() * 100.0));
        if let Some(b) = self.s.best.get(&format!("{:?}", self.s.layout).to_lowercase()) {
            e = e.fact("your best speed", b.to_string());
        }
        let top = slow.iter().map(|s| s.1.ms / f64::from(s.1.n.max(1))).fold(1.0, f64::max);
        let rows = slow.iter().map(|(c, s)| {
            let mean = s.ms / f64::from(s.n.max(1));
            let mut value = if s.n > 0 { format!("{:.1} s", mean / 1000.0) } else { String::new() };
            if s.wrong > 0 {
                value += if s.n > 0 { ", " } else { "" };
                value += &format!("{} wrong", s.wrong);
            }
            div()
                .kid(
                    span()
                        .class("kt-name")
                        .kid(keys::symbol(*c).zh())
                        .kid(when(!c.is_alphabetic() || self.s.layout == Layout::Zhuyin, || {
                            small(format!("{} key", self.s.layout.cap(*c)).replace("bar key", "bar"))
                        })),
                )
                .kid(if s.n == 0 { span() } else { span().class("track").kid(el("i").style(format!("width:{:.0}%", mean / top * 100.0))) })
                .kid(span().class("num").text(value))
        });
        let body = if slow.is_empty() {
            p("No key was much slower than the others.").class("muted")
        } else {
            div().class("col").kid(keys::map(self.s.layout, &marked)).kid(div().class("bars").kids(rows))
        };
        e.kid(div().class("wide kt-slow").kid(h3("Slow keys")).kid(body)).view()
    }
}

ts_kit::applet!(App);
