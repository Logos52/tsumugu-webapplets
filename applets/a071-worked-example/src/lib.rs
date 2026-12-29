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
    fn example(&self, vx: &Vx) -> Node<Of<Self>> {
        let first = &self.of.items[0];
        let steps = first.steps.iter().map(|s| el("li").kid(zh::mixed(&s.ask)).kid(self.part(vx, s, "")));
        div().class("example").id("example").kid(h3("An example")).kid(p(first.goal.clone()).class("goal")).kid(match self.nth {
            1 => el("ol").kids(steps),
            _ => div().class("bits").kids(first.steps.iter().map(|s| self.part(vx, s, ""))),
        })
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
        self.steps().iter().chain(&self.of.items[0].steps).map(of).collect()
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
        let steps = self.steps();
        let done = steps.iter().enumerate().take(at).map(|(k, s)| {
            let class = match k.checked_sub(from) {
                None => "",
                Some(k) if self.picked_right(item, k) => "good",
                Some(_) => "told",
            };
            self.part(vx, s, class)
        });
        let rest = (at..steps.len()).map(|k| span().class("bit blank").class_if(k == at, "now"));
        let sentence = div().class("bits mine").id("mine").kids(done).kids(rest);
        let mut task = div().class("task").kid(when(told.is_none() && self.nth < 4, || self.example(vx)));
        task = task.kid(p(self.of.items[self.nth].goal.clone()).class("meaning")).kid(sentence);
        if told.is_some() {
            return task.kid(div().class("model").kid(zh::line(&self.of.items[self.nth].t).view(vx)));
        }
        let last = item.picked.len().checked_sub(1);
        let slip = last.filter(|k| !self.picked_right(item, *k)).map(|k| {
            let (yours, right) = (self.choice(from + k, item.order[k][item.picked[k]]), self.choice(from + k, 0));
            el("p").class("slip").kid(zh::mixed(&format!("Not {yours}. It is {right}.")))
        });
        let mut long = false;
        let mut list = options("The next part", RoundMsg::Do).cols(3);
        for i in &item.order[item.picked.len()] {
            let w = self.choice(at, *i);
            let toks: Vec<Tok> = vx.env.lex.segment(&w).into_iter().map(|s| Tok::new(&s.w)).collect();
            long |= w.chars().count() > 4;
            list = list.add(w, zh::line(&toks).plain().view(vx));
        }
        let ask = if self.alone() { "What comes next?".to_string() } else { steps[at].ask.clone() };
        task.kid(slip.unwrap_or_else(empty))
            .kid(h2("").class("ask").kid(zh::mixed(&ask)))
            .kid(list.view().class_if(long, "long").key(at.to_string()))
    }
    fn why(&self, item: &Item, right: bool) -> String {
        let miss = (0..item.picked.len()).find(|k| !self.picked_right(item, *k)).filter(|_| !right);
        let tell = |k: usize| {
            let (at, yours) = (self.given() + k, item.order[k][item.picked[k]]);
            format!("You put {}, and it is {}. {}", self.choice(at, yours), self.choice(at, 0), self.steps()[at].ask)
        };
        miss.map(tell).unwrap_or_default()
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
