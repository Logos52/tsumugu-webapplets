//! What the map looks like. A skill is a practice-book square; each level fills one quarter.

use crate::map::{Answer, Group, Head, LEVELS, LOOSE, Skilled, level};
use crate::{App, Msg, Page};
use std::collections::BTreeSet;
use ts_core::time;
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;

/// Answers in the chart.
const CHART: usize = 15;

pub const CSS: &str = r#"
.map { display: grid; align-content: start; gap: 20px; }
.fd { --side: 46px; position: relative; display: block; flex: none; width: var(--side); height: var(--side); border: 2px solid var(--grid); background: var(--paper); }
.fd::before { content: ""; position: absolute; inset: 0; opacity: .6; background: linear-gradient(var(--grid), var(--grid)) 50% 0 / 1px 100% no-repeat, linear-gradient(var(--grid), var(--grid)) 0 50% / 100% 1px no-repeat; }
.fd > i { position: absolute; width: calc(50% - 3px); height: calc(50% - 3px); background: var(--grid); transform: scale(0); transition: transform .34s cubic-bezier(.3, 1.4, .5, 1), background-color .3s; }
.fd > i:nth-child(1) { left: 2px; top: 2px; } .fd > i:nth-child(2) { right: 2px; top: 2px; }
.fd > i:nth-child(3) { left: 2px; bottom: 2px; } .fd > i:nth-child(4) { right: 2px; bottom: 2px; }
.fd > i.on { transform: none; animation: fillq .3s cubic-bezier(.3, 1.3, .5, 1) backwards; }
@keyframes fillq { from { transform: scale(0); } }
.fd.full { border-color: var(--seal); } .fd.full > i { background: var(--seal); }
.fd.full::after { content: ""; position: absolute; left: 26%; top: 24%; width: 48%; height: 26%; border: solid var(--paper); border-width: 0 0 .09em .09em; font-size: var(--side); transform: rotate(-45deg); }
.keyed { display: grid; grid-template-columns: repeat(auto-fit, minmax(58px, 1fr)); gap: 8px 4px; }
.keyed > li { display: grid; justify-items: center; align-content: start; gap: 5px; font-size: 13px; line-height: 1.2; text-align: center; }
.keyed .fd { --side: 30px; }
.keyed b { font-size: 17px; font-variant-numeric: tabular-nums; }
.unit { display: grid; gap: 10px; }
.unit > .cited { font-size: 14px; font-weight: 400; color: var(--muted); line-height: 1.4; }
.unit > .cited strong { font-size: 18px; color: var(--fg); }
.skills { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 10px; }
.sk {
  display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 76px; padding: 9px 8px 9px 10px; border: 1px solid var(--line); border-radius: var(--radius);
  background: var(--paper); text-align: start; cursor: pointer; line-height: 1.25; touch-action: manipulation;
}
.sk:hover { border-color: var(--accent); } .sk:active { transform: translateY(2px); }
.sk.fresh { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }
.sk > .col { gap: 3px; min-width: 0; }
.sk .name { font-size: 15px; }
.sk .lv { font-size: 14px; color: var(--muted); } .sk.tried .lv { font-weight: 700; color: var(--fg); }
.banner { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 6px 8px 8px 12px; background: color-mix(in srgb, var(--warn) 15%, var(--bg)); border-left: 4px solid var(--warn); }
.news { padding: 10px 12px; border-left: 4px solid var(--accent); background: var(--paper); }

.skill { display: grid; align-content: start; gap: 18px; }
.skill > .head { display: flex; align-items: center; gap: 18px; }
.skill .fd.huge { --side: 112px; border-width: 3px; }
.skill > .head > .col { gap: 6px; }
.skill .lv { font-size: 24px; font-weight: 700; line-height: 1.2; }
.next { max-width: 60ch; }
.chart { display: grid; grid-template-columns: auto 1fr; gap: 0 8px; }
.chart > .names { display: grid; grid-template-rows: repeat(4, 30px) 26px; font-size: 13px; color: var(--muted); }
.chart > .names > span { align-self: center; text-align: end; }
.chart > .bars2 { display: flex; border-left: 2px solid var(--grid); }
.chart .c1 { flex: 0 1 34px; min-width: 0; display: grid; grid-template-rows: repeat(4, 30px) 26px; }
.chart .c1 > i { border: solid var(--line); border-width: 1px 1px 0 0; }
.chart .c1 > i.on { background: color-mix(in srgb, var(--grid) 62%, var(--paper)); border-color: var(--paper); }
.chart .c1 > i.on.top { background: var(--grid); }
.chart .c1 > i.seal { background: var(--seal); }
.chart .c1 > b { display: grid; place-items: center; border-top: 2px solid var(--grid); font-size: 16px; line-height: 1; }
.chart .c1 > b.no { color: var(--bad); font-size: 22px; }
.days > li { flex-wrap: wrap; gap: 4px 14px; }
.days .when { flex: none; width: 3.6em; color: var(--muted); }
.tries { display: grid; gap: 10px; padding: 14px; border: 1.5px solid var(--grid); background: var(--paper); }
.tries > .three { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; }
.tries .btn { padding-inline: 6px; }
@container applet (min-width: 640px) { .two { display: grid; grid-template-columns: 1fr 1fr; gap: 18px 32px; align-items: start; } }
@container applet (max-width: 639px) { .two { display: grid; gap: 18px; } }
@container applet (max-width: 340px) { .skills { grid-template-columns: 1fr; } .sk { min-height: 60px; } }
@container applet (max-width: 340px) {
  .keyed { grid-template-columns: repeat(5, 1fr); gap: 2px; } .keyed > li { font-size: 12px; }
}
"#;

/// Text that holds both languages: the Chinese in it gets its own font and voice.
fn mixed<M>(s: &str) -> Vec<Node<M>> {
    let mut out: Vec<(bool, String)> = vec![];
    for c in s.chars() {
        let zh = is_han(c) || c == '…' && out.last().is_some_and(|l| l.0);
        match out.last_mut() {
            Some((k, t)) if *k == zh => t.push(c),
            _ => out.push((zh, c.to_string())),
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
    start("The map shows how well you know each skill: attempted, familiar, proficient or mastered. There are no results yet.", Msg::Open)
        .mark(vx, "課", "ㄎㄜˋ", "lesson")
        .kid(p("To fill the map, do a round in another applet, for example Listen and pick or Fill in the blank.").class("lead"))
        .label("Open the map")
        .kid(btn("See an example").class("btn").id("example").hotkey("e").on_click(Msg::Example))
        .view()
}

/// What changed, or nothing when the level is the same.
pub fn moved(before: usize, now: usize) -> Option<String> {
    (before != now).then(|| format!("{} {}.", if now > before { "Up to" } else { "Down to" }, LEVELS[now].to_lowercase()))
}

/// What the next level takes. Only the last ten answers count.
fn takes(now: usize) -> &'static str {
    match now {
        0 => "One answer makes it attempted.",
        1 => "Familiar takes at least 3 answers, with 6 of 10 right.",
        2 => "Proficient takes at least 5 answers, with 8 of 10 right.",
        3 => "Mastered takes at least 8 answers with 9 of 10 right, no hints, and the last 3 right.",
        _ => "This is the highest level. Mistakes and hints can lower it again.",
    }
}

/// The square of a skill. It is hidden from screen readers; the level stands beside it.
fn square(level: usize, late: usize) -> Node<Msg> {
    span()
        .class("fd")
        .class_if(level == 4, "full")
        .hidden_from_readers()
        .kids((0..4).map(|q| el("i").class_if(q < level, "on").style(format!("animation-delay:{}ms", late.min(8) * 18 + q * 45))))
}

impl App {
    /// The id of a skill's square on the map.
    pub fn id(&self, key: &str) -> Option<String> {
        self.map.groups.iter().enumerate().find_map(|(g, x)| Some(format!("t-{g}-{}", x.skills.iter().position(|s| s.key == key)?)))
    }

    /// The group for words without a lesson is left out while there is nothing for it.
    fn visible(&self, g: &Group) -> bool {
        g.head != Head::Name(LOOSE) || self.map.loose || g.skills.iter().any(|s| self.level(&s.key) > 0)
    }

    fn banner(&self) -> Node<Msg> {
        when(self.example.is_some(), || {
            div()
                .class("banner")
                .kid(span().text("An example, not your results."))
                .kid(btn("Leave").aria("Leave the example").class("quiet").id("leave").on_click(Msg::Leave))
        })
    }

    pub fn view_map(&self) -> Node<Msg> {
        let mut n = [0; LEVELS.len()];
        for s in self.map.groups.iter().filter(|g| self.visible(g)).flat_map(|g| &g.skills) {
            n[self.level(&s.key)] += 1;
        }
        let legend = ul()
            .class("keyed")
            .kids((0..LEVELS.len()).rev().map(|l| li().kid(square(l, 0)).kid(span().text(LEVELS[l])).kid(strong(n[l].to_string()))));
        let lessons = self.map.groups.iter().filter(|g| matches!(g.head, Head::Lesson(_))).count();
        let hidden = lessons.saturating_sub(self.shown);
        let mut late = 0;
        let groups = self.map.groups.iter().enumerate().map(|(g, x)| {
            if !self.visible(x) || matches!(x.head, Head::Lesson(_)) && g >= self.shown {
                return empty();
            }
            let head = match &x.head {
                Head::Lesson(l) => cited(*l).class("cited"),
                Head::Name(n) => h3(*n),
            };
            let of = x.skills.len();
            let tiles = x.skills.iter().enumerate().map(|(i, s)| {
                late += 1;
                self.tile(g, i, of, s, late)
            });
            let more = when(hidden > 0 && g + 1 == self.shown, || {
                btn(format!("Show {} more lessons", hidden.min(crate::PAGE))).class("btn").id("more").on_click(Msg::More)
            });
            section().class("unit").kid(head).kid(div().class("skills").kids(tiles)).kid(more)
        });
        div()
            .class("map")
            .kid(self.banner())
            .kid(when(self.answers().is_empty(), || {
                p("No results yet. Do a round in another applet, for example Listen and pick. The squares fill when the results arrive.")
                    .class("news")
            }))
            .kid(self.news())
            .kid(legend)
            .kids(groups)
    }

    fn news(&self) -> Node<Msg> {
        let Some((k, what)) = &self.news else { return empty() };
        let Some(s) = self.map.find(k) else { return empty() };
        p("").class("news").role("status").kids(mixed(&s.label)).kid(text(format!(": {what}")))
    }

    fn tile(&self, g: usize, i: usize, of: usize, s: &Skilled, late: usize) -> Node<Msg> {
        let l = self.level(&s.key);
        let (back, on) = (i.checked_sub(1).map(|i| format!("t-{g}-{i}")), (i + 1 < of).then(|| format!("t-{g}-{}", i + 1)));
        button()
            .id(format!("t-{g}-{i}"))
            .class("sk")
            .class_if(l > 0, "tried")
            .class_if(self.news.as_ref().is_some_and(|n| n.0 == s.key), "fresh")
            .aria(format!("{}, {}", s.label, LEVELS[l]))
            .on_click(Msg::Skill(s.key.clone()))
            .on_key(move |e| match e.key.as_str() {
                "ArrowLeft" => back.clone().map(Msg::Go),
                "ArrowRight" => on.clone().map(Msg::Go),
                _ => None,
            })
            .kid(square(l, late))
            .kid(span().class("col").kid(span().class("name").kids(mixed(&s.label))).kid(span().class("lv").text(LEVELS[l])))
    }

    pub fn view_skill(&self, vx: &Vx, s: &Skilled) -> Node<Msg> {
        let none = vec![];
        let list = self.answers().get(&s.key).unwrap_or(&none);
        let l = level(list);
        let about = s
            .pattern
            .as_ref()
            .map_or_else(empty, |(frame, en)| div().class("col").kid(p("").kids(mixed(frame))).kid(p(en.clone()).class("muted")));
        let head = div()
            .class("head")
            .kid(div().id("big").kid(square(l, 0).class("huge")))
            .kid(div().class("col").kid(h2("").kids(mixed(&s.label))).kid(p(LEVELS[l]).class("lv").id("level")));
        let results = if list.is_empty() {
            p("No results yet. They appear here when you practise this skill in another applet.").class("muted")
        } else {
            chart(list)
        };
        div()
            .class("skill")
            .kid(self.banner())
            .kid(div().class("row").kid(btn("All skills").class("quiet").id("back").hotkey("Escape").focus_here().on_click(Msg::Back)))
            .kid(head)
            .kid(about)
            .kid(s.lesson.map_or_else(empty, |l| p(Vx::citation(l)).class("cite")))
            .kid(
                div()
                    .class("two")
                    .kid(
                        div()
                            .class("col")
                            .kid(h3("Level after each answer"))
                            .kid(results)
                            .kid(p(takes(l)).class("next"))
                            .kid(p("The last 10 answers count. A right answer after a hint counts half.").class("note")),
                    )
                    .kid(div().class("col").kid(when(self.example.is_some(), || self.tries())).kid(days(vx, list)).kid(wrong(vx, list))),
            )
    }

    /// In the example, the learner can give the skill answers and watch the square.
    fn tries(&self) -> Node<Msg> {
        let one = |label: &'static str, right, hint| btn(label).class("btn").on_click(Msg::Try(right, hint));
        let note = match (&self.news, &self.page) {
            (Some((k, what)), Page::Skill(open)) if k == open => what.clone(),
            _ => "Press an answer and watch the square.".into(),
        };
        div()
            .class("tries")
            .kid(h3("Try an answer"))
            .kid(
                div()
                    .class("three")
                    .kid(one("Right", true, false))
                    .kid(one("Right after a hint", true, true))
                    .kid(one("Wrong", false, false)),
            )
            .kid(p(note).role("status"))
    }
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

/// One column for each answer: as high as the level after it, with right or wrong under it.
fn chart(list: &[Answer]) -> Node<Msg> {
    let from = list.len().saturating_sub(CHART);
    let after: Vec<usize> = (from..list.len()).map(|i| level(&list[..=i])).collect();
    let said: Vec<String> = after
        .iter()
        .zip(&list[from..])
        .map(|(l, a)| format!("{}, {}", if a.right { "right" } else { "wrong" }, LEVELS[*l].to_lowercase()))
        .collect();
    let columns = after.iter().zip(&list[from..]).map(|(l, a)| {
        div()
            .class("c1")
            .kids((1..5).rev().map(|r| el("i").class_if(r <= *l, "on").class_if(r == *l, "top").class_if(r == *l && r == 4, "seal")))
            .kid(el("b").class_if(!a.right, "no").text(match (a.right, a.hint) {
                (true, false) => "✓",
                (true, true) => "½",
                _ => "×",
            }))
    });
    div()
        .class("chart")
        .id("chart")
        .role("img")
        .aria(format!("The last {} answers, oldest first: {}.", after.len(), said.join("; ")))
        .kid(div().class("names").kids(LEVELS[1..].iter().rev().map(|n| span().text(*n))).kid(span().text("Answer")))
        .kid(div().class("bars2").kids(columns))
}

fn days(vx: &Vx, list: &[Answer]) -> Node<Msg> {
    if list.is_empty() {
        return empty();
    }
    let mut rows: Vec<(String, usize, usize)> = vec![];
    for a in list.iter().rev() {
        let d = day(vx, a.at);
        if rows.last().is_none_or(|r| r.0 != d) {
            rows.push((d, 0, 0));
        }
        if let Some(r) = rows.last_mut() {
            r.1 += usize::from(a.right);
            r.2 += 1;
        }
    }
    div().class("col").kid(h3("Results by day")).kid(
        ul().class("list days").kids(
            rows.into_iter()
                .take(10)
                .map(|(d, right, of)| li().kid(span().class("when").text(d)).kid(span().text(format!("{right} of {of} right")))),
        ),
    )
}

/// Words whose last answer in this skill was wrong, the newest first.
fn wrong(vx: &Vx, list: &[Answer]) -> Node<Msg> {
    let mut seen = BTreeSet::new();
    let mut rows = vec![];
    for a in list.iter().rev().filter(|a| !a.word.is_empty()) {
        if !seen.insert(&a.word) || a.right || rows.len() == 5 {
            continue;
        }
        let en = vx.env.word(&a.word).map(|w| w.en.clone()).or_else(|| vx.env.lex.get(&a.word).map(|e| e.en.clone()));
        if let Some(en) = en {
            rows.push(li().kid(screen::word_row(vx, &a.word, &en)));
        }
    }
    when(!rows.is_empty(), || div().class("col").kid(h3("Words to look at again")).kid(ul().class("list").kids(rows)))
}
