use ts_kit::packs::{ComponentPack, LookAlike, LookAlikeSet};
use ts_kit::pad::Fetched;
use ts_kit::prelude::*;

const ROUND: usize = 10;

pub const LOOK: [(&str, &[usize]); 39] = [
    ("未", &[0, 1]),
    ("末", &[0, 1]),
    ("己", &[2]),
    ("已", &[2]),
    ("巳", &[2]),
    ("買", &[0, 1, 2, 3, 4]),
    ("賣", &[0, 1, 2]),
    ("土", &[0, 2]),
    ("士", &[0, 2]),
    ("人", &[0]),
    ("入", &[1]),
    ("日", &[0, 1, 2, 3]),
    ("曰", &[0, 1, 2, 3]),
    ("大", &[]),
    ("太", &[3]),
    ("犬", &[3]),
    ("午", &[3]),
    ("牛", &[3]),
    ("干", &[0]),
    ("千", &[0]),
    ("問", &[8, 9, 10]),
    ("間", &[8, 9, 10, 11]),
    ("晴", &[0, 1, 2, 3]),
    ("睛", &[0, 1, 2, 3, 4]),
    ("找", &[0, 1, 2]),
    ("我", &[1]),
    ("住", &[0, 1]),
    ("往", &[0, 1, 2]),
    ("處", &[6, 7, 8, 9, 10]),
    ("虎", &[6, 7]),
    ("綠", &[9, 10, 11, 12, 13]),
    ("緣", &[9, 10, 11, 12, 13, 14]),
    ("王", &[]),
    ("玉", &[4]),
    ("主", &[0]),
    ("刀", &[1]),
    ("力", &[1]),
    ("喝", &[0, 1, 2]),
    ("渴", &[0, 1, 2]),
];

fn look(c: &str) -> &'static [usize] {
    LOOK.iter().find(|(of, _)| *of == c).map_or(&[], |(_, s)| s)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub c: String,
    pub of: Vec<String>,
    pub chosen: Option<usize>,
}

impl Item {
    fn new(rng: &mut Rng, set: &LookAlikeSet, c: &str) -> Item {
        let mut of: Vec<String> = set.members.iter().map(|m| m.c.clone()).collect();
        rng.shuffle(&mut of);
        Item { c: c.to_string(), of, chosen: None }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub sets: Vec<LookAlikeSet>,
    pub run: Run,
    pub items: Vec<Item>,
    next: Vec<Item>,
    glyphs: Glyphs,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Pick(usize),
    Strokes(Fetched),
    Next,
}

impl App {
    fn set(&self, c: &str) -> Option<&LookAlikeSet> {
        self.sets.iter().find(|s| s.members.iter().any(|m| m.c == c))
    }
    pub fn member(&self, c: &str) -> Option<&LookAlike> {
        self.sets.iter().flat_map(|s| &s.members).find(|m| m.c == c)
    }
    pub fn item(&self) -> &Item {
        &self.items[self.run.at()]
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let mut sets: Vec<(i32, u64, &LookAlikeSet)> = self
            .sets
            .iter()
            .map(|s| {
                let of = |m: &LookAlike| past.get(&m.c).map_or(0, |n| if *n < 0 { *n } else { 1 + n });
                (s.members.iter().map(of).min().unwrap_or(0), cx.rng.next_u64(), s)
            })
            .collect();
        sets.sort_by_cached_key(|(score, r, _)| (*score, *r));
        let mut next = vec![];
        for (_, _, s) in sets.into_iter().take(ROUND) {
            let mut all: Vec<&LookAlike> = s.members.iter().collect();
            cx.rng.shuffle(&mut all);
            all.sort_by_cached_key(|m| past.get(&m.c).copied().unwrap_or(0));
            next.push(Item::new(&mut cx.rng, s, &all[0].c));
        }
        cx.rng.shuffle(&mut next);
        self.load(cx, &next);
        self.next = next;
    }
    fn load(&self, cx: &mut Cx<Msg>, items: &[Item]) {
        let all: Vec<&str> = items.iter().flat_map(|i| i.of.iter().map(String::as_str)).collect();
        cx.letters(all.concat());
        self.glyphs.gather(all.into_iter(), cx, Msg::Strokes);
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.c.clone()).collect(), cx.now);
        self.items = items;
    }

    fn choose(&mut self, i: usize, cx: &mut Cx<Msg>) {
        let at = self.run.at();
        if self.run.stage != Stage::Ask || i >= self.item().of.len() {
            return;
        }
        self.items[at].chosen = Some(i);
        let item = &self.items[at];
        let (c, chosen) = (item.c.clone(), item.of[i].clone());
        let right = c == chosen;
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
        let r = Scored::new(c.as_str()).right(right).error((!right).then_some(ErrorType::Form)).ms(ms);
        cx.result(r.word(&c).skill(Skill::Recognise).with("chosen", chosen).with("expected", c.as_str()));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 106,
        slug: "look-alike-discriminator",
        title: "Tell look-alikes apart",
        how: "The characters look nearly the same. Choose the one that has the meaning and the sound above. Then see in blue where they differ.",
        packs: &["components", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "choosing", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut sets = cx.env.pack::<ComponentPack>("components")?.lookalikes;
        sets.retain(|s| s.members.len() > 1);
        if sets.is_empty() {
            return Err(Fault::pack("components", "it has no characters that look alike"));
        }
        let mut app = App { sets, run: Run::default(), items: vec![], next: vec![], glyphs: Glyphs::new(&cx.env)? };
        let good = |i: &Item| {
            app.set(&i.c).is_some_and(|s| s.members.len() == i.of.len() && s.members.iter().all(|m| i.of.contains(&m.c)))
                && i.chosen.is_none_or(|c| c < i.of.len())
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(|i| &i.c).eq(&s.run.ids)
            && s.items.is_empty() == (s.run.stage == Stage::Idle)
            && s.items.iter().all(good)
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            app.load(cx, &app.items);
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let missed: Vec<String> = self.run.missed().into_iter().map(String::from).collect();
                let mut items: Vec<Item> = missed.iter().filter_map(|c| Some(Item::new(&mut cx.rng, self.set(c)?, c))).collect();
                cx.rng.shuffle(&mut items);
                self.begin(items, cx);
            }
            Msg::Pick(i) => self.choose(i, cx),
            Msg::Strokes(f) => {
                let _ = self.glyphs.take(f);
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("The characters look nearly the same. Find the one that fits the meaning.", Msg::Start).sign("eye").view(),
            Stage::Done => {
                let row = |c: &str| {
                    let set = self.set(c)?;
                    let faces = set.members.iter().map(|m| span().class("tile still mini").kid(self.face(&m.c, true)));
                    let names = set.members.iter().map(|m| m.en.clone()).collect::<Vec<_>>().join(" / ");
                    Some(div().class("row grow").kids(faces).kid(span().class("grow").kid(zh::mixed(&names))))
                };
                end(&self.run, Msg::Start)
                    .review("Look at these again", self.run.missed().into_iter().filter_map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => self.question(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "choosing",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), items: self.items.clone() })
    }
}

impl App {
    fn face(&self, c: &str, told: bool) -> Node<Msg> {
        self.glyphs.face(c, |_, i| if told && look(c).contains(&i) { Ink::Accent } else { Ink::Fg })
    }

    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let item = self.item();
        let Some(m) = self.member(&item.c) else { return empty() };
        let reading = if vx.ruby.always() == Ruby::Zhuyin { &m.zy } else { &m.py };
        let mut list = options("Which character?", Msg::Pick).cols(item.of.len() as u8).chosen(item.chosen);
        for c in &item.of {
            list = list.add(c.clone(), self.face(c, told));
        }
        if told {
            list = list.reveal(&item.of.iter().position(|c| *c == item.c).into_iter().collect::<Vec<_>>());
        }
        let body = div()
            .class("scene")
            .kid(div().class("cue").kid(h2("Which character is it?").class("ask")).kid(p("").class("means").kid(zh::mixed(&m.en))).kid(
                p(reading.clone()).class("sound").attr("lang", if vx.ruby.always() == Ruby::Zhuyin { "zh-Bopo-TW" } else { "zh-Latn" }),
            ))
            .kid(list.view())
            .kid(when(told, || self.tips()));
        screen::scene(self.run.strip(), body, if told { self.verdict() } else { empty() })
    }

    fn tips(&self) -> Node<Msg> {
        let row = |m: &LookAlike| {
            let text = div().kid(p("").class("name").kid(zh::mixed(&m.en))).kid(p("").kid(zh::mixed(&m.tip)));
            li().kid(span().class("glyph").zh().text(m.c.clone())).kid(text)
        };
        ul().class("tips").aria("How they differ").kids(self.item().of.iter().filter_map(|c| self.member(c)).map(row))
    }

    fn verdict(&self) -> Node<Msg> {
        let right = self.run.told() == Some(Mark::Right);
        let v = verdict(right, if right { "Right" } else { "Not this one" });
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
