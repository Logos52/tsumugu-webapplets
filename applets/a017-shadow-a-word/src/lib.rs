//! Shadow a word: the model speaks, and the learner repeats it at once. Then both can be
//! heard one after the other, and the learner says how close it was.

pub mod lanes;
mod view;
pub mod voice;

use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::prelude::*;
use voice::Pause;

const ROUND: usize = 8;
/// The microphone is opened again before the model speaks when it has rested this long. The
/// browser part lets it go after fifteen seconds, and opening it takes too long afterwards.
const MIC_RESTS_MS: f64 = 8000.0;
/// The frame around the exercise. With the focus there, Enter and Space reach the control they
/// belong to, and do not press the button that was used last.
const STAGE: &str = "ts-stage";
const SLOW: f32 = 0.7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Words,
    Phrases,
    #[default]
    Both,
}

/// A word of the list or a sentence of the pack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Item {
    Word(String),
    Phrase(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Model,
    Mine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Close {
    Not,
    Nearly,
    Close,
}

impl Close {
    fn mark(self) -> Mark {
        match self {
            Close::Not => Mark::Wrong,
            Close::Nearly => Mark::Half,
            Close::Close => Mark::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing plays. After a reload, or when the sound failed.
    #[default]
    Ready,
    /// The microphone is being opened. The browser may ask the learner first.
    Opening,
    Playing,
    Recording,
    /// The learner's turn without a recording.
    Speaking,
    /// Both can be heard, and the learner says how close it was.
    Playback,
    /// The microphone cannot be used.
    Blocked,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Ready => "ready",
            Phase::Opening => "asking-permission",
            Phase::Playing => "playing",
            Phase::Recording => "recording",
            Phase::Speaking => "speaking",
            Phase::Playback => "playback",
            Phase::Blocked => "error",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    what: What,
    record: bool,
    slow: bool,
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub what: What,
    /// Record the learner. Otherwise the learner only says it aloud.
    pub record: bool,
    pub slow: bool,
    pub run: Run,
    pub items: Vec<Item>,
    pub phase: Phase,
    pub model: Speaker,
    pub mine: Speaker,
    pub recorder: Recorder,
    pub phrases: Vec<Sentence>,
    /// Milliseconds from the end of the model to the start of the recording.
    pub gap: Option<f64>,
    /// The last recording. It is kept in memory only.
    own: Option<Recording>,
    bars: Vec<(f64, f32)>,
    /// How long the model takes: estimated first, then measured.
    model_ms: f64,
    /// When the sound or the turn that runs now began, and what time it is.
    since: f64,
    now: f64,
    ended: f64,
    /// The learner's voice follows when the model has ended.
    then_mine: bool,
    pause: Pause,
    /// When the microphone was last in use.
    mic_used: f64,
    /// Counts turns, so that a late answer from an earlier one is ignored.
    take: u32,
    still: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    What(What),
    Record(bool),
    Start,
    /// Play the model, then it is the learner's turn.
    Go,
    Slow,
    Play(Who),
    Sound(Who, Sound),
    Mic(u32, Mic),
    MicLost(Mic),
    /// The learner has finished speaking.
    Stop,
    TurnOver(u32),
    WithoutMic,
    Rate(Close),
    Next,
}

/// What is said: the words, their meaning, the sound and the spoken tones.
pub struct Said {
    pub toks: Vec<Tok>,
    pub en: String,
    pub clip: Clip,
}

impl Said {
    fn tones(&self) -> Vec<u8> {
        self.clip.syl.iter().map(|s| s.1).collect()
    }
}

impl App {
    pub fn said(&self, env: &Env) -> Option<Said> {
        match self.items.get(self.run.at())? {
            Item::Word(id) => {
                let w = env.words.iter().find(|w| w.id == *id)?;
                Some(Said { toks: vec![Tok::new(&w.w)], en: w.en.clone(), clip: env.clip_word(w) })
            }
            Item::Phrase(id) => {
                let s = self.phrases.iter().find(|s| s.id == *id)?;
                Some(Said { toks: s.t.clone(), en: s.en.clone(), clip: env.clip(&s.t) })
            }
        }
    }
    fn rate(&self) -> f32 {
        if self.slow { SLOW } else { 1.0 }
    }
    /// Sentences for a round: those that went badly first, then new ones.
    fn phrases(&self, cx: &mut Cx<Msg>, n: usize) -> Vec<Item> {
        let slug = cx.env.meta.slug;
        let mut last: BTreeMap<String, bool> = BTreeMap::new();
        for r in cx.store.log().iter().filter(|r| r.applet == slug) {
            if let (Some(id), Some(ok)) = (r.note("sentence"), r.correct) {
                last.insert(id.to_string(), ok);
            }
        }
        let mut all: Vec<&Sentence> = self.phrases.iter().collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_key(|s| last.get(&s.id).map_or(1, |ok| if *ok { 2 } else { 0 }));
        all.truncate(n);
        all.sort_by_key(|s| ts_kit::packs::bare(&s.t).chars().count());
        all.into_iter().map(|s| Item::Phrase(s.id.clone())).collect()
    }
    /// Starts the turn for the item on the screen: microphone, model, learner.
    fn go(&mut self, cx: &mut Cx<Msg>) {
        self.take += 1;
        self.own = None;
        self.bars.clear();
        self.gap = None;
        self.mine.on = false;
        self.then_mine = false;
        let syl = self.said(&cx.env).map_or(1, |s| s.clip.syl.len());
        self.model_ms = 300.0 * syl.max(1) as f64 / f64::from(self.rate());
        cx.focus(STAGE);
        if self.record && cx.now - self.mic_used > MIC_RESTS_MS {
            // A recording that is stopped at once. It shows that the microphone is open, and the
            // browser's question does not fall into the learner's turn.
            self.phase = Phase::Opening;
            self.model.on = false;
            let take = self.take;
            self.recorder.start(cx, 2000.0, move |m| Msg::Mic(take, m));
        } else {
            if self.record {
                cx.open_mic(|m| Some(Msg::MicLost(m)));
            }
            self.speak(cx);
        }
    }
    fn speak(&mut self, cx: &mut Cx<Msg>) {
        self.phase = Phase::Playing;
        self.play(Who::Model, cx);
    }
    fn play(&mut self, who: Who, cx: &mut Cx<Msg>) {
        self.model.on = false;
        self.mine.on = false;
        self.since = cx.now;
        match who {
            Who::Model => {
                let Some(s) = self.said(&cx.env) else { return };
                self.model.play(cx, Play::one(s.clip).rate(self.rate()), |s| Msg::Sound(Who::Model, s));
            }
            Who::Mine => {
                let Some(r) = self.own.clone() else { return };
                self.mine.on = true;
                cx.play_back(r, |s| Some(Msg::Sound(Who::Mine, s)));
            }
        }
    }
    fn sound(&mut self, who: Who, s: Sound, cx: &mut Cx<Msg>) {
        if matches!(s, Sound::Started(_)) {
            self.since = cx.now;
        }
        let speaker = if who == Who::Model { &mut self.model } else { &mut self.mine };
        if !speaker.hear(&s) {
            return;
        }
        let ok = s == Sound::Ended;
        if who == Who::Model && ok {
            self.model_ms = (cx.now - self.since).max(200.0);
        }
        match (self.phase, who) {
            (Phase::Playing, Who::Model) if ok => self.turn(cx),
            (Phase::Playing, _) => self.phase = Phase::Ready,
            (Phase::Playback, Who::Model) if ok && self.then_mine => self.play(Who::Mine, cx),
            _ => {}
        }
        if who == Who::Mine {
            self.then_mine = false;
        }
    }
    /// The model has ended. Now the learner speaks.
    fn turn(&mut self, cx: &mut Cx<Msg>) {
        self.ended = cx.now;
        self.since = cx.now;
        self.take += 1;
        let take = self.take;
        if self.record {
            self.phase = Phase::Recording;
            self.pause = Pause::default();
            let longest = self.model_ms * 2.0 + 3000.0;
            self.recorder.start(cx, longest, move |m| Msg::Mic(take, m));
        } else {
            self.phase = Phase::Speaking;
            cx.after(self.turn_ms(), Msg::TurnOver(take));
        }
        cx.buzz(20);
    }
    /// Time to speak without a recording.
    fn turn_ms(&self) -> f64 {
        self.model_ms * 1.4 + 900.0
    }
    fn blocked(&mut self, m: &Mic, cx: &mut Cx<Msg>) {
        let (code, why) = match m {
            Mic::Denied => (ErrorCode::PermissionDenied, "The microphone is blocked.".to_string()),
            Mic::Unsupported(why) => (ErrorCode::Unsupported, why.clone()),
            _ => return,
        };
        self.take += 1;
        self.phase = Phase::Blocked;
        self.model.on = false;
        self.mic_used = f64::NEG_INFINITY;
        cx.hush();
        cx.focus(STAGE);
        cx.report(code, why);
    }
    fn mic(&mut self, m: Mic, cx: &mut Cx<Msg>) {
        let done = self.recorder.hear(m.clone(), cx.now);
        match (self.phase, m) {
            (_, m @ (Mic::Denied | Mic::Unsupported(_))) => self.blocked(&m, cx),
            (Phase::Opening, Mic::Recording) => {
                self.mic_used = cx.now;
                // What this recording still sends belongs to no turn.
                self.take += 1;
                self.recorder.rec = ts_kit::sound::Rec::Off;
                cx.stop_recording();
                self.speak(cx);
            }
            (Phase::Recording, Mic::Recording) => {
                self.gap = Some(cx.now - self.ended);
                self.since = cx.now;
            }
            (Phase::Recording, Mic::Level(l)) => {
                self.now = cx.now;
                self.bars.push((cx.now - self.since, l));
                let after = if matches!(self.items.get(self.run.at()), Some(Item::Word(_))) { 800.0 } else { 1100.0 };
                if self.pause.hear(l, cx.now, after) {
                    cx.stop_recording();
                }
            }
            (Phase::Recording, Mic::Done(_)) => {
                let Some(r) = done else { return };
                self.mic_used = cx.now;
                self.phase = Phase::Playback;
                cx.focus(STAGE);
                if voice::silent(&r) {
                    self.bars.clear();
                    return;
                }
                let r = voice::trim(&r);
                self.bars = voice::bars(&r);
                self.own = Some(r);
                self.then_mine = true;
                self.play(Who::Model, cx);
            }
            _ => {}
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 17,
        slug: "shadow-a-word",
        title: "Shadow a word",
        how: "Listen to the model and repeat it as soon as it ends. Then you hear the model and your own voice one after the other. Say how close your voice was.",
        packs: &["sentences"],
        states: &["idle", "ready", "asking-permission", "playing", "recording", "speaking", "playback", "rated", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: SentencePack = cx.env.pack("sentences")?;
        let phrases: Vec<Sentence> = pack.sentences.into_iter().filter(|s| s.level == 1).collect();
        if phrases.is_empty() {
            return Err(Fault::pack("sentences", "it has no easy sentences"));
        }
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            what: cx.env.option("what", What::default()),
            record: cx.env.option("record", true),
            slow: false,
            run: Run::default(),
            items: vec![],
            phase: Phase::Ready,
            model: Speaker::default(),
            mine: Speaker::default(),
            recorder: Recorder::default(),
            phrases,
            gap: None,
            own: None,
            bars: vec![],
            model_ms: 600.0,
            since: cx.now,
            now: cx.now,
            ended: cx.now,
            then_mine: false,
            pause: Pause::default(),
            mic_used: f64::NEG_INFINITY,
            take: 0,
            still: cx.still,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.len() == s.run.ids.len()
        {
            let there = |i: &Item| match i {
                Item::Word(id) => cx.env.words.iter().any(|w| w.id == *id),
                Item::Phrase(id) => app.phrases.iter().any(|p| p.id == *id),
            };
            if s.items.iter().all(there) {
                (app.what, app.record, app.slow, app.run, app.items) = (s.what, s.record, s.slow, s.run, s.items);
                app.run.resume(cx.now);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        self.still = cx.still;
        self.now = cx.now;
        match msg {
            Msg::What(w) => self.what = w,
            Msg::Record(yes) => self.record = yes,
            Msg::Start => {
                let n = cx.env.option("rounds", ROUND);
                let (words, phrases) = match self.what {
                    What::Words => (n, 0),
                    What::Phrases => (0, n),
                    What::Both => (n / 2, n - n / 2),
                };
                let mut words = if words > 0 { pick::words(cx, words, |w| w.syl.len() <= 4) } else { vec![] };
                words.sort_by_key(|w| w.syl.len());
                let mut items: Vec<Item> = words.into_iter().map(|w| Item::Word(w.id)).collect();
                items.extend(self.phrases(cx, phrases));
                let ids = items.iter().map(|i| match i {
                    Item::Word(id) | Item::Phrase(id) => id.clone(),
                });
                self.run = Run::start(ids.collect(), cx.now);
                self.items = items;
                self.model.reset();
                self.go(cx);
            }
            Msg::Go => self.go(cx),
            Msg::Slow => self.slow = !self.slow,
            Msg::Play(who) => {
                self.then_mine = false;
                self.play(who, cx);
            }
            Msg::Sound(who, s) => self.sound(who, s, cx),
            Msg::Mic(take, m) if take == self.take => self.mic(m, cx),
            Msg::Mic(..) => {}
            Msg::MicLost(m) => {
                if self.record && matches!(self.phase, Phase::Playing | Phase::Recording) {
                    self.recorder.hear(m.clone(), cx.now);
                    self.blocked(&m, cx);
                }
            }
            Msg::Stop => match self.phase {
                Phase::Recording => cx.stop_recording(),
                Phase::Speaking => {
                    self.take += 1;
                    self.phase = Phase::Playback;
                    cx.focus(STAGE);
                }
                _ => {}
            },
            Msg::TurnOver(take) => {
                if take == self.take && self.phase == Phase::Speaking {
                    self.phase = Phase::Playback;
                    cx.focus(STAGE);
                }
            }
            Msg::WithoutMic => {
                self.record = false;
                self.go(cx);
            }
            Msg::Rate(c) => {
                if self.run.stage != Stage::Ask || self.phase != Phase::Playback {
                    return;
                }
                let ms = self.run.judge(cx, c.mark(), "lanes");
                let mut r = Scored::new(self.run.id()).right(c != Close::Not).ms(ms).skill(Skill::Speak);
                r = match self.items.get(self.run.at()) {
                    Some(Item::Word(id)) => {
                        let w = cx.env.words.iter().find(|w| w.id == *id).map_or("", |w| &w.w);
                        r.word(w)
                    }
                    Some(Item::Phrase(id)) => r.with("sentence", id.as_str()),
                    None => r,
                };
                r = r.with("mode", if self.own.is_some() { "recorded" } else { "aloud" });
                r = r.with("rating", json!(c)).with("replays", self.model.replays());
                if let Some(g) = self.gap {
                    r = r.with("gapMs", g.round());
                }
                cx.result(r);
                cx.focus(STAGE);
            }
            Msg::Next => {
                cx.hush();
                self.then_mine = false;
                self.model.reset();
                self.mine.reset();
                if self.run.next(cx, json!({ "what": self.what, "recorded": self.record })) {
                    self.phase = Phase::Ready;
                    self.own = None;
                    self.bars.clear();
                } else {
                    self.go(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start(
                "You hear a word or a whole sentence. Repeat it as soon as it ends, then compare your voice with the model.",
                Msg::Start,
            )
            .mark(vx, "跟", "ㄍㄣ", "follow")
            .kid(choice(
                "Repeat",
                [("Words", What::Words), ("Sentences", What::Phrases), ("Both", What::Both)]
                    .map(|(s, w)| (s.into(), self.what == w, Msg::What(w)))
                    .to_vec(),
            ))
            .kid(choice(
                "Your voice",
                vec![("Record it".into(), self.record, Msg::Record(true)), ("Only say it aloud".into(), !self.record, Msg::Record(false))],
            ))
            .kid(
                p(if self.record { "Your recordings stay on this device and are not kept." } else { "The microphone stays off." })
                    .class("note"),
            )
            .view(),
            Stage::Done => self.end(vx),
            stage => self.echo(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Told => "rated",
            Stage::Done => "done",
            Stage::Ask => self.phase.name(),
        }
    }

    fn save(&self) -> Value {
        json!(Saved { what: self.what, record: self.record, slow: self.slow, run: self.run.clone(), items: self.items.clone() })
    }

    fn animating(&self) -> bool {
        !self.still && (self.model.on || self.mine.on || self.phase == Phase::Speaking)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.now = cx.now;
    }
}

ts_kit::applet!(App);
