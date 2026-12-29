pub mod frame;
pub mod written;

use frame::{Area, spots, way};
use ts_kit::component::when_written;
use ts_kit::gaps::{Gaps, GapsMsg};
use ts_kit::packs::{CharInfo, ComponentPack, PartRole};
use ts_kit::pad::{Fetched, SIDE, full};
use ts_kit::prelude::*;

const ROUND: usize = 8;
const BANK: usize = 6;
const LEAD: f64 = 350.0;
const RATE: f32 = 1.4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub bank: Vec<String>,
    pub gaps: Gaps,
}

impl Item {
    pub fn placed(&self) -> Vec<Option<&str>> {
        self.gaps.fill.iter().map(|f| f.map(|i| self.bank[i].as_str())).collect()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub pack: Vec<CharInfo>,
    base: BTreeMap<String, String>,
    pub run: Run,
    pub items: Vec<Item>,
    next: Vec<Item>,
    glyphs: Glyphs,
    pub player: Option<Player>,
    order: Vec<Vec<usize>>,
    lead: f64,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Tap(usize),
    Cell(usize),
    Put(usize, usize),
    Out(usize),
    Check,
    Strokes(Fetched),
    Again,
    Next,
}

impl App {
    fn of(&self, id: &str) -> Option<&CharInfo> {
        self.pack.iter().find(|c| c.c == id)
    }
    pub fn now(&self) -> (&Item, &CharInfo) {
        let item = &self.items[self.run.at()];
        (item, self.of(&item.id).unwrap_or(&self.pack[0]))
    }
    fn base<'a>(&'a self, part: &'a str) -> &'a str {
        self.base.get(part).map_or(part, String::as_str)
    }

    pub fn others(&self, c: &CharInfo, at: usize) -> Vec<(u8, &str)> {
        let spot = spots(way(c))[at];
        let mut out: BTreeMap<&str, u8> = BTreeMap::new();
        for d in &self.pack {
            for (i, p) in d.parts.iter().enumerate().filter(|(i, _)| spot.takes(spots(way(d))[*i])) {
                if p.c == c.c || c.parts.iter().any(|own| self.base(&own.c) == self.base(&p.c)) {
                    continue;
                }
                let twin = way(d) == way(c) && i == at && (0..c.parts.len()).all(|k| k == at || c.parts[k].c == d.parts[k].c);
                let score = if twin { 2 } else { u8::from(p.role == c.parts[at].role) };
                let best = out.entry(&p.c).or_default();
                *best = score.max(*best);
            }
        }
        out.into_iter().map(|(p, n)| (n, p)).collect()
    }
    fn item(&self, c: &CharInfo, rng: &mut Rng) -> Item {
        let mut bank: Vec<String> = c.parts.iter().map(|p| p.c.clone()).collect();
        let n = c.parts.len();
        for k in 0..BANK - n {
            let mut all = self.others(c, k % n);
            all.retain(|(_, p)| bank.iter().all(|b| self.base(b) != self.base(p)));
            rng.shuffle(&mut all);
            if let Some((_, p)) = all.iter().max_by_key(|a| a.0) {
                bank.push(p.to_string());
            }
        }
        rng.shuffle(&mut bank);
        Item { id: c.c.clone(), gaps: Gaps::new(n, (0..bank.len()).collect()), bank }
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let level = |c: &CharInfo| env.words.iter().filter(|w| w.w.contains(&c.c)).map(|w| w.level).min().unwrap_or(9);
        let mut all: Vec<&CharInfo> = self.pack.iter().collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|c| match past.get(&c.c) {
            Some(n) if *n < 0 => (*n, 0, 0, 0),
            None => (0, level(c), c.parts.len(), c.rest / 3),
            Some(n) => (1 + *n, 0, 0, 0),
        });
        let next: Vec<Item> = all.into_iter().take(ROUND).map(|c| self.item(c, &mut cx.rng)).collect();
        cx.letters(next.iter().flat_map(|i| i.bank.iter().chain([&i.id])).map(String::as_str).collect::<String>());
        self.gather(&next, cx);
        self.next = next;
    }
    fn gather(&self, items: &[Item], cx: &mut Cx<Msg>) {
        self.glyphs.gather(items.iter().map(|i| i.id.as_str()), cx, Msg::Strokes);
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.player = None;
        self.run = Run::start(items.iter().map(|i| i.id.clone()).collect(), cx.now);
        self.items = items;
    }

    fn write(&mut self, play: bool, cx: &mut Cx<Msg>) {
        let c = self.now().1.clone();
        self.player = self.glyphs.get(&c.c).map(|g| written::remade(&c, g)).and_then(|g| {
            self.order = written::of(&c, &g)?;
            let mut p = Player::new(g);
            p.speed = RATE;
            Some(p)
        });
        self.lead = cx.now + LEAD;
        if let Some(p) = &mut self.player {
            if play && !cx.still { p.play(cx.now) } else { p.show(p.glyph.count()) }
        }
    }

    fn set(&mut self, m: GapsMsg, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask {
            return;
        }
        let at = self.run.at();
        let gaps = &mut self.items[at].gaps;
        if let GapsMsg::Out(w) = m
            && let Some(g) = gaps.fill.iter().position(|f| *f == Some(w))
        {
            gaps.active = g;
        }
        gaps.update(m, cx);
        let full = gaps.is_full();
        match m {
            GapsMsg::Word(_) | GapsMsg::Put(..) if full => cx.focus("check"),
            GapsMsg::Out(w) => cx.focus(format!("word-{w}")),
            _ => {}
        }
    }

    fn check(&mut self, cx: &mut Cx<Msg>) {
        let (item, c) = self.now();
        if self.run.stage != Stage::Ask || !item.gaps.is_full() {
            return;
        }
        let chosen: Vec<&str> = item.placed().into_iter().flatten().collect();
        let error = wrong(&chosen, c);
        let r = Scored::new(c.c.as_str())
            .right(error.is_none())
            .error(error)
            .word(&c.c)
            .skill(Skill::Produce)
            .with("chosen", chosen.concat())
            .with("expected", c.parts.iter().map(|p| p.c.as_str()).collect::<String>());
        let mark = if error.is_none() { Mark::Right } else { Mark::Wrong };
        let ms = self.run.judge(cx, mark, "frame");
        cx.result(r.ms(ms));
        self.write(true, cx);
        cx.focus("next");
    }
}

fn wrong(chosen: &[&str], c: &CharInfo) -> Option<ErrorType> {
    let mut want: Vec<&str> = c.parts.iter().map(|p| p.c.as_str()).collect();
    if want == chosen {
        return None;
    }
    let mut have = chosen.to_vec();
    want.sort_unstable();
    have.sort_unstable();
    Some(if want == have { ErrorType::Order } else { ErrorType::Form })
}

fn fits(item: &Item, c: &CharInfo) -> bool {
    let n = item.bank.len();
    item.gaps.fill.len() == c.parts.len()
        && item.gaps.active < c.parts.len()
        && item.gaps.bank.iter().chain(item.gaps.fill.iter().flatten()).all(|i| *i < n)
        && c.parts.iter().all(|p| item.bank.contains(&p.c))
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 105,
        slug: "build-a-character",
        title: "Build a character",
        how: "You see what a character means and how it sounds. Choose its parts, and press Check. Press a part again to take it back. Then watch how the parts are written, one after another.",
        packs: &["components", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "building", "told", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: ComponentPack = cx.env.pack("components")?;
        let base = pack.parts.iter().flat_map(|p| p.forms.iter().map(|f| (f.clone(), p.c.clone()))).collect();
        let chars: Vec<CharInfo> = pack.chars.into_iter().filter(|c| c.parts.len() == spots(way(c)).len()).collect();
        if chars.is_empty() {
            return Err(Fault::pack("components", "it has no characters with their parts"));
        }
        let mut app = App {
            pack: chars,
            base,
            run: Run::default(),
            items: vec![],
            next: vec![],
            glyphs: Glyphs::new(&cx.env)?,
            player: None,
            order: vec![],
            lead: 0.0,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(|i| &i.id).eq(&s.run.ids)
            && s.items.is_empty() == (s.run.stage == Stage::Idle)
            && s.items.iter().all(|i| app.of(&i.id).is_some_and(|c| fits(i, c)))
            && (s.run.stage != Stage::Told || s.items[s.run.at()].gaps.is_full())
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            app.gather(&app.items, cx);
            if app.run.stage == Stage::Told {
                app.write(false, cx);
            }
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
                let missed: Vec<CharInfo> = self.run.missed().into_iter().filter_map(|id| self.of(id).cloned()).collect();
                let mut items: Vec<Item> = missed.iter().map(|c| self.item(c, &mut cx.rng)).collect();
                cx.rng.shuffle(&mut items);
                self.begin(items, cx);
            }
            Msg::Tap(i) => {
                let used = self.run.stage == Stage::Ask && self.now().0.gaps.used(i);
                self.set(if used { GapsMsg::Out(i) } else { GapsMsg::Word(i) }, cx);
            }
            Msg::Cell(g) => self.set(GapsMsg::Gap(g), cx),
            Msg::Put(g, i) => self.set(GapsMsg::Put(g, i), cx),
            Msg::Out(i) => self.set(GapsMsg::Out(i), cx),
            Msg::Check => self.check(cx),
            Msg::Strokes(f) => {
                let here = self.run.stage == Stage::Told && self.player.is_none() && self.now().0.id == f.c;
                if self.glyphs.take(f).is_ok() && here {
                    self.write(true, cx);
                }
            }
            Msg::Again => self.write(true, cx),
            Msg::Next => {
                self.player = None;
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Put a character together from its parts.", Msg::Start).sign("blocks").view(),
            Stage::Done => {
                let row = |id: &str| {
                    let c = self.of(id)?;
                    let parts: Vec<&str> = c.parts.iter().map(|p| p.c.as_str()).collect();
                    Some(
                        div()
                            .class("again")
                            .kid(span().class("big").zh().text(c.c.clone()))
                            .kid(span().text(format!("{}, {}", reading(c, vx), c.en)))
                            .kid(span().class("muted").zh().text(parts.join(" + "))),
                    )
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
            Stage::Ask => "building",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), items: self.items.clone() })
    }

    fn animating(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.playing)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(p) = &mut self.player {
            if p.playing && cx.now < self.lead {
                p.play(cx.now);
            } else {
                p.tick(cx.now);
            }
        }
    }
}

fn reading(c: &CharInfo, vx: &Vx) -> String {
    if vx.ruby.always() == Ruby::Zhuyin { c.zy.clone() } else { c.py.clone() }
}
fn spread([x0, y0, x1, y1]: Area) -> String {
    let p = |n: f32, px: i8| format!("calc({:.1}% {px:+}px)", n * 100.0).replace('+', "+ ").replace("-4", "- 4");
    format!("left:{};top:{};width:{};height:{}", p(x0, 2), p(y0, 2), p(x1 - x0, -4), p(y1 - y0, -4))
}
fn stretch([x0, y0, x1, y1]: Area) -> String {
    format!("transform:translate({:.1}%,{:.1}%) scale({:.3},{:.3})", x0 * 100.0, y0 * 100.0, x1 - x0, y1 - y0)
}

impl App {
    fn exercise(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (_, c) = self.now();
        let body = div()
            .class("scene top")
            .kid(
                div()
                    .class("cue")
                    .kid(h2("Which parts make this character?").class("ask"))
                    .kid(el("p").class("means").text(c.en.clone()))
                    .kid(el("p").class("sound").attr("lang", "zh-Latn").text(reading(c, vx))),
            )
            .kid(div().class("bench").kid(if told { self.whole(c) } else { self.frame() }).kid(if told {
                self.parts(c)
            } else {
                self.bank()
            }));
        screen::scene(self.run.strip(), body, if told { self.verdict() } else { self.ready() })
    }

    fn whole(&self, c: &CharInfo) -> Node<Msg> {
        let em = match &self.player {
            Some(p) => {
                let name = span().class("sr").zh().text(c.c.clone());
                div().class("em").kid(name).kid(canvas(SIDE, SIDE, self.written(p)).hidden_from_readers())
            }
            None => div().class("em").kid(span().class("ink").zh().text(c.c.clone())),
        };
        div().class("frame").class("told").id("frame").key("frame").kid(em)
    }

    fn writing(&self) -> Option<usize> {
        let p = self.player.as_ref().filter(|p| p.playing && p.place() > 0.0)?;
        self.order.iter().position(|own| own.contains(&p.done()))
    }

    fn written(&self, p: &Player) -> Vec<Draw> {
        let (now, at, g) = (self.writing(), full(), &p.glyph);
        let own = |i: usize| now.is_some_and(|k| self.order[k].contains(&i));
        let mut ops = g.all(at, Ink::Line);
        ops.extend((0..p.done()).map(|i| g.stroke(i, at, if own(i) { Ink::Accent } else { Ink::Fg })));
        if p.playing && p.part(p.done()) > 0.0 {
            ops.push(g.part(p.done(), p.part(p.done()), at, Ink::Accent));
        }
        ops
    }

    fn frame(&self) -> Node<Msg> {
        let (item, c) = self.now();
        let (way, placed) = (way(c), item.placed());
        let cells = frame::cells(way, &placed);
        let bank = item.bank.len();
        let names = spots(way).iter().zip(&placed).map(|(s, p)| format!("{}: {}.", s.name(), p.unwrap_or("empty"))).collect::<Vec<_>>();
        let places = cells.iter().enumerate().map(|(g, cell)| {
            let full = item.gaps.fill[g].is_some();
            let name = format!("{}, {}", spots(way)[g].name(), if full { "filled" } else { "empty" });
            div()
                .class("place zone")
                .class_if(full, "full")
                .class_if(!full && item.gaps.active == g, "now")
                .key(format!("p{g}"))
                .id(format!("place-{g}"))
                .role("group")
                .aria(name)
                .style(spread(*cell))
                .zone(format!("place-{g}"), move |e| e.payload.parse().ok().filter(|i| *i < bank).map(|i| Msg::Put(g, i)))
                .on_click(Msg::Cell(g))
        });
        let inks = placed.iter().enumerate().filter_map(|(g, p)| {
            let p = (*p)?;
            let ink = span().class("ink").zh().key(format!("i{g}")).attr("data-part", p.to_string()).hidden_from_readers();
            Some(ink.style(stretch(frame::ink(way, g, p, cells[g]))))
        });
        div()
            .class("frame")
            .id("frame")
            .key("frame")
            .kid(span().class("sr").kid(zh::mixed(&names.join(" "))))
            .kid(div().class("em").kids(places).kids(inks))
    }

    fn bank(&self) -> Node<Msg> {
        let item = self.now().0;
        let n = item.bank.len();
        div()
            .class("bank zone")
            .id("bank")
            .role("group")
            .aria("Parts to use")
            .zone("bank", move |e| e.payload.parse().ok().filter(|i| *i < n).map(Msg::Out))
            .kids(item.bank.iter().enumerate().map(|(i, p)| {
                let used = item.gaps.used(i);
                button()
                    .class("tile part")
                    .class_if(used, "in")
                    .id(format!("word-{i}"))
                    .key(format!("t{i}"))
                    .zh()
                    .aria(p.clone())
                    .pressed(used)
                    .attr("data-hotkey", (i + 1).to_string())
                    .drag(i.to_string())
                    .on_click(Msg::Tap(i))
                    .text(p.clone())
            }))
    }

    fn parts(&self, c: &CharInfo) -> Node<Msg> {
        let placed = self.now().0.placed();
        let now = self.writing();
        let rows = c.parts.iter().enumerate().map(|(i, p)| {
            let role = match p.role {
                PartRole::Meaning => "Meaning",
                PartRole::Sound => "Sound",
                PartRole::Form => "Shape",
            };
            let role = match self.player.as_ref().and_then(|_| self.order.get(i)) {
                Some(own) => format!("{role}, {}", when_written(own, &self.order)),
                None => role.to_string(),
            };
            div()
                .class("row")
                .class_if(now == Some(i), "writing")
                .kid(span().class("glyph").zh().text(p.c.clone()))
                .kid(div().kid(span().class("role").text(role)).kid(el("p").kid(zh::mixed(&p.note))))
        });
        let missed = placed.iter().zip(&c.parts).any(|(a, b)| *a != Some(b.c.as_str()));
        div().class("parts").id("parts").kids(rows).kid(when(missed, || {
            let yours = placed.iter().enumerate().map(|(i, p)| {
                let ok = *p == Some(c.parts[i].c.as_str());
                span().class("glyph").class_if(!ok, "bad").text(p.unwrap_or("").to_string())
            });
            div().class("yours").id("yours").kid(span().class("muted").text("You chose:")).kid(span().class("glyphs").zh().kids(yours))
        }))
    }

    fn ready(&self) -> Node<Msg> {
        let gaps = &self.now().0.gaps;
        let full = gaps.is_full();
        let note = if gaps.fill.iter().any(Option::is_some) { "Press a part again to take it back." } else { "" };
        dock(note, vec![btn("Check").class("go").id("check").key("go").hotkey("Enter").disabled(!full).on_click(Msg::Check)])
    }

    fn verdict(&self) -> Node<Msg> {
        let (item, c) = self.now();
        let chosen: Vec<&str> = item.placed().into_iter().flatten().collect();
        let error = wrong(&chosen, c);
        let same = chosen.iter().zip(&c.parts).filter(|(a, b)| **a == b.c).count();
        let head = match error {
            None => "Right".to_string(),
            Some(ErrorType::Order) => "Right parts, wrong places".to_string(),
            Some(_) if same > 0 => format!("{same} of {} parts right", c.parts.len()),
            Some(_) => "Not these parts".to_string(),
        };
        let again = when(self.player.is_some(), || btn("Watch again").class("btn").id("again").hotkey("w").on_click(Msg::Again));
        verdict(error.is_none(), head).button(again).next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
