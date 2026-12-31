use crate::node::{Node, Rect, Str};
use crate::rng::Rng;
use crate::store::{Prefs, Store, WordNote};
use crate::types::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use ts_lang::lexicon::Lexicon;
use ts_lang::syllable::{self, Syl};
use ts_packs::{BookPack, BookPicture, BookWord, CueItem, LexEntry, Line, Pack, Sentence, Tok, TonePairWord};

pub use ts_audio::sfx::Sfx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    Numbers,
    Tiles,
    Pen,
}

#[derive(Clone, Copy, Debug)]
pub struct Meta {
    pub no: u16,

    pub slug: &'static str,
    pub title: &'static str,

    pub how: &'static str,

    pub packs: &'static [&'static str],

    pub states: &'static [&'static str],

    pub keys: &'static [Keys],

    pub note: &'static str,
}

pub trait Applet: Sized + 'static {
    type Msg: Clone + 'static;
    const META: Meta;

    const CSS: &'static str = "";

    fn init(cx: &mut Cx<Self::Msg>, saved: Option<Value>) -> Result<Self, Fault>;

    fn update(&mut self, msg: Self::Msg, cx: &mut Cx<Self::Msg>);

    fn view(&self, vx: &Vx) -> Node<Self::Msg>;

    fn state(&self) -> &'static str;

    fn save(&self) -> Value;

    fn animating(&self) -> bool {
        false
    }
    fn tick(&mut self, _cx: &mut Cx<Self::Msg>) {}

    fn store_changed(&mut self, _cx: &mut Cx<Self::Msg>) {}

    fn card(&mut self, _what: &CardEvent, _cx: &mut Cx<Self::Msg>) {}
}

#[derive(Clone, Debug, PartialEq)]
pub enum CardEvent {
    Opened(String),
    Closed,

    Status(String, crate::store::Status),

    Reading(String, Ruby),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordTap {
    pub w: String,

    pub id: String,

    pub en: Option<String>,
    pub zy: Option<String>,
    pub py: Option<String>,

    pub rect: Rect,
    pub room: (f32, f32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    pub id: String,
    pub w: String,
    pub syl: Vec<Syl>,

    pub zy: String,

    pub py: String,
    pub en: String,
    pub pos: String,
    pub mw: Vec<String>,
    pub tags: Vec<String>,

    pub level: u8,
    pub lesson: Option<LessonRef>,
    pub audio: Vec<AudioRef>,

    pub parts: Vec<String>,
}

impl Word {
    pub fn has_tag(&self, t: &str) -> bool {
        self.tags.iter().any(|x| x == t)
    }

    pub fn tones(&self) -> Vec<u8> {
        self.syl.iter().map(|s| s.tone).collect()
    }

    pub fn reading(&self, r: Ruby) -> &str {
        if r == Ruby::Pinyin { &self.py } else { &self.zy }
    }
}

pub struct Env {
    pub meta: Meta,
    pub config: Config,

    pub words: Vec<Word>,

    pub from: u8,
    pub page: String,
    pub book: Option<Rc<BookPack>>,
    everyday: Rc<Vec<Word>>,

    pub left_out: Vec<String>,
    pub lex: Rc<Lexicon>,
    packs: BTreeMap<String, Rc<str>>,
    by_word: BTreeMap<String, usize>,
    reach: Rc<Reach>,
}

#[derive(Debug, Default)]
pub struct Reach {
    offline: Cell<bool>,
    loaded: RefCell<BTreeSet<String>>,
    waiting: RefCell<BTreeSet<String>>,
}

impl Reach {
    pub fn online(&self) -> bool {
        !self.offline.get()
    }
    pub fn set_online(&self, yes: bool) {
        self.offline.set(!yes);
    }
    pub fn has(&self, url: &str) -> bool {
        url.starts_with("data:") || self.loaded.borrow().contains(url)
    }
    pub fn forget(&self) {
        self.loaded.borrow_mut().clear();
    }
    pub fn add(&self, url: &str) {
        self.loaded.borrow_mut().insert(url.to_string());
    }

    pub fn loading(&self) -> bool {
        self.online() && !self.waiting.borrow().is_empty()
    }
    pub fn ask(&self, what: &str) -> bool {
        self.waiting.borrow_mut().insert(what.to_string())
    }
    pub fn settle(&self, what: &str) {
        self.waiting.borrow_mut().remove(what);
    }
    pub fn stop_waiting(&self) {
        self.waiting.borrow_mut().clear();
    }
}

impl Env {
    pub fn new(meta: Meta, config: Config, packs: BTreeMap<String, Rc<str>>, reach: Rc<Reach>, chosen: Option<u8>) -> Result<Env, Fault> {
        let parse = |name: &str| -> Result<Option<Vec<LexEntry>>, Fault> {
            match packs.get(name) {
                Some(t) => Vec::<LexEntry>::read(t).map(Some).map_err(|e| Fault::pack(name, e)),
                None => Ok(None),
            }
        };
        let mut entries = parse("lexicon")?.unwrap_or_default();
        let list: VocabList = match (&config.vocab, packs.get("vocab")) {
            (Some(v), _) => v.clone(),
            (None, Some(t)) => VocabList::read(t).map_err(|e| Fault::pack("vocab", e))?,
            (None, None) => VocabList { version: 1, source: VocabSource::Student, items: vec![] },
        };
        let known: BTreeMap<String, LexEntry> = entries.iter().map(|e| (e.w.clone(), e.clone())).collect();
        let mut words = Vec::new();
        let mut left_out = Vec::new();
        for it in list.items {
            match fill(&it, known.get(&it.hanzi)) {
                Some(w) => {
                    if !known.contains_key(&w.w) {
                        entries.push(LexEntry {
                            w: w.w.clone(),
                            zy: w.zy.clone(),
                            py: w.py.clone(),
                            en: w.en.clone(),
                            pos: it.pos.clone(),
                            mw: w.mw.clone(),
                            audio: vec![],
                        });
                    }
                    words.push(w);
                }
                None => left_out.push(it.hanzi),
            }
        }
        let mut book: Option<BookPack> = packs.get(BOOK).map(|t| BookPack::read(t)).transpose().map_err(|e| Fault::pack(BOOK, e))?;
        if let Some(b) = &mut book {
            b.lessons.sort_by_cached_key(|l| l.lesson);
            let listed: BTreeSet<String> = entries.iter().map(|e| e.w.clone()).collect();
            let mut more: BTreeMap<String, LexEntry> = BTreeMap::new();
            for w in b.lessons.iter().flat_map(|l| of_the_book(b, l.lesson)).filter(|w| !listed.contains(&w.w)) {
                more.entry(w.w.clone()).or_insert(LexEntry { w: w.w, zy: w.zy, py: w.py, en: w.en, pos: None, mw: vec![], audio: vec![] });
            }
            entries.extend(more.into_values());
        }
        let mut env = Env {
            meta,
            config,
            words: vec![],
            from: EVERYDAY,
            page: String::new(),
            book: book.map(Rc::new),
            everyday: Rc::new(words),
            left_out,
            lex: Rc::new(Lexicon::new(entries)),
            packs,
            by_word: BTreeMap::new(),
            reach,
        };
        env.take_words(chosen);
        Ok(env)
    }

    pub(crate) fn with_lesson(&self, lesson: u8) -> Env {
        let mut env = Env {
            meta: self.meta,
            config: self.config.clone(),
            words: vec![],
            from: EVERYDAY,
            page: String::new(),
            book: self.book.clone(),
            everyday: self.everyday.clone(),
            left_out: self.left_out.clone(),
            lex: self.lex.clone(),
            packs: self.packs.clone(),
            by_word: BTreeMap::new(),
            reach: self.reach.clone(),
        };
        env.take_words(Some(lesson));
        env
    }

    fn take_words(&mut self, chosen: Option<u8>) {
        self.words = self.everyday.to_vec();
        if self.book.is_some() {
            let first = if self.config.vocab.is_some() { EVERYDAY } else { FIRST_LESSON };
            let asked = self.option("lesson", first);
            let given: Vec<String> = self.option("words", vec![]);
            let own: Vec<Word> = given.iter().filter_map(|w| self.find(w)).collect();
            self.page = match (own.is_empty(), self.config.flag("stay")) {
                (false, _) => given.join(" "),
                (true, true) => format!("lesson {asked}"),
                (true, false) => String::new(),
            };
            let from = if self.page.is_empty() { chosen.unwrap_or(asked) } else { asked };
            let lesson = self.lesson_words(from);
            if !own.is_empty() {
                self.words = own;
            } else if !lesson.is_empty() {
                (self.from, self.words) = (from, lesson);
            }
        }
        self.by_word = self.words.iter().enumerate().map(|(i, w)| (w.w.clone(), i)).collect();
    }

    fn find(&self, w: &str) -> Option<Word> {
        let of_a_lesson =
            || self.book.iter().flat_map(|b| &b.lessons).find_map(|l| self.lesson_words(l.lesson).into_iter().find(|x| x.w == w));
        self.everyday.iter().find(|x| x.w == w).cloned().or_else(of_a_lesson)
    }

    pub fn lesson_words(&self, lesson: u8) -> Vec<Word> {
        let of = self.book.as_ref().map(|b| of_the_book(b, lesson)).unwrap_or_default();
        let with_kind = |w: Word| Word { pos: self.lex.get(&w.w).and_then(|e| e.pos.clone()).unwrap_or_default(), ..w };
        of.into_iter().map(with_kind).collect()
    }

    pub fn met_words(&self) -> Vec<Word> {
        let mut out = self.words.clone();
        for lesson in (FIRST_LESSON..self.from).rev() {
            let new: Vec<Word> = self.lesson_words(lesson).into_iter().filter(|w| out.iter().all(|x| x.w != w.w)).collect();
            out.extend(new);
        }
        out
    }

    pub fn pictures(&self) -> Vec<(BookPicture, Word)> {
        let Some(book) = &self.book else { return vec![] };
        let met = book.lessons.iter().filter(|l| l.lesson <= self.from);
        let of = |lesson: u8, p: &BookPicture| {
            let w = BookWord { w: p.w.clone(), py: p.py.clone(), en: p.en.clone(), parts: p.parts.clone(), audio: p.audio.clone() };
            Some((p.clone(), book_word(book, lesson, &w)?))
        };
        met.flat_map(|l| l.pictures.iter().filter_map(move |p| of(l.lesson, p))).collect()
    }

    pub(crate) fn words_key(&self) -> String {
        if self.page.is_empty() { format!("lesson {}, chosen", self.from) } else { self.page.clone() }
    }

    pub fn pack<T: Pack>(&self, name: &str) -> Result<T, Fault> {
        let t = self.packs.get(name).ok_or_else(|| Fault::pack(name, "it is missing"))?;
        T::read(t).map_err(|e| Fault::pack(name, e))
    }
    pub fn has_pack(&self, name: &str) -> bool {
        self.packs.contains_key(name)
    }

    pub fn online(&self) -> bool {
        self.reach.online()
    }

    pub fn option<T: DeserializeOwned>(&self, name: &str, or: T) -> T {
        self.config.option(name).unwrap_or(or)
    }

    pub fn word(&self, w: &str) -> Option<&Word> {
        self.by_word.get(w).map(|i| &self.words[*i])
    }

    pub fn fill(&self, it: &VocabItem) -> Option<Word> {
        fill(it, self.lex.get(&it.hanzi))
    }

    pub fn gloss(&self, t: &Tok) -> String {
        t.en.clone().or_else(|| self.lex.get(&t.w).map(|e| e.en.clone())).unwrap_or_default()
    }

    pub fn spoken(&self, toks: &[Tok]) -> Vec<ts_lang::sandhi::Spoken> {
        ts_lang::sandhi::apply(&self.lex.words_for_sandhi(toks))
    }

    pub fn clip(&self, toks: &[Tok]) -> Option<Clip> {
        self.clip_word(self.word(&ts_packs::text(toks))?)
    }

    pub fn clip_word(&self, w: &Word) -> Option<Clip> {
        self.say(Voice::default(), w)
    }

    pub fn say(&self, voice: Voice, what: &impl Spoken) -> Option<Clip> {
        let all: Vec<&AudioRef> = what.audio().iter().filter(|a| voice.fits(a)).collect();
        let (before, from) = all.split_at(voice.turn % all.len().max(1));
        let a = from.iter().chain(before).find(|a| self.reach.online() || self.reach.has(&a.url))?;
        Some(Clip { text: what.text(), url: a.url.clone() })
    }

    pub fn by(&self, speaker: &str, what: &impl Spoken) -> Option<Clip> {
        let a = what.audio().iter().find(|a| a.speaker == speaker && (self.reach.online() || self.reach.has(&a.url)))?;
        Some(Clip { text: what.text(), url: a.url.clone() })
    }

    pub fn everyday(&self) -> &[Word] {
        &self.everyday
    }

    pub fn toks(&self, text: &str) -> Vec<Tok> {
        self.lex.segment(text).into_iter().map(|s| Tok::new(s.w)).collect()
    }
}

pub const EVERYDAY: u8 = 0;
const FIRST_LESSON: u8 = 1;
pub(crate) const BOOK: &str = "book1";

fn of_the_book(book: &BookPack, lesson: u8) -> Vec<Word> {
    let of = book.lessons.iter().find(|l| l.lesson == lesson);
    of.map(|l| l.words.iter().filter_map(|w| book_word(book, lesson, w)).collect()).unwrap_or_default()
}

fn book_word(book: &BookPack, lesson: u8, w: &BookWord) -> Option<Word> {
    let syl = syllable::parse_pinyin(&w.py)?;
    let zy = syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ");
    Some(Word {
        id: format!("b{}l{lesson}-{}", book.book, w.w),
        w: w.w.clone(),
        syl,
        zy,
        py: w.py.clone(),
        en: w.en.clone(),
        level: 1,
        lesson: Some(LessonRef { book: book.book, lesson }),
        audio: w.audio.clone(),
        parts: w.parts.clone(),
        ..Word::default()
    })
}

fn fill(it: &VocabItem, lex: Option<&LexEntry>) -> Option<Word> {
    let syl = it
        .zhuyin
        .as_deref()
        .and_then(syllable::parse_zhuyin)
        .or_else(|| it.pinyin.as_deref().and_then(syllable::parse_pinyin))
        .or_else(|| lex.and_then(|e| syllable::parse_zhuyin(&e.zy)))
        .filter(|s| !s.is_empty())?;
    let same = lex.filter(|e| syllable::parse_zhuyin(&e.zy).as_ref() == Some(&syl));
    let en = if it.gloss.trim().is_empty() { same.map(|e| e.en.clone()).unwrap_or_default() } else { it.gloss.clone() };
    let join = |f: fn(&Syl) -> String| syl.iter().map(f).collect::<Vec<_>>().join(" ");
    Some(Word {
        id: it.id.clone(),
        w: it.hanzi.clone(),
        zy: join(Syl::zhuyin),
        py: join(Syl::pinyin),
        syl,
        en,
        pos: it.pos.clone().or_else(|| lex.and_then(|e| e.pos.clone())).unwrap_or_default(),
        mw: if it.measure_words.is_empty() { lex.map(|e| e.mw.clone()).unwrap_or_default() } else { it.measure_words.clone() },
        tags: it.tags.clone(),
        level: it.level(),
        lesson: it.lesson,
        audio: it.audio.clone(),
        parts: vec![],
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub text: String,
    pub url: String,
}

pub trait Spoken {
    fn text(&self) -> String;
    fn audio(&self) -> &[AudioRef];
}

macro_rules! spoken {
    ($($of:ty, $me:ident => $text:expr;)*) => {
        $(impl Spoken for $of {
            fn text(&self) -> String {
                let $me = self;
                $text
            }
            fn audio(&self) -> &[AudioRef] {
                &self.audio
            }
        })*
    };
}
spoken! {
    Word, me => me.w.clone();
    LexEntry, me => me.w.clone();
    TonePairWord, me => me.w.clone();
    Sentence, me => ts_packs::text(&me.t);
    Line, me => ts_packs::text(&me.t);
    CueItem, me => ts_packs::text(&me.t);
}

pub const TONES_NOT_CHECKED_BY_EAR: [&str; 2] = ["阿迪", "金多恩"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    turn: usize,
    for_tones: bool,
}

impl Voice {
    pub const COUNT: usize = 6;

    pub fn turn(n: usize) -> Voice {
        Voice { turn: n, for_tones: false }
    }
    pub fn for_tones(n: usize) -> Voice {
        Voice { turn: n, for_tones: true }
    }

    pub fn fits(self, a: &AudioRef) -> bool {
        !self.for_tones || !TONES_NOT_CHECKED_BY_EAR.contains(&a.speaker.as_str())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    pub clips: Vec<Clip>,

    pub rate: f32,

    pub gap: f32,
    pub wait: f32,
}

impl Play {
    pub fn one(clip: Clip) -> Play {
        Play { clips: vec![clip], rate: 1.0, gap: 0.0, wait: 0.0 }
    }
    pub fn many(clips: Vec<Clip>) -> Play {
        Play { clips, rate: 1.0, gap: 350.0, wait: 0.0 }
    }

    pub fn after_the_answer(mut self) -> Play {
        self.wait = 220.0;
        self
    }
    pub fn rate(mut self, r: f32) -> Play {
        self.rate = r;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    Started,

    At(usize),
    Ended,
    Failed(String),
}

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
    Recording,

    Level(f32),
    Done(Recording),
    Denied,
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Listening,

    Partial(String),
    Final(String),
    NoSpeech,
    Denied,

    Unsupported,
    Network,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Rc<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Photo {
    Open,
    Taken(Image),
    Denied,
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fx {
    Shake { at: String },
    Pop { at: String },
}

impl Fx {
    pub fn at(&self) -> &str {
        let (Fx::Shake { at } | Fx::Pop { at }) = self;
        at
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Loaded {
    Part { got: usize, of: usize },
    Done(Rc<Vec<u8>>),
    Failed(Fault),
}

type OnFn<E, M> = Rc<dyn Fn(E) -> Option<M>>;

#[cfg(target_arch = "wasm32")]
type WithPage<M> = Box<dyn FnOnce(&crate::web::Port<M>)>;

pub enum Effect<M> {
    Result(AppletResult),
    Complete(Value),

    Report(Fault),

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
    SoundOf {
        clip: Clip,
        on: OnFn<Option<Recording>, M>,
    },
    Hush,
    Preload(Vec<Clip>),
    Letters(String),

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
    Print {
        pages: Rc<Vec<String>>,
        mm: (f32, f32),
        on: OnFn<bool, M>,
    },
    Download {
        name: String,
        mime: &'static str,
        bytes: Rc<Vec<u8>>,
    },

    Tell,
    WordsFrom(u8),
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
            Effect::SoundOf { clip, on: g } => Effect::SoundOf { clip, on: on(g, f) },
            Effect::Hush => Effect::Hush,
            Effect::Preload(c) => Effect::Preload(c),
            Effect::Letters(s) => Effect::Letters(s),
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
            Effect::Print { pages, mm, on: g } => Effect::Print { pages, mm, on: on(g, f) },
            Effect::Download { name, mime, bytes } => Effect::Download { name, mime, bytes },
            Effect::Tell => Effect::Tell,
            Effect::WordsFrom(n) => Effect::WordsFrom(n),
            #[cfg(target_arch = "wasm32")]
            Effect::Web(g) => {
                let f = f.clone();
                Effect::Web(Box::new(move |p| g(&p.map_from(f))))
            }
        }
    }
}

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

    pub fn word(self, w: &str) -> Scored {
        self.with("word", w)
    }

    pub fn skill(self, s: Skill) -> Scored {
        let v = serde_json::to_value(s).unwrap_or(Value::Null);
        self.with("skill", v)
    }
    pub fn with(mut self, key: &str, v: impl Into<Value>) -> Scored {
        self.detail.insert(key.into(), v.into());
        self
    }
}

pub struct Cx<M> {
    pub env: Rc<Env>,
    pub store: Store,

    pub now: f64,

    pub offset_min: f64,
    pub rng: Rng,
    pub online: bool,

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

    pub fn complete(&mut self, summary: Value) {
        self.out.push(Effect::Complete(summary));
    }

    pub fn report(&mut self, code: ErrorCode, message: impl Into<String>) {
        self.out.push(Effect::Report(Fault::new(code, message)));
    }

    pub fn fail(&mut self, f: Fault) {
        self.out.push(Effect::Fail(f));
    }

    pub fn announce(&mut self, s: impl Into<String>) {
        self.out.push(Effect::Announce(s.into()));
    }

    pub fn focus(&mut self, id: impl Into<String>) {
        self.out.push(Effect::Focus(id.into()));
    }

    pub fn after(&mut self, ms: f64, msg: M) -> u32 {
        let id = self.ids.get() + 1;
        self.ids.set(id);
        self.out.push(Effect::After { id, ms, msg });
        id
    }
    pub fn cancel(&mut self, id: u32) {
        self.out.push(Effect::Cancel(id));
    }

    pub fn play(&mut self, what: Play, on: impl Fn(Sound) -> Option<M> + 'static) {
        self.out.push(Effect::Play { what, on: Rc::new(on) });
    }

    pub fn say(&mut self, clip: Clip) {
        self.play(Play::one(clip), |_| None);
    }

    pub fn play_back(&mut self, what: Recording, on: impl Fn(Sound) -> Option<M> + 'static) {
        self.out.push(Effect::PlayBack { what, on: Rc::new(on) });
    }

    pub fn sound_of(&mut self, clip: Clip, on: impl Fn(Option<Recording>) -> Option<M> + 'static) {
        self.out.push(Effect::SoundOf { clip, on: Rc::new(on) });
    }

    pub fn hush(&mut self) {
        self.out.push(Effect::Hush);
    }
    pub fn preload(&mut self, clips: impl IntoIterator<Item = Clip>) {
        self.out.push(Effect::Preload(clips.into_iter().collect()));
    }
    pub fn letters(&mut self, text: impl Into<String>) {
        self.out.push(Effect::Letters(text.into()));
    }
    pub fn open_mic(&mut self, on: impl Fn(Mic) -> Option<M> + 'static) {
        self.out.push(Effect::OpenMic { on: Rc::new(on) });
    }

    pub fn record(&mut self, max_ms: f64, on: impl Fn(Mic) -> Option<M> + 'static) {
        self.out.push(Effect::Record { max_ms, on: Rc::new(on) });
    }
    pub fn stop_recording(&mut self) {
        self.out.push(Effect::StopRecord);
    }

    pub fn listen(&mut self, on: impl Fn(Heard) -> Option<M> + 'static) {
        self.out.push(Effect::Listen { on: Rc::new(on) });
    }
    pub fn stop_listening(&mut self) {
        self.out.push(Effect::StopListen);
    }
    pub fn camera(&mut self, on: impl Fn(Photo) -> Option<M> + 'static) {
        self.out.push(Effect::Camera { on: Rc::new(on) });
    }

    pub fn snap(&mut self, max_side: u32, on: impl Fn(Photo) -> Option<M> + 'static) {
        self.out.push(Effect::Snap { max_side, on: Rc::new(on) });
    }
    pub fn stop_camera(&mut self) {
        self.out.push(Effect::StopCamera);
    }
    pub fn pick_photo(&mut self, max_side: u32, on: impl Fn(Photo) -> Option<M> + 'static) {
        self.out.push(Effect::PickPhoto { max_side, on: Rc::new(on) });
    }

    pub fn fetch_pack(&mut self, path: &str, on: impl Fn(Result<String, Fault>) -> Option<M> + 'static) {
        self.out.push(Effect::Fetch { url: format!("pack:{path}"), body: None, on: Rc::new(on) });
    }

    pub fn fetch_file(&mut self, path: &str, on: impl Fn(Loaded) -> Option<M> + 'static) {
        self.out.push(Effect::FetchFile { path: path.into(), on: Rc::new(on) });
    }

    pub fn post(&mut self, url: &str, body: String, on: impl Fn(Result<String, Fault>) -> Option<M> + 'static) {
        self.out.push(Effect::Fetch { url: url.into(), body: Some(body), on: Rc::new(on) });
    }
    pub fn sfx(&mut self, s: Sfx) {
        self.out.push(Effect::Sfx(s));
    }
    pub fn fx(&mut self, f: Fx) {
        self.out.push(Effect::Fx(f));
    }

    pub fn buzz(&mut self, ms: u32) {
        self.out.push(Effect::Buzz(ms));
    }

    pub fn print(&mut self, pages: Vec<String>, mm: (f32, f32), on: impl Fn(bool) -> Option<M> + 'static) {
        self.out.push(Effect::Print { pages: Rc::new(pages), mm, on: Rc::new(on) });
    }
    pub fn download(&mut self, name: impl Into<String>, mime: &'static str, bytes: Vec<u8>) {
        self.out.push(Effect::Download { name: name.into(), mime, bytes: Rc::new(bytes) });
    }

    pub fn words_from(&mut self, lesson: u8) {
        self.out.push(Effect::WordsFrom(lesson));
    }
    pub fn tell(&mut self) {
        self.out.push(Effect::Tell);
    }

    pub fn reveal(&mut self, id: impl Into<String>) {
        let id = id.into();
        #[cfg(target_arch = "wasm32")]
        self.web(move |p| p.reveal(&id));
        #[cfg(not(target_arch = "wasm32"))]
        drop(id);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn web(&mut self, f: impl FnOnce(&crate::web::Port<M>) + 'static) {
        self.out.push(Effect::Web(Box::new(f)));
    }
}

pub struct Vx<'a> {
    pub env: &'a Env,
    pub store: &'a Store,
    pub now: f64,
    pub offset_min: f64,

    pub ruby: Ruby,
    pub prefs: Prefs,

    pub picked: Option<&'a str>,
    pub still: bool,
    pub online: bool,

    pub width: f32,
    pub notes: Rc<BTreeMap<String, WordNote>>,
}

impl Vx<'_> {
    pub fn ruby_for(&self, w: &str) -> Ruby {
        self.notes.get(w).and_then(|n| n.ruby).unwrap_or(self.ruby)
    }

    pub fn citation(l: LessonRef) -> Str {
        format!(
            "Aligned with A Course in Contemporary Chinese, Book {}, Lesson {}. Not affiliated with or endorsed by NTNU Mandarin Training Center or Linking Publishing.",
            l.book, l.lesson
        )
        .into()
    }
}
