use ts_kit::packs::{BookPicture, Picture, PicturePack};
use ts_kit::prelude::*;

const OTHERS: usize = 3;

const NEAR: usize = 2;

const KINDS: [&str; 11] = [
    "茶 咖啡 水 牛奶 果汁",
    "麵包 雞蛋 魚 蘋果 香蕉",
    "書 信 照片 筆 書包",
    "桌子 椅子 床 門 燈",
    "衣服 褲子 鞋子 帽子 傘 書包",
    "電腦 手機 電視 時鐘",
    "車子 公車 火車 飛機 腳踏車",
    "貓 狗 鳥 魚",
    "花 樹 房子 鳥",
    "碗 筷子 刀 杯子",
    "鑰匙 時鐘 手機 門",
];

const COULD_BE: [&str; 3] = ["杯子 茶 咖啡", "杯子 水 牛奶 果汁", "車子 公車 火車"];

fn together(sets: &[&str], a: &str, b: &str) -> bool {
    sets.iter().any(|s| [a, b].iter().all(|w| s.split(' ').any(|x| x == *w)))
}

fn could_be(a: &str, b: &str) -> bool {
    together(&COULD_BE[..1], a, b) || (together(&COULD_BE[1..], a, b) && [a, b].iter().any(|w| ["杯子", "車子"].contains(w)))
}

#[derive(Clone, Debug)]
pub enum Art {
    Drawn(Rc<str>),
    Painted(String),
}

#[derive(Clone, Debug)]
pub struct Shown {
    pub word: Word,
    pub art: Art,
    pub alt: String,
    pub set: String,
    pub not: Vec<String>,
    pub line: Vec<Tok>,
    pub new: bool,
}

impl Shown {
    fn may_stand_beside(&self, o: &Shown) -> bool {
        let (a, b) = (&self.word.w, &o.word.w);
        a != b && !could_be(a, b) && !self.not.contains(b) && !o.not.contains(a)
    }
    fn is_like(&self, o: &Shown) -> bool {
        if self.set.is_empty() { together(&KINDS, &self.word.w, &o.word.w) } else { self.set == o.set }
    }
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub id: String,
    pub word: Word,
    pub way: Option<bool>,
    pub all: Rc<Vec<Shown>>,
    pub gallery: Rc<Gallery>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub named: bool,
    pub of: Vec<String>,
    pub chosen: Option<usize>,
    pub voice: Voice,
    #[serde(skip)]
    pub speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Act {
    Play,
    Pick(usize),
    Sound(Sound),
}

fn sound(s: Sound) -> RoundMsg<Act> {
    RoundMsg::Do(Act::Sound(s))
}

impl Seen {
    fn clip(&self, item: &Item, env: &Env) -> Option<Clip> {
        env.say(item.voice, &self.word)
    }
    fn say(&self, item: &mut Item, cx: &mut Cx<Of<Self>>, late: bool) {
        let Some(clip) = self.clip(item, &cx.env) else { return };
        let play = Play::one(clip);
        item.speaker.play(cx, if late { play.after_the_answer() } else { play }, sound);
    }
    fn at(&self, w: &str) -> Option<&Shown> {
        self.all.iter().find(|p| p.word.w == w)
    }
    fn me(&self) -> &Shown {
        self.at(&self.word.w).unwrap_or(&self.all[0])
    }
    fn face(&self, p: &Shown, alt: &str) -> Node<Of<Self>> {
        let art = match &p.art {
            Art::Drawn(svg) => Some(svg.clone()),
            Art::Painted(id) => self.gallery.get(id),
        };
        art.map_or_else(empty, |art| picture(art, alt.to_string()))
    }
}

fn drawn(env: &Env) -> Result<Vec<Shown>, Fault> {
    let find = |w: &str| {
        let known = env.everyday().iter().find(|x| x.w == w).or_else(|| env.word(w)).cloned();
        known.or_else(|| env.fill(&VocabItem { id: w.into(), hanzi: w.into(), ..VocabItem::default() }))
    };
    let of = |p: Picture| {
        let word = find(&p.w?)?;
        let line = vec![Tok::new(word.w.as_str())];
        Some(Shown { word, art: Art::Drawn(p.svg.into()), alt: p.alt, set: String::new(), not: vec![], line, new: false })
    };
    Ok(env.pack::<PicturePack>("pictures")?.pictures.into_values().filter_map(of).collect())
}

fn painted(env: &Env) -> Vec<Shown> {
    if env.page.is_empty() {
        return vec![];
    }
    let of = |(p, word): (BookPicture, Word)| {
        let (line, new) = (env.toks(&word.w), word.lesson.is_some_and(|l| l.lesson == env.from));
        Shown { word, art: Art::Painted(p.id), alt: p.alt, set: p.set, not: p.not, line, new }
    };
    env.pictures().into_iter().map(of).collect()
}

impl Task for Seen {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 9,
        slug: "picture-word-card",
        title: "Pick the picture",
        how: "Read or hear a word and pick its picture. The other way round, look at a picture and pick its word. There is no English, so the word goes straight to the thing.",
        packs: &["pictures", "book1"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "A word and four pictures, or a picture and four words. No English in between.";
    const SIGN: &'static str = "eye";
    const SKILL: Skill = Skill::Recognise;
    const ROUND: usize = 10;
    const HEARD: bool = true;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let own = painted(env);
        let all = Rc::new(if own.len() > OTHERS { own } else { drawn(env)? });
        let gallery = Rc::new(Gallery::default());
        let of =
            |id: String, p: &Shown, way: Option<bool>| Seen { id, word: p.word.clone(), way, all: all.clone(), gallery: gallery.clone() };
        let tasks = |p: &Shown| match &p.art {
            Art::Drawn(_) => vec![of(p.word.w.clone(), p, None)],
            Art::Painted(id) => vec![of(id.clone(), p, Some(false)), of(format!("{id}, its word"), p, Some(true))],
        };
        Ok(if all.len() > OTHERS { all.iter().flat_map(tasks).collect() } else { vec![] })
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn letters(&self) -> String {
        self.all.iter().map(|p| p.word.w.as_str()).collect()
    }
    fn choose(all: &[Self], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<usize> {
        let mut of: Vec<usize> = (0..all.len()).filter(|i| all[*i].way == Some(false)).collect();
        if of.is_empty() {
            return spread(all, past, rng, Self::ROUND);
        }
        rng.shuffle(&mut of);
        of.sort_by_cached_key(|i| (!all[*i].me().new, need(past, &all[*i].id).min(need(past, &all[*i + 1].id))));
        of.truncate(Self::ROUND / 2);
        rng.shuffle(&mut of);
        let mut words: Vec<usize> = of.iter().map(|i| i + 1).collect();
        rng.shuffle(&mut words);
        if of.last().map(|i| i + 1) == words.first().copied() {
            words.rotate_left(1);
        }
        of.extend(words);
        of
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let me = self.me();
        let mut others: Vec<&Shown> = self.all.iter().filter(|p| me.may_stand_beside(p)).collect();
        rng.shuffle(&mut others);
        let (mut near, far): (Vec<&Shown>, Vec<&Shown>) = others.into_iter().partition(|p| me.is_like(p));
        let more = near.split_off(near.len().min(NEAR));
        near.extend(far.into_iter().chain(more));
        let others = near.into_iter().take(OTHERS).map(|p| p.word.w.clone()).collect();
        Item {
            named: self.way.unwrap_or(rng.below(3) == 0),
            of: pick::mix(rng, self.word.w.clone(), others).0,
            voice: Voice::turn(rng.below(Voice::COUNT)),
            ..Item::default()
        }
    }
    fn fits(&self, item: &Item) -> bool {
        item.of.contains(&self.word.w) && item.of.iter().all(|w| self.at(w).is_some()) && item.chosen.is_none_or(|c| c < item.of.len())
    }
    fn clips(&self, item: &Item, env: &Env) -> Option<Vec<Clip>> {
        Some(self.clip(item, env).into_iter().collect())
    }
    fn gallery(&self) -> Option<&Rc<Gallery>> {
        Some(&self.gallery)
    }
    fn shown(&self, item: &Item) -> Vec<String> {
        let painted = |w: &String| match &self.at(w)?.art {
            Art::Painted(id) => Some(id.clone()),
            Art::Drawn(_) => None,
        };
        item.of.iter().filter(|w| !item.named || **w == self.word.w).filter_map(painted).collect()
    }
    fn opened(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        if !item.named {
            self.say(item, cx, false);
        }
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Play => self.say(item, cx, false),
            Act::Pick(i) => item.chosen = Some(i).filter(|i| *i < item.of.len()),
            Act::Sound(s) => {
                item.speaker.hear(&s);
            }
        }
        item.chosen.is_some()
    }
    fn told(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        if item.named {
            self.say(item, cx, true);
        }
    }
    fn after(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) {
        match act {
            Act::Play => self.say(item, cx, false),
            Act::Sound(s) => {
                item.speaker.hear(&s);
            }
            Act::Pick(_) => {}
        }
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.chosen.is_some()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let chosen = item.chosen.map_or("", |i| item.of[i].as_str());
        Answer::new(chosen == self.word.w, chosen, self.word.w.as_str()).error(ErrorType::Meaning).word(&self.word.w)
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let ask = if item.named { "Which word is it?" } else { "Which picture is it?" };
        let mut list = options(ask, |i| RoundMsg::Do(Act::Pick(i))).cols(2).chosen(item.chosen);
        for (i, w) in item.of.iter().enumerate() {
            let Some(p) = self.at(w) else { continue };
            list = if item.named {
                list.add(w.clone(), zh::said(&p.word, vx.ruby_for(w)))
            } else {
                let name = if told.is_some() { format!("{w}. {}", p.alt) } else { p.alt.clone() };
                let under = span().class("zh-under").kid(when(told.is_some(), || zh::chars(w, &p.word.syl, Ruby::None).zh()));
                list.add(name, span().class("col").key(format!("p{i}")).kid(self.face(p, "")).kid(under))
            };
        }
        if told.is_some() {
            list = list.reveal(&item.of.iter().position(|w| *w == self.word.w).into_iter().collect::<Vec<_>>());
        }
        let hear = || {
            when(self.clip(item, vx.env).is_some() && (told.is_some() || !item.named), || {
                item.speaker.button("Play the word", Some(RoundMsg::Do(Act::Play)))
            })
        };
        let top = if item.named {
            div().class("top shown").kid(self.face(self.me(), &self.me().alt)).kid(hear())
        } else {
            div().class("top").kid(zh::said(&self.word, vx.ruby)).kid(hear())
        };
        div()
            .class("task")
            .class(if item.named { "words" } else { "pictures" })
            .class(if matches!(self.me().art, Art::Painted(_)) { "painted" } else { "" })
            .kid(h2(ask).class("ask"))
            .kid(top)
            .kid(item.speaker.problem())
            .kid(list.view())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        format!("{} is “{}”.", self.word.w, self.word.en)
    }
    fn line(&self) -> Vec<Tok> {
        self.me().line.clone()
    }
    fn meaning(&self) -> String {
        self.word.en.clone()
    }
}

pub type App = Rounds<Seen>;

ts_kit::applet!(App);
