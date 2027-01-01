use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CheckerPack {
    pub version: u32,
    pub same: String,
    pub classes: Vec<WordClass>,
    pub measures: Vec<MeasureGroup>,
    pub parts: Vec<PatternPart>,
    pub rules: Vec<CheckerRule>,
    pub words: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WordClass {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub of: String,
    pub words: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeasureGroup {
    pub nouns: String,
    pub with: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PatternPart {
    pub name: String,
    pub find: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CheckerRule {
    pub id: String,
    pub why: String,
    pub find: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not: Vec<String>,
}
