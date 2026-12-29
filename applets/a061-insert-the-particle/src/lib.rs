use ts_kit::packs::{GrammarPack, ParticleItem, text};
use ts_kit::prelude::*;

const ROUND: usize = 8;

const PARTICLES: [&str; 6] = ["了", "過", "著", "的", "地", "得"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub options: Vec<String>,
    pub chosen: Option<usize>,
    pub place: Option<usize>,
}

impl Item {
    fn new(p: &ParticleItem) -> Item {
        let has = |w: &&str| p.particle == *w || p.others.iter().any(|o| o == w);
        Item { id: p.id.clone(), options: PARTICLES.into_iter().filter(has).map(String::from).collect(), chosen: None, place: None }
    }
    pub fn given(&self) -> Option<(&str, usize)> {
        Some((self.options.get(self.chosen?)?.as_str(), self.place?))
    }
    fn fits(&self, p: &ParticleItem) -> bool {
        let same = self.options == Item::new(p).options;
        same && self.chosen.is_none_or(|c| c < self.options.len()) && self.place.is_none_or(|at| (1..=p.t.len()).contains(&at))
    }
}

fn suits(p: &ParticleItem) -> bool {
    let known = |w: &String| PARTICLES.contains(&w.as_str());
    let places = !p.gaps.is_empty() && p.gaps.iter().all(|g| (1..=p.t.len()).contains(g));
    places && known(&p.particle) && !p.others.is_empty() && p.others.iter().all(|o| known(o) && *o != p.particle)
}

pub fn filled(p: &ParticleItem, particle: &str, at: usize) -> Vec<Tok> {
    let (before, after) = p.t.split_at(at.min(p.t.len()));
    let one = Tok { r: Some(Role::Particle), ..Tok::new(particle) };
    before.iter().cloned().chain([one]).chain(after.iter().cloned()).chain([Tok::new("。")]).collect()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub pack: Vec<ParticleItem>,
    pub run: Run,
    pub items: Vec<Item>,
    next: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Pick(usize),
    Place(usize),
    Put(usize, usize),
    Check,
    Next,
    OnlyMissed,
}

impl App {
    fn of(&self, id: &str) -> Option<&ParticleItem> {
        self.pack.iter().find(|p| p.id == id)
    }
    pub fn now(&self) -> (&Item, &ParticleItem) {
        let item = &self.items[self.run.at()];
        (item, self.of(&item.id).unwrap_or(&self.pack[0]))
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let mut all: Vec<(usize, &ParticleItem)> = self.pack.iter().enumerate().collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_key(|(at, p)| match past.get(&p.id) {
            Some(n) if *n < 0 => (*n, 0),
            None => (0, at / ROUND),
            Some(n) => (1 + *n, 0),
        });
        self.next = all.into_iter().take(ROUND).map(|(_, p)| Item::new(p)).collect();
        let letters: String = self.next.iter().filter_map(|i| self.of(&i.id)).map(|p| text(&p.t)).collect();
        cx.letters(format!("{}。{letters}", PARTICLES.concat()));
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.id.clone()).collect(), cx.now);
        self.items = items;
    }

    fn set(&mut self, particle: Option<usize>, place: Option<usize>, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask {
            return;
        }
        let (n, places) = (self.now().0.options.len(), self.now().1.t.len());
        let at = self.run.at();
        let item = &mut self.items[at];
        item.chosen = particle.filter(|i| *i < n).or(item.chosen);
        item.place = place.filter(|p| (1..=places).contains(p)).or(item.place);
        cx.sfx(if item.place.is_some() && item.chosen.is_some() { Sfx::Drop } else { Sfx::Tap });
        if item.given().is_some() {
            cx.focus("check");
        }
    }

    fn check(&mut self, cx: &mut Cx<Msg>) {
        let (item, p) = self.now();
        let Some((particle, at)) = item.given().filter(|_| self.run.stage == Stage::Ask) else { return };
        let (form, place) = (particle == p.particle, p.gaps.contains(&at));
        let error = if form { ErrorType::Order } else { ErrorType::Form };
        let right = form && place;
        let r = Scored::new(item.id.as_str())
            .right(right)
            .error((!right).then_some(error))
            .word(&p.particle)
            .skill(Skill::Grammar)
            .with("sentence", item.id.as_str())
            .with("chosen", text(&filled(p, particle, at)))
            .with("expected", text(&filled(p, &p.particle, p.gaps[0])));
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, if right { "put" } else { "yours" });
        cx.result(r.ms(ms));
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 61,
        slug: "insert-the-particle",
        title: "Insert the particle",
        how: "One small word is missing from the sentence. Choose which one it is, then press the place where it goes, or drag it there.",
        packs: &["grammar"],
        states: &["idle", "choosing", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut pack = cx.env.pack::<GrammarPack>("grammar")?.particles;
        pack.retain(suits);
        if pack.is_empty() {
            return Err(Fault::pack("grammar", "it has no sentences with a missing particle"));
        }
        let mut app = App { pack, run: Run::default(), items: vec![], next: vec![] };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(|i| &i.id).eq(&s.run.ids)
            && s.items.is_empty() == (s.run.stage == Stage::Idle)
            && s.items.iter().all(|i| app.of(&i.id).is_some_and(|p| i.fits(p)))
            && (s.run.stage != Stage::Told || s.items[s.run.at()].given().is_some())
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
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
                let mut items: Vec<Item> = self.run.missed().into_iter().filter_map(|id| self.of(id)).map(Item::new).collect();
                cx.rng.shuffle(&mut items);
                self.begin(items, cx);
            }
            Msg::Pick(i) => self.set(Some(i), None, cx),
            Msg::Place(at) => self.set(None, Some(at), cx),
            Msg::Put(i, at) => self.set(Some(i), Some(at), cx),
            Msg::Check => self.check(cx),
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("One small word is missing from a sentence. Choose which one, and put it where it goes.", Msg::Start)
                .sign("insert")
                .view(),
            Stage::Done => {
                let row = |id: &str| {
                    let p = self.of(id)?;
                    let line = filled(p, &p.particle, p.gaps[0]);
                    let mark = |k: usize| if k == p.gaps[0] { "hit" } else { "" };
                    let line = zh::line(&line).mark(&mark).view(vx).class("small");
                    Some(div().kid(line).kid(el("p").class("muted").text(p.en.clone())))
                };
                end(&self.run, Msg::Start)
                    .review("Look at these again", self.run.missed().into_iter().filter_map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => self.exercise(vx, stage == Stage::Told),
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
    fn exercise(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (item, p) = self.now();
        let wrong = self.run.told() == Some(Mark::Wrong);
        let mut list = options("Which one is missing?", Msg::Pick).cols(3).chosen(item.chosen);
        for w in &item.options {
            list = list.word(w, &zh::syl(vx.env, w), vx.ruby);
        }
        if told {
            let right: Vec<usize> = (0..item.options.len()).filter(|i| item.options[*i] == p.particle).collect();
            list = list.reveal(&right);
        }
        let list = match list.view() {
            Node::El(mut e) if !told => {
                e.kids = e.kids.into_iter().enumerate().map(|(i, k)| k.drag(i.to_string())).collect();
                Node::El(e)
            }
            n => n,
        };
        let ask = if wrong { "The right sentence" } else { "Which one is missing, and where does it go?" };
        let body = div()
            .class("scene top")
            .kid(h2(ask).class("ask"))
            .kid(div().class("sentence").kid(if told { self.answer(vx) } else { self.open(vx) }))
            .kid(el("p").class("means").text(p.en.clone()))
            .kid(self.lines(vx, told, wrong))
            .kid(list);
        screen::scene(self.run.strip(), body, if told { self.verdict() } else { self.ready() })
    }

    fn open(&self, vx: &Vx) -> Node<Msg> {
        let (item, p) = self.now();
        let last = p.t.len();
        let n = item.options.len();
        let word = |t: &Tok| span().class("w").kid(zh::chars(&t.w, &vx.env.lex.syllables(t), vx.ruby_for(&t.w)));
        let groups = p.t.iter().enumerate().map(|(i, t)| {
            let at = i + 1;
            let here = item.place == Some(at);
            let name = if at == last { format!("At the end, after {}", t.w) } else { format!("After {}, before {}", t.w, p.t[at].w) };
            let (name, face) = match item.chosen.filter(|_| here).map(|c| &item.options[c]) {
                Some(c) => (format!("{c}. {name}"), zh::chars(c, &zh::syl(vx.env, c), vx.ruby)),
                None => (name, empty()),
            };
            let place = button()
                .class("w tap place zone")
                .class_if(here, "now")
                .id(format!("place-{at}"))
                .aria(name)
                .pressed(here)
                .attr("tabindex", if at == item.place.unwrap_or(1) { "0" } else { "-1" })
                .zone(format!("place-{at}"), move |e| e.payload.parse().ok().filter(|i| *i < n).map(|i| Msg::Put(i, at)))
                .on_click(Msg::Place(at))
                .kid(face);
            span().class("g").kid(word(t)).kid(place).kid(when(at == last, || span().class("pu").text("。")))
        });
        span()
            .class("line")
            .class_if(item.chosen.is_some() && item.place.is_none(), "where")
            .zh()
            .role("group")
            .attr("data-roving", "")
            .kids(groups)
    }

    fn answer(&self, vx: &Vx) -> Node<Msg> {
        let (item, p) = self.now();
        let at = item.place.filter(|at| p.gaps.contains(at)).unwrap_or(p.gaps[0]);
        let mark = |k: usize| if k == at { "hit" } else { "" };
        zh::line(&filled(p, &p.particle, at)).mark(&mark).view(vx).id("put")
    }

    fn lines(&self, vx: &Vx, told: bool, wrong: bool) -> Node<Msg> {
        let (item, p) = self.now();
        let line = |label: &'static str, particle: &str, at: usize, class: &'static str| {
            let mark = |k: usize| if k == at { class } else { "" };
            let line = zh::line(&filled(p, particle, at)).mark(&mark).plain().view(vx).class("small");
            div().class("said").kid(span().class("muted").text(label)).kid(line)
        };
        let also = p.gaps.iter().find(|g| told && Some(**g) != item.place && (!wrong || **g != p.gaps[0]));
        div()
            .class("lines")
            .kid(match item.given().filter(|_| wrong) {
                Some((particle, at)) => line("Your sentence:", particle, at, "miss").id("yours"),
                None => empty(),
            })
            .kid(also.map_or_else(empty, |g| line("Also right:", &p.particle, *g, "hit")))
    }

    fn ready(&self) -> Node<Msg> {
        let item = self.now().0;
        let note = match (item.chosen, item.place) {
            (Some(_), None) => "Now press the place where it goes.",
            (None, Some(_)) => "Now choose which one.",
            _ => "",
        };
        let check = btn("Check").class("go").id("check").key("go").hotkey("Enter").disabled(item.given().is_none()).on_click(Msg::Check);
        dock(note, vec![check])
    }

    fn verdict(&self) -> Node<Msg> {
        let (item, p) = self.now();
        let (form, place) = item.given().map_or((false, false), |(w, at)| (w == p.particle, p.gaps.contains(&at)));
        let head = match (form, place) {
            (true, true) => "Right",
            (true, false) => "Right word, wrong place",
            (false, true) => "Right place, wrong word",
            (false, false) => "Wrong word, wrong place",
        };
        verdict(form && place, head)
            .kid(el("p").kid(zh::mixed(&p.why)))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

ts_kit::applet!(App);
