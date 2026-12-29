use ts_kit::component::Make;
use ts_kit::packs::{ComponentPack, LexEntry, Radical, RadicalPack, WritingPack};
use ts_kit::prelude::*;

const FORMS: [(&str, u8); 11] = [
    ("⻎", 162),
    ("𥫗", 118),
    ("⺮", 118),
    ("⺼", 130),
    ("飠", 184),
    ("糹", 120),
    ("⻊", 157),
    ("礻", 113),
    ("衤", 145),
    ("牜", 93),
    ("罒", 122),
];
const MOST: usize = 4;
const ALSO_SIMPLIFIED: &str = "气";

#[derive(Clone)]
pub struct Filed {
    pub c: LexEntry,
    pub radical: Radical,
    pub rest: u8,
    pub make: Make,
    pub right: usize,
    glyphs: Rc<Glyphs>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub chosen: Option<usize>,
}

fn is_form(name: &str, r: &Radical) -> bool {
    r.c == name || r.forms.iter().any(|f| f == name) || FORMS.contains(&(name, r.n))
}

impl Filed {
    fn new(c: LexEntry, make: Make, pack: &RadicalPack, glyphs: Rc<Glyphs>) -> Option<Filed> {
        let (n, rest) = *pack.chars.get(&c.w)?;
        let radical = pack.radicals.iter().find(|r| r.n == n)?.clone();
        let names: BTreeSet<&str> = make.components.iter().map(|p| p.name.as_str()).collect();
        let right = make.components.iter().position(|p| is_form(&p.name, &radical))?;
        let others: usize = make.components.iter().enumerate().filter(|(i, _)| *i != right).map(|(_, p)| p.strokes.len()).sum();
        let whole = radical.c != ALSO_SIMPLIFIED
            && names.len() == make.components.len()
            && make.components.len() <= MOST
            && others == usize::from(rest)
            && others > 0;
        whole.then_some(Filed { c, radical, rest, make, right, glyphs })
    }
    pub fn name(&self, i: usize) -> &str {
        &self.make.components[i].name
    }
    fn part(&self, i: usize, on: Ink) -> Node<Of<Self>> {
        let own = &self.make.components[i].strokes;
        self.glyphs.face(&self.c.w, |_, k| if own.contains(&k) { on } else { Ink::Grid })
    }
}

impl Task for Filed {
    type Item = Item;
    type Act = usize;
    const META: Meta = Meta {
        no: 108,
        slug: "radical-lookup",
        title: "Find the radical",
        how: "Every character is filed in a dictionary under one of its components, the radical. The radical often says what kind of thing the character is about. Pick the picture that shows it in black.",
        packs: &["radicals", "writing", "components", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "A dictionary files each character under one of its components, the radical. Find it.";
    const SIGN: &'static str = "book";
    const SKILL: Skill = Skill::Recognise;
    const ROUND: usize = 8;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let pack = env.pack::<RadicalPack>("radicals")?;
        let glyphs = Rc::new(Glyphs::new(env)?);
        let makes: BTreeMap<String, String> = env.pack("strokes/parts")?;
        let written = env.pack::<WritingPack>("writing")?.chars;
        let more = env.pack::<ComponentPack>("components")?.chars;
        let more = more.into_iter().map(|c| LexEntry { w: c.c, zy: c.zy, py: c.py, en: c.en, pos: None, mw: vec![], audio: vec![] });
        let mut seen = BTreeSet::new();
        let of = |c: LexEntry| {
            let here = if env.online() { glyphs.exists(&c.w) } else { glyphs.has(&c.w) };
            let make = Make::of(makes.get(&c.w)?).filter(|_| here && seen.insert(c.w.clone()))?;
            Filed::new(c, make, &pack, glyphs.clone())
        };
        Ok(written.into_iter().chain(more).filter_map(of).collect())
    }
    fn id(&self) -> &str {
        &self.c.w
    }
    fn kind(&self) -> usize {
        usize::from(self.radical.n)
    }
    fn letters(&self) -> String {
        format!("{}{}{}", self.c.w, self.radical.c, self.c.en)
    }
    fn glyphs(&self) -> Option<&Rc<Glyphs>> {
        Some(&self.glyphs)
    }
    fn drawn(&self, _item: &Item) -> Vec<String> {
        vec![self.c.w.clone()]
    }
    fn fresh(&self, _rng: &mut Rng) -> Item {
        Item::default()
    }
    fn fits(&self, item: &Item) -> bool {
        item.chosen.is_none_or(|i| i < self.make.components.len())
    }
    fn act(&self, item: &mut Item, i: usize, _cx: &mut Cx<Of<Self>>) -> bool {
        item.chosen = Some(i).filter(|i| *i < self.make.components.len());
        item.chosen.is_some()
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.chosen.is_some()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let chosen = item.chosen.unwrap_or(0);
        Answer::new(chosen == self.right, self.name(chosen), self.name(self.right)).error(ErrorType::Form).word(&self.c.w)
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        const ASK: &str = "Which component is the radical?";
        let n = self.make.components.len();
        let mut list = options(ASK, RoundMsg::Do).cols(n as u8).chosen(item.chosen);
        for i in 0..n {
            let ink = if told.is_some() && i == self.right { Ink::Ok } else { Ink::Fg };
            list = list.add(format!("{} in {}", self.name(i), self.c.w), self.part(i, ink));
        }
        if told.is_some() {
            list = list.reveal(&[self.right]);
        }
        let head = zh::chars(&self.c.w, &zh::syl(vx.env, &self.c.w), vx.ruby_for(&self.c.w)).zh();
        div()
            .class("task")
            .kid(h2(ASK).class("ask"))
            .kid(div().class("char").kid(head).kid(p("").class("muted").kid(zh::mixed(&self.c.en))))
            .kid(list.view())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        let r = &self.radical;
        let form = if r.c == self.name(self.right) { String::new() } else { format!("The radical here is a form of {}. ", r.c) };
        let more = if self.rest == 1 { "1 more stroke".into() } else { format!("{} more strokes", self.rest) };
        format!("{form}{} is filed under {}, “{}”, with {more}.", self.c.w, r.c, r.en)
    }
    fn line(&self) -> Vec<Tok> {
        vec![Tok::new(self.c.w.as_str())]
    }
    fn meaning(&self) -> String {
        format!("{}. The radical is {}.", self.c.en, self.radical.c)
    }
}

pub type App = Rounds<Filed>;

ts_kit::applet!(App);
