use crate::run::Run;
use ts_core::prelude::*;

pub fn choice<M: Clone>(title: &'static str, of: Vec<(Str, bool, M)>) -> Node<M> {
    div()
        .class("set")
        .role("group")
        .aria(title)
        .kid(h3(title))
        .kid(div().class("seg").kids(of.into_iter().map(|(label, on, m)| btn(label).pressed(on).on_click(m))))
}

pub struct Start<M> {
    lead: Str,
    go: M,
    label: Str,
    scene: Node<M>,
    more: Vec<Node<M>>,
    closed: Option<Str>,
}

pub fn start<M>(lead: impl Into<Str>, go: M) -> Start<M> {
    Start { lead: lead.into(), go, label: "Start".into(), scene: empty(), more: vec![], closed: None }
}

impl<M> Start<M> {
    pub fn scene(mut self, n: Node<M>) -> Self {
        self.scene = n;
        self
    }

    pub fn sign(self, name: &str) -> Self {
        self.scene(div().class("sign").kid(icon(name)))
    }

    pub fn kid(mut self, n: Node<M>) -> Self {
        self.more.push(n);
        self
    }
    pub fn label(mut self, s: impl Into<Str>) -> Self {
        self.label = s.into();
        self
    }

    pub fn closed(mut self, why: impl Into<Str>) -> Self {
        self.closed = Some(why.into());
        self
    }

    pub fn needs_recordings(self, vx: &Vx, there_are: bool) -> Self {
        match (there_are, vx.online) {
            (true, _) => self,
            (false, true) => self.closed("Nothing in this list has a recording yet, so there is nothing to listen to."),
            (false, false) => self.closed("There is no connection, and no recording has been loaded yet."),
        }
    }
    pub fn view(self) -> Node<M> {
        let lead = if self.lead.chars().any(ts_lang::script::is_han) { el("p").kid(zh::mixed(&self.lead)) } else { p(self.lead) };
        div().class("start").kid(self.scene).kid(lead.class("lead")).kids(self.more).kid(match self.closed {
            Some(why) => p(why).class("closed"),
            None => btn(self.label).class("go").id("go").attr("data-start", "").hotkey("Enter").focus_here().on_click(self.go),
        })
    }
}

pub struct End<M> {
    score: Str,
    clean: bool,
    more: Vec<Node<M>>,
    again: M,
    label: Str,
    missed: usize,
    only_missed: Option<M>,
}

pub fn end<M>(run: &Run, again: M) -> End<M> {
    let missed = run.missed().len();
    End {
        score: if missed == 0 { "All of them right".into() } else { format!("{missed} to look at again").into() },
        clean: missed == 0,
        more: vec![],
        again,
        label: "Practice again".into(),
        missed,
        only_missed: None,
    }
}

impl<M> End<M> {
    pub fn score(mut self, s: impl Into<Str>) -> Self {
        self.score = s.into();
        self
    }

    pub fn kid(mut self, n: Node<M>) -> Self {
        self.more.push(n);
        self
    }

    pub fn review(self, title: &'static str, rows: Vec<Node<M>>) -> Self {
        if rows.is_empty() {
            return self;
        }
        self.kid(ul().class("list").aria(title).kids(rows.into_iter().map(|r| li().kid(r))))
    }
    pub fn label(mut self, s: impl Into<Str>) -> Self {
        self.label = s.into();
        self
    }
    pub fn only_missed(mut self, m: M) -> Self {
        self.only_missed = Some(m);
        self
    }
    pub fn view(self) -> Node<M> {
        let missed = match self.missed {
            1 => "Practice only this one".to_string(),
            n => format!("Practice only these {n}"),
        };
        div()
            .class("end")
            .kid(when(self.clean, || div().class("sign ok").kid(icon("check"))))
            .kid(h2(self.score).class("score").id("ts-score").attr("tabindex", "-1"))
            .kids(self.more)
            .kid(
                div()
                    .class("acts")
                    .kid(btn(self.label).class("go").id("again").attr("data-start", "").hotkey("Enter").focus_here().on_click(self.again))
                    .kid(match self.only_missed.filter(|_| self.missed > 0) {
                        Some(m) => btn(missed).class("btn").id("missed").attr("data-start", "").hotkey("m").on_click(m),
                        None => empty(),
                    }),
            )
    }
}

pub fn word_row<M>(vx: &Vx, w: &str, en: &str) -> Node<M> {
    span().class("row grow").kid(zh::line(&[Tok::new(w)]).view(vx).class("small")).kid(span().class("grow").kid(zh::mixed(en)))
}

pub fn scene<M>(strip: Node<M>, body: Node<M>, dock: Node<M>) -> Node<M> {
    div().class("play").kid(strip).kid(body).kid(dock)
}

pub fn out_of_reach<M>(vx: &Vx, strip: Node<M>, leave_out: M) -> Node<M> {
    closed(vx, strip, leave_out, "recording")
}

pub fn no_picture<M>(vx: &Vx, strip: Node<M>, leave_out: M) -> Node<M> {
    closed(vx, strip, leave_out, "picture")
}

fn closed<M>(vx: &Vx, strip: Node<M>, leave_out: M, what: &str) -> Node<M> {
    let why = if vx.online {
        format!("This question has no {what}.")
    } else {
        format!("There is no connection, and this {what} has not been loaded. The question opens when you are online again.")
    };
    let go = btn("Leave it out").class("go").id("next").key("go").hotkey("Enter").focus_here().on_click(leave_out);
    scene(strip, div().class("scene").kid(p(why).class("closed")), dock("", vec![go]))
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

pub fn dock<M>(note: impl Into<Str>, buttons: Vec<Node<M>>) -> Node<M> {
    let note = note.into();
    let quiet = note.is_empty();
    div().class("dock").kid(div().class("say").class_if(quiet, "sr").role("status").kid(when(!quiet, || p(note)))).kids(buttons)
}

pub fn check<M>(label: impl Into<Str>, ready: bool, m: M) -> Node<M> {
    dock("", vec![btn(label).class("go").id("check").key("go").hotkey("Enter").disabled(!ready).on_click(m)])
}

pub struct Verdict<M> {
    kind: Told,
    head: Str,
    body: Vec<Node<M>>,
    more: Vec<Node<M>>,
    next: Option<(Str, M)>,
}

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

    pub fn button(mut self, n: Node<M>) -> Self {
        self.more.push(n);
        self
    }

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
        let sign = match self.kind {
            Told::Ok => icon("right"),
            Told::Bad | Told::Info => empty(),
        };
        let go = match self.next {
            Some((label, m)) => btn(label).class("go").id("next").key("go").hotkey("Enter").focus_here().on_click(m),
            None => empty(),
        };
        div()
            .class("dock")
            .class(kind)
            .kid(div().class("say").role("status").kid(p("").class("head").kid(sign).kid(span().text(self.head))).kids(self.body))
            .kids(self.more)
            .kid(go)
    }
}
