//! Signal code for the listening and speaking applets. No browser calls, no clock and
//! no outside source of randomness: the same input always gives the same output.
//!
//! - [`pitch`] finds the pitch of a recording.
//! - [`contour`] holds model tone shapes and compares a learner's pitch with them.
//! - [`synth`] makes Mandarin syllables with a computer voice.
//! - [`sfx`] makes short game sounds.
//! - [`wav`] writes and reads 16-bit WAV bytes.
//!
//! Audio is mono `f32`, nominally from -1 to 1, with the sample rate in hertz.

pub mod contour;
mod dsp;
pub mod pitch;
pub mod sfx;
pub mod synth;
pub mod wav;
