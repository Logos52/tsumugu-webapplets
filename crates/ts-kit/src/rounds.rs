use crate::pick;
use crate::run::{Mark, Run, Stage};
use crate::screen::{self, dock, end, start, verdict};
use serde::de::DeserializeOwned;
use ts_core::prelude::*;

#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub right: bool,
    pub error: Option<ErrorType>,
    pub chosen: String,
    pub expected: String,
    pub word: String,
    pub focus: &'static str,
}

impl Answer {
    pub fn new(right: bool, chosen: impl Into<String>, expected: impl Into<String>) -> Answer {
        Answer {
            right,
            error: (!right).then_some(ErrorType::Form),
            chosen: chosen.into(),
            expected: expected.into(),
            word: String::new(),
            focus: "next",
        }
    }
    pub fn error(mut self, e: ErrorType) -> Self {
        self.error = (!self.right).then_some(e);
        self
    }
    pub fn word(mut self, w: &str) -> Self {
        self.word = w.into();
        self
    }
    pub fn focus(mut self, right: &'static str, wrong: &'static str) -> Self {
        self.focus = if self.right { right } else { wrong };
        self
    }
}

pub type Of<T> = RoundMsg<<T as Task>::Act>;

pub trait Task: Clone + 'static {
    type Item: Clone + std::fmt::Debug + PartialEq + Serialize + DeserializeOwned + 'static;
    type Act: Clone + 'static;

    const META: Meta;
    const CSS: &'static str;
    const LEAD: &'static str;
    const SIGN: &'static str;
    const SKILL: Skill = Skill::Grammar;
    const ROUND: usize = 8;
    const STATES: [&'static str; 2] = ["answering", "checked"];

    fn load(env: &Env) -> Result<Vec<Self>, Fault>;
    fn id(&self) -> &str;
    fn kind(&self) -> usize {
        0
    }
    fn letters(&self) -> String;
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        spread(all, past, rng, Self::ROUND)
    }
    fn fresh(&self, rng: &mut Rng) -> Self::Item;
    fn fits(&self, item: &Self::Item) -> bool;

    fn act(&self, item: &mut Self::Item, act: Self::Act, cx: &mut Cx<Of<Self>>) -> bool;
    fn ready(&self, item: &Self::Item) -> bool;
    fn judge(&self, item: &mut Self::Item) -> Answer;

    fn ask(&self, item: &Self::Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>>;
    fn checks(&self, _item: &Self::Item) -> bool {
        true
    }
    fn more(&self, _item: &Self::Item) -> Vec<Node<Of<Self>>> {
        vec![]
    }
    fn note(&self, _item: &Self::Item) -> String {
        String::new()
    }
    fn head(&self, _item: &Self::Item, right: bool) -> String {
        if right { "Right" } else { "Not quite" }.into()
    }
    fn why(&self, item: &Self::Item, right: bool) -> String;
    fn line(&self) -> Vec<Tok>;
    fn meaning(&self) -> String;
}

pub fn said<M>(vx: &Vx, label: &'static str, line: zh::Line) -> Node<M> {
    div().class("said").kid(span().class("muted").text(label)).kid(line.plain().view(vx).class("small"))
}

pub fn in_order<T: Task>(all: &[T], past: &BTreeMap<String, i32>, rng: &mut Rng, sets: usize) -> Vec<usize> {
    let mut of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, t) in all.iter().enumerate() {
        of.entry(t.kind()).or_default().push(i);
    }
    let mut of: Vec<Vec<usize>> = of.into_values().collect();
    rng.shuffle(&mut of);
    of.sort_by_key(|set| {
        let known: Vec<i32> = set.iter().filter_map(|i| past.get(all[*i].id()).copied()).collect();
        match known.iter().min() {
            None => 0,
            Some(n) if *n < 0 => *n,
            Some(n) => 1 + *n,
        }
    });
    of.into_iter().take(sets).flatten().collect()
}

pub fn spread<T: Task>(all: &[T], past: &BTreeMap<String, i32>, rng: &mut Rng, n: usize) -> Vec<usize> {
    let rank = |t: &T| match past.get(t.id()) {
        Some(n) if *n < 0 => *n,
        None => 0,
        Some(n) => 1 + *n,
    };
    let mut order: Vec<usize> = (0..all.len()).collect();
    rng.shuffle(&mut order);
    order.sort_by_key(|i| rank(&all[*i]));
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    let mut keyed: Vec<(i32, usize, usize)> = vec![];
    for i in order {
        let nth = seen.entry(all[i].kind()).or_default();
        keyed.push((rank(&all[i]), *nth, i));
        *nth += 1;
    }
    keyed.sort_by_key(|(r, nth, _)| (*r, *nth));
    keyed.truncate(n);
    rng.shuffle(&mut keyed);
    keyed.into_iter().map(|(_, _, i)| i).collect()
}

#[derive(Clone, Debug)]
pub enum RoundMsg<A> {
    Start,
    OnlyMissed,
    Do(A),
    Check,
    Next,
}

#[derive(Serialize, Deserialize)]
struct Saved<I> {
    run: Run,
    items: Vec<I>,
}

pub struct Rounds<T: Task> {
    pub all: Vec<T>,
    pub run: Run,
    pub items: Vec<T::Item>,
    next: Vec<(String, T::Item)>,
}

impl<T: Task> Rounds<T> {
    pub fn task(&self, id: &str) -> &T {
        self.all.iter().find(|t| t.id() == id).unwrap_or(&self.all[0])
    }
    pub fn now(&self) -> (&T::Item, &T) {
        (&self.items[self.run.at()], self.task(self.run.id()))
    }

    fn prepare(&mut self, cx: &mut Cx<Of<T>>) {
        let past = pick::record_of_items(&cx.store, T::META.slug);
        let picked = T::choose(&self.all, &past, &mut cx.rng);
        self.next = picked.iter().map(|i| (self.all[*i].id().to_string(), self.all[*i].fresh(&mut cx.rng))).collect();
        cx.letters(picked.iter().map(|i| self.all[*i].letters()).collect::<String>());
    }

    fn begin(&mut self, of: Vec<(String, T::Item)>, cx: &mut Cx<Of<T>>) {
        let (ids, items) = of.into_iter().unzip();
        self.run = Run::start(ids, cx.now);
        self.items = items;
    }

    fn check(&mut self, cx: &mut Cx<Of<T>>) {
        if self.run.stage != Stage::Ask || !self.now().1.ready(self.now().0) {
            return;
        }
        let at = self.run.at();
        let task = self.now().1.clone();
        let a = task.judge(&mut self.items[at]);
        let ms = self.run.judge(cx, if a.right { Mark::Right } else { Mark::Wrong }, a.focus);
        let r = Scored::new(self.run.id()).right(a.right).error(a.error).skill(T::SKILL).ms(ms);
        let r = if a.word.is_empty() { r } else { r.word(&a.word) };
        cx.result(r.with("chosen", a.chosen).with("expected", a.expected));
    }

    fn exercise(&self, vx: &Vx, told: bool) -> Node<Of<T>> {
        let (item, t) = self.now();
        let right = told.then(|| self.run.told() == Some(Mark::Right));
        let foot = match right {
            None => {
                let mut buttons = t.more(item);
                if t.checks(item) {
                    let check = btn("Check").class("go").id("check").key("go").hotkey("Enter").disabled(!t.ready(item));
                    buttons.push(check.on_click(RoundMsg::Check));
                }
                let note = t.note(item);
                when(!(note.is_empty() && buttons.is_empty()), || dock(note, buttons))
            }
            Some(right) => verdict(right, t.head(item, right))
                .kid(match t.why(item, right) {
                    why if why.is_empty() => empty(),
                    why => el("p").kid(zh::mixed(&why)),
                })
                .next(if self.run.is_last() { "See the result" } else { "Next" }, RoundMsg::Next)
                .view(),
        };
        let body = div().class("scene top").kid(t.ask(item, vx, right).key(self.run.at().to_string()));
        screen::scene(self.run.strip(), body, foot)
    }
}

impl<T: Task> Applet for Rounds<T> {
    type Msg = Of<T>;
    const META: Meta = T::META;
    const CSS: &'static str = T::CSS;

    fn init(cx: &mut Cx<Of<T>>, saved: Option<Value>) -> Result<Self, Fault> {
        let all = T::load(&cx.env)?;
        if all.is_empty() {
            return Err(Fault::pack(T::META.packs[0], "it holds nothing that this exercise can use"));
        }
        let mut app = Rounds { all, run: Run::default(), items: vec![], next: vec![] };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved<T::Item>>(v).ok())
            && s.items.len() == s.run.ids.len()
            && s.run.ids.iter().zip(&s.items).all(|(id, i)| app.all.iter().any(|t| t.id() == id && t.fits(i)))
            && (s.run.stage != Stage::Told || app.task(s.run.id()).ready(&s.items[s.run.at()]))
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Of<T>, cx: &mut Cx<Of<T>>) {
        match msg {
            RoundMsg::Start => {
                let next = std::mem::take(&mut self.next);
                self.begin(next, cx);
            }
            RoundMsg::OnlyMissed => {
                let ids: Vec<String> = self.run.missed().into_iter().map(String::from).collect();
                let again = ids.into_iter().map(|id| {
                    let item = self.task(&id).fresh(&mut cx.rng);
                    (id, item)
                });
                let again = again.collect();
                self.begin(again, cx);
            }
            RoundMsg::Do(act) => {
                if self.run.stage == Stage::Ask {
                    let (at, task) = (self.run.at(), self.now().1.clone());
                    if task.act(&mut self.items[at], act, cx) {
                        self.check(cx);
                    }
                }
            }
            RoundMsg::Check => self.check(cx),
            RoundMsg::Next => {
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Of<T>> {
        match self.run.stage {
            Stage::Idle => start(T::LEAD, RoundMsg::Start).sign(T::SIGN).view(),
            Stage::Done => {
                let row = |id: &str| {
                    let t = self.task(id);
                    div().kid(zh::line(&t.line()).view(vx).class("small")).kid(p(t.meaning()).class("muted"))
                };
                end(&self.run, RoundMsg::Start)
                    .review("Look at these again", self.run.missed().into_iter().map(row).collect())
                    .only_missed(RoundMsg::OnlyMissed)
                    .view()
            }
            stage => self.exercise(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => T::STATES[0],
            Stage::Told => T::STATES[1],
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), items: self.items.clone() })
    }
}
