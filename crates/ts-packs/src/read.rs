use crate::*;
use std::collections::BTreeMap;

pub trait Pack: Sized {
    fn read(raw: &str) -> Result<Self, serde_json::Error>;
}

macro_rules! packs {
    ($($t:ty),* $(,)?) => {
        $(impl Pack for $t {
            #[inline(never)]
            fn read(raw: &str) -> Result<Self, serde_json::Error> {
                serde_json::from_str(raw)
            }
        })*
    };
}

packs![
    Vec<LexEntry>,
    BTreeMap<String, Box<serde_json::value::RawValue>>,
    BTreeMap<String, String>,
    String,
    serde_json::Value,
    BookPack,
    CheckerPack,
    SentencePack,
    StoryPack,
    PatternPack,
    GrammarPack,
    DrillPack,
    ClassifierPack,
    CollocationPack,
    ScenePack,
    SoundPack,
    ComponentPack,
    WritingPack,
    RadicalPack,
    PicturePack,
    ObjectPack,
    LessonPack
];
