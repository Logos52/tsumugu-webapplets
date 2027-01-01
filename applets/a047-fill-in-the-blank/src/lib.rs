use ts_kit::packs::{Passage, SentencePack, text};
use ts_kit::prelude::*;

type Blank = (usize, &'static str);

const BLANKS: [(&str, [Blank; 6], [&str; 2]); 10] = [
    ("p01", [(0, "晚"), (1, "沒"), (2, "忘記"), (2, "傘"), (3, "和"), (3, "濕")], ["早", "車"]),
    ("p02", [(0, "跟"), (1, "碗"), (1, "杯"), (2, "件"), (3, "後來"), (3, "痛")], ["張", "累"]),
    ("p03", [(0, "以前"), (0, "現在"), (1, "輛"), (1, "給"), (2, "會"), (3, "花")], ["張", "以後"]),
    ("p04", [(0, "擔心"), (1, "找"), (2, "聽到"), (3, "打開"), (3, "進來"), (4, "睡著")], ["看到", "出去"]),
    ("p05", [(1, "先"), (1, "乾淨"), (2, "再"), (2, "出去"), (3, "最後"), (3, "上")], ["清楚", "進來"]),
    ("p06", [(0, "小"), (1, "旁邊"), (2, "然後"), (2, "舊"), (3, "幫"), (4, "比較")], ["新", "給"]),
    ("p07", [(0, "運氣"), (1, "別人"), (2, "借"), (2, "忘記"), (3, "時候"), (3, "濕")], ["把", "記得"]),
    ("p08", [(0, "冰箱"), (2, "也"), (3, "後來"), (3, "鼻子"), (4, "原來"), (4, "完")], ["把", "眼睛"]),
    ("p09", [(0, "出門"), (1, "先"), (1, "再"), (2, "以後"), (2, "分鐘"), (3, "差不多")], ["以前", "小時"]),
    ("p10", [(0, "附近"), (1, "便宜"), (1, "排隊"), (2, "比"), (2, "等"), (3, "時候")], ["遠", "跟"]),
];

#[derive(Clone, Debug)]
pub struct Story {
    pub p: Passage,
    pub gaps: Vec<(usize, usize)>,
    pub words: Vec<Tok>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub gaps: Gaps,
    pub laid: Vec<Option<usize>>,
}

impl Story {
    fn new(p: Passage) -> Option<Story> {
        let (_, blanks, extra) = BLANKS.iter().find(|b| b.0 == p.id)?;
        let at = |(line, w): &Blank| Some((*line, p.lines.get(*line)?.t.iter().position(|t| t.w == *w)?));
        let gaps: Vec<(usize, usize)> = blanks.iter().map(at).collect::<Option<_>>()?;
        let gone = gaps.iter().map(|(l, k)| p.lines[*l].t[*k].clone());
        let words = gone.chain(extra.iter().map(|w| Tok::new(*w))).collect();
        Some(Story { words, gaps, p })
    }
    fn count(&self, item: &Item) -> usize {
        item.laid.iter().enumerate().filter(|(g, w)| w.is_some_and(|w| self.words[w].w == self.words[*g].w)).count()
    }
    fn said(&self, of: impl Fn(usize) -> Option<usize>) -> String {
        (0..self.gaps.len()).map(|g| of(g).map_or("_", |i| self.words[i].w.as_str())).collect::<Vec<_>>().join(" ")
    }
}

impl Task for Story {
    type Item = Item;
    type Act = GapsMsg;
    const META: Meta = Meta {
        no: 47,
        slug: "fill-in-the-blank",
        title: "Complete the text",
        how: "Six words are missing from a short text. Press a gap and then its word, or drag the word there. Two words are left over.",
        packs: &["sentences"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Six words are missing from a short text. Put each one back. Two words are left over.";
    const SIGN: &'static str = "text";
    const ROUND: usize = 3;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        Ok(env.pack::<SentencePack>("sentences")?.passages.into_iter().filter_map(Story::new).collect())
    }
    fn id(&self) -> &str {
        &self.p.id
    }
    fn letters(&self) -> String {
        self.p.lines.iter().map(|l| text(&l.t)).chain(self.words.iter().map(|w| w.w.clone())).collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let mut bank: Vec<usize> = (0..self.words.len()).collect();
        rng.shuffle(&mut bank);
        Item { gaps: Gaps::new(self.gaps.len(), bank), laid: vec![] }
    }
    fn fits(&self, item: &Item) -> bool {
        let n = self.words.len();
        let ok = |of: &[Option<usize>]| of.iter().flatten().all(|i| *i < n);
        let g = &item.gaps;
        let same = g.fill.len() == self.gaps.len() && g.active < g.fill.len() && g.bank.len() == n;
        same && g.bank.iter().all(|i| *i < n) && ok(&g.fill) && ok(&item.laid)
    }
    fn act(&self, item: &mut Item, act: GapsMsg, cx: &mut Cx<Of<Self>>) -> bool {
        item.gaps.update(act, cx);
        if item.gaps.is_full() {
            cx.focus("check");
        } else {
            cx.reveal(format!("gap-{}", item.gaps.active));
        }
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.gaps.is_full()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        item.laid = item.gaps.fill.clone();
        item.gaps.fill = (0..self.gaps.len()).map(Some).collect();
        let right = self.count(item) == self.gaps.len();
        Answer::new(right, self.said(|g| item.laid[g]), self.said(Some)).error(ErrorType::Meaning).focus("text", "text")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let face = |i: usize| Face::word(vx, &self.words[i]);
        let lines = self.p.lines.iter().enumerate().map(|(l, line)| {
            let here = |k: usize| self.gaps.iter().position(|g| *g == (l, k));
            let syl = zh::in_line(vx.env, &line.t, |k| told.is_some() || here(k).is_none());
            let mut out = span().class("line").zh();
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
                    let Some(g) = here(k) else {
                        return span().class("w").kid(zh::chars(&t.w, &syl[k], vx.ruby_for(&t.w)));
                    };
                    let hit = item.laid.get(g).copied().flatten().map(|w| self.words[w].w == t.w);
                    item.gaps.gap(g, &format!("Gap {}", g + 1), told.is_none(), |i| face(i).mark(hit), RoundMsg::Do)
                })));
            }
            let missed = (0..self.gaps.len()).filter(|g| {
                self.gaps[*g].0 == l && item.laid.get(*g).copied().flatten().is_some_and(|w| self.words[w].w != self.words[*g].w)
            });
            let yours: Vec<Node<Of<Self>>> = missed
                .map(|g| {
                    let (yours, right) = (item.laid[g].unwrap_or(0), g);
                    span()
                        .class("was")
                        .kid(span().text("You put "))
                        .kid(span().zh().text(self.words[yours].w.clone()))
                        .kid(span().text(", it is "))
                        .kid(span().zh().text(self.words[right].w.clone()))
                        .kid(span().text("."))
                })
                .collect();
            div()
                .class("row")
                .kid(out)
                .kid(p(line.en.clone()).class("muted"))
                .kid(when(told.is_some() && !yours.is_empty(), || div().class("yours").kids(yours)))
        });
        div()
            .class("task")
            .kid(h2(self.p.title_en.clone()).class("ask"))
            .kid(div().class("text").id("text").kids(lines))
            .kid(when(told.is_none(), || div().class("words").kid(item.gaps.bank_view(true, face, RoundMsg::Do))))
    }
    fn head(&self, item: &Item, right: bool) -> String {
        if right { "All six are right".into() } else { format!("{} of {} are right", self.count(item), self.gaps.len()) }
    }
    fn why(&self, _item: &Item, right: bool) -> String {
        if right { String::new() } else { "The right words are in the text now.".into() }
    }
    fn line(&self) -> Vec<Tok> {
        self.p.lines[0].t.clone()
    }
    fn meaning(&self) -> String {
        self.p.title_en.clone()
    }
}

pub type App = Rounds<Story>;

ts_kit::applet!(App);
