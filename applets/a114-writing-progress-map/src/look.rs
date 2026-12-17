//! What the wall looks like. The models are red, as in a tracing book, and the learner's ink
//! covers them from one corner to the other: a part for each step.

use crate::wall::{Can, Entry, Head, NAMES, Sign, can, done};
use crate::{App, Msg, Only, Page};
use ts_core::time;
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;

pub const CSS: &str = r#"
.wp { display: grid; align-content: start; gap: 18px; }
.inked {
  --model: color-mix(in srgb, var(--seal) 74%, var(--paper)); display: inline-grid; place-items: center; width: 1.14em; height: 1.14em; line-height: 1;
  color: transparent; -webkit-text-fill-color: transparent; background: linear-gradient(to top right, var(--fg) 50%, var(--model) 50%) no-repeat;
  background-size: 300% 300%; background-position: calc(100% - var(--q)) var(--q); -webkit-background-clip: text; background-clip: text;
  transition: background-position .42s cubic-bezier(.3, .8, .4, 1); animation: soak .5s cubic-bezier(.3, .7, .4, 1) backwards;
}
@keyframes soak { from { background-position: 75% 25%; } }
.unit { display: grid; gap: 10px; }
.unit > .cited { font-size: 14px; font-weight: 400; color: var(--muted); line-height: 1.4; }
.unit > .cited strong { font-size: 18px; color: var(--fg); }
.signs { display: grid; grid-template-columns: repeat(auto-fill, minmax(78px, 1fr)); gap: 12px 8px; }
.sg { display: grid; justify-items: center; align-content: start; gap: 5px; min-width: 0; padding: 4px 0 6px; border: 0; border-radius: 6px; background: none; cursor: pointer; line-height: 1.2; touch-action: manipulation; }
.sg:hover { background: var(--hush); } .sg:active { transform: translateY(2px); }
.sg .cell { --cell: 70px; font-size: 54px; }
.sg.fresh .cell { box-shadow: 0 0 0 3px var(--accent); }
.sg .en { max-width: 100%; font-size: 13px; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
.three { display: grid; grid-template-columns: repeat(3, 1fr); gap: 3px; width: 70px; }
.three > i { height: 8px; border: 1.5px solid var(--faint); background: var(--paper); }
.three > i.yes { background: var(--fg); border-color: var(--fg); }
.three > i.no { background: repeating-linear-gradient(135deg, var(--faint) 0 1.5px, transparent 1.5px 4px); }
.sg .fin { position: absolute; right: -5px; top: -6px; width: 21px; height: 21px; background: var(--seal); border-radius: 3px; transform: rotate(-6deg); }
.sg .fin::after { content: ""; position: absolute; left: 5px; top: 5px; width: 11px; height: 6px; border: solid var(--paper); border-width: 0 0 2.5px 2.5px; transform: rotate(-45deg); }
.how { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
.how > li { display: grid; justify-items: center; align-content: start; gap: 4px; font-size: 13px; line-height: 1.2; text-align: center; }
.how .inked { font-size: 40px; font-family: var(--font-zh); }
.banner { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 6px 8px 8px 12px; background: color-mix(in srgb, var(--warn) 15%, var(--bg)); border-left: 4px solid var(--warn); }
.news { padding: 10px 12px; border-left: 4px solid var(--accent); background: var(--paper); }

.head { display: flex; flex-wrap: wrap; align-items: center; gap: 16px 22px; }
.head .cell { --cell: 164px; font-size: 130px; }
.head .col { flex: 1 1 130px; gap: 6px; min-width: 0; }
.head .en { font-size: 20px; line-height: 1.3; }
.head .said { font-size: 24px; }
.steps { display: grid; border-top: 1.5px solid var(--grid); }
.steps > li { display: grid; grid-template-columns: 26px 1fr auto; align-items: center; gap: 10px; min-height: 48px; padding: 6px 2px; border-bottom: 1.5px solid var(--grid); line-height: 1.25; }
.steps .three { width: 22px; display: block; } .steps .three > i { display: block; height: 22px; }
.steps .st { color: var(--muted); } .steps > li.yes .st { color: var(--fg); font-weight: 700; }
.tries { display: grid; gap: 10px; padding: 14px; border: 1.5px solid var(--grid); background: var(--paper); }
.tries > .four { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
.tries .btn { padding-inline: 8px; }
.past > li { align-items: baseline; gap: 14px; }
.past .when { flex: none; width: 3.6em; color: var(--muted); font-variant-numeric: tabular-nums; }
@container applet (min-width: 640px) { .two { display: grid; grid-template-columns: 1fr 1fr; gap: 18px 32px; align-items: start; } .signs { gap: 14px 12px; } }
@container applet (max-width: 639px) { .two { display: grid; gap: 18px; } }
@media print { .inked { -webkit-print-color-adjust: exact; print-color-adjust: exact; } }
@container applet (max-width: 340px) {
  .head .cell { --cell: 120px; font-size: 96px; }
}
"#;

/// Name of an applet from its slug, close enough to its title.
fn title(slug: &str) -> String {
    let s = slug.replace('-', " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Text that holds both languages: the Chinese in it gets its own font and voice.
fn mixed<M>(s: &str) -> Vec<Node<M>> {
    let mut out: Vec<(bool, String)> = vec![];
    for c in s.chars() {
        match out.last_mut() {
            Some((zh, t)) if *zh == is_han(c) => t.push(c),
            _ => out.push((is_han(c), c.to_string())),
        }
    }
    out.into_iter().map(|(zh, t)| if zh { span().zh().text(t) } else { text(t) }).collect()
}

/// `17 Dec`
fn day(vx: &Vx, at: f64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let iso = time::iso(at + vx.offset_min * 60_000.0);
    let n = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
    format!("{} {}", n(8..10), MONTHS[(n(5..7) - 1).min(11)])
}

pub fn first(vx: &Vx) -> Node<Msg> {
    start("The map shows for each character whether you can trace it, copy it and write it from memory. There are no results yet.", Msg::Open)
        .mark(vx, "進", "ㄐㄧㄣˋ", "advance")
        .kid(p("To fill the characters with ink, write them in another applet, for example Guided tracing, Copy beside the model or Write from memory.").class("lead"))
        .label("Open the map")
        .kid(btn("See an example").class("btn").id("example").hotkey("e").on_click(Msg::Example))
        .view()
}

/// What a result did, in words.
pub fn what(step: usize, right: bool, before: usize, now: usize) -> String {
    let did = match (step, right) {
        (0, true) => "Traced.",
        (0, false) => "Not traced right.",
        (1, true) => "Copied.",
        (1, false) => "Not copied right.",
        (_, true) => "Written from memory.",
        (_, false) => "Not written right from memory.",
    };
    let more = match now.cmp(&before) {
        _ if now == 3 && before < 3 => " All three steps are done.".to_string(),
        std::cmp::Ordering::Equal => format!(" The ink stays: {now} of 3 steps are done."),
        std::cmp::Ordering::Less => format!(" There is less ink: {now} of 3 steps are done."),
        std::cmp::Ordering::Greater => format!(" {now} of 3 steps {} done.", if now == 1 { "is" } else { "are" }),
    };
    format!("{did}{more}")
}

/// Where the three steps stand, for a screen reader.
fn status(of: [Can; 3]) -> String {
    let one = |(i, c): (usize, Can)| {
        let name = ["trace", "copy", "from memory"][i];
        format!("{name}: {}", state(c))
    };
    of.into_iter().enumerate().map(one).collect::<Vec<_>>().join(", ")
}

fn state(c: Can) -> &'static str {
    match c {
        Can::Untried => "not tried",
        Can::NotYet => "not right yet",
        Can::Yes => "done",
    }
}

fn mark(c: Can) -> Node<Msg> {
    el("i").class(match c {
        Can::Untried => "",
        Can::NotYet => "no",
        Can::Yes => "yes",
    })
}

/// The character in its cell, with ink for the number of steps that are done. The edge of the
/// ink is a diagonal, so that flat characters such as 一 and narrow ones such as 目 both fill
/// in three parts. 25% is no ink and 75% is all of it.
fn inked(c: &str, steps: usize, late: usize) -> Node<Msg> {
    let q = [25.0, 44.0, 56.0, 75.0][steps.min(3)];
    span().class("h inked").zh().style(format!("--q:{q}%;animation-delay:{}ms", late.min(10) * 25)).text(c.to_string())
}

/// The citation of a lesson, word for word, with the book and the lesson number in bold.
fn cited(l: LessonRef) -> Node<Msg> {
    let all = Vx::citation(l);
    let name = format!("Book {}, Lesson {}", l.book, l.lesson);
    match all.split_once(&name) {
        Some((a, b)) => h3("").text(a.to_string()).kid(strong(name)).text(b.to_string()),
        None => h3(all),
    }
}

impl App {
    /// The characters of a group that the filter lets through. Those with the newest results
    /// come first. The others follow: a lesson's by their code, so that the order says
    /// nothing about the lesson, and the practice set in its own order.
    pub fn listed(&self, g: usize) -> Vec<&Sign> {
        let mut all: Vec<&Sign> = self.wall.groups[g]
            .signs
            .iter()
            .map(|i| &self.wall.signs[*i])
            .filter(|s| {
                let l = self.list(&s.c);
                match self.only {
                    Only::All => true,
                    Only::Started => !l.is_empty() && done(l) < 3,
                    Only::Finished => done(l) == 3,
                }
            })
            .collect();
        let last = |s: &Sign| self.list(&s.c).last().map_or(0.0, |e| e.at);
        all.sort_by(|a, b| last(b).total_cmp(&last(a)));
        all
    }

    /// The id of a character's first cell on the wall.
    pub fn id(&self, c: &str) -> Option<String> {
        (0..self.wall.groups.len()).find_map(|g| Some(format!("c-{g}-{}", self.listed(g).iter().position(|s| s.c == c)?)))
    }

    fn banner(&self) -> Node<Msg> {
        when(self.example.is_some(), || {
            div()
                .class("banner")
                .kid(span().text("An example, not your results."))
                .kid(btn("Leave").aria("Leave the example").class("quiet").id("leave").on_click(Msg::Leave))
        })
    }

    pub fn view_wall(&self, vx: &Vx) -> Node<Msg> {
        let all = self.wall.signs.len();
        let finished = self.wall.signs.iter().filter(|s| done(self.list(&s.c)) == 3).count();
        let started = self.wall.signs.iter().filter(|s| !self.list(&s.c).is_empty()).count() - finished;
        let show = |name: &str, n: usize, o: Only| (format!("{name} ({n})").into(), self.only == o, Msg::Only(o));
        let how = ul().class("how").kids((0..4).map(|n| {
            li().kid(inked("永", n, 0).hidden_from_readers())
                .kid(span().text(["not done yet", "1 step done", "2 steps done", "all 3 steps done"][n]))
        }));
        let key = p("The three boxes under a character stand for trace, copy and write from memory. Filled: done. Striped: not right yet.")
            .class("note");
        let mut none = true;
        let groups: Vec<Node<Msg>> = (0..self.wall.groups.len())
            .map(|g| {
                let list = self.listed(g);
                if list.is_empty() {
                    return empty();
                }
                none = false;
                let head = match self.wall.groups[g].head {
                    Head::Lesson(l) => cited(l).class("cited"),
                    Head::Name(n) => h3(n),
                };
                let shown = list.len().min(self.shown);
                let rest = list.len() - shown;
                section()
                    .class("unit")
                    .kid(head)
                    .kid(
                        div()
                            .class("signs")
                            .attr("data-flip", "")
                            .kids(list[..shown].iter().enumerate().map(|(i, s)| self.cell(vx, g, i, shown, s))),
                    )
                    .kid(when(rest > 0, || {
                        let n = rest.min(crate::PAGE);
                        btn(format!("Show {n} more")).class("btn wide").id(format!("more-{g}")).on_click(Msg::More)
                    }))
            })
            .collect();
        div()
            .class("wp")
            .kid(self.banner())
            .kid(when(self.records().is_empty(), || {
                p("No results yet. Write a character in another applet, for example Write from memory. The characters fill when the results arrive.").class("news")
            }))
            .kid(self.news())
            .kid(how)
            .kid(key)
            .kid(choice("Show", vec![show("All", all, Only::All), show("Started", started, Only::Started), show("Finished", finished, Only::Finished)]))
            .kid(when(none, || p("No character here yet.").class("muted")))
            .kids(groups)
    }

    fn news(&self) -> Node<Msg> {
        let Some((c, what)) = &self.news else { return empty() };
        let en = self.wall.find(c).map_or("", |s| s.en.as_str());
        p("").class("news").role("status").kid(span().zh().text(c.clone())).kids(mixed(&format!(" ({en}). {what}")))
    }

    /// One character on the wall. Pressing it opens its history.
    fn cell(&self, _vx: &Vx, g: usize, i: usize, of: usize, s: &Sign) -> Node<Msg> {
        let l = self.list(&s.c);
        let (n, steps) = (done(l), can(l));
        let (back, on) = (i.checked_sub(1).map(|i| format!("c-{g}-{i}")), (i + 1 < of).then(|| format!("c-{g}-{}", i + 1)));
        let en = match &s.word {
            Some(w) => format!("{w} {}", s.en),
            None => s.en.clone(),
        };
        let caption = match &s.word {
            Some(w) => span().class("en").kid(span().zh().text(w.clone())).text(format!(" {}", s.en)),
            None => span().class("en").kids(mixed(&s.en)),
        };
        button()
            .key(s.c.clone())
            .id(format!("c-{g}-{i}"))
            .class("sg")
            .class_if(self.news.as_ref().is_some_and(|n| n.0 == s.c), "fresh")
            .aria(format!("{}, {en}. {}", s.c, status(steps)))
            .on_click(Msg::One(s.c.clone()))
            .on_key(move |e| match e.key.as_str() {
                "ArrowLeft" => back.clone().map(Msg::Go),
                "ArrowRight" => on.clone().map(Msg::Go),
                _ => None,
            })
            .kid(span().class("cell").hidden_from_readers().kid(inked(&s.c, n, i)).kid(when(n == 3, || span().class("fin"))))
            .kid(span().class("three").hidden_from_readers().kids(steps.map(mark)))
            .kid(caption)
    }

    pub fn view_one(&self, vx: &Vx, s: &Sign) -> Node<Msg> {
        let l = self.list(&s.c);
        let (n, steps) = (done(l), can(l));
        let meaning = match &s.word {
            Some(w) => p("").class("en").text("in ").kid(zh::line(&[Tok::new(w)]).view(vx).class("small")).text(format!(" {}", s.en)),
            None => p("").class("en").kids(mixed(&s.en)),
        };
        // The reading stands beside the character, so that the cell shows only the ink.
        let reading = match (vx.ruby, s.syl.first()) {
            (Ruby::Pinyin, Some(x)) => p(x.pinyin()).class("said"),
            (Ruby::Zhuyin, Some(x)) => p("").class("said").kid(span().zh().text(x.zhuyin())),
            _ => empty(),
        };
        let head = div()
            .class("head")
            .kid(
                span()
                    .class("cell")
                    .id("big")
                    .role("img")
                    .aria(format!("{}, {n} of 3 steps done", s.c))
                    .kid(inked(&s.c, n, 0).hidden_from_readers()),
            )
            .kid(div().class("col").kid(reading).kid(meaning).kid(p(next(steps)).id("next")));
        let rows = ul().class("steps").kids(steps.into_iter().enumerate().map(|(i, c)| {
            li().class_if(c == Can::Yes, "yes")
                .kid(span().class("three").hidden_from_readers().kid(mark(c)))
                .kid(span().text(NAMES[i]))
                .kid(span().class("st").text(["Not tried", "Not right yet", "Done"][c as usize]))
        }));
        let lessons =
            self.wall.groups.iter().filter(|g| g.signs.iter().any(|i| self.wall.signs[*i].c == s.c)).filter_map(|g| match g.head {
                Head::Lesson(x) => Some(p(Vx::citation(x)).class("cite")),
                Head::Name(_) => None,
            });
        div()
            .class("wp")
            .kid(self.banner())
            .kid(div().class("row").kid(btn("All characters").class("quiet").id("back").hotkey("Escape").focus_here().on_click(Msg::Back)))
            .kid(head)
            .kid(
                div()
                    .class("two")
                    .kid(div().class("col").kid(rows).kids(lessons))
                    .kid(div().class("col").kid(when(self.example.is_some(), || self.tries())).kid(past(vx, l))),
            )
    }

    /// In the example, the learner can give the character results and watch the ink.
    fn tries(&self) -> Node<Msg> {
        let one = |label: &'static str, step, right| btn(label).class("btn").on_click(Msg::Try(step, right));
        let note = match (&self.news, &self.page) {
            (Some((c, what)), Page::One(open)) if c == open => what.clone(),
            _ => "Press a result and watch the ink.".into(),
        };
        div()
            .class("tries")
            .kid(h3("Try a result"))
            .kid(
                div()
                    .class("four")
                    .kid(one("Traced it", 0, true))
                    .kid(one("Copied it", 1, true))
                    .kid(one("Wrote it from memory", 2, true))
                    .kid(one("Forgot a stroke", 2, false)),
            )
            .kid(p(note).role("status"))
    }
}

/// What to do next with a character.
fn next(steps: [Can; 3]) -> String {
    match steps.iter().position(|c| *c != Can::Yes) {
        Some(0) => "Next: trace it.".into(),
        Some(1) => "Next: copy it beside a model.".into(),
        Some(_) => "Next: write it from memory.".into(),
        None => "All three steps are done.".into(),
    }
}

fn past(vx: &Vx, l: &[Entry]) -> Node<Msg> {
    let list = if l.is_empty() {
        p("No results yet. They appear here when you write this character in another applet.").class("muted")
    } else {
        ul().class("list past").kids(l.iter().rev().take(20).map(|e| {
            let did = ["Traced", "Copied", "From memory"][e.step.min(2)];
            let why = match (e.right, e.error) {
                (false, Some(x)) => format!(" ({})", x.label()),
                _ => String::new(),
            };
            let by = if e.by.is_empty() { "Your try".to_string() } else { title(&e.by) };
            li().kid(span().class("when").text(day(vx, e.at))).kid(
                span()
                    .class("grow")
                    .kid(strong(format!("{did}: {}", if e.right { "right" } else { "wrong" })))
                    .text(format!("{why}. {by}")),
            )
        }))
    };
    div().class("col").kid(h3("History")).kid(list)
}
