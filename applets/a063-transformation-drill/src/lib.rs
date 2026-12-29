use ts_kit::packs::{GrammarPack, Transform, TransformKind};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Change(pub Transform);

impl Build for Change {
    const META: Meta = Meta {
        no: 63,
        slug: "transformation-drill",
        title: "Change the sentence",
        how: "Read the sentence and what to change. Build the new sentence from the words below it, then press Check. You don't need every word.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const LEAD: &'static str = "Turn a sentence into a question, a negative, or a sentence with 把 or 被. You don't need every word.";
    const SIGN: &'static str = "change";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        Ok(env.pack::<GrammarPack>("grammar")?.transforms.into_iter().map(Change).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        self.0.kind as usize
    }
    fn goal(&self) -> Goal {
        let t = &self.0;
        let near: &[&str] = match t.kind {
            TransformKind::Question => &["嗎", "不"],
            TransformKind::Bu => &["沒"],
            TransformKind::Mei => &["不"],
            TransformKind::Ba => &["被"],
            TransformKind::Bei => &["把"],
        };
        let left = t.from.iter().filter(|t| !t.is_punct()).map(|t| t.w.clone());
        Goal::new(&t.show, &t.accept, left.chain(near.iter().map(|w| w.to_string())))
    }
    fn letters(&self) -> String {
        let t = &self.0;
        format!("{}{}{}", ts_kit::packs::text(&t.from), t.ask, t.why)
    }
    fn ask<M: Clone + 'static>(&self, vx: &Vx) -> Node<M> {
        let t = &self.0;
        div()
            .class("asked")
            .kid(h2("").class("ask").kid(zh::mixed(&t.ask)))
            .kid(zh::line(&t.from).view(vx).class("model").id("model"))
            .kid(p(t.from_en.clone()).class("muted"))
    }
    fn why(&self, _said: &str, _right: bool) -> String {
        self.0.why.clone()
    }
    fn meaning(&self) -> String {
        self.0.show_en.clone()
    }
}

pub type App = Builder<Change>;

ts_kit::applet!(App);
