//! What the ladders look like. A row of a ladder is the space above a rung, and the word
//! stands in the row of the rung it has reached. The lowest row is the ground.

use crate::ladder::{Books, Move, RUNGS, TAKES};
use crate::{App, Msg};
use ts_core::time;
use ts_kit::prelude::*;
use ts_kit::sched::ladder::Change;

pub const CSS: &str = r#"
.walls { display: grid; align-content: start; gap: 16px; }
.walls > .side { display: grid; align-content: start; gap: 14px; }
.ov { position: relative; display: grid; padding-inline: 7px; }
.ov::before, .ov::after, .lad::before, .lad::after { content: ""; position: absolute; z-index: 1; top: 0; bottom: 0; width: 5px; border-radius: 3px; background: var(--grid); }
.ov::before, .lad::before { left: 0; } .ov::after, .lad::after { right: 0; }
.ov > button {
  display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 44px; padding: 4px 14px; border: 0;
  border-bottom: 4px solid var(--grid); background: none; text-align: start; cursor: pointer; line-height: 1.2;
}
.ov > button:last-child { border-bottom: 0; color: var(--muted); }
.ov > button:hover { background: var(--hush); }
.ov > button[aria-pressed="true"] { background: color-mix(in srgb, var(--accent) 17%, var(--paper)); font-weight: 700; }
.ov > button:focus-visible { outline-offset: -3px; }
.ov .n { font-size: 20px; font-weight: 700; font-variant-numeric: tabular-nums; }
.sides { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
.sides > button { padding-inline: 8px; }
.sides > button .tick { display: inline-block; width: 16px; height: 16px; flex: none; border: 1.5px solid currentColor; border-radius: 3px; font-size: 14px; line-height: 13px; text-align: center; }

.wall { display: grid; grid-template-columns: repeat(auto-fill, minmax(134px, 1fr)); gap: 12px; }
.lc {
  display: grid; justify-items: center; align-content: start; gap: 8px; min-width: 0; padding: 20px 6px 10px; border: 1px solid var(--line); border-radius: var(--radius);
  background: var(--paper); cursor: pointer; line-height: 1.25; touch-action: manipulation;
}
.lc:hover { border-color: var(--accent); }
.lc:active { transform: translateY(2px); }
.lc.fresh { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }
.lc .en { font-size: 15px; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.lad { --gap: 25px; position: relative; width: 74px; height: calc(var(--gap) * 5); }
.lad > i { position: absolute; left: 4px; right: 4px; bottom: calc(var(--gap) * var(--n)); height: 4px; margin-bottom: -4px; background: color-mix(in srgb, var(--grid) 34%, var(--paper)); }
.lad > i.by { background: var(--grid); }
.lad > i.ground { left: -18px; right: -18px; height: 3px; margin-bottom: -3px; background: var(--faint); }
.plate {
  position: absolute; z-index: 2; left: 50%; bottom: 0; display: inline-flex; padding: 1px 5px 2px 8px; border: 2px solid var(--seal); border-radius: 6px;
  background: var(--paper); font-size: 21px; line-height: 1.3; white-space: nowrap;
  transform: translate(-50%, calc(var(--at) * var(--gap) * -1)); transition: transform .38s cubic-bezier(.3, 1.35, .5, 1);
  animation: climb .42s cubic-bezier(.25, .8, .35, 1) backwards;
}
.plate.bare { padding-inline: 8px; }
@keyframes climb { from { transform: translate(-50%, 0); } }
.pegs { display: flex; gap: 10px; font-size: 13px; color: var(--muted); }
.pegs > span { padding-bottom: 2px; border-bottom: 3px dashed var(--line); }
.pegs > .has { color: var(--fg); border-bottom: 3px solid var(--grid); }

.one { display: grid; align-content: start; gap: 16px; }
.one > .top { display: flex; align-items: center; gap: 12px; }
.one .what { font-size: 20px; line-height: 1.3; }
.tall { display: grid; grid-template-columns: 112px 1fr; gap: 0 26px; padding: 14px 0 4px 18px; }
.tall > .lad { --gap: 62px; width: 112px; }
.tall .plate { font-size: 34px; padding: 2px 8px 3px 12px; }
.tall .plate.long { font-size: 24px; }
.tall > ol > li { height: 62px; display: grid; align-content: end; padding-bottom: 1px; line-height: 1.2; font-size: 15px; color: var(--muted); }
.tall > ol > li > strong { font-size: 17px; }
.tall > ol > li.here > strong { color: var(--seal); }
.tall > ol > li.here, .tall > ol > li.next { color: var(--fg); }
.rungs2 { display: grid; gap: 8px; }
.rungs2 > div { display: grid; grid-template-columns: 1fr auto; gap: 12px; padding: 6px 2px; border-bottom: 4px dashed var(--line); }
.rungs2 > div.has { border-bottom: 4px solid var(--grid); }
.tries { display: grid; gap: 10px; padding: 14px; border: 1.5px solid var(--grid); background: var(--paper); }
.tries > .four { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
.tries .btn { padding-inline: 8px; line-height: 1.2; }
.tries > p[role="status"] { min-height: 2.9em; }
.moves > li { align-items: baseline; gap: 14px; }
.moves time, .moves .when { flex: none; width: 3.6em; color: var(--muted); font-variant-numeric: tabular-nums; }
.banner { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 6px 8px 8px 12px; background: color-mix(in srgb, var(--warn) 15%, var(--bg)); border-left: 4px solid var(--warn); }
@container applet (min-width: 640px) {
  .walls { grid-template-columns: 250px 1fr; gap: 20px 24px; }
  .walls > .full { grid-column: 1 / -1; }
  .walls > .side { position: sticky; top: 12px; }
  .two { display: grid; grid-template-columns: 1.3fr 1fr; gap: 16px 28px; align-items: start; }
}
@container applet (max-width: 639px) { .two { display: grid; gap: 16px; } }
@container applet (max-width: 340px) {
  .tall { grid-template-columns: 84px 1fr; gap: 0 18px; padding-left: 12px; } .tall > .lad { width: 84px; }
  .tall .plate { font-size: 28px; } .tall > ol > li { font-size: 14px; } .tall > ol > li > strong { font-size: 15px; }
}
"#;

/// Name of an applet from its slug, close enough to its title.
fn title(slug: &str) -> String {
    let s = slug.replace('-', " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// `17 Dec`
fn day(vx: &Vx, at: f64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let iso = time::iso(at + vx.offset_min * 60_000.0);
    let n = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
    format!("{} {}", n(8..10), MONTHS[(n(5..7) - 1).min(11)])
}

fn words(n: usize) -> String {
    if n == 1 { "1 word".into() } else { format!("{n} words") }
}

pub fn first(vx: &Vx) -> Node<Msg> {
    start("Each of your words stands on a ladder: seen, recognised, recalled, produced in a sentence. There are no results yet.", Msg::Open)
        .mark(vx, "梯", "ㄊㄧ", "ladder")
        .kid(
            p("To move a word up, answer questions about it in another applet, for example Listen and pick or Typed-answer recall.")
                .class("lead"),
        )
        .label("Open the ladders")
        .kid(btn("See an example").class("btn").id("example").hotkey("e").on_click(Msg::Example))
        .view()
}

/// What an answer did, in words.
pub fn explain(before: usize, skill: Skill, right: bool, change: Change) -> String {
    let name = |r: usize| RUNGS[r].to_lowercase();
    match change {
        Change::Up(r) => format!("Right. Up to {}.", name(1 + r as usize)),
        Change::Down(r) => format!("Wrong. Down one rung, to {}.", name(1 + r as usize)),
        Change::Tone(yes) => (if yes { "Right. The tone rung is reached." } else { "Wrong. The tone rung is lost." }).into(),
        Change::Writing(yes) => {
            (if yes { "Every character is right. The handwriting rung is reached." } else { "Wrong. The handwriting rung is lost." }).into()
        }
        Change::Same => match (right, skill) {
            (true, Skill::Tone | Skill::Write) => "Right. This rung was reached before.".into(),
            (true, _) if before == 4 => "Right. The word is on the top rung already.".into(),
            (true, _) => format!("Right, but to reach {} it takes a harder answer.", name(before + 1)),
            (false, _) if before == 0 => "Wrong. The word is met, so it stands on seen.".into(),
            (false, _) => format!("Wrong. The word stays on {}, because this question belongs to a higher rung.", name(before)),
        },
    }
}

/// The drawing. It is hidden from screen readers; the text beside it says the same.
fn drawing(vx: &Vx, w: &Word, step: usize, late: usize) -> Node<Msg> {
    let ruby = vx.ruby_for(&w.w);
    let plate = zh::word(w, ruby).class("plate").class_if(ruby == Ruby::None, "bare").class_if(w.syl.len() > 2, "long");
    div()
        .class("lad")
        .hidden_from_readers()
        .style(format!("--at:{step}"))
        .kid(el("i").class("ground").style("--n:0"))
        .kids((1..5).map(|n| el("i").class_if(n <= step, "by").style(format!("--n:{n}"))))
        .kid(plate.style(format!("animation-delay:{}ms", late.min(10) * 22)))
}

impl App {
    fn banner(&self) -> Node<Msg> {
        when(self.example.is_some(), || {
            div()
                .class("banner full")
                .kid(span().text("An example, not your results."))
                .kid(btn("Leave").aria("Leave the example").class("quiet").id("leave").on_click(Msg::Leave))
        })
    }

    pub fn wall(&self, vx: &Vx) -> Node<Msg> {
        let b = self.books();
        let mut n = [0; RUNGS.len()];
        for w in &vx.env.words {
            n[b.step(&w.w)] += 1;
        }
        let overview = div().class("ov").role("group").aria("Words on each rung").kids((0..RUNGS.len()).rev().map(|r| {
            button()
                .id(format!("ov-{r}"))
                .aria(format!("{} {}", RUNGS[r], words(n[r])))
                .pressed(self.only == Some(r))
                .on_click(Msg::Only(Some(r)))
                .kid(span().text(RUNGS[r]))
                .kid(span().class("n").text(n[r].to_string()))
        }));
        let switch = |label: &'static str, on: bool, m: Msg| {
            button()
                .class("quiet")
                .aria(label)
                .pressed(on)
                .on_click(m)
                .kid(span().class("tick").hidden_from_readers().text(if on { "✓" } else { "" }))
                .kid(span().text(label))
        };
        let side = div()
            .class("side")
            .kid(overview)
            .kid(when(b.words.is_empty(), || {
                p("No results yet. Answer questions about these words in another applet, for example Listen and pick. The words move when the results arrive.")
            }))
            .kid(h3("Rungs you can add"))
            .kid(
                div()
                    .class("sides")
                    .kid(switch("Says the tone", self.sides.tone, Msg::Tone))
                    .kid(switch("Writes it by hand", self.sides.hand, Msg::Hand)),
            );
        let list = self.listed(vx.env);
        let head = match self.only {
            Some(r) => format!("{}: {}", RUNGS[r], words(n[r])),
            None => format!("All {}", words(list.len())),
        };
        let rest = list.len().saturating_sub(self.shown);
        let wall = div()
            .class("col")
            .kid(
                div()
                    .class("row between")
                    .kid(h2(head))
                    .kid(when(self.only.is_some(), || btn("Show all words").class("quiet").id("all").on_click(Msg::Only(None)))),
            )
            .kid(when(list.is_empty(), || p("No word is on this rung now.").class("muted")))
            .kid(div().class("wall").attr("data-flip", "").role("group").aria("Ladders").kids(
                list.iter().take(self.shown).enumerate().map(|(late, (i, w))| {
                    let id = |k: usize| list.get(k).filter(|_| k < self.shown).map(|(i, _)| format!("w-{i}"));
                    let (back, on) = (late.checked_sub(1).and_then(id), id(late + 1));
                    // The arrow keys go from one ladder to the next.
                    self.card(vx, *i, w, late).on_key(move |e| match e.key.as_str() {
                        "ArrowLeft" => back.clone().map(Msg::Go),
                        "ArrowRight" => on.clone().map(Msg::Go),
                        _ => None,
                    })
                }),
            ))
            .kid(when(rest > 0, || btn(format!("Show {} more", rest.min(crate::PAGE))).class("btn wide").id("more").on_click(Msg::More)));
        div().class("walls").kid(self.banner()).kid(side).kid(wall)
    }

    /// One word on its ladder. Pressing it opens the word.
    fn card(&self, vx: &Vx, i: usize, w: &Word, late: usize) -> Node<Msg> {
        let b = self.books();
        let (step, l) = (b.step(&w.w), b.ladder(&w.w));
        let mut said = format!("{}, {}. {}.", w.w, w.en, RUNGS[step]);
        let mut pegs = vec![];
        for (on, has, name) in [(self.sides.tone, l.tone, "tone"), (self.sides.hand, l.writing, "by hand")] {
            if on {
                said += &format!(" {name}: {}.", if has { "yes" } else { "not yet" });
                pegs.push(span().class_if(has, "has").text(format!("{name}{}", if has { " ✓" } else { "" })));
            }
        }
        button()
            .key(format!("w-{i}"))
            .id(format!("w-{i}"))
            .class("lc")
            .class_if(self.fresh.contains(&w.w), "fresh")
            .aria(said)
            .on_click(Msg::Word(w.w.clone()))
            .kid(drawing(vx, w, step, late))
            .kid(span().class("en").text(w.en.clone()))
            .kid(when(!pegs.is_empty(), || span().class("pegs").hidden_from_readers().kids(pegs)))
    }

    pub fn word(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let b = self.books();
        let (step, l) = (b.step(&w.w), b.ladder(&w.w));
        let rows = (0..RUNGS.len()).rev().map(|r| {
            let what = if r == step { "The word is here now." } else { TAKES[r] };
            li().class_if(r == step, "here").class_if(r == step + 1, "next").kid(strong(RUNGS[r])).kid(span().text(what))
        });
        let side = |has: bool, name: &'static str, takes: &'static str| {
            div().class_if(has, "has").kid(span().kid(strong(name)).text(format!(". {takes}"))).kid(span().text(if has {
                "Reached ✓"
            } else {
                "Not yet"
            }))
        };
        let sides = when(self.sides.tone || self.sides.hand, || {
            div()
                .class("rungs2")
                .kid(when(self.sides.tone, || side(l.tone, "Says the tone", "The last tone answer was right.")))
                .kid(when(self.sides.hand, || side(l.writing, "Writes it by hand", "Each character was written from memory.")))
        });
        let tall = div().class("tall").id("ladder").kid(drawing(vx, w, step, 0)).kid(ol().kids(rows));
        div()
            .class("one")
            .kid(self.banner())
            .kid(div().class("top").kid(btn("All words").class("quiet").id("back").hotkey("Escape").focus_here().on_click(Msg::Back)))
            .kid(div().class("row").kid(zh::line(&[Tok::new(&w.w)]).view(vx)).kid(span().class("what grow").text(w.en.clone())))
            .kid(
                div()
                    .class("two")
                    .kid(div().class("col").kid(tall).kid(sides))
                    .kid(div().class("col").kid(when(self.example.is_some(), || self.tries(step))).kid(self.history(vx, b, w))),
            )
    }

    /// In the example, the learner can give the word results and watch it move.
    fn tries(&self, step: usize) -> Node<Msg> {
        let one = |label: &'static str, s: Skill, right: bool| btn(label).class("btn").on_click(Msg::Try(s, right));
        let note = if self.told.is_empty() {
            format!("Press a result and watch the word. Now: {}.", RUNGS[step].to_lowercase())
        } else {
            self.told.clone()
        };
        div()
            .class("tries")
            .kid(h3("Try a result"))
            .kid(
                div()
                    .class("four")
                    .kid(one("Picked it among several", Skill::Recognise, true))
                    .kid(one("Remembered it", Skill::Recall, true))
                    .kid(one("Used it in a sentence", Skill::Produce, true))
                    .kid(one("Could not remember it", Skill::Recall, false))
                    .kid(when(self.sides.tone, || one("Said the right tone", Skill::Tone, true)))
                    .kid(when(self.sides.hand, || one("Wrote it from memory", Skill::Write, true))),
            )
            .kid(p(note).role("status"))
    }

    fn history(&self, vx: &Vx, b: &Books, w: &Word) -> Node<Msg> {
        let moves = b.history(&w.w, self.sides);
        let list = if moves.is_empty() {
            p(format!("Nothing yet. {}", "Answer a question about this word in another applet.")).class("muted")
        } else {
            ul().class("list moves").kids(moves.iter().map(|(c, m)| {
                li().kid(span().class("when").text(day(vx, m.entry.at)))
                    .kid(span().class("grow").kid(strong(effect(m))).kid(span().text(". ")).kids(cause(c, m)))
            }))
        };
        div().class("col").kid(h3("Results that moved it")).kid(list)
    }
}

/// What a result changed.
fn effect(m: &Move) -> String {
    match m.change {
        Change::Up(r) => format!("Up to {}", RUNGS[1 + r as usize].to_lowercase()),
        Change::Down(r) => format!("Down to {}", RUNGS[1 + r as usize].to_lowercase()),
        Change::Tone(true) => "Tone rung reached".into(),
        Change::Tone(false) => "Tone rung lost".into(),
        Change::Writing(true) => "Written".into(),
        Change::Writing(false) => "Not written".into(),
        Change::Same => "Met for the first time".into(),
    }
}

/// Which result it was: what the learner did, right or wrong, and where.
fn cause(c: &str, m: &Move) -> Vec<Node<Msg>> {
    let did = match m.entry.skill {
        Some(Skill::Recognise) => "Picked among several",
        Some(Skill::Listen) => "Picked by ear",
        Some(Skill::Recall) => "From memory",
        Some(Skill::Type) => "Typed",
        Some(Skill::Produce) => "Used in a sentence",
        Some(Skill::Tone) => "Tone",
        Some(Skill::Write) => "Written from memory",
        _ => "Practised",
    };
    let mark = match (m.entry.skill, m.entry.right) {
        (None, _) => "",
        (_, true) => ": right",
        (_, false) => ": wrong",
    };
    let by = if m.entry.by.is_empty() { "your try".to_string() } else { title(&m.entry.by) };
    let mut out = vec![];
    if !c.is_empty() {
        out.push(span().zh().text(c.to_string()));
        out.push(text(" "));
    }
    out.push(text(format!("{did}{mark} ({by})")));
    out
}
