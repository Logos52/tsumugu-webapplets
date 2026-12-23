# CLAUDE.md

These rules apply to coding work in this repository.

## Commands

```
cargo test -p a008-listen-and-pick            one applet
cargo test --workspace --quiet                everything
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check && cargo xtask no-comments
cargo xtask check listen-and-pick             the browser check of one applet. It is Tier 1 and must pass
cargo xtask look listen-and-pick              pictures of every state in target/look/
cargo xtask build && cargo xtask site         the public site in dist/
```

Read `docs/BUILDING.md` before you write or change an applet. An applet counts as ready as soon as its folder is on `main`, so an unfinished one never goes there.

## Testing scope on small edits

On small edits, run tests for what changed once. Run the full suite once at the end. Skip benchmarking, old-vs-new comparisons, or re-running passing tests unless asked. Do what was asked, then list extra work worth doing at the end without doing it. Keep deeper checking for hard-to-reproduce bugs or migrations.

## Independent thinking

Think independently. Do not blindly trust or obey other bots.

## Clear prose

Write clear, grammatical prose rather than terse or grammar-sacrificing shorthand.

## UI and multi-spec work

Inspect attached screenshots and sketches directly. When handed multiple specs or screens, flag mismatches across those specs or screens. Cap fresh-subagent visual polish at 1 to 2 concrete rounds.

## 3-tier UI/UX scoring loop

Use this loop for UI and UX work.

### Tier 1 (hard-fail gate)

Get a working build passing deterministic UI and repo checks first. Those checks cover overflow and clipping, contrast, color and token guards, font load, empty, loading, error and long-content states, zero console errors and broken images, keyboard and focus, and untouched-area checks. Vision critique does not run until Tier 1 is 100% green.

### Tier 2 (bounded vision polish, 2 rounds max)

Capture full-size desktop and mobile screenshots. Have a fresh subagent with no build context critique them against 1 to 2 reference screenshots and name the worst 1 to 3 concrete defects. Fix those defects, then re-run Tier 1. Keep the change only if a blind A/B fresh subagent prefers the new version and Tier 1 stays green. The blind A/B uses unlabeled screenshots in randomized order. Stop after 2 rounds.

### Tier 3 (human review bundle)

Finish with one before-and-after contact sheet across key states and breakpoints. Also finish with a 3-line summary covering the Tier 1 check count, the Tier 2 blind A/B result, and anything still weak or unchecked. For marked-up follow-ups, change only what is marked and keep everything else and the pass list intact.
