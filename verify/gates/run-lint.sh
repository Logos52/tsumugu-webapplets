#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

cargo fmt --all --check
cargo xtask no-comments
cargo xtask packs
cargo clippy --workspace --all-targets -- -D warnings

count=$(find "$root" -name '*.rs' -not -path '*/target/*' -not -path '*/dist/*' | wc -l | tr -d ' ')
bash "$root/verify/gates/zero-work.sh" check lint "$count"

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "### Lint"
    echo
    echo "- Rust files checked: $count"
  } >>"$GITHUB_STEP_SUMMARY"
fi
