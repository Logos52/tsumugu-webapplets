#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

log=$(mktemp)
trap 'rm -f "$log"' EXIT

set +e
cargo test --workspace --quiet -- --exact no_such_test_for_zero_work_demo 2>&1 | tee "$log"
status=${PIPESTATUS[0]}
set -e

count=$(bash "$root/verify/gates/zero-work.sh" parse-tests "$log")
bash "$root/verify/gates/zero-work.sh" check tests "$count"

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "### Tests"
    echo
    echo "- tests run: $count"
  } >>"$GITHUB_STEP_SUMMARY"
fi

exit "$status"
