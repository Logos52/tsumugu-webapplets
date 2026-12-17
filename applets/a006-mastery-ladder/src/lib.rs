//! Mastery ladder: every word of the learner's list stands on a ladder, and the results of
//! the other applets move it. This applet asks nothing itself.

pub mod ladder;
mod look;

pub use ladder::*;
use ts_kit::prelude::*;
use ts_kit::sched::ladder::Change;

/// Ladders shown at first, and how many more each press adds.
pub const PAGE: usize = 24;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Start,
    Wall,
    Word(String),
}

/// The example with made-up results, and what the learner tried on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Example {
    pub since: f64,
    pub tried: Vec<(String, Entry)>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    page: Page,
    only: Option<usize>,
    shown: usize,
    sides: Sides,
    example: Option<Example>,
    kept: Kept,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { page: Page::Start, only: None, shown: PAGE, sides: Sides::default(), example: None, kept: Kept::default() }
    }
}

pub struct App {
    pub page: Page,
    /// Shows only the words on this rung.
    pub only: Option<usize>,
    shown: usize,
    pub sides: Sides,
    pub example: Option<Example>,
    /// The learner's own words.
    pub own: Books,
    /// The words of the example.
    sample: Books,
    /// Words that moved while the wall was open. They stay at the front of it.
    fresh: Vec<String>,
    /// What the last answer tried on the example did.
    told: String,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Example,
    Leave,
    Only(Option<usize>),
    More,
    /// Moves the focus.
    Go(String),
    Word(String),
    Back,
    Tone,
    Hand,
    Try(Skill, bool),
}

impl App {
    /// The ladders on the screen: the learner's own, or those of the example.
    pub fn books(&self) -> &Books {
        if self.example.is_some() { &self.sample } else { &self.own }
    }
    fn read(&mut self, cx: &Cx<Msg>, kept: &Kept) {
        self.own = Books::read(&cx.store.log(), kept);
    }
    fn make_example(&mut self, env: &Env) {
        let Some(x) = &self.example else { return };
        self.sample = example(env, x.since);
        for (w, e) in &x.tried {
            self.sample.answer(w, e.clone());
        }
    }
    /// Words on the wall: those that just moved, then those that moved last, then the rest
    /// from easy to hard and by sound, so that the order is not the one of the learner's list.
    pub fn listed<'a>(&self, env: &'a Env) -> Vec<(usize, &'a Word)> {
        let b = self.books();
        let mut all: Vec<(usize, &Word)> = env
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| self.only.is_none_or(|n| b.step(&w.w) == n) || self.fresh.contains(&w.w))
            .collect();
        let front = |w: &Word| self.fresh.iter().position(|f| *f == w.w).unwrap_or(usize::MAX);
        all.sort_by(|(i, x), (j, y)| {
            (front(x).cmp(&front(y)))
                .then(b.last(&y.w).total_cmp(&b.last(&x.w)))
                .then_with(|| (x.level, &x.zy, i).cmp(&(y.level, &y.zy, j)))
        });
        all
    }
    fn turn(&mut self, page: Page, cx: &mut Cx<Msg>) {
        self.page = page;
        self.told.clear();
        cx.sfx(Sfx::Whoosh);
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 6,
        slug: "mastery-ladder",
        title: "Mastery ladder",
        how: "Every word stands on a ladder. Right answers in the other applets move it up one rung at a time, and a wrong answer moves it down one rung at most. Press a word to see what moved it.",
        packs: &[],
        states: &["idle", "ladder-view", "word-detail", "error"],
        note: "",
    };
    const CSS: &'static str = look::CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let s: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let mut app = App {
            page: s.page,
            only: s.only.filter(|n| *n < RUNGS.len()),
            shown: s.shown.max(PAGE),
            sides: s.sides,
            example: s.example,
            own: Books::default(),
            sample: Books::default(),
            fresh: vec![],
            told: String::new(),
        };
        app.read(cx, &s.kept);
        app.make_example(&cx.env);
        if matches!(&app.page, Page::Word(w) if cx.env.word(w).is_none()) {
            app.page = Page::Wall;
        }
        if app.page == Page::Start && !app.own.words.is_empty() {
            app.page = Page::Wall;
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        match msg {
            Msg::Open => {
                self.turn(Page::Wall, cx);
                cx.focus("ov-4");
            }
            Msg::Example => {
                self.example = Some(Example { since: cx.now, tried: vec![] });
                self.make_example(&env);
                (self.only, self.shown) = (None, PAGE);
                self.fresh.clear();
                self.turn(Page::Wall, cx);
                cx.focus("leave");
            }
            Msg::Leave => {
                self.example = None;
                (self.only, self.shown) = (None, PAGE);
                self.fresh.clear();
                self.turn(if self.own.words.is_empty() { Page::Start } else { Page::Wall }, cx);
            }
            Msg::Only(n) => {
                self.only = if self.only == n { None } else { n };
                self.shown = PAGE;
                self.fresh.clear();
                cx.sfx(Sfx::Tap);
            }
            Msg::More => self.shown += PAGE,
            Msg::Go(id) => cx.focus(id),
            Msg::Word(w) => {
                self.turn(Page::Word(w), cx);
                cx.focus("back");
            }
            Msg::Back => {
                let from = std::mem::take(&mut self.page);
                self.turn(Page::Wall, cx);
                if let Page::Word(w) = from
                    && let Some(i) = env.words.iter().position(|x| x.w == w)
                {
                    cx.focus(format!("w-{i}"));
                }
            }
            Msg::Tone => self.sides.tone = !self.sides.tone,
            Msg::Hand => self.sides.hand = !self.sides.hand,
            Msg::Try(skill, right) => {
                let (Page::Word(w), Some(x)) = (&self.page, &mut self.example) else { return };
                let before = self.sample.step(w);
                let e = Entry { at: cx.now, by: String::new(), skill: Some(skill), right };
                x.tried.push((w.clone(), e.clone()));
                let change = self.sample.answer(w, e);
                self.told = look::explain(before, skill, right, change);
                cx.sfx(match change {
                    Change::Up(r) => Sfx::Combo(2 + r as u8 * 2),
                    Change::Tone(true) | Change::Writing(true) => Sfx::Right,
                    Change::Same => Sfx::Tap,
                    _ => Sfx::Wrong,
                });
                cx.buzz(12);
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match &self.page {
            Page::Start => look::first(vx),
            Page::Wall => self.wall(vx),
            Page::Word(w) => vx.env.word(w).map_or_else(empty, |w| self.word(vx, w)),
        }
    }

    fn state(&self) -> &'static str {
        match self.page {
            Page::Start => "idle",
            Page::Wall => "ladder-view",
            Page::Word(_) => "word-detail",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            page: self.page.clone(),
            only: self.only,
            shown: self.shown,
            sides: self.sides,
            example: self.example.clone(),
            kept: self.own.keep(),
        })
    }

    fn store_changed(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let old = std::mem::take(&mut self.own);
        self.read(cx, &old.keep());
        let moved: Vec<usize> = (0..env.words.len())
            .filter(|i| {
                let w = &env.words[*i].w;
                old.step(w) != self.own.step(w) || old.ladder(w) != self.own.ladder(w)
            })
            .collect();
        let Some(last) = moved.iter().copied().max_by(|a, b| self.own.last(&env.words[*a].w).total_cmp(&self.own.last(&env.words[*b].w)))
        else {
            return;
        };
        // The learner's own results take the place of the example and of the start screen.
        if self.example.take().is_some() || self.page == Page::Start {
            self.page = Page::Wall;
            self.only = None;
        }
        for i in moved {
            let w = &env.words[i].w;
            self.fresh.retain(|f| f != w);
            self.fresh.insert(0, w.clone());
        }
        let w = &env.words[last];
        let (from, to) = (old.step(&w.w), self.own.step(&w.w));
        let what = match to.cmp(&from) {
            std::cmp::Ordering::Greater => format!("Up to {}", RUNGS[to].to_lowercase()),
            std::cmp::Ordering::Less => format!("Down to {}", RUNGS[to].to_lowercase()),
            std::cmp::Ordering::Equal => return,
        };
        cx.announce(format!("{}: {}", w.en, what.to_lowercase()));
        let at = match &self.page {
            Page::Word(open) if *open == w.w => "ladder".to_string(),
            Page::Word(_) => return,
            _ => format!("w-{last}"),
        };
        cx.fx(Fx::Float { at, text: what, ink: if to > from { Ink::Ok } else { Ink::Bad } });
    }
}

ts_kit::applet!(App);
