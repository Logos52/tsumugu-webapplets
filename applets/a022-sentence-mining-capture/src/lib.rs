//! Sentence-mining capture: while reading or listening, the learner picks a sentence and the
//! word in it that they want to learn, checks the card, and keeps it. The applet for spaced
//! recall finds the card in the learner's records.
//!
//! The host page can add texts with `packs.stories`, and say where a text comes from with
//! `options.sources`, an object from text id to source: `{"p03": "textbook"}`. No cards can be
//! made from a text whose source is "textbook".

pub mod paste;
pub mod texts;

use paste::{Own, Paste, PasteMsg};
use texts::{Sentence, Text, facts, is_word, marked, title};
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::parse_any;
use ts_kit::prelude::*;

/// The kind of card in the learner's records.
pub const KIND: &str = "sentence";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Texts,
    Text,
    Cards,
}

/// The card before it is saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    /// The words of the sentence that make the target: the first, and the one after the last.
    /// More than one when the dictionary cut a word in pieces.
    pub from: usize,
    pub to: usize,
    pub en: String,
    /// As the learner typed it, in zhuyin or pinyin.
    pub reading: String,
    pub sentence_en: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    page: Page,
    /// Id of the text on the screen.
    text: String,
    /// The sentence that was picked.
    line: Option<usize>,
    /// Seconds into the audio, when the sentence was picked from it.
    at: Option<f64>,
    draft: Option<Draft>,
    own: Vec<Own>,
    paste: Option<Paste>,
    /// Id of the card that was saved last.
    last: String,
}

pub struct App {
    pub texts: Vec<Text>,
    saved: Saved,
    pub speaker: Speaker,
    /// When the audio of the text began, and where in it each sentence began, in milliseconds.
    began: f64,
    starts: Vec<f64>,
    /// The sound is the whole text and not a single sentence.
    whole: bool,
    /// The card that was deleted last, until the learner does something else.
    removed: Option<OwnCard>,
    no_stories: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Stories(Result<String, Fault>),
    Open(String),
    Texts,
    OpenPaste,
    Paste(PasteMsg),
    Play,
    PlayLine,
    Sound(Sound),
    Line(usize),
    Word(usize),
    Longer,
    Shorter,
    En(String),
    Reading(String),
    SentenceEn(String),
    Back,
    Save,
    Cards,
    Delete(String),
    Undo,
}

/// The words of a sentence that can be the target, by place.
fn targets(s: &Sentence) -> Vec<usize> {
    (0..s.t.len()).filter(|k| is_word(&s.t[*k])).collect()
}

/// `1:05`, as on a player.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The same word in the same sentence has the same id, so it is never kept twice.
pub fn card_id(w: &str, sentence: &str) -> String {
    let h = w
        .bytes()
        .chain([0])
        .chain(sentence.bytes())
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{KIND}-{h:016x}")
}

impl App {
    /// The text on the screen. `None` while the stories are still on their way.
    pub fn text(&self) -> Option<&Text> {
        self.texts.iter().find(|t| t.id == self.saved.text)
    }
    pub fn sentence(&self) -> Option<&Sentence> {
        self.text()?.lines.get(self.saved.line?)
    }
    pub fn draft(&self) -> Option<&Draft> {
        self.sentence()?;
        self.saved.draft.as_ref()
    }
    fn page(&self) -> Page {
        match self.saved.page {
            Page::Text if self.text().is_none() => Page::Texts,
            p => p,
        }
    }
    /// The characters of the target word.
    pub fn word(&self) -> String {
        match (self.sentence(), self.draft()) {
            (Some(s), Some(d)) => s.t[d.from..d.to].iter().map(|t| t.w.as_str()).collect(),
            _ => String::new(),
        }
    }
    /// The syllables of the reading. `None` when it cannot be read or does not fit the word.
    fn syllables(&self) -> Option<Vec<Syl>> {
        let d = self.draft()?;
        let (_, syl) = parse_any(d.reading.trim())?;
        (syl.len() == self.word().chars().filter(|c| is_han(*c)).count()).then_some(syl)
    }
    /// What has to be put right before the card can be saved.
    pub fn problem(&self) -> Option<&'static str> {
        let d = self.draft()?;
        if d.en.trim().is_empty() {
            Some("Write what the word means in English.")
        } else if self.syllables().is_none() {
            Some("The reading needs one syllable for each character, in zhuyin or in pinyin with tone marks.")
        } else {
            None
        }
    }
    /// Fills in the meaning and the reading from the dictionary.
    fn look_up(&mut self, cx: &Cx<Msg>) {
        let w = self.word();
        let Some((from, to)) = self.draft().map(|d| (d.from, d.to)) else { return };
        let Some(s) = self.sentence() else { return };
        // In its own sentence a word can have a meaning and a reading of its own.
        let tok = if to - from == 1 { s.t[from].clone() } else { Tok::new(w) };
        let show = |s: &Syl| if cx.ruby == Ruby::Pinyin { s.pinyin() } else { s.zhuyin() };
        let reading = cx.env.lex.syllables(&tok).iter().map(show).collect::<Vec<_>>().join(" ");
        let en = cx.env.gloss(&tok);
        if let Some(d) = &mut self.saved.draft {
            (d.en, d.reading) = (en, reading);
        }
    }
    /// Seconds into the audio at which the sentence began. When the audio has not reached it
    /// yet, where the audio is now. `None` when the text was not played.
    fn heard_at(&self, line: usize, now: f64) -> Option<f64> {
        let now = (self.whole && self.speaker.on && !self.starts.is_empty()).then_some(now - self.began);
        let ms = self.starts.get(line).copied().or(now)?;
        Some((ms / 100.0).round() / 10.0)
    }
    fn add(&mut self, stories: Result<Vec<Text>, Fault>, cx: &mut Cx<Msg>) {
        match stories {
            Ok(all) => {
                self.texts.extend(all);
                self.arrange(cx);
            }
            Err(f) => {
                self.no_stories = true;
                cx.report(f.code, f.message);
            }
        }
    }
    /// Sorts the texts and marks the ones that come from a textbook.
    fn arrange(&mut self, cx: &Cx<Msg>) {
        let sources: BTreeMap<String, String> = cx.env.option("sources", BTreeMap::new());
        for t in &mut self.texts {
            if let Some(s) = sources.get(&t.id) {
                t.source = s.clone();
            }
        }
        // A sentence of a textbook stays one when the learner pastes it.
        let bare = |l: &Sentence| ts_kit::packs::strip(&l.zh);
        let closed: BTreeSet<String> = self.texts.iter().filter(|t| t.is_textbook()).flat_map(|t| t.lines.iter().map(bare)).collect();
        for t in self.texts.iter_mut().filter(|t| t.level == 0) {
            if t.lines.iter().any(|l| closed.contains(&bare(l))) {
                t.source = "textbook".into();
            }
        }
        self.texts.sort_by_key(|t| t.level);
    }
    fn close_line(&mut self) {
        (self.saved.line, self.saved.at, self.saved.draft) = (None, None, None);
    }
    fn cards(store: &Store) -> Vec<OwnCard> {
        store.cards().iter().rev().filter(|c| c.kind == KIND).cloned().collect()
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 22,
        slug: "sentence-mining-capture",
        title: "Sentence-mining capture",
        how: "Read or listen to a text. Press a sentence with a word you do not know, then press the word. Check the card and save it. Your cards come up for review in the applet Spaced recall card.",
        packs: &["sentences"],
        states: &["idle", "selecting", "captured", "saved", "error"],
        note: "Make cards only from texts you may use, for your own practice. Cards cannot be made from textbook texts.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut saved: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        saved.own.retain(|o| paste::usable(&cx.env, o));
        let mut all: Vec<Text> = saved.own.iter().map(|o| o.read(&cx.env)).collect();
        all.extend(texts::passages(&cx.env)?);
        let mut app = App {
            texts: all,
            saved,
            speaker: Speaker::default(),
            began: 0.0,
            starts: vec![],
            whole: false,
            removed: None,
            no_stories: false,
        };
        app.arrange(cx);
        if let Some(json) = texts::want_stories(cx, Msg::Stories) {
            app.add(texts::stories(&json), cx);
        }
        // The text may have changed since the last visit, or may come from a textbook now.
        if let Some(t) = app.text() {
            let line = app.saved.line.filter(|_| !t.is_textbook()).and_then(|i| t.lines.get(i));
            let fits = |d: &Draft| line.is_some_and(|l| d.from < d.to && d.to <= l.t.len());
            let keep = app.saved.draft.as_ref().is_some_and(fits);
            if line.is_none() {
                app.saved.line = None;
            }
            if !keep {
                app.saved.draft = None;
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        if !matches!(msg, Msg::Sound(_) | Msg::Stories(_) | Msg::Undo) {
            self.removed = None;
        }
        match msg {
            Msg::Stories(r) => self.add(r.and_then(|json| texts::stories(&json)), cx),
            Msg::Open(id) => {
                self.close_line();
                (self.saved.page, self.saved.text) = (Page::Text, id);
                self.speaker = Speaker::default();
                self.starts.clear();
                cx.hush();
                cx.sfx(Sfx::Whoosh);
                cx.focus("title");
            }
            Msg::Texts => {
                self.close_line();
                self.saved.page = Page::Texts;
                self.saved.paste = None;
                self.starts.clear();
                self.speaker.stop(cx);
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
                self.arrange(cx);
                self.saved.paste = None;
                self.update(Msg::Open(id), cx);
            }
            Msg::Play => {
                if self.speaker.on {
                    self.speaker.stop(cx);
                } else if let Some(t) = self.text() {
                    let clips = t.lines.iter().map(|l| cx.env.clip(&l.t)).collect();
                    self.whole = true;
                    self.starts.clear();
                    self.speaker.play(cx, Play::many(clips), Msg::Sound);
                }
            }
            Msg::PlayLine => {
                if let Some(s) = self.sentence() {
                    let clip = cx.env.clip(&s.t);
                    self.whole = false;
                    self.speaker.play(cx, Play::one(clip), Msg::Sound);
                }
            }
            Msg::Sound(s) => {
                if self.whole {
                    match s {
                        Sound::Started(_) => self.began = cx.now,
                        Sound::At(i) if i == self.starts.len() => self.starts.push((cx.now - self.began).max(0.0)),
                        _ => {}
                    }
                }
                self.speaker.hear(&s);
            }
            Msg::Line(i) => {
                let Some(t) = self.text().filter(|t| !t.is_textbook() && i < t.lines.len()) else { return };
                let first = targets(&t.lines[i]).first().copied();
                // Taken before the audio stops.
                self.saved.at = self.heard_at(i, cx.now);
                self.speaker.stop(cx);
                (self.saved.line, self.saved.draft) = (Some(i), None);
                cx.sfx(Sfx::Pick);
                cx.focus(first.map_or("title".to_string(), |k| format!("pick-{k}")));
            }
            Msg::Word(k) => {
                let Some(s) = self.sentence() else { return };
                if !s.t.get(k).is_some_and(is_word) {
                    return;
                }
                let sentence_en = self.draft().map_or(s.en.clone(), |d| d.sentence_en.clone());
                self.saved.draft = Some(Draft { from: k, to: k + 1, sentence_en, ..Draft::default() });
                self.look_up(cx);
                cx.sfx(Sfx::Whoosh);
                cx.focus(if self.problem().is_none() { "save" } else { "en" });
            }
            Msg::Longer | Msg::Shorter => {
                let more = self.more();
                let Some(d) = &mut self.saved.draft else { return };
                match msg {
                    Msg::Longer if more.is_some() => d.to += 1,
                    Msg::Shorter if d.to - d.from > 1 => d.to -= 1,
                    _ => return,
                }
                self.look_up(cx);
                cx.sfx(Sfx::Pick);
                cx.fx(Fx::Pop { at: "target".into() });
            }
            Msg::En(s) => self.change(|d| d.en = s),
            Msg::Reading(s) => self.change(|d| d.reading = s),
            Msg::SentenceEn(s) => self.change(|d| d.sentence_en = s),
            Msg::Back => {
                self.saved.draft = None;
                cx.focus("title");
            }
            Msg::Save => self.keep(cx),
            Msg::Cards => {
                self.close_line();
                self.saved.page = Page::Cards;
                self.saved.last.clear();
                self.speaker.stop(cx);
                cx.focus("title");
            }
            Msg::Delete(id) => {
                self.saved.last.clear();
                self.removed = cx.store.cards().iter().find(|c| c.id == id).cloned();
                cx.store.remove_card(&id);
                cx.tell();
                cx.sfx(Sfx::Drop);
                cx.announce("The card is deleted.");
                cx.focus("undo");
            }
            Msg::Undo => {
                if let Some(c) = self.removed.take() {
                    cx.store.put_card(c);
                    cx.tell();
                    cx.sfx(Sfx::Pick);
                    cx.focus("title");
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match (self.page(), self.text()) {
            (Page::Cards, _) => self.deck(vx),
            (Page::Text, Some(t)) => match (self.sentence(), self.draft()) {
                (Some(s), Some(d)) => self.card_view(vx, t, s, d),
                _ => self.reading(vx, t),
            },
            _ => match &self.saved.paste {
                Some(f) => div()
                    .class("shelf")
                    .kid(div().class("top").kid(button().class("tool").aria("All texts").kid(icon("back")).on_click(Msg::Texts)))
                    .kid(f.view("Use this text").map(Msg::Paste)),
                None => self.shelf(vx),
            },
        }
    }

    fn state(&self) -> &'static str {
        match self.page() {
            Page::Texts => "idle",
            Page::Text if self.draft().is_some() => "captured",
            Page::Text => "selecting",
            Page::Cards => "saved",
        }
    }

    fn save(&self) -> Value {
        json!(self.saved)
    }
}

impl App {
    fn change(&mut self, f: impl FnOnce(&mut Draft)) {
        if let Some(d) = &mut self.saved.draft {
            f(d);
        }
    }
    /// The next piece of the sentence, when it can be part of the same word.
    fn more(&self) -> Option<String> {
        let (s, d) = (self.sentence()?, self.draft()?);
        s.t.get(d.to).filter(|t| is_word(t)).map(|t| t.w.clone())
    }
    fn keep(&mut self, cx: &mut Cx<Msg>) {
        if self.problem().is_some() {
            return;
        }
        let (Some(t), Some(s), Some(d), Some(syl)) = (self.text(), self.sentence(), self.draft(), self.syllables()) else { return };
        if t.is_textbook() {
            return;
        }
        let (w, join) = (self.word(), |f: fn(&Syl) -> String| syl.iter().map(f).collect::<Vec<_>>().join(" "));
        let card = OwnCard {
            id: card_id(&w, &s.zh),
            kind: KIND.into(),
            zy: join(Syl::zhuyin),
            py: join(Syl::pinyin),
            en: d.en.trim().into(),
            sentence: Some(s.zh.clone()),
            sentence_en: Some(d.sentence_en.trim().to_string()).filter(|e| !e.is_empty()),
            source: Some(t.title.clone()),
            audio_at: self.saved.at,
            made: ts_core::time::iso(cx.now),
            w: w.clone(),
        };
        let mut r = Scored::new(card.id.as_str()).word(&w).with("mode", "capture").with("sentence", s.zh.as_str());
        r = r.with("text", t.id.as_str());
        self.saved.last = card.id.clone();
        self.close_line();
        self.saved.page = Page::Cards;
        cx.store.put_card(card);
        // Keeping a card is not right or wrong, so `correct` is left out.
        cx.result(r);
        cx.sfx(Sfx::Right);
        cx.buzz(12);
        cx.announce("The card is saved.");
        cx.focus("next");
    }

    fn shelf(&self, vx: &Vx) -> Node<Msg> {
        let open =
            self.text().filter(|t| !t.is_textbook()).or_else(|| self.texts.iter().find(|t| !t.is_textbook())).unwrap_or(&self.texts[0]);
        let first = start("Read or listen. When a sentence has a word you want to learn, make a card from it.", Msg::Open(open.id.clone()))
            .mark(vx, "採", "ㄘㄞˇ", "gather")
            .label(format!("Open: {}", open.title))
            .view();
        let n = Self::cards(vx.store).len();
        let row = |t: &Text| {
            let no = if t.is_textbook() { ". Textbook text, no cards" } else { "" };
            li().kid(
                button()
                    .class("text-row")
                    .aria(format!("{}, {}{no}", texts::name(t), facts(t)))
                    .kid(span().class("grow").kid(title(vx, t)).kid(small(format!("{}{no}", facts(t)))))
                    .on_click(Msg::Open(t.id.clone())),
            )
        };
        div()
            .class("shelf")
            .kid(first)
            .kid(
                div()
                    .class("row head")
                    .kid(h2("Texts"))
                    .kid(when(n > 0, || btn(format!("Your cards: {n}")).class("quiet").id("cards").on_click(Msg::Cards)))
                    .kid(btn("Paste your own text").class("quiet").id("paste").on_click(Msg::OpenPaste)),
            )
            .kid(when(self.no_stories, || p("The stories of this page could not be loaded. The other texts are here.").class("badc")))
            .kid(ul().class("rows").kids(self.texts.iter().map(row)))
    }

    fn listen(&self) -> Node<Msg> {
        button()
            .class("btn")
            .id("play")
            .hotkey(" ")
            .kid(icon(if self.speaker.on { "stop" } else { "sound" }))
            .text(if self.speaker.on { "Stop" } else { "Listen" })
            .on_click(Msg::Play)
    }

    /// The text. Every sentence is a button, and the one that was pressed shows its words.
    fn reading(&self, vx: &Vx, t: &Text) -> Node<Msg> {
        let top = div()
            .class("top")
            .kid(button().class("tool").aria("All texts").kid(icon("back")).on_click(Msg::Texts))
            .kid(el("h2").class("grow").id("title").attr("tabindex", "-1").kid(title(vx, t)));
        let closed = t.is_textbook();
        let lines = t.lines.iter().enumerate().map(|(i, l)| {
            let now = self.whole && self.speaker.on && self.speaker.source.is_some() && self.speaker.clip == i;
            let en = || when(!l.en.is_empty(), || span().class("en").text(l.en.clone()));
            if closed {
                return div().class("sent").class_if(now, "now").kid(zh::line(&l.t).ids(&format!("w{i}")).view(vx)).kid(en());
            }
            if self.saved.line == Some(i) {
                return self.words(vx, l, en());
            }
            button()
                .class("sent")
                .class_if(now, "now")
                .class_if(self.saved.line.is_some(), "away")
                .id(format!("line-{i}"))
                .kid(zh::line(&l.t).plain().view(vx))
                .kid(en())
                .on_click(Msg::Line(i))
        });
        let notice = div()
            .class("notice")
            .id("closed")
            .kid(h3("No cards from this text"))
            .kid(p("It comes from a textbook, and its sentences belong to the publisher. You can read it and look up its words here. To make cards, choose another text or paste one of your own."));
        let body = div().class("reader").kid(when(closed, || notice)).kids(lines).kid(self.speaker.voice());
        let say = match (closed, self.saved.line) {
            (true, _) => "",
            (_, None) => "Press the sentence you want to keep.",
            _ => "Now press the word you want to learn.",
        };
        screen::scene(top, body, dock(say, vec![self.listen()]))
    }

    fn words(&self, vx: &Vx, l: &Sentence, en: Node<Msg>) -> Node<Msg> {
        let tiles = l.t.iter().enumerate().map(|(k, t)| {
            if !is_word(t) {
                return span().class("pu").zh().text(t.w.clone());
            }
            let gloss = vx.env.gloss(t);
            button()
                .class("pickw")
                .id(format!("pick-{k}"))
                .aria(if gloss.is_empty() { t.w.clone() } else { format!("{}, {gloss}", t.w) })
                .kid(zh::chars(&t.w, &vx.env.lex.syllables(t), vx.ruby_for(&t.w)).zh())
                .on_click(Msg::Word(k))
        });
        div()
            .class("sent open")
            .role("group")
            .aria("The words of the sentence")
            .kid(div().class("tiles").kids(tiles))
            .kid(en)
            .kid(self.place().map_or_else(empty, |s| p(s).class("muted at")))
    }

    /// "0:07 in the audio"
    fn place(&self) -> Option<String> {
        self.saved.at.map(|s| format!("{} in the audio", clock(s)))
    }

    /// The card, before it is saved.
    fn card_view(&self, vx: &Vx, t: &Text, s: &Sentence, d: &Draft) -> Node<Msg> {
        let w = self.word();
        let syl = self.syllables().unwrap_or_default();
        let top = div()
            .class("top")
            .kid(button().class("tool").aria("Choose another word").kid(icon("back")).on_click(Msg::Back))
            .kid(el("h2").class("grow").text("Check the card"));
        let input = |name: &'static str, id: &'static str, value: &str, f: fn(String) -> Msg| {
            div().class("field").kid(span().text(name)).kid(field(name, value.to_string()).id(id).on_input(f))
        };
        let mark = |k: usize| if (d.from..d.to).contains(&k) { "mark" } else { "" };
        let n = w.chars().count().max(1);
        let pieces = div()
            .class("row mid pieces")
            .kid(self.more().map_or_else(empty, |m| btn("Add ").class("quiet").id("longer").kid(span().zh().text(m)).on_click(Msg::Longer)))
            .kid(when(d.to - d.from > 1, || {
                { btn("Remove ").class("quiet").id("shorter").kid(span().zh().text(s.t[d.to - 1].w.clone())) }.on_click(Msg::Shorter)
            }));
        let from = match self.place() {
            Some(at) => format!(", {at}"),
            None => String::new(),
        };
        let body = div()
            .class("scene top left")
            .kid(
                div()
                    .class("card cut")
                    .id("card")
                    .kid(
                        div()
                            .id("target")
                            .class("target")
                            .kid(zh::cells(&w, &syl, vx.ruby.always()).style(format!("--cell:min(76px, {:.0}cqi)", 52.0 / n as f32))),
                    )
                    .kid(pieces)
                    .kid(input("Meaning", "en", &d.en, Msg::En))
                    .kid(input("Reading", "reading", &d.reading, Msg::Reading))
                    .kid(div().class("from").kid(zh::line(&s.t).mark(&mark).view(vx).class("small")))
                    .kid(input("The sentence in English", "sentence-en", &d.sentence_en, Msg::SentenceEn))
                    .kid(p("From ").class("muted").id("source").kid(marked(&t.title)).text(from)),
            )
            .kid(
                div()
                    .class("row")
                    .kid(self.speaker.small("Hear the sentence", Msg::PlayLine))
                    .kid(span().class("muted").text("Hear the sentence").hidden_from_readers()),
            );
        let have = vx.store.cards().iter().any(|c| c.id == card_id(&w, &s.zh));
        let say = match self.problem() {
            Some(p) => p,
            None if have => "You have this card already. Saving replaces it.",
            None => "",
        };
        let save = btn("Save the card").class("go").id("save").hotkey("Enter").disabled(self.problem().is_some()).on_click(Msg::Save);
        screen::scene(top, body, dock(say, vec![save]))
    }

    /// All cards from sentences, the newest first.
    fn deck(&self, vx: &Vx) -> Node<Msg> {
        let cards = Self::cards(vx.store);
        let top = div()
            .class("top")
            .kid(button().class("tool").aria("All texts").kid(icon("back")).on_click(Msg::Texts))
            .kid(el("h2").class("grow").id("title").attr("tabindex", "-1").text(format!("Your cards: {}", cards.len())));
        let row = |(i, c): (usize, &OwnCard)| {
            let tok = Tok { en: Some(c.en.clone()), zy: Some(c.zy.clone()), ..Tok::new(c.w.as_str()) };
            let zh = c.sentence.clone().unwrap_or_default();
            // The word stands out in its sentence.
            let mut parts = zh.split(c.w.as_str());
            let mut sentence = span().zh().class("in").text(parts.next().unwrap_or_default().to_string());
            for rest in parts {
                sentence = sentence.kid(span().class("mark").text(c.w.clone())).text(rest.to_string());
            }
            let at = c.audio_at.map(|s| format!(", {} in the audio", clock(s))).unwrap_or_default();
            li().key(c.id.clone())
                .class("own")
                .class_if(c.id == self.saved.last, "fresh")
                .kid(
                    div()
                        .class("grow")
                        .kid(span().class("row").kid(zh::line(&[tok]).view(vx).class("small")).kid(marked(&c.en).class("grow means")))
                        .kid(p("").kid(sentence))
                        .kid(c.sentence_en.as_ref().map_or_else(empty, |e| p("").kid(marked(e))))
                        .kid(p("").class("muted").kid(marked(c.source.as_deref().unwrap_or_default())).text(at)),
                )
                .kid(
                    button()
                        .class("tool")
                        .id(format!("delete-{i}"))
                        .aria(format!("Delete the card {}", c.w))
                        .kid(icon("bin"))
                        .on_click(Msg::Delete(c.id.clone())),
                )
        };
        let undo = div()
            .class("row notice")
            .kid(p("The card is deleted.").class("grow"))
            .kid(btn("Put it back").class("quiet").id("undo").on_click(Msg::Undo));
        let body = div()
            .class("reader")
            .kid(when(self.removed.is_some(), || undo))
            .kid(when(cards.is_empty(), || {
                p("You have no cards yet. Open a text and press a sentence with a word you want to learn.").class("muted")
            }))
            .kid(ul().class("deck").attr("data-flip", "").kids(cards.iter().enumerate().map(row)));
        let saved = cards.iter().any(|c| c.id == self.saved.last);
        let bar = match self.text().filter(|_| saved) {
            Some(t) => verdict(true, "Saved")
                .text("The card comes up in the applet Spaced recall card.")
                .next("Take another sentence", Msg::Open(t.id.clone()))
                .view(),
            None => dock("", vec![btn("All texts").class("go").id("next").hotkey("Enter").focus_here().on_click(Msg::Texts)]),
        };
        screen::scene(top, body, bar)
    }
}

ts_kit::applet!(App);
