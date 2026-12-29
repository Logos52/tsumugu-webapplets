use ts_kit::packs::{SentencePack, text};
use ts_kit::prelude::*;

const WORDS: usize = 2;

#[derive(Clone, Debug)]
pub struct Use {
    pub id: String,
    pub set: usize,
    pub w: String,
    pub senses: Vec<String>,
    pub t: Vec<Tok>,
    pub en: String,
    pub sense: usize,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub chosen: Option<usize>,
}

impl Task for Use {
    type Item = Item;
    type Act = usize;
    const META: Meta = Meta {
        no: 21,
        slug: "one-word-many-sentences",
        title: "One word, many meanings",
        how: "Read the sentence and pick what the marked word means in it. The same word comes back in other sentences with other meanings.",
        packs: &["sentences"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Some small words have many meanings. Read the sentence and pick the one that fits.";
    const SIGN: &'static str = "eye";
    const SKILL: Skill = Skill::Recognise;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let sets = env.pack::<SentencePack>("sentences")?.senses;
        let of = |(set, s): (usize, ts_kit::packs::SenseSet)| {
            let (w, senses) = (s.w, s.senses);
            s.uses.into_iter().enumerate().map(move |(n, u)| Use {
                id: format!("{w}-{n}"),
                set,
                w: w.clone(),
                senses: senses.clone(),
                t: u.t,
                en: u.en,
                sense: u.sense,
                why: u.why,
            })
        };
        Ok(sets.into_iter().enumerate().flat_map(of).filter(|u| u.sense < u.senses.len() && u.t.iter().any(|t| t.w == u.w)).collect())
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        self.set
    }
    fn letters(&self) -> String {
        format!("{}{}", text(&self.t), self.why)
    }
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        in_order(all, past, rng, WORDS)
    }
    fn fresh(&self, _rng: &mut Rng) -> Item {
        Item::default()
    }
    fn fits(&self, item: &Item) -> bool {
        item.chosen.is_none_or(|c| c < self.senses.len())
    }
    fn act(&self, item: &mut Item, i: usize, _cx: &mut Cx<Of<Self>>) -> bool {
        item.chosen = Some(i).filter(|i| *i < self.senses.len());
        item.chosen.is_some()
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.chosen.is_some()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let sense = |i: usize| self.senses[i].as_str();
        let chosen = item.chosen.unwrap_or(0);
        Answer::new(chosen == self.sense, sense(chosen), sense(self.sense)).error(ErrorType::Meaning).word(&self.w)
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let here = |k: usize| if self.t[k].w == self.w { "mark" } else { "" };
        let line = zh::line(&self.t).mark(&here);
        let line = if told.is_some() { line.view(vx) } else { line.plain().view(vx) };
        let mut list = options("Meanings", RoundMsg::Do).cols(if self.senses.len() == 3 { 1 } else { 2 }).chosen(item.chosen);
        for s in &self.senses {
            list = list.words(s.clone());
        }
        if told.is_some() {
            list = list.reveal(&[self.sense]);
        }
        div()
            .class("task")
            .kid(h2("").class("ask").kid(zh::mixed(&format!("What does {} mean here?", self.w))))
            .kid(div().class("whole").kid(line).kid(p(if told.is_some() { self.en.clone() } else { String::new() }).class("means")))
            .kid(list.view())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        self.why.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.t.clone()
    }
    fn meaning(&self) -> String {
        self.en.clone()
    }
}

pub type App = Rounds<Use>;

ts_kit::applet!(App);
