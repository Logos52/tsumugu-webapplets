use ts_kit::packs::{DrillPack, Substitution, text};
use ts_kit::prelude::*;

const EACH: usize = 4;

#[derive(Clone, Debug)]
pub struct Swap {
    pub id: String,
    pub set: usize,
    pub nth: usize,
    pub of: Rc<Substitution>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub options: Vec<usize>,
    pub chosen: Option<usize>,
}

impl Swap {
    fn word(&self, i: usize) -> Tok {
        match i {
            0 => self.of.t[self.of.slot].clone(),
            i => Tok { r: self.of.t[self.of.slot].r, ..Tok::new(self.of.cues[i - 1].w.as_str()) },
        }
    }
    pub fn places(&self) -> bool {
        self.nth == 1
    }
    fn with(&self, i: usize) -> Vec<Tok> {
        let mut t = self.of.t.clone();
        t[self.of.slot] = self.word(i);
        t
    }
    fn en(&self, i: usize) -> &str {
        if i == 0 { &self.of.en } else { &self.of.cues[i - 1].en }
    }
    pub fn is_right(&self, item: &Item) -> bool {
        match item.chosen {
            Some(i) if self.places() => i == self.of.slot,
            Some(i) => item.options.get(i) == Some(&self.nth),
            None => false,
        }
    }
    fn say(&self, w: &str) -> String {
        let mut t = self.of.t.clone();
        t[self.of.slot] = Tok::new(w);
        text(&t)
    }

    fn row(&self, item: &Item, vx: &Vx) -> Node<Of<Self>> {
        let last = self.of.t.len() - 1;
        let syl = zh::in_line(vx.env, &self.of.t, |_| true);
        let n = self.of.t.iter().enumerate().filter(|(_, t)| !t.is_punct()).map(|(i, t)| {
            let gloss = vx.env.gloss(t);
            let name = if gloss.is_empty() { t.w.clone() } else { format!("{}, {gloss}", t.w) };
            button()
                .class("tile")
                .id(format!("word-{i}"))
                .aria(name)
                .hotkey((i + 1).to_string())
                .on_click(RoundMsg::Do(i))
                .zone(format!("word-{i}"), move |_| Some(RoundMsg::Do(i)))
                .class_if(item.chosen == Some(i), "on")
                .kid(zh::chars(&t.w, &syl[i], vx.ruby_for(&t.w)).zh())
        });
        let end = when(self.of.t[last].is_punct(), || span().class("pu").zh().text(self.of.t[last].w.clone()));
        div().class("row").role("group").aria("The words of the sentence").kids(n).kid(end)
    }
}

impl Task for Swap {
    type Item = Item;
    type Act = usize;
    const META: Meta = Meta {
        no: 44,
        slug: "substitution-drill",
        title: "Swap the word",
        how: "One sentence, one word changes. First find the word that the new one replaces. Then read each new meaning and pick the word that fits, as fast as you can.",
        packs: &["drills"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "The sentence stays the same and one word changes. Find its place, then swap in the next one, and the next.";
    const SIGN: &'static str = "swap";
    const SKILL: Skill = Skill::Produce;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let sets = env.pack::<DrillPack>("drills")?.substitution.into_iter().map(Rc::new).enumerate();
        let of = |(set, of): (usize, Rc<Substitution>)| {
            (1..=of.cues.len().min(EACH)).map(move |nth| Swap { id: format!("{}/{nth}", of.id), set, nth, of: of.clone() })
        };
        Ok(sets.flat_map(of).collect())
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        self.set
    }
    fn letters(&self) -> String {
        format!("{}{}", text(&self.of.t), self.of.cues.iter().map(|c| c.w.as_str()).collect::<String>())
    }
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        in_order(all, past, rng, 3)
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        if self.places() {
            return Item::default();
        }
        let mut wrong: Vec<usize> = (0..=self.of.cues.len()).filter(|i| *i != self.nth && *i + 1 != self.nth).collect();
        rng.shuffle(&mut wrong);
        wrong.truncate(3);
        Item { options: pick::mix(rng, self.nth, wrong).0, chosen: None }
    }
    fn fits(&self, item: &Item) -> bool {
        let n = if self.places() { self.of.t.len() } else { item.options.len() };
        self.places() == item.options.is_empty()
            && item.options.iter().all(|i| *i <= self.of.cues.len())
            && (self.places() || item.options.contains(&self.nth))
            && item.chosen.is_none_or(|i| i < n)
    }
    fn act(&self, item: &mut Item, i: usize, _cx: &mut Cx<Of<Self>>) -> bool {
        item.chosen = Some(i);
        self.fits(item)
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.chosen.is_some()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let right = self.is_right(item);
        let new = self.word(self.nth);
        let chosen = match item.chosen {
            Some(i) if self.places() => {
                let mut t = self.of.t.clone();
                t[i] = new.clone();
                text(&t)
            }
            Some(i) => self.say(&self.word(item.options[i]).w),
            None => String::new(),
        };
        let error = if self.places() { ErrorType::Order } else { ErrorType::Meaning };
        Answer::new(right, chosen, text(&self.with(self.nth))).error(error).word(&new.w).focus("new", "new")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let slot = self.of.slot;
        let mark = |class: &'static str| move |k: usize| if k == slot { class } else { "" };
        let new = || zh::line(&self.with(self.nth)).mark(&mark("hit")).view(vx).id("new");
        let en = p(self.en(self.nth).to_string()).class("meaning");
        if self.places() {
            let word = self.word(1);
            let part = div().class("tile").kid(zh::chars(&word.w, &vx.env.lex.syllables(&word), vx.ruby).zh()).drag("new");
            let part = div().class("add").kid(part).kid(p(vx.env.gloss(&word)).class("muted"));
            return match told {
                None => div()
                    .class("task")
                    .kid(h2("Which word does this one replace?").class("ask"))
                    .kid(part)
                    .kid(self.row(item, vx))
                    .kid(p(self.of.en.clone()).class("means")),
                Some(_) => div().class("task").kid(h2("The new sentence").class("ask")).kid(div().class("model").kid(new())).kid(en),
            };
        }
        let mut list = options("Which word fits now?", RoundMsg::Do).chosen(item.chosen);
        for i in &item.options {
            let t = self.word(*i);
            list = list.word(&t.w, &vx.env.lex.syllables(&t), vx.ruby_for(&t.w));
        }
        if told.is_some() {
            let right: Vec<usize> = (0..item.options.len()).filter(|i| item.options[*i] == self.nth).collect();
            list = list.reveal(&right);
        }
        let line = if told.is_some() { new() } else { zh::line(&self.with(self.nth - 1)).mark(&mark("swap")).view(vx).id("old") };
        div()
            .class("task")
            .kid(h2(if told.is_some() { "The new sentence" } else { "Change one word to say this" }).class("ask"))
            .kid(en)
            .kid(div().class("model").kid(line))
            .kid(list.view())
    }
    fn why(&self, item: &Item, right: bool) -> String {
        let (new, old) = (self.word(self.nth), self.word(self.nth - 1));
        if right {
            return String::new();
        }
        if self.places() {
            return format!("{} takes the place of {}. The rest stays the same.", new.w, old.w);
        }
        let chosen = item.chosen.map(|i| self.en(item.options[i]).to_string()).unwrap_or_default();
        format!("With your word it says: {chosen}")
    }
    fn line(&self) -> Vec<Tok> {
        self.with(self.nth)
    }
    fn meaning(&self) -> String {
        self.en(self.nth).to_string()
    }
}

pub type App = Rounds<Swap>;

ts_kit::applet!(App);
