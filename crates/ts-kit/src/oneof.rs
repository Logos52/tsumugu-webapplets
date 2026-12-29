use crate::options::options;
use crate::pick;
use crate::rounds::{Answer, Of, RoundMsg, Task, spread};
use ts_core::prelude::*;

pub type Picked = RoundMsg<usize>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub of: Vec<String>,
    pub chosen: Option<usize>,
}

impl Offer {
    pub fn picked(&self) -> &str {
        self.chosen.and_then(|i| self.of.get(i)).map_or("", String::as_str)
    }
}

pub fn gapped<M>(vx: &Vx, t: &[Tok], at: usize) -> Node<M> {
    let n = t[at].w.chars().count();
    let hole = span().class("missing").style(format!("--n:{n}")).kid(span().class("sr").attr("lang", "en").text("blank"));
    let part = |t: &[Tok]| zh::line(t).plain().view(vx);
    span().class("line gapped").zh().kid(part(&t[..at])).kid(hole).kid(part(&t[at + 1..]))
}

fn apart<T: Task>(all: &[T], mut left: Vec<usize>) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    while !left.is_empty() {
        let last = out.last().map(|i| all[*i].kind());
        let count = |k: usize| left.iter().filter(|i| all[**i].kind() == k).count();
        let best = (0..left.len()).max_by_key(|n| {
            let k = all[left[*n]].kind();
            (last != Some(k), count(k), left.len() - n)
        });
        let Some(n) = best else { break };
        out.push(left.remove(n));
    }
    out
}

pub trait OneOf: Clone + 'static {
    const META: Meta;
    const CSS: &'static str;
    const LEAD: &'static str;
    const SIGN: &'static str;
    const SKILL: Skill = Skill::Grammar;
    const ERROR: ErrorType = ErrorType::Meaning;
    const ROUND: usize = 8;
    const COLS: u8 = 1;
    const ASK: &'static str;

    fn load(env: &Env) -> Result<Vec<Self>, Fault>;
    fn id(&self) -> &str;
    fn kind(&self) -> usize {
        0
    }
    fn letters(&self) -> String;
    fn right(&self) -> String;
    fn wrong(&self, rng: &mut Rng) -> Vec<String>;
    fn show(&self, vx: &Vx, offer: &Offer, told: Option<bool>) -> Node<Picked>;
    fn ask(&self) -> String {
        Self::ASK.into()
    }
    fn face(&self, _vx: &Vx, option: &str) -> Node<Picked> {
        zh::mixed(option)
    }
    fn word(&self) -> String {
        String::new()
    }
    fn why(&self, chosen: &str) -> String;
    fn line(&self) -> Vec<Tok>;
    fn meaning(&self) -> String;
}

#[derive(Clone)]
pub struct One<T>(pub T);

impl<T: OneOf> Task for One<T> {
    type Item = Offer;
    type Act = usize;
    const META: Meta = T::META;
    const CSS: &'static str = T::CSS;
    const LEAD: &'static str = T::LEAD;
    const SIGN: &'static str = T::SIGN;
    const SKILL: Skill = T::SKILL;
    const ROUND: usize = T::ROUND;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        Ok(T::load(env)?.into_iter().map(One).collect())
    }
    fn id(&self) -> &str {
        self.0.id()
    }
    fn kind(&self) -> usize {
        self.0.kind()
    }
    fn letters(&self) -> String {
        self.0.letters()
    }
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        apart(all, spread(all, past, rng, T::ROUND))
    }
    fn fresh(&self, rng: &mut Rng) -> Offer {
        let wrong = self.0.wrong(rng);
        Offer { of: pick::mix(rng, self.0.right(), wrong).0, chosen: None }
    }
    fn fits(&self, item: &Offer) -> bool {
        item.of.contains(&self.0.right()) && item.chosen.is_none_or(|i| i < item.of.len())
    }
    fn act(&self, item: &mut Offer, i: usize, _cx: &mut Cx<Of<Self>>) -> bool {
        item.chosen = Some(i).filter(|i| *i < item.of.len());
        item.chosen.is_some()
    }
    fn checks(&self, _item: &Offer) -> bool {
        false
    }
    fn ready(&self, item: &Offer) -> bool {
        item.chosen.is_some()
    }
    fn judge(&self, item: &mut Offer) -> Answer {
        let right = self.0.right();
        Answer::new(item.picked() == right, item.picked(), right).error(T::ERROR).word(&self.0.word())
    }
    fn ask(&self, item: &Offer, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let mut list = options(self.0.ask(), RoundMsg::Do).cols(T::COLS).chosen(item.chosen);
        for o in &item.of {
            list = list.add(o.clone(), self.0.face(vx, o));
        }
        if told.is_some() {
            let right = self.0.right();
            list = list.reveal(&item.of.iter().position(|o| *o == right).into_iter().collect::<Vec<_>>());
        }
        div().class("task").kid(h2("").class("ask").kid(zh::mixed(&self.0.ask()))).kid(self.0.show(vx, item, told)).kid(list.view())
    }
    fn why(&self, item: &Offer, _right: bool) -> String {
        self.0.why(item.picked())
    }
    fn line(&self) -> Vec<Tok> {
        self.0.line()
    }
    fn meaning(&self) -> String {
        self.0.meaning()
    }
}
