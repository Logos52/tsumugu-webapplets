pub mod board;

use board::*;
use ts_kit::packs::BookPack;
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum With {
    #[default]
    Meanings,
    Sounds,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    with: With,
    from: u8,
    run: Run,
    round_from: u8,
    #[serde(default)]
    page: String,
    words: Vec<String>,
    boards: Vec<Board>,
    at: usize,
    joined: Vec<usize>,
    slips: Vec<(usize, usize)>,
}

pub struct App {
    book: BookPack,
    pub with: With,

    pub source: book::Source,
    pub run: Run,
    pub round: Round,
    pub next: Round,

    luck: u64,

    pub at: usize,
    pub joined: Vec<usize>,
    pub slips: Vec<(usize, usize)>,

    pub held: Option<(bool, usize)>,

    pub miss: Option<(usize, usize)>,
    speaker: Speaker,
    speaking: Option<usize>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    With(With),
    From(u8),
    Start,
    Press(bool, usize),
    Say(usize),
    Sound(Sound),
    Next,
    LeaveOut,
    Stop,
}

impl App {
    pub fn board(&self) -> &Board {
        &self.round.boards[self.at.min(self.round.boards.len() - 1)]
    }
    fn clip(&self, env: &Env, i: usize) -> Option<Clip> {
        let voice = self.round.boards.iter().find(|b| b.left.contains(&i))?.voice;
        env.say(voice, self.round.words.get(i)?)
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let pool = self.source.words(&env, &self.book, self.source.lesson);
        let heard = self.with == With::Sounds;
        let mut rng = Rng::new(self.luck);
        let ranked = pick::ranked(&mut rng, &cx.store, env.meta.slug, &pool, |w| !heard || env.clip_word(w).is_some());
        self.next = Round::deal(&mut rng, &self.book, self.source.lesson, ranked);
        cx.preload(self.next.clips(&env));
    }

    fn say(&mut self, cx: &mut Cx<Msg>, i: usize, after_the_answer: bool) -> bool {
        let Some(clip) = self.clip(&cx.env, i) else { return false };
        let what = Play::one(clip);
        self.speaker.play(cx, if after_the_answer { what.after_the_answer() } else { what }, Msg::Sound);
        self.speaking = Some(i);
        true
    }

    fn clear(&mut self) {
        self.joined.clear();
        self.slips.clear();
        self.held = None;
        self.miss = None;
        self.speaker.reset();
        self.speaking = None;
    }

    fn press(&mut self, left: bool, i: usize, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask || self.joined.contains(&i) || !self.board().left.contains(&i) {
            return;
        }
        self.miss = None;
        match self.held {
            Some((side, j)) if side != left => {
                self.held = None;
                let (word, other) = if left { (i, j) } else { (j, i) };
                if word == other { self.join(word, left, cx) } else { self.slip(word, other, left, cx) }
            }
            Some(same) if same == (left, i) && !(left && self.with == With::Sounds) => {
                self.held = None;
                cx.sfx(Sfx::Tap);
            }
            _ => {
                self.held = Some((left, i));
                if !(left && self.say(cx, i, false)) {
                    cx.sfx(Sfx::Pick);
                }
            }
        }
    }

    fn join(&mut self, i: usize, left: bool, cx: &mut Cx<Msg>) {
        let word = self.round.words[i].clone();
        let place = self.run.marks.len();
        if let Some(now) = self.run.ids.iter().position(|id| *id == word.id) {
            self.run.ids.swap(place, now);
        }
        self.joined.push(i);
        let taken_for = self.slips.iter().find(|(w, _)| *w == i).map(|(_, other)| self.round.words[*other].w.clone());
        let right = taken_for.is_none();
        let ms = self.run.record(if right { Mark::Right } else { Mark::Wrong }, cx.now);
        feel::right(cx, &tile(left, i));

        let (skill, error) = match self.with {
            With::Meanings => (Skill::Recognise, ErrorType::Meaning),
            With::Sounds => (Skill::Listen, ErrorType::Syllable),
        };
        let mut r = Scored::new(&word.id).right(right).ms(ms).word(&word.w).skill(skill).with("with", json!(self.with));
        if let Some(other) = taken_for {
            r = r.error(error).with("chosen", other);
        }
        cx.result(r);

        if left {
            self.say(cx, i, true);
        }
        if self.joined.len() == self.board().left.len() {
            cx.focus("next");
        } else {
            self.run.advance(cx.now);
        }
    }

    fn slip(&mut self, word: usize, other: usize, left: bool, cx: &mut Cx<Msg>) {
        self.miss = Some((word, other));
        self.slips.push((word, other));
        feel::wrong(cx, &tile(left, if left { word } else { other }));
        if left {
            self.say(cx, word, true);
        }
    }
}

fn tile(left: bool, i: usize) -> String {
    format!("{}-{i}", if left { "word" } else { "partner" })
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 48,
        slug: "matching-columns",
        title: "Match the pairs",
        how: "Press a word on the left and what belongs to it on the right. You can start on either side. You hear a word when you press it.",
        packs: &["book1"],
        states: &["idle", "choosing", "feedback", "done", "error"],
        keys: &[],
        note: "On a keyboard, 1 to 5 are the tiles on the left, and 6 to 9 and 0 the tiles on the right.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let env = cx.env.clone();
        let book: BookPack = env.pack("book1")?;
        let mut app = App {
            source: book::Source::new(&env, &book),
            book,
            with: env.option("match", With::default()),
            run: Run::default(),
            round: Round::default(),
            next: Round::default(),
            luck: cx.rng.next_u64(),
            at: 0,
            joined: vec![],
            slips: vec![],
            held: None,
            miss: None,
            speaker: Speaker::default(),
            speaking: None,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            let here = s.page == app.source.page;
            app.source.choose(s.from);
            let pool = app.source.words(&env, &app.book, s.round_from);
            let words: Vec<Word> = s.words.iter().filter_map(|id| pool.iter().find(|w| w.id == *id).cloned()).collect();
            let known = |i: &usize| *i < words.len();
            let whole = here
                && words.len() == s.words.len()
                && words.len() == s.run.ids.len()
                && s.at < s.boards.len()
                && s.boards.iter().all(|b| b.left.iter().chain(&b.right).all(known))
                && s.joined.iter().all(known)
                && s.slips.iter().all(|(a, b)| known(a) && known(b));
            if whole {
                app.round = Round { from: s.round_from, words, boards: s.boards };
                (app.with, app.run, app.at, app.joined, app.slips) = (s.with, s.run, s.at, s.joined, s.slips);
                app.run.resume(cx.now);
            }
        }
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => {}
        }
        cx.preload(app.round.clips(&env));
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::With(w) => {
                self.with = w;
                self.prepare(cx);
            }
            Msg::From(n) => {
                self.source.choose(n);
                self.prepare(cx);
            }
            Msg::Start => {
                if self.next.boards.is_empty() {
                    self.prepare(cx);
                }
                if self.next.boards.is_empty() {
                    return;
                }
                self.round = std::mem::take(&mut self.next);
                self.luck = cx.rng.next_u64();
                self.run = Run::start(self.round.words.iter().map(|w| w.id.clone()).collect(), cx.now);
                self.at = 0;
                self.clear();
            }
            Msg::Press(left, i) => self.press(left, i, cx),
            Msg::Say(i) => {
                self.say(cx, i, false);
            }
            Msg::Sound(s) => {
                if self.speaker.hear(&s) {
                    self.speaking = None;
                }
            }
            Msg::Next => {
                cx.hush();
                self.clear();
                if self.run.next(cx, json!({ "with": self.with, "lesson": self.round.from })) {
                    self.prepare(cx);
                } else {
                    self.at += 1;
                }
            }
            Msg::Stop => {
                cx.hush();
                self.clear();
                self.run = Run::default();
                self.prepare(cx);
            }
            Msg::LeaveOut => {
                let left = self.board().left.len() - self.joined.len();
                for n in 0..left {
                    self.run.record(Mark::Skip, cx.now);
                    if n + 1 < left {
                        self.run.advance(cx.now);
                    }
                }
                self.update(Msg::Next, cx);
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => self.first(vx),
            Stage::Done => self.result(vx),
            stage => self.question(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Told => "feedback",
            Stage::Ask if self.miss.is_some() => "feedback",
            Stage::Ask => "choosing",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            with: self.with,
            from: self.source.chosen,
            run: self.run.clone(),
            round_from: self.round.from,
            page: self.source.page.clone(),
            words: self.round.words.iter().map(|w| w.id.clone()).collect(),
            boards: self.round.boards.clone(),
            at: self.at,
            joined: self.joined.clone(),
            slips: self.slips.clone(),
        })
    }
}

impl App {
    fn kinds(&self) -> Node<Msg> {
        let of = vec![
            ("Words and meanings".into(), self.with == With::Meanings, Msg::With(With::Meanings)),
            ("Sounds and words".into(), self.with == With::Sounds, Msg::With(With::Sounds)),
        ];
        choice("Match", of)
    }

    fn first(&self, vx: &Vx) -> Node<Msg> {
        let page = start("Press a word on the left and its partner on the right.", Msg::Start)
            .sign("pairs")
            .kid(self.source.chooser(vx.env, &self.book, Msg::From))
            .kid(self.kinds());
        let page = match (self.next.boards.is_empty(), self.with) {
            (false, _) => page,
            (true, With::Sounds) => page.needs_recordings(vx, false),
            (true, With::Meanings) => page.closed("This list needs at least two words with different meanings."),
        };
        page.view()
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let missed = self.run.missed();
        let rows = self.round.words.iter().enumerate().filter(|(_, w)| missed.contains(&w.id.as_str())).map(|(i, w)| {
            let on = self.speaking == Some(i);
            let one = Speaker { on, ..Speaker::default() };
            span()
                .class("row grow means")
                .kid(one.small(&format!("Play {}", w.w), self.clip(vx.env, i).map(|_| Msg::Say(i))))
                .kid(span().class("line small").kid(zh::said(w, vx.ruby)))
                .kid(span().class("grow").text(w.en.clone()))
        });
        end(&self.run, Msg::Start)
            .review("Look at these again", rows.collect())
            .kid(self.source.chooser(vx.env, &self.book, Msg::From))
            .kid(self.kinds())
            .label(if self.source.lesson == self.round.from { "Practice again" } else { "Start" })
            .view()
    }

    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let board = self.board();
        if !told && self.with == With::Sounds && board.left.iter().any(|i| self.clip(vx.env, *i).is_none()) {
            return screen::out_of_reach(vx, self.run.strip(), Msg::LeaveOut);
        }
        let (ask, left, right) = match self.with {
            With::Meanings => ("Match each word with its meaning.", "Words", "Meanings"),
            With::Sounds => ("Match each sound with its word.", "Sounds", "Words"),
        };
        let partners = if told { &board.left } else { &board.right };
        let side = |name: &'static str, is_left: bool, of: &[usize]| {
            div().class("side").role("group").aria(name).kids(of.iter().enumerate().map(|(row, i)| self.tile(vx, is_left, row, *i)))
        };
        let body = div()
            .class("scene")
            .kid(h2(ask).class("ask"))
            .kid(div().class("pairs").kid(side(left, true, &board.left)).kid(side(right, false, partners)))
            .kid(self.speaker.problem());
        screen::scene(self.run.strip(), body, self.told(vx, told))
    }

    fn tile(&self, vx: &Vx, left: bool, row: usize, i: usize) -> Node<Msg> {
        let w = &self.round.words[i];
        let joined = self.joined.contains(&i);
        let missed = self.miss.is_some_and(|(word, other)| i == if left { word } else { other });
        let (name, face) = match (left, self.with) {
            (true, With::Meanings) => (w.w.clone(), zh::said(w, vx.ruby)),
            (false, With::Meanings) => (w.en.clone(), span().text(w.en.clone())),
            (true, With::Sounds) => {
                let name = if joined { format!("Sound {}, {}", row + 1, w.en) } else { format!("Sound {}", row + 1) };
                let sound = || icon("sound").class("wave").class_if(self.speaking == Some(i), "on");
                (name, if joined { span().text(w.en.clone()) } else { sound() })
            }
            (false, With::Sounds) => (w.w.clone(), zh::said(w, if joined { vx.ruby } else { Ruby::None })),
        };
        let (state, said, mark) = match (joined, missed) {
            (true, _) => ("right", ". Matched", "check"),
            (_, true) => ("wrong", ". Not a pair", "cross"),
            _ => ("", "", ""),
        };
        let key = (row + 1 + if left { 0 } else { PAIRS }) % 10;
        button()
            .class("opt")
            .class(state)
            .id(tile(left, i))
            .aria(format!("{name}{said}"))
            .pressed(self.held == Some((left, i)))
            .disabled(joined)
            .hotkey(key.to_string())
            .kid(span().class("n").hidden_from_readers().text(key.to_string()))
            .kid(face)
            .kid(when(!mark.is_empty(), || span().class("tag").hidden_from_readers().kid(icon(mark))))
            .on_click(Msg::Press(left, i))
    }

    fn told(&self, vx: &Vx, told: bool) -> Node<Msg> {
        if told {
            return verdict(true, "All matched").next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view();
        }
        let Some((word, _)) = self.miss else {
            let stop = btn("Change words").class("btn").id("stop").on_click(Msg::Stop);
            return dock("You can start on either side.", vec![stop]);
        };
        let w = &self.round.words[word];
        let line = p("").text(if self.with == With::Sounds { "You heard " } else { "" }).kid(zh::said(w, vx.ruby));
        let line = match self.with {
            With::Meanings => line.text(format!(" goes with “{}”.", w.en)),
            With::Sounds => line.text(format!(", “{}”.", w.en)),
        };
        verdict(false, "Not a pair").kid(line).view()
    }
}

ts_kit::applet!(App);
