//! Unit mastery map: every skill is a square whose four quarters fill as the answers of the
//! other applets show that it is known. This applet asks nothing itself.

mod look;
pub mod map;

pub use map::*;
use ts_kit::prelude::*;

/// Lessons shown at first, and how many more each press adds.
pub const PAGE: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Start,
    Map,
    /// The key of the skill that is open.
    Skill(String),
}

/// What the learner tried on the example: which skill, when, right, after a hint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Example {
    pub since: f64,
    pub tried: Vec<(String, f64, bool, bool)>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    page: Page,
    shown: usize,
    example: Option<Example>,
    kept: Kept,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { page: Page::Start, shown: PAGE, example: None, kept: Kept::default() }
    }
}

pub struct App {
    pub page: Page,
    pub map: Map,
    shown: usize,
    pub example: Option<Example>,
    /// The learner's own answers by skill.
    pub own: Answers,
    sample: Answers,
    /// The skill that changed last while the map was open, and what happened.
    news: Option<(String, String)>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Example,
    Leave,
    More,
    /// Moves the focus.
    Go(String),
    Skill(String),
    Back,
    /// Right, and after a hint.
    Try(bool, bool),
}

impl App {
    /// The answers on the screen: the learner's own, or those of the example.
    pub fn answers(&self) -> &Answers {
        if self.example.is_some() { &self.sample } else { &self.own }
    }
    pub fn level(&self, key: &str) -> usize {
        self.answers().get(key).map_or(0, |a| level(a))
    }
    fn make_example(&mut self, env: &Env) {
        let Some(x) = &self.example else { return };
        self.sample = example(&self.map, env, x.since);
        for (k, at, right, hint) in &x.tried {
            self.sample.entry(k.clone()).or_default().push(Answer { at: *at, right: *right, hint: *hint, ..Answer::default() });
        }
    }
    fn turn(&mut self, page: Page, cx: &mut Cx<Msg>) {
        self.page = page;
        self.news = None;
        cx.sfx(Sfx::Whoosh);
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 53,
        slug: "unit-mastery-map",
        title: "Unit mastery map",
        how: "Every square is a skill. Its four quarters fill as your answers in the other applets show that you know it: attempted, familiar, proficient, mastered. Press a skill to see your results over time.",
        packs: &["lessons", "patterns"],
        states: &["idle", "map-view", "skill-detail", "error"],
        note: "",
    };
    const CSS: &'static str = look::CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let s: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let map = Map::new(&cx.env)?;
        let own = map.read(&cx.store.log(), &s.kept);
        let mut app = App { page: s.page, map, shown: s.shown.max(PAGE), example: s.example, own, sample: Answers::default(), news: None };
        app.make_example(&cx.env);
        if matches!(&app.page, Page::Skill(k) if app.map.find(k).is_none()) || app.page == Page::Start && !app.own.is_empty() {
            app.page = Page::Map;
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        match msg {
            Msg::Open => {
                self.turn(Page::Map, cx);
                cx.focus("t-0-0");
            }
            Msg::Example => {
                self.example = Some(Example { since: cx.now, tried: vec![] });
                self.make_example(&env);
                self.turn(Page::Map, cx);
                cx.focus("leave");
            }
            Msg::Leave => {
                self.example = None;
                self.turn(if self.own.is_empty() { Page::Start } else { Page::Map }, cx);
            }
            Msg::More => self.shown += PAGE,
            Msg::Go(id) => cx.focus(id),
            Msg::Skill(k) => {
                self.turn(Page::Skill(k), cx);
                cx.focus("back");
            }
            Msg::Back => {
                let from = std::mem::take(&mut self.page);
                self.turn(Page::Map, cx);
                if let Page::Skill(k) = from
                    && let Some(id) = self.id(&k)
                {
                    cx.focus(id);
                }
            }
            Msg::Try(right, hint) => {
                let Page::Skill(k) = self.page.clone() else { return };
                let Some(x) = &mut self.example else { return };
                x.tried.push((k.clone(), cx.now, right, hint));
                let list = self.sample.entry(k.clone()).or_default();
                let before = level(list);
                list.push(Answer { at: cx.now, right, hint, ..Answer::default() });
                let now = level(list);
                let what = look::moved(before, now).unwrap_or_else(|| format!("The level stays {}.", LEVELS[now].to_lowercase()));
                self.news = Some((k, what));
                cx.sfx(match now.cmp(&before) {
                    std::cmp::Ordering::Greater if now == 4 => Sfx::Level,
                    std::cmp::Ordering::Greater => Sfx::Combo(2 * now as u8),
                    std::cmp::Ordering::Less => Sfx::Wrong,
                    std::cmp::Ordering::Equal => Sfx::Tap,
                });
                cx.buzz(12);
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match &self.page {
            Page::Start => look::first(vx),
            Page::Map => self.view_map(),
            Page::Skill(k) => self.map.find(k).map_or_else(empty, |s| self.view_skill(vx, s)),
        }
    }

    fn state(&self) -> &'static str {
        match self.page {
            Page::Start => "idle",
            Page::Map => "map-view",
            Page::Skill(_) => "skill-detail",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { page: self.page.clone(), shown: self.shown, example: self.example.clone(), kept: keep(&self.own) })
    }

    fn store_changed(&mut self, cx: &mut Cx<Msg>) {
        let old = std::mem::take(&mut self.own);
        self.own = self.map.read(&cx.store.log(), &keep(&old));
        if self.own == old {
            return;
        }
        // The learner's own results take the place of the example and of the start screen.
        if self.example.take().is_some() || self.page == Page::Start {
            self.page = Page::Map;
        }
        let count = |a: &Answers, k: &str| a.get(k).map_or(0, Vec::len);
        let all = self.map.groups.iter().flat_map(|g| &g.skills);
        let changed = all.filter(|s| count(&old, &s.key) != count(&self.own, &s.key));
        // A skill whose level changed says more than one that only has one more answer.
        let news = changed.map(|s| (s, old.get(&s.key).map_or(0, |a| level(a)), self.level(&s.key))).max_by_key(|(_, a, b)| a.abs_diff(*b));
        let Some((s, before, now)) = news else { return };
        let what = look::moved(before, now).unwrap_or_else(|| format!("One more answer. The level stays {}.", LEVELS[now].to_lowercase()));
        let key = s.key.clone();
        let at = match &self.page {
            Page::Skill(k) if *k == key => Some("big".to_string()),
            Page::Skill(_) => None,
            _ => self.id(&key),
        };
        if let (Some(at), true) = (at, before != now) {
            cx.fx(Fx::Float { at, text: LEVELS[now].into(), ink: if now > before { Ink::Ok } else { Ink::Bad } });
        }
        self.news = Some((key, what));
    }
}

ts_kit::applet!(App);
