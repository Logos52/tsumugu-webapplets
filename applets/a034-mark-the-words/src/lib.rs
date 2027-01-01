pub mod hunts;

use hunts::{HUNTS, Hunt};
use ts_kit::packs::{Passage, SentencePack, text};
use ts_kit::prelude::*;

type At = (usize, usize);

#[derive(Clone)]
pub struct Search {
    pub p: Passage,
    pub hunt: &'static Hunt,
    pub want: BTreeSet<At>,
    either: BTreeSet<At>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub marked: BTreeSet<At>,
}

impl Search {
    fn new(all: &[Passage], hunt: &'static Hunt) -> Option<Search> {
        let p = all.iter().find(|p| p.id == hunt.text)?.clone();
        let find = |of: &[(usize, &str)]| -> Option<BTreeSet<At>> {
            let mut out = BTreeSet::new();
            for (l, w) in of {
                let before = out.len();
                out.extend(p.lines.get(*l)?.t.iter().enumerate().filter(|(_, t)| t.w == *w).map(|(k, _)| (*l, k)));
                (out.len() > before).then_some(())?;
            }
            Some(out)
        };
        let (want, either) = (find(hunt.want)?, find(hunt.either)?);
        Some(Search { p, hunt, want, either })
    }
    fn word(&self, at: At) -> &str {
        &self.p.lines[at.0].t[at.1].w
    }
    fn found(&self, item: &Item) -> usize {
        self.want.intersection(&item.marked).count()
    }
    fn too_many(&self, item: &Item) -> Vec<At> {
        item.marked.iter().copied().filter(|at| !self.want.contains(at) && !self.either.contains(at)).collect()
    }
    fn words(&self, of: impl IntoIterator<Item = At>) -> String {
        of.into_iter().map(|at| self.word(at)).collect::<Vec<_>>().join(" ")
    }
}

impl Task for Search {
    type Item = Item;
    type Act = At;
    const META: Meta = Meta {
        no: 34,
        slug: "mark-the-words",
        title: "Mark the words",
        how: "Read a short text and press every word of the kind you are asked for. Press a word again to take the mark away.",
        packs: &["sentences"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Look for one kind of word in a short text and mark all of them.";
    const SIGN: &'static str = "pencil";
    const ROUND: usize = 5;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = env.pack::<SentencePack>("sentences")?.passages;
        Ok(HUNTS.iter().filter_map(|h| Search::new(&all, h)).collect())
    }
    fn id(&self) -> &str {
        self.hunt.id
    }
    fn kind(&self) -> usize {
        self.hunt.kind
    }
    fn letters(&self) -> String {
        self.p.lines.iter().map(|l| text(&l.t)).chain([self.hunt.why.to_string()]).collect()
    }
    fn fresh(&self, _rng: &mut Rng) -> Item {
        Item::default()
    }
    fn fits(&self, item: &Item) -> bool {
        item.marked.iter().all(|(l, k)| self.p.lines.get(*l).and_then(|l| l.t.get(*k)).is_some_and(|t| !t.is_punct()))
    }
    fn act(&self, item: &mut Item, at: At, cx: &mut Cx<Of<Self>>) -> bool {
        if item.marked.remove(&at) {
            cx.sfx(Sfx::Pick);
        } else {
            item.marked.insert(at);
            cx.sfx(Sfx::Tap);
        }
        false
    }
    fn ready(&self, item: &Item) -> bool {
        !item.marked.is_empty()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let right = self.found(item) == self.want.len() && self.too_many(item).is_empty();
        let answer = Answer::new(right, self.words(item.marked.iter().copied()), self.words(self.want.iter().copied()));
        answer.focus("next", "text")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let lines = self.p.lines.iter().enumerate().map(|(l, line)| {
            let syl = zh::in_line(vx.env, &line.t, |_| true);
            let face = |k: usize| zh::chars(&line.t[k].w, &syl[k], vx.ruby_for(&line.t[k].w));
            let mark = |k: usize| match (self.want.contains(&(l, k)), item.marked.contains(&(l, k))) {
                (true, true) => "hit",
                (true, false) => "missed",
                (false, true) if !self.either.contains(&(l, k)) => "extra",
                _ => "",
            };
            let said = |k: usize| match mark(k) {
                "hit" => ", right",
                "missed" => ", not marked",
                "extra" => ", marked, does not belong here",
                _ => "",
            };
            let mut out = span().class("line").zh().id(format!("line-{l}"));
            if told.is_none() {
                out = out.attr("data-roving", "");
            }
            let mut k = 0;
            while k < line.t.len() {
                let from = k;
                k += 1;
                while k < line.t.len() && line.t[k].is_punct() {
                    k += 1;
                }
                out = out.kid(span().class("g").kids((from..k).map(|k| {
                    let t = &line.t[k];
                    if t.is_punct() {
                        return span().class("pu").text(t.w.clone());
                    }
                    if told.is_some() {
                        let said = when(!said(k).is_empty(), || span().class("sr").attr("lang", "en").text(said(k)));
                        return span().class("w").class(mark(k)).kid(face(k)).kid(said);
                    }
                    let on = item.marked.contains(&(l, k));
                    button()
                        .class("word w")
                        .class_if(on, "on")
                        .id(format!("w-{l}-{k}"))
                        .aria(t.w.clone())
                        .attr("aria-pressed", if on { "true" } else { "false" })
                        .kid(face(k))
                        .on_click(RoundMsg::Do((l, k)))
                })));
            }
            div().class("row").kid(out).kid(p(line.en.clone()).class("muted"))
        });
        div()
            .class("task")
            .class_if(told.is_some(), "results")
            .kid(h2(self.hunt.ask).class("ask"))
            .kid(div().class("text").id("text").kids(lines))
    }
    fn note(&self, item: &Item) -> String {
        match (item.marked.len(), self.want.len()) {
            (0, n) => format!("{n} to find"),
            (m, n) => format!("{m} marked, {n} to find"),
        }
    }
    fn head(&self, item: &Item, right: bool) -> String {
        let (found, all, extra) = (self.found(item), self.want.len(), self.too_many(item).len());
        match extra {
            _ if right => format!("All {all} found"),
            0 => format!("{found} of {all} found"),
            1 => format!("{found} of {all} found, and one that does not belong"),
            n => format!("{found} of {all} found, and {n} that do not belong"),
        }
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        self.hunt.why.into()
    }
    fn line(&self) -> Vec<Tok> {
        self.want.iter().map(|at| Tok::new(self.word(*at))).collect()
    }
    fn meaning(&self) -> String {
        self.hunt.ask.into()
    }
}

pub type App = Rounds<Search>;

ts_kit::applet!(App);
