//! The texts to read: the passages of the sentence pack, and the stories of the host page when
//! its configuration has `packs.stories`. The applet never needs the stories.

use ts_kit::packs::{self, SentencePack, StoryPack};
use ts_kit::prelude::*;
use ts_kit::sched::known::{Tally, tally};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sentence {
    pub t: Vec<Tok>,
    /// As it is written, spaces included.
    pub zh: String,
    /// Empty when there is no translation.
    pub en: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub id: String,
    pub title: String,
    /// The Chinese title. Passages have none.
    pub title_zh: Vec<Tok>,
    /// 1 to 3, or 0 for a text of the learner's own.
    pub level: u8,
    /// "original", "textbook" or "own".
    pub source: String,
    pub lines: Vec<Sentence>,
}

/// A word to count: it has at least one Chinese character. Numbers and words in Latin letters
/// are shown, but they are not words to learn.
pub fn is_word(t: &Tok) -> bool {
    !t.is_punct() && t.w.chars().any(ts_kit::lang::script::is_han)
}

pub type Notes = BTreeMap<String, WordNote>;

pub fn status(notes: &Notes, w: &str) -> Status {
    notes.get(w).and_then(|n| n.status).unwrap_or_default()
}

impl Text {
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().flat_map(|l| &l.t).filter(|t| is_word(t)).map(|t| t.w.as_str())
    }
    /// How many of its words are new, in learning and known. Every occurrence counts.
    pub fn tally(&self, notes: &Notes) -> Tally {
        tally(self.words(), |w| status(notes, w))
    }
    /// Line and place of every occurrence of a word.
    pub fn places(&self, w: &str) -> Vec<(usize, usize)> {
        let at = |(i, l): (usize, &Sentence)| l.t.iter().enumerate().filter(|(_, t)| t.w == w).map(|(k, _)| (i, k)).collect::<Vec<_>>();
        self.lines.iter().enumerate().flat_map(at).collect()
    }
    pub fn is_textbook(&self) -> bool {
        self.source.eq_ignore_ascii_case("textbook")
    }
}

fn line(l: packs::Line) -> Sentence {
    Sentence { zh: packs::text(&l.t), t: l.t, en: l.en }
}

/// The passages, easy ones first.
pub fn passages(env: &Env) -> Result<Vec<Text>, Fault> {
    let pack: SentencePack = env.pack("sentences")?;
    let mut all: Vec<Text> = pack
        .passages
        .into_iter()
        .filter(|p| !p.lines.is_empty())
        .map(|p| Text {
            id: p.id,
            title: p.title_en,
            level: p.level,
            source: "original".into(),
            lines: p.lines.into_iter().map(line).collect(),
            ..Text::default()
        })
        .collect();
    if all.is_empty() {
        return Err(Fault::pack("sentences", "it has no passages"));
    }
    all.sort_by_key(|t| t.level);
    Ok(all)
}

/// Reads a story pack. Stories in Simplified characters are refused, because every text here
/// is in Traditional characters.
pub fn stories(json: &str) -> Result<Vec<Text>, Fault> {
    let pack: StoryPack = serde_json::from_str(json).map_err(|e| Fault::pack("stories", e))?;
    let all: Vec<Text> = pack
        .stories
        .into_iter()
        .filter(|s| !s.lines.is_empty())
        .map(|s| Text {
            id: s.id,
            title: s.title_en,
            title_zh: s.title,
            level: s.level,
            source: s.source,
            lines: s.lines.into_iter().map(line).collect(),
        })
        .collect();
    let chars: String = all.iter().flat_map(|s| s.lines.iter().map(|l| l.zh.clone()).chain([packs::text(&s.title_zh)])).collect();
    if !ts_kit::lang::script::simplified_only(&chars).is_empty() {
        return Err(Fault::pack("stories", "it has Simplified characters"));
    }
    Ok(all)
}

/// Asks for the stories of the host page, if it has any. They come back as `wrap(json)`.
pub fn want_stories<M: 'static>(cx: &mut Cx<M>, wrap: impl Fn(Result<String, Fault>) -> M + 'static) -> Option<String> {
    match cx.env.config.packs.get("stories").cloned()? {
        PackRef::Inline(v) => Some(v.to_string()),
        PackRef::Url(url) => {
            cx.push(Effect::Fetch { url, body: None, on: Rc::new(move |r| Some(wrap(r))) });
            None
        }
    }
}

/// "Level 1, 38 words"
pub fn facts(t: &Text) -> String {
    let n = t.words().count();
    let words = if n == 1 { "1 word".to_string() } else { format!("{n} words") };
    if t.level == 0 { format!("Your own text, {words}") } else { format!("Level {}, {words}", t.level) }
}

/// The title as one line for a screen reader.
pub fn name(t: &Text) -> String {
    format!("{} {}", packs::text(&t.title_zh), t.title).trim().to_string()
}

/// The title with its Chinese, when there is one.
pub fn title<M>(vx: &Vx, t: &Text) -> Node<M> {
    span()
        .class("title-text")
        .kid(when(!t.title_zh.is_empty(), || zh::line(&t.title_zh).plain().view(vx).class("small")))
        .kid(marked(&t.title).class("t-en"))
}

/// Text that the learner typed, in either language. Chinese gets the Chinese font and voice.
pub fn marked<M>(s: &str) -> Node<M> {
    let n = span().text(s.to_string());
    if s.chars().any(ts_kit::lang::script::is_han) { n.zh() } else { n }
}
