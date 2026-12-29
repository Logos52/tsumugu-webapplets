use ts_kit::packs::{DrillPack, ExpandStep, bare, text};
use ts_kit::places::with;
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Step {
    pub id: String,
    pub set: usize,
    pub from: Vec<Tok>,
    pub of: ExpandStep,
}

impl Step {
    fn longer(&self, at: usize) -> Vec<Tok> {
        with(&self.from, &self.of.add, at)
    }
    fn usual(&self) -> usize {
        self.of.gaps.iter().copied().find(|at| bare(&self.longer(*at)) == bare(&self.of.t)).unwrap_or(self.of.gaps[0])
    }
    fn shown(&self, vx: &Vx, at: usize) -> Node<Of<Self>> {
        let mark = |k: usize| if k == at { "hit" } else { "" };
        zh::line(&self.longer(at)).mark(&mark).view(vx).id("longer")
    }
}

impl Task for Step {
    type Item = Option<usize>;
    type Act = usize;
    const META: Meta = Meta {
        no: 45,
        slug: "expansion-drill",
        title: "Make it longer",
        how: "A short sentence grows by one part at a time. Press the place where the new part goes, or drag it there, then press Check.",
        packs: &["drills"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/places.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "A short sentence grows, one part at a time. Find the place where each new part goes.";
    const SIGN: &'static str = "longer";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut all = vec![];
        for (set, e) in env.pack::<DrillPack>("drills")?.expansion.into_iter().enumerate() {
            let mut from = e.base;
            for (i, of) in e.steps.into_iter().enumerate() {
                let next = of.t.clone();
                all.push(Step { id: format!("{}/{}", e.id, i + 1), set, from, of });
                from = next;
            }
        }
        Ok(all)
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        self.set
    }
    fn letters(&self) -> String {
        format!("{}{}{}", text(&self.of.t), self.of.add.w, self.of.why)
    }
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        in_order(all, past, rng, 2)
    }
    fn fresh(&self, _rng: &mut Rng) -> Option<usize> {
        None
    }
    fn fits(&self, item: &Option<usize>) -> bool {
        item.is_none_or(|at| at < self.from.len())
    }
    fn act(&self, item: &mut Option<usize>, at: usize, cx: &mut Cx<Of<Self>>) -> bool {
        if at < self.from.len() {
            *item = Some(at);
            cx.sfx(Sfx::Drop);
            cx.focus("check");
        }
        false
    }
    fn ready(&self, item: &Option<usize>) -> bool {
        item.is_some()
    }
    fn judge(&self, item: &mut Option<usize>) -> Answer {
        let at = item.unwrap_or(0);
        Answer::new(self.of.gaps.contains(&at), text(&self.longer(at)), text(&self.of.t)).error(ErrorType::Order).focus("longer", "yours")
    }

    fn ask(&self, item: &Option<usize>, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let add = &self.of.add;
        let part = |n: Node<Of<Self>>| div().class("add").kid(n).id("add");
        let face = zh::chars(&add.w, &vx.env.lex.syllables(add), vx.ruby).zh();
        let (line, ask, below) = match told {
            None => {
                let line = places(&self.from).first().held(*item, Some(add)).lit(item.is_none());
                let line = line.view(vx, RoundMsg::Do, |_, at| Some(RoundMsg::Do(at)));
                let tile = part(div().class("tile").class_if(item.is_some(), "used").kid(face).drag("add"));
                (line, tile, empty())
            }
            Some(right) => {
                let at = item.filter(|_| right).unwrap_or(self.usual());
                let also = self.of.gaps.iter().find(|g| **g != at);
                let miss = |k: usize| if Some(k) == *item { "miss" } else { "" };
                let hit = |k: usize| if Some(&k) == also { "hit" } else { "" };
                let yours = item.map(|at| self.longer(at)).unwrap_or_default();
                let other = also.map(|at| self.longer(*at)).unwrap_or_default();
                let below = div()
                    .class("lines")
                    .kid(when(!right, || said(vx, "Your sentence:", zh::line(&yours).mark(&miss)).id("yours")))
                    .kid(when(also.is_some(), || said(vx, "Also right:", zh::line(&other).mark(&hit))));
                (self.shown(vx, at), empty(), below)
            }
        };
        let head = match told {
            None => "Where does this part go?",
            Some(true) => "The sentence is longer now",
            Some(false) => "The right sentence",
        };
        div()
            .class("task")
            .kid(h2(head).class("ask"))
            .kid(ask)
            .kid(div().class("sentence").kid(line))
            .kid(p(self.of.en.clone()).class("means"))
            .kid(below)
    }
    fn why(&self, _item: &Option<usize>, _right: bool) -> String {
        self.of.why.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.of.t.clone()
    }
    fn meaning(&self) -> String {
        self.of.en.clone()
    }
}

pub type App = Rounds<Step>;

ts_kit::applet!(App);
