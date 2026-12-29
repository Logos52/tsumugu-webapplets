use ts_kit::packs::{ContrastPair, GrammarPack, text};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Contrast(pub ContrastPair);

impl OneOf for Contrast {
    const META: Meta = Meta {
        no: 66,
        slug: "minimal-pair-grammar",
        title: "What is the difference?",
        how: "Two sentences look almost the same. Find the word that differs, think about what it does, and pick the line that tells the two apart.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/oneof.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "Two sentences, one small change. Say what it does to the meaning.";
    const SIGN: &'static str = "judge";
    const ASK: &'static str = "What is the difference?";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = env.pack::<GrammarPack>("grammar")?.contrasts;
        Ok(all.into_iter().filter(|c| c.answer < c.options.len()).map(Contrast).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn letters(&self) -> String {
        format!("{}{}{}", text(&self.0.a), text(&self.0.b), self.0.model)
    }
    fn right(&self) -> String {
        self.0.options[self.0.answer].clone()
    }
    fn wrong(&self, _rng: &mut Rng) -> Vec<String> {
        self.0.options.iter().filter(|o| **o != self.right()).cloned().collect()
    }
    fn show(&self, vx: &Vx, _offer: &Offer, told: Option<bool>) -> Node<Picked> {
        let c = &self.0;
        let row = |name: &'static str, t: &[Tok], en: &str| {
            let focus = |k: usize| if c.focus.contains(&t[k].w) { "mark" } else { "" };
            let line = zh::line(t).mark(&focus);
            let line = if told.is_some() { line.view(vx) } else { line.plain().view(vx) };
            div()
                .class("one")
                .kid(span().class("name").text(name))
                .kid(div().class("both").kid(line).kid(when(told.is_some(), || p(en.to_string()).class("muted"))))
        };
        div().class("two").kid(row("A", &c.a, &c.a_en)).kid(row("B", &c.b, &c.b_en))
    }
    fn why(&self, _chosen: &str) -> String {
        self.0.model.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.0.a.clone()
    }
    fn meaning(&self) -> String {
        format!("{} / {}", self.0.a_en, self.0.b_en)
    }
}

pub type App = Rounds<One<Contrast>>;

ts_kit::applet!(App);
