use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod checker;
pub mod read;
pub use checker::*;
pub use read::Pack;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Subject,
    Time,
    Place,
    Manner,
    Verb,
    Object,
    Complement,

    Marker,

    Particle,
    Adverb,

    Auxiliary,
    Number,
    Measure,
    Connector,
    Question,
    Adjective,

    Punct,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Subject => "subject",
            Role::Time => "time",
            Role::Place => "place",
            Role::Manner => "manner",
            Role::Verb => "verb",
            Role::Object => "object",
            Role::Complement => "complement",
            Role::Marker => "marker",
            Role::Particle => "particle",
            Role::Adverb => "adverb",
            Role::Auxiliary => "helping verb",
            Role::Number => "number",
            Role::Measure => "measure word",
            Role::Connector => "connector",
            Role::Question => "question word",
            Role::Adjective => "adjective",
            Role::Punct => "punctuation",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "TokIn", into = "TokIn")]
pub struct Tok {
    pub w: String,
    pub r: Option<Role>,

    pub en: Option<String>,

    pub zy: Option<String>,
    pub py: Option<String>,

    pub k: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum TokIn {
    Plain(String),
    Full {
        w: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        r: Option<Role>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        en: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        zy: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        py: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        k: Vec<String>,
    },
}

impl From<TokIn> for Tok {
    fn from(t: TokIn) -> Self {
        match t {
            TokIn::Plain(w) => Tok { w, ..Tok::default() },
            TokIn::Full { w, r, en, zy, py, k } => Tok { w, r, en, zy, py, k },
        }
    }
}

impl From<Tok> for TokIn {
    fn from(t: Tok) -> Self {
        if t.r.is_none() && t.en.is_none() && t.zy.is_none() && t.py.is_none() && t.k.is_empty() {
            TokIn::Plain(t.w)
        } else {
            TokIn::Full { w: t.w, r: t.r, en: t.en, zy: t.zy, py: t.py, k: t.k }
        }
    }
}

pub const PUNCT: &str = "，。？！、：；「」『』（）…—～·《》〈〉,.?!:;()\"' ";

impl Tok {
    pub fn new(w: impl Into<String>) -> Self {
        Tok { w: w.into(), ..Tok::default() }
    }
    pub fn is_punct(&self) -> bool {
        self.r == Some(Role::Punct) || (!self.w.is_empty() && self.w.chars().all(|c| PUNCT.contains(c)))
    }
    pub fn has(&self, label: &str) -> bool {
        self.k.iter().any(|k| k == label)
    }
}

pub fn text(toks: &[Tok]) -> String {
    toks.iter().map(|t| t.w.as_str()).collect()
}

pub fn bare(toks: &[Tok]) -> String {
    toks.iter().filter(|t| !t.is_punct()).map(|t| t.w.as_str()).collect()
}

pub fn strip(s: &str) -> String {
    s.chars().filter(|c| !PUNCT.contains(*c) && !c.is_whitespace()).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LexEntry {
    pub w: String,

    pub zy: String,

    pub py: String,

    pub en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mw: Vec<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioRef {
    pub speaker: String,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LessonRef {
    pub book: u8,
    pub lesson: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BookPack {
    pub version: u32,
    pub book: u8,

    pub near: Vec<Vec<String>>,
    pub lessons: Vec<BookLesson>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BookLesson {
    pub lesson: u8,
    pub title: String,

    pub goal: String,
    pub words: Vec<BookWord>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<BookPicture>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BookPicture {
    pub id: String,
    pub w: String,
    pub py: String,
    pub en: String,
    pub set: String,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not: Vec<String>,
    pub alt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BookWord {
    pub w: String,
    pub py: String,
    pub en: String,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SentencePack {
    pub version: u32,
    pub sentences: Vec<Sentence>,

    #[serde(default)]
    pub passages: Vec<Passage>,

    #[serde(default)]
    pub senses: Vec<SenseSet>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sentence {
    pub id: String,

    pub t: Vec<Tok>,
    pub en: String,

    pub level: u8,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Vec<usize>>,

    #[serde(default)]
    pub blank: Vec<usize>,

    #[serde(default)]
    pub extra: Vec<String>,

    #[serde(default)]
    pub keys: Vec<Vec<String>>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_en: Vec<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

impl Sentence {
    pub fn words(&self) -> Vec<&Tok> {
        self.t.iter().filter(|t| !t.is_punct()).collect()
    }

    pub fn accepts(&self, order: &[String]) -> bool {
        let w = self.words();
        let same = |idx: &[usize]| idx.len() == order.len() && idx.iter().zip(order).all(|(i, o)| w.get(*i).is_some_and(|t| &t.w == o));
        let base: Vec<usize> = (0..w.len()).collect();
        same(&base) || self.orders.iter().any(|o| same(o))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Line {
    pub t: Vec<Tok>,
    pub en: String,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Passage {
    pub id: String,
    pub title_en: String,
    pub level: u8,
    pub lines: Vec<Line>,

    #[serde(default)]
    pub notice: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SenseSet {
    pub w: String,

    pub senses: Vec<String>,

    pub uses: Vec<SenseUse>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SenseUse {
    pub t: Vec<Tok>,
    pub en: String,

    pub sense: usize,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StoryPack {
    pub version: u32,
    pub stories: Vec<Story>,

    #[serde(default)]
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Story {
    pub id: String,
    pub title: Vec<Tok>,
    pub title_en: String,
    pub level: u8,

    pub source: String,
    pub lines: Vec<Line>,

    pub questions: Vec<Question>,

    pub statements: Vec<Statement>,

    pub events: Vec<EventCard>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Question {
    pub q: Vec<Tok>,
    pub q_en: String,
    pub options: Vec<Line>,
    pub answer: usize,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Statement {
    pub t: Vec<Tok>,
    pub en: String,
    pub truth: bool,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EventCard {
    pub t: Vec<Tok>,
    pub en: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Paragraph {
    pub id: String,
    pub title_en: String,
    pub level: u8,

    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PatternPack {
    pub version: u32,
    pub patterns: Vec<Pattern>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pattern {
    pub id: String,

    pub name: String,

    pub frame: String,
    pub slots: Vec<Slot>,

    pub en: String,

    pub rule: String,

    pub wrong_rules: Vec<String>,

    pub examples: Vec<PatternExample>,

    #[serde(default)]
    pub needs: Vec<String>,

    #[serde(default)]
    pub contrast: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<LessonRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Slot {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,

    #[serde(default)]
    pub fixed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PatternExample {
    pub t: Vec<Tok>,
    pub en: String,

    pub slot: Vec<Option<usize>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GrammarPack {
    pub version: u32,
    #[serde(default)]
    pub cues: Vec<CueItem>,
    #[serde(default)]
    pub particles: Vec<ParticleItem>,
    #[serde(default)]
    pub transforms: Vec<Transform>,
    #[serde(default)]
    pub combines: Vec<Combine>,
    #[serde(default)]
    pub timeline: Vec<TimelineItem>,
    #[serde(default)]
    pub contrasts: Vec<ContrastPair>,
    #[serde(default)]
    pub mixed: Vec<MixedItem>,
    #[serde(default)]
    pub judge: Vec<JudgeItem>,
    #[serde(default)]
    pub fix: Vec<FixParagraph>,
    #[serde(default)]
    pub faded: Vec<FadedSet>,
    #[serde(default)]
    pub skills: Vec<SkillItem>,
    #[serde(default)]
    pub complements: Option<Complements>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CueItem {
    pub id: String,
    pub pattern: String,
    pub t: Vec<Tok>,

    pub en: String,
    pub question: String,
    pub options: Vec<String>,
    pub answer: usize,

    pub cue: Vec<usize>,

    pub why: String,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ParticleItem {
    pub id: String,

    pub t: Vec<Tok>,
    pub particle: String,

    pub gaps: Vec<usize>,

    pub others: Vec<String>,
    pub en: String,

    pub why: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransformKind {
    Question,
    Bu,
    Mei,
    Ba,
    Bei,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transform {
    pub id: String,
    pub kind: TransformKind,
    pub from: Vec<Tok>,
    pub from_en: String,

    pub ask: String,

    pub accept: Vec<String>,
    pub show: Vec<Tok>,
    pub show_en: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Combine {
    pub id: String,
    pub a: Vec<Tok>,
    pub a_en: String,
    pub b: Vec<Tok>,
    pub b_en: String,

    pub pair: Vec<String>,
    pub pair_en: String,
    pub accept: Vec<String>,
    pub show: Vec<Tok>,
    pub show_en: String,
    pub why: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum When {
    Past,
    Now,
    Soon,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimelineItem {
    pub id: String,

    pub scene: String,
    pub when: When,

    pub marker: String,
    pub t: Vec<Tok>,

    pub blank: Vec<usize>,
    pub en: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ContrastPair {
    pub id: String,

    pub focus: Vec<String>,
    pub a: Vec<Tok>,
    pub a_en: String,
    pub b: Vec<Tok>,
    pub b_en: String,

    pub options: Vec<String>,
    pub answer: usize,

    pub model: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MixedItem {
    pub id: String,

    pub pattern: String,

    pub scene: String,
    pub t: Vec<Tok>,

    pub blank: usize,
    pub options: Vec<String>,
    pub answer: usize,
    pub en: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JudgeItem {
    pub id: String,
    pub t: Vec<Tok>,
    pub ok: bool,

    pub en: String,

    #[serde(default)]
    pub error: String,

    #[serde(default)]
    pub fix: Vec<String>,
    #[serde(default)]
    pub show: Vec<Tok>,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FixParagraph {
    pub id: String,
    pub title_en: String,

    pub t: Vec<Tok>,
    pub en: String,
    pub errors: Vec<Planted>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Planted {
    pub at: usize,

    pub accept: Vec<String>,
    pub kind: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FadedSet {
    pub id: String,
    pub pattern: String,
    pub title: String,

    pub rule: String,
    pub heads: Vec<String>,

    pub items: Vec<FadedItem>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FadedItem {
    pub goal: String,
    pub steps: Vec<FadedStep>,
    pub t: Vec<Tok>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FadedStep {
    pub ask: String,

    pub add: Vec<Tok>,

    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub en: String,

    pub wrong: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkillItem {
    pub id: String,
    pub pattern: String,

    pub scene: String,
    pub t: Vec<Tok>,
    pub blank: usize,
    pub options: Vec<String>,
    pub answer: usize,
    pub en: String,

    pub hints: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Complements {
    pub verbs: Vec<PartWord>,
    pub endings: Vec<Ending>,

    pub targets: Vec<BuiltForm>,

    pub wrong: Vec<WrongForm>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PartWord {
    pub w: String,
    pub en: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ending {
    pub w: String,
    pub en: String,

    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BuiltForm {
    pub kind: String,

    pub parts: Vec<String>,
    pub en: String,
    pub example: Vec<Tok>,
    pub example_en: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WrongForm {
    pub parts: Vec<String>,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DrillPack {
    pub version: u32,
    pub substitution: Vec<Substitution>,
    pub expansion: Vec<Expansion>,
    pub qa: Vec<QaItem>,
    pub slots: SlotMachine,
    pub sorts: Vec<CardSort>,
    pub explorers: Vec<Explorer>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Substitution {
    pub id: String,
    pub t: Vec<Tok>,
    pub en: String,

    pub slot: usize,
    pub cues: Vec<SubCue>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SubCue {
    pub w: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,

    pub en: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Expansion {
    pub id: String,
    pub base: Vec<Tok>,
    pub base_en: String,
    pub steps: Vec<ExpandStep>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExpandStep {
    pub add: Tok,

    pub t: Vec<Tok>,
    pub en: String,

    pub gaps: Vec<usize>,
    pub why: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QaKind {
    Ma,
    ANotA,
    Wh,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QaItem {
    pub id: String,
    pub kind: QaKind,
    pub q: Vec<Tok>,
    pub q_en: String,

    pub cue: String,
    pub accept: Vec<String>,
    pub show: Vec<Tok>,
    pub show_en: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SlotMachine {
    pub subjects: Vec<PartWord>,
    pub times: Vec<PartWord>,
    pub places: Vec<PartWord>,

    pub verbs: Vec<SlotVerb>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SlotVerb {
    pub w: String,
    pub en: String,
    pub objects: Vec<PartWord>,

    pub places: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CardSort {
    pub id: String,
    pub title: String,
    pub groups: Vec<SortGroup>,
    pub cards: Vec<SortCard>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SortGroup {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SortCard {
    pub t: Vec<Tok>,
    pub en: String,
    pub group: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Explorer {
    pub id: String,
    pub title: String,
    pub intro: String,
    pub controls: Vec<ExplorerControl>,

    pub views: Vec<ExplorerView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExplorerControl {
    pub label: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExplorerView {
    pub set: Vec<usize>,
    pub t: Vec<Tok>,
    pub en: String,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClassifierPack {
    pub version: u32,
    pub classifiers: Vec<Classifier>,
    pub nouns: Vec<ClassifiedNoun>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Classifier {
    pub w: String,

    pub shape: String,
    pub en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taiwan: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClassifiedNoun {
    pub w: String,
    pub en: String,

    pub accept: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taiwan: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exception: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CollocationPack {
    pub version: u32,
    pub verbs: Vec<CollocVerb>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CollocVerb {
    pub v: String,
    pub en: String,
    pub objects: Vec<CollocObject>,

    pub why_not: String,

    #[serde(default)]
    pub wrong: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CollocObject {
    pub w: String,
    pub en: String,

    pub phrase_en: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Line>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScenePack {
    pub version: u32,
    pub scenes: Vec<Scene>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    pub title: Vec<Tok>,
    pub title_en: String,

    pub place: String,

    pub goal: String,
    pub start: String,
    pub nodes: BTreeMap<String, SceneNode>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneNode {
    pub who: String,
    pub t: Vec<Tok>,
    pub en: String,

    #[serde(default)]
    pub choices: Vec<SceneChoice>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneChoice {
    pub t: Vec<Tok>,
    pub en: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SoundPack {
    pub version: u32,
    pub minimal: Vec<MinimalPair>,

    pub pairs: Vec<TonePairWord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MinimalPair {
    pub id: String,

    pub contrast: String,
    pub a: LexEntry,
    pub b: LexEntry,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TonePairWord {
    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,

    pub citation: Vec<u8>,

    pub spoken: Vec<u8>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ComponentPack {
    pub version: u32,
    pub parts: Vec<PartInfo>,
    pub chars: Vec<CharInfo>,
    pub series: Vec<SoundSeries>,
    pub families: Vec<Family>,
    pub lookalikes: Vec<LookAlikeSet>,

    pub words: Vec<LexEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PartInfo {
    pub c: String,
    pub en: String,
    #[serde(default)]
    pub zy: String,
    #[serde(default)]
    pub py: String,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<String>,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    LeftRight,
    TopBottom,
    LeftMiddleRight,
    TopMiddleBottom,
    FullEnclosure,
    HalfEnclosure,

    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PartRole {
    Meaning,
    Sound,
    Form,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharInfo {
    pub c: String,
    pub zy: String,
    pub py: String,
    pub en: String,

    pub ids: String,
    pub layout: Layout,

    pub parts: Vec<CharPart>,

    pub radical: String,

    pub rest: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharPart {
    pub c: String,
    pub role: PartRole,

    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SoundSeries {
    pub sound: String,
    pub zy: String,
    pub py: String,
    pub en: String,
    pub members: Vec<SeriesMember>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SeriesMember {
    pub c: String,
    pub zy: String,
    pub py: String,
    pub en: String,

    pub regular: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Family {
    pub part: String,
    pub en: String,
    pub members: Vec<LexEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LookAlikeSet {
    pub members: Vec<LookAlike>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LookAlike {
    pub c: String,
    pub zy: String,
    pub py: String,
    pub en: String,

    pub tip: String,
}

pub type StrokePack = BTreeMap<String, StrokeData>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrokeData {
    pub strokes: Vec<String>,

    pub medians: Vec<Vec<[f32; 2]>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WritingPack {
    pub version: u32,

    pub rules: Vec<StrokeRule>,

    pub types: Vec<StrokeType>,

    pub eight: Vec<StrokeType>,

    pub region: Vec<RegionNote>,

    pub moe_url: String,

    pub chars: Vec<LexEntry>,

    pub carry: Vec<CarryOver>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StrokeRule {
    pub id: String,
    pub title: String,
    pub text: String,
    pub examples: Vec<RuleExample>,
    pub tests: Vec<RuleExample>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RuleExample {
    pub c: String,

    pub strokes: Vec<usize>,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StrokeType {
    pub id: String,

    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,
    pub tip: String,

    pub model: StrokeShape,

    pub seen: Vec<(String, usize)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StrokeShape {
    pub outline: String,
    pub median: Vec<[f32; 2]>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RegionNote {
    pub c: String,

    pub taiwan: String,

    pub mainland: String,

    pub checked: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CarryOver {
    pub part: String,
    pub en: String,

    pub inside: Vec<(String, Vec<usize>)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RadicalPack {
    pub version: u32,

    pub radicals: Vec<Radical>,

    pub chars: BTreeMap<String, (u8, u8)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Radical {
    pub n: u8,
    pub c: String,
    pub en: String,
    pub strokes: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PicturePack {
    pub version: u32,

    pub pictures: BTreeMap<String, Picture>,
    pub prompts: Vec<PicturePrompt>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Picture {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<String>,
    pub alt: String,

    pub svg: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PicturePrompt {
    pub id: String,

    pub picture: String,
    pub ask: String,
    pub targets: Vec<String>,
    pub model: Vec<Line>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ObjectPack {
    pub version: u32,
    pub model: String,
    pub objects: Vec<ObjectName>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ObjectName {
    pub classes: Vec<u16>,
    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,
    pub mw: String,

    pub phrase: String,
    pub phrase_zy: String,
    pub phrase_py: String,
    pub phrase_en: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LessonPack {
    pub version: u32,

    pub citation: String,
    pub notice: String,
    pub skills: Vec<SkillRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkillRef {
    pub id: String,
    pub label: String,

    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<LessonRef>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_read_as_plain_or_full() {
        let t: Vec<Tok> = serde_json::from_str(r#"["我",{"w":"會","r":"auxiliary","en":"will"},"。"]"#).unwrap();
        assert_eq!(t[0].w, "我");
        assert_eq!(t[1].r, Some(Role::Auxiliary));
        assert_eq!(text(&t), "我會。");
        assert_eq!(bare(&t), "我會");
        assert_eq!(serde_json::to_string(&t).unwrap(), r#"["我",{"w":"會","r":"auxiliary","en":"will"},"。"]"#);
    }

    #[test]
    fn every_recording_of_a_pack_has_sound_in_it() {
        fn urls(v: &serde_json::Value, out: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(o) => {
                    out.extend(o.get("url").and_then(|u| u.as_str()).filter(|u| u.starts_with("audio/")).map(String::from));
                    o.values().for_each(|v| urls(v, out));
                }
                serde_json::Value::Array(a) => a.iter().for_each(|v| urls(v, out)),
                _ => {}
            }
        }
        let packs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let mut all = Vec::new();
        for f in std::fs::read_dir(&packs).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "json")) {
            urls(&serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap(), &mut all);
        }
        assert!(all.len() > 1000);
        let size = |u: &String| std::fs::metadata(packs.join(u)).map_or(0, |m| m.len());
        let empty: Vec<&String> = all.iter().filter(|u| size(u) < 1000).collect();
        assert!(empty.is_empty(), "no sound in {empty:?}");
    }

    #[test]
    fn sentence_accepts_listed_orders_only() {
        let s: Sentence =
            serde_json::from_str(r#"{"id":"x","t":["我","明天","去","。"],"en":"","level":1,"orders":[[1,0,2]],"blank":[1]}"#).unwrap();
        let o = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(s.accepts(&o(&["我", "明天", "去"])));
        assert!(s.accepts(&o(&["明天", "我", "去"])));
        assert!(!s.accepts(&o(&["我", "去", "明天"])));
    }
}
