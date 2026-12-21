use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use ts_audio::pitch::{Heard, Opts, hear, track};
use ts_audio::sfx::{Sfx, render};
use ts_audio::wav::{decode, encode};

fn cfg() -> Config {
    Config { cases: 32, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0005), ..Config::default() }
}

proptest! {
    #![proptest_config(cfg())]

    #[test]
    fn wav_round_trip_stays_within_one_step(samples in prop::collection::vec(-1.0f32..1.0, 0..200), rate in 8_000u32..48_000) {
        let bytes = encode(&samples, rate);
        let (back, got) = decode(&bytes).unwrap();
        prop_assert_eq!(got, rate);
        prop_assert_eq!(back.len(), samples.len());
        for (a, b) in back.iter().zip(&samples) {
            prop_assert!((a - b).abs() <= 1.0 / 32_000.0, "{a} {b}");
        }
    }

    #[test]
    fn wav_decode_never_panics_on_a_prefix(n in 0usize..80, cut in 0usize..200) {
        let samples: Vec<f32> = (0..n).map(|i| (i as f32 * 0.2).sin()).collect();
        let bytes = encode(&samples, 16_000);
        let end = cut.min(bytes.len());
        let _ = decode(&bytes[..end]);
    }

    #[test]
    fn game_sounds_are_finite_and_quiet(which in 0u8..9, rate in prop_oneof![Just(f32::NAN), Just(1.0), 8_000.0f32..48_000.0]) {
        let sfx = [Sfx::Tap, Sfx::Pick, Sfx::Drop, Sfx::Right, Sfx::Wrong, Sfx::Level, Sfx::Finish, Sfx::Tick, Sfx::Whoosh][usize::from(which)];
        let samples = render(sfx, rate);
        prop_assert!(!samples.is_empty());
        let peak = samples.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        prop_assert!(samples.iter().all(|x| x.is_finite()));
        prop_assert!(peak <= 0.35 + 1e-4, "{peak}");
    }

    #[test]
    fn pitch_frames_stay_finite(samples in prop::collection::vec(-0.2f32..0.2, 0..400), rate in 8_000.0f32..24_000.0) {
        let frames = track(&samples, rate, &Opts::default());
        for frame in frames {
            prop_assert!(frame.t.is_finite() && frame.level.is_finite() && frame.clarity.is_finite());
            if let Some(hz) = frame.hz {
                prop_assert!(hz.is_finite() && hz > 0.0);
            }
        }
        match hear(&samples, rate) {
            Heard::TooQuiet | Heard::NoVoice => {}
            Heard::Voice(c) => {
                prop_assert!(c.median_hz.is_finite() && c.seconds.is_finite() && c.range.is_finite());
                prop_assert!(c.pts.iter().flatten().all(|v| v.is_finite()));
            }
        }
    }
}

#[test]
fn bad_samples_become_silence_in_the_wav() {
    let (back, _) = decode(&encode(&[f32::NAN, f32::INFINITY, -4.0, 4.0], 8_000)).unwrap();
    assert_eq!(back, [0.0, 1.0, -1.0, 1.0]);
}
