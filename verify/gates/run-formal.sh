#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

log=$(mktemp)
trap 'rm -f "$log"' EXIT

set +e
bash "$root/verify/formal.sh" 2>&1 | tee "$log"
status=${PIPESTATUS[0]}
set -e

eval "$(bash "$root/verify/gates/zero-work.sh" parse-formal "$log")"
bash "$root/verify/gates/zero-work.sh" check kani "${kani_listed:-0}"
bash "$root/verify/gates/zero-work.sh" check tlc "${tlc_listed:-0}"
bash "$root/verify/gates/zero-work.sh" check kani "${kani_ok:-0}"
bash "$root/verify/gates/zero-work.sh" check tlc "${tlc_ok:-0}"

if [[ "${kani_listed:-0}" -ne "${kani_ok:-0}" ]]; then
  echo "formal: listed ${kani_listed} Kani harnesses but ${kani_ok} succeeded" >&2
  exit 1
fi
if [[ "${tlc_listed:-0}" -ne "${tlc_ok:-0}" ]]; then
  echo "formal: listed ${tlc_listed} TLC specs but ${tlc_ok} succeeded" >&2
  exit 1
fi

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "### Formal"
    echo
    echo "- Kani harnesses checked: $kani_ok"
    echo "- TLC specs checked: $tlc_ok"
  } >>"$GITHUB_STEP_SUMMARY"
fi

exit "$status"
