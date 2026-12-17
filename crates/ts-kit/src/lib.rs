//! Parts that many applets share. Each part is plain data with a view, so it can be tested
//! without a browser. An applet keeps a part as a field, passes it its messages, and places
//! its view.
//!
//! | Module | For |
//! |---|---|
//! | [`run`] | a round of items: progress, marks, streak, time, summary |
//! | [`feel`] | the sound and movement of a right or wrong answer |
//! | [`screen`] | start screen, end screen, the bar at the bottom |
//! | [`options`] | pick one of several |
//! | [`typed`] | a text field with an optional zhuyin keyboard |
//! | [`tiles`] | put tiles in order, with or without a bank |
//! | [`bins`] | sort tiles into groups |
//! | [`gaps`] | fill gaps in a text from a shared bank |
//! | [`columns`] | join two columns with lines |
//! | [`sound`] | play button, recorder, speech recognition, pitch chart |
//! | [`pad`] | write and draw characters |
//! | [`pick`] | choose words for a session, and words that are easy to mix up |
//! | [`diff`] | show what was right and wrong in a typed answer |
//! | [`review`] | reviews spread over days, shared by all applets |
//! | [`order`] | the basic word order: time, place and manner before the verb |

pub mod bins;
pub mod columns;
pub mod diff;
pub mod feel;
pub mod gaps;
pub mod options;
pub mod order;
pub mod pad;
pub mod pick;
pub mod review;
pub mod run;
pub mod screen;
pub mod sound;
pub mod tiles;
pub mod typed;

#[cfg(not(target_arch = "wasm32"))]
pub use ts_core::host;
pub use ts_core::{applet, serde_json, time, titles::title};
pub use {ts_audio as audio, ts_ink as ink, ts_lang as lang, ts_packs as packs, ts_sched as sched};

/// `use ts_kit::prelude::*;` brings in the core and the parts.
pub mod prelude {
    pub use crate::bins::{Bins, BinsMsg};
    pub use crate::columns::{Columns, ColumnsMsg};
    pub use crate::gaps::{Gaps, GapsMsg};
    pub use crate::options::options;
    pub use crate::pad::{Glyph, Glyphs, Pad, PadMsg, Player, Quiz, Target, Under};
    pub use crate::review::{Rating, Recall};
    pub use crate::run::{Mark, Run, Stage};
    pub use crate::screen::{Told, check, choice, dock, end, scene, start, verdict};
    pub use crate::sound::{Ears, Recorder, Speaker};
    pub use crate::tiles::{Face, Tiles, TilesMsg};
    pub use crate::typed::{Typed, TypedMsg};
    pub use crate::{diff, feel, order, pick, review, screen};
    pub use ts_core::prelude::*;
}
