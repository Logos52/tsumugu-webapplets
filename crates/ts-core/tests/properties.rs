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

fn channel(hex: &str, at: usize) -> f64 {
    u8::from_str_radix(&hex[at..at + 2], 16).unwrap() as f64
}

fn linear(c: f64) -> f64 {
    let c = c / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn luminance(hex: &str) -> f64 {
    let hex = hex.trim_start_matches('#');
    0.2126 * linear(channel(hex, 0)) + 0.7152 * linear(channel(hex, 2)) + 0.0722 * linear(channel(hex, 4))
}

fn contrast(a: &str, b: &str) -> f64 {
    let (l1, l2) = (luminance(a), luminance(b));
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn text_has_enough_contrast_in_the_standard_design() {
    let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/style.css")).unwrap();
    let (light, dark) = css.split_once(":host([data-theme=\"dark\"])").unwrap();
    let color = |of: &str, name: &str| {
        let line = of.split(&format!("  --{name}: ")).nth(1).unwrap().split(';').next().unwrap();
        let hex = &line[line.find('#').unwrap()..];
        let hex: String = hex[1..].chars().take_while(char::is_ascii_hexdigit).collect();
        if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex }
    };
    for (theme, of) in [("light", light), ("dark", dark)] {
        let (small, large_or_icon) = (4.5, 3.0);
        for (text, on, least) in [
            ("fg", "bg", small),
            ("muted", "bg", small),
            ("muted", "hush", small),
            ("muted", "press", small),
            ("faint", "paper", small),
            ("accent", "bg", small),
            ("accent", "accent-tile", large_or_icon),
            ("ok", "bg", small),
            ("ok", "ok-tile", large_or_icon),
            ("main-ink", "main", small),
            ("main-ink", "main-press", small),
        ] {
            let found = contrast(&color(of, text), &color(of, on));
            assert!(found >= least, "{theme}: {text} on {on} has {found:.2}");
        }
    }
    assert!(css.contains(".noprint { display: none !important; }"));
}
