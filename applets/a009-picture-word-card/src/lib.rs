use ts_kit::packs::PicturePack;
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
pub struct Seen {
    pub word: Word,
    pub svg: Rc<str>,
    pub alt: String,
    pub all: Rc<Vec<(String, Rc<str>, String)>>,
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
    fn at(&self, w: &str) -> Option<&(String, Rc<str>, String)> {
        self.all.iter().find(|p| p.0 == w)
    }
}

impl Task for Seen {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 9,
        slug: "picture-word-card",
        title: "Pick the picture",
        how: "Read or hear a word and pick its picture. The other way round, look at a picture and pick its word. There is no English, so the word goes straight to the thing.",
        packs: &["pictures"],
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
        let find = |w: &str| {
            let known = env.word(w).or_else(|| env.everyday().iter().find(|x| x.w == w)).cloned();
            known.or_else(|| env.fill(&VocabItem { id: w.into(), hanzi: w.into(), ..VocabItem::default() }))
        };
        let all: Vec<(String, Rc<str>, String)> = env
            .pack::<PicturePack>("pictures")?
            .pictures
            .into_values()
            .filter_map(|p| Some((p.w?, p.svg.into(), p.alt)))
            .filter(|(w, ..)| find(w).is_some())
            .collect();
        let all = Rc::new(all);
        let of =
            |(w, svg, alt): &(String, Rc<str>, String)| Some(Seen { word: find(w)?, svg: svg.clone(), alt: alt.clone(), all: all.clone() });
        Ok(if all.len() > OTHERS { all.iter().filter_map(of).collect() } else { vec![] })
    }
    fn id(&self) -> &str {
        self.word.w.as_str()
    }
    fn letters(&self) -> String {
        self.all.iter().map(|p| p.0.as_str()).collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let w = &self.word.w;
        let mut others: Vec<String> = self.all.iter().map(|p| p.0.clone()).filter(|x| x != w && !could_be(x, w)).collect();
        rng.shuffle(&mut others);
        let (mut near, far): (Vec<String>, Vec<String>) = others.into_iter().partition(|x| together(&KINDS, x, w));
        let more = near.split_off(near.len().min(NEAR));
        near.extend(far.into_iter().chain(more));
        near.truncate(OTHERS);
        Item {
            named: rng.below(3) == 0,
            of: pick::mix(rng, w.clone(), near).0,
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
            let Some((_, svg, alt)) = self.at(w) else { continue };
            list = if item.named {
                list.word(w, &zh::syl(vx.env, w), vx.ruby_for(w))
            } else {
                let name = if told.is_some() { format!("{w}. {alt}") } else { alt.clone() };
                let under = span().class("zh-under").kid(when(told.is_some(), || zh::chars(w, &zh::syl(vx.env, w), Ruby::None).zh()));
                list.add(name, span().class("col").key(format!("p{i}")).kid(picture(svg.clone(), "").class("pic")).kid(under))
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
            div().class("top shown").kid(picture(self.svg.clone(), self.alt.clone()).class("pic")).kid(hear())
        } else {
            div().class("top").kid(zh::word(&self.word, vx.ruby)).kid(hear())
        };
        div()
            .class("task")
            .class(if item.named { "words" } else { "pictures" })
            .kid(h2(ask).class("ask"))
            .kid(top)
            .kid(item.speaker.problem())
            .kid(list.view())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        format!("{} is “{}”.", self.word.w, self.word.en)
    }
    fn line(&self) -> Vec<Tok> {
        vec![Tok::new(self.word.w.as_str())]
    }
    fn meaning(&self) -> String {
        self.word.en.clone()
    }
}

pub type App = Rounds<Seen>;

ts_kit::applet!(App);
