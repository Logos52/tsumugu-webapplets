use ts_kit::packs::{Sentence, SentencePack, text};
use ts_kit::prelude::*;

const ROUND: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub mix: Vec<usize>,
    pub tiles: Tiles,
    pub laid: Vec<usize>,
}

impl Item {
    fn new(s: &Sentence, rng: &mut Rng) -> Item {
        let mut mix: Vec<usize> = (0..s.words().len()).collect();
        for _ in 0..20 {
            rng.shuffle(&mut mix);
            if !order::is_right(s, &mix) {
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
        let n = s.words().len();
        let each_once = |v: &[usize]| v.iter().all(|i| *i < n) && v.iter().collect::<BTreeSet<_>>().len() == v.len();
        [&self.mix, &self.tiles.bank].iter().all(|v| v.len() == n && each_once(v))
            && each_once(&self.tiles.row)
            && each_once(&self.laid)
            && [0, n].contains(&self.laid.len())
    }
}

fn suits(s: &Sentence) -> bool {
    s.t.iter().position(Tok::is_punct).is_some_and(|at| at + 1 == s.t.len() && (4..=10).contains(&at))
}

fn has_time_or_place(s: &Sentence) -> bool {
    let first = |of: &[Role]| s.t.iter().position(|t| t.r.is_some_and(|r| of.contains(&r)));
    matches!((first(&[Role::Time, Role::Place]), first(&[Role::Verb])), (Some(at), Some(verb)) if at < verb)
}

fn in_order(s: &Sentence, order: &[usize]) -> Vec<Tok> {
    let words = s.words();
    order.iter().filter_map(|i| words.get(*i).copied()).chain(s.t.last()).cloned().collect()
}

fn record(store: &Store) -> BTreeMap<String, i32> {
    let mut out: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for r in store.log().iter().filter(|r| r.applet == App::META.slug) {
        if let Some(right) = r.correct {
            out.entry(r.item_id.clone()).or_default().push(if right { 1 } else { -2 });
        }
    }
    out.into_iter().map(|(id, v)| (id, v.iter().rev().take(5).sum())).collect()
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
        cx.preload(of.iter().filter_map(|i| env.say(Voice::default(), &self.pack[&i.id])));
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = record(&cx.store);
        let mut all: Vec<&Sentence> = self.pack.values().collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_key(|s| past.get(&s.id).copied().unwrap_or(0));
        let mut others = 0;
        all.retain(|s| {
            others += usize::from(!has_time_or_place(s));
            has_time_or_place(s) || others <= ROUND / 2
        });
        all.truncate(ROUND);
        all.sort_by_key(|s| (s.level, s.words().len()));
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
        if self.run.stage != Stage::Ask || item.tiles.left() > 0 {
            return;
        }
        let s = &self.pack[&item.id];
        item.correct(s);
        let right = order::is_right(s, &item.laid);
        let ms = if right { self.run.judge(cx, Mark::Right, "row") } else { self.run.judge(cx, Mark::Wrong, "yours") };
        let mut r = Scored::new(item.id.as_str())
            .right(right)
            .error((!right).then_some(ErrorType::Order))
            .ms(ms)
            .skill(Skill::Grammar)
            .with("sentence", item.id.as_str())
            .with("chosen", text(&in_order(s, &item.laid)))
            .with("expected", text(&in_order(s, &item.row())));
        if let Some(rule) = order::why(s, &item.laid).and_then(|why| why.rule) {
            r = r.with("rule", rule.label());
        }
        cx.result(r);
        if let Some(clip) = self.clip(&cx.env) {
            cx.play(Play::one(clip).after_the_answer(), |s| matches!(s, Sound::Failed(_)).then_some(Msg::Sound(s)));
        }
    }

    fn also_right(&self, env: &Env) -> Option<Vec<Tok>> {
        let (item, s) = self.now();
        let shown = text(&in_order(s, &item.row()));
        let recorded = (!self.wrong() || self.clip(env).is_some()).then(|| s.t.clone());
        let others = s.orders.iter().filter(|_| !self.wrong()).map(|o| in_order(s, o));
        recorded.into_iter().chain(others).find(|t| text(t) != shown)
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 60,
        slug: "sentence-unjumble",
        title: "Sentence unjumble",
        how: "Read the sentence in English. Press the Chinese words in order, or drag them into the row. To take a word back, press it again.",
        packs: &["sentences"],
        states: &["idle", "ordering", "checked", "done", "error"],
        note: "",
    };
    const CSS: &'static str = CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: SentencePack = cx.env.pack("sentences")?;
        let pack: BTreeMap<String, Sentence> = pack.sentences.into_iter().filter(suits).map(|s| (s.id.clone(), s)).collect();
        if pack.is_empty() {
            return Err(Fault::pack("sentences", "none of its sentences has one clause with 4 to 10 words"));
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
                    let tiles = &mut self.items[self.run.at()].tiles;
                    let left = tiles.left();
                    tiles.update(m, cx);
                    if left > 0 && tiles.left() == 0 {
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
            Stage::Idle => start("You get a sentence in English and its words in Chinese. Put the words in order.", Msg::Start)
                .mark(vx, "理", "ㄌㄧˇ", "put in order")
                .view(),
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
            Stage::Ask => "ordering",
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
        let (item, s) = self.now();
        let body = div()
            .class("scene top")
            .kid(h2(if self.wrong() { "The right order" } else { "Put the words in order" }).class("ask"))
            .kid(p(s.en.clone()).class("meaning"))
            .kid(self.board(vx, told).key(self.run.at().to_string()));
        let dock = if told { self.verdict(vx) } else { check("Check", item.tiles.left() == 0, Msg::Check) };
        screen::scene(self.run.strip(), body, dock)
    }

    fn board(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (item, s) = self.now();
        let words = s.words();
        let before = |r: Role| matches!(r, Role::Time | Role::Place | Role::Manner);
        let explain = self.wrong() && words.iter().any(|t| t.r.is_some_and(before));
        let face = |tile: usize| {
            let t = words[item.mix[tile]];
            let mut f = Face::word(vx, t);
            if let Some(role) = t.r.filter(|r| explain && (*r == Role::Verb || before(*r))) {
                f.name = f.name.replacen(&t.w, &format!("{}, {}", t.w, role.label()), 1).into();
                f.node = span().class("part").kid(f.node).kid(span().class("label").text(role.label()));
                f = f.role(Some(role));
            }
            f
        };
        let Node::El(both) = item.tiles.view(!told, "Press a word or drag it here", face, Msg::Tiles) else { return empty() };
        let mut both = both.kids.into_iter();
        let mut row = both.next().unwrap_or(Node::Empty).class_if(told, "told");
        if self.wrong() {
            row = row.aria("The right order");
        }
        let mark = s.t.last().map_or("", |t| t.w.as_str()).to_string();
        let row = row.kid(span().class("closing").zh().key("closing").attr("data-tile", "closing").text(mark));
        let below = if told { self.lines(vx) } else { both.next().unwrap_or(Node::Empty) };
        div().class("board").attr("data-fly", "").kid(row).kid(below)
    }

    fn lines(&self, vx: &Vx) -> Node<Msg> {
        let (item, s) = self.now();
        let line = |label: &'static str, t: &[Tok]| {
            div().class("said").kid(span().class("muted").text(label)).kid(zh::line(t).view(vx).class("small"))
        };
        div()
            .class("lines")
            .kid(when(self.wrong(), || line("Your order:", &in_order(s, &item.laid)).id("yours")))
            .kid(self.also_right(vx.env).map_or_else(empty, |t| line("Also right:", &t)))
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let (item, s) = self.now();
        let mut v = verdict(!self.wrong(), if self.wrong() { "Wrong order" } else { "Right" });
        if self.wrong() {
            v = v.kid(match order::why(s, &item.laid) {
                Some(why) => el("p").kid(zh::mixed(&why.text)),
                None => p("Compare it with the right order."),
            });
        }
        v.kid(self.speaker.problem())
            .button(self.speaker.small("Play the sentence", self.clip(vx.env).map(|_| Msg::Play)).id("play").key("play").hotkey("p"))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

const CSS: &str = "
.scene.top { padding-top: 24px; }
.meaning { max-width: 32ch; font-size: 22px; line-height: 1.3; text-wrap: balance; }
.board { --word: 27px; --high: 52px; --side: 13px; display: grid; grid-auto-rows: 1fr; gap: 14px; width: 100%; }
.board:has(> .told) { grid-auto-rows: auto; }
.board .tile { z-index: 2; min-width: var(--high); min-height: var(--high); padding-inline: var(--side); font-size: var(--word); }
.board .rail {
  position: relative; gap: 18px 10px; min-height: calc(var(--high) + 39px); padding: 16px 40px 20px 12px; border-radius: 8px;
}
.board .rail:not(:has(.tile, .hole)) { align-content: center; }
.board .rail:not(:has(.tile, .hole))::after { content: attr(data-hint); margin: auto; color: var(--muted); }
.board .closing {
  position: absolute; right: 7px; bottom: 20px; display: grid; place-items: center; width: 27px; height: var(--high); font-size: 27px;
}
.board .told > .closing { position: static; align-self: flex-end; margin: 0 -40px 0 -6px; }
.board .label {
  position: absolute; left: 50%; bottom: -13px; padding: 0 6px 1px; border: 1.5px solid; border-radius: 5px; background: var(--paper);
  font-weight: 700; transform: translateX(-50%); animation: named .2s .3s both;
}
@keyframes named { from { opacity: 0; } }
.part { display: contents; }
.lines { display: grid; gap: 6px; padding-inline: 12px; text-align: start; }
.said { display: flex; flex-wrap: wrap; align-items: center; gap: 0 12px; }
.dock > .say { flex-basis: 130px; }
.dock.ok > .say { flex-basis: 60px; }
.dock .zh { white-space: nowrap; }
@container applet (min-width: 640px) {
  .scene.top { padding-top: 40px; }
  .meaning { font-size: 24px; }
  .board { --word: 32px; --high: 62px; --side: 16px; }
}
@container applet (max-width: 430px) {
  .meaning { font-size: 20px; }
  .board { --word: 24px; --high: 46px; --side: 9px; }
}
@container applet (max-width: 340px) {
  .board { --word: 22px; --high: 44px; --side: 7px; }
}
";

ts_kit::applet!(App);
