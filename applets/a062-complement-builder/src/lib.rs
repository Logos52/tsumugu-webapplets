use ts_kit::packs::{BuiltForm, Complements, GrammarPack, text};
use ts_kit::prelude::*;

const MORE: [(&str, [&str; 3]); 24] = [
    ("看得懂", ["不", "完", "聽"]),
    ("聽不清楚", ["得", "懂", "看"]),
    ("買得到", ["不", "完", "找"]),
    ("找不到", ["得", "完", "看"]),
    ("看得見", ["不", "懂", "聽"]),
    ("走不動", ["得", "完", "搬"]),
    ("做得完", ["不", "會", "寫"]),
    ("搬不上去", ["得", "下來", "走"]),
    ("看完", ["得", "懂", "做"]),
    ("聽懂", ["清楚", "見", "看"]),
    ("寫錯", ["不", "完", "做"]),
    ("吃飽", ["不", "完", "做"]),
    ("洗乾淨", ["清楚", "完", "做"]),
    ("找到", ["得", "懂", "買"]),
    ("打破", ["錯", "完", "吃"]),
    ("學會", ["懂", "出去", "做"]),
    ("走進去", ["得", "出來", "跑"]),
    ("拿出來", ["不", "進去", "站"]),
    ("跑過來", ["不", "上去", "走"]),
    ("站起來", ["不", "下來", "坐"]),
    ("帶回來", ["不", "出去", "走"]),
    ("走上去", ["不", "下來", "站"]),
    ("坐下來", ["不", "起來", "走"]),
    ("跑出去", ["得", "進去", "走"]),
];

#[derive(Clone, Debug)]
pub struct Form {
    pub id: String,
    pub of: BuiltForm,
    parts: Vec<(String, String)>,
    wrong: Vec<(String, String)>,
}

impl Form {
    fn new(of: BuiltForm, all: &Complements) -> Form {
        let en = |w: &String| match w.as_str() {
            "得" => "can".to_string(),
            "不" => "cannot".to_string(),
            _ => {
                let verb = all.verbs.iter().find(|v| v.w == *w).map(|v| v.en.clone());
                verb.or_else(|| all.endings.iter().find(|e| e.w == *w).map(|e| e.en.clone())).unwrap_or_default()
            }
        };
        Form {
            id: of.parts.concat(),
            parts: of.parts.iter().map(|w| (w.clone(), en(w))).collect(),
            wrong: all.wrong.iter().map(|w| (w.parts.concat(), w.why.clone())).collect(),
            of,
        }
    }
    fn rule(&self) -> &'static str {
        match (self.of.kind.as_str(), self.of.parts.last().map(String::as_str)) {
            ("potential", _) => "Between the verb and its ending, 得 means can and 不 means cannot.",
            ("resultative", _) => "The action comes first and the result comes after it.",
            (_, Some("起來" | "下來")) => "The verb comes first and the direction comes after it.",
            _ => "The direction comes after the verb. 來 is toward the speaker, and 去 is away from the speaker.",
        }
    }
}

impl Build for Form {
    const META: Meta = Meta {
        no: 62,
        slug: "complement-builder",
        title: "Verb endings",
        how: "Read the meaning. Build it from a verb and the ending that says how it turns out, then press Check. You don't need every word.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/sentence.css"),
        include_str!("../../../crates/ts-kit/src/build.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str =
        "Chinese puts a small ending on a verb to say how it turns out, such as 看完, finish reading. Build the verb that fits.";
    const SIGN: &'static str = "ending";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = env.pack::<GrammarPack>("grammar")?.complements.unwrap_or_default();
        Ok(all.targets.iter().map(|t| Form::new(t.clone(), &all)).collect())
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        ["potential", "resultative", "directional"].iter().position(|k| *k == self.of.kind).unwrap_or(0)
    }
    fn goal(&self) -> Goal {
        let show: Vec<Tok> = self.of.parts.iter().map(|w| Tok::new(w.as_str())).collect();
        let more = MORE.iter().find(|m| m.0 == self.id).map_or(["不", "得", "完"], |m| m.1);
        Goal::new(&show, &[], more.into_iter().map(String::from))
    }
    fn letters(&self) -> String {
        format!("{}{}", text(&self.of.example), self.rule())
    }
    fn ask<M: Clone + 'static>(&self, _vx: &Vx) -> Node<M> {
        div().class("asked").kid(h2("How do you say this?").class("ask")).kid(p(self.of.en.clone()).class("meaning"))
    }
    fn why(&self, said: &str, right: bool) -> String {
        let known = self.wrong.iter().find(|w| !right && w.0 == said);
        known.map_or_else(|| self.rule().into(), |w| w.1.clone())
    }
    fn meaning(&self) -> String {
        String::new()
    }
    fn after<M: Clone + 'static>(&self, vx: &Vx) -> Node<M> {
        let part = |(w, en): &(String, String)| {
            div().class("bit").kid(zh::line(&[Tok::new(w.as_str())]).view(vx)).kid(p(en.clone()).class("muted"))
        };
        div()
            .class("after")
            .kid(div().class("bits").id("bits").kids(self.parts.iter().map(part)))
            .kid(div().class("example").kid(zh::line(&self.of.example).view(vx)).kid(p(self.of.example_en.clone()).class("muted")))
    }
}

pub type App = Builder<Form>;

ts_kit::applet!(App);
