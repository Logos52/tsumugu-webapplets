mod layout;
mod parts;

pub use layout::{Lines, Way, cut};
pub use parts::{Piece, Section, Source};

use ts_kit::ink::sheet::{self, Row};
use ts_kit::packs::{Passage, SentencePack};
use ts_kit::pad::Fetched;
use ts_kit::paper::{Desk, Look, LookMsg};
use ts_kit::paste::{Own, Paste, PasteMsg, sentences};
use ts_kit::prelude::*;
use ts_kit::screen::choice;

const MOST: usize = 12;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    title: Option<String>,
    parts: Option<Vec<Source>>,
    way: Way,
    lines: Lines,
    look: Option<Look>,
    paste: Option<Paste>,
    printed: u32,
}

pub struct App {
    pub title: String,
    pub parts: Vec<Source>,
    pub way: Way,
    pub lines: Lines,
    pub look: Look,
    pub paste: Option<Paste>,
    pick: String,
    printed: u32,
    stuck: bool,
    at: usize,
    passages: Vec<Passage>,
    glyphs: Glyphs,
    lost: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Title(String),
    Pick(String),
    Add,
    Up(usize),
    Remove(usize),
    Own,
    Paste(PasteMsg),
    Way(Way),
    Lines(Lines),
    Look(LookMsg),
    Strokes(Fetched),
    Leaf(usize),
    Print,
    Printed(usize),
    NoPrinter,
}

impl App {
    fn sections(&self, env: &Env, ruby: Ruby) -> Vec<Section> {
        self.parts.iter().filter_map(|p| p.section(env, &self.passages, &self.glyphs, ruby)).collect()
    }
    fn letters(&self, env: &Env) -> Vec<String> {
        let mut all: Vec<String> = self.sections(env, Ruby::Pinyin).iter().flat_map(Section::letters).collect();
        all.sort();
        all.dedup();
        all
    }
    fn load(&self, cx: &mut Cx<Msg>) {
        let of = self.letters(&cx.env.clone());
        cx.letters(of.concat());
        self.glyphs.gather(of.iter().map(String::as_str).filter(|c| self.glyphs.exists(c)), cx, Msg::Strokes);
    }
    fn rows<'a>(&self, of: &'a [Section]) -> Vec<Row<'a>> {
        if of.is_empty() {
            return vec![];
        }
        let wide = self.look.paper.room().0;
        let mut rows = sheet::title(self.title.trim(), wide);
        rows.push(ts_kit::paper::name_and_date(wide));
        for s in of {
            rows.extend(layout::rows(s, &self.look, self.way, self.lines));
        }
        rows
    }
    fn add(&mut self, s: Source, cx: &mut Cx<Msg>) {
        if self.parts.len() < MOST {
            self.parts.push(s);
            self.load(cx);
        }
    }

    fn list(&self, vx: &Vx) -> Node<Msg> {
        let one = |(i, s): (usize, &Source)| {
            let name = s.name(vx.env, &self.passages);
            let up = btn("").class("quiet").aria(format!("Move {name} up")).disabled(i == 0).kid(icon("up")).on_click(Msg::Up(i));
            let out = btn("").class("quiet").aria(format!("Take out {name}")).kid(icon("close")).on_click(Msg::Remove(i));
            el("li")
                .key(format!("{i}"))
                .kid(span().class("grow").kid(zh::mixed(&name)))
                .kid(up.id(format!("up-{i}")))
                .kid(out.id(format!("out-{i}")))
        };
        let parts = el("ol").class("parts-in").kids(self.parts.iter().enumerate().map(one));
        let option = |v: String, name: String| el("option").attr("value", v).text(name);
        let words = parts::lessons(vx.env).into_iter().map(|(n, name)| option(format!("w{n}"), name));
        let texts = self.passages.iter().map(|p| option(p.id.clone(), p.title_en.clone()));
        let full = self.parts.len() >= MOST;
        let add = el("select")
            .id("add")
            .aria("Add to the copybook")
            .disabled(full)
            .kid(option(String::new(), if full { "The copybook is full".into() } else { "Choose words or a text".into() }))
            .kid(el("optgroup").attr("label", "Words").kids(words))
            .kid(el("optgroup").attr("label", "Short texts").kids(texts))
            .value(self.pick.clone())
            .on_input(Msg::Pick);
        div()
            .class("set from")
            .kid(h3("In your copybook"))
            .kid(when(!self.parts.is_empty(), || parts))
            .kid(
                div()
                    .class("adding")
                    .kid(div().class("pick").kid(add).kid(icon("down")))
                    .kid(btn("Add").class("btn").id("put-in").disabled(full || self.pick.is_empty()).on_click(Msg::Add)),
            )
            .kid(
                btn(if self.paste.is_some() { "Close your own text" } else { "Add your own text" })
                    .class("btn")
                    .id("own")
                    .disabled(full)
                    .on_click(Msg::Own),
            )
            .kid(self.paste.as_ref().map_or_else(empty, |p| p.view("Add this text", Msg::Paste)))
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 89,
        slug: "copybook-builder",
        title: "Make a copybook",
        how: "Put words, short texts and your own texts into one copybook. Choose if the lines run across or down, as in a Taiwanese book, then print it. Write over the gray characters, then copy them.",
        packs: &["book1", "sentences", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "printed", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/paper.css"), include_str!("style.css"));

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let glyphs = Glyphs::new(&cx.env)?;
        let passages = cx.env.pack::<SentencePack>("sentences")?.passages;
        let s: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let first = || vec![Source::Words(cx.env.from)].into_iter().chain(passages.first().map(|p| Source::Text(p.id.clone()))).collect();
        let mut app = App {
            title: s.title.unwrap_or_else(|| "My copybook".into()),
            parts: s.parts.unwrap_or_else(first),
            way: s.way,
            lines: s.lines,
            look: s.look.unwrap_or(Look::PLAIN),
            paste: s.paste,
            pick: String::new(),
            printed: s.printed,
            stuck: false,
            at: 0,
            passages,
            glyphs,
            lost: BTreeSet::new(),
        };
        app.parts.retain(|p| p.section(&cx.env, &app.passages, &app.glyphs, Ruby::Pinyin).is_some());
        app.parts.truncate(MOST);
        app.load(cx);
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        if !matches!(msg, Msg::Title(_) | Msg::Pick(_) | Msg::Paste(_) | Msg::Strokes(_) | Msg::Print) {
            cx.sfx(Sfx::Tap);
        }
        match msg {
            Msg::Title(s) => self.title = s.chars().take(60).collect(),
            Msg::Pick(v) => self.pick = v,
            Msg::Add => {
                let v = std::mem::take(&mut self.pick);
                let s = v.strip_prefix('w').and_then(|n| n.parse().ok()).map_or_else(|| Source::Text(v.clone()), Source::Words);
                if s.section(&cx.env, &self.passages, &self.glyphs, Ruby::Pinyin).is_some() {
                    self.add(s, cx);
                }
            }
            Msg::Up(i) if i > 0 && i < self.parts.len() => {
                self.parts.swap(i - 1, i);
                cx.focus(format!("up-{}", (i - 1).max(1)));
            }
            Msg::Remove(i) if i < self.parts.len() => {
                self.parts.remove(i);
                cx.focus("add");
            }
            Msg::Up(_) | Msg::Remove(_) => {}
            Msg::Own => self.paste = if self.paste.is_some() { None } else { Some(Paste::default()) },
            Msg::Paste(m) => {
                if let Some(own) = self.paste.as_mut().and_then(|p| p.update(m)).filter(|o: &Own| !sentences(&o.text).is_empty()) {
                    self.paste = None;
                    self.add(Source::Own(own), cx);
                    cx.focus("add");
                }
            }
            Msg::Way(w) => self.way = w,
            Msg::Lines(l) => self.lines = l,
            Msg::Look(m) => self.look.update(m),
            Msg::Strokes(f) => {
                let c = f.c.clone();
                match self.glyphs.take(f) {
                    Ok(_) => self.lost.remove(&c),
                    Err(_) => self.lost.insert(c),
                };
            }
            Msg::Leaf(i) => self.at = i,
            Msg::Print => {
                let pages = sheet::pages(self.look.paper, &self.rows(&self.sections(&cx.env, cx.ruby.always())));
                if !pages.is_empty() {
                    let n = pages.len();
                    cx.print(pages, self.look.paper.size(), move |ok| Some(if ok { Msg::Printed(n) } else { Msg::NoPrinter }));
                }
            }
            Msg::Printed(n) => {
                self.stuck = false;
                self.printed += 1;
                cx.complete(json!({ "pages": n, "parts": self.parts.len() }));
            }
            Msg::NoPrinter => self.stuck = true,
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        let of = self.sections(vx.env, vx.ruby.always());
        let way = |label: &'static str, w: Way| (label.into(), self.way == w, Msg::Way(w));
        let lines = |label: &'static str, l: Lines| (label.into(), self.lines == l, Msg::Lines(l));
        let mut sets = vec![
            div().class("set").kid(h3("Title")).kid(field("Title", self.title.clone()).id("title").on_input(Msg::Title)),
            choice("The lines run", vec![way("Across", Way::Across), way("Down", Way::Down)]),
            choice("What you do", vec![lines("Trace and copy", Lines::Both), lines("Trace", Lines::Trace), lines("Copy", Lines::Copy)]),
        ];
        sets.extend(self.look.sets(Msg::Look));
        let gone = |lost: bool| of.iter().flat_map(Section::missing).any(|c| self.glyphs.exists(c) && self.lost.contains(c) == lost);
        let (waiting, lost) = (gone(false), gone(true));
        let name = self.parts.iter().map(|p| p.name(vx.env, &self.passages)).collect::<Vec<_>>().join(", ");
        Desk {
            leaf: sheet::one(self.look.paper, &self.rows(&of), self.at),
            first: vec![self.list(vx)],
            sets,
            empty: "Add words or a text to see the pages.",
            waiting,
            lost,
            stuck: self.stuck,
            name,
        }
        .view(Msg::Print, Msg::Leaf)
    }

    fn state(&self) -> &'static str {
        if self.printed > 0 { "printed" } else { "idle" }
    }

    fn save(&self) -> Value {
        json!(Saved {
            title: Some(self.title.clone()),
            parts: Some(self.parts.clone()),
            way: self.way,
            lines: self.lines,
            look: Some(self.look),
            paste: self.paste.clone(),
            printed: self.printed,
        })
    }
}

ts_kit::applet!(App);
