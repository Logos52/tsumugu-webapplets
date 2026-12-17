//! Pre-test, then reveal: guess the meaning of six words you have not met, then open all the
//! answers at once. A guess is not an answer to a question the learner could know, so nothing
//! here counts as right or wrong in the learner's records.

use ts_kit::lang::compare::gloss_match;
use ts_kit::packs::{ComponentPack, PartRole};
use ts_kit::prelude::*;
use ts_kit::typed::Look;

pub const ROUND: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    #[default]
    Idle,
    /// One word after another is guessed.
    Guess,
    /// Every word has a guess or a skip. The answers are still covered.
    Ready,
    Open,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Guess {
    Pick(String),
    Type(String),
    Skip,
}

impl Guess {
    fn text(&self) -> Option<&str> {
        match self {
            Guess::Pick(s) | Guess::Type(s) => Some(s),
            Guess::Skip => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub w: String,
    /// Four meanings, one of them right.
    pub options: Vec<String>,
    pub guess: Option<Guess>,
}

/// The part of a character that points to its meaning.
#[derive(Clone, Debug, PartialEq)]
pub struct Help {
    pub c: String,
    pub part: String,
    pub en: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    step: Step,
    items: Vec<Item>,
    typing: bool,
    typed: String,
    spent: f64,
}

pub struct App {
    pub step: Step,
    pub items: Vec<Item>,
    /// The learner types guesses instead of picking them.
    pub typing: bool,
    typed: Typed,
    speaker: Speaker,
    /// Milliseconds spent on the guesses.
    spent: f64,
    shown: f64,
    /// How many words of the list the learner has not met.
    pub unmet: usize,
    helps: BTreeMap<String, Vec<Help>>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Play,
    Sound(Sound),
    Pick(usize),
    Typing(bool),
    Typed(TypedMsg),
    Keep,
    Skip,
    Open,
    Finish,
}

/// Words of the list without a status, a review date or a logged answer in any applet.
pub fn unmet<'a>(env: &'a Env, store: &Store) -> Vec<&'a Word> {
    let log = store.log();
    let mut met: BTreeSet<String> = log.iter().flat_map(|r| [r.note("word"), r.note("in")]).flatten().map(String::from).collect();
    met.extend(store.reviews().keys().filter_map(|k| review::Recall::read(k)).map(|(w, _)| w.to_string()));
    met.extend(store.words().iter().filter(|(_, n)| n.status.is_some()).map(|(w, _)| w.clone()));
    env.words.iter().filter(|w| !met.contains(&w.w)).collect()
}

/// For each character of the pack, the parts that point to its meaning.
fn helps(pack: &ComponentPack) -> BTreeMap<String, Vec<Help>> {
    let mut en: BTreeMap<&str, &str> = BTreeMap::new();
    for p in &pack.parts {
        en.insert(&p.c, &p.en);
    }
    for p in &pack.parts {
        for f in &p.forms {
            en.entry(f).or_insert(&p.en);
        }
    }
    let of = |c: &ts_kit::packs::CharInfo| {
        let mut out: Vec<Help> = Vec::new();
        for p in c.parts.iter().filter(|p| p.role == PartRole::Meaning) {
            // The notes in the pack explain the character and would give the answer away, so
            // only the meaning of the part itself is used.
            if let Some(en) = en.get(p.c.as_str())
                && out.iter().all(|h| h.part != p.c)
            {
                out.push(Help { c: c.c.clone(), part: p.c.clone(), en: en.to_string() });
            }
        }
        out
    };
    pack.chars.iter().map(|c| (c.c.clone(), of(c))).filter(|(_, h)| !h.is_empty()).collect()
}

impl App {
    /// Index of the word that is being guessed.
    pub fn at(&self) -> usize {
        self.items.iter().position(|i| i.guess.is_none()).unwrap_or(self.items.len().saturating_sub(1))
    }
    /// At most two parts. A part that means the same as the word is left out, because it
    /// would be the answer.
    pub fn help(&self, w: &Word) -> Vec<&Help> {
        let mut out: Vec<&Help> = Vec::new();
        for h in w.w.chars().filter_map(|c| self.helps.get(&c.to_string())).flatten() {
            if !pick::same_meaning(&h.en, &w.en) && out.iter().all(|o| o.part != h.part) {
                out.push(h);
            }
        }
        out.truncate(2);
        out
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = self.items.get(self.at()).and_then(|i| env.word(&i.w)) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
        }
    }
    fn show(&mut self, cx: &mut Cx<Msg>) {
        self.typed.clear();
        self.shown = cx.now;
        self.say(cx);
        if self.typing {
            cx.focus("answer");
        }
    }
    fn begin(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let mut all = unmet(&env, &cx.store);
        cx.rng.shuffle(&mut all);
        all.sort_by_key(|w| w.level);
        let mut words: Vec<&Word> = Vec::new();
        for w in all {
            if words.len() < ROUND && words.iter().all(|o| !pick::same_meaning(&o.en, &w.en)) {
                words.push(w);
            }
        }
        self.items = words
            .into_iter()
            .map(|w| {
                let wrong = pick::others(&mut cx.rng, &env, w, 3);
                let (options, _) = pick::mix(&mut cx.rng, w.en.clone(), wrong.into_iter().map(|o| o.en).collect());
                Item { w: w.w.clone(), options, guess: None }
            })
            .collect();
        self.spent = 0.0;
        if self.items.is_empty() {
            self.unmet = 0;
            self.step = Step::Idle;
            return;
        }
        self.step = Step::Guess;
        self.speaker.reset();
        self.show(cx);
    }
    fn keep(&mut self, g: Guess, cx: &mut Cx<Msg>) {
        if self.step != Step::Guess {
            return;
        }
        let env = cx.env.clone();
        let at = self.at();
        let ms = (cx.now - self.shown).max(0.0);
        self.spent += ms;
        let w = &self.items[at].w;
        // No `correct`, no kind of mistake and no skill: a guess at a word that was never
        // taught shows nothing about what the learner knows.
        let mut r = Scored::new(env.word(w).map_or(w.as_str(), |w| &w.id)).ms(ms).word(w).with("mode", "pretest");
        let by = match &g {
            Guess::Pick(_) => "pick",
            Guess::Type(_) => "type",
            Guess::Skip => "skip",
        };
        r = r.with("by", by);
        if let Some(t) = g.text() {
            r = r.with("chosen", t);
        }
        cx.result(r);
        cx.sfx(if g == Guess::Skip { Sfx::Tap } else { Sfx::Drop });
        cx.fx(Fx::Pop { at: format!("slip-{at}") });
        self.items[at].guess = Some(g);
        if self.items.iter().all(|i| i.guess.is_some()) {
            self.step = Step::Ready;
            self.typed.clear();
            self.speaker.stop(cx);
            cx.focus("open");
        } else {
            self.show(cx);
        }
    }
    /// Whether the guess is the meaning. Asked only after the answers are open.
    fn hit(&self, env: &Env, i: &Item) -> bool {
        let Some(w) = env.word(&i.w) else { return false };
        match &i.guess {
            Some(Guess::Pick(s)) => *s == w.en,
            Some(Guess::Type(s)) => gloss_match(s, &w.en),
            _ => false,
        }
    }
    fn skips(&self) -> usize {
        self.items.iter().filter(|i| i.guess == Some(Guess::Skip)).count()
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 4,
        slug: "pre-test-then-reveal",
        title: "Pre-test, then reveal",
        how: "Guess what each new word means: pick a meaning, type one, or skip. When every word has a guess or a skip, open the answers and compare. Guesses do not count in your records.",
        packs: &["components"],
        states: &["idle", "guessing", "answers-shown", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            step: Step::Idle,
            items: vec![],
            typing: false,
            typed: Typed::default(),
            speaker: Speaker::default(),
            spent: 0.0,
            shown: cx.now,
            unmet: unmet(&cx.env, &cx.store).len(),
            helps: helps(&cx.env.pack("components")?),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().all(|i| cx.env.word(&i.w).is_some_and(|w| i.options.contains(&w.en)))
            && s.items.is_empty() == (s.step == Step::Idle)
            && (s.step == Step::Guess) == s.items.iter().any(|i| i.guess.is_none())
        {
            (app.step, app.items, app.typing, app.spent) = (s.step, s.items, s.typing, s.spent);
            app.typed.update(TypedMsg::Text(s.typed));
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => self.begin(cx),
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Pick(n) => {
                let at = self.at();
                if let Some(s) = self.items.get(at).and_then(|i| i.options.get(n)).cloned() {
                    self.keep(Guess::Pick(s), cx);
                }
            }
            Msg::Typing(yes) => {
                self.typing = yes;
                cx.focus(if yes { "answer" } else { "opt-0" });
            }
            Msg::Typed(m) => self.typed.update(m),
            Msg::Keep if !self.typed.is_empty() => self.keep(Guess::Type(self.typed.text.trim().to_string()), cx),
            Msg::Keep => {}
            Msg::Skip => self.keep(Guess::Skip, cx),
            Msg::Open if self.step == Step::Ready => {
                self.step = Step::Open;
                cx.sfx(Sfx::Whoosh);
                cx.buzz(12);
                cx.focus("next");
            }
            Msg::Finish if self.step == Step::Open => {
                self.step = Step::Done;
                self.unmet = unmet(&cx.env, &cx.store).len();
                let same = self.items.iter().filter(|i| self.hit(&cx.env, i)).count();
                cx.complete(json!({
                    "items": self.items.len(),
                    "guessed": self.items.len() - self.skips(),
                    "skipped": self.skips(),
                    "sameAsMeaning": same,
                    "durationMs": self.spent.round(),
                }));
                cx.sfx(Sfx::Level);
            }
            Msg::Open | Msg::Finish => {}
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.step {
            Step::Idle if self.unmet == 0 => none_left(vx),
            Step::Idle => start("Guess what new words mean before you learn them. Then open all the answers and compare.", Msg::Start)
                .mark(vx, "猜", "ㄘㄞ", "guess")
                .kid(p(format!("{} of the {} words in your list are new to you.", self.unmet, vx.env.words.len())).class("muted"))
                .view(),
            Step::Guess => self.guess(vx),
            Step::Ready | Step::Open => self.answers(vx),
            Step::Done => self.done(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.step {
            Step::Idle => "idle",
            Step::Guess | Step::Ready => "guessing",
            Step::Open => "answers-shown",
            Step::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { step: self.step, items: self.items.clone(), typing: self.typing, typed: self.typed.text.clone(), spent: self.spent })
    }

    fn store_changed(&mut self, cx: &mut Cx<Msg>) {
        self.unmet = unmet(&cx.env, &cx.store).len();
    }
}

fn none_left(vx: &Vx) -> Node<Msg> {
    let syl = zh::syl(vx.env, "猜");
    div()
        .class("start")
        .kid(div().class("mark-cell").kid(zh::cells("猜", &syl, vx.ruby)).kid(span().class("muted").text("guess")))
        .kid(h2("No new words are left"))
        .kid(p("You have met every word in your list, so there is nothing to guess here. Practise the words in another applet. Words that are added to your list appear here.").class("lead"))
}

impl App {
    /// One slip for each word: empty, with a guess, or skipped. It says nothing about right
    /// or wrong.
    fn strip(&self) -> Node<Msg> {
        let (n, given) = (self.items.len(), self.items.iter().filter(|i| i.guess.is_some()).count());
        let at = if self.step == Step::Guess { self.at() } else { n };
        let count = if given < n { format!("{} of {n}", at + 1) } else { format!("{n} of {n}") };
        div()
            .class("strip")
            .kid(span().class("count").text(count))
            .kid(span().class("marks slips").role("img").aria(format!("{given} of {n} words have a guess or a skip")).kids(
                self.items.iter().enumerate().map(|(i, it)| {
                    let kind = match it.guess {
                        Some(Guess::Skip) => "skip",
                        Some(_) => "given",
                        None => "",
                    };
                    el("i").id(format!("slip-{i}")).class(kind).class_if(i == at, "at")
                }),
            ))
            .kid(span().class("count"))
    }

    fn guess(&self, vx: &Vx) -> Node<Msg> {
        let item = &self.items[self.at()];
        let Some(w) = vx.env.word(&item.w) else { return empty() };
        let word = div()
            .class("row mid")
            .kid(zh::cells(&w.w, &w.syl, vx.ruby).class("large"))
            .kid(self.speaker.small("Play the word", Msg::Play).id("speaker").hotkey(" "));
        let help = self.help(w);
        let help = when(!help.is_empty(), || {
            div().class("parts").kids(help.into_iter().map(|h| {
                p("The part ")
                    .kid(span().zh().class("part").text(h.part.clone()))
                    .text(" in ")
                    .kid(span().zh().text(h.c.clone()))
                    .text(format!(" means: {}", h.en))
            }))
        });
        let ask = "What do you think this word means?";
        let way = if self.typing {
            self.typed.view(vx, Look::new("Your guess in English"), Msg::Typed)
        } else {
            let mut o = options(ask, Msg::Pick);
            for s in &item.options {
                o = o.words(s.clone());
            }
            o.view()
        };
        let body =
            div().class("scene word").key(item.w.clone()).kid(h2(ask).class("ask")).kid(word).kid(self.speaker.voice()).kid(help).kid(way);
        let other = if self.typing { "Pick from four" } else { "Type a guess" };
        let mut buttons = vec![
            btn(other).class("btn").id("way").hotkey("t").on_click(Msg::Typing(!self.typing)),
            btn("Skip").aria("Skip this word").class("btn").id("skip").hotkey("s").on_click(Msg::Skip),
        ];
        if self.typing {
            buttons.push(btn("Keep this guess").class("go").id("keep").hotkey("Enter").disabled(self.typed.is_empty()).on_click(Msg::Keep));
        }
        screen::scene(self.strip(), body, dock("The answers open after the last word.", buttons))
    }

    /// The same list before and after the answers open, so that only the covers move.
    fn answers(&self, vx: &Vx) -> Node<Msg> {
        let open = self.step == Step::Open;
        let rows = self.items.iter().enumerate().map(|(n, i)| {
            let toks = [Tok::new(&i.w)];
            let line = if open { zh::line(&toks) } else { zh::line(&toks).no_gloss() };
            let guess = match i.guess.as_ref().and_then(Guess::text) {
                Some(s) => span().class("said").text(s.to_string()),
                None => span().class("said muted").text("skipped"),
            };
            let meaning = match vx.env.word(&i.w) {
                Some(w) if open => span().class("flap open").style(format!("--i:{n}")).text(w.en.clone()),
                _ => span().class("flap").kid(span().class("sr").text("covered")),
            };
            li().id(format!("row-{n}"))
                .class("pre")
                .kid(line.view(vx))
                .kid(
                    div()
                        .class("cell-of")
                        .kid(small("Your guess").kid(when(open && self.hit(vx.env, i), || strong(", right").class("okc"))))
                        .kid(guess),
                )
                .kid(div().class("cell-of").kid(small("Meaning")).kid(meaning))
        });
        let head = if open { "Your guesses and the meanings" } else { "Every word has a guess or a skip" };
        let body = div().class("scene").kid(h2(head).class("ask")).kid(ul().class("wide").kids(rows));
        let dock = if open {
            dock(
                "Compare each guess with the meaning. Tap a word to hear it.",
                vec![btn("Finish").class("go").id("next").hotkey("Enter").focus_here().on_click(Msg::Finish)],
            )
        } else {
            dock("", vec![btn("Open the answers").class("go").id("open").hotkey("Enter").focus_here().on_click(Msg::Open)])
        };
        screen::scene(self.strip(), body, dock)
    }

    fn done(&self, vx: &Vx) -> Node<Msg> {
        let same = self.items.iter().filter(|i| self.hit(vx.env, i)).count();
        let n = self.items.len();
        let fact = |k: &'static str, v: String| div().kid(el("dt").text(k)).kid(el("dd").text(v));
        let learn: Vec<&Item> = self.items.iter().filter(|i| !self.hit(vx.env, i)).collect();
        let more = if self.unmet == 0 {
            p("No new words are left in your list.").class("muted")
        } else {
            btn("Guess more new words").class("go").id("again").hotkey("Enter").focus_here().on_click(Msg::Start)
        };
        div()
            .class("end")
            .kid(h2(if n == 1 { "You met 1 new word".to_string() } else { format!("You met {n} new words") }).class("score").id("ts-score").attr("tabindex", "-1"))
            .kid(
                el("dl")
                    .class("facts")
                    .kid(fact("guessed right", same.to_string()))
                    .kid(fact("other guesses", (n - same - self.skips()).to_string()))
                    .kid(fact("skipped", self.skips().to_string()))
                    .kid(fact("time", screen::clock(self.spent))),
            )
            .kid(p("Trying to guess a meaning helps you remember it later, also when the guess was wrong. These guesses do not count as mistakes.").class("lead"))
            .kid(when(!learn.is_empty(), || {
                div().class("wide").kid(h3("Words to learn now")).kid(
                    ul().class("list").kids(
                        learn.iter().map(|i| li().kid(screen::word_row(vx, &i.w, vx.env.word(&i.w).map_or("", |w| &w.en)))),
                    ),
                )
            }))
            .kid(more)
    }
}

ts_kit::applet!(App);
