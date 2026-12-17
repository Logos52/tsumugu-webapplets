//! Writing progress map: a wall of practice cells with red model characters. A character
//! fills with ink as the learner can trace it, copy it and write it from memory. The results
//! come from the other applets; this one asks nothing itself.

mod look;
pub mod wall;

use ts_kit::prelude::*;
pub use wall::*;

/// Characters shown in a group at first, and how many more each press adds.
pub const PAGE: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Start,
    Wall,
    /// The character that is open.
    One(String),
}

/// Which characters the wall shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Only {
    #[default]
    All,
    /// With a result, but not finished.
    Started,
    /// All three steps done.
    Finished,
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
    only: Only,
    shown: usize,
    example: Option<Example>,
    kept: Records,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { page: Page::Start, only: Only::All, shown: PAGE, example: None, kept: Records::new() }
    }
}

pub struct App {
    pub page: Page,
    pub wall: Wall,
    pub only: Only,
    shown: usize,
    pub example: Option<Example>,
    /// The learner's own results.
    pub own: Records,
    sample: Records,
    /// The character that got the last result while the wall was open, and what happened.
    news: Option<(String, String)>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Example,
    Leave,
    Only(Only),
    More,
    /// Moves the focus.
    Go(String),
    One(String),
    Back,
    Try(usize, bool),
}

impl App {
    /// The results on the screen: the learner's own, or those of the example.
    pub fn records(&self) -> &Records {
        if self.example.is_some() { &self.sample } else { &self.own }
    }
    /// The results of one character, oldest first.
    pub fn list(&self, c: &str) -> &[Entry] {
        self.records().get(c).map_or(&[], |l| l.as_slice())
    }
    fn make_example(&mut self) {
        let Some(x) = &self.example else { return };
        self.sample = example(&self.wall, x.since);
        for (c, e) in &x.tried {
            self.sample.entry(c.clone()).or_default().push(e.clone());
        }
    }
    fn turn(&mut self, page: Page, cx: &mut Cx<Msg>) {
        self.page = page;
        self.news = None;
        cx.sfx(Sfx::Whoosh);
    }
    /// All three steps are done: the teacher's seal, as on finished homework.
    fn finish(cx: &mut Cx<Msg>, at: &str) {
        cx.sfx(Sfx::Level);
        cx.fx(Fx::Stamp { at: at.into(), text: "甲上" });
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 114,
        slug: "writing-progress-map",
        title: "Writing progress map",
        how: "Every cell holds a red model character. It fills with ink as your results in the other applets show that you can trace it, copy it and write it from memory. Press a character to see its history.",
        packs: &["writing", "strokes/index"],
        states: &["idle", "map-view", "detail", "error"],
        note: "",
    };
    const CSS: &'static str = look::CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let s: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let own = read(&cx.store.log(), &s.kept);
        let mut app = App {
            page: s.page,
            wall: Wall::new(&cx.env, &own)?,
            only: s.only,
            shown: s.shown.max(PAGE),
            example: s.example,
            own,
            sample: Records::new(),
            news: None,
        };
        app.make_example();
        if matches!(&app.page, Page::One(c) if app.wall.find(c).is_none()) || app.page == Page::Start && !app.own.is_empty() {
            app.page = Page::Wall;
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Open => {
                self.turn(Page::Wall, cx);
                cx.focus("c-0-0");
            }
            Msg::Example => {
                self.example = Some(Example { since: cx.now, tried: vec![] });
                self.make_example();
                (self.only, self.shown) = (Only::All, PAGE);
                self.turn(Page::Wall, cx);
                cx.focus("leave");
            }
            Msg::Leave => {
                self.example = None;
                (self.only, self.shown) = (Only::All, PAGE);
                self.turn(if self.own.is_empty() { Page::Start } else { Page::Wall }, cx);
            }
            Msg::Only(o) => {
                (self.only, self.shown) = (o, PAGE);
                cx.sfx(Sfx::Tap);
            }
            Msg::More => self.shown += PAGE,
            Msg::Go(id) => cx.focus(id),
            Msg::One(c) => {
                self.turn(Page::One(c), cx);
                cx.focus("back");
            }
            Msg::Back => {
                let from = std::mem::take(&mut self.page);
                self.turn(Page::Wall, cx);
                if let Page::One(c) = from
                    && let Some(id) = self.id(&c)
                {
                    cx.focus(id);
                }
            }
            Msg::Try(step, right) => {
                let Page::One(c) = self.page.clone() else { return };
                let Some(x) = &mut self.example else { return };
                let e = Entry { at: cx.now, step, right, by: String::new(), error: None };
                x.tried.push((c.clone(), e.clone()));
                let list = self.sample.entry(c.clone()).or_default();
                let before = done(list);
                list.push(e);
                let now = done(list);
                self.news = Some((c, look::what(step, right, before, now)));
                cx.buzz(12);
                match now.cmp(&before) {
                    std::cmp::Ordering::Greater if now == 3 => Self::finish(cx, "big"),
                    std::cmp::Ordering::Greater => cx.sfx(Sfx::Combo(2 * now as u8)),
                    std::cmp::Ordering::Less => cx.sfx(Sfx::Wrong),
                    std::cmp::Ordering::Equal => cx.sfx(Sfx::Tap),
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match &self.page {
            Page::Start => look::first(vx),
            Page::Wall => self.view_wall(vx),
            Page::One(c) => self.wall.find(c).map_or_else(empty, |s| self.view_one(vx, s)),
        }
    }

    fn state(&self) -> &'static str {
        match self.page {
            Page::Start => "idle",
            Page::Wall => "map-view",
            Page::One(_) => "detail",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { page: self.page.clone(), only: self.only, shown: self.shown, example: self.example.clone(), kept: keep(&self.own) })
    }

    fn store_changed(&mut self, cx: &mut Cx<Msg>) {
        let old = std::mem::take(&mut self.own);
        self.own = read(&cx.store.log(), &keep(&old));
        let last = |l: Option<&Vec<Entry>>| l.and_then(|l| l.last().cloned());
        let new = self.own.iter().filter(|(c, l)| last(Some(l)) != last(old.get(*c)));
        let Some((c, list)) = new.max_by(|a, b| a.1[a.1.len() - 1].at.total_cmp(&b.1[b.1.len() - 1].at)) else { return };
        let (c, e, now) = (c.clone(), list[list.len() - 1].clone(), done(list));
        let before = old.get(&c).map_or(0, |l| done(l));
        // A character that was not on the wall before gets its cell.
        if self.wall.find(&c).is_none()
            && let Ok(w) = Wall::new(&cx.env.clone(), &self.own)
        {
            self.wall = w;
        }
        // The learner's own results take the place of the example and of the start screen.
        if self.example.take().is_some() || self.page == Page::Start {
            self.page = Page::Wall;
            self.only = Only::All;
        }
        self.news = Some((c.clone(), look::what(e.step, e.right, before, now)));
        let at = match &self.page {
            Page::One(open) if *open == c => Some("big".to_string()),
            Page::One(_) => None,
            _ => self.id(&c),
        };
        if let (Some(at), true) = (at, now == 3 && before < 3) {
            Self::finish(cx, &at);
        }
    }
}

ts_kit::applet!(App);
