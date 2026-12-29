use ts_kit::packs::{RuleExample, StrokeRule, WritingPack};
use ts_kit::pad::{SIDE, full};
use ts_kit::prelude::*;

pub const SETS: [(&str, [usize; 3]); 4] = [("Basics", [0, 1, 2]), ("Boxes", [3, 4, 5]), ("Middle", [6, 7, 0]), ("Dots", [8, 9, 1])];
const TESTS: usize = 2;
const COMPONENTS: &str = "Write a component from its first stroke to its last, then go on to the next one. So you never learn the order of a whole character, only the order of its components. Only a box waits: start it, fill it, then close it.";
const BY_COMPONENT: [(&str, &str); 3] = [
    ("好", "All of 女 (woman) first, then all of 子 (child)."),
    ("想", "All of 相 (each other), then 心 (heart) under it."),
    ("國", "Start the box, write the inside, close the box."),
];
const AFTER: f64 = 500.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    set: usize,
    chosen: Option<usize>,
    card: Option<usize>,
    given: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    pub player: Player,
    pub strokes: Vec<usize>,
    until: usize,
    ended: Option<f64>,
}

pub struct App {
    pub run: Run,
    pub set: usize,
    pub chosen: usize,
    pub card: Option<usize>,
    pub given: Option<usize>,
    pub shows: Vec<Show>,
    pub now: usize,
    pub rules: Vec<StrokeRule>,
    means: BTreeMap<String, String>,
    glyphs: Glyphs,
}

fn short(en: &str) -> String {
    en.split([';', '(']).next().unwrap_or(en).trim().to_string()
}

#[derive(Clone, Debug)]
pub enum Msg {
    Set(usize),
    Start,
    OnlyMissed,
    Watch(usize),
    On,
    Pick(usize),
    Again,
    Next,
}

impl Show {
    fn new(g: Rc<Glyph>, strokes: Vec<usize>) -> Show {
        let (from, until) = (strokes.first().copied().unwrap_or(0), strokes.last().map_or(0, |s| s + 1));
        let mut player = Player::new(g);
        player.show(from);
        Show { player, strokes, until, ended: None }
    }
    fn from(&self) -> usize {
        self.strokes.first().copied().unwrap_or(0)
    }
    fn play(&mut self, now: f64, still: bool) {
        self.ended = None;
        self.player.show(self.from());
        if still {
            self.finish(now);
        } else {
            self.player.play(now);
        }
    }
    fn finish(&mut self, now: f64) {
        self.player.show(self.until);
        self.ended = Some(now);
    }
    fn tick(&mut self, now: f64) {
        if self.player.playing {
            self.player.tick(now);
            if self.player.done() >= self.until {
                self.finish(now);
            }
        }
    }
    pub fn over(&self) -> bool {
        self.ended.is_some()
    }

    fn picture<M>(&self, whole: bool) -> Node<M> {
        let (g, at) = (&self.player.glyph, full());
        let all = self.strokes.len() == g.count() && g.make.many();
        let blue = |i: usize| if all { g.make.spot(i).component % 2 == 1 } else { self.strokes.contains(&i) };
        let part = |i: usize| if whole || self.over() { 1.0 } else { self.player.part(i) };
        let mut ops = g.all(at, Ink::Grid);
        ops.extend((0..g.count()).filter(|i| part(*i) > 0.0).map(|i| g.part(i, part(i), at, if blue(i) { Ink::Accent } else { Ink::Fg })));
        canvas(SIDE, SIDE, ops).class("order").hidden_from_readers()
    }
}

impl App {
    fn in_set(&self) -> [usize; 3] {
        SETS[self.set.min(SETS.len() - 1)].1
    }
    pub fn read(&self, id: &str) -> Option<(usize, &RuleExample)> {
        let (rule, c) = id.split_once('@')?;
        let at = self.rules.iter().position(|r| r.id == rule)?;
        Some((at, self.rules[at].tests.iter().find(|t| t.c == c)?))
    }
    fn choose(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, cx.env.meta.slug);
        let seen = |set: usize| {
            let ids: Vec<&str> = SETS[set].1.iter().map(|r| self.rules[*r].id.as_str()).collect();
            past.keys().filter(|k| k.split_once('@').is_some_and(|(r, _)| ids[..2].contains(&r))).count()
        };
        self.chosen = (0..SETS.len()).min_by_key(|s| seen(*s)).unwrap_or(0);
    }
    fn draw_tests(&self, cx: &mut Cx<Msg>) -> Vec<String> {
        let past = pick::record_of_items(&cx.store, cx.env.meta.slug);
        let mut out: Vec<String> = vec![];
        for r in self.in_set().map(|r| &self.rules[r]) {
            let mut all: Vec<&RuleExample> = r.tests.iter().filter(|t| self.glyphs.get(&t.c).is_some()).collect();
            cx.rng.shuffle(&mut all);
            all.sort_by_cached_key(|t| past.get(&format!("{}@{}", r.id, t.c)).copied().unwrap_or(0));
            out.extend(all.iter().take(TESTS).map(|t| format!("{}@{}", r.id, t.c)));
        }
        cx.rng.shuffle(&mut out);
        out
    }
    fn example(&self, i: usize) -> Option<(String, &str)> {
        match self.card? {
            0 => BY_COMPONENT.get(i).map(|(c, note)| (c.to_string(), *note)),
            n => self.rules[self.in_set()[n - 1]].examples.get(i).map(|e| (e.c.clone(), e.note.as_str())),
        }
    }
    fn open_card(&mut self, n: usize, cx: &mut Cx<Msg>) {
        self.card = Some(n);
        self.shows = match n {
            0 => BY_COMPONENT
                .iter()
                .filter_map(|(c, _)| self.glyphs.get(c))
                .map(|g| Show::new(g.clone(), (0..g.count()).collect()))
                .collect(),
            n => {
                let of = &self.rules[self.in_set()[n - 1]].examples;
                of.iter().filter_map(|e| Some(Show::new(self.glyphs.get(&e.c)?, e.strokes.clone()))).collect()
            }
        };
        self.now = 0;
        if let Some(s) = self.shows.first_mut() {
            s.play(cx.now, cx.still);
        }
        if cx.still {
            self.shows.iter_mut().for_each(|s| s.finish(cx.now));
        }
        cx.focus("on");
    }
    fn open_question(&mut self) {
        (self.card, self.given, self.now) = (None, None, 0);
        self.shows =
            self.read(self.run.id()).and_then(|(_, t)| Some(Show::new(self.glyphs.get(&t.c)?, t.strokes.clone()))).into_iter().collect();
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 79,
        slug: "stroke-order-rules",
        title: "Stroke order rules",
        how: "First you see a few rules at work. Press a character to watch it again. Then you see characters with some strokes in blue, and you say which rule decides their order.",
        packs: &["writing", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "rule", "prompt", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: WritingPack = cx.env.pack("writing")?;
        let mut app = App {
            run: Run::default(),
            set: 0,
            chosen: 0,
            card: None,
            given: None,
            shows: vec![],
            now: 0,
            rules: pack.rules,
            means: pack.chars.into_iter().map(|e| (e.w, short(&e.en))).collect(),
            glyphs: Glyphs::new(&cx.env)?,
        };
        if app.rules.len() < 10 {
            return Err(Fault::pack("writing", "it doesn't hold the ten rules"));
        }
        let mut kept = false;
        let saved = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok());
        if let Some(s) = saved.filter(|s| s.set < SETS.len() && s.card.is_none_or(|c| c <= 3))
            && s.run.ids.iter().all(|id| app.read(id).is_some())
        {
            (app.run, app.set, app.chosen) = (s.run, s.set, s.chosen.unwrap_or(0).min(SETS.len() - 1));
            kept = s.chosen.is_some();
            app.run.resume(cx.now);
            match (app.run.stage, s.card) {
                (Stage::Ask, Some(card)) => app.open_card(card, cx),
                (Stage::Ask | Stage::Told, _) => {
                    app.open_question();
                    app.given = s.given;
                    if app.run.stage == Stage::Told {
                        app.shows.iter_mut().for_each(|s| s.finish(cx.now));
                    }
                }
                _ => {}
            }
        }
        if !kept && matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.choose(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Set(n) => self.chosen = n.min(SETS.len() - 1),
            Msg::Start => {
                self.set = self.chosen;
                self.run = Run::start(self.draw_tests(cx), cx.now);
                self.given = None;
                self.open_card(0, cx);
            }
            Msg::OnlyMissed => {
                self.run = Run::start(self.run.missed().into_iter().map(String::from).collect(), cx.now);
                self.open_question();
            }
            Msg::Watch(i) => {
                for (k, s) in self.shows.iter_mut().enumerate() {
                    if k == i {
                        s.play(cx.now, cx.still);
                    } else {
                        s.finish(cx.now - AFTER);
                    }
                }
                self.now = i.min(self.shows.len().saturating_sub(1));
            }
            Msg::On => match self.card {
                Some(n) if n < 3 => self.open_card(n + 1, cx),
                _ => {
                    self.open_question();
                    self.run.resume(cx.now);
                }
            },
            Msg::Pick(i) if self.run.stage == Stage::Ask && self.card.is_none() => {
                let Some((rule, c)) = self.read(self.run.id()).map(|(r, t)| (r, t.c.clone())) else { return };
                let right = self.in_set().get(i) == Some(&rule);
                self.given = Some(i);
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, ["opt-0", "opt-1", "opt-2"][i.min(2)]);
                let mut r = Scored::new(self.run.id()).right(right).skill(Skill::Write).ms(ms).word(&c);
                if !right {
                    r = r.error(ErrorType::Order);
                }
                cx.result(r.with("rule", self.rules[rule].id.as_str()));
                self.shows.iter_mut().for_each(|s| s.play(cx.now, cx.still));
                cx.focus("next");
            }
            Msg::Pick(_) => {}
            Msg::Again => self.shows.iter_mut().for_each(|s| s.play(cx.now, cx.still)),
            Msg::Next => {
                if self.run.next(cx, json!({ "set": self.set })) {
                    (self.given, self.card) = (None, None);
                    self.shows.clear();
                    self.choose(cx);
                } else {
                    self.open_question();
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match (self.run.stage, self.card) {
            (Stage::Idle, _) => {
                start("A few rules tell you how any component is written. See them at work, then say which one decides.", Msg::Start)
                    .sign("pen")
                    .kid(self.sets())
                    .view()
            }
            (Stage::Done, _) => {
                let rows = self.run.missed().into_iter().filter_map(|id| self.read(id)).map(|(r, t)| {
                    div()
                        .class("row")
                        .kid(span().class("zh").zh().text(t.c.clone()))
                        .kid(span().class("grow").text(self.rules[r].title.clone()))
                });
                end(&self.run, Msg::Start)
                    .review("Look at these again", rows.collect())
                    .only_missed(Msg::OnlyMissed)
                    .kid(self.sets())
                    .view()
            }
            (_, Some(n)) => self.rule(n),
            (stage, None) => self.question(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, self.card) {
            (Stage::Idle, _) => "idle",
            (Stage::Done, _) => "done",
            (_, Some(_)) => "rule",
            (Stage::Told, _) => "feedback",
            (Stage::Ask, None) => "prompt",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), set: self.set, chosen: Some(self.chosen), card: self.card, given: self.given })
    }

    fn animating(&self) -> bool {
        self.shows.iter().any(|s| s.player.playing) || self.card.is_some() && self.waiting()
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.shows.iter_mut().for_each(|s| s.tick(cx.now));
        if self.card.is_some() && self.waiting() && self.shows[self.now].ended.is_some_and(|t| cx.now - t >= AFTER) {
            self.now += 1;
            self.shows[self.now].play(cx.now, cx.still);
        }
    }
}

impl App {
    fn waiting(&self) -> bool {
        self.shows.get(self.now).is_some_and(Show::over) && self.shows.get(self.now + 1).is_some_and(|s| !s.over())
    }

    fn sets(&self) -> Node<Msg> {
        choice("Which rules", SETS.iter().enumerate().map(|(i, (name, _))| ((*name).into(), self.chosen == i, Msg::Set(i))).collect())
    }

    fn rule(&self, n: usize) -> Node<Msg> {
        let (title, text) = match n {
            0 => ("One component at a time", COMPONENTS),
            n => {
                let r = &self.rules[self.in_set()[n - 1]];
                (r.title.as_str(), r.text.as_str())
            }
        };
        let (rule, more) = text.find(". ").map_or((text, ""), |i| (&text[..=i], &text[i + 2..]));
        let shows = self.shows.iter().enumerate().map(|(i, s)| {
            let c = s.player.glyph.c.clone();
            let en = self.means.get(&c).map_or("", String::as_str);
            button()
                .class("show")
                .id(format!("show-{i}"))
                .aria(format!("Watch {c}, {en}"))
                .attr("aria-pressed", if self.now == i { "true" } else { "false" })
                .kid(s.picture(false))
                .kid(span().class("en").kid(zh::mixed(en)))
                .on_click(Msg::Watch(i))
        });
        let note = self.example(self.now).map(|(_, note)| zh::mixed(note));
        let body = div()
            .class("scene")
            .kid(h2(title.to_string()).class("ask"))
            .kid(p("").class("rule").kid(zh::mixed(rule)))
            .kid(when(!more.is_empty(), || p("").class("more").kid(zh::mixed(more))))
            .kid(div().class("shows").kids(shows))
            .kid(p("").class("note").kid(note.unwrap_or_else(empty)));
        let part = n as f32 / 4.0;
        let strip = div().class("strip").kid(span().class("count").text(format!("Rule {} of 4", n + 1))).kid(
            span().class("bar-time").role("img").aria(format!("{n} of 4 seen")).kid(el("i").style(format!("transform:scaleX({part:.3})"))),
        );
        let label = if n < 3 { "Next rule" } else { "Start the questions" };
        let on = btn(label).class("go").id("on").key("on").hotkey("Enter").on_click(Msg::On);
        screen::scene(strip, body, dock("Press a character to see it again.", vec![on]))
    }

    fn question(&self, _: &Vx, told: bool) -> Node<Msg> {
        let (Some((rule, t)), Some(show)) = (self.read(self.run.id()), self.shows.first()) else { return empty() };
        let set = self.in_set();
        let mut list = options("Rules", Msg::Pick).cols(1).chosen(self.given);
        for r in set {
            list = list.words(self.rules[r].title.clone());
        }
        if told {
            list = list.reveal(&set.iter().position(|r| *r == rule).into_iter().collect::<Vec<_>>());
        }
        let picture =
            div().class("big").role("img").aria(format!("{} with {} strokes in blue", t.c, t.strokes.len())).kid(show.picture(!told));
        let means = p("").class("en").kid(zh::mixed(self.means.get(&t.c).map_or("", String::as_str)));
        let ask = "Which rule decides the order of the blue strokes?";
        let body = div().class("scene").kid(h2(ask).class("ask")).kid(picture).kid(means).kid(div().class("ways").kid(list.view()));
        let foot = if told {
            let right = self.given.and_then(|g| set.get(g)) == Some(&rule);
            verdict(right, if right { "Right" } else { "Not this one" })
                .kid(p("").kid(zh::mixed(&t.note)))
                .button(btn("Play again").class("btn").id("again").hotkey("r").on_click(Msg::Again))
                .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
                .view()
        } else {
            dock("Think of how you write them.", vec![])
        };
        screen::scene(self.run.strip(), body, foot)
    }
}

ts_kit::applet!(App);
