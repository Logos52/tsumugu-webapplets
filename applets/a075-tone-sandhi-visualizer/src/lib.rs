use ts_kit::lang::sandhi::{self, Rule};
use ts_kit::packs::SoundPack;
use ts_kit::prelude::*;

const TWO_WAYS: [&str; 1] = ["耳朵"];

#[derive(Clone, Debug)]
pub struct Change {
    pub word: Word,
    pub written: Vec<u8>,
    pub spoken: Vec<u8>,
    pub rule: Option<Rule>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub of: Vec<Vec<u8>>,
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

pub fn named(tones: &[u8]) -> String {
    let all: Vec<String> = tones.iter().map(|t| tone::name(*t)).collect();
    let text = all.join(", ");
    text[..1].to_uppercase() + &text[1..]
}

impl Change {
    fn new(word: Word) -> Option<Change> {
        let said = sandhi::apply(&[(word.w.clone(), word.syl.clone())]);
        let written: Vec<u8> = said.iter().map(|s| s.citation).collect();
        let spoken: Vec<u8> = said.iter().map(|s| s.spoken).collect();
        let rule = said.iter().find_map(|s| s.rule).filter(|_| written != spoken);
        let short = word.w.chars().count() == 2 && written.len() == 2 && written.iter().all(|t| (1..=4).contains(t));
        let worth = rule.is_some() || written[0] == 3 || written == [4, 4] || written.last() == Some(&3);
        (short && worth && !TWO_WAYS.contains(&word.w.as_str())).then_some(Change { word, written, spoken, rule })
    }
    fn clip(&self, item: &Item, env: &Env) -> Option<Clip> {
        env.say(item.voice, &self.word)
    }
    fn say(&self, item: &mut Item, cx: &mut Cx<Of<Self>>, late: bool) {
        let Some(clip) = self.clip(item, &cx.env) else { return };
        let play = Play::one(clip);
        item.speaker.play(cx, if late { play.after_the_answer() } else { play }, sound);
    }
    fn offers(&self) -> Vec<Vec<u8>> {
        let (a, b) = (self.written[0], self.written[1]);
        let more = match self.rule {
            Some(Rule::ThirdThird) => vec![vec![3, 2]],
            Some(Rule::Yi) => vec![vec![if self.spoken[0] == 2 { 4 } else { 2 }, b]],
            Some(Rule::Bu) => vec![vec![1, 4]],
            None if a == 3 => vec![vec![2, b], vec![4, b]],
            None if b == 3 => vec![vec![a, 2], vec![if a == 2 { 4 } else { 2 }, 3]],
            None => vec![vec![2, b], vec![a, 2]],
        };
        let all: BTreeSet<Vec<u8>> = more.into_iter().chain([self.written.clone(), self.spoken.clone()]).collect();
        all.into_iter().collect()
    }
}

impl Task for Change {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 75,
        slug: "tone-sandhi-visualizer",
        title: "Which tones change?",
        how: "You see a word with the tones that a dictionary gives. Decide how it is really said. Some words keep their tones. Then hear it and read the rule.",
        packs: &["sounds"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str =
        "Some tones change when two words meet. Look at the tones in the dictionary and decide how the word is said.";
    const SIGN: &'static str = "tones";
    const SKILL: Skill = Skill::Recognise;
    const ROUND: usize = 9;
    const HEARD: bool = true;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let pairs = env.pack::<SoundPack>("sounds")?.pairs;
        let of = |p: ts_kit::packs::TonePairWord| {
            let syl = ts_kit::lang::syllable::parse_zhuyin(&p.zy)?;
            Some(Word { id: p.w.clone(), w: p.w, syl, en: p.en, audio: p.audio, ..Word::default() })
        };
        let mut seen = BTreeSet::new();
        let all = pairs.into_iter().filter_map(of).chain(env.everyday().iter().cloned());
        Ok(all.filter(|w| seen.insert(w.w.clone())).filter_map(Change::new).collect())
    }
    fn id(&self) -> &str {
        self.word.w.as_str()
    }
    fn kind(&self) -> usize {
        match self.rule {
            Some(Rule::ThirdThird) => 0,
            Some(Rule::Yi) => 1,
            Some(Rule::Bu) => 2,
            None => 3,
        }
    }
    fn letters(&self) -> String {
        self.word.w.clone()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        Item { of: self.offers(), voice: Voice::turn(rng.below(Voice::COUNT)), ..Item::default() }
    }
    fn fits(&self, item: &Item) -> bool {
        item.of == self.offers() && item.chosen.is_none_or(|c| c < item.of.len())
    }
    fn clips(&self, item: &Item, env: &Env) -> Option<Vec<Clip>> {
        Some(self.clip(item, env).into_iter().collect())
    }
    fn act(&self, item: &mut Item, act: Act, _cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Play => {}
            Act::Pick(i) => item.chosen = Some(i).filter(|i| *i < item.of.len()),
            Act::Sound(s) => {
                item.speaker.hear(&s);
            }
        }
        item.chosen.is_some()
    }
    fn told(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        self.say(item, cx, true);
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
        let text = |t: &[u8]| t.iter().map(u8::to_string).collect::<String>();
        let chosen = item.chosen.map_or(&[][..], |i| &item.of[i]);
        Answer::new(chosen == self.spoken, text(chosen), text(&self.spoken)).error(ErrorType::Tone).word(&self.word.w)
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        const ASK: &str = "How is it said?";
        let mut list = options(ASK, |i| RoundMsg::Do(Act::Pick(i))).cols(item.of.len() as u8).chosen(item.chosen);
        for tones in &item.of {
            let name = named(tones);
            let face = span().class("col").kid(tone::shape(tones, 92.0, 48.0)).kid(span().class("names").text(name.clone()));
            list = list.add(name, face);
        }
        if told.is_some() {
            list = list.reveal(&item.of.iter().position(|t| *t == self.spoken).into_iter().collect::<Vec<_>>());
        }
        let hear = when(told.is_some() && self.clip(item, vx.env).is_some(), || {
            item.speaker.button("Play the word", Some(RoundMsg::Do(Act::Play)))
        });
        let word = div().class("top").kid(zh::cells(&self.word.w, &self.word.syl, vx.ruby.always())).kid(hear);
        let given = p("").class("muted").text(format!("In the dictionary: {}", named(&self.written).to_lowercase()));
        div().class("task").kid(h2(ASK).class("ask")).kid(word).kid(given).kid(item.speaker.problem()).kid(list.view())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        let w = &self.word.w;
        let second = tone::name(self.written[1]);
        match self.rule {
            Some(Rule::ThirdThird) => "Two third tones in a row: the first becomes tone 2.".into(),
            Some(Rule::Yi) if self.spoken[0] == 2 => "一 becomes tone 2 before tone 4.".into(),
            Some(Rule::Yi) => format!("一 becomes tone 4 before {second}, and before tones 1, 2 and 3 in general."),
            Some(Rule::Bu) => "不 becomes tone 2 before another tone 4.".into(),
            None if self.written[0] == 3 => format!("{w} keeps its tones. Tone 3 changes only before another tone 3."),
            None if self.written[1] == 3 => format!("{w} keeps its tones. Tone 3 changes only the tone 3 before it."),
            None => format!("{w} keeps its tones. Of two fourth tones, only 不 changes."),
        }
    }
    fn line(&self) -> Vec<Tok> {
        vec![Tok::new(self.word.w.as_str())]
    }
    fn meaning(&self) -> String {
        self.word.en.clone()
    }
}

pub type App = Rounds<Change>;

ts_kit::applet!(App);
