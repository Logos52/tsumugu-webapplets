use ts_kit::packs::{FixParagraph, GrammarPack, Planted, text};
use ts_kit::prelude::*;

const OUT: &str = "";

const WRONG: [(&str, usize, [&str; 2]); 25] = [
    ("fx-1", 12, ["地", "了"]),
    ("fx-1", 16, ["但是", "如果"]),
    ("fx-1", 26, ["本", "條"]),
    ("fx-1", 39, ["在", "有"]),
    ("fx-2", 15, ["在", "有"]),
    ("fx-2", 22, ["條", "件"]),
    ("fx-2", 24, ["都", "所以"]),
    ("fx-2", 38, ["過", "著"]),
    ("fx-3", 6, ["別", "在"]),
    ("fx-3", 11, ["有", "從"]),
    ("fx-3", 30, ["張", "件"]),
    ("fx-3", 41, ["著", "得"]),
    ("fx-4", 8, ["別", "在"]),
    ("fx-4", 17, ["件", "本"]),
    ("fx-4", 27, ["也", "才"]),
    ("fx-4", 36, ["所以", "如果"]),
    ("fx-4", 39, ["地", "了"]),
    ("fx-5", 4, ["張", "本"]),
    ("fx-5", 10, ["有", "從"]),
    ("fx-5", 17, ["地", "了"]),
    ("fx-5", 21, ["所以", "因為"]),
    ("fx-6", 13, ["張", "件"]),
    ("fx-6", 17, ["別", "在"]),
    ("fx-6", 39, ["在", "有"]),
    ("fx-6", 47, ["過", "著"]),
];

#[derive(Clone, Debug)]
pub struct Text(pub FixParagraph);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub order: Vec<Vec<usize>>,
    pub fixed: Vec<Option<usize>>,
    pub shown: Vec<usize>,
    pub open: Option<usize>,
    pub last: Option<usize>,
    pub fine: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    Word(usize),
    Fix(usize),
    Show,
}

impl Text {
    pub fn choices(&self, e: usize) -> Vec<&str> {
        let planted = &self.0.errors[e];
        let right = planted.accept.first().map_or(OUT, String::as_str);
        let wrong = WRONG.iter().find(|w| w.0 == self.0.id && w.1 == planted.at).map(|w| w.2);
        [right].into_iter().chain(wrong.into_iter().flatten()).collect()
    }
    fn error(&self, e: usize) -> &Planted {
        &self.0.errors[e]
    }
    fn left(&self, item: &Item) -> usize {
        item.fixed.iter().filter(|f| f.is_none()).count()
    }
    fn correct(&self) -> Vec<Tok> {
        let fix = |(k, t): (usize, &Tok)| match self.0.errors.iter().position(|e| e.at == k) {
            None => Some(t.clone()),
            Some(e) => Some(self.choices(e)[0]).filter(|w| *w != OUT).map(Tok::new),
        };
        self.0.t.iter().enumerate().filter_map(fix).collect()
    }
    fn after(&self, e: usize) -> &'static str {
        if self.choices(e)[0] == OUT { "Leave it out" } else { "" }
    }

    fn now(&self, item: &Item) -> Vec<Tok> {
        let mut now = self.0.t.clone();
        for (e, _) in item.fixed.iter().enumerate().filter(|(_, f)| f.is_some()) {
            now[self.error(e).at] = Tok::new(self.choices(e)[0]);
        }
        now
    }

    fn word(&self, k: usize, item: &Item, vx: &Vx, open: bool, syl: &[Syl]) -> Node<Of<Self>> {
        let t = &self.0.t[k];
        let face = |t: &Tok| zh::chars(&t.w, syl, vx.ruby_for(&t.w));
        let e = self.0.errors.iter().position(|e| e.at == k);
        let fixed = e.filter(|e| item.fixed[*e].is_some());
        if let Some(e) = fixed {
            let right = self.choices(e)[0];
            let good = item.fixed[e].map(|i| item.order[e][i]) == Some(0) && !item.shown.contains(&e);
            let new = Tok::new(right);
            let now = when(right != OUT, || span().class("new").kid(face(&new)));
            let mark = span().class("sr").attr("lang", "en").text(if right == OUT { "left out" } else { "is now" });
            return span().class("w fix").class(if good { "good" } else { "told" }).kid(el("s").text(t.w.clone())).kid(mark).kid(now);
        }
        if !open {
            return span().class("w").kid(face(t));
        }
        let gloss = vx.env.gloss(t);
        let fixed = |k: usize| self.0.errors.iter().zip(&item.fixed).any(|(e, f)| e.at == k && f.is_some());
        let first = !(0..k).any(|k| !self.0.t[k].is_punct() && !fixed(k));
        let on = item.open.is_some() && e == item.open;
        button()
            .class("w tap word")
            .class_if(on, "on")
            .class_if(item.fine == Some(k), "fine")
            .id(format!("word-{k}"))
            .aria(if gloss.is_empty() { t.w.clone() } else { format!("{}, {gloss}", t.w) })
            .pressed(on)
            .attr("tabindex", if first { "0" } else { "-1" })
            .on_click(RoundMsg::Do(Act::Word(k)))
            .kid(face(t))
    }

    fn panel(&self, item: &Item, vx: &Vx) -> Node<Of<Self>> {
        if let Some(e) = item.open {
            let choices = self.choices(e);
            let mut list = options("What should it be?", |i| RoundMsg::Do(Act::Fix(i))).cols(3);
            for i in &item.order[e] {
                let w = choices[*i];
                list = if w == OUT { list.words("Leave it out") } else { list.word(w, &zh::syl(vx.env, w), vx.ruby) };
            }
            let was = &self.0.t[self.error(e).at].w;
            let head = h3("").kid(span().zh().text(was.clone())).kid(span().text(" is wrong here. What should it be?"));
            return div().class("panel-in").kid(head).kid(list.view());
        }
        if let Some(k) = item.fine {
            let t = &self.0.t[k];
            return div()
                .class("panel-in")
                .kid(p("").kid(span().zh().text(t.w.clone())).kid(span().text(" is right here. Look for another word.")));
        }
        let Some(e) = item.last else {
            return div().class("panel-in").kid(p("Press a word that is wrong.").class("muted"));
        };
        let right = item.fixed[e].map(|i| item.order[e][i]) == Some(0);
        let said = if right { "Right. " } else { "Not that one. " };
        let after = self.after(e);
        let what = if after.is_empty() { format!("It is {}. ", self.choices(e)[0]) } else { "Leave it out. ".to_string() };
        let what = if right { String::new() } else { what };
        div()
            .class("panel-in")
            .kid(p("").kid(span().class("b").kid(zh::mixed(&format!("{said}{what}")))).kid(zh::mixed(&self.error(e).why)))
    }
}

impl Task for Text {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 69,
        slug: "find-and-fix",
        title: "Find the mistakes",
        how: "A short text has four or five wrong words. Press a word that is wrong, then choose what it should be. If you can't find one, press Show me one.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Someone wrote a short text and a few words are wrong. Find them and put them right.";
    const SIGN: &'static str = "find";
    const ROUND: usize = 3;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut all: Vec<Text> = env.pack::<GrammarPack>("grammar")?.fix.into_iter().map(Text).collect();
        all.retain(|t| !t.0.errors.is_empty() && (0..t.0.errors.len()).all(|e| t.choices(e).len() == 3 && t.error(e).at < t.0.t.len()));
        Ok(all)
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn letters(&self) -> String {
        let of = |e: usize| format!("{}{}", self.choices(e).concat(), self.error(e).why);
        format!("{}{}", text(&self.0.t), (0..self.0.errors.len()).map(of).collect::<String>())
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let n = self.0.errors.len();
        let order = (0..n).map(|_| {
            let mut of = vec![0, 1, 2];
            rng.shuffle(&mut of);
            of
        });
        Item { order: order.collect(), fixed: vec![None; n], ..Item::default() }
    }
    fn fits(&self, item: &Item) -> bool {
        let n = self.0.errors.len();
        let below = |i: &Option<usize>, n: usize| i.is_none_or(|i| i < n);
        item.order.len() == n
            && item.fixed.len() == n
            && item.order.iter().all(|o| (0..3).all(|i| o.contains(&i)) && o.len() == 3)
            && item.fixed.iter().all(|f| below(f, 3))
            && item.shown.iter().all(|e| *e < n)
            && below(&item.open, n)
            && below(&item.last, n)
            && below(&item.fine, self.0.t.len())
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Word(k) if k < self.0.t.len() => match self.0.errors.iter().position(|e| e.at == k) {
                Some(e) if item.fixed[e].is_none() => {
                    (item.open, item.fine) = (Some(e), None);
                    cx.sfx(Sfx::Pick);
                }
                _ => {
                    (item.open, item.fine) = (None, Some(k));
                    cx.sfx(Sfx::Tap);
                    cx.announce("This word is right here. Look for another word.");
                }
            },
            Act::Fix(i) if i < 3 => {
                let Some(e) = item.open.take() else { return false };
                item.fixed[e] = Some(i);
                (item.last, item.fine) = (Some(e), None);
                cx.sfx(if item.order[e][i] == 0 { Sfx::Right } else { Sfx::Wrong });
                if self.left(item) > 0 {
                    cx.announce(if item.order[e][i] == 0 { "Right." } else { "Not that one." });
                }
            }
            Act::Show => {
                if let Some(e) = (0..item.fixed.len()).find(|e| item.fixed[*e].is_none() && item.open != Some(*e)) {
                    (item.open, item.fine) = (Some(e), None);
                    item.shown.push(e);
                    cx.sfx(Sfx::Pick);
                }
            }
            _ => {}
        }
        self.left(item) == 0
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn more(&self, item: &Item) -> Vec<Node<Of<Self>>> {
        let show = btn("Show me one").class("btn").id("show").disabled(item.open.is_some());
        vec![show.on_click(RoundMsg::Do(Act::Show))]
    }
    fn note(&self, item: &Item) -> String {
        match self.left(item) {
            1 => "One mistake left".into(),
            n if n == item.fixed.len() => format!("{n} mistakes"),
            n => format!("{n} mistakes left"),
        }
    }
    fn ready(&self, item: &Item) -> bool {
        self.left(item) == 0
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let picked = |e: usize| item.fixed[e].map_or("", |i| self.choices(e)[item.order[e][i]]);
        let n = item.fixed.len();
        let all = |of: &dyn Fn(usize) -> String| {
            (0..n).map(|e| format!("{}>{}", self.0.t[self.error(e).at].w, of(e))).collect::<Vec<_>>().join(" ")
        };
        let right = item.shown.is_empty() && (0..n).all(|e| picked(e) == self.choices(e)[0]);
        Answer::new(right, all(&|e| picked(e).to_string()), all(&|e| self.choices(e)[0].to_string())).focus("next", "next")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let said = zh::in_line(vx.env, &self.now(item), |_| true);
        let mut line = span().class("line").zh().role("group").aria("The text").attr("data-roving", "");
        let mut k = 0;
        while k < self.0.t.len() {
            let from = k;
            k += 1;
            while k < self.0.t.len() && self.0.t[k].is_punct() {
                k += 1;
            }
            line = line.kid(span().class("g").kids((from..k).map(|k| {
                let t = &self.0.t[k];
                if t.is_punct() { span().class("pu").text(t.w.clone()) } else { self.word(k, item, vx, told.is_none(), &said[k]) }
            })));
        }
        let why = (0..self.0.errors.len()).map(|e| el("li").kid(zh::mixed(&self.error(e).why)));
        div().class("task").kid(h2(self.0.title_en.clone()).class("ask")).kid(div().class("text").kid(line)).kid(match told {
            None => self.panel(item, vx),
            Some(_) => div().class("after").kid(p(self.0.en.clone()).class("muted")).kid(el("ul").class("whys").kids(why)),
        })
    }
    fn head(&self, item: &Item, right: bool) -> String {
        let n = item.fixed.len();
        let good = (0..n).filter(|e| item.fixed[*e].map(|i| item.order[*e][i]) == Some(0) && !item.shown.contains(e)).count();
        if right { "You found them all".into() } else { format!("{good} of {n} on your own") }
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        String::new()
    }
    fn line(&self) -> Vec<Tok> {
        self.correct()
    }
    fn meaning(&self) -> String {
        self.0.en.clone()
    }
}

pub type App = Rounds<Text>;

ts_kit::applet!(App);
