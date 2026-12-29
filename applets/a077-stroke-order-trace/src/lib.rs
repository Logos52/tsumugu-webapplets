use ts_kit::component::Fit;
use ts_kit::ink::grid::GridKind;
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::packs::{LexEntry, RegionNote, WritingPack};
use ts_kit::pad::{Did, Fetched, SIDE, Step, Written, full, grid};
use ts_kit::prelude::*;

const ROUND: usize = 5;
const LEAD: f64 = 400.0;
const FLY: f64 = 380.0;
const JOIN: f64 = 900.0;

const CSS: &str = "
.work { gap: 10px; }
.work > .about { display: grid; grid-template-columns: auto auto; justify-content: center; align-items: center; gap: 2px 14px; text-align: start; }
.work .prompt { display: contents; }
.work .prompt > .cells { grid-area: 1 / 1 / span 2; }
.work .ask { grid-area: 1 / 2; align-self: end; }
.work .prompt > .en { align-self: start; max-width: 24ch; }
.work small { display: block; }
.work .sum { grid-column: 1 / -1; justify-self: center; margin-top: 6px; }
.work > .sheet { display: flex; flex-direction: column; align-items: center; gap: 6px; width: 100%; }
.work .pad { width: min(100%, 440px, max(44svh, 100svh - 424px)); }
.speed { flex: 1 1 160px; max-width: 220px; margin-inline-end: auto; }
.speed > button { flex: 4 1 0; padding-inline: 4px; }
.speed > button:nth-child(2) { flex-grow: 5; }
.work ~ .dock > .say { flex-basis: 140px; }
.work ~ .dock > .say:has(b) { flex-basis: 190px; }
.start .note + .note { margin-top: 8px; }
@container applet (min-width: 640px) {
  .work { --pad: min(440px, 58svh, 100cqw - 276px); display: grid; grid-template-columns: minmax(0, 1fr) max(var(--pad), 320px); gap: 0 32px; align-items: start; align-content: start; }
  .work > .about { grid-template-columns: minmax(0, 1fr); align-content: center; justify-items: center; row-gap: 14px; min-height: var(--pad); text-align: center; }
  .work .prompt > .cells, .work .ask { grid-area: auto; }
  .work .sum { margin-top: 10px; }
  .work .prompt > .cells { --cell: 96px; }
  .work .prompt > .en { text-align: center; }
  .work .pad { width: var(--pad); }
  .speed { margin-inline: auto 0; }
}
";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Deck {
    Mine,
    #[default]
    Words,
    Taiwan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl Speed {
    fn rate(self) -> f32 {
        match self {
            Speed::Slow => 0.5,
            Speed::Normal => 1.0,
            Speed::Fast => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    pub mistakes: u32,
    pub clean: usize,
    pub strokes: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trace {
    pub todo: Vec<usize>,
    pub at: usize,
    pub slips: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    steps: Vec<Step>,
}

impl Trace {
    fn of(g: &Glyph, known: &BTreeSet<String>) -> Trace {
        let (m, mut seen) = (&g.make, BTreeSet::new());
        let new = |i: &usize| m.components[*i].strokes.len() > 1 && !known.contains(&m.id(*i)) && seen.insert(m.id(*i));
        let todo = if m.many() { (0..m.components.len()).filter(new).collect() } else { vec![] };
        Trace { todo, at: 0, slips: vec![0; m.components.len()], steps: vec![] }
    }
    fn fits(&self, g: &Glyph) -> bool {
        self.slips.len() == g.make.components.len() && self.at <= self.todo.len() && self.todo.iter().all(|i| *i < self.slips.len())
    }

    pub fn alone(&self) -> Option<usize> {
        self.todo.get(self.at).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Joining {
    since: f64,
    component: usize,
    fit: Fit,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    deck: Option<Deck>,
    speed: Speed,
    run: Run,
    items: Vec<Target>,
    tally: Vec<Tally>,
    watching: bool,
    said: Option<String>,
    written: Written,
    trace: Option<Trace>,
    known: BTreeSet<String>,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Target>,
    pub next: Vec<Target>,
    aside: Option<(Deck, Vec<Target>)>,
    pub deck: Deck,
    chosen: bool,
    pub speed: Speed,
    pub tally: Vec<Tally>,
    pub watching: bool,
    pub player: Option<Player>,
    pub whole: Option<Rc<Glyph>>,
    pub trace: Option<Trace>,
    pub known: BTreeSet<String>,
    joining: Option<Joining>,
    pub quiz: Option<Quiz>,
    pub said: Option<String>,
    pub region: Vec<RegionNote>,
    moe: String,
    chars: BTreeMap<String, LexEntry>,
    mine: Vec<Word>,
    glyphs: Glyphs,
    own: bool,
    leniency: f32,
    lead: f64,
    written: Written,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Deck(Deck),
    Start,
    OnlyMissed,
    Strokes(Fetched),
    Player(PlayerMsg),
    Speed(Speed),
    Trace,
    Watch,
    Pad(PadMsg),
    DrawIt,
    Next,
}

fn count(n: u32, one: &str) -> String {
    match n {
        0 => format!("No {one}s"),
        1 => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

fn list(of: &[String]) -> String {
    match of {
        [] => String::new(),
        [one] => one.clone(),
        [more @ .., last] => format!("{} and {last}", more.join(", ")),
    }
}

fn same_reading(here: &Syl, own: &LexEntry) -> bool {
    let own = parse_zhuyin(&own.zy).unwrap_or_default();
    own.first().is_some_and(|o| o.base == here.base && o.tone == here.tone)
}

fn by_component(g: &Glyph, t: &Trace) -> Vec<Value> {
    let of = g.make.components.iter().zip(&t.slips);
    of.map(|(c, slips)| json!({ "c": c.name, "strokes": c.strokes.len(), "mistakes": slips })).collect()
}

fn han_before(t: &Target) -> usize {
    t.word.chars().take(t.place).filter(|c| is_han(*c)).count()
}

impl App {
    pub fn item(&self) -> &Target {
        &self.items[self.run.at()]
    }
    fn pool(&self, env: &Env) -> Vec<Target> {
        match self.deck {
            Deck::Mine => self.glyphs.of(&self.mine, env.online()),
            Deck::Words => self.glyphs.practice(env),
            Deck::Taiwan => self.region.iter().map(|r| Target { c: r.c.clone(), word: r.c.clone(), place: 0 }).collect(),
        }
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let mut all = self.pool(&env);
        if self.deck != Deck::Taiwan {
            cx.rng.shuffle(&mut all);
        }
        if self.deck == Deck::Words {
            all.sort_by_cached_key(|t| env.word(&t.word).map_or(9, |w| w.level));
        }
        all.sort_by_cached_key(|t| past.get(&t.c).copied().unwrap_or(0));
        all.truncate(ROUND);
        self.glyphs.gather(all.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
        cx.letters(all.iter().map(|t| t.word.as_str()).collect::<String>());
        self.next = all;
    }
    fn begin(&mut self, mut items: Vec<Target>, cx: &mut Cx<Msg>) {
        items.sort_by_cached_key(|t| self.glyphs.get(&t.c).map_or(usize::MAX, |g| g.count()));
        self.run = Run::start(items.iter().map(Target::id).collect(), cx.now);
        self.items = items;
        self.tally.clear();
        self.open(cx);
    }
    fn open(&mut self, cx: &mut Cx<Msg>) {
        (self.quiz, self.player, self.said, self.written) = (None, None, None, Written::default());
        (self.whole, self.trace, self.joining) = (None, None, None);
        self.watching = true;
        self.find(cx);
    }
    fn find(&mut self, cx: &mut Cx<Msg>) {
        let c = self.item().c.clone();
        if let Some(g) = self.glyphs.want(&c, cx, Msg::Strokes) {
            self.show(g, cx);
        }
    }
    fn show(&mut self, g: Rc<Glyph>, cx: &mut Cx<Msg>) {
        if self.trace.as_ref().is_none_or(|t| !t.fits(&g)) {
            self.trace = Some(Trace::of(&g, &self.known));
        }
        self.whole = Some(g);
        self.set_up();
        if self.watching {
            self.watch(cx);
        }
    }
    pub fn alone(&self) -> Option<usize> {
        self.trace.as_ref().and_then(Trace::alone)
    }
    fn set_up(&mut self) {
        let Some(whole) = self.whole.clone() else { return };
        let g = self.alone().and_then(|k| whole.piece(k)).map_or(whole, |(g, _)| g);
        let before = self.quiz.take();
        let earlier = self.trace.as_ref().filter(|t| t.alone().is_none()).map_or(vec![], |t| t.steps.clone());
        let mut q = Quiz::new(g, self.leniency).help_after(1).after(earlier).resume(std::mem::take(&mut self.written));
        if let Some(before) = before {
            q.keep_pen(&before);
        }
        self.quiz = Some(q);
    }
    fn untouched(&self) -> bool {
        self.trace.as_ref().is_none_or(|t| t.at == 0) && self.quiz.as_ref().is_none_or(|q| q.written() == Written::default())
    }
    fn watch(&mut self, cx: &mut Cx<Msg>) {
        self.watching = true;
        self.said = None;
        self.lead = cx.now + LEAD;
        self.joining = None;
        let g = if self.untouched() { self.whole.clone() } else { self.quiz.as_ref().map(|q| q.glyph.clone()) };
        self.player = g.map(|g| {
            let mut p = Player::new(g);
            p.speed = self.speed.rate();
            if !cx.still {
                p.play(cx.now);
            }
            p
        });
    }
    fn wrote(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        let (Some(whole), Some(trace)) = (&self.whole, &mut self.trace) else { return };
        if let Some(k) = trace.alone() {
            trace.slips[k] += q.mistakes();
            trace.steps.extend(q.steps.iter().filter(|s| **s != Step::default()).cloned());
            trace.at += 1;
            let fit = whole.piece(k).map_or(Fit::PLACE, |p| p.1);
            self.joining = Some(Joining { since: cx.now, component: k, fit });
            cx.sfx(Sfx::Tick);
            cx.announce(match self.alone() {
                Some(k) => format!("Written. Now component {}", k + 1),
                None => "Written. Now the whole character".into(),
            });
            self.set_up();
            return;
        }
        let m = &whole.make;
        for i in 0..m.components.len() {
            let slips: usize = m.components[i].strokes.iter().map(|s| q.steps[*s].wrong.len()).sum();
            if slips < 2 {
                self.known.insert(m.id(i));
            } else {
                self.known.remove(&m.id(i));
            }
            trace.slips[i] += slips as u32;
        }
        let mistakes = q.mistakes();
        let mark = if mistakes == 0 { Mark::Right } else { Mark::Half };
        let ms = self.run.judge(cx, mark, "sheet");
        let t = &self.items[self.run.at()];
        self.tally.push(Tally { mistakes, clean: q.clean(), strokes: q.glyph.count() });
        let r = q.report(Scored::new(self.run.id())).skill(Skill::Trace).ms(ms).word(&t.c);
        let r = if m.many() { r.with("components", json!(by_component(whole, trace))) } else { r };
        let r = if t.word == t.c { r } else { r.with("in", t.word.as_str()) };
        cx.result(r.with("mode", json!(self.deck)));
        cx.focus("next");
    }
    fn mistakes(&self) -> u32 {
        self.tally.iter().map(|t| t.mistakes).sum()
    }
    fn waiting(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.playing && p.place() <= 0.0)
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 77,
        slug: "stroke-order-trace",
        title: "Stroke order",
        how: "Watch how the character is written, then press Trace it. Trace each component by itself first, then put the character together from them. After a wrong stroke you see the right one and try again.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts", "writing"],
        states: &["idle", "animating", "tracing", "stroke-wrong", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = CSS;

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let env = cx.env.clone();
        let glyphs = Glyphs::new(&env)?;
        let pack = env.pack::<WritingPack>("writing")?;
        let region: Vec<RegionNote> = pack.region.into_iter().filter(|r| glyphs.has(&r.c)).collect();
        let chars: BTreeMap<String, LexEntry> = pack.chars.into_iter().map(|e| (e.w.clone(), e)).collect();
        if region.is_empty() || region.iter().any(|r| !chars.contains_key(&r.c)) {
            return Err(Fault::pack("writing", "a character that differs in Taiwan has no strokes or no reading"));
        }
        let learning = env.option("learning", Vec::<VocabItem>::new());
        let bare = |it: &VocabItem| Word { id: it.id.clone(), w: it.hanzi.clone(), en: it.gloss.clone(), ..Word::default() };
        let mine: Vec<Word> = learning.iter().map(|it| env.fill(it).unwrap_or_else(|| bare(it))).collect();
        let mine = if !env.page.is_empty() || glyphs.of(&mine, env.online()).is_empty() { vec![] } else { mine };
        let s = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()).unwrap_or_default();
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            aside: None,
            deck: s.deck.unwrap_or(if mine.is_empty() { Deck::Words } else { Deck::Mine }),
            chosen: s.deck.is_some(),
            speed: s.speed,
            tally: vec![],
            watching: false,
            player: None,
            whole: None,
            trace: None,
            known: s.known,
            joining: None,
            quiz: None,
            said: None,
            region,
            moe: pack.moe_url,
            chars,
            mine,
            own: !glyphs.practice(&env).is_empty(),
            glyphs,
            leniency: env.option("leniency", 1.0),
            lead: 0.0,
            written: Written::default(),
        };
        if app.deck == Deck::Mine && app.mine.is_empty() || !env.page.is_empty() {
            app.deck = Deck::Words;
        }
        if app.deck == Deck::Words && !app.own {
            app.deck = Deck::Taiwan;
        }
        let known = |t: &Target| app.glyphs.exists(&t.c) && (app.word(&env, &t.word).is_some() || app.chars.contains_key(&t.word));
        if s.items.len() == s.run.ids.len() && s.tally.len() == s.run.marks.len() && s.items.iter().all(known) {
            (app.run, app.items, app.tally) = (s.run, s.items, s.tally);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                (app.watching, app.written, app.trace) = (s.watching, s.written, s.trace);
                app.find(cx);
                app.said = s.said;
                app.glyphs.gather(app.items.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
            }
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Deck(d) => {
                self.chosen = true;
                if d != self.deck {
                    let was = (std::mem::replace(&mut self.deck, d), std::mem::take(&mut self.next));
                    match self.aside.replace(was) {
                        Some((of, next)) if of == d && !next.is_empty() => self.next = next,
                        _ => self.prepare(cx),
                    }
                }
            }
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let missed: Vec<String> = self.run.missed().into_iter().map(String::from).collect();
                let items = self.items.iter().filter(|t| missed.contains(&t.id())).cloned().collect();
                self.begin(items, cx);
            }
            Msg::Strokes(f) => {
                let open = matches!(self.run.stage, Stage::Ask | Stage::Told);
                let here = open && self.items.get(self.run.at()).is_some_and(|t| t.c == f.c);
                match self.glyphs.take(f) {
                    Ok(g) if here && self.quiz.is_none() => self.show(g, cx),
                    Ok(_) => {}
                    Err(e) if here => cx.fail(e),
                    Err(_) => {}
                }
            }
            Msg::Player(m) => {
                if let Some(p) = &mut self.player {
                    p.update(m, cx.now);
                }
            }
            Msg::Speed(s) => {
                self.speed = s;
                if let Some(p) = &mut self.player {
                    p.speed = s.rate();
                }
            }
            Msg::Trace => {
                self.watching = false;
                self.player = None;
            }
            Msg::Watch => self.watch(cx),
            Msg::Pad(m) => {
                if matches!(m, PadMsg::Down(..) | PadMsg::Key(_)) {
                    self.joining = None;
                }
                if let Some(did) = self.quiz.as_mut().and_then(|q| q.update(m, cx)) {
                    self.wrote(did, cx);
                }
            }
            Msg::DrawIt => {
                if let Some(did) = self.quiz.as_mut().and_then(|q| q.draw_it(cx)) {
                    self.wrote(did, cx);
                }
            }
            Msg::Next => {
                if self.run.next(cx, json!({ "mistakes": self.mistakes(), "mode": self.deck })) {
                    (self.quiz, self.player, self.written) = (None, None, Written::default());
                    (self.whole, self.trace) = (None, None);
                    self.prepare(cx);
                } else {
                    self.open(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Learn how each component is written. Then put the character together.", Msg::Start)
                .sign("pencil")
                .kid(self.decks(vx.env))
                .kid(self.about(vx.env))
                .view(),
            Stage::Done => self.result(vx),
            stage => self.work(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Told => "complete",
            Stage::Done => "done",
            Stage::Ask if self.watching => "animating",
            Stage::Ask if self.said.is_some() => "stroke-wrong",
            Stage::Ask => "tracing",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            deck: self.chosen.then_some(self.deck),
            speed: self.speed,
            run: self.run.clone(),
            items: self.items.clone(),
            tally: self.tally.clone(),
            watching: self.watching,
            said: self.said.clone(),
            written: self.quiz.as_ref().map_or_else(|| self.written.clone(), Quiz::written),
            trace: self.trace.clone(),
            known: self.known.clone(),
        })
    }

    fn animating(&self) -> bool {
        self.joining.is_some() || self.quiz.as_ref().is_some_and(Quiz::animating) || self.player.as_ref().is_some_and(|p| p.playing)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
        self.joining = self.joining.filter(|j| cx.now - j.since < JOIN);
        if let Some(p) = &mut self.player {
            if p.playing && cx.now < self.lead {
                p.play(cx.now);
            } else {
                p.tick(cx.now);
            }
        }
    }
}

impl App {
    fn word<'a>(&'a self, env: &'a Env, w: &str) -> Option<&'a Word> {
        self.mine.iter().find(|x| x.w == w).or_else(|| env.word(w))
    }

    fn decks(&self, env: &Env) -> Node<Msg> {
        let mine = (!self.mine.is_empty()).then_some(("My words", Deck::Mine));
        let given = if env.config.vocab.is_some() { "Your own words" } else { "Words of a lesson" };
        let words = self.own.then_some((given, Deck::Words));
        let of: Vec<_> = mine.into_iter().chain(words).chain([("Different in Taiwan", Deck::Taiwan)]).collect();
        let decks = when(of.len() > 1 && env.page.is_empty(), || {
            choice("Characters", of.into_iter().map(|(name, d)| (name.into(), self.deck == d, Msg::Deck(d))).collect())
        });
        div().class("col").kid(decks).kid(when(self.deck == Deck::Words, || book::chooser(env, Msg::From)))
    }

    fn about(&self, env: &Env) -> Node<Msg> {
        let deck = match self.deck {
            Deck::Mine => "The characters of the words that you marked as learning.".to_string(),
            Deck::Words if env.from != EVERYDAY || !env.page.is_empty() => "The characters of this lesson’s words.".to_string(),
            Deck::Words if env.config.vocab.is_some() => "The characters of your own list of words.".to_string(),
            Deck::Words => "The characters of common words.".to_string(),
            Deck::Taiwan => format!("{} characters whose strokes are taught differently in mainland China.", self.region.len()),
        };
        let order = p("The order is the one taught in Taiwan, set by the ").class("note");
        div().kid(p(deck).class("note")).kid(order.kid(link("Ministry of Education", self.moe.clone())).kid(text(".")))
    }

    fn work(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let t = self.item();
        let ask = match (told, self.watching) {
            (true, _) => format!("You have traced {}", t.c),
            (_, true) if self.waiting() => format!("Press Play to watch {}", t.c),
            (_, true) => format!("Watch how {} is written", t.c),
            _ => match (self.alone(), self.many()) {
                (Some(k), _) => format!("Component {} of {}", k + 1, t.c),
                (None, true) => format!("Put {} together", t.c),
                (None, false) => format!("Trace {}", t.c),
            },
        };
        let about = div().class("about").kid(el("h2").class("ask").kid(zh::mixed(&ask))).kid(self.prompt(vx, t)).kid(self.sum(told));
        let body = div().class("scene top work").kid(about).kid(self.sheet(vx, told));
        screen::scene(self.run.strip(), body, self.foot(told))
    }

    fn many(&self) -> bool {
        self.whole.as_ref().is_some_and(|g| g.make.many())
    }

    fn sum(&self, told: bool) -> Node<Msg> {
        let (Some(g), Some(t), Some(q)) = (self.whole.as_ref().filter(|g| g.make.many()), &self.trace, &self.quiz) else {
            return empty();
        };
        let (m, n) = (&g.make, g.make.components.len());
        let up_to = |stroke: usize| -> Vec<Ink> {
            let now = if stroke < g.count() { Some(m.spot(stroke).component) } else { None };
            let ink = |i: usize| match m.components[i].strokes.last() {
                _ if now == Some(i) => Ink::Accent,
                Some(last) if *last < stroke => Ink::Fg,
                _ => Ink::Faint,
            };
            (0..n).map(ink).collect()
        };
        let watched = self.player.as_ref().filter(|p| self.watching && p.glyph.count() == g.count());
        let (inks, whole) = match (told, watched, t.alone()) {
            (true, ..) => (t.slips.iter().map(|s| if *s > 0 { Ink::Accent } else { Ink::Fg }).collect(), Ink::Fg),
            (_, Some(p), _) => (up_to(p.done()), if p.finished() { Ink::Fg } else { Ink::Faint }),
            (_, None, None) => (up_to(q.next()), Ink::Faint),
            (_, None, Some(k)) => {
                let ahead: Vec<String> = t.todo[t.at..].iter().map(|i| m.id(*i)).collect();
                let ink = |i: usize| match m.id(i) {
                    id if id == m.id(k) => Ink::Accent,
                    id if ahead.contains(&id) || m.components[i].strokes.len() < 2 => Ink::Faint,
                    _ => Ink::Fg,
                };
                ((0..n).map(ink).collect(), Ink::Faint)
            }
        };
        g.sum(&inks, Some(whole), format!("{} is made of {n} components", g.c)).id("sum")
    }

    fn prompt(&self, vx: &Vx, t: &Target) -> Node<Msg> {
        let (word, own) = (self.word(vx.env, &t.word), self.chars.get(&t.c));
        let alone = t.word == t.c;
        let here = word.filter(|w| w.syl.len() == w.w.chars().filter(|c| is_han(*c)).count()).and_then(|w| w.syl.get(han_before(t)));
        let (syl, en) = match (word, own) {
            (Some(w), _) if alone => (w.syl.clone(), w.en.as_str()),
            (Some(_), e) => {
                let same = e.filter(|e| here.is_some_and(|h| same_reading(h, e)));
                (here.cloned().into_iter().collect(), same.map_or("", |e| e.en.as_str()))
            }
            (None, Some(e)) => (parse_zhuyin(&e.zy).unwrap_or_default(), e.en.as_str()),
            (None, None) => return empty(),
        };
        let around = word.filter(|_| !alone).map(|w| {
            let said = if w.en.trim().is_empty() { format!("in {}", w.w) } else { format!("in {}, {}", w.w, w.en) };
            el("small").kid(zh::mixed(&said))
        });
        let en = span().class("en").kid(zh::mixed(en)).kid(around.unwrap_or_else(empty));
        div().class("prompt").kid(zh::cells(&t.c, &syl, vx.ruby.always()).class("small")).kid(en)
    }

    fn sheet(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let c = &self.item().c;
        let Some(q) = &self.quiz else { return p("Loading the strokes.").class("muted") };
        let sheet = div().class("sheet").id("sheet");
        if let Some(p) = self.player.as_ref().filter(|_| self.watching) {
            return sheet.attr("data-playback", "").kid(self.brush(p)).kid(p.bar(Msg::Player));
        }
        if told && !q.animating() {
            return sheet.kid(self.finished(q));
        }
        let name = match self.alone() {
            Some(k) => format!("Trace component {} of {c}", k + 1),
            None => format!("Trace {c}"),
        };
        if let (Some(j), Some(g)) = (&self.joining, &self.whole) {
            return sheet.kid(q.pad.view(true, name, self.joined(vx, j, g), vec![], Msg::Pad));
        }
        let under = Under { model: 0.3, arrow: self.alone().is_some() || !self.many(), ..Under::default() };
        sheet.kid(q.view(vx, !told, name, &under, Msg::Pad))
    }

    fn joined(&self, vx: &Vx, j: &Joining, g: &Glyph) -> Vec<Draw> {
        let (at, m) = (full(), &g.make);
        let k = if vx.still { 1.0 } else { ((vx.now - j.since) / FLY).clamp(0.0, 1.0) as f32 };
        let k = 1.0 - (1.0 - k).powi(3);
        let ahead: Vec<String> = self.trace.iter().flat_map(|t| &t.todo[t.at..]).map(|i| m.id(*i)).collect();
        let done = |i: &usize| *i != j.component && m.components[*i].strokes.len() > 1 && !ahead.contains(&m.id(*i));
        let mut ops = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        ops.extend(g.all(at, Ink::Line));
        ops.extend((0..m.components.len()).filter(done).flat_map(|i| g.component(i, at, Ink::Fg)));
        ops.extend(g.component(j.component, j.fit.toward_place(k).on(at), Ink::Accent));
        ops
    }

    fn brush(&self, p: &Player) -> Node<Msg> {
        let (g, at, done) = (&p.glyph, full(), p.done());
        let begun = done + usize::from(p.part(done) > 0.0);
        let mut ops = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        ops.extend(g.all(at, Ink::Line));
        ops.extend(p.draw(at, Ink::Fg, Ink::Accent));
        ops.extend(g.numbers(0..begun, at, Ink::Accent));
        let name =
            if self.untouched() { g.c.clone() } else { self.alone().map_or_else(|| g.c.clone(), |k| format!("Component {}", k + 1)) };
        let said = format!("{name}, {done} of {} strokes written", g.count());
        div().class("pad").kid(canvas(SIDE, SIDE, ops).aria(said))
    }

    fn finished(&self, q: &Quiz) -> Node<Msg> {
        let (g, at) = (&q.glyph, full());
        let mut ops = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        ops.extend(q.steps.iter().enumerate().map(|(i, s)| g.stroke(i, at, if s.wrong.is_empty() { Ink::Fg } else { Ink::Accent })));
        ops.extend(g.numbers(0..g.count(), at, Ink::Muted));
        div().class("pad").kid(canvas(SIDE, SIDE, ops).aria(format!("{} with the numbers of its {} strokes", g.c, g.count())))
    }

    fn speeds(&self) -> Node<Msg> {
        let of = [("Slow", Speed::Slow), ("Normal", Speed::Normal), ("Fast", Speed::Fast)];
        let of = of.into_iter().map(|(name, s)| btn(name).pressed(self.speed == s).on_click(Msg::Speed(s)));
        div().class("seg speed").role("group").aria("Speed").kids(of)
    }

    fn foot(&self, told: bool) -> Node<Msg> {
        let Some(q) = &self.quiz else { return dock("", vec![]) };
        if told {
            return self.verdict(q);
        }
        if self.watching {
            let trace = btn("Trace it").class("go").id("trace").key("trace").hotkey("Enter").on_click(Msg::Trace);
            return dock("", vec![self.speeds(), trace]);
        }
        let again = btn("Watch again").class("btn").id("watch").key("watch").hotkey("w").on_click(Msg::Watch);
        let draw = when(q.stuck(), || btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt));
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(again).button(draw).view(),
            None => {
                let (i, n) = (q.next() + 1, q.glyph.count());
                let known = self.trace.as_ref().is_some_and(|t| t.todo.is_empty());
                let note = match (self.alone(), self.many()) {
                    (None, true) if known && i == 1 => "You know these components. Now put them together.".to_string(),
                    (None, true) => format!("{}.", q.glyph.make.say(q.next())),
                    _ => format!("Stroke {i} of {n}. Start at the dot and follow the arrow."),
                };
                dock(note, vec![again, draw])
            }
        }
    }

    fn verdict(&self, q: &Quiz) -> Node<Msg> {
        let (what, mistakes, wrong) = match self.trace.as_ref().filter(|_| self.many()) {
            Some(t) => ("component", q.mistakes(), t.slips.iter().map(|n| *n > 0).collect::<Vec<_>>()),
            None => ("stroke", q.mistakes(), q.steps.iter().map(|s| !s.wrong.is_empty()).collect()),
        };
        let wrong: Vec<String> = wrong.iter().enumerate().filter(|(_, w)| **w).map(|(i, _)| (i + 1).to_string()).collect();
        let mistakes = count(mistakes, "mistake");
        let head = match wrong.as_slice() {
            [] => mistakes,
            [one] => format!("{mistakes}, in {what} {one}"),
            _ => format!("{mistakes}, in {what}s {}", list(&wrong)),
        };
        let note = self.region.iter().find(|r| r.c == q.glyph.c);
        let boxed = self.whole.as_ref().is_some_and(|g| g.make.has_box());
        verdict(if wrong.is_empty() { Told::Ok } else { Told::Info }, head)
            .kid(when(boxed, || p("With a box: start the box, write the inside, close the box.")))
            .kid(note.map_or_else(empty, |r| el("p").kid(el("b").text("In Taiwan: ")).kid(zh::mixed(&r.taiwan))))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let rows = self.items.iter().zip(&self.tally).filter(|(_, t)| t.mistakes > 0).map(|(t, n)| self.row(vx, t, n.mistakes));
        end(&self.run, Msg::Start).review("Look at these again", rows.collect()).kid(self.decks(vx.env)).only_missed(Msg::OnlyMissed).view()
    }

    fn row(&self, vx: &Vx, t: &Target, mistakes: u32) -> Node<Msg> {
        let whole = |w: &Word| {
            let known = |s: &String| (!s.is_empty()).then(|| s.clone());
            (Tok { zy: known(&w.zy), py: known(&w.py), en: known(&w.en), ..Tok::new(w.w.clone()) }, w.en.clone())
        };
        let (tok, en) = match (self.word(vx.env, &t.word), self.chars.get(&t.c)) {
            (Some(w), _) if t.word == t.c => whole(w),
            (_, Some(e)) => {
                let tok = Tok { zy: Some(e.zy.clone()), py: Some(e.py.clone()), en: Some(e.en.clone()), ..Tok::new(t.c.clone()) };
                (tok, e.en.clone())
            }
            (Some(w), None) => whole(w),
            _ => return empty(),
        };
        span()
            .class("row grow")
            .kid(zh::line(&[tok]).view(vx).class("small"))
            .kid(span().class("grow").kid(zh::mixed(&en)))
            .kid(span().class("num muted").text(count(mistakes, "mistake")))
    }
}

ts_kit::applet!(App);
