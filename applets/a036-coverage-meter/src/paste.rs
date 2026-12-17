//! A text of the learner's own: the form to paste it, and cutting it into sentences and words.

use crate::texts::{Sentence, Text, is_word};
use ts_kit::lang::script::{is_han, simplified_only};
use ts_kit::prelude::*;

/// Longer texts would make a phone slow.
pub const MOST: usize = 1000;
/// Older texts of the learner make room for new ones.
const KEEP: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    pub title: String,
    pub text: String,
}

impl Own {
    fn new(title: &str, text: &str) -> Own {
        // The same text has the same id, so pasting it again does not make a second one.
        let h = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        Own { id: format!("own-{h:016x}"), title: title.into(), text: text.into() }
    }
    pub fn read(&self, env: &Env) -> Text {
        Text {
            id: self.id.clone(),
            title: self.title.clone(),
            source: "own".into(),
            lines: sentences(&self.text).into_iter().map(|s| cut(env, &s)).collect(),
            ..Text::default()
        }
    }
}

/// Cuts running text after 。！？ and at the end of a line. Closing marks stay with their sentence.
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut over = false;
    for c in text.chars() {
        if c == '\n' || c == '\r' {
            out.push(String::new());
            over = false;
            continue;
        }
        if over && !"。！？!?…」』”）)".contains(c) {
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

fn cut(env: &Env, s: &str) -> Sentence {
    let tok = |g: ts_kit::lang::lexicon::Seg| Tok { r: g.punct.then_some(Role::Punct), ..Tok::new(g.w) };
    Sentence { t: env.lex.segment(s).into_iter().map(tok).collect(), zh: s.into(), en: String::new() }
}

/// The form. It is open when the applet keeps one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paste {
    pub title: String,
    pub text: String,
    /// Why the text was not taken.
    pub problem: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PasteMsg {
    Title(String),
    Text(String),
    Take,
}

impl Paste {
    /// Returns the text when it can be used.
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
                    let title = if self.title.trim().is_empty() { "My own text" } else { self.title.trim() };
                    return Some(Own::new(title, self.text.trim()));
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

    pub fn view(&self, go: &'static str) -> Node<PasteMsg> {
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
                        .on_input(PasteMsg::Text),
                ),
            )
            .kid(
                div()
                    .class("field")
                    .kid(span().text("Title or source"))
                    .kid(field("Title or source", self.title.clone()).id("own-title").on_input(PasteMsg::Title)),
            )
            .kid(when(!self.problem.is_empty(), || p(self.problem.clone()).class("badc").id("problem").role("alert")))
            .kid(btn(go).class("go").id("take").hotkey("Enter").disabled(self.text.trim().is_empty()).on_click(PasteMsg::Take))
    }
}

/// Puts a new text in front of the older ones.
pub fn keep(all: &mut Vec<Own>, new: Own) {
    all.retain(|o| o.id != new.id);
    all.insert(0, new);
    all.truncate(KEEP);
}

/// A saved text is used only when it still has words.
pub fn usable(env: &Env, o: &Own) -> bool {
    o.read(env).lines.iter().any(|l| l.t.iter().any(is_word))
}
