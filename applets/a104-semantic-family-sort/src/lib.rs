use ts_kit::packs::{ComponentPack, Family, LexEntry};
use ts_kit::pad::Fetched;
use ts_kit::prelude::*;

const GROUPS: usize = 3;
const EACH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sign {
    pub part: &'static str,
    pub forms: &'static [&'static str],
    pub name: &'static str,
}

pub const SIGNS: [Sign; 9] = [
    Sign { part: "氵", forms: &["氵"], name: "Water" },
    Sign { part: "言", forms: &["言"], name: "Speech" },
    Sign { part: "心", forms: &["忄", "心"], name: "Heart and mind" },
    Sign { part: "扌", forms: &["扌"], name: "Hand" },
    Sign { part: "木", forms: &["木"], name: "Tree and wood" },
    Sign { part: "艹", forms: &["艹"], name: "Plants" },
    Sign { part: "口", forms: &["口"], name: "Mouth" },
    Sign { part: "女", forms: &["女"], name: "Woman" },
    Sign { part: "食", forms: &["飠", "食"], name: "Food" },
];

pub fn sign(part: &str) -> Option<&'static Sign> {
    SIGNS.iter().find(|s| s.part == part)
}

pub fn strokes_of(g: &Glyph, s: &Sign) -> Vec<usize> {
    let whole = |c: &&ts_kit::component::Component| s.forms.contains(&c.name.as_str());
    match g.make.components.iter().find(whole) {
        Some(c) => c.strokes.clone(),
        None if g.c == "桌" => (6..g.count()).collect(),
        None => vec![],
    }
}

pub struct App {
    pub families: Vec<Family>,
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
    fn entry(&self, w: &str) -> Option<(&Family, &LexEntry)> {
        self.families.iter().find_map(|f| Some((f, f.members.iter().find(|m| m.w == w)?)))
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let score = |w: &str| past.get(w).copied().unwrap_or(0);
        let mut families: Vec<(i32, u64, &Family)> =
            self.families.iter().map(|f| (f.members.iter().map(|m| score(&m.w).clamp(-2, 2)).sum(), cx.rng.next_u64(), f)).collect();
        families.sort_by_cached_key(|(s, r, _)| (*s, *r));
        let mut of: Vec<(String, usize)> = vec![];
        let mut groups: Vec<String> = vec![];
        for (_, _, f) in families.into_iter().take(GROUPS) {
            let mut members: Vec<&LexEntry> = f.members.iter().collect();
            cx.rng.shuffle(&mut members);
            members.sort_by_cached_key(|m| score(&m.w));
            of.extend(members.iter().take(EACH).map(|m| (m.w.clone(), groups.len())));
            groups.push(f.part.clone());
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
        let r = Scored::new(s.id.as_str()).right(s.right).error((!s.right).then_some(ErrorType::Meaning)).ms(s.ms);
        cx.result(r.word(&s.id).skill(Skill::Recognise).with("chosen", of(group)).with("expected", right));
        if self.now.goes_on() {
            self.go_on(cx);
        }
    }

    fn face(&self, w: &str, told: bool) -> Node<Msg> {
        let own = match (told, self.glyphs.get(w), self.entry(w).and_then(|(f, _)| sign(&f.part))) {
            (true, Some(g), Some(s)) => strokes_of(&g, s),
            _ => vec![],
        };
        self.glyphs.face(w, |_, i| if own.contains(&i) { Ink::Accent } else { Ink::Fg })
    }

    fn meaning(&self, vx: &Vx, w: &str) -> Node<Msg> {
        self.entry(w).map_or_else(empty, |(_, m)| screen::word_row(vx, &m.w, &m.en))
    }

    fn sign_of(&self, w: &str) -> Node<Msg> {
        let Some((f, _)) = self.entry(w) else { return empty() };
        let name = sign(&f.part).map_or("", |s| s.name).to_lowercase();
        let form = self.glyphs.get(w).and_then(|g| {
            let own = strokes_of(&g, sign(&f.part)?);
            g.make.components.iter().find(|c| c.strokes == own).map(|c| c.name.clone())
        });
        let part = form.unwrap_or_else(|| f.part.clone());
        p("").kid(zh::mixed(&format!("{part} stands for {name}.")))
    }

    fn dock(&self, vx: &Vx) -> Node<Msg> {
        let s = &self.now;
        let last = if s.run.is_last() { "See the result" } else { "Next" };
        match (s.chosen, s.last()) {
            (Some(_), _) => {
                let w = s.run.id();
                verdict(Told::Bad, "Not this one. Look at the blue component")
                    .kid(self.sign_of(w))
                    .kid(self.meaning(vx, w))
                    .next(last, Msg::Next)
                    .view()
            }
            (None, Some(w)) => {
                let v = verdict(Told::Ok, "That was right").kid(self.meaning(vx, w)).kid(self.sign_of(w));
                if s.run.stage == Stage::Told { v.next(last, Msg::Next).view() } else { v.view() }
            }
            (None, None) => dock("Which part of the character gives you a hint?", vec![]),
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 104,
        slug: "semantic-family-sort",
        title: "Sort by meaning",
        how: "One component of the character hints at what the character is about. Find it, and press the group that fits. You can also drag the character there.",
        packs: &["components", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "sorting", "told", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = "";

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut families = cx.env.pack::<ComponentPack>("components")?.families;
        families.retain(|f| sign(&f.part).is_some() && !f.members.is_empty());
        if families.len() < GROUPS {
            return Err(Fault::pack("components", "it has too few families of characters"));
        }
        let mut app = App { families, now: Sorting::default(), next: Sorting::default(), glyphs: Glyphs::new(&cx.env)? };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Sorting>(v).ok()) {
            let known =
                |s: &Sorting| s.run.ids.iter().zip(&s.right).all(|(w, g)| app.entry(w).is_some_and(|(f, _)| f.part == s.groups[*g]));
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
            Stage::Idle => {
                start("One component hints at what a character is about. Sort the characters by it.", Msg::Start).sign("sort").view()
            }
            Stage::Done => {
                let row = |(w, _): (String, usize)| {
                    let small = span().class("tile still mini").kid(self.face(&w, true));
                    div().class("row grow").kid(small).kid(self.meaning(vx, &w))
                };
                end(&self.now.run, Msg::Start)
                    .review("Look at these again", self.now.missed().into_iter().map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            _ => {
                let group = |part: &String| {
                    let name = sign(part).map_or("", |s| s.name);
                    Group { name: name.into(), head: span().text(name) }
                };
                let groups = self.now.groups.iter().map(group).collect();
                self.now.view("What is this character about?", |w, told| self.face(w, told), groups, Msg::Into, self.dock(vx))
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
