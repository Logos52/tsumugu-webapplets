use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;
use ts_packs::{LexEntry, SentencePack};
use ts_sched::fsrs::{Card, Rating, Scheduler};
use ts_sched::session::Relearn;

pub const BENCHES: [&str; 4] = ["fsrs_next", "fsrs_recall", "session_relearn", "pack_load"];

pub fn pack_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("TS_PACKS_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
}

pub fn fsrs_next(iters: u32) -> u128 {
    let scheduler = Scheduler::default();
    let mut card = Card::default();
    let start = Instant::now();
    for i in 0..iters {
        let now = 1_767_614_400_000.0 + f64::from(i) * 86_400_000.0;
        card = scheduler.next(&card, Rating::Good, now, u64::from(i));
    }
    black_box(card);
    start.elapsed().as_nanos()
}

pub fn fsrs_recall(iters: u32) -> u128 {
    let scheduler = Scheduler::default();
    let mut card = Card::default();
    card = scheduler.next(&card, Rating::Good, 1_767_614_400_000.0, 1);
    let start = Instant::now();
    let mut acc = 0.0;
    for i in 0..iters {
        let now = 1_767_614_400_000.0 + f64::from(i) * 3_600_000.0;
        acc += scheduler.recall(&card, now);
    }
    black_box(acc);
    start.elapsed().as_nanos()
}

pub fn session_relearn(iters: u32) -> u128 {
    let start = Instant::now();
    let mut met = 0usize;
    for _ in 0..iters {
        let mut session = Relearn::new(0..32, 2);
        while session.peek().is_some() {
            session.answer(true);
        }
        met += session.met().len();
    }
    black_box(met);
    start.elapsed().as_nanos()
}

pub fn pack_load(iters: u32) -> u128 {
    let dir = pack_dir();
    let sentences = std::fs::read_to_string(dir.join("sentences.json")).expect("packs/sentences.json");
    let lexicon = std::fs::read_to_string(dir.join("lexicon.json")).expect("packs/lexicon.json");
    let start = Instant::now();
    let mut n = 0usize;
    for _ in 0..iters {
        let pack: SentencePack = serde_json::from_str(&sentences).expect("sentences pack");
        let lex: Vec<LexEntry> = serde_json::from_str(&lexicon).expect("lexicon pack");
        n += pack.sentences.len() + lex.len();
    }
    black_box(n);
    start.elapsed().as_nanos()
}

pub fn run_named(name: &str) -> u128 {
    match name {
        "fsrs_next" => fsrs_next(20_000),
        "fsrs_recall" => fsrs_recall(50_000),
        "session_relearn" => session_relearn(80_000),
        "pack_load" => pack_load(40),
        other => panic!("unknown bench {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bench_does_work() {
        assert!(fsrs_next(8) > 0);
        assert!(fsrs_recall(8) > 0);
        assert!(session_relearn(2) > 0);
        assert!(pack_load(1) > 0);
    }
}
