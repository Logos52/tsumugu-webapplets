use ts_kit::packs::{GrammarPack, MixedItem, text};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Fits(pub MixedItem, pub usize);

impl OneOf for Fits {
    const META: Meta = Meta {
        no: 67,
        slug: "interleaved-pattern-quiz",
        title: "Which word fits?",
        how: "Read what the situation is. Then pick the word that makes the Chinese sentence say the same. The patterns come mixed, so each one has to be chosen anew.",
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
    const LEAD: &'static str = "You read a situation. One word is missing in the sentence that describes it.";
    const SIGN: &'static str = "blank";
    const COLS: u8 = 3;
    const ASK: &'static str = "Which word fits?";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut kinds: Vec<String> = vec![];
        let of = |m: MixedItem| {
            let kind = kinds.iter().position(|k| *k == m.pattern).unwrap_or_else(|| {
                kinds.push(m.pattern.clone());
                kinds.len() - 1
            });
            Fits(m, kind)
        };
        let whole = |m: &MixedItem| m.options.get(m.answer) == m.t.get(m.blank).map(|t| &t.w);
        Ok(env.pack::<GrammarPack>("grammar")?.mixed.into_iter().filter(whole).map(of).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        self.1
    }
    fn letters(&self) -> String {
        format!("{}{}{}", text(&self.0.t), self.0.options.concat(), self.0.why)
    }
    fn right(&self) -> String {
        self.0.options[self.0.answer].clone()
    }
    fn wrong(&self, _rng: &mut Rng) -> Vec<String> {
        self.0.options.iter().filter(|o| **o != self.right()).cloned().collect()
    }
    fn face(&self, vx: &Vx, option: &str) -> Node<Picked> {
        zh::chars(option, &zh::syl(vx.env, option), vx.ruby_for(option)).zh()
    }
    fn show(&self, vx: &Vx, _offer: &Offer, told: Option<bool>) -> Node<Picked> {
        let m = &self.0;
        let line = match told {
            Some(_) => zh::line(&m.t).mark(&|k| if k == m.blank { "hit" } else { "" }).view(vx),
            None => gapped(vx, &m.t, m.blank),
        };
        div()
            .class("whole")
            .kid(p(m.scene.clone()).class("scene-en"))
            .kid(line)
            .kid(p(if told.is_some() { m.en.clone() } else { String::new() }).class("means"))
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

pub type App = Rounds<One<Fits>>;

ts_kit::applet!(App);
