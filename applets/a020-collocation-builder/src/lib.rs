use ts_kit::packs::{CollocObject, CollocVerb, CollocationPack};
use ts_kit::prelude::*;

const WRONG: usize = 3;
const ALSO: usize = 3;

#[derive(Clone, Debug)]
pub struct Pair {
    pub id: String,
    pub verb: usize,
    pub object: usize,
    pub all: Rc<Vec<CollocVerb>>,
}

impl Pair {
    pub fn verb(&self) -> &CollocVerb {
        &self.all[self.verb]
    }
    pub fn object(&self) -> &CollocObject {
        &self.verb().objects[self.object]
    }
    fn takes<'a>(&self, v: &'a CollocVerb) -> Option<&'a CollocObject> {
        v.objects.iter().find(|o| o.w == self.object().w)
    }
}

impl OneOf for Pair {
    const META: Meta = Meta {
        no: 20,
        slug: "collocation-builder",
        title: "Words that go together",
        how: "Every noun likes certain verbs. Read the English, look at the noun and pick the verb that goes with it. A wrong pair tells you what it would mean, or why nobody says it.",
        packs: &["collocations"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/oneof.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "In Chinese you “hit” a phone call and “open” a car. Pick the verb that goes with the noun.";
    const SIGN: &'static str = "link";
    const SKILL: Skill = Skill::Produce;
    const ROUND: usize = 10;
    const COLS: u8 = 4;
    const ASK: &'static str = "Which verb goes with it?";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = Rc::new(env.pack::<CollocationPack>("collocations")?.verbs);
        let of = |(verb, v): (usize, &CollocVerb)| {
            let all = all.clone();
            let ids: Vec<String> = v.objects.iter().map(|o| format!("{}{}", v.v, o.w)).collect();
            ids.into_iter().enumerate().map(move |(object, id)| Pair { id, verb, object, all: all.clone() })
        };
        Ok(all.iter().enumerate().flat_map(of).collect())
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        self.verb
    }
    fn letters(&self) -> String {
        let verbs: String =
            self.all.iter().map(|v| format!("{}{}{}", v.v, v.why_not, v.wrong.get(&self.object().w).map_or("", String::as_str))).collect();
        format!("{verbs}{}{}", self.object().w, self.verb().objects.iter().map(|o| o.w.as_str()).collect::<String>())
    }
    fn right(&self) -> String {
        self.verb().v.clone()
    }
    fn wrong(&self, rng: &mut Rng) -> Vec<String> {
        let mut others: Vec<&CollocVerb> =
            self.all.iter().filter(|v| !self.takes(v).is_some_and(|o| o.phrase_en == self.object().phrase_en)).collect();
        rng.shuffle(&mut others);
        let noun = &self.object().w;
        others.sort_by_cached_key(|v| !v.wrong.contains_key(noun) && self.takes(v).is_none());
        others.into_iter().take(WRONG).map(|v| v.v.clone()).collect()
    }
    fn word(&self) -> String {
        self.object().w.clone()
    }
    fn face(&self, vx: &Vx, option: &str) -> Node<Picked> {
        zh::chars(option, &zh::syl(vx.env, option), vx.ruby_for(option)).zh()
    }
    fn show(&self, vx: &Vx, _offer: &Offer, told: Option<bool>) -> Node<Picked> {
        let o = self.object();
        let whole = format!("{}{}", self.verb().v, o.w);
        let syl: Vec<Syl> = [&self.verb().v, &o.w].into_iter().flat_map(|w| zh::syl(vx.env, w)).collect();
        let cells = zh::cells_blank(&whole, &syl, vx.ruby, if told.is_some() { usize::MAX } else { 0 });
        let split = o.split.as_ref().filter(|_| told.is_some());
        div()
            .class("pair-up")
            .kid(p(o.phrase_en.clone()).class("meaning"))
            .kid(div().class("counted").class_if(told.is_some(), "told").style(format!("--n:{}", whole.chars().count())).kid(cells))
            .kid(split.map_or_else(empty, |s| {
                div().class("split").kid(zh::line(&s.t).view(vx).class("small")).kid(p(s.en.clone()).class("muted"))
            }))
    }
    fn why(&self, chosen: &str) -> String {
        let (v, o) = (self.verb(), self.object());
        if chosen == v.v {
            let also: Vec<String> =
                v.objects.iter().filter(|x| x.w != o.w).take(ALSO).map(|x| format!("{}{} ({})", v.v, x.w, x.phrase_en)).collect();
            return if also.is_empty() { String::new() } else { format!("The same verb: {}.", also.join(", ")) };
        }
        let Some(c) = self.all.iter().find(|x| x.v == chosen) else { return String::new() };
        let why = match (self.takes(c), c.wrong.get(&o.w)) {
            (Some(x), _) => format!("{}{} is a pair too, but it means “{}”.", c.v, x.w, x.phrase_en),
            (_, Some(why)) => why.clone(),
            _ => c.why_not.clone(),
        };
        let pair = format!("{}{}", v.v, o.w);
        if why.contains(&pair) { why } else { format!("“{}” is {pair}. {why}", o.phrase_en) }
    }
    fn line(&self) -> Vec<Tok> {
        vec![Tok::new(self.verb().v.as_str()), Tok::new(self.object().w.as_str())]
    }
    fn meaning(&self) -> String {
        self.object().phrase_en.clone()
    }
}

pub type App = Rounds<One<Pair>>;

ts_kit::applet!(App);
