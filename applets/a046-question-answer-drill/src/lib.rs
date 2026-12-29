use ts_kit::packs::{DrillPack, QaItem, QaKind, text};
use ts_kit::prelude::*;

const ASKING: [&str; 9] = ["嗎", "什麼", "為什麼", "怎麼", "哪裡", "誰", "幾", "不", "你"];

#[derive(Clone, Debug)]
pub struct Reply(pub QaItem);

impl Reply {
    fn rule(&self) -> &'static str {
        let t = &self.0;
        match t.kind {
            _ if t.show.first().is_some_and(|w| w.w == "因為") => "為什麼 asks for a reason. The answer starts with 因為.",
            QaKind::Ma => "Answer with the word that the question asks about. 嗎 is not used in the answer.",
            QaKind::ANotA => "The question gives both sides. The answer keeps only one of them.",
            QaKind::Wh => "The answer goes where the question word was. The rest of the sentence stays the same.",
        }
    }
}

impl Build for Reply {
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/sentence.css"),
        include_str!("../../../crates/ts-kit/src/build.css"),
        include_str!("style.css")
    );
    const META: Meta = Meta {
        no: 46,
        slug: "question-answer-drill",
        title: "Answer the question",
        how: "Read the question. Build an answer from the words below it, and use the word you are given. Then press Check. You don't need every word.",
        packs: &["drills"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const LEAD: &'static str = "Someone asks you a question. Build the answer, and use the word you are given.";
    const SIGN: &'static str = "chat";
    const SKILL: Skill = Skill::Produce;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        Ok(env.pack::<DrillPack>("drills")?.qa.into_iter().map(Reply).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        self.0.kind as usize
    }
    fn goal(&self) -> Goal {
        let t = &self.0;
        let has = |of: &[Tok], w: &str| of.iter().any(|t| t.w == w);
        let left = ASKING.into_iter().filter(|w| has(&t.q, w) && !has(&t.show, w)).take(2);
        Goal::new(&t.show, &t.accept, left.map(String::from))
    }
    fn letters(&self) -> String {
        format!("{}{}{}", text(&self.0.q), self.0.cue, self.rule())
    }
    fn ask<M: Clone + 'static>(&self, vx: &Vx) -> Node<M> {
        let t = &self.0;
        let cue = [Tok::new(t.cue.as_str())];
        div()
            .class("asked")
            .kid(div().class("bubble").id("question").kid(zh::line(&t.q).view(vx)).kid(p(t.q_en.clone()).class("muted")))
            .kid(div().class("cue").kid(h2("Answer with").class("ask")).kid(zh::line(&cue).view(vx).id("cue")))
    }
    fn why(&self, said: &str, right: bool) -> String {
        if right || said.contains(self.0.cue.as_str()) { self.rule().into() } else { format!("The answer has to use {}.", self.0.cue) }
    }
    fn meaning(&self) -> String {
        self.0.show_en.clone()
    }
}

pub type App = Builder<Reply>;

ts_kit::applet!(App);
