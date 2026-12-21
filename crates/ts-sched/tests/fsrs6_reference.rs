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
    assert!((got - want).abs() <= 5e-8, "{at}: {got} is not {want}");
}
