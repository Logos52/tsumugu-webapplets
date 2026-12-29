use ts_kit::packs::{Pattern, PatternPack, text};
use ts_kit::prelude::*;

const SHOWN: usize = 3;
const WRONG: usize = 2;

#[derive(Clone, Debug)]
pub struct Spot(pub Rc<Pattern>);

impl Spot {
    pub fn rule(&self) -> String {
        let rule = &self.0.rule;
        rule.split_once(". ").map_or(rule.clone(), |(first, _)| format!("{first}."))
    }
    fn examples(&self) -> &[ts_kit::packs::PatternExample] {
        &self.0.examples[..self.0.examples.len().min(SHOWN)]
    }
}

impl OneOf for Spot {
    const META: Meta = Meta {
        no: 57,
        slug: "spot-the-pattern",
        title: "Spot the pattern",
        how: "Three sentences are built the same way. Look at the marked words and the order around them, and pick the rule that fits all three.",
        packs: &["patterns"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/oneof.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "Three sentences are built the same way. Find the rule yourself before you read it.";
    const SIGN: &'static str = "find";
    const ROUND: usize = 6;
    const ASK: &'static str = "Which rule fits all three?";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = env.pack::<PatternPack>("patterns")?.patterns;
        Ok(all.into_iter().filter(|p| p.examples.len() >= SHOWN && p.wrong_rules.len() >= WRONG).map(|p| Spot(Rc::new(p))).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn letters(&self) -> String {
        let lines: String = self.examples().iter().map(|e| text(&e.t)).collect();
        format!("{lines}{}{}{}", self.0.rule, self.0.frame, self.0.wrong_rules.concat())
    }
    fn right(&self) -> String {
        self.rule()
    }
    fn wrong(&self, rng: &mut Rng) -> Vec<String> {
        let mut wrong = self.0.wrong_rules.clone();
        rng.shuffle(&mut wrong);
        wrong.truncate(WRONG);
        wrong
    }
    fn show(&self, vx: &Vx, _offer: &Offer, told: Option<bool>) -> Node<Picked> {
        let rows = self.examples().iter().map(|e| {
            let fixed = |k: usize| match e.slot.get(k).copied().flatten() {
                Some(s) if self.0.slots.get(s).is_some_and(|s| s.fixed) => "mark",
                _ => "",
            };
            let line = zh::line(&e.t).mark(&fixed);
            let line = if told.is_some() { line.view(vx) } else { line.plain().view(vx) };
            div().class("ex").kid(line).kid(p(e.en.clone()).class("muted"))
        });
        let frame = when(told.is_some(), || p("").class("frame").kid(zh::mixed(&self.0.frame)));
        div().class("three").kids(rows).kid(frame)
    }
    fn why(&self, _chosen: &str) -> String {
        self.0.rule.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.0.examples[0].t.clone()
    }
    fn meaning(&self) -> String {
        self.0.frame.clone()
    }
}

pub type App = Rounds<One<Spot>>;

ts_kit::applet!(App);
