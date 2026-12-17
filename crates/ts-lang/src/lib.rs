//! Language logic shared by the applets: pinyin and zhuyin, answer comparison, tone
//! sandhi, the dictionary, script checks and the zhuyin keyboard.
//!
//! Everything here is a pure function of its arguments. Chinese is Traditional, with
//! Taiwan usage and Taiwan readings.

pub mod compare;
pub mod keyboard;
pub mod lexicon;
pub mod sandhi;
pub mod script;
pub mod syllable;

mod near_words;
mod simplified_chars;
mod syllable_table;
