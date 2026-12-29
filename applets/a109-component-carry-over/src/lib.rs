use ts_kit::component::Make;
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::packs::{CharInfo, ComponentPack, LexEntry, WritingPack};
use ts_kit::pad::{Did, Fetched, Step, Written, told};
use ts_kit::prelude::*;

const ROUND: usize = 3;
pub const PLACES: usize = 3;
const LEAST: usize = 3;
const HELP_AFTER: u32 = 2;
const HEAD_START: i32 = 2;
const CHANGED: [(&str, &str); 7] = [("言", "灣"), ("王", "鐵"), ("聿", "建"), ("月", "望"), ("聿", "筆"), ("灬", "寫"), ("刂", "班")];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Family {
    pub name: String,
    pub strokes: usize,
    pub of: Vec<String>,
}

impl Family {
    pub fn id(&self) -> String {
        format!("{}{}", self.name, self.strokes)
    }
}

pub struct About {
    pub syl: Vec<Syl>,
    pub en: String,
    pub word: Option<Word>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Family>,
    step: usize,
    earlier: Vec<Step>,
    written: Written,
}

pub struct App {
    pub run: Run,
    pub items: Vec<Family>,
    pub next: Vec<Family>,
    pub step: usize,
    earlier: Vec<Step>,
    pub quiz: Option<Quiz>,
    written: Written,
    pub said: Option<String>,
    known: Vec<LexEntry>,
    means: BTreeMap<String, String>,
    makes: BTreeMap<String, String>,
    glyphs: Glyphs,
    leniency: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Start,
    Strokes(Fetched),
    Pad(PadMsg),
    Hint,
    DrawIt,
    Next,
    OnlyMissed,
}

fn place(g: &Glyph, name: &str) -> Option<usize> {
    g.make.components.iter().position(|p| p.name == name)
}

impl App {
    pub fn item(&self) -> &Family {
        &self.items[self.run.at()]
    }
    pub fn about(&self, env: &Env, c: &str) -> About {
        let word = env.words.iter().find(|w| w.w.contains(c));
        let own = word.and_then(|w| w.syl.get(w.w.chars().position(|x| c.starts_with(x))?).cloned());
        let known = self.known.iter().find(|e| e.w == c).map(|e| (parse_zhuyin(&e.zy).unwrap_or_default(), e.en.clone()));
        match (known, word, own) {
            (Some((syl, en)), _, None) => About { syl, en, word: None },
            (Some((syl, en)), _, Some(s)) if syl.first() == Some(&s) => About { syl, en, word: None },
            (_, Some(w), Some(s)) => About { syl: vec![s], en: w.en.clone(), word: Some(w.clone()) },
            _ => About { syl: vec![], en: String::new(), word: None },
        }
    }
    pub fn families(&self, env: &Env) -> Vec<(Family, usize)> {
        let mine: Vec<String> = self.glyphs.practice(env).into_iter().map(|t| t.c).collect();
        let more = self.known.iter().map(|e| e.w.clone()).filter(|c| !mine.contains(c) && self.glyphs.has(c));
        let mut all: BTreeMap<(String, usize), (Vec<String>, usize)> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (i, c) in mine.iter().cloned().chain(more).enumerate() {
            let Some(m) = self.makes.get(&c).and_then(|t| Make::of(t)).filter(|_| seen.insert(c.clone())) else { continue };
            let split = |k: usize| m.turns.iter().filter(|t| t.of == k).count() > 1;
            let once = |name: &str| m.components.iter().filter(|p| p.name == name).count() == 1;
            for (k, p) in m.components.iter().enumerate() {
                if p.strokes.len() >= LEAST && !split(k) && once(&p.name) && !CHANGED.contains(&(p.name.as_str(), c.as_str())) {
                    let of = all.entry((p.name.clone(), p.strokes.len())).or_default();
                    of.0.push(c.clone());
                    of.1 += usize::from(i < mine.len());
                }
            }
        }
        let family = |((name, strokes), (of, mine))| (Family { name, strokes, of }, mine);
        all.into_iter().filter(|(_, (of, _))| of.len() >= PLACES).map(family).collect()
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record_of_items(&cx.store, env.meta.slug);
        let mut all = self.families(&env);
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|(f, mine)| past.get(&f.id()).copied().unwrap_or(0) + if *mine == 0 { HEAD_START } else { 0 });
        all.truncate(ROUND);
        let mut next = vec![];
        for (mut f, mine) in all {
            let mut others = f.of.split_off(mine);
            cx.rng.shuffle(&mut f.of);
            cx.rng.shuffle(&mut others);
            f.of.extend(others);
            f.of.truncate(PLACES);
            next.push(f);
        }
        self.next = next;
        self.load(cx, &self.next);
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &[Family]) {
        self.glyphs.gather(of.iter().flat_map(|f| &f.of).map(String::as_str), cx, Msg::Strokes);
        cx.letters(of.iter().flat_map(|f| f.of.clone()).collect::<String>());
    }
    fn begin(&mut self, items: Vec<Family>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(Family::id).collect(), cx.now);
        self.items = items;
        self.ask(cx);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        (self.step, self.earlier, self.written, self.quiz, self.said) = (0, vec![], Written::default(), None, None);
        self.set_up(cx);
    }
    pub fn here(&self) -> &str {
        &self.item().of[self.step.saturating_sub(1).min(PLACES - 1)]
    }
    fn alone(&self, f: &Family) -> Option<Rc<Glyph>> {
        let whole = self.glyphs.get(&f.name).filter(|g| g.count() == f.strokes && !g.make.many());
        whole.or_else(|| {
            let g = self.glyphs.get(f.of.first()?)?;
            Some(g.piece(place(&g, &f.name)?)?.0)
        })
    }
    fn set_up(&mut self, cx: &mut Cx<Msg>) {
        let (name, c) = (self.item().name.clone(), self.here().to_string());
        let Some(g) = self.glyphs.want(&c, cx, Msg::Strokes) else { return };
        let found = match self.step {
            0 => self.alone(self.item()).map(|g| (g, vec![])),
            _ => place(&g, &name).and_then(|i| g.in_place(i)),
        };
        let Some((g, rest)) = found else {
            return cx.fail(Fault::pack("strokes/parts", "a character does not have its component"));
        };
        let written = std::mem::take(&mut self.written);
        let mut new = Quiz::new(g, self.leniency).help_after(HELP_AFTER).after(self.earlier.clone()).around(rest).resume(written);
        if let Some(before) = &self.quiz {
            new.keep_pen(before);
        }
        self.quiz = Some(new);
    }
    fn wrote(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        if self.step < PLACES {
            self.earlier.extend(q.steps.iter().cloned());
            self.step += 1;
            cx.sfx(Sfx::Whoosh);
            self.set_up(cx);
            cx.announce(self.ask_line());
            return;
        }
        let ms = self.run.judge(cx, q.mark(), "pad");
        let f = &self.items[self.run.at()];
        cx.result(q.report(Scored::new(self.run.id())).ms(ms).word(&f.name).with("in", f.of.concat()));
        cx.focus("next");
    }
    pub fn ask_line(&self) -> &'static str {
        if self.step == 0 { "Trace this component" } else { "Write the same component here" }
    }
    fn missed(&self) -> Vec<Family> {
        let missed = self.run.missed();
        self.items.iter().filter(|f| missed.contains(&f.id().as_str())).cloned().collect()
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 109,
        slug: "component-carry-over",
        title: "One component, many characters",
        how: "Trace a component by itself. Then write it from memory in three characters where it is missing. The strokes and their order stay the same, only the size and the place change.",
        packs: &["book1", "components", "writing", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "tracing", "writing", "mistake", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let parts = cx.env.pack::<ComponentPack>("components")?;
        let entry = |c: CharInfo| LexEntry { w: c.c, zy: c.zy, py: c.py, en: c.en, pos: None, mw: vec![], audio: vec![] };
        let mut known = cx.env.pack::<WritingPack>("writing")?.chars;
        known.extend(parts.chars.into_iter().map(entry));
        let names = parts.parts.into_iter().flat_map(|p| {
            let en = p.en.clone();
            p.forms.into_iter().chain([p.c]).map(move |c| (c, en.clone()))
        });
        let mut app = App {
            run: Run::default(),
            items: vec![],
            next: vec![],
            step: 0,
            earlier: vec![],
            quiz: None,
            written: Written::default(),
            said: None,
            known,
            means: names.collect(),
            makes: cx.env.pack("strokes/parts")?,
            glyphs: Glyphs::new(&cx.env)?,
            leniency: cx.env.option("leniency", 1.0),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(Family::id).eq(s.run.ids.iter().cloned())
            && s.step <= PLACES
            && s.items.iter().all(|f| f.of.len() == PLACES && f.of.iter().all(|c| app.glyphs.exists(c)))
        {
            (app.run, app.items, app.step, app.earlier, app.written) = (s.run, s.items, s.step, s.earlier, s.written);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                app.set_up(cx);
                app.load(cx, &app.items);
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
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let items = self.missed();
                self.begin(items, cx);
            }
            Msg::Strokes(f) => {
                let here = matches!(self.run.stage, Stage::Ask | Stage::Told) && f.c == self.here();
                match self.glyphs.take(f) {
                    Ok(_) if here && self.quiz.is_none() => self.set_up(cx),
                    Ok(_) => {}
                    Err(e) if here => cx.fail(e),
                    Err(_) => {}
                }
            }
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
            Msg::Hint => {
                if let Some(q) = &mut self.quiz {
                    q.show(cx);
                }
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.quiz = None;
                    self.prepare(cx);
                } else {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Learn the strokes of a component once, then use them in every character that has it.", Msg::Start)
                .sign("blocks")
                .kid(book::chooser(vx.env, Msg::From))
                .view(),
            Stage::Done => {
                let rows = self.missed().into_iter().map(|f| {
                    let faces = f.of.iter().map(|c| span().class("tile still mini").kid(self.face(&f.name, c, Ink::Fg)));
                    div().class("row grow").kids(faces)
                });
                end(&self.run, Msg::Start)
                    .review("Write these again", rows.collect())
                    .only_missed(Msg::OnlyMissed)
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            stage => self.write(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, &self.quiz) {
            (Stage::Idle, _) => "idle",
            (Stage::Told, _) => "complete",
            (Stage::Done, _) => "done",
            (Stage::Ask, Some(q)) if !q.now.wrong.is_empty() => "mistake",
            (Stage::Ask, _) if self.step == 0 => "tracing",
            (Stage::Ask, _) => "writing",
        }
    }

    fn save(&self) -> Value {
        let written = self.quiz.as_ref().map_or_else(|| self.written.clone(), Quiz::written);
        json!(Saved { run: self.run.clone(), items: self.items.clone(), step: self.step, earlier: self.earlier.clone(), written })
    }

    fn animating(&self) -> bool {
        self.quiz.as_ref().is_some_and(Quiz::animating)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
    }
}

impl App {
    fn face(&self, name: &str, c: &str, rest: Ink) -> Node<Msg> {
        self.glyphs.face(c, |g, k| {
            let own = place(g, name).is_some_and(|i| g.make.components[i].strokes.contains(&k));
            if own { Ink::Accent } else { rest }
        })
    }

    fn row(&self) -> Node<Msg> {
        let f = self.item();
        let tile = |i: usize| span().class("tile still mini").class_if(i == self.step, "now").class_if(i > self.step, "later");
        let first = tile(0).kid(self.alone(f).map_or_else(empty, |g| g.drawn(|_| Ink::Accent)));
        let places = f.of.iter().enumerate().map(|(i, c)| {
            let written = i + 1 < self.step;
            let g = self.glyphs.get(c);
            let drawn = g.map_or_else(empty, |g| {
                let own = place(&g, &f.name).map_or(vec![], |i| g.make.components[i].strokes.clone());
                g.drawn_part(|k| match (own.contains(&k), written) {
                    (true, true) => Some(Ink::Accent),
                    (true, false) => None,
                    _ => Some(Ink::Fg),
                })
            });
            tile(i + 1).kid(drawn)
        });
        let said = if self.step == 0 {
            "The component first, then three characters".into()
        } else {
            format!("Character {} of {PLACES}", self.step)
        };
        div().class("places").role("img").aria(said).kid(first).kids(places)
    }

    fn cards(&self, vx: &Vx) -> Node<Msg> {
        let f = self.item();
        let card = |c: &String| {
            let a = self.about(vx.env, c);
            let en = match &a.word {
                Some(w) => zh::mixed(&format!("in {}, {}", w.w, w.en)),
                None => zh::mixed(&a.en),
            };
            div()
                .class("card")
                .kid(span().class("glyph").kid(self.face(&f.name, c, Ink::Fg)))
                .kid(sound(vx, &a.syl))
                .kid(span().class("en").kid(en))
        };
        div().class("cards").id("pad").kids(f.of.iter().map(card))
    }

    fn write(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let f = self.item();
        let head = div().class("scene");
        if told {
            let body = head.kid(h2("One component, three characters").class("ask")).kid(self.cards(vx));
            return screen::scene(self.run.strip(), body, self.verdict());
        }
        let about = if self.step == 0 {
            span().class("en").kid(match self.means.get(&f.name) {
                Some(en) => zh::mixed(en),
                None => span().text(format!("{} strokes", f.strokes)),
            })
        } else {
            let a = self.about(vx.env, self.here());
            span().class("about").kid(sound(vx, &a.syl)).kid(span().class("en").kid(zh::mixed(&a.en)))
        };
        let trace = Under { model: if self.step == 0 { 0.34 } else { 0.0 }, arrow: self.step == 0, ..Under::default() };
        let pad = match &self.quiz {
            Some(q) => q.view(vx, true, self.ask_line(), &trace, Msg::Pad),
            None => p("Loading the strokes.").class("muted"),
        };
        let body = head.kid(h2(self.ask_line()).class("ask")).kid(self.row()).kid(about).kid(pad);
        screen::scene(self.run.strip(), body, self.help())
    }

    fn help(&self) -> Node<Msg> {
        let Some(q) = &self.quiz else { return dock("", vec![]) };
        let draw = when(q.stuck(), || btn("Write it for me").class("btn").id("draw").on_click(Msg::DrawIt));
        let hint = when(self.step > 0, || btn("Show the next stroke").class("btn").id("hint").hotkey("h").on_click(Msg::Hint));
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(hint).button(draw).view(),
            None => dock(format!("{}.", q.glyph.make.plain(q.next())), vec![hint, draw]),
        }
    }

    fn verdict(&self) -> Node<Msg> {
        let Some(q) = &self.quiz else { return empty() };
        let f = self.item();
        let clean = q.clean() + self.earlier.iter().filter(|s| s.wrong.is_empty() && !s.shown).count();
        let (kind, head) = told(f.strokes * (PLACES + 1), clean, q.mark());
        verdict(kind, head)
            .kid(p(format!("The same {} strokes in the same order each time.", f.strokes)))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

fn sound(vx: &Vx, syl: &[Syl]) -> Node<Msg> {
    let zhuyin = vx.ruby.always() == Ruby::Zhuyin;
    let said = syl.iter().map(|s| if zhuyin { s.zhuyin() } else { s.pinyin() }).collect::<Vec<_>>().join(" ");
    span().class("sound").attr("lang", if zhuyin { "zh-Bopo-TW" } else { "zh-Latn" }).text(said)
}

ts_kit::applet!(App);
