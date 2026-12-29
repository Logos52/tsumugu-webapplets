use ts_kit::packs::{Sentence, SentencePack, text};
use ts_kit::prelude::*;

const ROUND: usize = 8;

const WORDS: std::ops::RangeInclusive<usize> = 4..=8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub mix: Vec<usize>,
    pub tiles: Tiles,
    pub laid: Vec<usize>,
}

impl Item {
    fn new(s: &Sentence, rng: &mut Rng) -> Item {
        let mut mix: Vec<usize> = (0..all_words(s).len()).collect();
        for _ in 0..20 {
            rng.shuffle(&mut mix);
            if !order::is_right(s, &mix.iter().copied().filter(|i| *i < needed(s)).collect::<Vec<_>>()) {
                break;
            }
        }
        Item { id: s.id.clone(), tiles: Tiles::bank((0..mix.len()).collect()), mix, laid: vec![] }
    }

    pub fn row(&self) -> Vec<usize> {
        self.tiles.row.iter().map(|tile| self.mix[*tile]).collect()
    }

    fn correct(&mut self, s: &Sentence) {
        self.laid = self.row();
        let tile = |word: usize| self.mix.iter().position(|m| *m == word);
        self.tiles.row = order::nearest(s, &self.laid).into_iter().filter_map(tile).collect();
    }

    fn fits(&self, s: &Sentence) -> bool {
        let n = all_words(s).len();
        let each_once = |v: &[usize]| v.iter().all(|i| *i < n) && v.iter().collect::<BTreeSet<_>>().len() == v.len();
        [&self.mix, &self.tiles.bank].iter().all(|v| v.len() == n && each_once(v))
            && each_once(&self.tiles.row)
            && each_once(&self.laid)
            && [0, needed(s)].contains(&self.laid.len())
    }
}

fn suits(s: &Sentence) -> bool {
    s.t.iter().position(Tok::is_punct).is_some_and(|at| at + 1 == s.t.len() && WORDS.contains(&at)) && !s.extra.is_empty()
}

pub fn needed(s: &Sentence) -> usize {
    s.words().len()
}

pub fn all_words(s: &Sentence) -> Vec<Tok> {
    s.words().into_iter().cloned().chain(s.extra.iter().map(|w| Tok::new(w.as_str()))).collect()
}

fn row_of(s: &Sentence, laid: &[usize]) -> Vec<Tok> {
    let words = all_words(s);
    laid.iter().filter_map(|i| words.get(*i).cloned()).chain(s.t.last().cloned()).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Swapped {
    pub missing: Vec<String>,
    pub extra: Vec<String>,
}

pub fn swapped(s: &Sentence, laid: &[usize]) -> Swapped {
    let words = all_words(s);
    let mut missing: Vec<String> = s.words().iter().map(|t| t.w.clone()).collect();
    let mut extra = vec![];
    for w in laid.iter().filter_map(|i| words.get(*i)) {
        match missing.iter().position(|m| *m == w.w) {
            Some(at) => drop(missing.remove(at)),
            None => extra.push(w.w.clone()),
        }
    }
    Swapped { missing, extra }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub pack: BTreeMap<String, Sentence>,
    pub run: Run,
    pub items: Vec<Item>,
    next: Vec<Item>,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Tiles(TilesMsg),
    Check,
    Play,
    Sound(Sound),
    Next,
    OnlyMissed,
}

impl App {
    pub fn now(&self) -> (&Item, &Sentence) {
        let item = &self.items[self.run.at()];
        (item, &self.pack[&item.id])
    }
    fn wrong(&self) -> bool {
        self.run.told() == Some(Mark::Wrong)
    }
    fn clip(&self, env: &Env) -> Option<Clip> {
        env.say(Voice::default(), self.now().1)
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &[Item]) {
        let env = cx.env.clone();
        cx.letters(of.iter().flat_map(|i| all_words(&self.pack[&i.id])).map(|t| t.w).collect::<String>());
        cx.preload(of.iter().filter_map(|i| env.say(Voice::default(), &self.pack[&i.id])));
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let mut all: Vec<&Sentence> = self.pack.values().collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|s| match past.get(&s.id) {
            Some(n) if *n < 0 => (*n, 0),
            None => (0, s.level),
            Some(n) => (1 + *n, 0),
        });
        all.truncate(ROUND);
        all.sort_by_cached_key(|s| (s.level, needed(s)));
        self.next = all.into_iter().map(|s| Item::new(s, &mut cx.rng)).collect();
        self.load(cx, &self.next);
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.id.clone()).collect(), cx.now);
        self.items = items;
        self.speaker.reset();
    }

    fn check(&mut self, cx: &mut Cx<Msg>) {
        let item = &mut self.items[self.run.at()];
        let s = &self.pack[&item.id];
        if self.run.stage != Stage::Ask || item.tiles.row.len() != needed(s) {
            return;
        }
        item.correct(s);
        let right = order::is_right(s, &item.laid);
        let ms = if right { self.run.judge(cx, Mark::Right, "row") } else { self.run.judge(cx, Mark::Wrong, "yours") };
        let words = swapped(s, &item.laid);
        let error = if words.extra.is_empty() { ErrorType::Order } else { ErrorType::Form };
        let mut r = Scored::new(item.id.as_str())
            .right(right)
            .error((!right).then_some(error))
            .ms(ms)
            .skill(Skill::Produce)
            .with("sentence", item.id.as_str())
            .with("chosen", text(&row_of(s, &item.laid)))
            .with("expected", text(&row_of(s, &item.row())));
        if !words.extra.is_empty() {
            r = r.with("missing", json!(words.missing)).with("extra", json!(words.extra));
        }
        cx.result(r);
        if let Some(clip) = self.clip(&cx.env) {
            self.speaker.play(cx, Play::one(clip).after_the_answer(), Msg::Sound);
        }
    }

    fn also_right(&self, env: &Env) -> Option<Vec<Tok>> {
        let (item, s) = self.now();
        let shown = text(&row_of(s, &item.row()));
        let recorded = (!self.wrong() || self.clip(env).is_some()).then(|| s.t.clone());
        let others = s.orders.iter().filter(|_| !self.wrong()).map(|o| row_of(s, o));
        recorded.into_iter().chain(others).find(|t| text(t) != shown)
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 41,
        slug: "word-bank-sentence",
        title: "Build a sentence",
        how: "Read the sentence in English. Press the Chinese words that you need, in order, or drag them into the row. Some words are not needed. To take a word back, press it again.",
        packs: &["sentences"],
        states: &["idle", "building", "checked", "done", "error"],
        keys: &[Keys::Tiles],
        note: "",
    };
    const CSS: &'static str = order::CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: SentencePack = cx.env.pack("sentences")?;
        let pack: BTreeMap<String, Sentence> = pack.sentences.into_iter().filter(suits).map(|s| (s.id.clone(), s)).collect();
        if pack.is_empty() {
            return Err(Fault::pack("sentences", "none of its sentences has one clause with 4 to 8 words, and words that do not belong"));
        }
        let mut app = App { pack, run: Run::default(), items: vec![], next: vec![], speaker: Speaker::default() };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(|i| &i.id).eq(&s.run.ids)
            && s.items.is_empty() == (s.run.stage == Stage::Idle)
            && s.items.iter().all(|i| app.pack.get(&i.id).is_some_and(|of| i.fits(of)))
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
        }
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => app.load(cx, &app.items[app.run.at()..]),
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
                let missed: BTreeSet<&str> = self.run.missed().into_iter().collect();
                let again = self.items.iter().filter(|i| missed.contains(i.id.as_str()));
                let items = again.map(|i| Item::new(&self.pack[&i.id], &mut cx.rng)).collect();
                self.begin(items, cx);
            }
            Msg::Tiles(m) => {
                if self.run.stage == Stage::Ask {
                    let at = self.run.at();
                    let before = self.items[at].tiles.row.len();
                    self.items[at].tiles.update(m, cx);
                    let (item, s) = self.now();
                    if item.tiles.row.len() != before && item.tiles.row.len() == needed(s) {
                        cx.focus("check");
                    }
                }
            }
            Msg::Check => self.check(cx),
            Msg::Play => {
                if let Some(clip) = self.clip(&cx.env) {
                    self.speaker.play(cx, Play::one(clip), Msg::Sound);
                }
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                self.speaker.stop(cx);
                self.speaker.reset();
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                start("You get a sentence in English. Build it in Chinese from a set of words. Three of them are not needed.", Msg::Start)
                    .sign("chat")
                    .view()
            }
            Stage::Done => {
                let row = |id: &str| {
                    let s = &self.pack[id];
                    div().kid(zh::line(&s.t).view(vx).class("small")).kid(p(s.en.clone()).class("muted"))
                };
                end(&self.run, Msg::Start)
                    .review("Look at these again", self.run.missed().into_iter().map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => self.exercise(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "building",
            Stage::Told => "checked",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), items: self.items.clone() })
    }
}

impl App {
    fn exercise(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let s = self.now().1;
        let body = div()
            .class("scene top")
            .kid(h2(if self.wrong() { "The right sentence" } else { "Say this in Chinese" }).class("ask"))
            .kid(p(s.en.clone()).class("meaning"))
            .kid(self.board(vx, told).key(self.run.at().to_string()));
        screen::scene(self.run.strip(), body, if told { self.verdict(vx) } else { self.count() })
    }

    fn count(&self) -> Node<Msg> {
        let (item, s) = self.now();
        let (have, need) = (item.tiles.row.len(), needed(s));
        let note = match have.saturating_sub(need) {
            0 => format!("{have} of {need} words"),
            1 => "One word too many. Press a word to take it out.".to_string(),
            more => format!("{more} words too many. Press a word to take it out."),
        };
        let check = btn("Check").class("go").id("check").key("go").hotkey("Enter").disabled(have != need).on_click(Msg::Check);
        dock(note, vec![check])
    }

    fn board(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (item, s) = self.now();
        let words = all_words(s);
        let laid = |w: &str| item.laid.iter().filter(|i| words[**i].w == w).count();
        let face = |tile: usize| {
            let t = &words[item.mix[tile]];
            Face::word(vx, t).mark((self.wrong() && laid(&t.w) == 0).then_some(true))
        };
        let mut row = item.tiles.row_view(!told, "Press a word or drag it here", face, Msg::Tiles).class_if(told, "told");
        if self.wrong() {
            row = row.aria("The right sentence");
        }
        let mark = s.t.last().map_or("", |t| t.w.as_str()).to_string();
        let row = row.kid(span().class("closing").zh().key("closing").attr("data-tile", "closing").text(mark));
        let below = if told { self.lines(vx) } else { item.tiles.bank_view(true, face, Msg::Tiles) };
        div().class("board").attr("data-fly", "").kid(row).kid(below)
    }

    fn lines(&self, vx: &Vx) -> Node<Msg> {
        let (item, s) = self.now();
        let line = |label: &'static str, t: &[Tok]| {
            div().class("said").kid(span().class("muted").text(label)).kid(zh::line(t).view(vx).class("small"))
        };
        div()
            .class("lines")
            .kid(when(self.wrong(), || line("Your sentence:", &row_of(s, &item.laid)).id("yours")))
            .kid(self.also_right(vx.env).map_or_else(empty, |t| line("Also right:", &t)))
    }

    fn why(&self, vx: &Vx) -> String {
        let (item, s) = self.now();
        let words = swapped(s, &item.laid);
        if words.extra.is_empty() {
            return order::why(s, &item.laid).map_or("Compare it with the right sentence.".into(), |why| why.text);
        }
        let named = |of: &[String]| {
            let one = |w: &String| match vx.env.gloss(&Tok::new(w.as_str())) {
                en if en.is_empty() => w.clone(),
                en => format!("{w} ({en})"),
            };
            of.iter().map(one).collect::<Vec<_>>().join(", ")
        };
        format!("Not needed: {}. Missing: {}.", named(&words.extra), named(&words.missing))
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let wrong = self.wrong();
        let head = match (wrong, swapped(self.now().1, &self.now().0.laid).extra.len()) {
            (false, _) => "Right".to_string(),
            (true, 0) => "Wrong order".to_string(),
            (true, 1) => "One word to change".to_string(),
            (true, n) => format!("{n} words to change"),
        };
        verdict(!wrong, head)
            .kid(when(wrong, || el("p").kid(zh::mixed(&self.why(vx)))))
            .kid(self.speaker.problem())
            .button(self.speaker.small("Play the sentence", self.clip(vx.env).map(|_| Msg::Play)).id("play").hotkey("p"))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
