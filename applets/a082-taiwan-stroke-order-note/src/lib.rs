use ts_kit::packs::{LexEntry, RegionNote, WritingPack};
use ts_kit::pad::{SIDE, full};
use ts_kit::prelude::*;

const ROUND: usize = 6;

pub const MAINLAND: [(&str, &str); 13] = [
    ("必", "1 2 3 5 4"),
    ("馬", "2 1 3 4 5 6 7 8 9 10"),
    ("及", "1 2+3 4"),
    ("成", "1 2 3 4 6 5"),
    ("我", "1 2 3 4 5 7 6"),
    ("里", "1 2 3 4 6 5 7"),
    ("黑", "1 2 3 4 5 7 6 8 9 10 11 12"),
    ("長", "2 1 3 4 5 6 7 8"),
    ("出", "2 3 1 4 5"),
    ("母", "1 2 3 5 4"),
    ("再", "1 2 3 5 4 6"),
    ("忙", "1 3 2 4 5 6"),
    ("學", "5 6 7 8 1 2 3 4 9 10 11 12 13 14 15 16"),
];

pub fn mainland(c: &str) -> Option<Vec<Vec<usize>>> {
    let (_, text) = MAINLAND.iter().find(|(o, _)| *o == c)?;
    text.split(' ').map(|s| s.split('+').map(|n| n.parse::<usize>().ok()?.checked_sub(1)).collect()).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fork {
    pub at: usize,
    pub before: Vec<usize>,
    pub taiwan: Vec<usize>,
    pub mainland: Vec<usize>,
}

pub fn fork(order: &[Vec<usize>]) -> Fork {
    let at = order.iter().enumerate().position(|(i, s)| s[..] != [i]).unwrap_or(0);
    Fork { at, before: (0..at).collect(), taiwan: vec![at], mainland: order[at].clone() }
}

fn in_order(g: &Glyph, order: &[Vec<usize>]) -> Option<Rc<Glyph>> {
    let mut data = g.data.clone();
    data.strokes = order.iter().map(|s| s.iter().map(|i| g.data.strokes[*i].as_str()).collect::<Vec<_>>().join(" ")).collect();
    data.medians = order.iter().map(|s| s.iter().flat_map(|i| g.data.medians[*i].clone()).collect()).collect();
    Glyph::new(&g.c, data)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    turned: Vec<bool>,
    given: Option<usize>,
}

pub struct App {
    pub run: Run,
    pub next: Vec<String>,
    pub turned: Vec<bool>,
    pub given: Option<usize>,
    pub players: Option<[Player; 2]>,
    region: Vec<RegionNote>,
    chars: BTreeMap<String, LexEntry>,
    moe: String,
    glyphs: Glyphs,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Pick(usize),
    Again,
    Next,
}

impl App {
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record(&cx.store, cx.env.meta.slug);
        let mut all: Vec<String> = self.region.iter().map(|r| r.c.clone()).collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|c| past.get(c).copied().unwrap_or(0));
        all.truncate(ROUND);
        self.next = all;
    }
    fn begin(&mut self, of: Vec<String>, cx: &mut Cx<Msg>) {
        self.turned = of.iter().map(|_| cx.rng.below(2) == 1).collect();
        self.run = Run::start(of, cx.now);
        (self.given, self.players) = (None, None);
    }
    pub fn right(&self) -> usize {
        usize::from(self.turned.get(self.run.at()).copied().unwrap_or(false))
    }
    pub fn glyph(&self) -> Option<Rc<Glyph>> {
        self.glyphs.get(self.run.id())
    }
    fn both(&self) -> Option<[Player; 2]> {
        let (g, order) = (self.glyph()?, mainland(self.run.id())?);
        let at = fork(&order).at;
        let there = in_order(&g, &order)?;
        Some([g, there].map(|g| {
            let mut p = Player::new(g);
            p.show(at);
            p
        }))
    }
    fn write(&mut self, cx: &mut Cx<Msg>) {
        self.players = self.both();
        for p in self.players.iter_mut().flatten() {
            if cx.still {
                p.show(p.glyph.count());
            } else {
                p.play(cx.now);
            }
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 82,
        slug: "taiwan-stroke-order-note",
        title: "Taiwan stroke order",
        how: "In a few characters Taiwan and mainland China write the strokes in a different order. Each picture shows one stroke in blue. Press the picture with the stroke that comes next in Taiwan. Then both orders are written side by side.",
        packs: &["writing", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "prompt", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: WritingPack = cx.env.pack("writing")?;
        let mut app = App {
            run: Run::default(),
            next: vec![],
            turned: vec![],
            given: None,
            players: None,
            region: pack.region,
            chars: pack.chars.into_iter().map(|e| (e.w.clone(), e)).collect(),
            moe: pack.moe_url,
            glyphs: Glyphs::new(&cx.env)?,
        };
        app.region.retain(|r| mainland(&r.c).is_some() && app.glyphs.get(&r.c).is_some());
        if app.region.is_empty() {
            return Err(Fault::pack("writing", "it has no character whose order differs"));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.turned.len() == s.run.ids.len()
            && s.run.ids.iter().all(|c| app.region.iter().any(|r| r.c == *c))
        {
            (app.run, app.turned, app.given) = (s.run, s.turned, s.given);
            app.run.resume(cx.now);
            if app.run.stage == Stage::Told {
                app.players = app.both();
                app.players.iter_mut().flatten().for_each(|p| p.show(p.glyph.count()));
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
                let of = std::mem::take(&mut self.next);
                self.begin(of, cx);
            }
            Msg::OnlyMissed => {
                let of = self.run.missed().into_iter().map(String::from).collect();
                self.begin(of, cx);
            }
            Msg::Pick(i) if self.run.stage == Stage::Ask => {
                let right = i == self.right();
                self.given = Some(i);
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, if i == 0 { "opt-0" } else { "opt-1" });
                let mut r = Scored::new(self.run.id()).right(right).skill(Skill::Write).ms(ms).word(self.run.id());
                if !right {
                    r = r.error(ErrorType::Order);
                }
                cx.result(r);
                self.write(cx);
                cx.focus("next");
            }
            Msg::Pick(_) => {}
            Msg::Again => self.write(cx),
            Msg::Next => {
                (self.given, self.players) = (None, None);
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                let why = "Tsumugu teaches the order that schools in Taiwan use. In most characters mainland China writes the same order. In a few it doesn't.";
                start(why, Msg::Start).sign("pen").view()
            }
            Stage::Done => {
                let rows = self.run.missed().into_iter().filter_map(|c| self.chars.get(c)).map(|e| screen::word_row(vx, &e.w, &e.en));
                let moe = p("The order of every character in Taiwan: ")
                    .class("muted")
                    .kid(link("Ministry of Education", self.moe.clone()))
                    .kid(text("."));
                end(&self.run, Msg::Start).review("Look at these again", rows.collect()).only_missed(Msg::OnlyMissed).kid(moe).view()
            }
            stage => self.question(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "prompt",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), turned: self.turned.clone(), given: self.given })
    }

    fn animating(&self) -> bool {
        self.players.iter().flatten().any(|p| p.playing)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.players.iter_mut().flatten().for_each(|p| {
            p.tick(cx.now);
        });
    }
}

impl App {
    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let c = self.run.id();
        let (Some(g), Some(order)) = (self.glyph(), mainland(c)) else { return empty() };
        let f = fork(&order);
        let (en, syl) = self.chars.get(c).map_or_else(Default::default, |e| {
            let tok = Tok { zy: Some(e.zy.clone()), py: Some(e.py.clone()), ..Tok::new(c) };
            (e.en.clone(), vx.env.lex.syllables(&tok))
        });
        let prompt = div().class("prompt").kid(zh::cells(c, &syl, vx.ruby.always()).class("small")).kid(span().class("en").text(en));
        let ask = if f.at == 0 { "Which stroke comes first in Taiwan?" } else { "Which stroke comes next in Taiwan?" };
        let mut list = options("Which stroke", Msg::Pick).chosen(self.given);
        for i in 0..2 {
            let here = i == self.right();
            let picture = match &self.players {
                Some(p) if told => order_of(&p[usize::from(!here)], f.at),
                _ => canvas(SIDE, SIDE, still(&g, &f, if here { &f.taiwan } else { &f.mainland })),
            };
            let place = if here { "Taiwan" } else { "Mainland China" };
            let name = if told { place.to_string() } else { format!("Picture {}", i + 1) };
            let label = span().class("where").text(if told { place } else { "\u{a0}" });
            list = list.add(name, span().class("col").kid(picture.class("order").hidden_from_readers()).kid(label));
        }
        if told {
            list = list.reveal(&[self.right()]);
        }
        let notes = self.region.iter().find(|r| r.c == c).filter(|_| told).map_or_else(empty, |r| {
            let line = |place: &'static str, text: &str| p("").kid(el("b").text(place)).kid(zh::mixed(text));
            let mut notes = [line("Taiwan: ", &r.taiwan), line("Mainland China: ", &r.mainland)];
            notes.rotate_left(self.right());
            div().class("notes").kids(notes)
        });
        let body = div().class("scene").kid(h2(ask).class("ask")).kid(prompt).kid(div().class("pair").kid(list.view())).kid(notes);
        screen::scene(self.run.strip(), body, self.foot(told))
    }

    fn foot(&self, told: bool) -> Node<Msg> {
        if !told {
            return dock("Press the picture whose blue stroke is correct.", vec![]);
        }
        let right = self.given == Some(self.right());
        verdict(right, if right { "Right" } else { "That is the order in mainland China" })
            .button(btn("Play again").class("btn").id("again").hotkey("r").on_click(Msg::Again))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }
}

fn order_of(p: &Player, at: usize) -> Node<Msg> {
    let g = &p.glyph;
    let mut ops = g.all(full(), Ink::Grid);
    ops.extend(p.draw(full(), Ink::Fg, Ink::Fg));
    if p.part(at) > 0.0 {
        ops.push(g.part(at, p.part(at), full(), Ink::Accent));
    }
    canvas(SIDE, SIDE, ops)
}

fn still(g: &Glyph, f: &Fork, next: &[usize]) -> Vec<Draw> {
    let ink = |i: usize| match i {
        _ if next.contains(&i) => 2,
        _ if f.before.contains(&i) => 1,
        _ => 0,
    };
    let of = |k: usize, with: Ink| (0..g.count()).filter(move |i| ink(*i) == k).map(move |i| g.stroke(i, full(), with));
    of(0, Ink::Grid).chain(of(1, Ink::Fg)).chain(of(2, Ink::Accent)).collect()
}

ts_kit::applet!(App);
