use ts_kit::packs::{Passage, SentencePack, text};
use ts_kit::prelude::*;

type Clue = (&'static str, &'static [&'static [usize]], &'static [&'static str], &'static str);

const CLUES: [Clue; 7] = [
    (
        "p03",
        &[&[0, 1, 2, 3]],
        &["以前", "上個", "星期", "三", "天", "今天"],
        "The time moves on: 以前, 上個星期, three days of practice, 今天.",
    ),
    ("p04", &[&[0, 1, 2, 3, 4]], &["昨天", "晚上", "打開", "牠"], "昨天 comes before 晚上. 牠 is the cat that has just walked in."),
    ("p05", &[&[0, 1, 2, 3]], &["今天", "晚上", "先", "再", "最後"], "The first line says why. Then 先, 再 and 最後 give the steps."),
    (
        "p06",
        &[&[0, 1, 2, 3, 4]],
        &["先", "然後", "盒子", "現在"],
        "先, 然後 and 現在 show the order. The box is filled before it goes downstairs.",
    ),
    ("p07", &[&[0, 1, 2, 3], &[1, 2, 3, 0]], &["早上", "中午", "下午"], "早上, 中午 and 下午 show the order of the day."),
    ("p08", &[&[0, 1, 2, 3, 4]], &["也", "後來", "原來"], "也 can only come second. 後來 brings the clue, and 原來 the answer."),
    (
        "p09",
        &[&[0, 1, 2, 3]],
        &["七", "點", "先", "再", "以後", "八"],
        "It starts at 七點 and ends at 八點. 下車以後 comes after the ride.",
    ),
];

#[derive(Clone, Debug)]
pub struct Story {
    pub p: Passage,
    pub clue: &'static Clue,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub tiles: Tiles,
    pub first: Vec<usize>,
    pub english: bool,
}

#[derive(Clone, Debug)]
pub enum Act {
    Tiles(TilesMsg),
    English,
}

impl Story {
    fn nearest(&self, row: &[usize]) -> (&'static [usize], Vec<bool>) {
        let kept = |r: &&'static [usize]| (*r, order::kept(row, r));
        let all = self.clue.1.iter().map(kept);
        all.max_by_key(|(_, k)| k.iter().filter(|k| **k).count()).unwrap_or((&[], vec![]))
    }
    fn first_words(&self, of: &[usize]) -> String {
        of.iter().map(|i| self.p.lines[*i].t[0].w.as_str()).collect::<Vec<_>>().join(" / ")
    }
}

impl Task for Story {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 35,
        slug: "paragraph-ordering",
        title: "Order the sentences",
        how: "The sentences of a short text are mixed up. Drag them into order. With the keyboard, use the arrow keys on a sentence to move it.",
        packs: &["sentences"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "The sentences of a short text are mixed up. Put them in order.";
    const SIGN: &'static str = "text";
    const ROUND: usize = 3;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = env.pack::<SentencePack>("sentences")?.passages;
        let clue = |p: &Passage| CLUES.iter().find(|c| c.0 == p.id && c.1.iter().all(|o| o.len() == p.lines.len()));
        Ok(all.into_iter().filter_map(|p| Some(Story { clue: clue(&p)?, p })).collect())
    }
    fn id(&self) -> &str {
        &self.p.id
    }
    fn letters(&self) -> String {
        self.p.lines.iter().map(|l| text(&l.t)).chain([self.clue.3.to_string()]).collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let mut row: Vec<usize> = (0..self.p.lines.len()).collect();
        while self.nearest(&row).1.iter().filter(|k| **k).count() > row.len() / 2 + 1 || self.clue.1.contains(&row.as_slice()) {
            rng.shuffle(&mut row);
        }
        Item { first: row.clone(), tiles: Tiles::list(row), english: false }
    }
    fn fits(&self, item: &Item) -> bool {
        let all = |of: &[usize]| (0..self.p.lines.len()).all(|i| of.contains(&i)) && of.len() == self.p.lines.len();
        item.tiles.bank.is_empty() && all(&item.tiles.row) && all(&item.first)
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Tiles(m) => item.tiles.update(m, cx),
            Act::English => {
                item.english = !item.english;
                cx.sfx(Sfx::Tap);
            }
        }
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.tiles.row != item.first
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let (right, _) = self.nearest(&item.tiles.row);
        let ok = item.tiles.row == right;
        Answer::new(ok, self.first_words(&item.tiles.row), self.first_words(right)).error(ErrorType::Order).focus("text", "text")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        if told.is_none() {
            let face = |i: usize| {
                let l = &self.p.lines[i];
                let words = span().class("col grow").kid(zh::line(&l.t).plain().view(vx).class("small"));
                let node = words.kid(when(item.english, || span().class("en muted").text(l.en.clone())));
                let name = if item.english { format!("{}. {}", text(&l.t), l.en) } else { text(&l.t) };
                Face { name: name.into(), node, role: None, mark: None }
            };
            return div()
                .class("task")
                .kid(h2("Put the sentences in order").class("ask"))
                .kid(p("Drag a sentence, or tap it, then its new place.").class("muted hint"))
                .kid(item.tiles.list_view(true, face, |m| RoundMsg::Do(Act::Tiles(m))));
        }
        let (right, kept) = self.nearest(&item.tiles.row);
        let rows = right.iter().enumerate().map(|(at, i)| {
            let l = &self.p.lines[*i];
            let was = item.tiles.row.iter().position(|x| x == i).unwrap_or(at);
            let clue = |k: usize| if self.clue.2.contains(&l.t[k].w.as_str()) { "hit" } else { "" };
            div()
                .class("row")
                .class(if kept[was] { "kept" } else { "moved" })
                .kid(zh::line(&l.t).mark(&clue).view(vx))
                .kid(p(l.en.clone()).class("muted"))
                .kid(when(!kept[was], || p(format!("You put this {}", order::nth(was))).class("was")))
        });
        div().class("task results").kid(h2(self.p.title_en.clone()).class("ask")).kid(div().class("text").id("text").kids(rows))
    }
    fn more(&self, item: &Item) -> Vec<Node<Of<Self>>> {
        let label = if item.english { "Hide the English" } else { "Show the English" };
        vec![btn(label).class("btn").id("english").on_click(RoundMsg::Do(Act::English))]
    }
    fn head(&self, item: &Item, right: bool) -> String {
        match self.nearest(&item.tiles.row).1.iter().filter(|k| !**k).count() {
            _ if right => "Right".into(),
            1 => "One sentence was out of place".into(),
            n => format!("{n} sentences were out of place"),
        }
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        self.clue.3.into()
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
