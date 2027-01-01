use crate::feel;
use crate::pad::{Fetched, Glyphs};
use crate::painted::{Arrived, Gallery};
use crate::pick;
use crate::run::{Mark, Run, Stage};
use crate::screen::{self, Told, dock, end, start, verdict};
use serde::de::DeserializeOwned;
use ts_core::prelude::*;

const OTHER_VOICES: usize = 12;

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
    const HEARD: bool = false;

    const GRADED: bool = true;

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

    fn clips(&self, _item: &Self::Item, _env: &Env) -> Option<Vec<Clip>> {
        Some(vec![])
    }
    fn glyphs(&self) -> Option<&Rc<Glyphs>> {
        None
    }
    fn drawn(&self, _item: &Self::Item) -> Vec<String> {
        vec![]
    }
    fn gallery(&self) -> Option<&Rc<Gallery>> {
        None
    }
    fn shown(&self, _item: &Self::Item) -> Vec<String> {
        vec![]
    }
    fn opened(&self, _item: &mut Self::Item, _cx: &mut Cx<Of<Self>>) {}
    fn act(&self, item: &mut Self::Item, act: Self::Act, cx: &mut Cx<Of<Self>>) -> bool;
    fn told(&self, _item: &mut Self::Item, _cx: &mut Cx<Of<Self>>) {}
    fn after(&self, _item: &mut Self::Item, _act: Self::Act, _cx: &mut Cx<Of<Self>>) {}
    fn ready(&self, item: &Self::Item) -> bool;
    fn holds(&self, _item: &mut Self::Item, _cx: &mut Cx<Of<Self>>) -> bool {
        false
    }
    fn judge(&self, item: &mut Self::Item) -> Answer;

    fn ask(&self, item: &Self::Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>>;
    fn checks(&self, _item: &Self::Item) -> bool {
        true
    }
    fn check_name(&self, _item: &Self::Item) -> &'static str {
        "Check"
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
    fn whole(&self, _vx: &Vx) -> Node<Of<Self>> {
        empty()
    }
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
    of.sort_by_cached_key(|set| {
        let known: Vec<i32> = set.iter().filter_map(|i| past.get(all[*i].id()).copied()).collect();
        match known.iter().min() {
            None => 0,
            Some(n) if *n < 0 => *n,
            Some(n) => 1 + *n,
        }
    });
    of.into_iter().take(sets).flatten().collect()
}

pub fn need(past: &BTreeMap<String, i32>, id: &str) -> i32 {
    match past.get(id) {
        Some(n) if *n < 0 => *n,
        None => 0,
        Some(n) => 1 + *n,
    }
}

pub fn spread<T: Task>(all: &[T], past: &BTreeMap<String, i32>, rng: &mut Rng, n: usize) -> Vec<usize> {
    let rank = |t: &T| need(past, t.id());
    let mut order: Vec<usize> = (0..all.len()).collect();
    rng.shuffle(&mut order);
    order.sort_by_cached_key(|i| rank(&all[*i]));
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    let mut keyed: Vec<(i32, usize, usize)> = vec![];
    for i in order {
        let nth = seen.entry(all[i].kind()).or_default();
        keyed.push((rank(&all[i]), *nth, i));
        *nth += 1;
    }
    keyed.sort_by_cached_key(|(r, nth, _)| (*r, *nth));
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
    LeaveOut,
    Strokes(Fetched),
    Picture(Arrived),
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
    again: Vec<(String, T::Item)>,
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
        self.next = picked.iter().map(|i| (self.all[*i].id().to_string(), Self::made(&self.all[*i], cx))).collect();
        cx.letters(picked.iter().map(|i| self.all[*i].letters()).collect::<String>());
        let missed: Vec<String> = self.run.missed().into_iter().map(String::from).collect();
        self.again = missed.into_iter().map(|id| (id.clone(), Self::made(self.task(&id), cx))).collect();
        if T::HEARD {
            let env = cx.env.clone();
            self.next.retain(|(id, item)| self.all.iter().any(|t| t.id() == id && t.clips(item, &env).is_some()));
            self.load(cx, &self.next);
            self.load(cx, &self.again);
        }
        self.gather(cx, self.next.iter().chain(&self.again));
    }

    fn made(task: &T, cx: &mut Cx<Of<T>>) -> T::Item {
        let mut item = task.fresh(&mut cx.rng);
        let mut other = cx.rng.clone();
        for _ in 0..OTHER_VOICES {
            if !T::HEARD || task.clips(&item, &cx.env).is_some() {
                break;
            }
            item = task.fresh(&mut other);
        }
        item
    }

    fn load(&self, cx: &mut Cx<Of<T>>, of: &[(String, T::Item)]) {
        let env = cx.env.clone();
        cx.preload(of.iter().filter_map(|(id, item)| self.task(id).clips(item, &env)).flatten());
    }

    fn gather<'a>(&'a self, cx: &mut Cx<Of<T>>, of: impl Iterator<Item = &'a (String, T::Item)>) {
        let (mut drawn, mut shown) = (BTreeSet::new(), BTreeSet::new());
        for (id, item) in of {
            drawn.extend(self.task(id).drawn(item));
            shown.extend(self.task(id).shown(item));
        }
        if let Some(g) = self.all[0].glyphs() {
            g.gather(drawn.iter().map(String::as_str), cx, RoundMsg::Strokes);
        }
        if let Some(g) = self.all[0].gallery() {
            g.gather(shown, cx, RoundMsg::Picture);
        }
    }

    fn open(&mut self, cx: &mut Cx<Of<T>>) {
        let (at, task) = (self.run.at(), self.now().1.clone());
        if let Some(g) = task.gallery() {
            g.gather(task.shown(&self.items[at]).into_iter().collect(), cx, RoundMsg::Picture);
        }
        task.opened(&mut self.items[at], cx);
    }

    fn go_on(&mut self, cx: &mut Cx<Of<T>>) {
        if T::HEARD {
            cx.hush();
        }
        if self.run.next(cx, json!({})) { self.prepare(cx) } else { self.open(cx) }
    }

    fn begin(&mut self, of: Vec<(String, T::Item)>, cx: &mut Cx<Of<T>>) {
        let (ids, items) = of.into_iter().unzip();
        self.run = Run::start(ids, cx.now);
        self.items = items;
        self.open(cx);
    }

    fn check(&mut self, cx: &mut Cx<Of<T>>) {
        if self.run.stage != Stage::Ask || !self.now().1.ready(self.now().0) {
            return;
        }
        let at = self.run.at();
        let task = self.now().1.clone();
        if task.holds(&mut self.items[at], cx) {
            return;
        }
        let a = task.judge(&mut self.items[at]);
        let mark = if a.right { Mark::Right } else { Mark::Wrong };
        let ms = if T::GRADED {
            self.run.judge(cx, mark, a.focus)
        } else {
            feel::half(cx, a.focus);
            self.run.record(mark, cx.now)
        };
        let r = Scored::new(self.run.id()).right(a.right).error(a.error).skill(T::SKILL).ms(ms);
        let r = if a.word.is_empty() { r } else { r.word(&a.word) };
        cx.result(r.with("chosen", a.chosen).with("expected", a.expected));
        task.told(&mut self.items[at], cx);
    }

    fn exercise(&self, vx: &Vx, told: bool) -> Node<Of<T>> {
        let (item, t) = self.now();
        if T::HEARD && !told && t.clips(item, vx.env).is_none() {
            return screen::out_of_reach(vx, self.run.strip(), RoundMsg::LeaveOut);
        }
        if !told && t.gallery().is_some_and(|g| t.shown(item).iter().any(|id| !g.has(id))) {
            return screen::no_picture(vx, self.run.strip(), RoundMsg::LeaveOut);
        }
        let right = told.then(|| self.run.told() == Some(Mark::Right));
        let foot = match right {
            None => {
                let mut buttons = t.more(item);
                if t.checks(item) {
                    let check = btn(t.check_name(item)).class("go").id("check").key("go").hotkey("Enter").disabled(!t.ready(item));
                    buttons.push(check.on_click(RoundMsg::Check));
                }
                let note = t.note(item);
                when(!(note.is_empty() && buttons.is_empty()), || dock(note, buttons))
            }
            Some(right) => verdict(if T::GRADED { right.into() } else { Told::Info }, t.head(item, right))
                .kid(match t.why(item, right) {
                    why if why.is_empty() => empty(),
                    why => el("p").kid(zh::mixed(&why)),
                })
                .kid(t.whole(vx))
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
        let mut app = Rounds { all, run: Run::default(), items: vec![], next: vec![], again: vec![] };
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
        } else {
            let left: Vec<_> = app.run.ids.iter().cloned().zip(app.items.iter().cloned()).skip(app.run.at()).collect();
            if T::HEARD {
                app.load(cx, &left);
            }
            app.gather(cx, left.iter());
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
                let again = std::mem::take(&mut self.again);
                self.begin(again, cx);
            }
            RoundMsg::Do(act) if matches!(self.run.stage, Stage::Ask | Stage::Told) => {
                let (at, task) = (self.run.at(), self.now().1.clone());
                if self.run.stage == Stage::Told {
                    task.after(&mut self.items[at], act, cx);
                } else if task.act(&mut self.items[at], act, cx) {
                    self.check(cx);
                }
            }
            RoundMsg::Do(_) => {}
            RoundMsg::Check => self.check(cx),
            RoundMsg::LeaveOut => {
                self.run.record(Mark::Skip, cx.now);
                self.go_on(cx);
            }
            RoundMsg::Strokes(f) => {
                if let Some(g) = self.all[0].glyphs() {
                    let _ = g.take(f);
                }
            }
            RoundMsg::Picture(a) => {
                if let Some(g) = self.all[0].gallery() {
                    let _ = g.take(a);
                }
            }
            RoundMsg::Next => self.go_on(cx),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Of<T>> {
        match self.run.stage {
            Stage::Idle => {
                let there_are = !T::HEARD || !self.next.is_empty();
                start(T::LEAD, RoundMsg::Start).sign(T::SIGN).needs_recordings(vx, there_are).view()
            }
            Stage::Done => {
                let mut listed = BTreeSet::new();
                let row = |id: &str| {
                    let (line, meaning) = (self.task(id).line(), self.task(id).meaning());
                    let new = listed.insert((ts_packs::text(&line), meaning.clone()));
                    new.then(|| div().kid(zh::line(&line).view(vx).class("small")).kid(p("").class("muted").kid(zh::mixed(&meaning))))
                };
                let rows: Vec<_> = self.run.missed().into_iter().filter_map(row).collect();
                let page = end(&self.run, RoundMsg::Start);
                let page = if rows.is_empty() && !T::GRADED {
                    page.score("All done")
                } else if rows.is_empty() {
                    page
                } else {
                    page.score(format!("{} to look at again", rows.len()))
                };
                page.review("Look at these again", rows).only_missed(RoundMsg::OnlyMissed).view()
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
