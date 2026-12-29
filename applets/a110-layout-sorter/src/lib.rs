use ts_kit::packs::{CharInfo, ComponentPack, Layout};
use ts_kit::pad::Fetched;
use ts_kit::prelude::*;

const EACH: usize = 4;

pub struct Shape {
    pub id: &'static str,
    pub name: &'static str,
    pub why: &'static str,
    pub of: &'static [Layout],
}

pub const SHAPES: [Shape; 3] = [
    Shape { id: "beside", name: "Side by side", why: "Two components stand side by side.", of: &[Layout::LeftRight] },
    Shape { id: "above", name: "One above the other", why: "One component stands above the other.", of: &[Layout::TopBottom] },
    Shape {
        id: "around",
        name: "One around the other",
        why: "One component goes around the other.",
        of: &[Layout::FullEnclosure, Layout::HalfEnclosure],
    },
];

fn shape(id: &str) -> &'static Shape {
    SHAPES.iter().find(|s| s.id == id).unwrap_or(&SHAPES[0])
}

pub fn sides(ids: char) -> Option<&'static str> {
    Some(match ids {
        '⿴' => "all four sides",
        '⿵' => "the top and both sides",
        '⿶' => "the bottom and both sides",
        '⿷' => "the top, the left and the bottom",
        '⿸' => "the top and the left side",
        '⿹' => "the top and the right side",
        '⿺' => "the left side and the bottom",
        _ => return None,
    })
}

fn plan(id: &str) -> Node<Msg> {
    let boxes: &[[f32; 4]] = match id {
        "beside" => &[[2.0, 2.0, 15.0, 28.0], [19.0, 2.0, 15.0, 28.0]],
        "above" => &[[2.0, 2.0, 32.0, 12.0], [2.0, 18.0, 32.0, 12.0]],
        _ => &[[2.0, 2.0, 32.0, 28.0], [11.0, 10.0, 14.0, 12.0]],
    };
    svg(36.0, 32.0).class("plan").hidden_from_readers().kids(boxes.iter().map(|[x, y, w, h]| {
        let at = |name, v: &f32| (name, v.to_string());
        [at("x", x), at("y", y), at("width", w), at("height", h), ("rx", "2.5".into())]
            .into_iter()
            .fold(sv("rect"), |n, (name, v)| n.attr(name, v))
    }))
}

pub struct App {
    pub chars: Vec<CharInfo>,
    pub now: Sorting,
    next: Sorting,
    glyphs: Glyphs,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Into(usize),
    Strokes(Fetched),
    Next,
}

impl App {
    pub fn of(&self, c: &str) -> Option<&CharInfo> {
        self.chars.iter().find(|i| i.c == c)
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let env = cx.env.clone();
        let groups = SHAPES.map(|s| s.id.to_string()).to_vec();
        let mut of: Vec<(String, usize)> = vec![];
        for (g, id) in groups.iter().enumerate() {
            let mut fit: Vec<&CharInfo> = self.chars.iter().filter(|c| shape(id).of.contains(&c.layout)).collect();
            cx.rng.shuffle(&mut fit);
            let level = |c: &CharInfo| env.words.iter().filter(|w| w.w.contains(&c.c)).map(|w| w.level).min().unwrap_or(9);
            fit.sort_by_cached_key(|c| match past.get(&c.c) {
                Some(n) if *n < 0 => (*n, 0),
                None => (0, level(c)),
                Some(n) => (1 + *n, 0),
            });
            of.extend(fit.iter().take(EACH).map(|c| (c.c.clone(), g)));
        }
        cx.rng.shuffle(&mut of);
        self.next = Sorting::new(groups, of, cx.now);
        self.load(cx, &self.next);
        self.load(cx, &self.missed(cx.now));
    }

    fn missed(&self, now: f64) -> Sorting {
        Sorting::new(self.now.groups.clone(), self.now.missed(), now)
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &Sorting) {
        cx.letters(of.run.ids.concat());
        self.glyphs.gather(of.run.ids.iter().map(String::as_str), cx, Msg::Strokes);
    }

    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        if self.now.go_on(cx) {
            self.prepare(cx);
        }
    }
    fn put(&mut self, group: usize, cx: &mut Cx<Msg>) {
        let Some(s) = self.now.put(group, cx) else { return };
        let of = |g: usize| self.now.groups[g].clone();
        let right = of(self.now.right[self.now.run.marks.len() - 1]);
        let r = Scored::new(s.id.as_str()).right(s.right).error((!s.right).then_some(ErrorType::Form)).ms(s.ms);
        cx.result(r.word(&s.id).skill(Skill::Recognise).with("chosen", of(group)).with("expected", right));
        if self.now.goes_on() {
            self.go_on(cx);
        }
    }

    fn face(&self, c: &str, told: bool) -> Node<Msg> {
        let info = self.of(c).filter(|_| told);
        let parts = info.zip(self.glyphs.get(c)).and_then(|(i, g)| written::of(i, &written::remade(i, g))).unwrap_or_default();
        self.glyphs.face(c, |_, i| match parts.iter().position(|own| own.contains(&i)) {
            Some(p) if p % 2 == 0 => Ink::Accent,
            _ => Ink::Fg,
        })
    }

    fn meaning(&self, vx: &Vx, c: &str) -> Node<Msg> {
        let Some(i) = self.of(c) else { return empty() };
        let reading = if vx.ruby.always() == Ruby::Zhuyin { &i.zy } else { &i.py };
        p("").kid(zh::mixed(&format!("{}, {reading}: {}", i.c, i.en)))
    }

    pub fn reach(&self, c: &str) -> Node<Msg> {
        let around = self.of(c).and_then(|i| Some((i.parts.first()?, sides(i.ids.chars().next()?)?)));
        around.map_or_else(empty, |(part, sides)| {
            p("").kid(zh::mixed(&format!("{} covers {sides}.", if part.c == "气" { "The outer component" } else { &part.c })))
        })
    }

    fn dock(&self, vx: &Vx) -> Node<Msg> {
        let s = &self.now;
        let last = if s.run.is_last() { "See the result" } else { "Next" };
        match (s.chosen, s.last()) {
            (Some(_), _) => verdict(Told::Bad, shape(&s.groups[s.group()]).why)
                .kid(self.meaning(vx, s.run.id()))
                .kid(self.reach(s.run.id()))
                .next(last, Msg::Next)
                .view(),
            (None, Some(c)) => {
                let v = verdict(Told::Ok, "That was right").kid(self.meaning(vx, c)).kid(self.reach(c));
                if s.run.stage == Stage::Told { v.next(last, Msg::Next).view() } else { v.view() }
            }
            (None, None) => dock("Look for the components and where they stand.", vec![]),
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 110,
        slug: "layout-sorter",
        title: "Sort by structure",
        how: "Characters are built from components. Look at how the components stand, and press the group that fits. A component that covers only two or three sides also counts as around. You can also drag the character there.",
        packs: &["components", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "sorting", "told", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut chars = cx.env.pack::<ComponentPack>("components")?.chars;
        chars.retain(|c| SHAPES.iter().any(|s| s.of.contains(&c.layout)));
        if SHAPES.iter().any(|s| !chars.iter().any(|c| s.of.contains(&c.layout))) {
            return Err(Fault::pack("components", "a group has no characters"));
        }
        let mut app = App { chars, now: Sorting::default(), next: Sorting::default(), glyphs: Glyphs::new(&cx.env)? };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Sorting>(v).ok()) {
            let known = |s: &Sorting| {
                let fits = |(c, g): (&String, &usize)| app.of(c).is_some_and(|i| shape(&s.groups[*g]).of.contains(&i.layout));
                s.run.ids.iter().zip(&s.right).all(fits)
            };
            if s.fits() && known(&s) {
                app.now = s;
                app.now.run.resume(cx.now);
                app.load(cx, &app.now);
            }
        }
        if matches!(app.now.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                self.now = std::mem::take(&mut self.next);
                self.now.run.resume(cx.now);
            }
            Msg::OnlyMissed => self.now = self.missed(cx.now),
            Msg::Into(g) => self.put(g, cx),
            Msg::Strokes(f) => {
                let _ = self.glyphs.take(f);
            }
            Msg::Next => self.go_on(cx),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.now.run.stage {
            Stage::Idle => start("Sort characters by how their components are arranged.", Msg::Start).sign("layout").view(),
            Stage::Done => {
                let row = |(c, g): (String, usize)| {
                    div()
                        .class("row grow")
                        .kid(span().class("tile still mini").kid(self.face(&c, true)))
                        .kid(span().class("grow").text(shape(&self.now.groups[g]).name))
                };
                end(&self.now.run, Msg::Start)
                    .review("Look at these again", self.now.missed().into_iter().map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            _ => {
                let group = |id: &String| {
                    let name = shape(id).name;
                    Group { name: name.into(), head: span().class("plans").kid(plan(id)).kid(span().text(name)) }
                };
                let groups = self.now.groups.iter().map(group).collect();
                self.now.view("How do the components stand?", |c, told| self.face(c, told), groups, Msg::Into, self.dock(vx))
            }
        }
    }

    fn state(&self) -> &'static str {
        match self.now.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "sorting",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(self.now)
    }
}

ts_kit::applet!(App);
