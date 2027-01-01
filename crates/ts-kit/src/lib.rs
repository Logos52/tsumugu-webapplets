pub mod book;
pub mod brushwork;
pub mod build;
pub mod columns;
pub mod component;
pub mod diff;
pub mod feel;
pub mod gaps;
pub mod hints;
#[macro_use]
pub mod kept;
pub mod marking;
pub mod oneof;
pub mod options;
pub mod order;
pub mod pad;
pub mod painted;
pub mod paper;
pub mod paste;
pub mod pick;
pub mod places;
pub mod record;
pub mod review;
pub mod rounds;
pub mod run;
pub mod screen;
pub mod sorting;
pub mod sound;
pub mod tale;
pub mod texts;
pub mod tiles;
pub mod tone;
pub mod typed;
pub mod voice;
pub mod written;

pub use ts_core::app::TONES_NOT_CHECKED_BY_EAR as NOT_FOR_TONES;
#[cfg(not(target_arch = "wasm32"))]
pub use ts_core::host;
pub use ts_core::{applet, serde_json, time, titles::title};
pub use {ts_audio as audio, ts_grammar as grammar, ts_ink as ink, ts_lang as lang, ts_packs as packs, ts_sched as sched};

pub mod prelude {

    pub use crate::build::{Build, Builder, Built, Goal};
    pub use crate::columns::{Columns, ColumnsMsg};
    pub use crate::gaps::{Gaps, GapsMsg};
    pub use crate::oneof::{Offer, One, OneOf, Picked, gapped};
    pub use crate::options::options;
    pub use crate::pad::{Glyph, Glyphs, Pad, PadMsg, Player, PlayerMsg, Quiz, Target, Under};
    pub use crate::painted::Gallery;
    pub use crate::places::places;
    pub use crate::review::{Rating, Recall};
    pub use crate::rounds::{Answer, Of, RoundMsg, Rounds, Task, in_order, need, said, spread};
    pub use crate::run::{Mark, Run, Stage};
    pub use crate::screen::{Told, check, choice, dock, end, scene, start, verdict};
    pub use crate::sorting::{Group, Sorting};
    pub use crate::sound::{Ears, Recorder, Speaker};
    pub use crate::tale::{Tale, TaleMsg};
    pub use crate::tiles::{Face, Tiles, TilesMsg};
    pub use crate::typed::{Typed, TypedMsg};
    pub use crate::{book, diff, feel, order, pick, record, review, screen, tale, tone, written};
    pub use ts_core::prelude::*;
}
