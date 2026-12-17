//! The JSON shapes an applet exchanges with the page that hosts it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
pub use ts_packs::LessonRef;

/// One word of the learner's list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabItem {
    /// Stable id.
    pub id: String,
    /// Traditional form.
    pub hanzi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zhuyin: Option<String>,
    /// Pinyin with tone marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinyin: Option<String>,
    /// Original English gloss.
    pub gloss: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measure_words: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// A citation only: book and lesson number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<LessonRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioRef>,
}

impl VocabItem {
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }
    /// 1 to 3, from the `level-n` tag. 1 when there is none.
    pub fn level(&self) -> u8 {
        self.tags.iter().find_map(|t| t.strip_prefix("level-")?.parse().ok()).unwrap_or(1)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioRef {
    pub speaker: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VocabList {
    pub version: u32,
    pub source: VocabSource,
    pub items: Vec<VocabItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VocabSource {
    Student,
    AccountJson,
}

/// Reading shown beside characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ruby {
    #[default]
    Zhuyin,
    Pinyin,
    None,
}

impl Ruby {
    /// For a reading that is part of the task, which is shown even when the learner has
    /// hidden the reading aids.
    pub fn always(self) -> Ruby {
        if self == Ruby::None { Ruby::Zhuyin } else { self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

/// A pack given by the host: an address, or the JSON itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PackRef {
    Url(String),
    Inline(Value),
}

/// What the host page passes in. Every field may be left out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub vocab: Option<VocabList>,
    pub packs: BTreeMap<String, PackRef>,
    pub learner_id: String,
    pub locale: String,
    pub ruby: Option<Ruby>,
    pub theme: Option<Theme>,
    /// Settings of one applet. Each applet documents its own.
    pub options: Map<String, Value>,
    /// Fixes the order of random choices. Used by tests.
    pub seed: Option<u64>,
    /// Records frame times and response times for the performance checks.
    pub probe: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            vocab: None,
            packs: BTreeMap::new(),
            learner_id: "guest".into(),
            locale: "zh-TW".into(),
            ruby: None,
            theme: None,
            options: Map::new(),
            seed: None,
            probe: false,
        }
    }
}

impl Config {
    /// Reads the host's JSON. An empty string means "use the defaults".
    pub fn parse(json: &str) -> Result<Config, Fault> {
        if json.trim().is_empty() {
            return Ok(Config::default());
        }
        let cfg: Config = serde_json::from_str(json)
            .map_err(|e| Fault::new(ErrorCode::BadConfig, format!("The configuration could not be read: {e}.")))?;
        cfg.check()?;
        Ok(cfg)
    }

    fn check(&self) -> Result<(), Fault> {
        let bad = |m: String| Err(Fault::new(ErrorCode::BadConfig, m));
        if self.learner_id.is_empty() || self.learner_id.contains(':') {
            return bad("learnerId must not be empty or contain a colon.".into());
        }
        if self.locale != "zh-TW" {
            return bad(format!("The locale \"{}\" is not supported. Use \"zh-TW\".", self.locale));
        }
        if let Some(v) = &self.vocab {
            if v.version != 1 {
                return bad(format!("Word list version {} is not supported. Use version 1.", v.version));
            }
            if v.items.is_empty() {
                return bad("The word list is empty.".into());
            }
            let mut seen = std::collections::BTreeSet::new();
            for it in &v.items {
                if it.id.is_empty() || it.hanzi.is_empty() {
                    return bad("Every word needs an id and its characters.".into());
                }
                if !seen.insert(&it.id) {
                    return bad(format!("The word id \"{}\" is used twice.", it.id));
                }
                let s = ts_lang::script::simplified_only(&it.hanzi);
                if !s.is_empty() {
                    return bad(format!("\"{}\" has Simplified characters. Use Traditional characters.", it.hanzi));
                }
            }
        }
        Ok(())
    }

    /// Reads one applet setting.
    pub fn option<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.options.get(name).and_then(|v| serde_json::from_value(v.clone()).ok())
    }
    pub fn flag(&self, name: &str) -> bool {
        self.option::<bool>(name).unwrap_or(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ErrorType {
    Tone,
    Syllable,
    Form,
    Meaning,
    Order,
    Direction,
    Shape,
}

impl ErrorType {
    pub fn label(self) -> &'static str {
        match self {
            ErrorType::Tone => "tone",
            ErrorType::Syllable => "syllable",
            ErrorType::Form => "form",
            ErrorType::Meaning => "meaning",
            ErrorType::Order => "order",
            ErrorType::Direction => "direction",
            ErrorType::Shape => "shape",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Sure,
    Unsure,
}

/// One scored action of the learner, as sent to the host in `applet:result`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppletResult {
    pub applet: String,
    pub learner_id: String,
    pub item_id: String,
    /// ISO time.
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_type: Option<ErrorType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hints_used: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<Confidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Map<String, Value>>,
}

impl AppletResult {
    /// A text field of `detail`, such as `skill` or `word`.
    pub fn note(&self, key: &str) -> Option<&str> {
        self.detail.as_ref()?.get(key)?.as_str()
    }
    /// What kind of knowledge the action showed.
    pub fn skill(&self) -> Option<Skill> {
        serde_json::from_value(Value::String(self.note("skill")?.to_string())).ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    MissingPack,
    BadConfig,
    Unsupported,
    PermissionDenied,
    NetworkNeeded,
}

/// Why an applet cannot go on. Shown to the learner and sent in `applet:error`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fault {
    pub code: ErrorCode,
    pub message: String,
}

impl Fault {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Fault { code, message: message.into() }
    }
    pub fn pack(name: &str, why: impl std::fmt::Display) -> Self {
        Fault::new(ErrorCode::MissingPack, format!("The data pack \"{name}\" could not be used: {why}."))
    }
}

/// The kind of knowledge a scored action shows. Other applets read it from the
/// shared log, for example to move a word up the mastery ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skill {
    /// Picked the right answer among several.
    Recognise,
    /// Gave the answer from memory.
    Recall,
    /// Used the word in a sentence of one's own.
    Produce,
    /// Heard or said the right tone.
    Tone,
    /// Understood by ear.
    Listen,
    /// Traced a character over a model.
    Trace,
    /// Copied a character beside a model.
    Copy,
    /// Wrote a character from memory.
    Write,
    /// Knows parts of characters.
    Component,
    Grammar,
    Read,
    Speak,
    /// Typed with zhuyin or pinyin.
    Type,
    /// Planning and looking back.
    Plan,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_gives_defaults() {
        let c = Config::parse("").unwrap();
        assert_eq!(c.learner_id, "guest");
        assert_eq!(Config::parse("{}").unwrap(), c);
    }

    #[test]
    fn bad_configs_are_refused_with_a_reason() {
        for (json, part) in [
            ("{", "could not be read"),
            (r#"{"learnerId":""}"#, "learnerId"),
            (r#"{"locale":"zh-CN"}"#, "zh-CN"),
            (r#"{"vocab":{"version":1,"source":"student","items":[]}}"#, "empty"),
            (r#"{"vocab":{"version":2,"source":"student","items":[]}}"#, "version 2"),
            (r#"{"vocab":{"version":1,"source":"student","items":[{"id":"a","hanzi":"书","gloss":"book"}]}}"#, "Simplified"),
        ] {
            let f = Config::parse(json).unwrap_err();
            assert_eq!(f.code, ErrorCode::BadConfig);
            assert!(f.message.contains(part), "{json}: {}", f.message);
        }
    }

    #[test]
    fn result_uses_the_shared_field_names() {
        let r = AppletResult {
            applet: "x".into(),
            learner_id: "g".into(),
            item_id: "i".into(),
            at: "2026-01-01T00:00:00.000Z".into(),
            correct: Some(false),
            error_type: Some(ErrorType::Tone),
            hints_used: None,
            confidence: Some(Confidence::Sure),
            duration_ms: Some(12.0),
            detail: None,
        };
        let j = serde_json::to_value(&r).unwrap();
        assert_eq!(j["learnerId"], "g");
        assert_eq!(j["errorType"], "tone");
        assert_eq!(j["confidence"], "sure");
        assert!(j.get("hintsUsed").is_none());
    }
}
