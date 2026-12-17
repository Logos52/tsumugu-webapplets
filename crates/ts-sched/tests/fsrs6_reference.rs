//! Compares the scheduler with numbers produced by ts-fsrs 6.0.1 (npm), December 2026.
//!
//! How `fsrs6_vectors.json` was made: for each sequence, `createEmptyCard` at
//! 2026-01-05 12:00 UTC, then `fsrs({ enable_fuzz: false, ...config }).next(card, now, rating)`
//! for each review. `fsrs()` is the FSRS-6 scheduler of that package. Each row holds
//! the card after the review, and `recall` holds `retrievability` at 1, 5, 30 and 365
//! days after it. Names in `config` are the field names of `Scheduler`; a missing
//! field has its default value.

use serde::Deserialize;
use ts_sched::fsrs::{Card, Rating, Scheduler};

#[derive(Deserialize)]
struct File {
    sequences: Vec<Sequence>,
}

#[derive(Deserialize)]
struct Sequence {
    name: String,
    config: Scheduler,
    reviews: Vec<Review>,
}

#[derive(Deserialize)]
struct Review {
    now: f64,
    rating: usize,
    /// The expected card, except for `last`, which is always `now`.
    #[serde(flatten)]
    card: Card,
    recall: [f64; 4],
}

#[test]
fn every_review_matches_ts_fsrs() {
    let file: File = serde_json::from_str(include_str!("fsrs6_vectors.json")).unwrap();
    assert!(file.sequences.len() >= 12);
    for seq in &file.sequences {
        let mut card = Card::default();
        for (i, want) in seq.reviews.iter().enumerate() {
            let at = format!("{}, review {}", seq.name, i + 1);
            card = seq.config.next(&card, Rating::ALL[want.rating - 1], want.now, 0);
            assert_eq!(card.state, want.card.state, "{at}");
            assert_eq!(card.due, want.card.due, "{at}");
            assert_eq!(card.last, want.now, "{at}");
            assert_eq!((card.reps, card.lapses, card.step), (want.card.reps, want.card.lapses, want.card.step), "{at}");
            close(card.stability, want.card.stability, &at);
            close(card.difficulty, want.card.difficulty, &at);
            for (days, recall) in [1.0, 5.0, 30.0, 365.0].into_iter().zip(want.recall) {
                let now = want.now + days * 86_400_000.0;
                close(seq.config.recall(&card, now), recall, &at);
            }
        }
    }
}

fn close(got: f64, want: f64, at: &str) {
    // Both sides round to 8 decimals, and the last one can differ between math libraries.
    assert!((got - want).abs() <= 5e-8, "{at}: {got} is not {want}");
}
