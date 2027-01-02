# Pre-merge gates

These gates run on the merge commit before a change can land. Each design choice below has a reason and, for a tool or method claim, a source URL.

## Shape

Two shapes were considered.

1. Put the new checks in `xtask`, next to `no-comments` and `packs`.
2. Put the new checks in `verify/gates/`, next to `verify/formal.sh`.

Shape 2 won. Formal verification already lives under `verify/`. `xtask` builds the site and the applets. Each gate is a script a reviewer can rerun. The existing lint, test, build, formal, and publish jobs stay in `.github/workflows/publish.yml`. Publish still runs only on `main`.

## Crate list for mutation testing

Mutation testing runs on `ts-sched`, `ts-packs`, and `ts-core`, excluding `crates/ts-core/src/web/`.

- `ts-sched` holds FSRS scheduling, sessions, the ladder, and adaptive item choice. Five of the seven Kani harnesses sit here.
- `ts-packs` holds the pack types every applet deserializes.
- `ts-core` holds the runtime store, engine, and reconcile path. Two Kani harnesses sit here.
- `ts-core/src/web/` compiles only for `wasm32`. Native tests would not exercise those mutants.
- `ts-lang`, `ts-ink`, `ts-audio`, and `ts-kit` are left out of this first gate so the pull-request job stays bounded. They can join later.

`cargo-mutants` is the tool. Source: https://mutants.rs/

## Mutation gate on pull requests

Pull requests run `cargo mutants --in-diff` against the merge-base diff. That tests mutants in changed code and keeps the job short. Source: https://mutants.rs/in-diff.html and https://mutants.rs/pr-diff.html

`--jobs` cannot be combined with `--in-place` in cargo-mutants 27.1.0, so the job uses `--jobs 2` and a copied tree.

The committed baseline is `verify/mutants-baseline.txt`. The full-crate run on 29 Dec 2026 tested 1955 mutants: 813 caught, 795 missed, 6 timeout, 341 unviable. The score is 813 / (813 + 795) = 50.6%. Survivors already listed in the baseline do not fail the pull request. A survivor that is not in the baseline fails the job. The full run took 2494 seconds on the agent machine.

The mutation score is `caught / (caught + missed)`. Timeouts and unviable mutants are counted and printed separately. Timeouts are not treated as survivors. Unviable mutants did not compile, so they say nothing about the tests. Source: https://mutants.rs/mutants-out.html

A docs-only diff, or any diff that does not touch the core crate sources named above, prints `skipped: no core changes`.

If the diff touches those sources but `cargo-mutants --in-diff` finds nothing to mutate, cargo-mutants 27.1.0 prints `No mutants to filter`, exits 0, and writes no `outcomes.json`. That used to fail the job. A pull-request diff with zero mutants now prints `skipped: no mutants in changed code` and passes. A missing `outcomes.json` for any other reason still fails. A full-crate run that tests zero mutants still fails the zero-work guard. `bash verify/gates/mutants.sh self-check` locks this rule, and the guards job runs that self-check.

## Bench gate

There were no benches in the tree. `crates/ts-bench` adds a small divan bench set for FSRS `next` and `recall`, session relearn, and pack loading (`sentences.json` and `lexicon.json`). Divan: https://docs.rs/divan/

The bench job builds the merge-base (or the recorded base SHA) and the commit under test on the same runner. The bench crate from the commit under test is copied onto the base tree so both sides run the same harness against their own library code.

The two binaries run interleaved A B B A for 9 rounds. ABBA gives each side one run after the other side and one run after a gap, so linear drift cancels. Source: https://techgopal.com/post/benchmarking-honestly and https://mercemay.com/articles/performance-engineering/measurement/variance-reduction-by-pairing-and-interleaving/

Each binary gets one discarded warmup pass. When `taskset` is present, every measurement is pinned to CPU 0. Source: https://man7.org/linux/man-pages/man1/taskset.1.html

Each sample records nanoseconds and peak RSS from `/usr/bin/time -v`. Both binaries read pack files from the same `TS_PACKS_DIR`, so pack loading does not compare two filesystems. Builds use one codegen unit and `--remap-path-prefix` so path names do not change the binary. The reported time and memory for each side is the median of the per-round medians.

The job fails when the head median is more than 20% slower or more than 10% larger in peak RSS than the base median.

The first CI run, before this tighter harness, used 5 ABBA rounds and a 30% time gate. That run measured max A-vs-A time noise of 0.9% and max A-vs-A memory noise of 1.6%. 30% was loose next to that CI noise.

After warmup, `taskset`, 9 rounds, and median of medians, six local A-vs-A runs measured max time noise of 1.5%, 15.7%, 5.0%, 3.0%, 11.9%, and 6.0%. Peak RSS noise stayed at or below 2.0%. Two of those runs also compared two builds of the same library: one differed by 11.7% on `pack_load`. A 10% time gate failed two of the six local runs. 20% time is the tightest round figure above the worst A-vs-A noise of 15.7%. 10% memory sits above the RSS noise. If the A-vs-A time noise in the job is 20% or more, the job fails because the threshold would not be justified. Kalibera and Jones discuss repeated measurement and noise: https://doi.org/10.1145/2464157.2464160

This is the Step 5 speed gate of the Rust loop.

## Merge commit under test

On `pull_request`, `GITHUB_SHA` is the merge commit and `GITHUB_REF` is `refs/pull/N/merge`. `actions/checkout` uses that ref by default, so the jobs test the merge result. Source: https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request

The workflow also listens for `merge_group`, so a merge queue can run the same checks. Source: https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#merge_group

Each job writes `git rev-parse HEAD`, the base SHA, and the head SHA to the log, to `$GITHUB_STEP_SUMMARY`, and to job outputs. On a pull request the job fails if `HEAD` equals the head SHA, because that would mean the merge commit was not checked out.

## Zero-work guards

`verify/gates/zero-work.sh` fails a gate when the parsed work count is 0. The test job sums `N passed` and `N failed` from `cargo test`. The formal job reads the Kani and TLC counts from `verify/formal.sh`. The bench job counts measured samples. The mutation job counts tested mutants when the diff touches core sources and cargo-mutants reports at least one mutant. A core-source diff with zero mutants is a skip, not a zero-work failure.

`bash verify/gates/zero-work.sh self-check` shows each guard trips on a zero count. Gate jobs do not use `|| true` or `continue-on-error`.

## Review fields

`REVIEW.md` and `.github/pull_request_template.md` state the review rules. `.github/workflows/review.yml` checks that the pull request body has `Your move`, `Why safe or risky`, `Proof`, `Builder`, `Reviewer`, and `Review round`, that the reviewer differs from the builder, and that the round is 2 or less. Repository settings, rulesets, and branch protection are unchanged.
