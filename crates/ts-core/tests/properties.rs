use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use ts_core::time::{day, day_label, from_iso, iso};

fn cfg() -> Config {
    Config { cases: 64, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0006), ..Config::default() }
}

proptest! {
    #![proptest_config(cfg())]

    #[test]
    fn iso_round_trips_whole_milliseconds(ms in 0u64..4_102_444_800_000) {
        let ms = ms as f64;
        prop_assert_eq!(from_iso(&iso(ms)), Some(ms));
    }

    #[test]
    fn day_label_names_a_month_for_ordinary_times(ms in 0.0f64..4.0e12, offset in -720.0f64..840.0) {
        let label = day_label(ms, offset);
        let month = label.split_whitespace().nth(1).unwrap();
        prop_assert!(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].contains(&month), "{label}");
        let _ = day(ms, offset);
    }
}

#[test]
fn extreme_times_do_not_panic() {
    for ms in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN, -1.0] {
        let _ = day(ms, 0.0);
        let label = day_label(ms, 480.0);
        assert!(!label.is_empty(), "{label}");
        let _ = iso(ms);
    }
}
