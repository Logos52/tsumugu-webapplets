use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use ts_sched::adapt::{Candidate, Model, TARGET};
use ts_sched::fsrs::{Card, Rating, Scheduler, State};
use ts_sched::known::{Level, level_from};
use ts_sched::ladder::{Change, Evidence, Ladder, Rung};
use ts_sched::rng::Rng;
use ts_sched::session::{Outcome, Relearn};

const T0: f64 = 1_767_614_400_000.0;
const DAY_MS: f64 = 86_400_000.0;
const S_MIN: f64 = 0.001;
const S_MAX: f64 = 36_500.0;

fn cfg(cases: u32) -> Config {
    Config { cases, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0002), ..Config::default() }
}

fn finite_scheduler() -> impl Strategy<Value = Scheduler> {
    (prop::collection::vec(0.1f64..2_000.0, 0..4), prop::collection::vec(0.1f64..2_000.0, 0..3), 1.0f64..400.0, 0.7f64..0.99, any::<bool>())
        .prop_map(|(learning, relearning, max_days, retention, fuzz)| Scheduler {
            learning_steps_min: learning,
            relearning_steps_min: relearning,
            max_days,
            retention,
            fuzz,
            ..Scheduler::default()
        })
}

fn rating() -> impl Strategy<Value = Rating> {
    prop_oneof![Just(Rating::Again), Just(Rating::Hard), Just(Rating::Good), Just(Rating::Easy)]
}

fn usable(card: &Card) {
    assert!(card.due.is_finite(), "due {}", card.due);
    assert!(card.last.is_finite(), "last {}", card.last);
    assert!(card.stability.is_finite() && (S_MIN..=S_MAX).contains(&card.stability), "stability {}", card.stability);
    assert!(card.difficulty.is_finite() && (1.0..=10.0).contains(&card.difficulty), "difficulty {}", card.difficulty);
}

proptest! {
    #![proptest_config(cfg(64))]

    #[test]
    fn fsrs_keeps_memory_finite_bounded_and_due_finite(
        s in finite_scheduler(),
        ratings in prop::collection::vec(rating(), 1..12),
        now0 in 0.0f64..1.0e12,
        seed in any::<u64>(),
    ) {
        let mut card = Card::default();
        let mut now = now0;
        for (i, r) in ratings.into_iter().enumerate() {
            let before = card;
            card = s.next(&card, r, now, seed.wrapping_add(i as u64));
            usable(&card);
            prop_assert_eq!(card.reps, before.reps.saturating_add(1));
            prop_assert!(card.last == now);
            if before.state == State::Review && r == Rating::Again {
                prop_assert_eq!(card.lapses, before.lapses.saturating_add(1));
            } else {
                prop_assert_eq!(card.lapses, before.lapses);
            }
            let recall = s.recall(&card, now);
            prop_assert!(recall.is_finite() && (0.0..=1.0).contains(&recall), "recall {recall}");
            now = card.due.max(now);
        }
    }

    #[test]
    fn fsrs_review_intervals_do_not_fall_when_the_rating_rises(
        s in finite_scheduler(),
        ratings in prop::collection::vec(rating(), 2..8),
        seed in any::<u64>(),
    ) {
        let mut card = Card::default();
        let mut now = T0;
        for (i, r) in ratings.into_iter().enumerate() {
            card = s.next(&card, r, now, seed.wrapping_add(i as u64));
            now = card.due;
        }
        if card.state != State::Review {
            return Ok(());
        }
        let preview = s.preview(&card, card.due);
        let days: Vec<f64> = preview.iter().map(|c| (c.due - c.last) / DAY_MS).collect();
        prop_assert!(days.iter().all(|d| d.is_finite() && *d > 0.0), "{days:?}");
        prop_assert!(days[1] <= days[2] && days[2] <= days[3], "{days:?}");
        prop_assert!(preview[0].due <= preview[1].due, "{:?}", preview.iter().map(|c| c.due).collect::<Vec<_>>());
    }

    #[test]
    fn fsrs_damaged_values_still_schedule_a_usable_card(
        stability in prop_oneof![Just(f64::NAN), Just(f64::INFINITY), Just(-3.0), Just(0.0), 0.001f64..100.0],
        difficulty in prop_oneof![Just(f64::NAN), Just(-1.0), Just(0.0), Just(40.0), 1.0f64..10.0],
        step in any::<u8>(),
        r in rating(),
    ) {
        let s = Scheduler { weights: [f64::NAN; 21], retention: f64::NAN, max_days: f64::NAN, ..Scheduler::default() };
        let card = Card { state: State::Review, stability, difficulty, step, last: T0, due: T0, reps: u32::MAX, lapses: u32::MAX };
        let next = s.next(&card, r, T0 + DAY_MS, 3);
        usable(&next);
        prop_assert_eq!(next.reps, u32::MAX);
    }

    #[test]
    fn fsrs_huge_learning_step_still_gives_a_finite_due(minutes in prop_oneof![Just(f64::MAX), Just(1.0e308), 1.0f64..10.0]) {
        let s = Scheduler { learning_steps_min: vec![minutes], ..Scheduler::default() };
        let card = s.next(&Card::default(), Rating::Again, T0, 0);
        prop_assert!(card.due.is_finite(), "due {} for step {minutes}", card.due);
        prop_assert!(card.stability.is_finite());
    }

    #[test]
    fn session_spaces_misses_and_ends_when_every_item_is_right(
        seed in 0u64..20_000,
        n in 1usize..6,
        target in 1u32..4,
    ) {
        let words: Vec<String> = (0..n).map(|i| format!("w{i}")).collect();
        let mut session = Relearn::new(words.clone(), target);
        let mut rng = Rng::new(seed);
        let mut waiting: Vec<(String, Vec<String>)> = Vec::new();
        let mut steps = 0;
        while let Some(word) = session.peek().cloned() {
            steps += 1;
            prop_assert!(steps < 400, "session did not end");
            if let Some(at) = waiting.iter().position(|(w, _)| w == &word) {
                let (_, others) = waiting.remove(at);
                let left = session.progress().items - session.progress().met - 1;
                prop_assert!(others.len() >= 2 || left < 2, "{word} returned after {others:?}");
            }
            for (_, others) in &mut waiting {
                if !others.contains(&word) {
                    others.push(word.clone());
                }
            }
            let correct = rng.f64() < 0.65 || steps > 80;
            match session.answer(correct) {
                Some(Outcome::Missed) => waiting.push((word, Vec::new())),
                Some(Outcome::Met | Outcome::Again) => {}
                None => prop_assert!(false),
            }
        }
        let p = session.progress();
        prop_assert_eq!(p.met, n);
        prop_assert_eq!(p.right, n as u32 * target);
        prop_assert!(session.unmet().is_empty());
        prop_assert!(session.is_done());
    }

    #[test]
    fn session_with_a_bad_saved_index_does_not_panic(index in any::<usize>()) {
        let text = format!(r#"{{"entries":[{{"value":"w","target":1,"right":0,"misses":0}}],"queue":[{index}]}}"#);
        let mut session: Relearn<String> = serde_json::from_str(&text).unwrap();
        let _ = session.peek();
        let _ = session.is_done();
        let _ = session.answer(true);
        let _ = session.progress();
        let _ = session.unmet();
    }

    #[test]
    fn ladder_moves_at_most_one_rung(
        events in prop::collection::vec((0u8..7, any::<bool>()), 1..20),
    ) {
        let mut ladder = Ladder::default();
        for (kind, right) in events {
            let before = ladder;
            let evidence = match kind {
                0 => Evidence::Seen,
                1 => Evidence::Recognise(right),
                2 => Evidence::Recall(right),
                3 => Evidence::Produce(right),
                4 => Evidence::Tone(right),
                5 => Evidence::Write(right),
                _ => Evidence::Seen,
            };
            let change = ladder.apply(evidence);
            let step = ladder.rung as i32 - before.rung as i32;
            prop_assert!((-1..=1).contains(&step));
            prop_assert!(matches!(ladder.rung, Rung::Seen | Rung::Recognised | Rung::Recalled | Rung::Produced));
            match change {
                Change::Same => prop_assert_eq!(step, 0),
                Change::Up(_) => prop_assert_eq!(step, 1),
                Change::Down(_) => prop_assert_eq!(step, -1),
                Change::Tone(_) | Change::Writing(_) => prop_assert_eq!(step, 0),
            }
        }
    }

    #[test]
    fn adapt_predicts_a_chance_and_picks_inside_the_pool(
        answers in prop::collection::vec((0u8..4, any::<bool>()), 0..12),
        target in prop_oneof![Just(f64::NAN), Just(TARGET), 0.05f64..0.95],
        seed in any::<u64>(),
    ) {
        let mut model = Model::new();
        let names = ["一", "二", "三", "四"];
        for (i, (item, right)) in answers.iter().enumerate() {
            let name = names[usize::from(*item) % names.len()];
            model.answer(name, "tone", *right, T0 + i as f64 * 1_000.0);
            let p = model.predict(name, "tone", T0 + i as f64 * 1_000.0);
            prop_assert!(p.is_finite() && p > 0.0 && p < 1.0, "{p}");
        }
        let pool: Vec<Candidate> = names.iter().map(|item| Candidate { item, skill: "tone" }).collect();
        let pick = model.pick(&pool, T0, target, seed);
        prop_assert!(pick.is_some_and(|i| i < pool.len()));
        prop_assert_eq!(model.pick(&pool, T0, target, seed), pick);
    }

    #[test]
    fn known_level_uses_only_the_last_ten_answers(
        answers in prop::collection::vec(any::<bool>(), 0..24),
        hints in 0u32..12,
    ) {
        let level = level_from(&answers, hints);
        let recent = &answers[answers.len().saturating_sub(10)..];
        prop_assert_eq!(level, level_from(recent, hints));
        prop_assert!(matches!(level, Level::NotStarted | Level::Attempted | Level::Familiar | Level::Proficient | Level::Mastered));
        if answers.is_empty() {
            prop_assert_eq!(level, Level::NotStarted);
        }
    }

    #[test]
    fn rng_stays_in_range_and_repeats_for_a_seed(seed in any::<u64>(), n in 1usize..50, k in 0usize..20) {
        let mut a = Rng::new(seed);
        let mut b = Rng::new(seed);
        for _ in 0..20 {
            let x = a.below(n);
            prop_assert!(x < n);
            prop_assert_eq!(x, b.below(n));
            let f = a.f64();
            prop_assert!((0.0..1.0).contains(&f));
            prop_assert_eq!(f, b.f64());
        }
        let sample = Rng::new(seed).sample(n, k);
        let mut sorted = sample.clone();
        sorted.sort_unstable();
        sorted.dedup();
        prop_assert_eq!(sorted.len(), sample.len());
        prop_assert!(sample.iter().all(|i| *i < n));
        prop_assert_eq!(sample.len(), k.min(n));
    }
}

#[test]
fn clock_set_back_matches_a_same_day_review() {
    let s = Scheduler::default();
    let card = s.next(&Card::default(), Rating::Easy, T0, 0);
    let card = s.next(&card, Rating::Good, card.due, 0);
    let earlier = s.next(&card, Rating::Good, card.last - 3.0 * DAY_MS, 0);
    let same = s.next(&card, Rating::Good, card.last, 0);
    assert_eq!(earlier.stability, same.stability);
}
