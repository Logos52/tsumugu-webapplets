use crate::texts::{Line, Source, Text, is_word};
use ts_core::prelude::*;
use ts_lang::lexicon::Seg;
use ts_lang::script::{is_han, simplified_only};

pub const MOST: usize = 1000;
const KEPT: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    pub title: String,
    pub text: String,
}

impl Own {
    pub fn new(title: &str, text: &str) -> Own {
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        Own { id: format!("own-{hash:016x}"), title: title.into(), text: text.into() }
    }
    pub fn read(&self, env: &Env) -> Text {
        Text {
            id: self.id.clone(),
            title: self.title.clone(),
            source: Source::Own,
            lines: sentences(&self.text).iter().map(|s| cut(env, s)).collect(),
            ..Text::default()
        }
    }
    pub fn has_words(&self, env: &Env) -> bool {
        self.read(env).lines.iter().any(|l| l.t.iter().any(is_word))
    }
}

pub fn keep(all: &mut Vec<Own>, new: Own) {
    all.retain(|o| o.id != new.id);
    all.insert(0, new);
    all.truncate(KEPT);
}

pub fn sentences(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut over = false;
    for c in text.chars() {
        if c == '\n' || c == '\r' || over && !"。！？!?…」』”）)".contains(c) {
            out.push(String::new());
            over = false;
        }
        over |= "。！？!?".contains(c);
        if let Some(s) = out.last_mut() {
            s.push(c);
        }
    }
    out.iter().map(|s| s.trim().to_string()).filter(|s| s.chars().any(is_han)).collect()
}

pub fn cut(env: &Env, s: &str) -> Line {
    let tok = |g: Seg| Tok { r: g.punct.then_some(Role::Punct), ..Tok::new(g.w) };
    Line { t: env.lex.segment(s).into_iter().map(tok).collect(), zh: s.into(), ..Line::default() }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paste {
    pub title: String,
    pub text: String,
    pub problem: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PasteMsg {
    Title(String),
    Text(String),
    Take,
}

impl Paste {
    pub fn update(&mut self, m: PasteMsg) -> Option<Own> {
        match m {
            PasteMsg::Title(s) => self.title = s,
            PasteMsg::Text(s) => {
                self.text = s;
                self.problem.clear();
            }
            PasteMsg::Take => {
                self.problem = self.check();
                if self.problem.is_empty() {
                    let title = self.title.trim();
                    return Some(Own::new(if title.is_empty() { "My own text" } else { title }, self.text.trim()));
                }
            }
        }
        None
    }
    fn check(&self) -> String {
        let n = self.text.trim().chars().count();
        let simple = simplified_only(&self.text).len() + simplified_only(&self.title).len();
        if !self.text.chars().any(is_han) {
            "There are no Chinese characters in the text. Paste a Chinese text.".into()
        } else if n > MOST {
            format!("The text has {n} characters. Paste at most {MOST} at a time.")
        } else if simple > 0 {
            "The text has Simplified characters. This applet works with Traditional characters, as written in Taiwan. Paste the text in Traditional characters.".into()
        } else {
            String::new()
        }
    }

    pub fn view<M: Clone + 'static>(&self, go: &'static str, wrap: impl Fn(PasteMsg) -> M + Clone + 'static) -> Node<M> {
        let (text, title) = (wrap.clone(), wrap.clone());
        div()
            .class("paste col")
            .kid(h2("Paste a text of your own"))
            .kid(p("Use Traditional characters. The text stays in this browser.").class("muted"))
            .kid(
                div().class("field").kid(span().text("Chinese text")).kid(
                    area("Chinese text", self.text.clone())
                        .attr("rows", "6")
                        .attr("lang", "zh-Hant-TW")
                        .id("own-text")
                        .on_input(move |s| text(PasteMsg::Text(s))),
                ),
            )
            .kid(
                div()
                    .class("field")
                    .kid(span().text("Title or source"))
                    .kid(field("Title or source", self.title.clone()).id("own-title").on_input(move |s| title(PasteMsg::Title(s)))),
            )
            .kid(when(!self.problem.is_empty(), || p(self.problem.clone()).class("badc").id("problem").role("alert")))
            .kid(btn(go).class("go").id("take").hotkey("Enter").disabled(self.text.trim().is_empty()).on_click(wrap(PasteMsg::Take)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_after_each_sentence() {
        assert_eq!(sentences("他說：「好！」我走了。\n你呢？？ 真的！"), ["他說：「好！」", "我走了。", "你呢？？", "真的！"]);
        assert_eq!(sentences("OK. 3\n\n"), Vec::<String>::new());
    }

    #[test]
    fn only_traditional_chinese_of_a_fair_length_is_taken() {
        let take = |text: &str| {
            let mut p = Paste { text: text.into(), ..Paste::default() };
            (p.update(PasteMsg::Take).is_some(), p.problem)
        };
        assert_eq!(take("我去學校。"), (true, String::new()));
        assert!(take("我去学校。").1.contains("Simplified"));
        assert!(take("hello").1.contains("no Chinese"));
        assert!(take(&"我".repeat(MOST + 1)).1.contains("1001"));
    }

    #[test]
    fn the_same_text_is_kept_once_and_the_newest_first() {
        let mut all = vec![];
        for i in [1, 2, 3, 1, 4, 5, 6, 7] {
            keep(&mut all, Own::new("", &format!("第{i}")));
        }
        let texts: Vec<&str> = all.iter().map(|o| o.text.as_str()).collect();
        assert_eq!(texts, ["第7", "第6", "第5", "第4", "第1", "第3"]);
    }
}
