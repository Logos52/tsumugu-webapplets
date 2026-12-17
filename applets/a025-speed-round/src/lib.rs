//! Speed round: sixty seconds of words. The score is accuracy times items answered, so a
//! guess that is wrong adds nothing.

pub mod question;

use question::{Choice, Item, Kind, ask, deck};
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::prelude::*;

/// Length of a round and of the countdown before it, in milliseconds.
pub const ROUND_MS: f64 = 60_000.0;
pub const COUNTDOWN_MS: f64 = 3_000.0;
/// How long the result of an answer stays: short when right, long enough to read when wrong.
const AFTER_RIGHT: f64 = 280.0;
const AFTER_WRONG: f64 = 1_500.0;
/// A word that was wrong comes back after this many others.
const AGAIN_AFTER: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Idle,
    Countdown,
    Running,
    TimeUp,
    Results,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    early: bool,
    phase: Phase,
    left: f64,
    run: Run,
    item: Item,
    deck: Vec<String>,
    best: usize,
    before: usize,
}

impl Default for Saved {
    fn default() -> Self {
        let (run, item) = (Run::default(), Item::default());
        Saved { early: true, phase: Phase::Idle, left: 0.0, run, item, deck: vec![], best: 0, before: 0 }
    }
}

pub struct App {
    /// Early level: no questions about tones.
    pub early: bool,
    pub phase: Phase,
    pub run: Run,
    pub item: Item,
    /// Words still to come.
    deck: Vec<String>,
    /// Milliseconds left in the round. Above zero on the start screen when a round was interrupted.
    pub left: f64,
    /// When the countdown ends, when the round ends, and when the result of an answer goes away.
    go: f64,
    end: f64,
    hold: f64,
    /// The number of the countdown that was heard last.
    beat: f64,
    /// The best score so far, and the best before this round.
    best: usize,
    before: usize,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Early(bool),
    Start,
    GoOn,
    Clock,
    Pick(usize),
    Results,
}

impl App {
    pub fn answered(&self) -> usize {
        self.run.marks.len()
    }
    /// Share of right answers, 0 to 1.
    pub fn accuracy(&self) -> f64 {
        self.run.count(Mark::Right) as f64 / self.answered().max(1) as f64
    }
    /// Accuracy times items answered.
    pub fn score(&self) -> usize {
        (self.accuracy() * self.answered() as f64).round() as usize
    }

    fn count_down(&mut self, cx: &mut Cx<Msg>) {
        self.phase = Phase::Countdown;
        self.go = cx.now + COUNTDOWN_MS;
        self.beat = 3.0;
        cx.sfx(Sfx::Tick);
        // Frames stop while the page is hidden; this still ends the round in time.
        cx.after(COUNTDOWN_MS + self.left, Msg::Clock);
    }
    fn next(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if self.deck.is_empty() {
            self.deck = deck(cx, self.early);
        }
        // Not the same word twice in a row, when there is another one.
        if self.deck.len() > 1 && self.run.ids.last() == self.deck.first() {
            self.deck.swap(0, 1);
        }
        let id = self.deck.remove(0);
        if let Some(w) = env.words.iter().find(|w| w.id == id) {
            self.item = ask(&mut cx.rng, &env, w, self.early);
        }
        self.run.ids.push(id);
        self.run.next(cx, json!({}));
    }
    /// Moves everything on that depends on the time.
    fn clock(&mut self, cx: &mut Cx<Msg>) {
        let seconds = |ms: f64| (ms / 1000.0).ceil();
        if self.phase == Phase::Countdown {
            let beat = seconds(self.go - cx.now);
            if beat < self.beat && beat > 0.0 {
                self.beat = beat;
                cx.sfx(Sfx::Tick);
            }
            if cx.now >= self.go {
                self.phase = Phase::Running;
                self.end = self.go + self.left;
                cx.sfx(Sfx::Whoosh);
                if self.item.options.is_empty() {
                    self.next(cx);
                } else {
                    self.run.resume(cx.now);
                    self.hold = cx.now;
                }
            }
        }
        if self.phase != Phase::Running {
            return;
        }
        let before = self.left;
        self.left = (self.end - cx.now).clamp(0.0, ROUND_MS).round();
        if cx.now >= self.end {
            return self.time_up(cx);
        }
        if seconds(self.left) < seconds(before) && self.left < 5_000.0 {
            cx.sfx(Sfx::Tick);
        }
        if self.run.stage == Stage::Told && cx.now >= self.hold {
            self.next(cx);
        }
    }
    fn time_up(&mut self, cx: &mut Cx<Msg>) {
        self.phase = Phase::TimeUp;
        self.left = 0.0;
        // The question that was open when the time ended does not count.
        self.run.ids.truncate(self.run.marks.len());
        self.run.spent = ROUND_MS;
        self.item = Item::default();
        self.deck.clear();
        self.before = self.best;
        self.best = self.best.max(self.score());
        let sum = json!({ "score": self.score(), "accuracy": self.accuracy(), "answered": self.answered(), "early": self.early });
        self.run.next(cx, sum);
        cx.focus("see");
    }
    fn pick(&mut self, i: usize, cx: &mut Cx<Msg>) {
        self.clock(cx);
        if self.phase != Phase::Running || self.run.stage != Stage::Ask {
            return;
        }
        self.item.chosen = Some(i);
        let (right, at) = (self.item.right(), format!("opt-{i}"));
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &at);
        let item = &self.item;
        let (Some(w), Some(c)) = (item.word(), item.options.get(i)) else { return };
        let (skill, error, chosen, expected) = match item.kind {
            Kind::Characters => (Skill::Recognise, ErrorType::Form, &c.w, &w.w),
            Kind::Meaning => (Skill::Recognise, ErrorType::Meaning, &c.en, &w.en),
            Kind::Tone => (Skill::Tone, ErrorType::Tone, &c.zy, &w.zy),
        };
        let mut r = Scored::new(self.run.id()).right(right).ms(ms).word(&w.w).skill(skill).with("mode", json!(item.kind));
        if right {
            cx.fx(Fx::Pop { at: "score".into() });
        } else {
            r = r.error(error).with("chosen", chosen.as_str()).with("expected", expected.as_str());
            cx.fx(Fx::Shake { at: "accuracy".into() });
            let again = self.run.id().to_string();
            self.deck.retain(|id| *id != again);
            self.deck.insert(AGAIN_AFTER.min(self.deck.len()), again);
        }
        cx.result(r);
        let score = self.score();
        cx.announce(if right { format!("Right. Score {score}.") } else { format!("Wrong. Option {} was right.", self.item.answer + 1) });
        self.hold = cx.now + if right { AFTER_RIGHT } else { AFTER_WRONG };
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 25,
        slug: "speed-round",
        title: "Speed round",
        how: "You have 60 seconds. Pick the right one of four options as often as you can. Your score is accuracy times items answered, so a wrong answer adds nothing and takes time.",
        packs: &[],
        states: &["idle", "countdown", "running", "time-up", "results", "error"],
        note: "Use it for words that you already know. A clock does not help with new words.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut s = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()).unwrap_or_default();
        let known = |id: &String| cx.env.words.iter().any(|w| w.id == *id);
        if !s.run.ids.iter().chain(&s.deck).all(known) || (s.item.chosen.unwrap_or(0).max(s.item.answer) >= s.item.options.len().max(1)) {
            s = Saved { early: s.early, best: s.best, ..Saved::default() };
        }
        // Nobody is ready for a clock that is already running, so an interrupted round waits
        // on the start screen.
        if matches!(s.phase, Phase::Countdown | Phase::Running) {
            s.phase = Phase::Idle;
        }
        s.run.resume(cx.now);
        let Saved { early, phase, left, run, item, deck, best, before } = s;
        Ok(App { early, phase, run, item, deck, left, go: 0.0, end: 0.0, hold: 0.0, beat: 0.0, best, before })
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Early(yes) => self.early = yes,
            Msg::Start => {
                self.run = Run::default();
                self.item = Item::default();
                self.deck = deck(cx, self.early);
                self.left = ROUND_MS;
                self.count_down(cx);
            }
            Msg::GoOn => self.count_down(cx),
            Msg::Clock => self.clock(cx),
            Msg::Pick(i) => self.pick(i, cx),
            Msg::Results => self.phase = Phase::Results,
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.phase {
            Phase::Idle => self.first(vx),
            Phase::Countdown => self.countdown(vx),
            Phase::Running => self.question(vx),
            Phase::TimeUp => self.time_is_up(),
            Phase::Results => self.results(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.phase {
            Phase::Idle => "idle",
            Phase::Countdown => "countdown",
            Phase::Running => "running",
            Phase::TimeUp => "time-up",
            Phase::Results => "results",
        }
    }

    fn save(&self) -> Value {
        // A countdown or a running round comes back as an interrupted one.
        let phase = if matches!(self.phase, Phase::Countdown | Phase::Running) { Phase::Idle } else { self.phase };
        json!(Saved {
            early: self.early,
            phase,
            left: self.left,
            run: self.run.clone(),
            item: self.item.clone(),
            deck: self.deck.clone(),
            best: self.best,
            before: self.before,
        })
    }

    fn animating(&self) -> bool {
        matches!(self.phase, Phase::Countdown | Phase::Running)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.clock(cx);
    }
}

impl App {
    fn level(&self) -> Node<Msg> {
        choice(
            "Early level",
            vec![("On: no tone questions".into(), self.early, Msg::Early(true)), ("Off: tones too".into(), !self.early, Msg::Early(false))],
        )
    }

    fn first(&self, vx: &Vx) -> Node<Msg> {
        if self.left > 0.0 {
            let lead = format!("Your round stopped with {} seconds left and a score of {}.", (self.left / 1000.0).ceil(), self.score());
            return start(lead, Msg::GoOn)
                .mark(vx, "快", "ㄎㄨㄞˋ", "fast")
                .kid(btn("Start a new round").class("btn").id("new").on_click(Msg::Start))
                .label("Go on")
                .view();
        }
        let s = start("Answer as many words as you can in 60 seconds. The score is your accuracy × the items you answered.", Msg::Start);
        s.mark(vx, "快", "ㄎㄨㄞˋ", "fast").kid(self.level()).view()
    }

    fn countdown(&self, vx: &Vx) -> Node<Msg> {
        let n = ((self.go - vx.now) / 1000.0).ceil().clamp(1.0, 3.0) as usize;
        let (c, zy, en) = [("一", "ㄧ", "one"), ("二", "ㄦˋ", "two"), ("三", "ㄙㄢ", "three")][n - 1];
        div()
            .class("scene")
            .kid(h2("Get ready").class("ask"))
            .kid(
                div()
                    .class("mark-cell count-down")
                    .key(en)
                    .role("timer")
                    .kid(zh::cells(c, &parse_zhuyin(zy).unwrap_or_default(), vx.ruby).class("large"))
                    .kid(span().class("muted").text(en)),
            )
            .kid(p("A wrong answer adds nothing to the score and takes longer.").class("muted"))
    }

    /// A mark for each of the last answers, like a teacher's marks beside a list of words.
    fn marks(&self, last: usize) -> Node<Msg> {
        let n = self.run.marks.len();
        div().class("marks tally").hidden_from_readers().kids(
            self.run
                .marks
                .iter()
                .enumerate()
                .skip(n.saturating_sub(last))
                .map(|(i, m)| el("i").key(i.to_string()).class(if *m == Mark::Right { "right" } else { "wrong" })),
        )
    }

    /// The score and how it comes about. It stands here during the whole round, because the
    /// accuracy matters as much as the clock.
    fn sum(&self) -> Node<Msg> {
        let percent = if self.answered() == 0 { "–".to_string() } else { format!("{:.0} %", self.accuracy() * 100.0) };
        let part = |id: &'static str, n: String, name: &'static str| {
            span().class("part").kid(span().class("n").id(id).text(n)).kid(text(" ")).kid(span().class("name").text(name))
        };
        div()
            .class("sum")
            .kid(part("score", self.score().to_string(), "score"))
            .kid(span().class("op").text(" = "))
            .kid(part("accuracy", percent, "accuracy"))
            .kid(span().class("op").text(" × "))
            .kid(part("answered", self.answered().to_string(), "answered"))
    }

    fn question(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = self.item.word() else { return empty() };
        let told = self.run.stage == Stage::Told;
        let left = (self.end - vx.now).clamp(0.0, ROUND_MS);
        let seconds = (left / 1000.0).ceil();
        let strip = div()
            .class("strip")
            .kid(span().class("bar-time").hidden_from_readers().kid(el("i").style(format!("transform:scaleX({:.4})", left / ROUND_MS))))
            .kid(
                span()
                    .class("left")
                    .class_if(left < 10_000.0, "late")
                    .role("timer")
                    .aria(format!("{seconds} s left"))
                    .text(format!("{seconds} s")),
            );
        let syl = |c: &Choice| parse_zhuyin(&c.zy).unwrap_or_default();
        let ruby = vx.ruby.always();
        let (ask, shown) = match self.item.kind {
            Kind::Characters => ("Which word means this?", p(w.en.clone()).class("means")),
            Kind::Meaning => ("What does it mean?", word_cells(w, &syl(w), vx.ruby)),
            Kind::Tone => {
                let reading = if told { ruby } else { Ruby::None };
                let n = div().class("tone-word").kid(word_cells(w, &syl(w), reading)).kid(p(w.en.clone()).class("muted"));
                (if w.w.chars().count() == 1 { "Which tone is right?" } else { "Which tones are right?" }, n)
            }
        };
        let mut list = options(ask, Msg::Pick).chosen(self.item.chosen);
        for (i, c) in self.item.options.iter().enumerate() {
            // After a wrong answer the learner sees what both words are.
            let full = told && !self.item.right() && (i == self.item.answer || self.item.chosen == Some(i));
            let en = || when(full, || small(c.en.clone()));
            list = match self.item.kind {
                Kind::Characters => {
                    let name = if full { format!("{}, {}", c.w, c.en) } else { c.w.clone() };
                    list.add(name, span().class("col").kid(zh::chars(&c.w, &syl(c), vx.ruby).zh()).kid(en()))
                }
                Kind::Meaning => {
                    let name = if full { format!("{}, {}", c.en, c.w) } else { c.en.clone() };
                    let zh = when(full, || span().class("also").zh().text(c.w.clone()));
                    list.add(name, span().class("col").kid(span().text(c.en.clone())).kid(zh))
                }
                Kind::Tone => {
                    let one = |s: &Syl| if ruby == Ruby::Pinyin { s.pinyin() } else { s.zhuyin() };
                    let r = syl(c).iter().map(one).collect::<Vec<_>>().join(" ");
                    list.add(r, reading(&syl(c), ruby))
                }
            };
        }
        if told {
            list = list.reveal(&[self.item.answer]);
        }
        let body = div()
            .class("scene")
            .kid(h2(ask).class("ask"))
            .kid(div().class("card-in").key(self.run.ids.len().to_string()).kid(shown))
            .kid(list.view());
        let dock = div().class("dock").kid(self.sum()).kid(self.marks(MARKS));
        screen::scene(strip, body, dock)
    }

    fn time_is_up(&self) -> Node<Msg> {
        let body = div().class("scene ended").kid(h2("Time is up").class("score")).kid(self.sum()).kid(self.marks(usize::MAX));
        let see = btn("See the result").class("go").id("see").hotkey("Enter").focus_here().on_click(Msg::Results);
        screen::scene(div(), body, dock("", vec![see]))
    }

    fn results(&self, vx: &Vx) -> Node<Msg> {
        let missed = self.run.missed();
        let words = missed.iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == *id));
        let note = match (self.score(), self.before) {
            (0, _) => "Try again and take your time with each word.".to_string(),
            (s, b) if s > b && b > 0 => format!("This is your best score. Before it was {b}."),
            (s, b) if s < b => format!("Your best score is {b}."),
            _ => "This is your best score so far.".to_string(),
        };
        end(&self.run, Msg::Start)
            .score(format!("Score {}", self.score()))
            .share(self.accuracy() as f32)
            .kid(p(format!("{:.0} % accuracy × {} answered", self.accuracy() * 100.0, self.answered())).class("big"))
            .kid(p(note).class("muted"))
            .review("Look at these again", words.take(8).map(|w| screen::word_row(vx, &w.w, &w.en)).collect())
            .kid(self.level())
            .label("Play another round")
            .view()
    }
}

/// How many of the latest marks fit beside the score.
const MARKS: usize = 14;

/// A reading on one line. The zhuyin tone marks are larger than in running text, because the
/// options differ in nothing else.
fn reading(r: &[Syl], ruby: Ruby) -> Node<Msg> {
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

fn word_cells(w: &Choice, syl: &[Syl], ruby: Ruby) -> Node<Msg> {
    zh::cells(&w.w, syl, ruby).style(format!("--n:{}", w.w.chars().count()))
}

ts_kit::applet!(App);
