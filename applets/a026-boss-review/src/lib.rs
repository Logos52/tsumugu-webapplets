//! Boss review: one mixed round of the reviews that are due. Every right answer takes a cell
//! from a large character.

pub mod ask;
pub mod boss;
pub mod set;

use ask::{Answer, Question};
use set::{FEW, Plan, Schedule, can_ask, noun, subject};
use ts_kit::lang::script::is_han;
use ts_kit::packs::ClassifierPack;
use ts_kit::prelude::*;

/// Questions in a level, unless the host page says otherwise with `options.items`.
const ITEMS: usize = 9;

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    level: usize,
    run: Run,
    q: Question,
    boss: String,
    order: Vec<usize>,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { level: 1, run: Run::default(), q: Question::default(), boss: String::new(), order: vec![] }
    }
}

pub struct App {
    /// Goes up when the boss has no cells left.
    pub level: usize,
    /// The ids are review keys, such as `"桌子|tone"`.
    pub run: Run,
    pub q: Question,
    pub boss: String,
    /// The order in which the cells go. There is one for each question of the level.
    pub order: Vec<usize>,
    pub pack: ClassifierPack,
    pub speaker: Speaker,
    items: usize,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// A level with nothing but what is due, even when that is little.
    OnlyDue,
    Pick(usize),
    Play,
    Sound(Sound),
    Next,
    Home,
}

impl App {
    /// The question on the screen: the word and what is asked about it.
    pub fn now(&self, env: &Env, store: &Store) -> Option<(Word, Recall)> {
        let (id, what) = Recall::read(self.run.id())?;
        Some((subject(env, store, id)?, what))
    }
    pub fn schedule(&self, env: &Env, store: &Store, now: f64) -> Schedule {
        Schedule::read(env, store, &self.pack, now)
    }
    /// The level that the start button begins.
    pub fn plan(&self, env: &Env, s: &Schedule) -> Plan {
        if s.due() < FEW.min(self.items) { s.filled(env, &self.pack, self.items) } else { s.only_due(self.items) }
    }
    /// Cells that are gone. A question comes again only after a miss, so none counts twice.
    pub fn lost(&self) -> usize {
        self.run.count(Mark::Right)
    }
    pub fn cleared(&self) -> bool {
        self.lost() == self.order.len()
    }
    /// True when this question was missed before in this level.
    fn second_try(&self) -> bool {
        let at = self.run.at();
        self.run.ids[..at.min(self.run.ids.len())].contains(&self.run.ids[at])
    }

    fn begin(&mut self, plan: Plan, cx: &mut Cx<Msg>) {
        if plan.keys.is_empty() {
            return;
        }
        let mut keys = plan.keys;
        set::mix(&mut cx.rng, &mut keys);
        let env = cx.env.clone();
        let words: Vec<String> = keys.iter().filter_map(|k| subject(&env, &cx.store, Recall::read(k)?.0)).map(|w| w.w).collect();
        self.boss = boss::of_level(&env, self.level, &words);
        self.order = (0..keys.len()).collect();
        cx.rng.shuffle(&mut self.order);
        self.run = Run::start(keys, cx.now);
        self.ask(cx);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        self.speaker.reset();
        if let Some((w, what)) = self.now(&env, &cx.store) {
            self.q = Question::new(&mut cx.rng, &env, &self.pack, &w, what);
        }
        cx.focus("ask");
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some((w, _)) = self.now(&env, &cx.store) else { return };
        let clip = env.word(&w.w).filter(|x| x.syl == w.syl).map_or_else(|| env.clip(&[Tok::new(&w.w)]), |x| env.clip_word(x));
        self.speaker.play(cx, Play::one(clip), Msg::Sound);
    }
    fn judge(&mut self, i: usize, cx: &mut Cx<Msg>) {
        let Some((w, what)) = self.now(&cx.env, &cx.store) else { return };
        if self.run.stage != Stage::Ask || i >= self.q.answers.len() {
            return;
        }
        self.q.chosen = Some(i);
        let right = self.q.is_right();
        let again = self.second_try();
        let id = Recall::read(self.run.id()).map(|x| x.0.to_string()).unwrap_or_default();
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
        let card = review::rate(cx, &id, what, if right { Rating::Good } else { Rating::Again });
        let shown = |a: &Answer| match what {
            Recall::Meaning => a.en.clone(),
            Recall::Sound | Recall::Tone => a.zy.clone(),
            _ => a.w.clone(),
        };
        let (chosen, expected) = (shown(&self.q.answers[i]), shown(&self.q.answers[self.q.right]));
        let mut s = Scored::new(what.key(&id)).right(right).ms(ms).word(&w.w).skill(what.skill());
        s = s.with("mode", what.name()).with("chosen", chosen).with("expected", expected).with("again", again).with("due", card.due);
        if !right {
            s = s.error(match what {
                Recall::Meaning => Some(ErrorType::Meaning),
                Recall::Form => Some(ErrorType::Form),
                Recall::Sound => Some(ErrorType::Syllable),
                Recall::Tone => Some(ErrorType::Tone),
                _ => None,
            });
            if !again {
                self.run.again(self.run.ids.len());
            }
        }
        cx.result(s);
        self.say(cx);
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 26,
        slug: "boss-review",
        title: "Boss review",
        how: "Answer questions about characters, tones and measure words that are due for review. Every right answer takes one cell from the large character, the boss. A question you miss comes once more at the end.",
        packs: &["classifiers"],
        states: &["idle", "reviewing", "feedback", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let pack: ClassifierPack = cx.env.pack("classifiers")?;
        let mut app = App {
            level: 1,
            run: Run::default(),
            q: Question::default(),
            boss: String::new(),
            order: vec![],
            pack,
            speaker: Speaker::default(),
            items: cx.env.option("items", ITEMS).clamp(3, 16),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.level = s.level.max(1);
            let known = |k: &String| {
                let Some((id, what)) = Recall::read(k) else { return false };
                subject(&cx.env, &cx.store, id).is_some_and(|w| can_ask(&app.pack, &w, what))
            };
            if s.run.ids.iter().all(known) && s.q.right < s.q.answers.len().max(1) {
                (app.run, app.q, app.boss, app.order) = (s.run, s.q, s.boss, s.order);
                app.run.resume(cx.now);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start | Msg::OnlyDue => {
                let env = cx.env.clone();
                let s = self.schedule(&env, &cx.store, cx.now);
                let plan = if matches!(msg, Msg::OnlyDue) { s.only_due(self.items) } else { self.plan(&env, &s) };
                self.begin(plan, cx);
            }
            Msg::Pick(i) => self.judge(i, cx),
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                if self.run.stage != Stage::Told {
                    return;
                }
                self.speaker.stop(cx);
                let (level, cells, left) = (self.level, self.order.len(), self.order.len() - self.lost());
                if self.run.next(cx, json!({ "level": level, "cells": cells, "cellsLeft": left, "cleared": left == 0 })) {
                    self.level += usize::from(left == 0);
                } else {
                    self.ask(cx);
                }
            }
            Msg::Home => self.run = Run::default(),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => self.first(vx),
            Stage::Done => self.last(vx),
            _ => self.round(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "reviewing",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { level: self.level, run: self.run.clone(), q: self.q.clone(), boss: self.boss.clone(), order: self.order.clone() })
    }
}

fn many(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// What the level is made of, in words. The learner is told when a question is not due.
fn explain(s: &Schedule, plan: &Plan, now: f64) -> Vec<String> {
    let (n, has) = (plan.keys.len(), plan.contents());
    if plan.older + plan.new == 0 {
        let is = if s.due() == 1 { "is" } else { "are" };
        let first = format!("{} {is} due.", many(s.due(), "review"));
        return if s.due() > n {
            vec![first, format!("This level has {n} of them: {has}.")]
        } else {
            vec![first, format!("You get {has}.")]
        };
    }
    if s.is_empty() {
        let after = "After you answer them, each has a date for its next review.";
        return vec!["You have no reviews yet.".into(), format!("This first level has {n} easy questions: {has}. {after}")];
    }
    let first = match (s.due(), s.next) {
        (0, Some(t)) => format!("Nothing is due now. The next review is due in {}.", review::Scheduler::due_label(t - now)),
        (0, None) => "Nothing is due now.".into(),
        (1, _) => "Only 1 review is due.".into(),
        (d, _) => format!("Only {d} reviews are due."),
    };
    let all = many(n, "question");
    if plan.older == n {
        return vec![first, format!("This level has {all} that you practised longest ago.")];
    }
    let from = [(plan.due, "due"), (plan.older, "you practised longest ago"), (plan.new, "new and easy")];
    let from: Vec<String> = from.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
    vec![first, format!("This level has {all}: {}.", set::list(&from))]
}

impl App {
    fn first(&self, vx: &Vx) -> Node<Msg> {
        let s = self.schedule(vx.env, vx.store, vx.now);
        let plan = self.plan(vx.env, &s);
        let words: Vec<String> = plan.keys.iter().filter_map(|k| subject(vx.env, vx.store, Recall::read(k)?.0)).map(|w| w.w).collect();
        let c = boss::of_level(vx.env, self.level, &words);
        let order: Vec<usize> = (0..plan.keys.len()).collect();
        let scene =
            div().class("meet").kid(h2(format!("Level {}", self.level))).kid(boss::view(vx, &c, &order, 0, false)).kid(name(vx, &c));
        let mut lines = explain(&s, &plan, vx.now).into_iter();
        let mut page = start("Every right answer takes one cell from the boss. Clear all its cells to finish the level.", Msg::Start)
            .scene(scene)
            .kid(div().class("tells wide").id("count").kid(p(lines.next().unwrap_or_default()).class("strong")).kids(lines.map(p)).kid(
                when(s.elsewhere > 0, || {
                    p(format!("{} of other kinds, such as handwriting, are not part of it.", many(s.elsewhere, "due review")))
                        .class("muted")
                }),
            ));
        if plan.due > 0 && plan.older + plan.new > 0 {
            page = page.kid(btn(format!("Ask only the {} due", plan.due)).class("quiet").id("only-due").on_click(Msg::OnlyDue));
        }
        page.view()
    }

    fn round(&self, vx: &Vx) -> Node<Msg> {
        let Some((w, what)) = self.now(vx.env, vx.store) else { return empty() };
        let told = self.run.stage == Stage::Told;
        let (n, lost) = (self.order.len(), self.lost());
        let struck = told && self.q.is_right();
        let head = div().class("head-row").kid(boss::view(vx, &self.boss, &self.order, lost, struck)).kid(
            div()
                .class("who")
                .kid(strong(format!("Level {}", self.level)))
                .kid(name(vx, &self.boss))
                .kid(small(format!("{} of {n} cells left", n - lost))),
        );
        let ask = match what {
            Recall::Sound => "How does it sound?",
            Recall::Form => "Which word means this?",
            Recall::Tone => "Which tones are right?",
            Recall::Measure => "Which measure word fits?",
            _ => "What does it mean?",
        };
        let body = div()
            .class("scene top")
            .kid(head)
            .kid(h2(ask).class("ask").id("ask").attr("tabindex", "-1"))
            .kid(self.prompt(vx, &w, what, told))
            .kid(self.answers(vx, ask, what, told));
        screen::scene(self.run.strip(), body, if told { self.verdict(vx, &w, what) } else { empty() })
    }

    /// What is given. Once the question is answered, the word is shown with all there is to
    /// know about it.
    fn prompt(&self, vx: &Vx, w: &Word, what: Recall, told: bool) -> Node<Msg> {
        let measure = what == Recall::Measure;
        let signs = w.w.chars().count().max(1) + usize::from(measure);
        let ruby = match what {
            _ if told => vx.ruby.always(),
            Recall::Measure => vx.ruby,
            _ => Ruby::None,
        };
        let room = (vx.width - 40.0).min(420.0);
        let cell = (room / (signs as f32 * 1.47)).clamp(30.0, if vx.width < 360.0 { 50.0 } else { 64.0 });
        let word = || match what {
            Recall::Measure => {
                let best = &self.q.answers[self.q.right];
                let gap = if told { zh::cells(&best.w, &best.syl(), ruby) } else { zh::cells_gap("一", &[], Ruby::None, 0) };
                span().class("phrase").kid(gap).kid(zh::cells(&w.w, &w.syl, ruby))
            }
            _ => zh::cells(&w.w, &w.syl, ruby),
        };
        let chars = told || what != Recall::Form;
        let gloss = told || what != Recall::Meaning;
        let shown = when(chars, || {
            let cells = div().class("look-up").kid(word()).style(format!("--cell:{cell:.0}px"));
            if !told {
                return cells;
            }
            // The dictionary card would answer the question, so it opens only afterwards.
            cells
                .id("word")
                .role("button")
                .attr("tabindex", "0")
                .attr("data-word", w.w.clone())
                .attr("data-en", w.en.clone())
                .attr_if(!w.syl.is_empty(), "data-zy", w.syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" "))
                .aria(format!("{}{}, {}", if measure { self.q.answers[self.q.right].w.as_str() } else { "" }, w.w, w.en))
        });
        div().class("given").id("prompt").kid(shown).kid(
            div()
                .class("row mid")
                .kid(when(gloss, || p(w.en.clone()).class(if chars { "big" } else { "big alone" })))
                .kid(when(told, || self.speaker.small("Play the word", Msg::Play).id("say").hotkey("p"))),
        )
    }

    fn answers(&self, vx: &Vx, ask: &'static str, what: Recall, told: bool) -> Node<Msg> {
        let mut o = options(ask, Msg::Pick).cols(2).chosen(self.q.chosen);
        for a in &self.q.answers {
            o = match what {
                Recall::Meaning => o.words(a.en.clone()),
                Recall::Form => o.word(&a.w, &a.syl(), Ruby::None),
                Recall::Measure => o.word(&a.w, &a.syl(), vx.ruby),
                _ => {
                    let r = a.reading(vx.ruby);
                    // Each syllable stays in one piece when the line breaks.
                    let face = span().class("reading").kids(
                        r.split(' ').enumerate().flat_map(|(i, s)| [when(i > 0, || text(" ")), span().class("syl").text(s.to_string())]),
                    );
                    o.add(r, if vx.ruby.always() == Ruby::Pinyin { face } else { face.zh() })
                }
            };
        }
        if told {
            o = o.reveal(&[self.q.right]);
        }
        div().class("answers").class_if(what == Recall::Meaning, "texts").kid(o.view())
    }

    fn verdict(&self, vx: &Vx, w: &Word, what: Recall) -> Node<Msg> {
        let right = self.q.is_right();
        let head = match what {
            _ if right && self.cleared() => "Right. The last cell is gone",
            _ if right => "Right. One cell is gone",
            Recall::Meaning => "It does not mean that",
            Recall::Sound => "It does not sound like that",
            Recall::Tone => "The tones are different",
            Recall::Measure => "That measure word does not fit",
            _ => "That is another word",
        };
        let mut v = verdict(right, head);
        let chosen = &self.q.answers[self.q.chosen.unwrap_or(self.q.right)];
        if !right && matches!(what, Recall::Meaning | Recall::Sound | Recall::Form) {
            v = v.kid(div().class("row").kid(span().text("You chose")).kid(screen::word_row(vx, &chosen.w, &chosen.en)));
        }
        if what == Recall::Measure {
            let best = &self.q.answers[self.q.right];
            v = v.kid(uses(best));
            if !right {
                v = v.kid(uses(chosen));
            }
            if let Some(n) = noun(&self.pack, &w.w) {
                let note = n.exception.as_ref().or(n.taiwan.as_ref());
                // Many notes already say when the other measure words are used.
                let named = |c: &&str| note.is_some_and(|s| s.contains(*c));
                let also: Vec<&str> = n.accept.iter().skip(1).map(String::as_str).filter(|c| !named(c)).collect();
                if !also.is_empty() {
                    v = v.kid(p("Also used for this word: ").kid(span().zh().text(also.join("、"))));
                }
                if let Some(note) = note {
                    v = v.kid(mixed(note));
                }
            }
        }
        let wait = Recall::read(self.run.id()).and_then(|(id, _)| review::card(vx.store, id, what)).map(|c| review::wait(&c, vx.now));
        let later = self.run.ids[self.run.marks.len()..].iter().any(|k| k == self.run.id());
        v = match wait {
            _ if later => v.text("The question comes once more at the end."),
            Some(t) => v.text(format!("Next review in {t}.")),
            None => v,
        };
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }

    fn last(&self, vx: &Vx) -> Node<Msg> {
        let (n, lost) = (self.order.len(), self.lost());
        let s = self.schedule(vx.env, vx.store, vx.now);
        let next = match (s.due(), s.next) {
            (0, Some(t)) => format!("The next review is due in {}.", review::Scheduler::due_label(t - vx.now)),
            (0, None) => String::new(),
            (1, _) => "1 review is still due.".into(),
            (d, _) => format!("{d} reviews are still due."),
        };
        let mut rows: Vec<(String, String)> = Vec::new();
        for k in self.run.missed() {
            if let Some(w) = Recall::read(k).and_then(|(id, _)| subject(vx.env, vx.store, id))
                && !rows.iter().any(|r| r.0 == w.w)
            {
                rows.push((w.w, w.en));
            }
        }
        let score = if self.cleared() {
            // The level went up when the round ended.
            format!("Level {} cleared", self.level.saturating_sub(1).max(1))
        } else {
            format!("{} of {n} cells left", n - lost)
        };
        let says = if self.cleared() { "" } else { "The level is not cleared yet. " };
        // Only first answers count for the mark. Every miss brought one more question.
        let first_try = n - self.run.missed().len().min(n);
        end(&self.run, Msg::Home)
            .score(score)
            .share(first_try as f32 / n.max(1) as f32)
            .fact("right at once", format!("{first_try} of {n}"))
            .kid(p(format!("{says}{next}")).class("big").id("next-due"))
            .review("You missed these", rows.iter().map(|(w, en)| screen::word_row(vx, w, en)).collect())
            .label("Go on")
            .view()
    }
}

/// The boss's character with its reading and meaning.
fn name<M>(vx: &Vx, c: &str) -> Node<M> {
    let en = vx.env.lex.get(c).map(|e| e.en.clone()).unwrap_or_default();
    span().class("name").kid(zh::chars(c, &zh::syl(vx.env, c), vx.ruby).zh()).kid(text(" ")).kid(span().text(en))
}

/// "張 for flat things".
fn uses<M>(a: &Answer) -> Node<M> {
    p("").kid(strong("").zh().text(a.w.clone())).kid(text(format!(" is {}.", a.en)))
}

/// An English note with Chinese characters in it, each run of them marked as Chinese.
fn mixed<M>(s: &str) -> Node<M> {
    let mut runs: Vec<(bool, String)> = Vec::new();
    for c in s.chars() {
        match runs.last_mut() {
            Some((han, run)) if *han == is_han(c) => run.push(c),
            _ => runs.push((is_han(c), c.to_string())),
        }
    }
    p("").kids(runs.into_iter().map(|(han, run)| if han { span().zh().text(run) } else { span().text(run) }))
}

ts_kit::applet!(App);
