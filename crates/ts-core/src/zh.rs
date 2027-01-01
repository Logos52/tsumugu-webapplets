use crate::app::{Env, Vx, Word};
use crate::node::*;
use crate::types::Ruby;
use ts_lang::sandhi;
use ts_lang::script::is_han;
use ts_lang::syllable::{Syl, join_pinyin};
use ts_packs::Tok;

pub fn chars<M>(w: &str, syl: &[Syl], ruby: Ruby) -> Node<M> {
    let han = w.chars().filter(|c| is_han(*c)).count();
    if ruby == Ruby::None || syl.is_empty() {
        return span().class("cs").text(w.to_string());
    }
    if han != syl.len() || ruby == Ruby::Pinyin {
        let all = if ruby == Ruby::Pinyin { join_pinyin(syl) } else { syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ") };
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
            Some(s) => span().class("c zy").kid(span().class("h").text(c.to_string())).kid(zhuyin(s)),
            None => span().class("h").text(c.to_string()),
        }
    }))
}

pub fn said<M>(w: &Word, ruby: Ruby) -> Node<M> {
    let syl = as_said(&w.w, &w.syl);
    if w.parts.is_empty() || ruby == Ruby::None {
        return chars(&w.w, &syl, ruby).zh();
    }
    let mut rest = syl.as_slice();
    span().class("parts").zh().kids(w.parts.iter().map(|part| {
        let n = part.chars().filter(|c| is_han(*c)).count().min(rest.len());
        let (own, after) = rest.split_at(n);
        rest = after;
        chars(part, own, ruby)
    }))
}

pub fn as_said(w: &str, syl: &[Syl]) -> Vec<Syl> {
    let said = sandhi::apply(&[(w.to_string(), syl.to_vec())]);
    let changes = |s: &sandhi::Spoken| matches!(s.rule, Some(sandhi::Rule::Yi | sandhi::Rule::Bu));
    syl.iter()
        .enumerate()
        .map(|(i, s)| match said.get(i).filter(|x| changes(x)) {
            Some(x) => Syl { tone: x.spoken, ..s.clone() },
            None => s.clone(),
        })
        .collect()
}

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

pub fn cells<M>(w: &str, syl: &[Syl], ruby: Ruby) -> Node<M> {
    cells_gap(w, syl, ruby, usize::MAX)
}

pub fn cells_gap<M>(w: &str, syl: &[Syl], ruby: Ruby, gap: usize) -> Node<M> {
    cells_with(w, syl, ruby, gap, true)
}

pub fn cells_blank<M>(w: &str, syl: &[Syl], ruby: Ruby, gap: usize) -> Node<M> {
    cells_with(w, syl, ruby, gap, false)
}

fn cells_with<M>(w: &str, syl: &[Syl], ruby: Ruby, gap: usize, read: bool) -> Node<M> {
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
            (Ruby::Zhuyin, Some(_)) if i == gap && !read => span().class("cellbox zy").kid(cell).kid(span().class("col")),
            (Ruby::Pinyin, Some(_)) if i == gap && !read => {
                span().class("cellbox pin").kid(span().class("r").hidden_from_readers().text("\u{a0}")).kid(cell)
            }
            (Ruby::Zhuyin, Some(s)) => span().class("cellbox zy").kid(cell).kid(span().class("col").kid(zhuyin(s))),
            (Ruby::Pinyin, Some(s)) => span().class("cellbox pin").kid(span().class("r").hidden_from_readers().text(s.pinyin())).kid(cell),
            _ => span().class("cellbox").kid(cell),
        }
    }));
    row.zh()
}

pub struct Line<'a> {
    toks: &'a [Tok],
    ruby: Option<Ruby>,
    tap: bool,
    gloss: bool,
    closed: bool,
    id: &'a str,
    mark: Option<&'a dyn Fn(usize) -> &'static str>,
}

pub fn line(toks: &[Tok]) -> Line<'_> {
    Line { toks, ruby: None, tap: true, gloss: true, closed: false, id: "", mark: None }
}

impl<'a> Line<'a> {
    pub fn ruby(mut self, r: Ruby) -> Self {
        self.ruby = Some(r);
        self
    }

    pub fn plain(mut self) -> Self {
        self.tap = false;
        self
    }

    pub fn no_gloss(mut self) -> Self {
        self.gloss = false;
        self.tap = false;
        self
    }

    pub fn closed(mut self) -> Self {
        self.closed = true;
        self
    }

    pub fn ids(mut self, prefix: &'a str) -> Self {
        self.id = prefix;
        self
    }

    pub fn mark(mut self, f: &'a dyn Fn(usize) -> &'static str) -> Self {
        self.mark = Some(f);
        self
    }

    pub fn view<M>(&self, vx: &Vx) -> Node<M> {
        let ruby = self.ruby.unwrap_or(vx.ruby);
        if !self.closed || ruby == Ruby::Zhuyin {
            return self.words(vx, if self.closed { "line in-one" } else { "line" });
        }
        let sound = when(ruby == Ruby::Pinyin, || span().class("rd").hidden_from_readers().text(sentence(vx.env, self.toks)));
        div().class("sen").kid(self.words(vx, "")).kid(sound)
    }

    fn words<M>(&self, vx: &Vx, class: &str) -> Node<M> {
        let mut out = span().class(class).zh();
        if self.tap {
            out = out.attr("data-roving", "");
        }
        let mut first = true;
        let mut i = 0;
        while i < self.toks.len() {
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
        let plain = self.closed && ruby != Ruby::Zhuyin;
        let body = chars(&t.w, &vx.env.lex.syllables(t), if plain { Ruby::None } else { ruby });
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

pub fn sentence(env: &Env, toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        if t.is_punct() {
            out.extend(t.w.chars().filter_map(|c| match c {
                '。' => Some('.'),
                '，' | '、' => Some(','),
                '？' => Some('?'),
                '！' => Some('!'),
                '：' => Some(':'),
                '；' => Some(';'),
                _ => None,
            }));
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        match env.lex.syllables(t) {
            syl if syl.is_empty() => out.push_str(&t.w),
            syl => out.push_str(&join_pinyin(&syl)),
        }
    }
    let mut c = out.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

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

pub fn pair<M>(vx: &Vx, toks: &[Tok], en: &str) -> Node<M> {
    span().class("pair").kid(line(toks).plain().view(vx)).kid(span().class("en").text(en.to_string()))
}

pub fn word<M>(w: &Word, ruby: Ruby) -> Node<M> {
    chars(&w.w, &w.syl, ruby).zh()
}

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
