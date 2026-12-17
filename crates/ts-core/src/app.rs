//! What an applet is made of: the [`Applet`] trait, the things it reads ([`Env`], [`Vx`])
//! and the things it asks for ([`Cx`]).
//!
//! An applet never touches the browser. It asks for a sound, a timer or a result event
//! through [`Cx`], and the runtime does it. In tests the same requests are recorded.

use crate::draw::Ink;
use crate::node::{Node, Rect, Str};
use crate::rng::Rng;
use crate::store::{Prefs, Store, WordNote};
use crate::types::*;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use ts_lang::lexicon::Lexicon;
use ts_lang::syllable::{self, Syl};
use ts_packs::{LexEntry, Tok};

pub use ts_audio::sfx::Sfx;

/// Fixed facts about an applet. `catalog/applets.json` holds the same facts, and a test
/// compares the two.
#[derive(Clone, Copy, Debug)]
pub struct Meta {
    /// 1 to 114.
    pub no: u16,
    /// Part of the address and of the element name: `tsumugu-applet-{slug}`.
    pub slug: &'static str,
    pub title: &'static str,
    /// One or two sentences that say what to do.
    pub how: &'static str,
    /// Data packs it cannot start without. `lexicon` and `vocab` are always loaded.
    pub packs: &'static [&'static str],
    /// Every value `Applet::state` can return.
    pub states: &'static [&'static str],
    /// A caution shown under "How to play", or "".
    pub note: &'static str,
}

pub trait Applet: Sized + 'static {
    type Msg: Clone + 'static;
    const META: Meta;
    /// Styles for this applet only. Shared styles are in `ts-core/src/style.css`.
    const CSS: &'static str = "";

    /// Builds the applet from its packs. `saved` is what [`Applet::save`] returned last time.
    /// Return an error when a pack is missing or unusable: the learner sees the reason.
    fn init(cx: &mut Cx<Self::Msg>, saved: Option<Value>) -> Result<Self, Fault>;
    /// Reacts to one message.
    fn update(&mut self, msg: Self::Msg, cx: &mut Cx<Self::Msg>);
    /// Describes the screen. It must not change anything.
    fn view(&self, vx: &Vx) -> Node<Self::Msg>;
    /// The current state, one of `META.states`. Shown on the element as `data-state`.
    fn state(&self) -> &'static str;
    /// What to keep for next time. Called after changes; the text is written only when it differs.
    fn save(&self) -> Value;
    /// True while [`Applet::tick`] should run before every frame.
    fn animating(&self) -> bool {
        false
    }
    fn tick(&mut self, _cx: &mut Cx<Self::Msg>) {}
    /// Another applet or tab changed the learner's records.
    fn store_changed(&mut self, _cx: &mut Cx<Self::Msg>) {}
    /// The dictionary card opened, closed, or changed something about a word.
    fn card(&mut self, _what: &CardEvent, _cx: &mut Cx<Self::Msg>) {}
}

/// What happened on the dictionary card, which every applet shares.
#[derive(Clone, Debug, PartialEq)]
pub enum CardEvent {
    Opened(String),
    Closed,
    /// The learner set the word to new, learning or known.
    Status(String, crate::store::Status),
    /// The learner changed the reading aid of this word only.
    Reading(String, Ruby),
}

/// A tap on a word in running text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordTap {
    pub w: String,
    /// The element's `id`, when it has one.
    pub id: String,
    /// Meaning and reading in this sentence, when they differ from the dictionary.
    pub en: Option<String>,
    pub zy: Option<String>,
    pub py: Option<String>,
    /// Where the word is on the screen.
    pub rect: Rect,
    pub room: (f32, f32),
}

/// A word of the learner's list with everything an applet needs filled in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    pub id: String,
    pub w: String,
    pub syl: Vec<Syl>,
    /// Zhuyin, syllables separated by a space.
    pub zy: String,
    /// Pinyin with tone marks, syllables separated by a space.
    pub py: String,
    pub en: String,
    pub pos: String,
    pub mw: Vec<String>,
    pub tags: Vec<String>,
    /// 1 to 3.
    pub level: u8,
    pub lesson: Option<LessonRef>,
    pub audio: Vec<AudioRef>,
}

impl Word {
    pub fn has_tag(&self, t: &str) -> bool {
        self.tags.iter().any(|x| x == t)
    }
    /// Tones 1 to 4, or 5 for neutral.
    pub fn tones(&self) -> Vec<u8> {
        self.syl.iter().map(|s| s.tone).collect()
    }
    /// The reading in the script asked for. Zhuyin when none is asked for.
    pub fn reading(&self, r: Ruby) -> &str {
        if r == Ruby::Pinyin { &self.py } else { &self.zy }
    }
}

/// Everything an applet can read that does not change while it runs.
pub struct Env {
    pub meta: Meta,
    pub config: Config,
    /// The learner's word list, ready to use. Words without a known reading are left out.
    pub words: Vec<Word>,
    /// Words of the list that had no reading anywhere.
    pub left_out: Vec<String>,
    pub lex: Lexicon,
    packs: BTreeMap<String, Rc<str>>,
    by_word: BTreeMap<String, usize>,
}

impl Env {
    /// Puts the packs together. `packs` holds the JSON text of each pack by name.
    pub fn new(meta: Meta, config: Config, packs: BTreeMap<String, Rc<str>>) -> Result<Env, Fault> {
        let parse = |name: &str| -> Result<Option<Vec<LexEntry>>, Fault> {
            match packs.get(name) {
                Some(t) => serde_json::from_str(t).map(Some).map_err(|e| Fault::pack(name, e)),
                None => Ok(None),
            }
        };
        let mut entries = parse("lexicon")?.unwrap_or_default();
        let list: VocabList = match (&config.vocab, packs.get("vocab")) {
            (Some(v), _) => v.clone(),
            (None, Some(t)) => serde_json::from_str(t).map_err(|e| Fault::pack("vocab", e))?,
            (None, None) => VocabList { version: 1, source: VocabSource::Student, items: vec![] },
        };
        let known: BTreeMap<String, LexEntry> = entries.iter().map(|e| (e.w.clone(), e.clone())).collect();
        let mut words = Vec::new();
        let mut left_out = Vec::new();
        for it in list.items {
            match fill(&it, &known) {
                Some(w) => {
                    if !known.contains_key(&w.w) {
                        entries.push(LexEntry {
                            w: w.w.clone(),
                            zy: w.zy.clone(),
                            py: w.py.clone(),
                            en: w.en.clone(),
                            pos: it.pos.clone(),
                            mw: w.mw.clone(),
                        });
                    }
                    words.push(w);
                }
                None => left_out.push(it.hanzi),
            }
        }
        let by_word = words.iter().enumerate().map(|(i, w)| (w.w.clone(), i)).collect();
        Ok(Env { meta, config, words, left_out, lex: Lexicon::new(entries), packs, by_word })
    }

    /// Reads a data pack into its type.
    pub fn pack<T: DeserializeOwned>(&self, name: &str) -> Result<T, Fault> {
        let t = self.packs.get(name).ok_or_else(|| Fault::pack(name, "it is missing"))?;
        serde_json::from_str(t).map_err(|e| Fault::pack(name, e))
    }
    pub fn has_pack(&self, name: &str) -> bool {
        self.packs.contains_key(name)
    }
    /// An applet setting from the host page's `options`, or `or` when it is absent.
    pub fn option<T: DeserializeOwned>(&self, name: &str, or: T) -> T {
        self.config.option(name).unwrap_or(or)
    }
    /// The entry of the learner's list for these characters.
    pub fn word(&self, w: &str) -> Option<&Word> {
        self.by_word.get(w).map(|i| &self.words[*i])
    }
    /// Meaning of a word of a sentence: its own gloss there, or the dictionary's.
    pub fn gloss(&self, t: &Tok) -> String {
        t.en.clone().or_else(|| self.lex.get(&t.w).map(|e| e.en.clone())).unwrap_or_default()
    }
    /// Tones as spoken, one entry per syllable, after tone sandhi across the phrase.
    pub fn spoken(&self, toks: &[Tok]) -> Vec<ts_lang::sandhi::Spoken> {
        ts_lang::sandhi::apply(&self.lex.words_for_sandhi(toks))
    }
    /// Audio for a phrase. The system voice gets the characters; the computer voice gets
    /// the syllables with their spoken tones.
    pub fn clip(&self, toks: &[Tok]) -> Clip {
        let words = self.lex.words_for_sandhi(toks);
        let spoken = ts_lang::sandhi::apply(&words);
        let syl = words.iter().flat_map(|(_, s)| s.iter()).zip(&spoken).map(|(s, t)| (s.base.clone(), t.spoken)).collect();
        Clip { text: ts_packs::text(toks), syl, url: None }
    }
    /// Audio for a word of the list. A recording is used when the list has one.
    pub fn clip_word(&self, w: &Word) -> Clip {
        let spoken = ts_lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
        Clip {
            text: w.w.clone(),
            syl: w.syl.iter().zip(&spoken).map(|(s, t)| (s.base.clone(), t.spoken)).collect(),
            url: w.audio.first().map(|a| a.url.clone()),
        }
    }
    /// Splits text into words with the dictionary.
    pub fn toks(&self, text: &str) -> Vec<Tok> {
        self.lex.segment(text).into_iter().map(|s| Tok::new(s.w)).collect()
    }
}

/// Completes a word of the list: reading from the list, else from the dictionary.
fn fill(it: &VocabItem, known: &BTreeMap<String, LexEntry>) -> Option<Word> {
    let lex = known.get(&it.hanzi);
    let syl = it
        .zhuyin
        .as_deref()
        .and_then(syllable::parse_zhuyin)
        .or_else(|| it.pinyin.as_deref().and_then(syllable::parse_pinyin))
        .or_else(|| lex.and_then(|e| syllable::parse_zhuyin(&e.zy)))
        .filter(|s| !s.is_empty())?;
    let join = |f: fn(&Syl) -> String| syl.iter().map(f).collect::<Vec<_>>().join(" ");
    Some(Word {
        id: it.id.clone(),
        w: it.hanzi.clone(),
        zy: join(Syl::zhuyin),
        py: join(Syl::pinyin),
        syl,
        en: it.gloss.clone(),
        pos: it.pos.clone().or_else(|| lex.and_then(|e| e.pos.clone())).unwrap_or_default(),
        mw: if it.measure_words.is_empty() { lex.map(|e| e.mw.clone()).unwrap_or_default() } else { it.measure_words.clone() },
        tags: it.tags.clone(),
        level: it.level(),
        lesson: it.lesson,
        audio: it.audio.clone(),
    })
}

// ---------------------------------------------------------------- sound

/// Something to say or play.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub text: String,
    /// Syllables without tone, with the tone as spoken (1 to 4, 5 neutral).
    pub syl: Vec<(String, u8)>,
    /// A recording. It is used before any voice.
    pub url: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voice {
    /// The recording, else the device's Taiwan voice, else a computer voice.
    #[default]
    Auto,
    /// One of the six computer voices, 0 to 5.
    Computer(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    pub clips: Vec<Clip>,
    /// 1.0 is normal speed. Pitch stays the same.
    pub rate: f32,
    pub voice: Voice,
    /// Silence between clips in milliseconds.
    pub gap: f32,
}

impl Play {
    pub fn one(clip: Clip) -> Play {
        Play { clips: vec![clip], rate: 1.0, voice: Voice::Auto, gap: 0.0 }
    }
    pub fn many(clips: Vec<Clip>) -> Play {
        Play { clips, rate: 1.0, voice: Voice::Auto, gap: 350.0 }
    }
    pub fn rate(mut self, r: f32) -> Play {
        self.rate = r;
        self
    }
    pub fn voice(mut self, v: Voice) -> Play {
        self.voice = v;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Recording,
    /// The device's own Taiwan Mandarin voice.
    System,
    /// Made on the device by this project's synthesiser.
    Computer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    /// Sound is coming out.
    Started(Source),
    /// Clip number `n` of the request is now playing.
    At(usize),
    Ended,
    Failed(String),
}

/// What the learner recorded.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    pub rate: f32,
    pub samples: Rc<Vec<f32>>,
}

impl Recording {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.rate.max(1.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mic {
    /// The microphone is open and recording has begun.
    Recording,
    /// Loudness, 0 to 1, several times a second.
    Level(f32),
    Done(Recording),
    Denied,
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Listening,
    /// What has been recognised so far.
    Partial(String),
    Final(String),
    NoSpeech,
    Denied,
    /// The browser has no speech recognition.
    Unsupported,
    Network,
}

// ---------------------------------------------------------------- pictures

/// Pixels, four bytes each: red, green, blue, opacity.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Rc<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Photo {
    /// The camera is on; `<video data-camera>` shows it.
    Open,
    Taken(Image),
    Denied,
    Unsupported(String),
}

// ---------------------------------------------------------------- effects

/// Short visual effects. They are skipped when the learner asked for reduced motion.
#[derive(Clone, Debug, PartialEq)]
pub enum Fx {
    /// The teacher's red seal lands on the element.
    Stamp {
        at: String,
        text: &'static str,
    },
    /// Small pieces fly out of the element.
    Burst {
        at: String,
        ink: Ink,
    },
    Shake {
        at: String,
    },
    Pop {
        at: String,
    },
    /// A short text floats up from the element.
    Float {
        at: String,
        text: String,
        ink: Ink,
    },
}

/// Progress of a large file, see [`Cx::fetch_file`].
#[derive(Clone, Debug, PartialEq)]
pub enum Loaded {
    /// Bytes so far, and all bytes when the server says how many (otherwise 0).
    Part {
        got: usize,
        of: usize,
    },
    Done(Rc<Vec<u8>>),
    Failed(Fault),
}

type OnFn<E, M> = Rc<dyn Fn(E) -> Option<M>>;

#[cfg(target_arch = "wasm32")]
type WithPage<M> = Box<dyn FnOnce(&crate::web::Port<M>)>;

/// A request to the runtime. Applets use the methods of [`Cx`].
pub enum Effect<M> {
    Result(AppletResult),
    Complete(Value),
    /// Tell the host page about a problem. The applet goes on.
    Report(Fault),
    /// Stop and show the reason.
    Fail(Fault),
    Announce(String),
    Focus(String),
    After {
        id: u32,
        ms: f64,
        msg: M,
    },
    Cancel(u32),
    Play {
        what: Play,
        on: OnFn<Sound, M>,
    },
    PlayBack {
        what: Recording,
        on: OnFn<Sound, M>,
    },
    Hush,
    /// Opens the microphone ahead of time, so recording can begin at once.
    OpenMic {
        on: OnFn<Mic, M>,
    },
    Record {
        max_ms: f64,
        on: OnFn<Mic, M>,
    },
    StopRecord,
    Listen {
        on: OnFn<Heard, M>,
    },
    StopListen,
    Camera {
        on: OnFn<Photo, M>,
    },
    Snap {
        max_side: u32,
        on: OnFn<Photo, M>,
    },
    StopCamera,
    /// Lets the learner choose a photo.
    PickPhoto {
        max_side: u32,
        on: OnFn<Photo, M>,
    },
    Fetch {
        url: String,
        body: Option<String>,
        on: OnFn<Result<String, Fault>, M>,
    },
    FetchFile {
        path: String,
        on: OnFn<Loaded, M>,
    },
    Sfx(Sfx),
    Fx(Fx),
    Buzz(u32),
    Print,
    Download {
        name: String,
        mime: &'static str,
        bytes: Rc<Vec<u8>>,
    },
    /// Other applets should read the records again.
    Tell,
    #[cfg(target_arch = "wasm32")]
    Web(WithPage<M>),
}

impl<M: 'static> Effect<M> {
    pub fn map<N: 'static>(self, f: &Rc<dyn Fn(M) -> N>) -> Effect<N> {
        fn on<E: 'static, M: 'static, N: 'static>(g: OnFn<E, M>, f: &Rc<dyn Fn(M) -> N>) -> OnFn<E, N> {
            let f = f.clone();
            Rc::new(move |e| g(e).map(|m| f(m)))
        }
        match self {
            Effect::Result(r) => Effect::Result(r),
            Effect::Complete(v) => Effect::Complete(v),
            Effect::Report(e) => Effect::Report(e),
            Effect::Fail(e) => Effect::Fail(e),
            Effect::Announce(s) => Effect::Announce(s),
            Effect::Focus(s) => Effect::Focus(s),
            Effect::After { id, ms, msg } => Effect::After { id, ms, msg: f(msg) },
            Effect::Cancel(i) => Effect::Cancel(i),
            Effect::Play { what, on: g } => Effect::Play { what, on: on(g, f) },
            Effect::PlayBack { what, on: g } => Effect::PlayBack { what, on: on(g, f) },
            Effect::Hush => Effect::Hush,
            Effect::OpenMic { on: g } => Effect::OpenMic { on: on(g, f) },
            Effect::Record { max_ms, on: g } => Effect::Record { max_ms, on: on(g, f) },
            Effect::StopRecord => Effect::StopRecord,
            Effect::Listen { on: g } => Effect::Listen { on: on(g, f) },
            Effect::StopListen => Effect::StopListen,
            Effect::Camera { on: g } => Effect::Camera { on: on(g, f) },
            Effect::Snap { max_side, on: g } => Effect::Snap { max_side, on: on(g, f) },
            Effect::StopCamera => Effect::StopCamera,
            Effect::PickPhoto { max_side, on: g } => Effect::PickPhoto { max_side, on: on(g, f) },
            Effect::Fetch { url, body, on: g } => Effect::Fetch { url, body, on: on(g, f) },
            Effect::FetchFile { path, on: g } => Effect::FetchFile { path, on: on(g, f) },
            Effect::Sfx(s) => Effect::Sfx(s),
            Effect::Fx(x) => Effect::Fx(x),
            Effect::Buzz(n) => Effect::Buzz(n),
            Effect::Print => Effect::Print,
            Effect::Download { name, mime, bytes } => Effect::Download { name, mime, bytes },
            Effect::Tell => Effect::Tell,
            #[cfg(target_arch = "wasm32")]
            Effect::Web(g) => {
                let f = f.clone();
                Effect::Web(Box::new(move |p| g(&p.map_from(f))))
            }
        }
    }
}

/// A scored action on its way to the host page. Build it with [`Scored::new`].
#[derive(Clone, Debug, Default)]
pub struct Scored {
    pub item: String,
    pub correct: Option<bool>,
    pub error: Option<ErrorType>,
    pub hints: Option<u32>,
    pub confidence: Option<Confidence>,
    pub ms: Option<f64>,
    pub detail: Map<String, Value>,
}

impl Scored {
    pub fn new(item: impl Into<String>) -> Scored {
        Scored { item: item.into(), ..Scored::default() }
    }
    pub fn right(mut self, yes: bool) -> Scored {
        self.correct = Some(yes);
        self
    }
    /// What kind of mistake it was. Leave it out when the answer was right.
    pub fn error(mut self, e: impl Into<Option<ErrorType>>) -> Scored {
        self.error = e.into();
        self
    }
    pub fn hints(mut self, n: u32) -> Scored {
        self.hints = Some(n);
        self
    }
    pub fn confidence(mut self, c: Confidence) -> Scored {
        self.confidence = Some(c);
        self
    }
    pub fn ms(mut self, ms: f64) -> Scored {
        self.ms = Some(ms.round());
        self
    }
    /// The word or character the action was about, in characters. Other applets use it.
    pub fn word(self, w: &str) -> Scored {
        self.with("word", w)
    }
    /// The kind of knowledge the action showed. Other applets use it.
    pub fn skill(self, s: Skill) -> Scored {
        let v = serde_json::to_value(s).unwrap_or(Value::Null);
        self.with("skill", v)
    }
    pub fn with(mut self, key: &str, v: impl Into<Value>) -> Scored {
        self.detail.insert(key.into(), v.into());
        self
    }
}

/// What an applet can ask for while it handles a message.
pub struct Cx<M> {
    pub env: Rc<Env>,
    pub store: Store,
    /// Milliseconds since 1970, with fractions. Use it for dates and for durations.
    pub now: f64,
    /// Minutes to add to UTC to get local time.
    pub offset_min: f64,
    pub rng: Rng,
    pub online: bool,
    /// The learner asked for reduced motion.
    pub still: bool,
    pub ruby: Ruby,
    out: Vec<Effect<M>>,
    ids: Rc<Cell<u32>>,
}

impl<M: 'static> Cx<M> {
    pub(crate) fn new(env: Rc<Env>, store: Store, now: f64, rng: Rng, ids: Rc<Cell<u32>>) -> Cx<M> {
        Cx { env, store, now, offset_min: 0.0, rng, online: true, still: false, ruby: Ruby::Zhuyin, out: Vec::new(), ids }
    }
    pub(crate) fn take(&mut self) -> Vec<Effect<M>> {
        std::mem::take(&mut self.out)
    }
    pub fn push(&mut self, e: Effect<M>) {
        self.out.push(e);
    }

    /// Runs a part that has its own message type. Its requests come back as `wrap(message)`.
    pub fn part<P: 'static, R>(&mut self, wrap: impl Fn(P) -> M + 'static, f: impl FnOnce(&mut Cx<P>) -> R) -> R {
        let mut c: Cx<P> = Cx {
            env: self.env.clone(),
            store: self.store.clone(),
            now: self.now,
            offset_min: self.offset_min,
            rng: self.rng.clone(),
            online: self.online,
            still: self.still,
            ruby: self.ruby,
            out: Vec::new(),
            ids: self.ids.clone(),
        };
        let r = f(&mut c);
        self.rng = c.rng.clone();
        let wrap: Rc<dyn Fn(P) -> M> = Rc::new(wrap);
        self.out.extend(c.take().into_iter().map(|e| e.map(&wrap)));
        r
    }

    /// Records one scored action and sends exactly one `applet:result`.
    pub fn result(&mut self, s: Scored) {
        let r = AppletResult {
            applet: self.env.meta.slug.into(),
            learner_id: self.env.config.learner_id.clone(),
            item_id: s.item,
            at: crate::time::iso(self.now),
            correct: s.correct,
            error_type: s.error,
            hints_used: s.hints,
            confidence: s.confidence,
            duration_ms: s.ms,
            detail: if s.detail.is_empty() { None } else { Some(s.detail) },
        };
        self.store.append(&r);
        self.out.push(Effect::Result(r));
        self.out.push(Effect::Tell);
    }
    /// Sends `applet:complete`. `summary` is a JSON object, for example `{"right": 8, "misses": 2}`.
    pub fn complete(&mut self, summary: Value) {
        self.out.push(Effect::Complete(summary));
    }
    /// Tells the host page about a problem and goes on.
    pub fn report(&mut self, code: ErrorCode, message: impl Into<String>) {
        self.out.push(Effect::Report(Fault::new(code, message)));
    }
    /// Stops the applet and shows why.
    pub fn fail(&mut self, f: Fault) {
        self.out.push(Effect::Fail(f));
    }
    /// Speaks a short message through the screen reader.
    pub fn announce(&mut self, s: impl Into<String>) {
        self.out.push(Effect::Announce(s.into()));
    }
    /// Moves the keyboard focus to the element with this id once the screen has changed.
    pub fn focus(&mut self, id: impl Into<String>) {
        self.out.push(Effect::Focus(id.into()));
    }
    /// Sends `msg` after `ms` milliseconds. Returns a number for [`Cx::cancel`].
    pub fn after(&mut self, ms: f64, msg: M) -> u32 {
        let id = self.ids.get() + 1;
        self.ids.set(id);
        self.out.push(Effect::After { id, ms, msg });
        id
    }
    pub fn cancel(&mut self, id: u32) {
        self.out.push(Effect::Cancel(id));
    }
    /// Plays sound. A new request stops the one before it.
    pub fn play(&mut self, what: Play, on: impl Fn(Sound) -> Option<M> + 'static) {
        self.out.push(Effect::Play { what, on: Rc::new(on) });
    }
    /// Plays a word or phrase and needs no answer.
    pub fn say(&mut self, clip: Clip) {
        self.play(Play::one(clip), |_| None);
    }
    /// Plays the learner's own recording.
    pub fn play_back(&mut self, what: Recording, on: impl Fn(Sound) -> Option<M> + 'static) {
        self.out.push(Effect::PlayBack { what, on: Rc::new(on) });
    }
    /// Stops all sound.
    pub fn hush(&mut self) {
        self.out.push(Effect::Hush);
    }
    pub fn open_mic(&mut self, on: impl Fn(Mic) -> Option<M> + 'static) {
        self.out.push(Effect::OpenMic { on: Rc::new(on) });
    }
    /// Records until [`Cx::stop_recording`] or `max_ms`, then sends [`Mic::Done`].
    pub fn record(&mut self, max_ms: f64, on: impl Fn(Mic) -> Option<M> + 'static) {
        self.out.push(Effect::Record { max_ms, on: Rc::new(on) });
    }
    pub fn stop_recording(&mut self) {
        self.out.push(Effect::StopRecord);
    }
    /// Starts the browser's speech recognition. Tell the learner first that the browser may
    /// send the sound to its maker's server.
    pub fn listen(&mut self, on: impl Fn(Heard) -> Option<M> + 'static) {
        self.out.push(Effect::Listen { on: Rc::new(on) });
    }
    pub fn stop_listening(&mut self) {
        self.out.push(Effect::StopListen);
    }
    pub fn camera(&mut self, on: impl Fn(Photo) -> Option<M> + 'static) {
        self.out.push(Effect::Camera { on: Rc::new(on) });
    }
    /// Takes a still from the camera. The longer side has at most `max_side` pixels.
    pub fn snap(&mut self, max_side: u32, on: impl Fn(Photo) -> Option<M> + 'static) {
        self.out.push(Effect::Snap { max_side, on: Rc::new(on) });
    }
    pub fn stop_camera(&mut self) {
        self.out.push(Effect::StopCamera);
    }
    pub fn pick_photo(&mut self, max_side: u32, on: impl Fn(Photo) -> Option<M> + 'static) {
        self.out.push(Effect::PickPhoto { max_side, on: Rc::new(on) });
    }
    /// Reads a file from `/packs`, for example `"strokes/684c.json"`.
    pub fn fetch_pack(&mut self, path: &str, on: impl Fn(Result<String, Fault>) -> Option<M> + 'static) {
        self.out.push(Effect::Fetch { url: format!("pack:{path}"), body: None, on: Rc::new(on) });
    }
    /// Reads a large binary file from `/packs` and keeps it in the browser, so that the next
    /// visit needs no connection.
    pub fn fetch_file(&mut self, path: &str, on: impl Fn(Loaded) -> Option<M> + 'static) {
        self.out.push(Effect::FetchFile { path: path.into(), on: Rc::new(on) });
    }
    /// Sends JSON to an address the host page configured. Never call it with any other address.
    pub fn post(&mut self, url: &str, body: String, on: impl Fn(Result<String, Fault>) -> Option<M> + 'static) {
        self.out.push(Effect::Fetch { url: url.into(), body: Some(body), on: Rc::new(on) });
    }
    pub fn sfx(&mut self, s: Sfx) {
        self.out.push(Effect::Sfx(s));
    }
    pub fn fx(&mut self, f: Fx) {
        self.out.push(Effect::Fx(f));
    }
    /// Vibrates a phone for `ms` milliseconds, where the browser allows it.
    pub fn buzz(&mut self, ms: u32) {
        self.out.push(Effect::Buzz(ms));
    }
    /// Opens the print dialog. Elements with the class `noprint` are left out.
    pub fn print(&mut self) {
        self.out.push(Effect::Print);
    }
    pub fn download(&mut self, name: impl Into<String>, mime: &'static str, bytes: Vec<u8>) {
        self.out.push(Effect::Download { name: name.into(), mime, bytes: Rc::new(bytes) });
    }
    /// Says that shared records changed, so other applets on the page read them again.
    /// [`Cx::result`] does this by itself.
    pub fn tell(&mut self) {
        self.out.push(Effect::Tell);
    }
    /// Direct access to the page, for the few applets that need WebGL.
    #[cfg(target_arch = "wasm32")]
    pub fn web(&mut self, f: impl FnOnce(&crate::web::Port<M>) + 'static) {
        self.out.push(Effect::Web(Box::new(f)));
    }
}

/// What a view can read.
pub struct Vx<'a> {
    pub env: &'a Env,
    pub store: &'a Store,
    pub now: f64,
    pub offset_min: f64,
    /// The reading aid the learner chose.
    pub ruby: Ruby,
    pub prefs: Prefs,
    /// Payload of the draggable that is picked up.
    pub picked: Option<&'a str>,
    pub still: bool,
    pub online: bool,
    /// Width of the applet on the page in pixels.
    pub width: f32,
    pub notes: Rc<BTreeMap<String, WordNote>>,
}

impl Vx<'_> {
    /// Reading aid for one word: the learner's choice for that word, or the general one.
    pub fn ruby_for(&self, w: &str) -> Ruby {
        self.notes.get(w).and_then(|n| n.ruby).unwrap_or(self.ruby)
    }
    /// "Aligned with … Book 1, Lesson 2 …", the only way a lesson may be named.
    pub fn citation(l: LessonRef) -> Str {
        format!(
            "Aligned with A Course in Contemporary Chinese, Book {}, Lesson {}. Not affiliated with or endorsed by NTNU Mandarin Training Center or Linking Publishing.",
            l.book, l.lesson
        )
        .into()
    }
}
