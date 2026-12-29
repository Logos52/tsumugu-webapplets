fn main() {
    divan::main();
}

#[divan::bench]
fn fsrs_next() {
    ts_bench::fsrs_next(2_000);
}

#[divan::bench]
fn fsrs_recall() {
    ts_bench::fsrs_recall(5_000);
}

#[divan::bench]
fn session_relearn() {
    ts_bench::session_relearn(40);
}

#[divan::bench]
fn pack_load() {
    ts_bench::pack_load(4);
}
