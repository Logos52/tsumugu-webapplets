use ts_kit::packs::{DrillPack, SentencePack, bare, text};
use ts_kit::prelude::*;

const LANES: [(&str, Role); 6] = [
    ("Who", Role::Subject),
    ("When", Role::Time),
    ("Where", Role::Place),
    ("How", Role::Manner),
    ("Does", Role::Verb),
    ("What", Role::Object),
];

#[derive(Clone, Debug)]
pub struct Rail {
    pub id: String,
    pub t: Vec<Tok>,
    pub en: String,
    pub parts: Vec<(usize, Vec<Tok>)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub gaps: Gaps,
    pub laid: Vec<Option<usize>>,
}

fn parts(t: &[Tok]) -> Option<Vec<(usize, Vec<Tok>)>> {
    let words: Vec<&Tok> = t.iter().filter(|t| !t.is_punct()).collect();
    let lane = |k: usize| {
        let role = words[k..].iter().find(|t| t.r != Some(Role::Marker))?.r?;
        LANES.iter().position(|l| l.1 == role)
    };
    let mut out: Vec<(usize, Vec<Tok>)> = vec![];
    for (k, w) in words.iter().enumerate() {
        let goes = k > 0 && ["去", "來", "到"].contains(&words[k - 1].w.as_str());
        let lane = lane(k).map(|l| if goes && l == LANES.len() - 1 { l - 1 } else { l })?;
        match out.last_mut() {
            Some(last) if last.0 == lane => last.1.push((*w).clone()),
            Some(last) if last.0 > lane => return None,
            _ => out.push((lane, vec![(*w).clone()])),
        }
    }
    let ends = t.last().is_some_and(|t| t.w == "。") && t.iter().filter(|t| t.is_punct()).count() == 1;
    (ends && out.len() >= 4).then_some(out)
}

impl Rail {
    fn new(id: &str, t: &[Tok], en: &str) -> Option<Rail> {
        Some(Rail { id: id.into(), t: t.to_vec(), en: en.into(), parts: parts(t)? })
    }
    pub fn right(&self) -> Vec<Option<usize>> {
        (0..LANES.len()).map(|lane| self.parts.iter().position(|p| p.0 == lane)).collect()
    }
    fn said(&self, of: &[Option<usize>]) -> String {
        of.iter().flatten().map(|i| text(&self.parts[*i].1)).collect()
    }
}

impl Task for Rail {
    type Item = Item;
    type Act = GapsMsg;
    const META: Meta = Meta {
        no: 73,
        slug: "word-order-rail",
        title: "Word order",
        how: "Every part of a Chinese sentence has its lane. Press a lane and then the part that goes there, or drag the part into its lane. Some lanes stay empty.",
        packs: &["sentences", "drills"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Chinese keeps one order: who, when, where, how, does, what. Put each part of the sentence in its lane.";
    const SIGN: &'static str = "lanes";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let short = env.pack::<SentencePack>("sentences")?.sentences;
        let long = env.pack::<DrillPack>("drills")?.expansion;
        let mut all: Vec<Rail> = short.iter().filter_map(|s| Rail::new(&s.id, &s.t, &s.en)).collect();
        all.extend(long.iter().filter_map(|e| e.steps.last().and_then(|s| Rail::new(&e.id, &s.t, &s.en))));
        Ok(all)
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        usize::from(self.parts.iter().any(|p| p.0 == 3))
    }
    fn letters(&self) -> String {
        text(&self.t)
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let mut bank: Vec<usize> = (0..self.parts.len()).collect();
        for _ in 0..9 {
            rng.shuffle(&mut bank);
            if !bank.is_sorted() {
                break;
            }
        }
        Item { gaps: Gaps::new(LANES.len(), bank), laid: vec![] }
    }
    fn fits(&self, item: &Item) -> bool {
        let n = self.parts.len();
        let ok = |of: &[Option<usize>]| of.iter().flatten().all(|i| *i < n);
        let g = &item.gaps;
        g.bank.len() == n
            && g.bank.iter().all(|i| *i < n)
            && g.fill.len() == LANES.len()
            && g.active < LANES.len()
            && ok(&g.fill)
            && ok(&item.laid)
    }
    fn act(&self, item: &mut Item, act: GapsMsg, cx: &mut Cx<Of<Self>>) -> bool {
        item.gaps.update(act, cx);
        if self.ready(item) {
            cx.focus("check");
        }
        false
    }
    fn ready(&self, item: &Item) -> bool {
        (0..self.parts.len()).all(|i| item.gaps.used(i))
    }
    fn judge(&self, item: &mut Item) -> Answer {
        item.laid = item.gaps.fill.clone();
        item.gaps.fill = self.right();
        Answer::new(item.laid == self.right(), self.said(&item.laid), self.said(&self.right()))
            .error(ErrorType::Order)
            .focus("rail", "rail")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let right = self.right();
        let face = |i: usize| {
            let toks = &self.parts[i].1;
            let node = zh::line(toks).plain().view(vx);
            Face { name: text(toks).into(), node, role: None, mark: None }
        };
        let rail = div()
            .class("rails")
            .class_if(told.is_none() && self.parts.iter().any(|p| text(&p.1).chars().count() > 3), "long")
            .id("rail")
            .role("group")
            .aria("The lanes")
            .kids(LANES.iter().enumerate().map(|(g, (name, _))| {
                let moved = told.is_some() && right[g].is_some() && item.laid.get(g) != Some(&right[g]);
                let slot = item.gaps.gap(g, name, told.is_none(), |i| face(i).mark(told.map(|_| !moved)), RoundMsg::Do);
                div().class("lane").class_if(told.is_some() && right[g].is_none(), "unused").kid(span().class("name").text(*name)).kid(slot)
            }));
        div()
            .class("task")
            .kid(h2(if told == Some(false) { "The right order" } else { "Put each part in its lane" }).class("ask"))
            .kid(p(self.en.clone()).class("meaning"))
            .kid(rail)
            .kid(match told {
                None => item.gaps.bank_view(true, face, RoundMsg::Do),
                Some(_) => div().class("read").kid(zh::line(&self.t).view(vx)),
            })
    }
    fn note(&self, item: &Item) -> String {
        match LANES.len() - self.parts.len() {
            _ if self.ready(item) => "",
            0 => "",
            1 => "One lane stays empty.",
            _ => "Two lanes stay empty.",
        }
        .into()
    }
    fn why(&self, item: &Item, right: bool) -> String {
        let want = self.right();
        let off = (0..LANES.len()).find(|g| want[*g].is_some() && item.laid.get(*g) != Some(&want[*g]));
        match off.filter(|_| !right) {
            None => "Who, when, where, how, does, what.".into(),
            Some(0) => format!("{} says who, so it comes first.", bare(&self.parts[0].1)),
            Some(g) => {
                let i = want[g].unwrap_or(0);
                let says = ["who", "when", "where", "how or with whom", "what is done", "what it is done to"][g];
                format!("{} says {says}. It comes after {}.", bare(&self.parts[i].1), bare(&self.parts[i.max(1) - 1].1))
            }
        }
    }
    fn line(&self) -> Vec<Tok> {
        self.t.clone()
    }
    fn meaning(&self) -> String {
        self.en.clone()
    }
}

pub type App = Rounds<Rail>;

ts_kit::applet!(App);
