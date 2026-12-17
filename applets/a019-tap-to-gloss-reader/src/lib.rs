//! Tap-to-gloss reader: a text whose words open the dictionary card. The card sets a word to
//! new, learning or known, and a line under every word of the text shows it.
//!
//! The host page can add texts with `packs.stories`.

pub mod texts;

use texts::{Text, facts, is_word, status, title};
use ts_kit::prelude::*;

/// Words on the last screen.
const LIST: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Texts,
    Read,
    Done,
}

/// What the dictionary card is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Popup {
    #[default]
    Closed,
    Open,
    /// The learner has set the word to new, learning or known.
    Changed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    page: Page,
    /// Id of the text on the screen.
    text: String,
    english: bool,
    /// Ids of the texts that were read to the end.
    read: Vec<String>,
    /// Milliseconds spent on the text on the screen.
    spent: f64,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { page: Page::Texts, text: String::new(), english: true, read: vec![], spent: 0.0 }
    }
}

pub struct App {
    pub texts: Vec<Text>,
    saved: Saved,
    pub popup: Popup,
    /// The word that was marked last. Its line moves.
    marked: String,
    pub speaker: Speaker,
    /// Since when the time of the text on the screen runs.
    since: f64,
    /// The stories of the host page could not be used.
    no_stories: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Stories(Result<String, Fault>),
    Open(String),
    Texts,
    English,
    Play,
    Sound(Sound),
    Finish,
}

impl App {
    /// The text on the screen. `None` while the stories are still on their way.
    pub fn text(&self) -> Option<&Text> {
        self.texts.iter().find(|t| t.id == self.saved.text)
    }
    fn page(&self) -> Page {
        if self.text().is_some() { self.saved.page } else { Page::Texts }
    }
    fn is_read(&self, t: &Text) -> bool {
        self.saved.read.contains(&t.id)
    }
    /// The text that was opened last when it was not read to the end, else the next one that
    /// was not read yet.
    pub fn next(&self) -> &Text {
        let at = self.texts.iter().position(|t| t.id == self.saved.text).unwrap_or(0);
        let turn = || self.texts[at..].iter().chain(&self.texts[..at]);
        turn().find(|t| !self.is_read(t)).unwrap_or_else(|| &self.texts[(at + 1) % self.texts.len()])
    }
    fn add(&mut self, stories: Result<Vec<Text>, Fault>, cx: &mut Cx<Msg>) {
        match stories {
            Ok(all) => {
                // Sentences of a textbook are not shown here.
                self.texts.extend(all.into_iter().filter(|s| !s.is_textbook()));
                self.texts.sort_by_key(|t| t.level);
            }
            Err(f) => {
                self.no_stories = true;
                cx.report(f.code, f.message);
            }
        }
    }
    /// Adds the time since the last call.
    fn clock(&mut self, now: f64) {
        if self.page() == Page::Read {
            self.saved.spent += (now - self.since).max(0.0);
        }
        self.since = now;
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 19,
        slug: "tap-to-gloss-reader",
        title: "Tap-to-gloss reader",
        how: "Read the text. Tap a word to see its meaning. On its card you can mark it as new, learning or known, and choose zhuyin or pinyin for this word only. The line under a word shows how you marked it.",
        packs: &["sentences"],
        states: &["idle", "reading", "popup-open", "status-changed", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            texts: texts::passages(&cx.env)?,
            saved: saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default(),
            popup: Popup::Closed,
            marked: String::new(),
            speaker: Speaker::default(),
            since: cx.now,
            no_stories: false,
        };
        if let Some(json) = texts::want_stories(cx, Msg::Stories) {
            app.add(texts::stories(&json), cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        if !matches!(msg, Msg::Sound(_) | Msg::Stories(_)) {
            // No button of the text can be pressed under the card, so the card is closed.
            self.popup = Popup::Closed;
        }
        match msg {
            Msg::Stories(r) => self.add(r.and_then(|json| texts::stories(&json)), cx),
            Msg::Open(id) => {
                (self.saved.text, self.saved.page, self.saved.spent) = (id, Page::Read, 0.0);
                self.since = cx.now;
                self.speaker = Speaker::default();
                cx.sfx(Sfx::Whoosh);
                cx.focus("title");
            }
            Msg::Texts => {
                (self.saved.page, self.saved.spent) = (Page::Texts, 0.0);
                self.speaker.stop(cx);
                cx.focus("go");
            }
            Msg::English => self.saved.english = !self.saved.english,
            Msg::Play => {
                if self.speaker.on {
                    self.speaker.stop(cx);
                } else if let Some(t) = self.text() {
                    let clips = t.lines.iter().map(|l| cx.env.clip(&l.t)).collect();
                    self.speaker.play(cx, Play::many(clips), Msg::Sound);
                }
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Finish => {
                if self.page() != Page::Read {
                    return;
                }
                self.clock(cx.now);
                let Some(t) = self.text() else { return };
                let (id, n) = (t.id.clone(), t.tally(&cx.store.words()));
                let ms = self.saved.spent.round();
                let counts = json!({ "words": n.all(), "new": n.new, "learning": n.learning, "known": n.known });
                // Reading to the end is not right or wrong, so `correct` is left out.
                let mut r = Scored::new(id.as_str()).ms(ms).skill(Skill::Read).with("text", id.as_str());
                let mut sum = json!({ "items": 1, "text": id, "durationMs": ms });
                for (k, v) in counts.as_object().into_iter().flatten() {
                    r = r.with(k, v.clone());
                    sum[k] = v.clone();
                }
                cx.result(r);
                cx.complete(sum);
                if !self.saved.read.contains(&id) {
                    self.saved.read.push(id);
                }
                self.saved.page = Page::Done;
                self.speaker.stop(cx);
                cx.sfx(Sfx::Finish);
                cx.focus("ts-score");
            }
        }
    }

    fn card(&mut self, e: &CardEvent, cx: &mut Cx<Msg>) {
        match e {
            CardEvent::Opened(_) => self.popup = Popup::Open,
            CardEvent::Closed => self.popup = Popup::Closed,
            CardEvent::Reading(..) => {}
            CardEvent::Status(w, s) => {
                self.popup = Popup::Changed;
                self.marked = w.clone();
                self.clock(cx.now);
                let Some(t) = self.text().filter(|_| self.page() == Page::Read) else { return };
                let at = t.places(w);
                cx.sfx(match s {
                    Status::New => Sfx::Drop,
                    Status::Learning => Sfx::Pick,
                    Status::Known => Sfx::Right,
                });
                cx.buzz(12);
                // Every occurrence answers, so the learner sees where else the word stands.
                for (i, k) in at.iter().take(24) {
                    cx.fx(Fx::Pop { at: format!("w{i}-{k}") });
                }
                let name = label(*s).to_lowercase();
                cx.announce(match at.len() {
                    1 => format!("Marked as {name}. The word stands here once."),
                    n => format!("Marked as {name} in all {n} places."),
                });
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match (self.page(), self.text()) {
            (Page::Read, Some(t)) => self.reading(vx, t),
            (Page::Done, Some(t)) => self.finished(vx, t),
            _ => self.shelf(vx),
        }
    }

    fn state(&self) -> &'static str {
        match (self.page(), self.popup) {
            (Page::Texts, _) => "idle",
            (Page::Done, _) => "done",
            (_, Popup::Open) => "popup-open",
            (_, Popup::Changed) => "status-changed",
            _ => "reading",
        }
    }

    fn save(&self) -> Value {
        json!(self.saved)
    }
}

fn label(s: Status) -> &'static str {
    match s {
        Status::New => "New",
        Status::Learning => "Learning",
        Status::Known => "Known",
    }
}

fn line_under(s: Status) -> &'static str {
    match s {
        Status::New => "st-new",
        Status::Learning => "st-learning",
        Status::Known => "st-known",
    }
}

impl App {
    fn shelf(&self, vx: &Vx) -> Node<Msg> {
        let next = self.next();
        let first = start("Read a short text. Tap any word to see what it means, and mark the words you know.", Msg::Open(next.id.clone()))
            .mark(vx, "讀", "ㄉㄨˊ", "read")
            .label(format!("Read: {}", next.title))
            .view();
        let row = |t: &Text| {
            let n = t.tally(&vx.notes);
            let known = if n.known > 0 { format!(", {} known", n.known) } else { String::new() };
            let read = if self.is_read(t) { ", read" } else { "" };
            li().kid(
                button()
                    .class("text-row")
                    .aria(format!("{}, {}{known}{read}", texts::name(t), facts(t)))
                    .kid(span().class("grow").kid(title(vx, t)).kid(small(format!("{}{known}", facts(t)))))
                    .kid(when(self.is_read(t), || span().class("done-tag").kid(icon("check")).text("Read")))
                    .on_click(Msg::Open(t.id.clone())),
            )
        };
        div()
            .class("shelf")
            .kid(first)
            .kid(h2("All texts"))
            .kid(when(self.no_stories, || p("The stories of this page could not be loaded. You can read the texts below.").class("badc")))
            .kid(ul().class("rows").kids(self.texts.iter().map(row)))
    }

    fn reading(&self, vx: &Vx, t: &Text) -> Node<Msg> {
        let n = t.tally(&vx.notes);
        let count = |s: Status, n: usize| {
            span().class("legend").kid(span().class("sample").class(line_under(s))).text(label(s)).kid(strong(n.to_string()).class("num"))
        };
        let top = div()
            .class("top")
            .kid(button().class("tool").aria("All texts").kid(icon("back")).on_click(Msg::Texts))
            .kid(el("h2").class("grow").id("title").attr("tabindex", "-1").kid(title(vx, t)))
            .kid(btn(if self.saved.english { "Hide English" } else { "Show English" }).class("quiet").id("english").on_click(Msg::English));
        let keys = div().class("keys-row").role("group").aria("Words in this text").kids([
            count(Status::New, n.new),
            count(Status::Learning, n.learning),
            count(Status::Known, n.known),
        ]);
        let lines = t.lines.iter().enumerate().map(|(i, l)| {
            let mark = |k: usize| match status(&vx.notes, &l.t[k].w) {
                _ if !is_word(&l.t[k]) => "",
                Status::Known if l.t[k].w == self.marked => "st-known just",
                s => line_under(s),
            };
            let now = self.speaker.on && self.speaker.source.is_some() && self.speaker.clip == i;
            div()
                .class("sent")
                .class_if(now, "now")
                .kid(zh::line(&l.t).ids(&format!("w{i}")).mark(&mark).view(vx))
                .kid(when(self.saved.english && !l.en.is_empty(), || p(l.en.clone()).class("en")))
        });
        let play = button()
            .class("btn")
            .id("play")
            .hotkey(" ")
            .kid(icon(if self.speaker.on { "stop" } else { "sound" }))
            .text(if self.speaker.on { "Stop" } else { "Listen" })
            .on_click(Msg::Play);
        let done = btn("I have read it").class("go").id("finish").hotkey("Enter").on_click(Msg::Finish);
        let body = div().class("reader").kid(keys).kids(lines).kid(self.speaker.voice());
        screen::scene(top, body, dock("", vec![play, done]))
    }

    fn finished(&self, vx: &Vx, t: &Text) -> Node<Msg> {
        let n = t.tally(&vx.notes);
        let mut seen = BTreeSet::new();
        let learning: Vec<Node<Msg>> = t
            .lines
            .iter()
            .flat_map(|l| &l.t)
            .filter(|w| is_word(w) && status(&vx.notes, &w.w) == Status::Learning && seen.insert(w.w.clone()))
            .take(LIST)
            .map(|w| li().kid(screen::word_row(vx, &w.w, &vx.env.gloss(w))))
            .collect();
        let fact = |v: String, k: &'static str| div().kid(el("dt").text(k)).kid(el("dd").text(v));
        let next = self.next();
        div()
            .class("end")
            .kid(span().class("stamp").zh().role("img").aria("讀, read").kid(span().hidden_from_readers().text("讀")))
            .kid(h2("You read the whole text").class("score").id("ts-score").attr("tabindex", "-1"))
            .kid(el("dl").class("facts").kids([
                fact(n.all().to_string(), "words"),
                fact(n.known.to_string(), "known"),
                fact(screen::clock(self.saved.spent), "time"),
            ]))
            .kid(if learning.is_empty() {
                p("You have marked no word of this text as learning. Words with that mark are listed here.").class("muted note-mid")
            } else {
                div().class("wide").kid(h3("Words you are learning")).kid(ul().class("list").kids(learning))
            })
            .kid(
                btn(format!("Read next: {}", next.title))
                    .class("go")
                    .id("again")
                    .hotkey("Enter")
                    .focus_here()
                    .on_click(Msg::Open(next.id.clone())),
            )
            .kid(
                div()
                    .class("row mid")
                    .kid(btn("Read this one again").class("quiet").id("same").on_click(Msg::Open(t.id.clone())))
                    .kid(btn("All texts").class("quiet").id("all").on_click(Msg::Texts)),
            )
    }
}

ts_kit::applet!(App);
