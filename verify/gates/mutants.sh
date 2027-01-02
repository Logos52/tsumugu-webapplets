#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

baseline="$root/verify/mutants-baseline.txt"
core_paths=(
  crates/ts-sched/src
  crates/ts-packs/src
  crates/ts-core/src
)
packages=(-p ts-sched -p ts-packs -p ts-core)
exclude=(--exclude 'crates/ts-core/src/web/**')

summary() {
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '%s\n' "$1" >>"$GITHUB_STEP_SUMMARY"
  fi
  printf '%s\n' "$1"
}

skip_no_mutants() {
  summary "skipped: no mutants in changed code"
  echo "mutants skipped because cargo-mutants found no mutants in the diff"
}

# Decide how to treat a cargo-mutants run that wrote no outcomes.json.
# Prints skip-none, fail-missing, or continue.
empty_outcomes_action() {
  local mode=$1
  local mut_status=$2
  local outcomes=$3
  local log=$4
  if [[ -f "$outcomes" ]]; then
    echo continue
    return 0
  fi
  if [[ "$mode" == "diff" && "$mut_status" -eq 0 && -f "$log" ]] && grep -Fq 'No mutants to filter' "$log"; then
    echo skip-none
    return 0
  fi
  echo fail-missing
}

# Diffs that touch core sources but produce zero mutants are a pass.
# Full-crate runs with zero mutants still fail the zero-work guard.
zero_tested_action() {
  local mode=$1
  local tested=$2
  if [[ "$mode" == "diff" && "$tested" -eq 0 ]]; then
    echo skip-none
    return 0
  fi
  echo continue
}

self_check() {
  local tmp log outcomes action failed=0
  tmp=$(mktemp -d)
  log="$tmp/mutants.log"
  outcomes="$tmp/outcomes.json"

  printf '%s\n' ' INFO No mutants to filter' >"$log"
  action=$(empty_outcomes_action diff 0 "$outcomes" "$log")
  if [[ "$action" != "skip-none" ]]; then
    echo "self-check: zero-mutant diff with missing outcomes.json should skip, got $action" >&2
    failed=1
  fi

  printf '%s\n' ' INFO cargo-mutants failed to start' >"$log"
  action=$(empty_outcomes_action diff 0 "$outcomes" "$log")
  if [[ "$action" != "fail-missing" ]]; then
    echo "self-check: missing outcomes.json without the no-mutants line should fail, got $action" >&2
    failed=1
  fi

  printf '%s\n' ' INFO No mutants to filter' >"$log"
  action=$(empty_outcomes_action diff 1 "$outcomes" "$log")
  if [[ "$action" != "fail-missing" ]]; then
    echo "self-check: missing outcomes.json with a nonzero exit should fail, got $action" >&2
    failed=1
  fi

  action=$(empty_outcomes_action full 0 "$outcomes" "$log")
  if [[ "$action" != "fail-missing" ]]; then
    echo "self-check: full-crate run with missing outcomes.json should fail, got $action" >&2
    failed=1
  fi

  printf '%s\n' '{}' >"$outcomes"
  action=$(empty_outcomes_action diff 0 "$outcomes" "$log")
  if [[ "$action" != "continue" ]]; then
    echo "self-check: present outcomes.json should continue, got $action" >&2
    failed=1
  fi

  action=$(zero_tested_action diff 0)
  if [[ "$action" != "skip-none" ]]; then
    echo "self-check: diff with 0 tested mutants should skip, got $action" >&2
    failed=1
  fi

  action=$(zero_tested_action full 0)
  if [[ "$action" != "continue" ]]; then
    echo "self-check: full-crate run with 0 tested mutants should still hit zero-work, got $action" >&2
    failed=1
  fi

  action=$(zero_tested_action diff 4)
  if [[ "$action" != "continue" ]]; then
    echo "self-check: diff with tested mutants should continue, got $action" >&2
    failed=1
  fi

  rm -rf "$tmp"
  if [[ "$failed" -ne 0 ]]; then
    return 1
  fi
  echo "self-check: zero-mutant diffs pass and other empty runs still fail"
  return 0
}

if [[ "${1:-}" == "self-check" ]]; then
  self_check
  exit $?
fi

event=${EVENT_NAME:-local}
base=${BASE_SHA:-}
if [[ -z "$base" || "$base" == "n/a" || "$base" == "0000000000000000000000000000000000000000" ]]; then
  if git rev-parse --verify origin/main >/dev/null 2>&1; then
    base=$(git merge-base HEAD origin/main)
  else
    base=$(git rev-parse HEAD^)
  fi
fi

if [[ "${MUTANTS_MODE:-diff}" == "full" ]]; then
  mode=full
else
  mode=diff
fi

changed=$(git diff --name-only "$base"...HEAD -- "${core_paths[@]}" | grep -v '^crates/ts-core/src/web/' || true)

if [[ "$mode" == "diff" && -z "$changed" ]]; then
  summary "skipped: no core changes"
  echo "mutants skipped because the diff does not touch core crate sources"
  exit 0
fi

if ! command -v cargo-mutants >/dev/null 2>&1; then
  echo "cargo-mutants is required" >&2
  exit 1
fi

outdir=$(mktemp -d)
trap 'rm -rf "$outdir"' EXIT
start=$(date +%s)
log="$outdir/mutants.log"

set +e
if [[ "$mode" == "full" ]]; then
  cargo mutants "${packages[@]}" "${exclude[@]}" --jobs 2 --timeout-multiplier 3 --no-shuffle --output "$outdir" >"$log" 2>&1
  mut_status=$?
else
  git diff "$base"...HEAD >"$outdir/pr.diff"
  cargo mutants "${packages[@]}" "${exclude[@]}" --in-diff "$outdir/pr.diff" --jobs 2 --timeout-multiplier 3 --no-shuffle --output "$outdir" >"$log" 2>&1
  mut_status=$?
fi
set -e
cat "$log"

elapsed=$(( $(date +%s) - start ))
outcomes="$outdir/mutants.out/outcomes.json"
action=$(empty_outcomes_action "$mode" "$mut_status" "$outcomes" "$log")
if [[ "$action" == "skip-none" ]]; then
  skip_no_mutants
  exit 0
fi
if [[ "$action" == "fail-missing" ]]; then
  echo "cargo-mutants wrote no outcomes.json (exit $mut_status)" >&2
  exit 1
fi

python3 - "$outcomes" "$baseline" "$mode" "$elapsed" "$mut_status" <<'PY'
import json, os, sys

outcomes_path, baseline_path, mode, elapsed, mut_status = sys.argv[1:6]
data = json.load(open(outcomes_path, encoding="utf-8"))
caught = int(data.get("caught", 0))
missed = int(data.get("missed", 0))
timeout = int(data.get("timeout", 0))
unviable = int(data.get("unviable", 0))
tested = int(data.get("total_mutants", caught + missed + timeout + unviable))
denom = caught + missed
score = (caught / denom * 100.0) if denom else 0.0

baseline_missed = set()
baseline_score = None
if os.path.exists(baseline_path):
    for line in open(baseline_path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("# score "):
            baseline_score = line[len("# score "):]
        elif line and not line.startswith("#"):
            baseline_missed.add(line)

run_missed = []
missed_txt = os.path.join(os.path.dirname(outcomes_path), "missed.txt")
if os.path.exists(missed_txt):
    run_missed = [ln.rstrip("\n") for ln in open(missed_txt, encoding="utf-8") if ln.strip()]

new_missed = [m for m in run_missed if m not in baseline_missed]

print(f"mode: {mode}")
print(f"wall_seconds: {elapsed}")
print(f"tested: {tested}")
print(f"caught: {caught}")
print(f"missed: {missed}")
print(f"timeout: {timeout}")
print(f"unviable: {unviable}")
print(f"score: {caught}/{caught + missed} = {score:.1f}%")
if baseline_score:
    print(f"baseline_full_crate_score: {baseline_score}")
print(f"new_surviving: {len(new_missed)}")
for m in new_missed:
    print(f"NEW {m}")

summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
if summary_path:
    with open(summary_path, "a", encoding="utf-8") as fh:
        fh.write("### Mutation testing\n\n")
        fh.write(f"- mode: `{mode}`\n")
        fh.write(f"- wall time: {elapsed}s\n")
        fh.write(f"- tested: {tested}\n")
        fh.write(f"- caught: {caught}\n")
        fh.write(f"- missed: {missed}\n")
        fh.write(f"- timeout: {timeout}\n")
        fh.write(f"- unviable: {unviable}\n")
        fh.write(f"- score caught/(caught+missed): {caught}/{caught + missed} = {score:.1f}%\n")
        if baseline_score:
            fh.write(f"- baseline full-crate score: {baseline_score}\n")
        fh.write(f"- new surviving mutants: {len(new_missed)}\n")
        for m in new_missed:
            fh.write(f"  - `{m}`\n")

open("/tmp/mutants-tested-count", "w", encoding="utf-8").write(str(tested))
open("/tmp/mutants-new-count", "w", encoding="utf-8").write(str(len(new_missed)))
if mut_status not in (0, 2, 3):
    print(f"cargo-mutants exited {mut_status}", file=sys.stderr)
    sys.exit(1)
PY

tested=$(cat /tmp/mutants-tested-count)
new_count=$(cat /tmp/mutants-new-count)
if [[ "$(zero_tested_action "$mode" "$tested")" == "skip-none" ]]; then
  skip_no_mutants
  exit 0
fi
bash "$root/verify/gates/zero-work.sh" check mutants "$tested"

if [[ "$new_count" -ne 0 ]]; then
  echo "new surviving mutants in changed code: $new_count" >&2
  exit 1
fi

echo "mutation gate passed in ${elapsed}s"
