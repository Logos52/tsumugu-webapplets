//! Spaced recall card: remember first, then turn the card and say how well it went. The
//! schedule decides when the card comes back.

pub mod deck;

use deck::{DIRS, Fact, Plan, next_due, plan};
use ts_kit::prelude::*;

/// New cards in one session, unless the host page says otherwise with `options.new`.
const NEW: usize = 10;
/// A forgotten card comes back after this many others, or at the end.
const BACK_AFTER: usize = 4;
/// How long the card takes to leave the screen.
const LEAVE_MS: f64 = 380.0;

#[derive(Serialize, Deserialize)]
struct Saved {
    dirs: Vec<Recall>,
    run: Run,
    turned: bool,
    stopped: bool,
}

pub struct App {
    /// The directions that are switched on, in the order of [`DIRS`].
    pub dirs: Vec<Recall>,
    /// The ids are review keys, such as `"桌子|meaning"`.
    pub run: Run,
    pub turned: bool,
    pub stopped: bool,
    pub speaker: Speaker,
    new: usize,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Dir(Recall),
    Start,
    Turn,
    Rate(Rating),
    Next,
    Play,
    Sound(Sound),
    Stop,
    Home,
}

fn name(d: Recall) -> &'static str {
    match d {
        Recall::Sound => "Sound",
        Recall::Form => "Form",
        _ => "Meaning",
    }
}

impl App {
    /// The card on the screen: whose it is, and in which direction it is asked.
    pub fn card(&self) -> Option<(&str, Recall)> {
        Recall::read(self.run.id())
    }
    fn fact(&self, env: &Env, store: &Store) -> Option<Fact> {
        Fact::find(env, store, self.card()?.0)
    }
    fn plan(&self, env: &Env, store: &Store, now: f64) -> Plan {
        plan(env, store, now, &self.dirs, self.new)
    }
    fn judged(&self) -> &[String] {
        &self.run.ids[..self.run.marks.len().min(self.run.ids.len())]
    }
    /// Different cards that were rated, and how many of them were forgotten at least once.
    pub fn counts(&self) -> (usize, usize) {
        let seen: BTreeSet<&String> = self.judged().iter().collect();
        let lapsed: BTreeSet<&String> =
            self.judged().iter().zip(&self.run.marks).filter(|(_, m)| **m == Mark::Wrong).map(|(k, _)| k).collect();
        (seen.len(), lapsed.len())
    }

    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(f) = self.fact(&env, &cx.store) else { return };
        let clip = env.word(&f.w).filter(|w| w.syl == f.syl).map_or_else(|| env.clip(&[Tok::new(&f.w)]), |w| env.clip_word(w));
        self.speaker.play(cx, Play::one(clip), Msg::Sound);
    }
    /// Goes to the next card, or ends the session when nothing is due any more.
    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        self.turned = false;
        self.speaker.reset();
        let reviews = cx.store.reviews();
        let waits = |k: &String| reviews.get(k).is_some_and(|c| c.due > cx.now);
        // Cards that another applet has reviewed since the session began are not asked again.
        while let Some(k) = self.run.ids.get(self.run.marks.len())
            && waits(k)
            && !self.judged().contains(k)
        {
            self.run.ids.remove(self.run.marks.len());
        }
        // Cards of this session that have fallen due while it went on.
        if !self.stopped && self.run.marks.len() == self.run.ids.len() {
            let again: BTreeSet<String> = self.judged().iter().filter(|k| !waits(k)).cloned().collect();
            self.run.ids.extend(again);
        }
        let (reviewed, lapsed) = self.counts();
        if !self.run.next(cx, json!({ "reviewed": reviewed, "lapsed": lapsed, "stopped": self.stopped })) {
            cx.focus("turn");
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 1,
        slug: "spaced-recall-card",
        title: "Spaced recall card",
        how: "Look at the card and try to remember the answer. Then turn it and say how well you knew it. Cards you did not know come back soon, the others after some days.",
        packs: &[],
        states: &["idle", "prompt", "revealed", "rated", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() && cx.store.cards().is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            dirs: cx.env.option("directions", DIRS.to_vec()),
            run: Run::default(),
            turned: false,
            stopped: false,
            speaker: Speaker::default(),
            new: cx.env.option("new", NEW),
        };
        app.dirs.retain(|d| DIRS.contains(d));
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.dirs = s.dirs;
            let known = |k: &String| Recall::read(k).is_some_and(|(id, _)| Fact::find(&cx.env, &cx.store, id).is_some());
            if s.run.ids.iter().all(known) {
                (app.run, app.turned, app.stopped) = (s.run, s.turned, s.stopped);
                app.run.resume(cx.now);
                if app.run.stage == Stage::Told {
                    app.go_on(cx);
                }
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Dir(d) => {
                let on = self.dirs.contains(&d);
                self.dirs = DIRS.into_iter().filter(|x| if *x == d { !on } else { self.dirs.contains(x) }).collect();
                cx.sfx(Sfx::Tap);
            }
            Msg::Home => self.run = Run::default(),
            Msg::Start if self.dirs.is_empty() => cx.fx(Fx::Shake { at: "count".into() }),
            Msg::Start => {
                let env = cx.env.clone();
                self.stopped = false;
                self.run = Run::start(self.plan(&env, &cx.store, cx.now).keys(), cx.now);
                self.go_on(cx);
            }
            Msg::Turn => {
                if self.run.stage == Stage::Ask && !self.turned {
                    self.turned = true;
                    cx.sfx(Sfx::Whoosh);
                    self.say(cx);
                    cx.focus("rate-3");
                }
            }
            Msg::Rate(r) => {
                let Some((id, dir)) = Recall::read(self.run.id()).map(|(id, d)| (id.to_string(), d)) else { return };
                let Some(f) = self.fact(&cx.env, &cx.store) else { return };
                if self.run.stage != Stage::Ask || !self.turned {
                    return;
                }
                let mark = match r {
                    Rating::Again => Mark::Wrong,
                    Rating::Hard => Mark::Half,
                    _ => Mark::Right,
                };
                let ms = self.run.judge(cx, mark, "card");
                let card = review::rate(cx, &id, dir, r);
                let mut s = Scored::new(dir.key(&id)).right(r != Rating::Again).ms(ms).word(&f.w).skill(dir.skill());
                s = s.with("mode", dir.name()).with("rating", json!(r)).with("due", card.due);
                if r == Rating::Again {
                    s = s.error(match dir {
                        Recall::Meaning => Some(ErrorType::Meaning),
                        Recall::Form => Some(ErrorType::Form),
                        _ => None,
                    });
                    self.run.again(BACK_AFTER);
                }
                cx.result(s);
                self.speaker.stop(cx);
                cx.announce(format!("{}. Next review: {}.", label(r), review::wait(&card, cx.now)));
                cx.after(LEAVE_MS, Msg::Next);
            }
            Msg::Next => {
                if self.run.stage == Stage::Told {
                    self.go_on(cx);
                }
            }
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Stop => {
                if self.run.stage == Stage::Ask {
                    self.stopped = true;
                    self.run.ids.truncate(self.run.marks.len());
                    self.go_on(cx);
                }
            }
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
            Stage::Ask if self.turned => "revealed",
            Stage::Ask => "prompt",
            Stage::Told => "rated",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { dirs: self.dirs.clone(), run: self.run.clone(), turned: self.turned, stopped: self.stopped })
    }
}

fn label(r: Rating) -> &'static str {
    match r {
        Rating::Again => "Again",
        Rating::Hard => "Hard",
        Rating::Good => "Good",
        Rating::Easy => "Easy",
    }
}

fn cards(n: usize) -> String {
    format!("{n} {}", if n == 1 { "card" } else { "cards" })
}

impl App {
    fn first(&self, vx: &Vx) -> Node<Msg> {
        let today = self.plan(vx.env, vx.store, vx.now);
        let count = match (today.due.len(), today.new.len()) {
            _ if self.dirs.is_empty() => "Choose at least one kind of card.".to_string(),
            (0, 0) => "No card is due now.".to_string(),
            (0, n) => format!("{} to learn.", cards(n).replacen(' ', " new ", 1)),
            (d, 0) => format!("{} to review.", cards(d)),
            (d, n) => format!("{} to review and {n} new.", cards(d)),
        };
        let kind = |d: Recall| {
            let on = self.dirs.contains(&d);
            let sees = match d {
                Recall::Sound => "Characters to sound",
                Recall::Form => "Meaning to characters",
                _ => "Characters to meaning",
            };
            button()
                .class("dir")
                .id(format!("dir-{}", d.name()))
                .pressed(on)
                .kid(span().class("box").kid(if on { icon("check") } else { empty() }))
                .kid(span().class("grow").kid(strong(name(d))).kid(text(" ")).kid(small(sees)))
                .on_click(Msg::Dir(d))
        };
        start("Remember the answer before you turn the card. Then say how well you knew it.", Msg::Start)
            .mark(vx, "憶", "ㄧˋ", "recall")
            .kid(
                div()
                    .class("set wide")
                    .role("group")
                    .aria("Cards in this session")
                    .kid(h3("Cards in this session"))
                    .kid(div().class("dirs").kids(DIRS.map(kind))),
            )
            .kid(p(count).class("count-due").id("count"))
            .view()
    }

    fn round(&self, vx: &Vx) -> Node<Msg> {
        let (Some((id, dir)), Some(f)) = (self.card(), self.fact(vx.env, vx.store)) else { return empty() };
        let told = self.run.stage == Stage::Told;
        let ask = match dir {
            Recall::Sound => "How does it sound?",
            Recall::Form => "Which characters mean this?",
            _ => "What does it mean?",
        };
        let left = self.run.ids.len() - self.run.marks.len().min(self.run.ids.len());
        let leaves = match self.run.told() {
            Some(Mark::Wrong) => "under",
            Some(_) => "away",
            None => "",
        };
        let turner = div()
            .class("turner")
            .class_if(self.turned, "turned")
            .kid(self.front(vx, &f, dir))
            .kid(when(self.turned, || self.back(vx, id, &f)));
        let card = div()
            .class("flip")
            .id("card")
            .kids((0..left.saturating_sub(usize::from(!told)).min(3)).map(|i| div().class("layer").style(format!("--i:{}", i + 1))))
            .kid(div().class("mover").class(leaves).key(format!("card-{}", self.run.at())).kid(turner));
        let body = div().class("scene").kid(h2(ask).class("ask")).kid(card);
        screen::scene(self.run.strip(), body, self.dock(vx, id, dir, told))
    }

    /// Characters of the same size on both sides. The reading takes nearly half a cell more.
    fn cells(&self, vx: &Vx, f: &Fact, ruby: Ruby) -> Node<Msg> {
        let n = f.w.chars().count().max(1) as f32;
        let room = (vx.width - 72.0).min(380.0);
        let cell = (room / (n * 1.47)).clamp(34.0, 112.0);
        zh::cells(&f.w, &f.syl, ruby).style(format!("--cell:{cell:.0}px"))
    }

    fn front(&self, vx: &Vx, f: &Fact, dir: Recall) -> Node<Msg> {
        let body = match dir {
            Recall::Form => p(f.en.clone()).class("gloss"),
            _ => self.cells(vx, f, Ruby::None),
        };
        let side = div().class("card side").kid(body).kid(when(dir == Recall::Sound && !f.en.is_empty(), || p(f.en.clone()).class("big")));
        if self.turned { side.hidden_from_readers() } else { side.class("press").on_click(Msg::Turn) }
    }

    fn back(&self, vx: &Vx, id: &str, f: &Fact) -> Node<Msg> {
        let word = div()
            .class("look-up")
            .id("word")
            .role("button")
            .attr("tabindex", "0")
            .attr("data-word", f.w.clone())
            .attr("data-en", f.en.clone())
            .attr_if(!f.syl.is_empty(), "data-zy", f.syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" "))
            .aria(format!("{}, {}", f.w, f.en))
            .kid(self.cells(vx, f, vx.ruby.always()));
        let note = vx.notes.get(&f.w).or_else(|| vx.notes.get(id));
        let mine = note.filter(|n| n.keyword.is_some() || n.mnemonic.is_some()).map(|n| {
            div()
                .class("mine")
                .kid(when(n.keyword.is_some(), || p(format!("Your keyword: {}", n.keyword.clone().unwrap_or_default()))))
                .kid(when(n.mnemonic.is_some(), || p(format!("Your story: {}", n.mnemonic.clone().unwrap_or_default()))))
        });
        div()
            .class("card side other")
            .kid(word)
            .kid(
                div()
                    .class("row mid says")
                    .kid(p(f.en.clone()).class("gloss"))
                    .kid(self.speaker.small("Play the word", Msg::Play).id("say").hotkey("p")),
            )
            .kid(match &f.sentence {
                Some((s, en)) => div()
                    .class("sentence")
                    .kid(zh::line(&vx.env.toks(s)).view(vx).class("small"))
                    .kid(when(!en.is_empty(), || p(en.clone()).class("muted"))),
                None => empty(),
            })
            .kid(mine.unwrap_or_else(empty))
    }

    fn dock(&self, vx: &Vx, id: &str, dir: Recall, told: bool) -> Node<Msg> {
        let card = review::card(vx.store, id, dir);
        if told {
            let says = card.map(|c| format!("You see this card again in {}.", review::wait(&c, vx.now))).unwrap_or_default();
            return dock(says, vec![]).class("tall");
        }
        if !self.turned {
            let note = if card.is_none() { "A new card. If you do not know it, turn it and read it." } else { "" };
            let stop = btn("Stop here").class("btn").id("stop").on_click(Msg::Stop);
            let turn = btn("Turn the card").class("go").id("turn").hotkey(" ").focus_here().on_click(Msg::Turn);
            return dock(note, vec![stop, turn]).class("tall");
        }
        let waits = review::Scheduler::default().preview(&card.unwrap_or_default(), vx.now).map(|c| review::wait(&c, vx.now));
        let rates = div().class("rates").role("group").aria("How well did you know it?").kids(
            Rating::ALL.into_iter().zip(waits).enumerate().map(|(i, (r, wait))| {
                button()
                    .class("rate")
                    .class(label(r))
                    .id(format!("rate-{}", i + 1))
                    .hotkey((i + 1).to_string())
                    .attr_if(r == Rating::Good, "data-focus", "")
                    .kid(span().class("n").hidden_from_readers().text((i + 1).to_string()))
                    .kid(strong(label(r)))
                    .kid(small(wait))
                    .on_click(Msg::Rate(r))
            }),
        );
        dock("How well did you know it? The time says when you see it again.", vec![rates]).class("tall")
    }

    fn last(&self, vx: &Vx) -> Node<Msg> {
        let (reviewed, lapsed) = self.counts();
        let more = self.plan(vx.env, vx.store, vx.now);
        let when_next = match next_due(vx.env, vx.store, &self.dirs) {
            _ if !more.due.is_empty() => {
                let n = more.due.len();
                format!("{} {} still due.", cards(n), if n == 1 { "is" } else { "are" })
            }
            Some(t) => format!("The next card is due in {}.", review::Scheduler::due_label(t - vx.now)),
            None => "No card has a date yet.".into(),
        };
        let when_next = || p(when_next).class("big").id("next-due");
        if reviewed == 0 {
            let head = if self.stopped { "You stopped before the first card" } else { "No card is due now" };
            return div()
                .class("end")
                .kid(span().class("mark-cell").kid(zh::cells("憶", &zh::syl(vx.env, "憶"), Ruby::None)))
                .kid(h2(head).class("score").id("ts-score").attr("tabindex", "-1"))
                .kid(when_next())
                .kid(btn("Back to the start").class("go").id("again").hotkey("Enter").focus_here().on_click(Msg::Home));
        }
        let mut forgot: Vec<&str> = Vec::new();
        for (k, m) in self.judged().iter().zip(&self.run.marks) {
            let id = Recall::read(k).map_or("", |x| x.0);
            if *m == Mark::Wrong && !forgot.contains(&id) {
                forgot.push(id);
            }
        }
        let rows =
            forgot.into_iter().filter_map(|id| Fact::find(vx.env, vx.store, id)).map(|f| screen::word_row(vx, &f.w, &f.en)).collect();
        let (go, label) = if more.is_empty() { (Msg::Home, "Back to the start") } else { (Msg::Start, "Another session") };
        let mut e = end(&self.run, go).label(label).score(format!("{} reviewed", cards(reviewed)));
        e = e.fact("not known at first", lapsed.to_string()).kid(when_next()).review("You did not know these at first", rows);
        if !more.is_empty() {
            e = e.kid(btn("Change the cards").class("quiet").id("home").on_click(Msg::Home));
        }
        e.view()
    }
}

ts_kit::applet!(App);
