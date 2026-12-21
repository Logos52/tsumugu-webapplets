//! The shared core of every applet: what an applet is, the screen as data, the engine that
//! runs it, the learner's records, and the browser runtime.

pub mod app;
pub mod draw;
pub mod engine;
#[cfg(not(target_arch = "wasm32"))]
pub mod host;
pub mod node;
pub mod reconcile;
pub mod rng;
pub mod shell;
pub mod store;
pub mod time;
pub mod titles;
pub mod types;
#[cfg(target_arch = "wasm32")]
pub mod web;
pub mod zh;

pub use {serde_json, ts_audio as audio, ts_lang as lang, ts_packs as packs, ts_sched as sched};

/// What nearly every applet file needs.
pub mod prelude {
    pub use crate::app::*;
    pub use crate::draw::{Align, Canvas, Draw, Font, Ink, Pt, Xf};
    pub use crate::node::*;
    pub use crate::rng::Rng;
    pub use crate::shell::icon;
    pub use crate::store::{OwnCard, Status, Store, WordNote};
    pub use crate::types::*;
    pub use crate::zh;
    pub use serde::{Deserialize, Serialize};
    pub use serde_json::{Value, json};
    pub use std::collections::{BTreeMap, BTreeSet};
    pub use std::rc::Rc;
    pub use ts_lang::syllable::Syl;
    pub use ts_packs::{Role, Tok};
}

/// Starts the applet when its module loads in a browser. Put it once in the applet's `lib.rs`.
#[macro_export]
macro_rules! applet {
    ($app:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[wasm_bindgen::prelude::wasm_bindgen(start)]
        pub fn tsumugu_applet_start() {
            $crate::web::register::<$app>();
        }
    };
}
