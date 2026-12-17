//! Scheduling and progress logic shared by the applets.
//!
//! - [`fsrs`]: when to review a card next (FSRS-6).
//! - [`session`]: repeat items within one session until each is right often enough.
//! - [`ladder`]: how well a word is known, from seen to produced.
//! - [`adapt`]: estimate the chance of a right answer, and pick an item near a target.
//! - [`known`]: word status, text coverage and level summaries.
//! - [`rng`]: random numbers that repeat exactly for the same seed.
//!
//! Nothing here reads a clock or a source of randomness. Callers pass the time,
//! in milliseconds since 1970, and a seed.

pub mod adapt;
pub mod fsrs;
pub mod known;
pub mod ladder;
pub mod rng;
pub mod session;

pub(crate) const MINUTE_MS: f64 = 60_000.0;
pub(crate) const DAY_MS: f64 = 86_400_000.0;
