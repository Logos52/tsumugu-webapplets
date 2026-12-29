pub mod pairs;

use pairs::{Kind, PAIRS, Pair, about_tones};
use ts_kit::prelude::*;

#[derive(Clone)]
pub struct Two {
    pub id: String,
    pub words: [Word; 2],
    pub pair: &'static Pair,
    pub voices: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub said: usize,
    pub voice: String,
    pub chosen: Option<usize>,
    pub plays: u32,
    #[serde(skip)]
    pub speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Act {
    Play,
    Pick(usize),
    One(usize),
    Sound(Sound),
}

fn sound(s: Sound) -> RoundMsg<Act> {
    RoundMsg::Do(Act::Sound(s))
}

impl Two {
    fn new(all: &[Word], pair: &'static Pair) -> Option<Two> {
        let of = |w: &str| all.iter().find(|x| x.w == w).cloned();
        let words = [of(pair.words[0])?, of(pair.words[1])?];
        let fits = |v: &str| {
            let tone = pair.kind != Kind::Tone || !ts_kit::NOT_FOR_TONES.contains(&v);
            tone && !pair.not_by.contains(v) && words[1].audio.iter().any(|a| a.speaker == v)
        };
        let voices: Vec<String> = words[0].audio.iter().map(|a| a.speaker.clone()).filter(|v| fits(v)).collect();
        let id = format!("{}-{}", words[0].w, words[1].w);
        (!voices.is_empty()).then_some(Two { id, words, pair, voices })
    }
    fn clip(&self, item: &Item, i: usize, env: &Env) -> Option<Clip> {
        env.by(&item.voice, &self.words[i])
    }
    fn say(&self, item: &mut Item, of: &[usize], cx: &mut Cx<Of<Self>>, late: bool) {
        let clips: Vec<Clip> = of.iter().filter_map(|i| self.clip(item, *i, &cx.env)).collect();
        if clips.is_empty() {
            return;
        }
        let play = Play::many(clips);
        item.speaker.play(cx, if late { play.after_the_answer() } else { play }, sound);
    }
    fn differ(&self) -> Option<(u8, u8)> {
        let [a, b] = &self.words;
        a.syl.iter().zip(&b.syl).map(|(a, b)| (a.tone, b.tone)).find(|(a, b)| a != b)
    }
}

impl Task for Two {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 15,
        slug: "minimal-pair-listen",
        title: "Tell sound-alikes apart",
        how: "Two words sound almost the same. Listen and press the one you hear. Afterwards you can play both.",
        packs: &["vocab"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Two words sound almost the same. Which one do you hear?";
    const SIGN: &'static str = "ear";
    const SKILL: Skill = Skill::Listen;
    const ROUND: usize = 10;
    const HEARD: bool = true;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let all = if env.config.vocab.is_none() {
            env.everyday().to_vec()
        } else {
            let wanted = |w: &str| PAIRS.iter().any(|p| p.words.contains(&w));
            env.pack::<VocabList>("vocab")?.items.iter().filter(|i| wanted(&i.hanzi)).filter_map(|i| env.fill(i)).collect()
        };
        Ok(PAIRS.iter().filter_map(|p| Two::new(&all, p)).collect())
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> usize {
        self.pair.kind as usize
    }
    fn letters(&self) -> String {
        self.words.iter().map(|w| w.w.as_str()).collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        Item { said: rng.below(2), voice: self.voices[rng.below(self.voices.len())].clone(), ..Item::default() }
    }
    fn fits(&self, item: &Item) -> bool {
        item.said < 2 && item.chosen.is_none_or(|c| c < 2) && self.voices.contains(&item.voice)
    }
    fn clips(&self, item: &Item, env: &Env) -> Option<Vec<Clip>> {
        (0..2).map(|i| self.clip(item, i, env)).collect()
    }
    fn opened(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        self.say(item, &[item.said], cx, false);
        cx.focus("speaker");
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Play => {
                item.plays += 1;
                self.say(item, &[item.said], cx, false);
            }
            Act::Pick(i) if i < 2 => item.chosen = Some(i),
            Act::Pick(_) | Act::One(_) => {}
            Act::Sound(s) => {
                item.speaker.hear(&s);
            }
        }
        item.chosen.is_some()
    }
    fn told(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        if item.chosen != Some(item.said) {
            self.say(item, &[item.said, 1 - item.said], cx, true);
        }
    }
    fn after(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) {
        match act {
            Act::Play => self.say(item, &[item.said], cx, false),
            Act::One(i) if i < 2 => self.say(item, &[i], cx, false),
            Act::Sound(s) => {
                item.speaker.hear(&s);
            }
            _ => {}
        }
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.chosen.is_some()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let w = |i: usize| self.words[i].w.as_str();
        let error = if self.pair.kind == Kind::Tone { ErrorType::Tone } else { ErrorType::Syllable };
        Answer::new(item.chosen == Some(item.said), item.chosen.map_or("", w), w(item.said)).error(error).word(w(item.said))
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let mut two = options("Which word do you hear?", |i| RoundMsg::Do(Act::Pick(i))).chosen(item.chosen);
        for w in &self.words {
            let face = span().class("col").kid(zh::word(w, vx.ruby_for(&w.w))).kid(span().class("en").text(w.en.clone()));
            two = two.add(format!("{}, {}", w.w, w.en), face);
        }
        if told.is_some() {
            two = two.reveal(&[item.said]);
        }
        let hear = (0..2).map(|i| {
            btn("Play")
                .class("btn")
                .id(format!("hear-{i}"))
                .aria(format!("Play {}", self.words[i].w))
                .kid(icon("sound"))
                .on_click(RoundMsg::Do(Act::One(i)))
        });
        div()
            .class("task")
            .kid(h2("Which word do you hear?").class("ask"))
            .kid(item.speaker.button("Play the word", Some(RoundMsg::Do(Act::Play))))
            .kid(item.speaker.problem())
            .kid(two.view())
            .kid(div().class("hear").kids(when_all(told.is_some(), hear)))
    }
    fn why(&self, item: &Item, right: bool) -> String {
        let tip = match (self.pair.kind, self.differ()) {
            (Kind::Tone, Some((a, b))) => about_tones(a, b),
            _ => self.pair.tip,
        };
        if right { tip.into() } else { format!("You heard {}. {tip}", self.words[item.said].w) }
    }
    fn line(&self) -> Vec<Tok> {
        self.words.iter().map(|w| Tok::new(w.w.as_str())).collect()
    }
    fn meaning(&self) -> String {
        self.words.iter().map(|w| w.en.as_str()).collect::<Vec<_>>().join(" / ")
    }
}

fn when_all<M>(yes: bool, of: impl Iterator<Item = Node<M>>) -> Vec<Node<M>> {
    if yes { of.collect() } else { vec![] }
}

pub type App = Rounds<Two>;

ts_kit::applet!(App);
