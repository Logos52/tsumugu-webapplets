use ts_kit::ink::grid::GridKind;
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::packs::{LexEntry, RegionNote, WritingPack};
use ts_kit::pad::{Did, Fetched, SIDE, Written, full, grid};
use ts_kit::prelude::*;

const ROUND: usize = 5;
const LEAD: f64 = 400.0;

const CSS: &str = "
.work { gap: 10px; }
.work > .about { display: grid; grid-template-columns: auto auto; justify-content: center; align-items: center; gap: 2px 14px; text-align: start; }
.work .prompt { display: contents; }
.work .prompt > .cells { grid-area: 1 / 1 / span 2; }
.work .ask { grid-area: 1 / 2; align-self: end; }
.work .prompt > .en { align-self: start; max-width: 24ch; }
.work small { display: block; }
.work > .sheet { display: flex; flex-direction: column; align-items: center; gap: 6px; width: 100%; }
.work .pad { width: min(100%, 440px, max(44svh, 100svh - 372px)); }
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
            all.sort_by_key(|t| env.word(&t.word).map_or(9, |w| w.level));
        }
        all.sort_by_key(|t| past.get(&t.c).copied().unwrap_or(0));
        all.truncate(ROUND);
        self.glyphs.gather(all.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
        cx.letters(all.iter().map(|t| t.word.as_str()).collect::<String>());
        self.next = all;
    }
    fn begin(&mut self, mut items: Vec<Target>, cx: &mut Cx<Msg>) {
        items.sort_by_key(|t| self.glyphs.get(&t.c).map_or(usize::MAX, |g| g.count()));
        self.run = Run::start(items.iter().map(Target::id).collect(), cx.now);
        self.items = items;
        self.tally.clear();
        self.open(cx);
    }
    fn open(&mut self, cx: &mut Cx<Msg>) {
        (self.quiz, self.player, self.said, self.written) = (None, None, None, Written::default());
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
        self.quiz = Some(Quiz::new(g, self.leniency).help_after(1).resume(std::mem::take(&mut self.written)));
        if self.watching {
            self.watch(cx);
        }
    }
    fn watch(&mut self, cx: &mut Cx<Msg>) {
        self.watching = true;
        self.said = None;
        self.lead = cx.now + LEAD;
        self.player = self.quiz.as_ref().map(|q| {
            let mut p = Player::new(q.glyph.clone());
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
        let mark = if q.mistakes() == 0 { Mark::Right } else { Mark::Half };
        let ms = self.run.judge(cx, mark, "sheet");
        let t = &self.items[self.run.at()];
        self.tally.push(Tally { mistakes: q.mistakes(), clean: q.clean(), strokes: q.glyph.count() });
        let r = q.report(Scored::new(self.run.id())).skill(Skill::Trace).ms(ms).word(&t.c);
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
        how: "Watch how the character is written, then press Trace it. Draw each stroke along its arrow. After a wrong stroke you see the right one and try again.",
        packs: &["book1", "strokes", "strokes/index", "writing"],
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
                (app.watching, app.written) = (s.watching, s.written);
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
                let here = self.items.get(self.run.at()).is_some_and(|t| t.c == f.c);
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
                    self.prepare(cx);
                } else {
                    self.open(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Watch how a character is written. Then trace it.", Msg::Start)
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
        })
    }

    fn animating(&self) -> bool {
        self.quiz.as_ref().is_some_and(Quiz::animating) || self.player.as_ref().is_some_and(|p| p.playing)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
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
            _ => format!("Trace {}", t.c),
        };
        let about = div().class("about").kid(el("h2").class("ask").kid(zh::mixed(&ask))).kid(self.prompt(vx, t));
        let body = div().class("scene top work").kid(about).kid(self.sheet(vx, told));
        screen::scene(self.run.strip(), body, self.foot(told))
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
        let under = Under { model: 0.3, arrow: true, ..Under::default() };
        sheet.kid(q.view(vx, !told, format!("Trace {c}"), &under, Msg::Pad))
    }

    fn brush(&self, p: &Player) -> Node<Msg> {
        let (g, at, done) = (&p.glyph, full(), p.done());
        let begun = done + usize::from(p.part(done) > 0.0);
        let mut ops = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        ops.extend(g.all(at, Ink::Line));
        ops.extend(p.draw(at, Ink::Fg, Ink::Accent));
        ops.extend(g.numbers(0..begun, at, Ink::Accent));
        let said = format!("{}, {done} of {} strokes written", g.c, g.count());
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
                dock(format!("Stroke {i} of {n}. Start at the dot and follow the arrow."), vec![again, draw])
            }
        }
    }

    fn verdict(&self, q: &Quiz) -> Node<Msg> {
        let wrong: Vec<String> =
            q.steps.iter().enumerate().filter(|(_, s)| !s.wrong.is_empty()).map(|(i, _)| (i + 1).to_string()).collect();
        let head = match wrong.len() {
            0 => count(0, "mistake"),
            1 => format!("{}, in stroke {}", count(q.mistakes(), "mistake"), wrong[0]),
            _ => format!("{}, in strokes {}", count(q.mistakes(), "mistake"), list(&wrong)),
        };
        let note = self.region.iter().find(|r| r.c == q.glyph.c);
        verdict(if wrong.is_empty() { Told::Ok } else { Told::Info }, head)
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
