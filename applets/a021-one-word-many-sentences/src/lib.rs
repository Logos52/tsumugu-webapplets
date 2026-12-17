//! One word, many sentences: the same word in three to five sentences. The learner picks what
//! it means in each one, and every sentence then moves under its meaning. At the end the page
//! shows the word as a dictionary entry with a sentence for every meaning.

use ts_kit::packs::{SenseSet, SenseUse, SentencePack};
use ts_kit::prelude::*;

/// Words in a round. With five sentences each, a round has about ten questions.
const WORDS: usize = 2;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    picks: Vec<usize>,
    whole: bool,
}

pub struct App {
    pub run: Run,
    /// The meaning the learner picked for each sentence of the round so far.
    pub picks: Vec<usize>,
    /// All sentences of the word are answered, and its whole entry is on the screen.
    pub whole: bool,
    pub sets: Vec<SenseSet>,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Pick(usize),
    Play,
    Sound(Sound),
    Next,
}

/// Name of a sentence in a round: the word and the number of the sentence, `要-3`.
pub fn name(w: &str, k: usize) -> String {
    format!("{w}-{k}")
}

impl App {
    fn find(&self, id: &str) -> Option<(&SenseSet, usize)> {
        let (w, k) = id.rsplit_once('-')?;
        let set = self.sets.iter().find(|s| s.w == w)?;
        Some((set, k.parse().ok().filter(|k| *k < set.uses.len())?))
    }
    /// The word on the screen and the number of its sentence.
    pub fn here(&self) -> Option<(&SenseSet, usize)> {
        self.find(self.run.id())
    }
    /// Sentences of the word on the screen: their places in the round and in the pack.
    fn of_word(&self) -> Vec<(usize, usize)> {
        let w = self.here().map_or("", |(s, _)| s.w.as_str());
        let ids = self.run.ids.iter().enumerate();
        ids.filter_map(|(i, id)| self.find(id).filter(|(s, _)| s.w == w).map(|(_, k)| (i, k))).collect()
    }
    /// Two words: one that went badly, if there is one, and then new ones.
    fn choose(&self, cx: &mut Cx<Msg>) -> Vec<String> {
        let past = pick::record(&cx.store, cx.env.meta.slug);
        let mut sets: Vec<(i32, u64, &SenseSet)> = self
            .sets
            .iter()
            .map(|s| {
                let rank = past.get(&s.w).map_or(0, |n| if *n < 0 { *n } else { 1 + n });
                (rank, cx.rng.next_u64(), s)
            })
            .collect();
        sets.sort_by_key(|(rank, luck, _)| (*rank, *luck));
        // Not two hard words in one round, as long as there are others.
        if let Some(i) = sets.iter().position(|(rank, ..)| *rank >= 0).filter(|i| *i > 1) {
            sets.swap(1, i);
        }
        let mut ids = Vec::new();
        for (_, _, s) in sets.into_iter().take(WORDS) {
            // In the pack the sentences stand in the order of the meanings.
            let mut order: Vec<usize> = (0..s.uses.len()).collect();
            cx.rng.shuffle(&mut order);
            ids.extend(order.into_iter().map(|k| name(&s.w, k)));
        }
        ids
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 21,
        slug: "one-word-many-sentences",
        title: "One word, many sentences",
        how: "The marked word is the same in every sentence, but it does not always mean the same. Read the words around it and pick its meaning in this sentence. Each sentence then moves under its meaning.",
        packs: &["sentences"],
        states: &["idle", "choosing", "feedback", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut sets = cx.env.pack::<SentencePack>("sentences")?.senses;
        sets.retain(|s| (3..=5).contains(&s.uses.len()) && s.uses.iter().all(|u| u.sense < s.senses.len()));
        if sets.is_empty() {
            return Err(Fault::pack("sentences", "it has no word with several meanings"));
        }
        let mut app = App { run: Run::default(), picks: vec![], whole: false, sets, speaker: Speaker::default() };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.run.ids.iter().all(|id| app.find(id).is_some())
            && s.picks.len() == s.run.marks.len()
        {
            (app.run, app.picks, app.whole) = (s.run, s.picks, s.whole);
            app.run.resume(cx.now);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                self.run = Run::start(self.choose(cx), cx.now);
                (self.picks, self.whole) = (vec![], false);
                self.speaker.reset();
            }
            Msg::Pick(i) => {
                let Some((set, k)) = self.here().filter(|(s, _)| self.run.stage == Stage::Ask && i < s.senses.len()) else { return };
                let (w, right) = (set.w.clone(), set.uses[k].sense);
                let (chosen, expected) = (set.senses[i].clone(), set.senses[right].clone());
                self.picks.push(i);
                let mark = if i == right { Mark::Right } else { Mark::Wrong };
                let ms = self.run.judge(cx, mark, &format!("sense-{i}"));
                let mut r = Scored::new(self.run.id()).right(i == right).ms(ms).word(&w).skill(Skill::Recognise);
                r = r.with("sentence", self.run.id()).with("expected", expected);
                if i != right {
                    r = r.error(ErrorType::Meaning).with("chosen", chosen);
                }
                cx.result(r);
                cx.focus("next");
            }
            Msg::Play => {
                let Some((set, k)) = self.here() else { return };
                let clip = cx.env.clip(&set.uses[k].t);
                self.speaker.play(cx, Play::one(clip), Msg::Sound);
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                self.speaker.stop(cx);
                let last = self.of_word().last().is_some_and(|(i, _)| *i == self.run.at());
                if last && !self.whole {
                    self.whole = true;
                    cx.sfx(Sfx::Level);
                    cx.focus("ask");
                    return;
                }
                self.whole = false;
                if !self.run.next(cx, json!({})) {
                    cx.sfx(Sfx::Whoosh);
                    self.speaker.reset();
                    cx.focus("ask");
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You read the same word in several sentences. Pick what it means in each one.", Msg::Start)
                .mark(vx, "義", "ㄧˋ", "meaning")
                .view(),
            Stage::Done => self.last(vx),
            _ => self.entry(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "choosing",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), picks: self.picks.clone(), whole: self.whole })
    }
}

/// The sentence with the word marked.
fn sentence<'a>(u: &'a SenseUse, mark: &'a dyn Fn(usize) -> &'static str) -> zh::Line<'a> {
    zh::line(&u.t).mark(mark)
}

/// English with the Chinese in it marked as Chinese.
fn mixed(s: &str) -> Vec<Node<Msg>> {
    let han = |c: char| ts_kit::lang::script::is_han(c);
    let mut out: Vec<(bool, String)> = Vec::new();
    for c in s.chars() {
        match out.last_mut() {
            Some((zh, run)) if *zh == han(c) => run.push(c),
            _ => out.push((han(c), c.to_string())),
        }
    }
    out.into_iter().map(|(zh, run)| if zh { span().zh().class("said").text(run) } else { text(run) }).collect()
}

impl App {
    fn last(&self, vx: &Vx) -> Node<Msg> {
        let rows = self.run.missed().into_iter().filter_map(|id| {
            let (set, k) = self.find(id)?;
            let u = &set.uses[k];
            let mark = |i: usize| if u.t[i].w == set.w { "mark" } else { "" };
            let means = p("").kid(span().zh().class("said").text(set.w.clone())).kid(text(format!(": {}", set.senses[u.sense])));
            Some(div().class("again").kid(sentence(u, &mark).view(vx).class("small")).kid(p(u.en.clone()).class("muted")).kid(means))
        });
        end(&self.run, Msg::Start).review("Read these again", rows.collect()).view()
    }

    /// The word, the sentence to read, and the meanings with the sentences found so far.
    fn entry(&self, vx: &Vx) -> Node<Msg> {
        let Some((set, k)) = self.here() else { return empty() };
        let told = self.run.stage == Stage::Told;
        let u = &set.uses[k];
        let ask = if self.whole { "Every sentence under its meaning" } else { "What does it mean in this sentence?" };
        let word = div()
            .class("entry-word")
            .kid(zh::cells(&set.w, &vx.env.lex.syllables(&Tok::new(&set.w)), vx.ruby).class("small"))
            .kid(h2(ask).class("ask grow").id("ask").attr("tabindex", "-1").focus_here())
            .kid(when(!self.whole, || self.speaker.small("Play the sentence", Msg::Play).id("play").hotkey("p")));
        let mark = |i: usize| if u.t[i].w == set.w { "mark" } else { "" };
        let now = || {
            div()
                .class("reading")
                .id("reading")
                // The name under which the runtime finds the sentence again when it moves to
                // its meaning. It is switched off, because it is not for dragging.
                .attr("data-drag", self.run.id().to_string())
                .disabled(true)
                .kid(sentence(u, &mark).view(vx))
                .kid(p(if told { u.en.clone() } else { String::new() }).class("means"))
        };
        let body = div().class("scene top").kid(word).kid(when(!self.whole, now)).kid(self.senses(vx, set, u, told));
        div().class("play").attr("data-fly", "").kid(self.run.strip()).kid(body).kid(self.dock(set, u, told))
    }

    fn senses(&self, vx: &Vx, set: &SenseSet, now: &SenseUse, told: bool) -> Node<Msg> {
        let found = self.of_word();
        let answered = self.run.marks.len() - usize::from(told && !self.whole);
        let chosen = self.picks.last().copied().filter(|_| told && !self.whole);
        let list = el("ol").class("senses").class_if(self.whole, "whole").aria(format!("Meanings of {}", set.w));
        list.kids(set.senses.iter().enumerate().map(|(i, en)| {
            let here = found.iter().filter(|(at, k)| *at < answered && set.uses[*k].sense == i);
            let lines: Vec<Node<Msg>> = here.map(|(at, k)| self.placed(vx, set, *k, &self.run.ids[*at])).collect();
            let head = if self.whole {
                h3(format!("{}. {en}", i + 1))
            } else {
                let (state, tag) = match (told, now.sense == i, chosen == Some(i)) {
                    (false, ..) => ("", ""),
                    (true, true, true) => ("right", "Right"),
                    (true, true, false) => ("right", "Right answer"),
                    (true, false, true) => ("wrong", "Your answer"),
                    (true, false, false) => ("dim", ""),
                };
                button()
                    .class("opt")
                    .class(state)
                    .id(format!("sense-{i}"))
                    .aria(if tag.is_empty() { en.clone() } else { format!("{en}. {tag}") })
                    .hotkey((i + 1).to_string())
                    .disabled(told)
                    .kid(span().class("n").hidden_from_readers().text((i + 1).to_string()))
                    .kid(span().text(en.clone()))
                    .kid(when(!tag.is_empty(), || span().class("tag").hidden_from_readers().text(tag)))
                    .on_click(Msg::Pick(i))
            };
            li().class("sense").kid(head).kid(when(!lines.is_empty(), || ul().class("placed").kids(lines)))
        }))
    }

    /// A sentence that has found its meaning.
    fn placed(&self, vx: &Vx, set: &SenseSet, k: usize, id: &str) -> Node<Msg> {
        let u = &set.uses[k];
        let mark = |i: usize| if u.t[i].w == set.w { "mark" } else { "" };
        let line = sentence(u, &mark);
        // While the learner still works, the sentences stay small and without zhuyin.
        let line = if self.whole { line.view(vx).class("small") } else { line.plain().ruby(Ruby::None).view(vx) };
        li().attr("data-drag", id.to_string()).disabled(true).kid(line).kid(p(u.en.clone()).class("muted"))
    }

    fn dock(&self, set: &SenseSet, u: &SenseUse, told: bool) -> Node<Msg> {
        if self.whole {
            let of = self.of_word();
            let right = of.iter().filter(|(i, _)| self.run.marks.get(*i) == Some(&Mark::Right)).count();
            let label = if self.run.is_last() { "See the result" } else { "Next word" };
            return verdict(Told::Info, format!("{right} of {} right", of.len()))
                .text(format!("{} sentences, {} meanings", of.len(), set.senses.len()))
                .next(label, Msg::Next)
                .view();
        }
        if !told {
            return dock("Look at the words around the marked word.", vec![]);
        }
        let right = self.picks.last() == Some(&u.sense);
        let head = if right { "Right".to_string() } else { format!("Here it means: {}", set.senses[u.sense]) };
        verdict(right, head).kid(p("").kids(mixed(&u.why))).next("Next", Msg::Next).view()
    }
}

ts_kit::applet!(App);
