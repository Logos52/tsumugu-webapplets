//! Coverage meter: how many of the words in a text the learner already knows, before reading
//! it. Words are counted as words, not as characters, and every occurrence counts.
//!
//! The host page can add texts with `packs.stories`.

pub mod paste;
pub mod texts;

use paste::{Own, Paste, PasteMsg};
use texts::{Notes, Text, facts, is_word, status, title};
use ts_kit::prelude::*;
use ts_kit::sched::known::Tally;

/// From this share on, a text can be read with understanding and without help.
pub const ENOUGH: f64 = 0.98;
/// Words in the list before "Show all".
const LIST: usize = 8;

/// A word of the text that the learner does not know yet.
#[derive(Clone, Debug, PartialEq)]
pub struct ToLearn {
    pub tok: Tok,
    /// How often it stands in the text.
    pub times: usize,
}

/// The unknown words, the ones that stand most often first.
pub fn unknown(t: &Text, notes: &Notes) -> Vec<ToLearn> {
    let mut out: Vec<ToLearn> = Vec::new();
    for tok in t.lines.iter().flat_map(|l| &l.t).filter(|t| is_word(t) && status(notes, &t.w) != Status::Known) {
        match out.iter_mut().find(|x| x.tok.w == tok.w) {
            Some(x) => x.times += 1,
            None => out.push(ToLearn { tok: tok.clone(), times: 1 }),
        }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.times));
    out
}

/// How many words of the list, from the top, bring the text to [`ENOUGH`].
pub fn missing(n: &Tally, list: &[ToLearn]) -> usize {
    let mut known = n.known;
    let enough = |k: usize| k as f64 >= ENOUGH * n.all() as f64;
    let mut words = 0;
    while !enough(known) && words < list.len() {
        known += list[words].times;
        words += 1;
    }
    words
}

/// Whole percent, rounded down, so that 100 means every word.
pub fn percent(n: &Tally) -> usize {
    if n.all() == 0 { 0 } else { n.known * 100 / n.all() }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Id of the text on the screen, or "".
    open: String,
    own: Vec<Own>,
    /// The form for a text of the learner's own, while it is open.
    paste: Option<Paste>,
    /// All unknown words are listed, not only the first ones.
    all: bool,
}

pub struct App {
    pub texts: Vec<Text>,
    saved: Saved,
    /// The count that the meter shows.
    at: Tally,
    /// The word that was marked last. Its colour moves.
    marked: String,
    no_stories: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Stories(Result<String, Fault>),
    Open(String),
    Texts,
    OpenPaste,
    Paste(PasteMsg),
    Remove,
    /// The learner knows the word with this place in the list.
    Know(String, usize),
    All,
}

impl App {
    /// The text on the screen. `None` on the list of texts, and while stories are on their way.
    pub fn text(&self) -> Option<&Text> {
        self.texts.iter().find(|t| t.id == self.saved.open)
    }
    fn add(&mut self, stories: Result<Vec<Text>, Fault>, cx: &mut Cx<Msg>) {
        match stories {
            // Sentences of a textbook are not shown here.
            Ok(all) => self.texts.extend(all.into_iter().filter(|s| !s.is_textbook())),
            Err(f) => {
                self.no_stories = true;
                cx.report(f.code, f.message);
            }
        }
    }
    /// The texts with the learner's own first, then the ones with the most known words.
    pub fn sorted(&self, notes: &Notes) -> Vec<(&Text, Tally)> {
        let mut all: Vec<(&Text, Tally)> = self.texts.iter().map(|t| (t, t.tally(notes))).collect();
        all.sort_by(|a, b| {
            (a.0.level != 0).cmp(&(b.0.level != 0)).then(b.1.coverage().total_cmp(&a.1.coverage())).then(a.0.level.cmp(&b.0.level))
        });
        all
    }
    /// Counts the words of the text on the screen again.
    fn count(&mut self, cx: &Cx<Msg>) {
        self.at = self.text().map(|t| t.tally(&cx.store.words())).unwrap_or_default();
    }
    /// A word was marked, so the meter moves. The bar slides by itself; this adds the number,
    /// the sound and the message.
    fn moved(&mut self, w: &str, cx: &mut Cx<Msg>) {
        let before = self.at;
        self.count(cx);
        self.marked = w.into();
        let now = self.at;
        let Some(t) = self.text() else { return };
        let places = t.places(w);
        let (a, b) = (percent(&before), percent(&now));
        if now.known == before.known {
            cx.sfx(Sfx::Tap);
        } else {
            let up = now.known > before.known;
            let n = now.known.abs_diff(before.known);
            let words = if n == 1 { "1 word".to_string() } else { format!("{n} words") };
            cx.fx(Fx::Pop { at: "share".into() });
            let text = format!("{}{words}", if up { "+" } else { "\u{2212}" });
            cx.fx(Fx::Float { at: "share".into(), text, ink: if up { Ink::Ok } else { Ink::Muted } });
            if up && before.coverage() < ENOUGH && now.coverage() >= ENOUGH {
                cx.sfx(Sfx::Finish);
                cx.fx(Fx::Burst { at: "share".into(), ink: Ink::Ok });
            } else if up {
                // The pitch rises with the meter.
                cx.sfx(Sfx::Combo((1 + b / 9).min(12) as u8));
            } else {
                cx.sfx(Sfx::Drop);
            }
        }
        for (i, k) in places.into_iter().take(24) {
            cx.fx(Fx::Pop { at: format!("w{i}-{k}") });
        }
        cx.buzz(12);
        cx.announce(format!("{b} percent known, before {a}. {} of {} words.", now.known, now.all()));
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 36,
        slug: "coverage-meter",
        title: "Coverage meter",
        how: "Open a text. The meter shows how many of its words you have marked as known, and the words you do not know yet are coloured. Tap a word to see its meaning and to mark it. The meter follows at once.",
        packs: &["sentences"],
        states: &["idle", "meter-shown", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut saved: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        saved.own.retain(|o| paste::usable(&cx.env, o));
        let mut all: Vec<Text> = saved.own.iter().map(|o| o.read(&cx.env)).collect();
        all.extend(texts::passages(&cx.env)?);
        let mut app = App { texts: all, saved, at: Tally::default(), marked: String::new(), no_stories: false };
        if let Some(json) = texts::want_stories(cx, Msg::Stories) {
            app.add(texts::stories(&json), cx);
        }
        app.count(cx);
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Stories(r) => {
                self.add(r.and_then(|json| texts::stories(&json)), cx);
                self.count(cx);
            }
            Msg::Open(id) => {
                (self.saved.open, self.saved.all) = (id, false);
                self.count(cx);
                self.marked.clear();
                cx.sfx(Sfx::Whoosh);
                cx.focus("title");
            }
            Msg::Texts => {
                self.saved.open.clear();
                self.saved.paste = None;
                cx.focus("go");
            }
            Msg::OpenPaste => {
                self.saved.paste = Some(Paste::default());
                cx.focus("own-text");
            }
            Msg::Paste(m) => {
                let Some(own) = self.saved.paste.as_mut().and_then(|p| p.update(m)) else { return };
                let id = own.id.clone();
                paste::keep(&mut self.saved.own, own);
                self.texts.retain(|t| t.level != 0);
                self.texts.splice(0..0, self.saved.own.iter().map(|o| o.read(&cx.env)));
                self.saved.paste = None;
                self.update(Msg::Open(id), cx);
            }
            Msg::Remove => {
                let id = std::mem::take(&mut self.saved.open);
                self.saved.own.retain(|o| o.id != id);
                self.texts.retain(|t| t.id != id);
                cx.focus("go");
            }
            Msg::Know(w, at) => {
                cx.store.set_word(&w, |n| n.status = Some(Status::Known));
                cx.tell();
                self.moved(&w, cx);
                // The next word of the list comes to the place of this one.
                let left = self.text().map_or(0, |t| unknown(t, &cx.store.words()).len());
                let shown = if self.saved.all { left } else { left.min(LIST) };
                cx.focus(if shown == 0 { "back".to_string() } else { format!("know-{}", at.min(shown - 1)) });
            }
            Msg::All => self.saved.all = !self.saved.all,
        }
    }

    fn card(&mut self, e: &CardEvent, cx: &mut Cx<Msg>) {
        if let CardEvent::Status(w, _) = e {
            self.moved(w, cx);
        }
    }

    fn store_changed(&mut self, cx: &mut Cx<Msg>) {
        self.count(cx);
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match (self.text(), &self.saved.paste) {
            (Some(t), _) => self.meter(vx, t),
            (None, Some(f)) => div()
                .class("shelf")
                .kid(div().class("top").kid(button().class("tool").aria("All texts").kid(icon("back")).on_click(Msg::Texts)))
                .kid(f.view("Measure this text").map(Msg::Paste)),
            (None, None) => self.shelf(vx),
        }
    }

    fn state(&self) -> &'static str {
        if self.text().is_some() { "meter-shown" } else { "idle" }
    }

    fn save(&self) -> Value {
        json!(self.saved)
    }
}

/// A bar with a mark at 98 percent.
fn gauge(n: &Tally) -> Node<Msg> {
    span()
        .class("gauge")
        .hidden_from_readers()
        .kid(el("i").class_if(n.coverage() >= ENOUGH, "enough").style(format!("transform:scaleX({:.4})", n.coverage())))
        .kid(el("b").style(format!("left:{}%", ENOUGH * 100.0)))
}

/// What the share means for reading, and how far it is to the mark.
pub fn advice(n: &Tally, list: &[ToLearn]) -> String {
    let words = match missing(n, list) {
        0 => return "You know enough of the words to read this text without help.".into(),
        1 => "1 more word".to_string(),
        k => format!("{k} more words"),
    };
    if n.coverage() >= 0.9 {
        format!("You can read this text if you look up the coloured words. With {words} you reach 98%, enough to read without help.")
    } else {
        format!("This text has many words you have not marked as known. With {words} you reach 98%, enough to read without help.")
    }
}

impl App {
    fn shelf(&self, vx: &Vx) -> Node<Msg> {
        let all = self.sorted(&vx.notes);
        // The one that fits best among those with something left to learn. The first one wins a tie.
        let open = all.iter().filter(|(_, n)| n.coverage() < 1.0);
        let best = open.min_by(|a, b| b.1.coverage().total_cmp(&a.1.coverage()).then(a.0.level.cmp(&b.0.level)));
        let best = best.or(all.first()).map(|(t, _)| *t);
        let first = best.map_or_else(empty, |t| {
            start(
                "See how many words of a text you already know before you read it. At 98% you can read it without help.",
                Msg::Open(t.id.clone()),
            )
            .mark(vx, "識", "ㄕˋ", "know")
            .label(format!("Open: {}", t.title))
            .view()
        });
        let row = |(t, n): &(&Text, Tally)| {
            li().key(t.id.clone()).kid(
                button()
                    .class("text-row")
                    .aria(format!("{}, {}, {}% known", texts::name(t), facts(t), percent(n)))
                    .kid(span().class("grow").kid(title(vx, t)).kid(small(facts(t))).kid(gauge(n)))
                    .kid(span().class("pc num").text(format!("{}%", percent(n))).kid(small(" known")))
                    .on_click(Msg::Open(t.id.clone())),
            )
        };
        let none = vx.notes.values().all(|n| n.status != Some(Status::Known));
        div()
            .class("shelf")
            .kid(first)
            .kid(
                div()
                    .class("row between head")
                    .kid(h2("Texts"))
                    .kid(btn("Paste your own text").class("quiet").id("paste").on_click(Msg::OpenPaste)),
            )
            .kid(when(none, || {
                p("You have not marked any word as known yet, so every meter is at 0%. Open a text and mark the words you know.")
                    .class("note")
            }))
            .kid(when(self.no_stories, || p("The stories of this page could not be loaded. The other texts are here.").class("badc")))
            .kid(ul().class("rows").kids(all.iter().map(row)))
    }

    fn meter(&self, vx: &Vx, t: &Text) -> Node<Msg> {
        let n = t.tally(&vx.notes);
        let list = unknown(t, &vx.notes);
        let top = div()
            .class("top")
            .kid(button().class("tool").aria("All texts").kid(icon("back")).on_click(Msg::Texts))
            .kid(el("h2").class("grow").id("title").attr("tabindex", "-1").kid(title(vx, t)));
        let meter = div()
            .class("meter-top")
            .kid(
                div()
                    .class("row")
                    .kid(span().class("share num").id("share").text(format!("{}%", percent(&n))))
                    .kid(span().class("grow").id("count").text(format!("{} of {} words known", n.known, n.all()))),
            )
            .kid(gauge(&n))
            .kid(span().class("scale").hidden_from_readers().kid(span().style("left:98%").text("98%")));
        let mark = |s: Status, w: &str| match s {
            Status::New => "mark st-new",
            Status::Learning => "mark st-learning",
            Status::Known if w == self.marked => "just",
            Status::Known => "",
        };
        let lines = t.lines.iter().enumerate().map(|(i, l)| {
            let f = |k: usize| if is_word(&l.t[k]) { mark(status(&vx.notes, &l.t[k].w), &l.t[k].w) } else { "" };
            div()
                .class("sent")
                .kid(zh::line(&l.t).ids(&format!("w{i}")).mark(&f).view(vx))
                .kid(when(!l.en.is_empty(), || p(l.en.clone()).class("en")))
        });
        let shown = if self.saved.all { list.len() } else { LIST.min(list.len()) };
        let row = |(i, x): (usize, &ToLearn)| {
            let gloss = vx.env.gloss(&x.tok);
            let gloss = if gloss.is_empty() { "not in the dictionary".to_string() } else { gloss };
            li().key(x.tok.w.clone())
                .kid(zh::line(std::slice::from_ref(&x.tok)).view(vx).class("small"))
                .kid(
                    span()
                        .class("grow")
                        .text(gloss)
                        .kid(when(x.times > 1, || small(format!(" {} times in the text", x.times)).class("times")))
                        .kid(when(status(&vx.notes, &x.tok.w) == Status::Learning, || small(" learning").class("times"))),
                )
                .kid(
                    btn("I know it")
                        .class("quiet")
                        .id(format!("know-{i}"))
                        .kid(span().class("sr").zh().text(format!(" {}", x.tok.w)))
                        .on_click(Msg::Know(x.tok.w.clone(), i)),
                )
        };
        let learn = div()
            .class("learn")
            .kid(h3("Words you do not know yet"))
            .kid(p("Words that stand here often move the meter most.").class("muted"))
            .kid(ul().class("list").attr("data-flip", "").kids(list.iter().take(shown).enumerate().map(row)))
            .kid(when(list.len() > LIST, || {
                let label = if self.saved.all { "Show fewer words".to_string() } else { format!("Show all {} words", list.len()) };
                btn(label).class("quiet").id("all").on_click(Msg::All)
            }));
        let body = div()
            .class("reader")
            .kid(meter)
            .kid(p(advice(&n, &list)).class("advice"))
            .kid(when(!list.is_empty(), || {
                p("").class("legend").kid(span().class("sample mark")).text("Not known yet. Tap a word to mark it.")
            }))
            .kids(lines)
            .kid(when(!list.is_empty(), || learn))
            .kid(when(t.level == 0, || btn("Remove this text").class("quiet").id("remove").on_click(Msg::Remove)));
        let back = btn("Compare the texts").class("go").id("back").hotkey("Enter").on_click(Msg::Texts);
        screen::scene(top, body, dock("", vec![back]))
    }
}

ts_kit::applet!(App);
