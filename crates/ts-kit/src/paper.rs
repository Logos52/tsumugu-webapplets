use crate::book;
use crate::pad::{Fetched, Glyph, Glyphs, Target};
use crate::screen::choice;
use serde::de::DeserializeOwned;
use ts_core::prelude::*;
use ts_ink::grid::GridKind;
use ts_ink::sheet::{self, Mark, Paper, Row, Shade};
use ts_lang::script::{is_han, simplified_only};

pub const CSS: &str = include_str!("paper.css");
const FEW: usize = 18;
const AT_FIRST: usize = 8;
const OWN: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Large,
    #[default]
    Medium,
    Small,
}

impl Size {
    pub fn cell(self, width: f32) -> f32 {
        width
            / match self {
                Size::Large => 8.0,
                Size::Medium => 10.0,
                Size::Small => 13.0,
            }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub grid: GridKind,
    pub size: Size,
    pub paper: Paper,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LookMsg {
    Grid(GridKind),
    Size(Size),
    Paper(Paper),
}

impl Look {
    pub const PLAIN: Look = Look { grid: GridKind::Tian, size: Size::Medium, paper: Paper::A4 };

    pub fn square<'a>(&self, x: f32, y: f32) -> Mark<'a> {
        Mark::Grid { kind: self.grid, at: [x, y], cell: self.cell() }
    }
    pub fn update(&mut self, m: LookMsg) {
        match m {
            LookMsg::Grid(g) => self.grid = g,
            LookMsg::Size(s) => self.size = s,
            LookMsg::Paper(p) => self.paper = p,
        }
    }
    pub fn cell(&self) -> f32 {
        self.size.cell(self.paper.room().0)
    }
    pub fn sets<M: Clone + 'static>(&self, wrap: impl Fn(LookMsg) -> M) -> Vec<Node<M>> {
        let grid = |label: &'static str, g: GridKind| (label.into(), self.grid == g, wrap(LookMsg::Grid(g)));
        let size = |label: &'static str, s: Size| (label.into(), self.size == s, wrap(LookMsg::Size(s)));
        let paper = |label: &'static str, p: Paper| (label.into(), self.paper == p, wrap(LookMsg::Paper(p)));
        vec![
            choice(
                "Lines in the squares",
                vec![grid("Cross", GridKind::Tian), grid("Star", GridKind::Mi), grid("Nine", GridKind::Jiu), grid("None", GridKind::Blank)],
            ),
            choice("Size of the squares", vec![size("Large", Size::Large), size("Medium", Size::Medium), size("Small", Size::Small)]),
            choice("Paper", vec![paper("A4", Paper::A4), paper("Letter", Paper::Letter)]),
        ]
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picked {
    pub own: String,
    pub chosen: Vec<String>,
    pub of: Vec<String>,
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PickedMsg {
    Own(String),
    One(String),
    All,
    None,
    Open,
}

fn typed(own: &str) -> Vec<String> {
    let (mut out, simple): (Vec<String>, _) = (vec![], simplified_only(own));
    for c in own.chars().filter(|c| is_han(*c) && !simple.contains(c)).map(String::from) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out.truncate(OWN);
    out
}

fn home(env: &Env, c: &str) -> Target {
    let found = env.word(c).or_else(|| env.words.iter().chain(env.everyday()).find(|w| w.w.contains(c)));
    match found {
        Some(w) => Target { c: c.into(), word: w.w.clone(), place: w.w.chars().position(|x| c.starts_with(x)).unwrap_or(0) },
        None => Target { c: c.into(), word: c.into(), place: 0 },
    }
}

impl Picked {
    pub fn open(&mut self, env: &Env, list: &[Target]) {
        let of: Vec<String> = list.iter().map(|t| t.c.clone()).collect();
        if self.of != of {
            let own = typed(&self.own);
            self.chosen.retain(|c| own.contains(c));
            self.chosen.extend(of.iter().filter(|c| !own.contains(c)).take(if env.page.is_empty() { AT_FIRST } else { OWN }).cloned());
            self.of = of;
        }
    }

    pub fn all(&self, env: &Env, list: &[Target]) -> Vec<Target> {
        let own = typed(&self.own);
        let mut out: Vec<Target> = own.iter().map(|c| list.iter().find(|t| t.c == *c).cloned().unwrap_or_else(|| home(env, c))).collect();
        out.extend(list.iter().filter(|t| !own.contains(&t.c)).cloned());
        out
    }

    pub fn now(&self, env: &Env, list: &[Target]) -> Vec<Target> {
        self.all(env, list).into_iter().filter(|t| self.chosen.contains(&t.c)).collect()
    }

    pub fn update(&mut self, m: PickedMsg, env: &Env, list: &[Target]) {
        match m {
            PickedMsg::Own(s) => {
                let (before, now) = (typed(&self.own), typed(&s));
                self.chosen.retain(|c| !before.contains(c) || now.contains(c));
                self.chosen.extend(now.into_iter().filter(|c| !before.contains(c)));
                self.chosen.sort();
                self.chosen.dedup();
                self.own = s;
            }
            PickedMsg::One(c) => match self.chosen.iter().position(|x| *x == c) {
                Some(i) => {
                    self.chosen.remove(i);
                }
                None => self.chosen.push(c),
            },
            PickedMsg::All => self.chosen = self.all(env, list).into_iter().map(|t| t.c).collect(),
            PickedMsg::None => self.chosen.clear(),
            PickedMsg::Open => self.open = !self.open,
        }
    }

    pub fn view<M: Clone + 'static>(&self, vx: &Vx, list: &[Target], wrap: impl Fn(PickedMsg) -> M + Clone + 'static) -> Node<M> {
        let simple = !simplified_only(&self.own).is_empty();
        let one = |t: Target| {
            let said = said(vx.env, &t, vx.ruby.always());
            let on = self.chosen.contains(&t.c);
            let name = [t.c.clone(), said.reading, said.en].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            btn("").zh().text(t.c.clone()).id(format!("c-{}", t.c)).pressed(on).aria(name).on_click(wrap(PickedMsg::One(t.c)))
        };
        let typing = wrap.clone();
        let all = self.all(vx.env, list);
        let count = all.len();
        let shown = if self.open || count <= FEW { count } else { FEW };
        div()
            .class("picked")
            .kid(
                div().class("set").kid(h3("Your own characters")).kid(
                    field("Your own characters", self.own.clone())
                        .id("own")
                        .attr("lang", "zh-Hant-TW")
                        .attr("placeholder", "Type or paste them here")
                        .on_input(move |s| typing(PickedMsg::Own(s))),
                ),
            )
            .kid(when(simple, || {
                p("Some of these are Simplified. Type them in Traditional characters, as in Taiwan.").class("badc").role("alert")
            }))
            .kid(
                div()
                    .class("set")
                    .role("group")
                    .aria("Characters on the sheet")
                    .kid(div().class("head").kid(h3("Characters on the sheet")).kids([
                        btn("All").class("quiet").id("all").on_click(wrap(PickedMsg::All)),
                        btn("None").class("quiet").id("none").on_click(wrap(PickedMsg::None)),
                    ]))
                    .kid(div().class("chars").kids(all.into_iter().take(shown).map(one)))
                    .kid(when(count > FEW, || {
                        let label = if self.open { "Show fewer".to_string() } else { format!("Show all {count}") };
                        btn(label)
                            .class("quiet more")
                            .id("more")
                            .attr("aria-expanded", if self.open { "true" } else { "false" })
                            .on_click(wrap(PickedMsg::Open))
                    })),
            )
    }
}

pub fn reading(s: &Syl, ruby: Ruby) -> String {
    match ruby {
        Ruby::Pinyin => s.pinyin(),
        Ruby::Zhuyin => s.zhuyin(),
        Ruby::None => String::new(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub reading: String,
    pub en: String,
}

pub fn said(env: &Env, t: &Target, ruby: Ruby) -> Said {
    let Some(w) = env.word(&t.word).cloned().or_else(|| env.everyday().iter().find(|w| w.w == t.word).cloned()) else {
        return Said::default();
    };
    let alone = w.w == t.c;
    let reading = w.syl.get(t.place).map(|s| reading(s, ruby)).unwrap_or_default();
    let en = if alone { w.en.clone() } else { format!("in {} ({})", w.w, w.en) };
    Said { reading, en }
}

pub fn trimmed(text: &str, room: f32, size: f32) -> String {
    if sheet::width(text, size) <= room {
        return text.to_string();
    }
    let mut out: Vec<char> = text.chars().collect();
    while !out.is_empty() && sheet::width(&out.iter().collect::<String>(), size) > room - size {
        out.pop();
    }
    format!("{}…", out.iter().collect::<String>().trim_end())
}

pub fn name_and_date(width: f32) -> Row<'static> {
    let mut row = Row::new(12.0).with_next();
    let mut line = |name: &str, x: f32, to: f32| {
        row.add(Mark::Text { at: [x, 5.0], size: 3.4, align: sheet::Align::Left, shade: Shade::Said, body: name.into() });
        row.add(Mark::Rule { from: [x + sheet::width(name, 3.4) + 1.0, 5.4], to: [to, 5.4] });
    };
    line("Name", 0.0, width * 0.58);
    line("Date", width * 0.63, width);
    row
}

pub fn heading<'a>(said: &Said, right: f32) -> Row<'a> {
    let mut row = Row::new(7.0).with_next();
    let mut x = 0.0;
    if !said.reading.is_empty() {
        row.add(Mark::text(0.0, 5.0, 4.6, said.reading.clone()));
        x = sheet::width(&said.reading, 4.6) + 2.5;
    }
    let en = trimmed(&said.en, right - x, 3.8);
    row.add(Mark::Text { at: [x, 5.0], size: 3.8, align: sheet::Align::Left, shade: Shade::Said, body: en });
    row
}

const PART: f32 = 8.0;
const SIGN: f32 = 4.0;

pub fn sum_width(one: &One) -> f32 {
    let n = one.pieces.len() as f32;
    if n > 1.0 { n * PART + (n - 1.0) * SIGN } else { 0.0 }
}

pub fn sum<'a>(row: &mut Row<'a>, one: &'a One, right: f32) {
    let mut x = right - sum_width(one);
    for (i, g) in one.pieces.iter().enumerate().filter(|_| one.pieces.len() > 1) {
        if i > 0 {
            let at = [x + SIGN / 2.0, 5.0];
            row.add(Mark::Text { at, size: 4.0, align: sheet::Align::Middle, shade: Shade::Said, body: "+".into() });
            x += SIGN;
        }
        row.add(Mark::whole(&g.data, x, -0.5, PART, Shade::Ink));
        x += PART;
    }
}

pub struct Desk<M> {
    pub leaf: Option<sheet::Leaf>,
    pub first: Vec<Node<M>>,
    pub sets: Vec<Node<M>>,
    pub empty: &'static str,
    pub waiting: bool,
    pub lost: bool,
    pub stuck: bool,
    pub name: String,
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl<M: Clone + 'static> Desk<M> {
    pub fn view(self, print: M, leaf: impl Fn(usize) -> M) -> Node<M> {
        let n = self.leaf.as_ref().map_or(0, |l| l.of);
        let note = match n {
            0 => self.empty.to_string(),
            _ if self.lost => "The shapes of some characters could not be loaded. Connect to the internet and choose them again.".into(),
            _ if self.stuck => "This window cannot print. Open Tsumugu in your browser and print from there.".into(),
            _ => format!("{}. To keep a file, choose Save as PDF in the print window.", count(n, "page", "pages")),
        };
        let shown = self.leaf.map_or_else(
            || p(self.empty).class("nothing"),
            |l| {
                let to = |sign: &str, name: &str, i: Option<usize>| {
                    let b = btn("").class("quiet").aria(format!("{name} page")).kid(icon(sign)).id(sign.to_string());
                    match i {
                        Some(i) => b.on_click(leaf(i)),
                        None => b.disabled(true),
                    }
                };
                let (at, before, after) = (l.at + 1, l.at.checked_sub(1), Some(l.at + 1).filter(|i| *i < n));
                let turns = div()
                    .class("turns")
                    .kid(to("back", "Previous", before))
                    .kid(p(format!("Page {at} of {n}")).role("status"))
                    .kid(to("next", "Next", after));
                div()
                    .class("leaf")
                    .kid(div().class("sheet").kid(picture(l.svg, format!("Page {at} of {n}: {}", self.name))))
                    .kid(when(n > 1, || turns))
            },
        );
        let paper = div().class("papers").kid(shown);
        let go = btn("Print").class("go").id("print").disabled(n == 0 || self.waiting).on_click(print);
        div()
            .class("desk")
            .kid(
                div()
                    .class("maker")
                    .kid(div().class("sets first").kids(self.first))
                    .kid(paper)
                    .kid(div().class("sets rest").kids(self.sets)),
            )
            .kid(crate::screen::dock(note, vec![go]))
    }
}

#[derive(Clone, Debug)]
pub struct One {
    pub of: Target,
    pub glyph: Option<Rc<Glyph>>,
    pub pieces: Vec<Rc<Glyph>>,
    pub said: Said,
}

impl One {
    fn new(of: Target, glyph: Option<Rc<Glyph>>, said: Said) -> One {
        let pieces = glyph.iter().flat_map(|g| (0..g.make.components.len()).filter_map(|k| Some(g.piece(k)?.0))).collect();
        One { of, glyph, pieces, said }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_files(env: &Env, of: Target) -> One {
        One::new(of.clone(), crate::pad::from_files(&of.c), said(env, &of, Ruby::Pinyin))
    }
    pub fn mark(&self, x: f32, y: f32, cell: f32, shade: Shade) -> Mark<'_> {
        match &self.glyph {
            Some(g) => Mark::whole(&g.data, x, y, cell, shade),
            None => Mark::typed(&self.of.c, x, y, cell, shade),
        }
    }
}

pub type Choices<S> = (&'static str, Vec<(Str, bool, S)>);

pub trait Kind: Clone + Default + PartialEq + Serialize + DeserializeOwned + 'static {
    type Set: Clone + std::fmt::Debug + 'static;
    const META: Meta;
    const LOOK: Look;
    const BY_STROKES: bool;

    fn set(&mut self, s: Self::Set);
    fn choices(&self) -> Vec<Choices<Self::Set>>;
    fn rows<'a>(&self, of: &'a [One], look: &Look) -> Vec<Row<'a>>;
}

#[derive(Clone, Debug)]
pub enum SheetsMsg<S> {
    From(u8),
    Strokes(Fetched),
    Picked(PickedMsg),
    Look(LookMsg),
    Set(S),
    Leaf(usize),
    Print,
    Printed(usize),
    NoPrinter,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, bound(deserialize = "K: Default + DeserializeOwned"))]
struct Saved<K> {
    kind: K,
    look: Option<Look>,
    picked: Picked,
    printed: u32,
}

pub struct Sheets<K: Kind> {
    pub kind: K,
    pub look: Look,
    pub picked: Picked,
    pub list: Vec<Target>,
    printed: u32,
    stuck: bool,
    at: usize,
    glyphs: Glyphs,
    lost: BTreeSet<String>,
}

type Of<K> = SheetsMsg<<K as Kind>::Set>;

impl<K: Kind> Sheets<K> {
    pub fn chosen(&self, env: &Env) -> Vec<Target> {
        let mut now = self.picked.now(env, &self.list);
        now.retain(|t| !K::BY_STROKES || self.glyphs.exists(&t.c));
        now
    }
    fn items(&self, env: &Env, ruby: Ruby) -> Vec<One> {
        let one = |t: Target| One::new(t.clone(), self.glyphs.get(&t.c), said(env, &t, ruby));
        self.chosen(env).into_iter().map(one).collect()
    }
    fn load(&self, cx: &mut Cx<Of<K>>) {
        let env = cx.env.clone();
        let of = self.chosen(&env);
        cx.letters(of.iter().map(|t| t.c.as_str()).collect::<String>());
        self.glyphs.gather(of.iter().map(|t| t.c.as_str()).filter(|c| self.glyphs.exists(c)), cx, SheetsMsg::Strokes);
    }
    fn waiting(&self, of: &[One]) -> bool {
        of.iter().any(|o| o.glyph.is_none() && self.glyphs.exists(&o.of.c) && !self.lost.contains(&o.of.c))
    }
    fn rows<'a>(&self, of: &'a [One]) -> Vec<Row<'a>> {
        if of.is_empty() {
            return vec![];
        }
        let mut rows = vec![name_and_date(self.look.paper.room().0)];
        rows.extend(self.kind.rows(of, &self.look));
        rows
    }
}

impl<K: Kind> Applet for Sheets<K> {
    type Msg = Of<K>;
    const META: Meta = K::META;
    const CSS: &'static str = CSS;

    fn init(cx: &mut Cx<Of<K>>, saved: Option<Value>) -> Result<Self, Fault> {
        let glyphs = Glyphs::new(&cx.env)?;
        let list = glyphs.practice(&cx.env);
        if list.is_empty() {
            return Err(Glyphs::why_none(&cx.env));
        }
        let s: Saved<K> = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let mut app = Sheets {
            kind: s.kind,
            look: s.look.unwrap_or(K::LOOK),
            picked: s.picked,
            list,
            printed: s.printed,
            stuck: false,
            at: 0,
            glyphs,
            lost: BTreeSet::new(),
        };
        app.picked.open(&cx.env, &app.list);
        app.load(cx);
        Ok(app)
    }

    fn update(&mut self, msg: Of<K>, cx: &mut Cx<Of<K>>) {
        match msg {
            SheetsMsg::From(n) => cx.words_from(n),
            SheetsMsg::Strokes(f) => {
                let c = f.c.clone();
                match self.glyphs.take(f) {
                    Ok(_) => self.lost.remove(&c),
                    Err(_) => self.lost.insert(c),
                };
            }
            SheetsMsg::Picked(m) => {
                if !matches!(m, PickedMsg::Own(_)) {
                    cx.sfx(Sfx::Tap);
                }
                let env = cx.env.clone();
                self.picked.update(m, &env, &self.list);
                self.load(cx);
            }
            SheetsMsg::Look(m) => {
                cx.sfx(Sfx::Tap);
                self.look.update(m);
            }
            SheetsMsg::Set(s) => {
                cx.sfx(Sfx::Tap);
                self.kind.set(s);
            }
            SheetsMsg::Leaf(i) => {
                cx.sfx(Sfx::Tap);
                self.at = i;
            }
            SheetsMsg::Print => {
                let pages = sheet::pages(self.look.paper, &self.rows(&self.items(&cx.env, cx.ruby.always())));
                if !pages.is_empty() {
                    let n = pages.len();
                    cx.print(pages, self.look.paper.size(), move |ok| Some(if ok { SheetsMsg::Printed(n) } else { SheetsMsg::NoPrinter }));
                }
            }
            SheetsMsg::Printed(n) => {
                self.stuck = false;
                self.printed += 1;
                cx.complete(json!({ "pages": n, "characters": self.chosen(&cx.env).len() }));
            }
            SheetsMsg::NoPrinter => self.stuck = true,
        }
    }

    fn view(&self, vx: &Vx) -> Node<Of<K>> {
        let of = self.items(vx.env, vx.ruby.always());
        let first = vec![book::chooser(vx.env, SheetsMsg::From), self.picked.view(vx, &self.list, SheetsMsg::Picked)];
        let mut sets = vec![];
        for (title, all) in self.kind.choices() {
            sets.push(choice(title, all.into_iter().map(|(label, on, s)| (label, on, SheetsMsg::Set(s))).collect()));
        }
        sets.extend(self.look.sets(SheetsMsg::Look));
        let name = of.iter().map(|o| o.of.c.as_str()).collect::<Vec<_>>().join(" ");
        Desk {
            leaf: sheet::one(self.look.paper, &self.rows(&of), self.at),
            first,
            sets,
            empty: "Choose a character to see the sheet.",
            waiting: self.waiting(&of),
            lost: of.iter().any(|o| self.lost.contains(&o.of.c)),
            stuck: self.stuck,
            name,
        }
        .view(SheetsMsg::Print, SheetsMsg::Leaf)
    }

    fn state(&self) -> &'static str {
        if self.printed > 0 { "printed" } else { "idle" }
    }

    fn save(&self) -> Value {
        json!(Saved { kind: self.kind.clone(), look: Some(self.look), picked: self.picked.clone(), printed: self.printed })
    }
}
