pub mod adapt;
pub mod fsrs;
pub mod known;
pub mod ladder;
pub mod rng;
pub mod session;

pub(crate) const MINUTE_MS: f64 = 60_000.0;
pub(crate) const DAY_MS: f64 = 86_400_000.0;

pub fn gate_demo_untested(x: i32) -> i32 {
    x + 1
}
