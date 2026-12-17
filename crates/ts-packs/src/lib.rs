//! Shapes of the data packs the applets read.
//!
//! A pack is one JSON file in `/packs`. Every sentence, gloss, story, rule and
//! exercise in a pack is original. Chinese is Traditional, with Taiwan usage.
//!
//! Text is stored as a list of words ([`Tok`]), never as one long string, so no
//! applet has to guess where a word starts. Readings and glosses live once, in
//! the lexicon ([`LexEntry`]); a word in a sentence only overrides them when it
//! has another reading or another sense there.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------- words

/// The part a word plays in its sentence.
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
    /// 把, 被, 比, 跟, 給 and other words that mark a noun's part.
    Marker,
    /// 了, 過, 著, 的, 地, 得, 嗎, 呢, 吧.
    Particle,
    Adverb,
    /// 會, 能, 可以, 要, 想 and other helping verbs.
    Auxiliary,
    Number,
    Measure,
    Connector,
    Question,
    Adjective,
    /// Punctuation.
    Punct,
}

impl Role {
    /// Plain English name shown to the learner.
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

/// One word of a sentence. In JSON it is either a plain string (`"我"`) or an
/// object (`{"w":"會","r":"auxiliary","en":"will"}`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "TokIn", into = "TokIn")]
pub struct Tok {
    pub w: String,
    pub r: Option<Role>,
    /// Gloss here, when it differs from the lexicon's.
    pub en: Option<String>,
    /// Reading here, when it differs from the lexicon's.
    pub zy: Option<String>,
    pub py: Option<String>,
    /// Extra labels, for example `"le-done"` or `"connector"`.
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

/// Characters that count as punctuation in a word list.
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

/// Joins words into running text, punctuation included.
pub fn text(toks: &[Tok]) -> String {
    toks.iter().map(|t| t.w.as_str()).collect()
}

/// Joins words without punctuation. Use it to compare answers.
pub fn bare(toks: &[Tok]) -> String {
    toks.iter().filter(|t| !t.is_punct()).map(|t| t.w.as_str()).collect()
}

/// Removes punctuation and spaces from typed text so it can be compared with [`bare`].
pub fn strip(s: &str) -> String {
    s.chars().filter(|c| !PUNCT.contains(*c) && !c.is_whitespace()).collect()
}

/// One dictionary entry. `lexicon.json` is a list of these.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LexEntry {
    pub w: String,
    /// Zhuyin, syllables separated by a space: `"ㄓㄨㄛ ˙ㄗ"`. The neutral-tone dot comes
    /// before its syllable, as in Taiwan dictionaries. Tones are dictionary tones:
    /// 一 is always ㄧ and 不 is always ㄅㄨˋ, whatever follows.
    pub zy: String,
    /// Pinyin with tone marks, syllables separated by a space: `"zhuō zi"`.
    /// Dictionary tones, as for `zy`.
    pub py: String,
    /// Original English gloss, a few words.
    pub en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<String>,
    /// Measure words, most usual first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mw: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LessonRef {
    pub book: u8,
    pub lesson: u8,
}

// ---------------------------------------------------------------- sentences

/// `sentences.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SentencePack {
    pub version: u32,
    pub sentences: Vec<Sentence>,
    /// Short passages of 3 to 5 sentences, for dictogloss and the loop player.
    #[serde(default)]
    pub passages: Vec<Passage>,
    /// One word used in several senses.
    #[serde(default)]
    pub senses: Vec<SenseSet>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sentence {
    pub id: String,
    /// Every non-punctuation word carries a role.
    pub t: Vec<Tok>,
    pub en: String,
    /// 1 easy, 2 middle, 3 harder.
    pub level: u8,
    /// Other correct word orders, as indexes into the non-punctuation words.
    /// The order of `t` is always correct and is not repeated here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Vec<usize>>,
    /// Indexes into `t` that make good blanks. At least one.
    #[serde(default)]
    pub blank: Vec<usize>,
    /// Wrong words that could tempt a learner, for word banks.
    #[serde(default)]
    pub extra: Vec<String>,
    /// Words a translation must contain. Each inner list holds accepted variants.
    #[serde(default)]
    pub keys: Vec<Vec<String>>,
    /// Other good English translations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_en: Vec<String>,
    /// Pattern ids and topics this sentence shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Sentence {
    /// Words without punctuation, in order.
    pub fn words(&self) -> Vec<&Tok> {
        self.t.iter().filter(|t| !t.is_punct()).collect()
    }
    /// True when `order` (words, no punctuation) is an accepted order.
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
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Passage {
    pub id: String,
    pub title_en: String,
    pub level: u8,
    pub lines: Vec<Line>,
    /// What to notice, for example "where 了 goes".
    #[serde(default)]
    pub notice: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SenseSet {
    pub w: String,
    /// The senses to choose from, as original glosses.
    pub senses: Vec<String>,
    /// 3 to 5 sentences, each with exactly one sense.
    pub uses: Vec<SenseUse>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SenseUse {
    pub t: Vec<Tok>,
    pub en: String,
    /// Index into `senses`.
    pub sense: usize,
    pub why: String,
}

// ---------------------------------------------------------------- stories

/// `stories.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StoryPack {
    pub version: u32,
    pub stories: Vec<Story>,
    /// Ordered paragraphs whose sentences open with connectors (首先, 然後, 最後, 因為, 所以).
    #[serde(default)]
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Story {
    pub id: String,
    pub title: Vec<Tok>,
    pub title_en: String,
    pub level: u8,
    /// Always "original". Content tagged "textbook" is refused by the capture tool.
    pub source: String,
    pub lines: Vec<Line>,
    /// 2 or 3 comprehension questions.
    pub questions: Vec<Question>,
    /// Statements to judge true or false, in Chinese at the story's level.
    pub statements: Vec<Statement>,
    /// 4 to 6 event cards, listed in story order.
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
    /// Id in `pictures.json`, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Paragraph {
    pub id: String,
    pub title_en: String,
    pub level: u8,
    /// 4 to 6 sentences in their only sensible order.
    pub lines: Vec<Line>,
}

// ---------------------------------------------------------------- grammar patterns

/// `patterns.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PatternPack {
    pub version: u32,
    pub patterns: Vec<Pattern>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pattern {
    /// Short id such as `ba`, `bei`, `bi`, `gen-yiyang`, `yuelaiyue`.
    pub id: String,
    /// Name on the card, for example "把 sentences".
    pub name: String,
    /// The frame, for example "Subject + 把 + Object + Verb + result".
    pub frame: String,
    pub slots: Vec<Slot>,
    /// One line: what the pattern does.
    pub en: String,
    /// Original explanation, 1 to 3 plain sentences.
    pub rule: String,
    /// Wrong rules a learner might guess, for "pick the rule". Exactly 3.
    pub wrong_rules: Vec<String>,
    /// 4 to 6 original examples.
    pub examples: Vec<PatternExample>,
    /// Ids of patterns to know first.
    #[serde(default)]
    pub needs: Vec<String>,
    /// Ids of patterns that are easy to mix up with this one.
    #[serde(default)]
    pub contrast: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<LessonRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Slot {
    /// "Subject", "把", "Object", "Verb", "result".
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// True when the slot is a fixed word of the pattern.
    #[serde(default)]
    pub fixed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PatternExample {
    pub t: Vec<Tok>,
    pub en: String,
    /// For each word of `t`, the index of its slot, or null when it is outside the pattern.
    pub slot: Vec<Option<usize>>,
}

// ---------------------------------------------------------------- grammar exercises

/// `grammar.json`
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

/// The meaning can only be picked by using the grammar cue.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CueItem {
    pub id: String,
    pub pattern: String,
    pub t: Vec<Tok>,
    /// Shown at feedback.
    pub en: String,
    pub question: String,
    pub options: Vec<String>,
    pub answer: usize,
    /// Indexes into `t` of the cue words.
    pub cue: Vec<usize>,
    /// Names the cue and what it tells the learner.
    pub why: String,
}

/// Put a particle into the right gap.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ParticleItem {
    pub id: String,
    /// The sentence without the particle.
    pub t: Vec<Tok>,
    pub particle: String,
    /// Accepted gaps. Gap `i` is just before word `i` of `t`; `t.len()` is the end.
    pub gaps: Vec<usize>,
    /// Other particles offered beside the right one.
    pub others: Vec<String>,
    pub en: String,
    /// The particle's job in this sentence.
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
    /// The instruction, for example "Make it a question."
    pub ask: String,
    /// Every accepted answer, without punctuation.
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
    /// Both halves of the connector, for example `["因為","所以"]`.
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
    /// The situation in English: "You finished the soup a minute ago."
    pub scene: String,
    pub when: When,
    /// 了, 過, 在, 著 or 要…了.
    pub marker: String,
    pub t: Vec<Tok>,
    /// Indexes into `t` of the marker words, hidden until answered.
    pub blank: Vec<usize>,
    pub en: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ContrastPair {
    pub id: String,
    /// What differs, for example `["會","能","可以"]`.
    pub focus: Vec<String>,
    pub a: Vec<Tok>,
    pub a_en: String,
    pub b: Vec<Tok>,
    pub b_en: String,
    /// Ways to describe the difference. One is right.
    pub options: Vec<String>,
    pub answer: usize,
    /// The model explanation.
    pub model: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MixedItem {
    pub id: String,
    /// The pattern this item needs.
    pub pattern: String,
    /// The situation in English.
    pub scene: String,
    pub t: Vec<Tok>,
    /// Index into `t` of the word the learner supplies.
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
    /// What the writer means.
    pub en: String,
    /// Name of the error, for example "missing measure word". Empty when ok.
    #[serde(default)]
    pub error: String,
    /// Every accepted fix, without punctuation. Empty when ok.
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
    /// The paragraph with the planted errors in it.
    pub t: Vec<Tok>,
    pub en: String,
    pub errors: Vec<Planted>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Planted {
    /// Index into `t` of the wrong word.
    pub at: usize,
    /// Every accepted replacement. An empty string means "delete the word".
    pub accept: Vec<String>,
    pub kind: String,
    pub why: String,
}

/// Worked example, then the same steps with more and more left blank.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FadedSet {
    pub id: String,
    pub pattern: String,
    pub title: String,
    /// At least 5 items with the same steps.
    pub items: Vec<FadedItem>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FadedItem {
    /// What to say, in English.
    pub goal: String,
    pub steps: Vec<FadedStep>,
    pub t: Vec<Tok>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FadedStep {
    /// The instruction, for example "Put 把 before the thing that is moved."
    pub ask: String,
    /// The words this step adds.
    pub add: Vec<Tok>,
    /// Wrong choices for this step, as plain text. Exactly 2.
    pub wrong: Vec<String>,
}

/// An item with a three-step hint ladder.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkillItem {
    pub id: String,
    pub pattern: String,
    /// The situation in English.
    pub scene: String,
    pub t: Vec<Tok>,
    pub blank: usize,
    pub options: Vec<String>,
    pub answer: usize,
    pub en: String,
    /// 1 points to the pattern, 2 shows the structure, 3 is the worked solution.
    pub hints: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Complements {
    pub verbs: Vec<PartWord>,
    pub endings: Vec<Ending>,
    /// Targets to build.
    pub targets: Vec<BuiltForm>,
    /// Combinations a learner may try that do not work, with the reason.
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
    /// "resultative" or "directional". Potential forms add 得 or 不 to either.
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BuiltForm {
    /// "potential", "resultative" or "directional".
    pub kind: String,
    /// The parts in order, for example `["看","得","懂"]`.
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

// ---------------------------------------------------------------- drills

/// `drills.json`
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
    /// Index into `t` of the word that is swapped.
    pub slot: usize,
    pub cues: Vec<SubCue>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SubCue {
    pub w: String,
    /// Id in `pictures.json`, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// English of the new sentence, shown at feedback.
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
    /// The sentence after this step.
    pub t: Vec<Tok>,
    pub en: String,
    /// Accepted gaps in the sentence before this step (counted over words, no punctuation).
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
    /// The word the answer must contain.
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
    /// Every verb lists the objects that go with it.
    pub verbs: Vec<SlotVerb>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SlotVerb {
    pub w: String,
    pub en: String,
    pub objects: Vec<PartWord>,
    /// Words of `places` where the action makes sense.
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

/// An example that changes when a control changes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Explorer {
    pub id: String,
    pub title: String,
    pub intro: String,
    pub controls: Vec<ExplorerControl>,
    /// One entry for every combination of control settings.
    pub views: Vec<ExplorerView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExplorerControl {
    pub label: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExplorerView {
    /// Chosen option index for each control.
    pub set: Vec<usize>,
    pub t: Vec<Tok>,
    pub en: String,
    pub note: String,
}

// ---------------------------------------------------------------- measure words, collocations, scenes

/// `classifiers.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClassifierPack {
    pub version: u32,
    pub classifiers: Vec<Classifier>,
    pub nouns: Vec<ClassifiedNoun>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Classifier {
    pub w: String,
    /// Short label for a bin: "flat", "long", "bound", "animals", "machines".
    pub shape: String,
    pub en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taiwan: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClassifiedNoun {
    pub w: String,
    pub en: String,
    /// Every accepted measure word, most usual first.
    pub accept: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taiwan: Option<String>,
    /// Set when the noun does not fit the shape logic of its usual measure word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exception: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

/// `collocations.json`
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
    /// Why other nouns do not go with this verb.
    pub why_not: String,
    /// Reasons for particular wrong pairs, keyed by noun.
    #[serde(default)]
    pub wrong: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CollocObject {
    pub w: String,
    pub en: String,
    /// English of verb and object together.
    pub phrase_en: String,
    /// The split form when the pair is a separable verb, for example 睡了一個覺.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Line>,
}

/// `scenes.json`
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
    /// Where it happens, in English.
    pub place: String,
    /// What the learner wants to get done.
    pub goal: String,
    pub start: String,
    pub nodes: BTreeMap<String, SceneNode>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneNode {
    /// Who speaks, in English ("the vendor").
    pub who: String,
    pub t: Vec<Tok>,
    pub en: String,
    /// Empty at an ending.
    #[serde(default)]
    pub choices: Vec<SceneChoice>,
    /// What came of it, in English. Set only at an ending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneChoice {
    pub t: Vec<Tok>,
    pub en: String,
    pub to: String,
}

// ---------------------------------------------------------------- sounds

/// `sounds.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SoundPack {
    pub version: u32,
    pub minimal: Vec<MinimalPair>,
    /// Two-syllable words that cover every tone pair, with a neutral second syllable too.
    pub pairs: Vec<TonePairWord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MinimalPair {
    pub id: String,
    /// "tone", "zh / z", "ch / c", "sh / s", "n / l", "-n / -ng" and so on.
    pub contrast: String,
    pub a: LexEntry,
    pub b: LexEntry,
    /// For retroflex pairs: Taiwan speech often merges them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TonePairWord {
    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,
    /// Dictionary tones, 1 to 4, or 5 for neutral.
    pub citation: Vec<u8>,
    /// Tones as spoken, after sandhi.
    pub spoken: Vec<u8>,
}

/// A set of clips by several speakers, for listening drills. A clip with a `url` is a
/// recording. A clip without one is made on the device by the speaker's computer voice.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AudioPack {
    pub version: u32,
    pub speakers: Vec<Speaker>,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Speaker {
    pub id: String,
    pub label: String,
    /// "recorded" or "computer".
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub speaker: String,
    /// The word or syllable in characters, or empty for a bare syllable.
    #[serde(default)]
    pub w: String,
    /// Syllables without tone, for example `["ma"]`.
    pub syl: Vec<String>,
    /// Spoken tones, 1 to 4, or 5 for neutral.
    pub tones: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

// ---------------------------------------------------------------- components

/// `components.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ComponentPack {
    pub version: u32,
    pub parts: Vec<PartInfo>,
    pub chars: Vec<CharInfo>,
    pub series: Vec<SoundSeries>,
    pub families: Vec<Family>,
    pub lookalikes: Vec<LookAlikeSet>,
    /// Words unlocked once their characters are known.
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
    /// Other shapes of the same part, for example 亻 for 人.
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
    /// Not divided into parts.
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
    /// Ideographic description of the top level, for example "⿰氵青".
    pub ids: String,
    pub layout: Layout,
    /// Parts in the order of `ids`.
    pub parts: Vec<CharPart>,
    /// Kangxi radical in its Traditional form, for example "水".
    pub radical: String,
    /// Strokes left after the radical.
    pub rest: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharPart {
    pub c: String,
    pub role: PartRole,
    /// One original line about what the part does in this character.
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
    /// False when the syllable (tone aside) differs from the sound part's.
    pub regular: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Family {
    /// The meaning part as it appears, for example "氵".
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
    /// How to tell it from the others.
    pub tip: String,
}

// ---------------------------------------------------------------- strokes

/// `strokes.json`: Hanzi Writer format, Taiwan order, keyed by character.
/// Coordinates are 1024 units wide with y pointing up from a baseline at 124
/// (draw with `scale(1,-1) translate(0,-900)`).
pub type StrokePack = BTreeMap<String, StrokeData>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrokeData {
    /// Outline of each stroke as an SVG path.
    pub strokes: Vec<String>,
    /// Centre line of each stroke, start to end.
    pub medians: Vec<Vec<[f32; 2]>>,
}

/// `writing.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WritingPack {
    pub version: u32,
    /// Stroke-order rules with original examples.
    pub rules: Vec<StrokeRule>,
    /// The seven basic stroke types.
    pub types: Vec<StrokeType>,
    /// The eight strokes of 永.
    pub eight: Vec<StrokeType>,
    /// Characters whose Taiwan order has been checked against the mainland order.
    pub region: Vec<RegionNote>,
    /// Link to the Ministry of Education stroke-order site.
    pub moe_url: String,
    /// Default practice set: reading and gloss for every character offered for writing.
    pub chars: Vec<LexEntry>,
    /// Components written alone, then inside characters.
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
    /// Indexes of the strokes that show the rule.
    pub strokes: Vec<usize>,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StrokeType {
    pub id: String,
    /// Taiwan name, for example 橫, or the calligraphy name, for example 勒.
    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,
    pub tip: String,
    /// Model outline and centre line, in stroke coordinates.
    pub model: StrokeShape,
    /// Where to see it: character and stroke index.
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
    /// The Taiwan order in words.
    pub taiwan: String,
    /// How the mainland order differs.
    pub mainland: String,
    /// How it was checked.
    pub checked: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CarryOver {
    pub part: String,
    pub en: String,
    /// Characters that contain the part, with the indexes of the part's strokes.
    pub inside: Vec<(String, Vec<usize>)>,
}

/// `radicals.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RadicalPack {
    pub version: u32,
    /// The 214 Kangxi radicals in Traditional form.
    pub radicals: Vec<Radical>,
    /// Character to radical number and remaining strokes.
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

// ---------------------------------------------------------------- pictures, objects, lessons

/// `pictures.json`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PicturePack {
    pub version: u32,
    /// Original drawings. Keyed by id.
    pub pictures: BTreeMap<String, Picture>,
    pub prompts: Vec<PicturePrompt>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Picture {
    /// The word the drawing shows, when it shows one word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<String>,
    pub alt: String,
    /// A complete `<svg viewBox=…>` element using only shapes and paths.
    pub svg: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PicturePrompt {
    pub id: String,
    /// Id in `pictures`.
    pub picture: String,
    pub ask: String,
    pub targets: Vec<String>,
    pub model: Vec<Line>,
}

/// `objects.json`: names for what the on-device model can recognise.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ObjectPack {
    pub version: u32,
    pub model: String,
    pub objects: Vec<ObjectName>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ObjectName {
    /// Output indexes of the model that mean this object.
    pub classes: Vec<u16>,
    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,
    pub mw: String,
    /// Noun with number and measure word, for example 一張桌子.
    pub phrase: String,
    pub phrase_zy: String,
    pub phrase_py: String,
    pub phrase_en: String,
}

/// `lessons.json`: citations only. It never lists what a lesson teaches.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LessonPack {
    pub version: u32,
    /// The citation line, with `{book}` and `{lesson}` to fill in.
    pub citation: String,
    pub notice: String,
    pub books: Vec<BookInfo>,
    pub skills: Vec<SkillRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BookInfo {
    pub book: u8,
    pub lessons: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkillRef {
    pub id: String,
    pub label: String,
    /// "tones", "characters", "grammar", "listening" and so on.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<LessonRef>,
}

// ---------------------------------------------------------------- scripts

/// Characters as they look in older scripts, traced from old works: `packs/scripts.json`.
/// The regular form (楷書) is not here. It is in the stroke data of the character.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScriptPack {
    pub version: u32,
    pub works: Vec<ScriptWork>,
    pub chars: Vec<ScriptChar>,
}

/// The work that forms were traced from. An applet shows it beside the form.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScriptWork {
    pub id: String,
    /// "running" (行書), "cursive" (草書), "clerical" (隸書) or "seal" (篆書).
    pub script: String,
    pub title: String,
    pub title_en: String,
    pub maker: String,
    pub maker_en: String,
    /// In plain English, such as "AD 185".
    pub date: String,
    /// The library or museum that keeps the copy in the picture.
    pub holder: String,
    /// Address of the page that describes the picture.
    pub source: String,
    /// Terms of use of the picture.
    pub licence: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScriptChar {
    pub c: String,
    /// At most one for each script. A script in which the character was not found is absent.
    pub forms: Vec<ScriptForm>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScriptForm {
    /// The same names as in [`ScriptWork::script`].
    pub script: String,
    /// Outline as SVG path data in stroke coordinates: 1024 wide, y up, from 900 at the top to
    /// -124 at the bottom. Holes run the other way round than the outline around them, so both
    /// fill rules give the same picture.
    pub d: String,
    /// Id of the work.
    pub work: String,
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
    fn sentence_accepts_listed_orders_only() {
        let s: Sentence =
            serde_json::from_str(r#"{"id":"x","t":["我","明天","去","。"],"en":"","level":1,"orders":[[1,0,2]],"blank":[1]}"#).unwrap();
        let o = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(s.accepts(&o(&["我", "明天", "去"])));
        assert!(s.accepts(&o(&["明天", "我", "去"])));
        assert!(!s.accepts(&o(&["我", "去", "明天"])));
    }
}
