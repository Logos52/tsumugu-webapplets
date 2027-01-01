use ts_core::prelude::*;
use ts_grammar::{Checker, Mark};
use ts_lang::script::is_han;
use ts_packs::CheckerPack;

const STOPS: &str = "。！？!?.．｡，,；;\n";
const SECOND_PRESS_MS: f64 = 500.0;

pub fn checker(env: &Env) -> Result<Rc<Checker>, Fault> {
    let pack = env.pack::<CheckerPack>("checker")?;
    Checker::new(&pack).map(Rc::new).map_err(|e| Fault::pack("checker", e))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hint {
    pub before: String,
    pub piece: String,
    pub after: String,
    pub rule: String,
    pub why: String,
}

impl Hint {
    fn new(text: &[char], m: Mark) -> Hint {
        let stop = |c: &char| STOPS.contains(*c);
        let from = text[..m.start].iter().rposition(stop).map_or(0, |i| i + 1);
        let to = text[m.end..].iter().position(stop).map_or(text.len(), |i| m.end + i);
        let part = |a: usize, b: usize| text[a..b].iter().collect::<String>();
        Hint {
            before: part(from, m.start).trim_start().into(),
            piece: part(m.start, m.end),
            after: part(m.end, to).trim_end().into(),
            rule: m.rule,
            why: m.why,
        }
    }

    fn is(&self, other: &Hint) -> bool {
        (&self.rule, &self.before, &self.piece, &self.after) == (&other.rule, &other.before, &other.piece, &other.after)
    }

    fn whole(&self) -> String {
        format!("{}{}{}", self.before, self.piece, self.after)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hints {
    pub seen: Option<String>,
    pub open: Vec<Hint>,
    pub fine: Vec<Hint>,
    #[serde(skip)]
    pub moved_at: Option<f64>,
}

impl Hints {
    pub fn finds(&mut self, checker: &Checker, text: &str) -> bool {
        if self.has_seen(text) {
            return false;
        }
        let chars: Vec<char> = text.chars().collect();
        let found = checker.check(text).into_iter().map(|m| Hint::new(&chars, m));
        self.open = found.filter(|h| !self.fine.iter().any(|f| f.is(h))).collect();
        self.seen = Some(text.into());
        !self.open.is_empty()
    }

    pub fn holds<M: 'static>(&mut self, checker: &Checker, text: &str, cx: &mut Cx<M>) -> bool {
        if self.has_seen(text) && self.just_moved(cx.now) {
            return true;
        }
        let found = self.finds(checker, text);
        if found {
            self.moved_at = Some(cx.now);
            cx.announce(self.title());
            cx.focus("places");
        }
        found
    }

    fn just_moved(&self, now: f64) -> bool {
        self.moved_at.is_some_and(|at| (0.0..SECOND_PRESS_MS).contains(&(now - at)))
    }

    pub fn has_seen(&self, text: &str) -> bool {
        self.seen.as_deref() == Some(text)
    }

    pub fn is_fine<M: 'static>(&mut self, n: usize, cx: &mut Cx<M>) {
        if n >= self.open.len() || self.just_moved(cx.now) {
            return;
        }
        self.moved_at = Some(cx.now);
        self.fine.push(self.open.remove(n));
        if self.open.is_empty() {
            cx.announce("Nothing left to check");
            cx.focus("check");
        } else {
            cx.focus(format!("fine-{}", n.min(self.open.len() - 1)));
        }
    }

    pub fn button(&self, text: &str) -> &'static str {
        match &self.seen {
            None => "Check",
            Some(_) if self.has_seen(text) => "Compare with the model",
            Some(_) => "Check again",
        }
    }

    pub fn note(&self, text: &str) -> &'static str {
        if !text.chars().any(is_han) {
            "The grammar check reads characters only."
        } else if self.open.is_empty() && self.fine.iter().all(|h| !text.contains(&h.whole())) {
            "The grammar check found no mistake, but it doesn’t catch everything."
        } else {
            ""
        }
    }

    fn title(&self) -> String {
        match self.open.len() {
            1 => "1 place to check".into(),
            n => format!("{n} places to check"),
        }
    }

    pub fn view<M>(&self, fine: impl Fn(usize) -> M) -> Node<M> {
        let row = |(n, h): (usize, &Hint)| {
            let button = btn("It’s fine").class("quiet").id(format!("fine-{n}"));
            el("li")
                .kid(
                    div()
                        .kid(p("").class("place").zh().text(h.before.clone()).kid(piece(&h.piece)).text(h.after.clone()))
                        .kid(p("").class("why").kid(zh::mixed(&h.why))),
                )
                .kid(button.aria(format!("It’s fine: {}", h.piece)).on_click(fine(n)))
        };
        when(!self.open.is_empty(), || {
            div()
                .class("places")
                .id("places")
                .attr("tabindex", "-1")
                .role("group")
                .aria(self.title())
                .kid(h3(self.title()))
                .kid(p("Change your text, or press “It’s fine” if you meant it that way."))
                .kid(el("ul").kids(self.open.iter().enumerate().map(row)))
        })
    }

    pub fn told<M>(&self, own: &str) -> Node<M> {
        let (mut done, mut line, mut why) = (0, span(), vec![]);
        for h in &self.open {
            let Some(at) = own.find(&h.whole()).map(|at| at + h.before.len()).filter(|at| *at >= done) else { continue };
            line = line.kid(zh::mixed(&own[done..at])).kid(piece(&h.piece));
            done = at + h.piece.len();
            why.push(p("").class("why").text("Check this: ").kid(zh::mixed(&h.why)));
        }
        div().class("own").kid(line.kid(zh::mixed(&own[done..]))).kids(why)
    }
}

fn piece<M>(s: &str) -> Node<M> {
    span().class("piece").zh().text(s.to_string())
}
