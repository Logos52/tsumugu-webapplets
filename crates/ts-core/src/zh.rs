//! Chinese text on the screen: characters with zhuyin beside them or pinyin above them,
//! words that open the dictionary card, and the practice-book cells used for a word in focus.

use crate::app::{Env, Vx, Word};
use crate::node::*;
use crate::types::Ruby;
use ts_lang::script::is_han;
use ts_lang::syllable::Syl;
use ts_packs::Tok;

/// Characters with their reading. With [`Ruby::None`] it is plain text.
pub fn chars<M>(w: &str, syl: &[Syl], ruby: Ruby) -> Node<M> {
    let han = w.chars().filter(|c| is_han(*c)).count();
    if ruby == Ruby::None || syl.is_empty() {
        return span().class("cs").text(w.to_string());
    }
    if han != syl.len() {
        // The reading cannot be split over the characters, so it is shown for the whole word.
        let all = syl.iter().map(|s| if ruby == Ruby::Pinyin { s.pinyin() } else { s.zhuyin() }).collect::<Vec<_>>().join(" ");
        return span()
            .class("cs")
            .kid(span().class("c pin").kid(span().class("r").hidden_from_readers().text(all)).kid(span().class("h").text(w.to_string())));
    }
    let mut next = syl.iter();
    span().class("cs").kids(w.chars().map(|c| {
        if !is_han(c) {
            return span().class("h").text(c.to_string());
        }
        match next.next() {
            Some(s) if ruby == Ruby::Pinyin => span()
                .class("c pin")
                .kid(span().class("r").hidden_from_readers().text(s.pinyin()))
                .kid(span().class("h").text(c.to_string())),
            Some(s) => span().class("c zy").kid(span().class("h").text(c.to_string())).kid(zhuyin(s)),
            None => span().class("h").text(c.to_string()),
        }
    }))
}

/// One syllable of zhuyin set vertically, with the tone mark at its right.
pub fn zhuyin<M>(s: &Syl) -> Node<M> {
    let (letters, tone) = s.zhuyin_parts();
    let dot = tone == Some('˙');
    span()
        .class("r")
        .hidden_from_readers()
        .kid(when(dot, || span().class("dot").text("˙")))
        .kid(span().class("zl").kids(letters.chars().map(|c| el("i").text(c.to_string()))))
        .kid(match tone {
            Some(t) if !dot => span().class("tm").text(t.to_string()),
            _ => empty(),
        })
}

/// A word in focus: one practice-book cell per character, with the reading in the narrow
/// column at its right, as in a Taiwanese exercise book. `ruby` is usually `vx.ruby`.
pub fn cells<M>(w: &str, syl: &[Syl], ruby: Ruby) -> Node<M> {
    cells_gap(w, syl, ruby, usize::MAX)
}

/// The same with an empty cell in place of the character at index `gap`, which the learner
/// has to write or name. Its reading stays.
pub fn cells_gap<M>(w: &str, syl: &[Syl], ruby: Ruby, gap: usize) -> Node<M> {
    let han = w.chars().filter(|c| is_han(*c)).count();
    let aligned = han == syl.len();
    let mut next = syl.iter();
    let row = span().class("cells").kids(w.chars().enumerate().map(|(i, c)| {
        let s = if is_han(c) && aligned { next.next() } else { None };
        let cell = if i == gap {
            span().class("cell gap").kid(span().class("sr").attr("lang", "en").text("blank"))
        } else {
            span().class("cell").kid(span().class("h").text(c.to_string()))
        };
        match (ruby, s) {
            (Ruby::Zhuyin, Some(s)) => span().class("cellbox zy").kid(cell).kid(span().class("col").kid(zhuyin(s))),
            (Ruby::Pinyin, Some(s)) => span().class("cellbox pin").kid(span().class("r").hidden_from_readers().text(s.pinyin())).kid(cell),
            _ => span().class("cellbox").kid(cell),
        }
    }));
    row.zh()
}

/// Running text made of words.
pub struct Line<'a> {
    toks: &'a [Tok],
    ruby: Option<Ruby>,
    tap: bool,
    gloss: bool,
    id: &'a str,
    mark: Option<&'a dyn Fn(usize) -> &'static str>,
}

/// A sentence whose words open the dictionary card. See [`Line`] for the options.
pub fn line(toks: &[Tok]) -> Line<'_> {
    Line { toks, ruby: None, tap: true, gloss: true, id: "", mark: None }
}

impl<'a> Line<'a> {
    /// Reading aid for this text, whatever the learner's general choice is.
    pub fn ruby(mut self, r: Ruby) -> Self {
        self.ruby = Some(r);
        self
    }
    /// Words cannot be tapped. Use it inside buttons and while the meaning is asked for.
    pub fn plain(mut self) -> Self {
        self.tap = false;
        self
    }
    /// The meaning is the answer, so it is not read out and the card is not offered.
    pub fn no_gloss(mut self) -> Self {
        self.gloss = false;
        self.tap = false;
        self
    }
    /// Gives each word an id `{prefix}-{index}`.
    pub fn ids(mut self, prefix: &'a str) -> Self {
        self.id = prefix;
        self
    }
    /// Extra class names for the word at an index, or "".
    pub fn mark(mut self, f: &'a dyn Fn(usize) -> &'static str) -> Self {
        self.mark = Some(f);
        self
    }

    pub fn view<M>(&self, vx: &Vx) -> Node<M> {
        let mut out = span().class("line").zh();
        if self.tap {
            // One stop for the Tab key; the arrow keys move between the words.
            out = out.attr("data-roving", "");
        }
        let mut first = true;
        let mut i = 0;
        while i < self.toks.len() {
            // A word and the marks after it stay on one line.
            let start = i;
            i += 1;
            while i < self.toks.len() && self.toks[i].is_punct() {
                i += 1;
            }
            let group = span().class("g").kids((start..i).map(|k| {
                let t = &self.toks[k];
                if t.is_punct() {
                    return span().class("pu").text(t.w.clone());
                }
                let n = self.word(vx, k, first);
                first = false;
                n
            }));
            out = out.kid(group);
        }
        out
    }

    fn word<M>(&self, vx: &Vx, k: usize, first: bool) -> Node<M> {
        let t = &self.toks[k];
        let ruby = self.ruby.unwrap_or_else(|| vx.ruby_for(&t.w));
        let body = chars(&t.w, &vx.env.lex.syllables(t), ruby);
        let mut n = span().class("w").kid(body);
        if let Some(f) = self.mark {
            n = n.class(f(k));
        }
        if !self.id.is_empty() {
            n = n.id(format!("{}-{k}", self.id));
        }
        if self.tap {
            let gloss = vx.env.gloss(t);
            n = n
                .class("tap")
                .role("button")
                .attr("tabindex", if first { "0" } else { "-1" })
                .attr("data-word", t.w.clone())
                .aria(if gloss.is_empty() { t.w.clone() } else { format!("{}, {gloss}", t.w) });
            if let Some(en) = &t.en {
                n = n.attr("data-en", en.clone());
            }
            if let Some(zy) = &t.zy {
                n = n.attr("data-zy", zy.clone());
            }
            if let Some(py) = &t.py {
                n = n.attr("data-py", py.clone());
            }
        }
        n
    }
}

/// English text with Chinese in it, such as "sentences with 把". The Chinese is marked as
/// Chinese, so that it gets its own font and a screen reader reads it with the right voice.
pub fn mixed<M>(text: &str) -> Node<M> {
    let han = |c: char| ts_lang::script::is_han(c) || ('\u{3100}'..='\u{312f}').contains(&c);
    let mut out = span();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let zh = han(c);
        let end = rest.find(|c| han(c) != zh).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        out = if zh { out.kid(span().zh().text(run.to_string())) } else { out.text(run.to_string()) };
        rest = tail;
    }
    out
}

/// Chinese with its English gloss under it, for options and cards. Not tappable.
pub fn pair<M>(vx: &Vx, toks: &[Tok], en: &str) -> Node<M> {
    span().class("pair").kid(line(toks).plain().view(vx)).kid(span().class("en").text(en.to_string()))
}

/// A word of the learner's list in running size, with the general reading aid.
pub fn word<M>(w: &Word, ruby: Ruby) -> Node<M> {
    chars(&w.w, &w.syl, ruby).zh()
}

/// Syllables of characters, from the dictionary.
pub fn syl(env: &Env, w: &str) -> Vec<Syl> {
    env.lex.syllables(&Tok::new(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_text_marks_the_chinese() {
        let kinds = |t: &str| -> Vec<(bool, String)> {
            let n: Node<()> = mixed(t);
            let Node::El(e) = n else { panic!() };
            let words = |k: &Node<()>| match k {
                Node::Text(t) => (false, t.to_string()),
                Node::El(e) => (true, e.kids.iter().map(|k| if let Node::Text(t) = k { t.as_ref() } else { "" }).collect()),
                Node::Empty => (false, String::new()),
            };
            e.kids.iter().map(words).collect()
        };
        let own = |v: &[(bool, &str)]| v.iter().map(|(z, t)| (*z, t.to_string())).collect::<Vec<_>>();
        assert_eq!(kinds("把 sentences"), own(&[(true, "把"), (false, " sentences")]));
        assert_eq!(kinds("verb + 了 (ㄌㄜ˙)"), own(&[(false, "verb + "), (true, "了"), (false, " ("), (true, "ㄌㄜ"), (false, "˙)")]));
        assert_eq!(kinds("plain"), own(&[(false, "plain")]));
        assert_eq!(kinds(""), own(&[]));
    }
}
