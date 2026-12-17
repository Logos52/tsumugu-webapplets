//! Start screen, end screen, and the bar at the bottom of a round.

use crate::feel;
use crate::run::Run;
use ts_core::prelude::*;

/// A choice between a few settings. `of` holds label, whether it is on, and its message.
pub fn choice<M: Clone>(title: &'static str, of: Vec<(Str, bool, M)>) -> Node<M> {
    div()
        .class("set")
        .role("group")
        .aria(title)
        .kid(h3(title))
        .kid(div().class("seg").kids(of.into_iter().map(|(label, on, m)| btn(label).pressed(on).on_click(m))))
}

/// The first screen. Build it with [`start`].
pub struct Start<M> {
    lead: Str,
    go: M,
    label: Str,
    scene: Node<M>,
    more: Vec<Node<M>>,
    closed: Option<Str>,
}

/// The first screen: what the learner will do in one or two sentences, and a button. The
/// press also lets the browser play sound.
pub fn start<M>(lead: impl Into<Str>, go: M) -> Start<M> {
    Start { lead: lead.into(), go, label: "Start".into(), scene: empty(), more: vec![], closed: None }
}

impl<M> Start<M> {
    /// Something from the exercise itself, such as a word in practice cells.
    pub fn scene(mut self, n: Node<M>) -> Self {
        self.scene = n;
        self
    }
    /// The applet's own character in a practice cell, as in the catalog. `zy` is its zhuyin.
    pub fn mark(self, vx: &Vx, c: &'static str, zy: &str, en: &'static str) -> Self {
        let syl = ts_lang::syllable::parse_zhuyin(zy).unwrap_or_default();
        self.scene(div().class("mark-cell").kid(zh::cells(c, &syl, vx.ruby)).kid(span().class("muted").text(en)))
    }
    /// Settings or notes between the text and the button.
    pub fn kid(mut self, n: Node<M>) -> Self {
        self.more.push(n);
        self
    }
    pub fn label(mut self, s: impl Into<Str>) -> Self {
        self.label = s.into();
        self
    }
    /// Says why the exercise cannot begin, in place of the button.
    pub fn closed(mut self, why: impl Into<Str>) -> Self {
        self.closed = Some(why.into());
        self
    }
    pub fn view(self) -> Node<M> {
        div().class("start").kid(self.scene).kid(p(self.lead).class("lead")).kids(self.more).kid(match self.closed {
            Some(why) => p(why).class("closed"),
            None => btn(self.label).class("go").id("go").hotkey("Enter").focus_here().on_click(self.go),
        })
    }
}

/// The last screen. Build it with [`end`].
pub struct End<M> {
    share: f32,
    score: Str,
    facts: Vec<(Str, Str)>,
    more: Vec<Node<M>>,
    again: M,
    label: Str,
}

/// The last screen of a round: the teacher's mark, the score, and a button to practise again.
pub fn end<M>(run: &Run, again: M) -> End<M> {
    use crate::run::Mark;
    let (right, n) = (run.count(Mark::Right), run.marks.len());
    let mut facts: Vec<(Str, Str)> = Vec::new();
    if run.best >= 2 {
        facts.push(("best streak".into(), run.best.to_string().into()));
    }
    facts.push(("time".into(), clock(run.spent).into()));
    End { share: run.share(), score: format!("{right} of {n} right").into(), facts, more: vec![], again, label: "Practise again".into() }
}

impl<M> End<M> {
    /// Replaces "8 of 10 right".
    pub fn score(mut self, s: impl Into<Str>) -> Self {
        self.score = s.into();
        self
    }
    /// The share, 0 to 1, that decides the teacher's mark.
    pub fn share(mut self, s: f32) -> Self {
        self.share = s;
        self
    }
    pub fn fact(mut self, label: impl Into<Str>, value: impl Into<Str>) -> Self {
        self.facts.push((label.into(), value.into()));
        self
    }
    pub fn kid(mut self, n: Node<M>) -> Self {
        self.more.push(n);
        self
    }
    /// A list of what to look at again. Nothing is shown when it is empty.
    pub fn review(self, title: &'static str, rows: Vec<Node<M>>) -> Self {
        if rows.is_empty() {
            return self;
        }
        self.kid(div().class("wide").kid(h3(title)).kid(ul().class("list").kids(rows.into_iter().map(|r| li().kid(r)))))
    }
    pub fn label(mut self, s: impl Into<Str>) -> Self {
        self.label = s.into();
        self
    }
    pub fn view(self) -> Node<M> {
        let (mark, means) = feel::grade(self.share);
        div()
            .class("end")
            .kid(span().class("stamp").zh().role("img").aria(format!("{mark}, {means}")).kid(span().hidden_from_readers().text(mark)))
            .kid(h2(self.score).class("score").id("ts-score").attr("tabindex", "-1"))
            .kid(el("dl").class("facts").kids(self.facts.into_iter().map(|(k, v)| div().kid(el("dt").text(k)).kid(el("dd").text(v)))))
            .kids(self.more)
            .kid(btn(self.label).class("go").id("again").hotkey("Enter").focus_here().on_click(self.again))
    }
}

/// `1:05`, or `8 s` under a minute.
pub fn clock(ms: f64) -> String {
    let s = (ms / 1000.0).round().max(0.0) as u64;
    if s < 60 { format!("{s} s") } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A word with its meaning, for the list on the last screen and for feedback. The word
/// opens the dictionary card.
pub fn word_row<M>(vx: &Vx, w: &str, en: &str) -> Node<M> {
    span().class("row grow").kid(zh::line(&[Tok::new(w)]).view(vx).class("small")).kid(span().class("grow").text(en.to_string()))
}

/// The layout of a round: the line at the top, the exercise, and the bar at the bottom.
pub fn scene<M>(strip: Node<M>, body: Node<M>, dock: Node<M>) -> Node<M> {
    div().class("play").kid(strip).kid(body).kid(dock)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Ok,
    Bad,
    Info,
}

impl From<bool> for Told {
    fn from(ok: bool) -> Told {
        if ok { Told::Ok } else { Told::Bad }
    }
}

/// The bar at the bottom while the learner works: a short note and some buttons. The first
/// child is read out when it changes, so every bar has it, even when it is empty.
pub fn dock<M>(note: impl Into<Str>, buttons: Vec<Node<M>>) -> Node<M> {
    let note = note.into();
    let quiet = note.is_empty();
    div().class("dock").kid(div().class("say").class_if(quiet, "sr").role("status").kid(when(!quiet, || p(note)))).kids(buttons)
}

/// The bar with one button that checks the answer. Enter presses it.
pub fn check<M>(label: impl Into<Str>, ready: bool, m: M) -> Node<M> {
    dock("", vec![btn(label).class("go").id("check").hotkey("Enter").disabled(!ready).on_click(m)])
}

/// The bar after an answer. Build it with [`verdict`].
pub struct Verdict<M> {
    kind: Told,
    head: Str,
    body: Vec<Node<M>>,
    more: Vec<Node<M>>,
    next: Option<(Str, M)>,
}

/// The bar after an answer: what was right and why, and the button to go on.
pub fn verdict<M>(kind: impl Into<Told>, head: impl Into<Str>) -> Verdict<M> {
    Verdict { kind: kind.into(), head: head.into(), body: vec![], more: vec![], next: None }
}

impl<M> Verdict<M> {
    pub fn text(self, s: impl Into<Str>) -> Self {
        self.kid(p(s))
    }
    pub fn kid(mut self, n: Node<M>) -> Self {
        self.body.push(n);
        self
    }
    /// A second, quieter button.
    pub fn button(mut self, n: Node<M>) -> Self {
        self.more.push(n);
        self
    }
    /// The button to go on. Enter presses it.
    pub fn next(mut self, label: impl Into<Str>, m: M) -> Self {
        self.next = Some((label.into(), m));
        self
    }
    pub fn view(self) -> Node<M> {
        let kind = match self.kind {
            Told::Ok => "ok",
            Told::Bad => "bad",
            Told::Info => "info",
        };
        let go = match self.next {
            Some((label, m)) => btn(label).class("go").class_if(kind != "info", kind).id("next").hotkey("Enter").focus_here().on_click(m),
            None => empty(),
        };
        div()
            .class("dock")
            .class(kind)
            .kid(div().class("say").role("status").kid(p(self.head).class("head")).kids(self.body))
            .kids(self.more)
            .kid(go)
    }
}
