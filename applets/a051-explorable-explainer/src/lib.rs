use ts_kit::packs::{DrillPack, Explorer, ExplorerView, text};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Machine(pub Rc<Explorer>);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub set: Vec<usize>,
    pub goal: usize,
    pub asked: bool,
    #[serde(default)]
    pub before: Vec<usize>,
}

#[derive(Clone, Debug)]
pub enum Act {
    Turn(usize, usize),
    Ask,
}

impl Machine {
    pub fn view_of(&self, set: &[usize]) -> &ExplorerView {
        self.0.views.iter().find(|v| v.set == set).unwrap_or(&self.0.views[0])
    }
    pub fn goal(&self, item: &Item) -> &ExplorerView {
        &self.0.views[item.goal]
    }
    fn must(&self, goal: &ExplorerView) -> Option<String> {
        let words = |en: &str| {
            let mut all: Vec<String> = en.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
            all.sort();
            all
        };
        let twin = self.0.views.iter().find(|v| words(&v.en) == words(&goal.en) && v.set != goal.set)?;
        let at = (0..goal.set.len()).find(|c| twin.set[*c] != goal.set[*c])?;
        let c = &self.0.controls[at];
        Some(format!("{}: {}", c.label, c.options[goal.set[at]]))
    }
    fn differs(&self, now: &ExplorerView, old: &ExplorerView) -> Vec<usize> {
        let mut left: Vec<&str> = old.t.iter().map(|t| t.w.as_str()).collect();
        let mut out = vec![];
        for (k, t) in now.t.iter().enumerate().filter(|(_, t)| !t.is_punct()) {
            match left.iter().position(|w| *w == t.w) {
                Some(i) => {
                    left.remove(i);
                }
                None => out.push(k),
            }
        }
        if out.is_empty() && now.set != old.set {
            let moved = |k: &usize| old.t.get(*k).is_none_or(|t| t.w != now.t[*k].w) && !now.t[*k].is_punct();
            out = (0..now.t.len()).filter(moved).take(1).collect();
        }
        out
    }
}

impl Task for Machine {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 51,
        slug: "explorable-explainer",
        title: "See what changes",
        how: "Turn the switches and watch the sentence and its meaning change. When you have seen enough, press Ask me: then you get a meaning and turn the switches until the sentence says it.",
        packs: &["drills"],
        states: &["idle", "exploring", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Turn one switch and watch what it does to the sentence. Then make the sentence say what you want.";
    const SIGN: &'static str = "change";
    const ROUND: usize = 5;
    const STATES: [&'static str; 2] = ["exploring", "checked"];

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let sound = |e: &Explorer| {
            let fits =
                |v: &ExplorerView| v.set.len() == e.controls.len() && v.set.iter().zip(&e.controls).all(|(i, c)| *i < c.options.len());
            e.views.len() > 1 && e.views.iter().all(fits)
        };
        Ok(env.pack::<DrillPack>("drills")?.explorers.into_iter().filter(sound).map(|e| Machine(Rc::new(e))).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn letters(&self) -> String {
        let labels = self.0.controls.iter().flat_map(|c| c.options.iter().chain([&c.label])).cloned().collect::<String>();
        self.0
            .views
            .iter()
            .map(|v| format!("{}{}", text(&v.t), v.note))
            .chain([self.0.title.clone(), self.0.intro.clone(), labels])
            .collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let set = self.0.views[0].set.clone();
        Item { before: set.clone(), set, goal: 1 + rng.below(self.0.views.len() - 1), asked: false }
    }
    fn fits(&self, item: &Item) -> bool {
        let good = |set: &[usize]| self.0.views.iter().any(|v| v.set == set);
        good(&item.set) && good(&item.before) && item.goal < self.0.views.len()
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Turn(c, o) if self.0.controls.get(c).is_some_and(|c| o < c.options.len()) => {
                cx.sfx(Sfx::Tap);
                item.before = item.set.clone();
                item.set[c] = o;
            }
            Act::Ask if !item.asked => {
                cx.sfx(Sfx::Pick);
                item.asked = true;
                if item.set == self.goal(item).set {
                    item.set = self.0.views.iter().find(|v| v.set != self.goal(item).set).map_or(item.set.clone(), |v| v.set.clone());
                }
                item.before = item.set.clone();
                cx.focus("goal");
            }
            _ => {}
        }
        false
    }
    fn checks(&self, item: &Item) -> bool {
        item.asked
    }
    fn more(&self, item: &Item) -> Vec<Node<Of<Self>>> {
        if item.asked {
            return vec![];
        }
        vec![btn("Ask me").class("go").id("ask").key("go").hotkey("Enter").on_click(RoundMsg::Do(Act::Ask))]
    }
    fn note(&self, item: &Item) -> String {
        if item.asked { "" } else { "Turn every switch once, then try it yourself." }.into()
    }
    fn ready(&self, item: &Item) -> bool {
        item.asked
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let (now, goal) = (self.view_of(&item.set), self.goal(item));
        Answer::new(item.set == goal.set, text(&now.t), text(&goal.t)).error(ErrorType::Meaning)
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let (now, old, goal) = (self.view_of(&item.set), self.view_of(&item.before), self.goal(item));
        let shown = if told.is_some() { goal } else { now };
        let new = if told.is_some() { vec![] } else { self.differs(now, old) };
        let mark = |k: usize| if new.contains(&k) { "mark" } else { "" };
        let line = zh::line(&shown.t).mark(&mark);
        let line = if item.asked && told.is_none() { line.plain().view(vx) } else { line.view(vx) };
        let head = if item.asked && told.is_none() { h2("Make the sentence say this") } else { h2("").kid(zh::mixed(&self.0.title)) };
        let must = self.must(goal).filter(|_| item.asked);
        let aim = when(item.asked, || {
            div()
                .class("goal")
                .id("goal")
                .attr("tabindex", "-1")
                .kid(p(goal.en.clone()).class("meaning"))
                .kid(must.map_or_else(empty, |m| p("").class("muted").kid(zh::mixed(&m))))
        });
        let about = when(!item.asked, || {
            div().class("about").kid(p(now.en.clone()).class("meaning")).kid(p("").class("note-now").kid(zh::mixed(&now.note)))
        });
        let switches = self.0.controls.iter().enumerate().map(|(c, control)| {
            let on = if told.is_some() { goal.set[c] } else { item.set[c] };
            let seg = control.options.iter().enumerate().map(|(o, label)| {
                btn("")
                    .aria(label.clone())
                    .kid(zh::mixed(label))
                    .id(format!("turn-{c}-{o}"))
                    .pressed(on == o)
                    .disabled(told.is_some())
                    .on_click(RoundMsg::Do(Act::Turn(c, o)))
            });
            div()
                .class("set")
                .role("group")
                .aria(control.label.clone())
                .kid(h3("").kid(zh::mixed(&control.label)))
                .kid(div().class("seg").kids(seg))
        });
        div()
            .class("task")
            .kid(head.class("ask"))
            .kid(aim)
            .kid(div().class("whole").kid(line))
            .kid(about)
            .kid(div().class("switches").kids(switches))
    }
    fn head(&self, item: &Item, right: bool) -> String {
        let _ = item;
        if right { "Right" } else { "It has to be like this" }.into()
    }
    fn why(&self, item: &Item, right: bool) -> String {
        let note = self.goal(item).note.clone();
        if right {
            return note;
        }
        format!("{note} Yours said: {}", self.view_of(&item.set).en)
    }
    fn line(&self) -> Vec<Tok> {
        self.0.views[0].t.clone()
    }
    fn meaning(&self) -> String {
        self.0.title.clone()
    }
}

pub type App = Rounds<Machine>;

ts_kit::applet!(App);
