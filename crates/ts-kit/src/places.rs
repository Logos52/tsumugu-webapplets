use ts_core::prelude::*;

pub const CSS: &str = include_str!("places.css");

pub struct Places<'a> {
    toks: &'a [Tok],
    close: &'a str,
    line: &'a str,
    first: bool,
    lit: bool,
    held: Vec<(usize, Option<&'a Tok>)>,
}

pub fn places(toks: &[Tok]) -> Places<'_> {
    let (toks, close) = match toks.split_last() {
        Some((last, rest)) if last.is_punct() => (rest, last.w.as_str()),
        _ => (toks, "。"),
    };
    Places { toks, close, line: "", first: false, lit: false, held: vec![] }
}

impl<'a> Places<'a> {
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }
    pub fn close(mut self, mark: &'a str) -> Self {
        self.close = mark;
        self
    }
    pub fn named(mut self, line: &'a str) -> Self {
        self.line = line;
        self
    }
    pub fn lit(mut self, on: bool) -> Self {
        self.lit = on;
        self
    }
    pub fn held(mut self, at: Option<usize>, w: Option<&'a Tok>) -> Self {
        self.held.extend(at.map(|at| (at, w)));
        self
    }

    fn name(&self, at: usize) -> String {
        match (at, at == self.toks.len()) {
            (0, _) => format!("At the start, before {}", self.toks[0].w),
            (_, true) => format!("At the end, after {}", self.toks[at - 1].w),
            _ => format!("After {}, before {}", self.toks[at - 1].w, self.toks[at].w),
        }
    }

    pub fn view<M: Clone + 'static>(
        self,
        vx: &Vx,
        press: impl Fn(usize) -> M,
        drop: impl Fn(&str, usize) -> Option<M> + Clone + 'static,
    ) -> Node<M> {
        let last = self.toks.len();
        let start = usize::from(!self.first);
        let tab = self.held.first().map_or(start, |h| h.0);
        let place = |at: usize| {
            let held = self.held.iter().find(|h| h.0 == at);
            let (name, face) = match held {
                Some((_, Some(t))) => (format!("{}. {}", t.w, self.name(at)), zh::chars(&t.w, &vx.env.lex.syllables(t), vx.ruby)),
                _ => (self.name(at), empty()),
            };
            let id = format!("place-{}{at}", self.line);
            let drop = drop.clone();
            button()
                .class("w tap place zone")
                .class_if(held.is_some(), "now")
                .id(id.clone())
                .aria(name)
                .pressed(held.is_some())
                .attr("tabindex", if at == tab { "0" } else { "-1" })
                .zone(id, move |e| drop(e.payload.as_str(), at))
                .on_click(press(at))
                .kid(face)
        };
        let said = zh::in_line(vx.env, self.toks, |_| true);
        let word = |t: &Tok, syl: &[Syl]| span().class("w").kid(zh::chars(&t.w, syl, vx.ruby_for(&t.w)));
        let groups = self.toks.iter().enumerate().map(|(i, t)| {
            span()
                .class("g")
                .kid(when(self.first && i == 0, || place(0)))
                .kid(word(t, &said[i]))
                .kid(place(i + 1))
                .kid(when(i + 1 == last && !self.close.is_empty(), || span().class("pu").text(self.close.to_string())))
        });
        span().class("line").class_if(self.lit, "where").zh().role("group").attr("data-roving", "").kids(groups)
    }
}

pub fn with(toks: &[Tok], w: &Tok, at: usize) -> Vec<Tok> {
    let (before, after) = toks.split_at(at.min(toks.len()));
    before.iter().cloned().chain([w.clone()]).chain(after.iter().cloned()).collect()
}
