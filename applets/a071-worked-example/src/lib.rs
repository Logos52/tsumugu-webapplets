use ts_kit::packs::{FadedSet, FadedStep, GrammarPack, bare, text};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Practice {
    pub id: String,
    pub set: usize,
    pub nth: usize,
    pub of: Rc<FadedSet>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub order: Vec<Vec<usize>>,
    pub picked: Vec<usize>,
}

impl Practice {
    fn steps(&self) -> &[FadedStep] {
        &self.of.items[self.nth].steps
    }
    pub fn given(&self) -> usize {
        self.steps().len().saturating_sub(self.nth)
    }
    fn solo(&self) -> bool {
        self.given() == 0
    }
    fn alone(&self) -> bool {
        self.nth > self.steps().len()
    }
    fn at(&self, item: &Item) -> usize {
        self.given() + item.picked.len()
    }
    fn choice(&self, step: usize, i: usize) -> String {
        let s = &self.steps()[step];
        if i == 0 { bare(&s.add) } else { s.wrong[i - 1].clone() }
    }
    fn picked_right(&self, item: &Item, k: usize) -> bool {
        item.picked.get(k).is_some_and(|i| item.order[k][*i] == 0)
    }
    fn part(&self, vx: &Vx, step: &FadedStep, class: &'static str) -> Node<Of<Self>> {
        let toks: Vec<Tok> = step.add.iter().filter(|t| !t.is_punct()).cloned().collect();
        span().class("bit").class(class).kid(zh::line(&toks).plain().view(vx))
    }
    fn row(&self, label: &'static str, class: &'static str, now: usize, cells: impl Iterator<Item = Node<Of<Self>>>) -> Node<Of<Self>> {
        let label = when(!self.solo(), || span().class("label").role("rowheader").text(label));
        let cells = cells.enumerate().map(|(k, c)| c.class("cell").class_if(k == now, "here"));
        div().class("row").class(class).role("row").kid(label).kids(cells)
    }
    fn table(&self, item: &Item, vx: &Vx, told: bool) -> Node<Of<Self>> {
        let (from, at) = (self.given(), self.at(item));
        let now = if told { usize::MAX } else { at };
        let cell = || div().role("cell");
        let heads = self.of.heads.iter().map(|h| div().role("columnheader").kid(zh::mixed(h)));
        let first = self.of.items[0].steps.iter();
        let first = first.map(|s| cell().kid(self.part(vx, s, "")).kid(span().class("means").text(s.en.clone())));
        let mine = self.steps().iter().enumerate().map(|(k, s)| {
            cell().kid(match k.checked_sub(from) {
                _ if k >= at => span().class("bit blank").kid(span().class("sr").text("Still missing")),
                Some(n) if self.picked_right(item, n) => self.part(vx, s, "good"),
                _ => self.part(vx, s, ""),
            })
        });
        let grid = div().class("grid").id("table").role("table").aria("The pattern and your sentence");
        let grid = grid
            .kid(when(!self.alone(), || self.row("", "heads", now, heads)))
            .kid(when(!self.solo(), || self.row("Example", "first", now, first).id("example")))
            .kid(self.row("Yours", "mine", now, mine));
        let rule = when(!self.solo(), || p("").class("rule").kid(zh::mixed(&self.of.rule)));
        div().class("pattern").class(&format!("of-{}", self.of.pattern)).class_if(!self.solo(), "full").kid(rule).kid(grid)
    }
}

impl Task for Practice {
    type Item = Item;
    type Act = usize;
    const META: Meta = Meta {
        no: 71,
        slug: "worked-example",
        title: "Step by step",
        how: "First you see a sentence built step by step. Then you finish the next ones, with one more step each time, until you build one alone.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "See how one sentence is built. Then finish the next ones yourself, one step more each time.";
    const SIGN: &'static str = "steps";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut sets = env.pack::<GrammarPack>("grammar")?.faded;
        sets.retain(|s| s.items.len() > 1 && s.items.iter().all(|i| i.steps.iter().all(|s| s.wrong.len() == 2 && !s.add.is_empty())));
        let of = |(set, of): (usize, Rc<FadedSet>)| {
            (1..of.items.len()).map(move |nth| Practice { id: format!("{}/{nth}", of.id), set, nth, of: of.clone() })
        };
        Ok(sets.into_iter().map(Rc::new).enumerate().flat_map(of).collect())
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        self.set
    }
    fn letters(&self) -> String {
        let of = |s: &FadedStep| format!("{}{}{}", text(&s.add), s.wrong.concat(), s.ask);
        let steps: String = self.steps().iter().chain(&self.of.items[0].steps).map(of).collect();
        steps + &self.of.rule + &self.of.heads.concat()
    }
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        in_order(all, past, rng, 1)
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let order = (self.given()..self.steps().len()).map(|_| {
            let mut of = vec![0, 1, 2];
            rng.shuffle(&mut of);
            of
        });
        Item { order: order.collect(), picked: vec![] }
    }
    fn fits(&self, item: &Item) -> bool {
        let n = self.steps().len() - self.given();
        let whole = |o: &Vec<usize>| o.len() == 3 && (0..3).all(|i| o.contains(&i));
        item.order.len() == n && item.order.iter().all(whole) && item.picked.len() <= n && item.picked.iter().all(|i| *i < 3)
    }
    fn act(&self, item: &mut Item, i: usize, cx: &mut Cx<Of<Self>>) -> bool {
        if i > 2 || self.ready(item) {
            return false;
        }
        item.picked.push(i);
        let right = self.picked_right(item, item.picked.len() - 1);
        if !self.ready(item) {
            cx.sfx(if right { Sfx::Right } else { Sfx::Wrong });
            cx.announce(if right { "Right. The next step." } else { "Not that one. The right part is in the sentence now." });
        }
        self.ready(item)
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.picked.len() == item.order.len()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let from = self.given();
        let said = |k: usize| self.choice(from + k, item.order[k][item.picked[k]]);
        let n = item.picked.len();
        let right = (0..n).all(|k| self.picked_right(item, k));
        let chosen: Vec<String> = (0..n).map(said).collect();
        let expected: Vec<String> = (0..n).map(|k| self.choice(from + k, 0)).collect();
        Answer::new(right, chosen.join(" "), expected.join(" ")).focus("next", "next")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let (from, at) = (self.given(), self.at(item));
        let goal = h2(self.of.items[self.nth].goal.clone()).class("goal");
        let task = div().class("task steps").kid(goal).kid(self.table(item, vx, told.is_some()));
        if told.is_some() {
            return task;
        }
        let last = item.picked.len().checked_sub(1);
        let slip = last.filter(|k| !self.picked_right(item, *k)).map(|k| {
            let (yours, right) = (self.choice(from + k, item.order[k][item.picked[k]]), self.choice(from + k, 0));
            let head = if self.alone() { "It is ".to_string() } else { format!("{}: ", self.of.heads[from + k]) };
            span().class("slip").kid(zh::mixed(&format!("{head}{right}, not {yours}. ")))
        });
        let mut list = options("The next part", RoundMsg::Do).cols(3);
        for i in &item.order[item.picked.len()] {
            let w = self.choice(at, *i);
            let toks: Vec<Tok> = vx.env.lex.segment(&w).into_iter().map(|s| Tok::new(&s.w)).collect();
            list = list.add(w, zh::line(&toks).plain().view(vx));
        }
        let ask = if self.alone() { "What comes next?" } else { &self.steps()[at].ask };
        task.kid(h2("").class("ask").kid(slip.unwrap_or_else(empty)).kid(zh::mixed(ask))).kid(list.view().key(at.to_string()))
    }
    fn why(&self, item: &Item, right: bool) -> String {
        let miss = (0..item.picked.len()).find(|k| !self.picked_right(item, *k)).filter(|_| !right);
        let tell = |k: usize| {
            let (at, yours) = (self.given() + k, item.order[k][item.picked[k]]);
            format!("You put {}, and it is {}.", self.choice(at, yours), self.choice(at, 0))
        };
        miss.map(tell).unwrap_or_default()
    }
    fn whole(&self, vx: &Vx) -> Node<Of<Self>> {
        zh::line(&self.of.items[self.nth].t).closed().view(vx)
    }
    fn line(&self) -> Vec<Tok> {
        self.of.items[self.nth].t.clone()
    }
    fn meaning(&self) -> String {
        self.of.items[self.nth].goal.clone()
    }
}

pub type App = Rounds<Practice>;

ts_kit::applet!(App);
