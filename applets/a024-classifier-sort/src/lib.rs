use ts_kit::packs::{ClassifiedNoun, Classifier, ClassifierPack, PicturePack};
use ts_kit::prelude::*;

const GROUPS: usize = 3;
const EACH: usize = 4;
const FEWEST: usize = 3;
const GENERAL: &str = "個";

pub struct App {
    pub pack: ClassifierPack,
    pub now: Sorting,
    next: Sorting,
    pictures: BTreeMap<String, Rc<str>>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Into(usize),
    Next,
}

impl App {
    pub fn noun(&self, w: &str) -> Option<&ClassifiedNoun> {
        self.pack.nouns.iter().find(|n| n.w == w)
    }
    pub fn classifier(&self, w: &str) -> Option<&Classifier> {
        self.pack.classifiers.iter().find(|c| c.w == w)
    }
    fn of(&self, c: &str) -> impl Iterator<Item = &ClassifiedNoun> {
        self.pack.nouns.iter().filter(move |n| n.accept.first().is_some_and(|a| a == c))
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let score = |w: &str| past.get(w).copied().unwrap_or(0).clamp(-2, 2);
        let mut all: Vec<(i32, u64, &str)> = self
            .pack
            .classifiers
            .iter()
            .map(|c| c.w.as_str())
            .filter(|c| *c != GENERAL && self.of(c).count() >= FEWEST)
            .map(|c| (self.of(c).map(|n| score(&n.w)).sum(), cx.rng.next_u64(), c))
            .collect();
        all.sort();
        let mut groups: Vec<String> = vec![];
        for (_, _, c) in all {
            let clear = |c: &str, others: &[String]| self.of(c).filter(|n| !n.accept.iter().any(|a| a != c && others.contains(a))).count();
            let with: Vec<String> = groups.iter().cloned().chain([c.to_string()]).collect();
            if groups.len() < GROUPS && with.iter().all(|g| clear(g, &with) >= FEWEST) {
                groups = with;
            }
        }
        let mut of: Vec<(String, usize)> = vec![];
        for (i, g) in groups.iter().enumerate() {
            let mut nouns: Vec<&ClassifiedNoun> = self.of(g).filter(|n| !n.accept[1..].iter().any(|a| groups.contains(a))).collect();
            cx.rng.shuffle(&mut nouns);
            nouns.sort_by_key(|n| score(&n.w));
            of.extend(nouns.into_iter().take(EACH).map(|n| (n.w.clone(), i)));
        }
        cx.rng.shuffle(&mut of);
        cx.letters(of.iter().map(|o| o.0.as_str()).chain(groups.iter().map(String::as_str)).collect::<String>());
        self.next = Sorting::new(groups, of, cx.now);
    }

    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        if self.now.go_on(cx) {
            self.prepare(cx);
        }
    }

    fn put(&mut self, group: usize, cx: &mut Cx<Msg>) {
        let expected = self.now.groups.get(self.now.group()).cloned().unwrap_or_default();
        let Some(s) = self.now.put(group, cx) else { return };
        let r = Scored::new(s.id.as_str()).right(s.right).error((!s.right).then_some(ErrorType::Meaning)).ms(s.ms);
        cx.result(r.word(&s.id).skill(Skill::Recognise).with("chosen", self.now.groups[group].clone()).with("expected", expected));
        if self.now.goes_on() {
            self.go_on(cx);
        }
    }

    fn face(&self, vx: &Vx, w: &str) -> Node<Msg> {
        if w != self.now.run.id() {
            return zh::chars(w, &zh::syl(vx.env, w), Ruby::None).zh();
        }
        let picture = self.noun(w).and_then(|n| n.picture.as_ref()).and_then(|p| self.pictures.get(p));
        span()
            .class("thing")
            .kid(picture.map_or_else(empty, |svg| picture_of(svg)))
            .kid(zh::chars(w, &zh::syl(vx.env, w), vx.ruby_for(w)).zh())
            .kid(span().class("en").text(self.noun(w).map_or(String::new(), |n| n.en.clone())))
    }

    fn reason(&self, w: &str) -> Node<Msg> {
        let Some(n) = self.noun(w) else { return empty() };
        let c = self.classifier(&n.accept[0]);
        let is = c.map(|c| format!("{} is {}.", c.w, c.en)).unwrap_or_default();
        p("").kid(zh::mixed(n.exception.as_ref().unwrap_or(&is)))
    }

    fn dock(&self, vx: &Vx) -> Node<Msg> {
        let s = &self.now;
        let last = if s.run.is_last() { "See the result" } else { "Next" };
        let said = |w: &str| {
            let c = self.noun(w).map_or("", |n| n.accept[0].as_str());
            let parts = ["一", c, w];
            let syl: Vec<Syl> = parts.iter().flat_map(|w| zh::syl(vx.env, w)).collect();
            let syl = zh::as_said(&parts.concat(), &syl);
            let from = |n: usize| parts[..n].iter().map(|p| p.chars().count()).sum::<usize>();
            let word = |(n, p): (usize, &&str)| zh::chars(p, syl.get(from(n)..from(n + 1)).unwrap_or(&[]), vx.ruby).zh();
            let en = self.noun(w).map_or(String::new(), |n| n.en.clone());
            let phrase = span().class("line small").kids(parts.iter().enumerate().map(word));
            div().class("row").kid(phrase).kid(span().class("en").text(en))
        };
        match (s.chosen, s.last()) {
            (Some(_), _) => {
                let w = s.run.id();
                verdict(Told::Bad, "Not quite").kid(said(w)).kid(self.reason(w)).next(last, Msg::Next).view()
            }
            (None, Some(w)) => {
                let v = verdict(Told::Ok, "That was right").kid(said(w)).kid(self.reason(w));
                if s.run.stage == Stage::Told { v.next(last, Msg::Next).view() } else { v.view() }
            }
            (None, None) => dock("Think of the shape, or of what kind of thing it is.", vec![]),
        }
    }
}

fn picture_of<M>(svg: &Rc<str>) -> Node<M> {
    picture(svg.clone(), "")
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 24,
        slug: "classifier-sort",
        title: "Sort by measure word",
        how: "Things that share a measure word have something in common: they are flat, or long, or they are animals. Put each thing with the measure word that counts it. You can also drag it there.",
        packs: &["classifiers", "pictures"],
        states: &["idle", "sorting", "told", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut pack: ClassifierPack = cx.env.pack("classifiers")?;
        pack.nouns.retain(|n| !n.accept.is_empty());
        let pictures = cx.env.pack::<PicturePack>("pictures")?.pictures.into_iter().map(|(k, p)| (k, p.svg.into())).collect();
        let mut app = App { pack, now: Sorting::default(), next: Sorting::default(), pictures };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Sorting>(v).ok()) {
            let known = |s: &Sorting| s.run.ids.iter().zip(&s.right).all(|(w, g)| app.noun(w).is_some_and(|n| n.accept[0] == s.groups[*g]));
            if s.fits() && known(&s) {
                app.now = s;
                app.now.run.resume(cx.now);
            }
        }
        if matches!(app.now.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
            if app.next.groups.len() < GROUPS {
                return Err(Fault::pack("classifiers", "it has too few things to count"));
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                self.now = std::mem::take(&mut self.next);
                self.now.run.resume(cx.now);
            }
            Msg::OnlyMissed => self.now = Sorting::new(self.now.groups.clone(), self.now.missed(), cx.now),
            Msg::Into(g) => self.put(g, cx),
            Msg::Next => self.go_on(cx),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.now.run.stage {
            Stage::Idle => {
                start("Flat things, long things, animals: each kind has its own measure word. Sort the things by it.", Msg::Start)
                    .sign("sort")
                    .view()
            }
            Stage::Done => {
                let row = |(w, g): (String, usize)| {
                    let c = self.now.groups[g].clone();
                    let en = self.noun(&w).map_or(String::new(), |n| n.en.clone());
                    screen::word_row(vx, &w, &format!("{en}, counted with {c}"))
                };
                end(&self.now.run, Msg::Start)
                    .review("Look at these again", self.now.missed().into_iter().map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            _ => {
                let group = |c: &String| {
                    let shape = self.classifier(c).map_or(String::new(), |c| c.shape.clone());
                    let head = span()
                        .class("counter")
                        .kid(zh::chars(c, &zh::syl(vx.env, c), vx.ruby_for(c)).zh())
                        .kid(span().class("shape").text(shape.clone()));
                    Group { name: format!("{c}, {shape}").into(), head }
                };
                let groups = self.now.groups.iter().map(group).collect();
                self.now.view("Which measure word counts it?", |w, _| self.face(vx, w), groups, Msg::Into, self.dock(vx))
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
