use ts_kit::packs::{CueItem, GrammarPack, text};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Cue(pub CueItem, pub usize);

impl OneOf for Cue {
    const META: Meta = Meta {
        no: 58,
        slug: "input-processing-choice",
        title: "Who did what?",
        how: "Read the sentence and answer the question. The answer hangs on one small word, so read it to the end. Afterwards that word is marked.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str =
        concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("../../../crates/ts-kit/src/oneof.css"));
    const LEAD: &'static str = "One small word can turn a sentence around. Read it, then say what really happened.";
    const SIGN: &'static str = "eye";
    const ASK: &'static str = "What does the sentence say?";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut kinds: Vec<String> = vec![];
        let of = |c: CueItem| {
            let kind = kinds.iter().position(|k| *k == c.pattern).unwrap_or_else(|| {
                kinds.push(c.pattern.clone());
                kinds.len() - 1
            });
            Cue(c, kind)
        };
        Ok(env.pack::<GrammarPack>("grammar")?.cues.into_iter().filter(|c| c.answer < c.options.len()).map(of).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        self.1
    }
    fn letters(&self) -> String {
        format!("{}{}", text(&self.0.t), self.0.why)
    }
    fn right(&self) -> String {
        self.0.options[self.0.answer].clone()
    }
    fn wrong(&self, _rng: &mut Rng) -> Vec<String> {
        self.0.options.iter().filter(|o| **o != self.right()).cloned().collect()
    }
    fn ask(&self) -> String {
        self.0.question.clone()
    }
    fn show(&self, vx: &Vx, _offer: &Offer, told: Option<bool>) -> Node<Picked> {
        let cue = |k: usize| if told.is_some() && self.0.cue.contains(&k) { "mark" } else { "" };
        let line = zh::line(&self.0.t).mark(&cue);
        let line = if told.is_some() { line.view(vx) } else { line.plain().view(vx) };
        div().class("whole").kid(line).kid(p(if told.is_some() { self.0.en.clone() } else { String::new() }).class("means"))
    }
    fn why(&self, _chosen: &str) -> String {
        self.0.why.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.0.t.clone()
    }
    fn meaning(&self) -> String {
        self.0.en.clone()
    }
}

pub type App = Rounds<One<Cue>>;

ts_kit::applet!(App);
