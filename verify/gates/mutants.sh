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

summary() {
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '%s\n' "$1" >>"$GITHUB_STEP_SUMMARY"
  fi
  printf '%s\n' "$1"
}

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

set +e
if [[ "$mode" == "full" ]]; then
  cargo mutants "${packages[@]}" "${exclude[@]}" --jobs 2 --timeout-multiplier 3 --no-shuffle --output "$outdir"
  mut_status=$?
else
  git diff "$base"...HEAD >"$outdir/pr.diff"
  cargo mutants "${packages[@]}" "${exclude[@]}" --in-diff "$outdir/pr.diff" --jobs 2 --timeout-multiplier 3 --no-shuffle --output "$outdir"
  mut_status=$?
fi
set -e

elapsed=$(( $(date +%s) - start ))
outcomes="$outdir/mutants.out/outcomes.json"
if [[ ! -f "$outcomes" ]]; then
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
bash "$root/verify/gates/zero-work.sh" check mutants "$tested"

if [[ "$new_count" -ne 0 ]]; then
  echo "new surviving mutants in changed code: $new_count" >&2
  exit 1
fi

echo "mutation gate passed in ${elapsed}s"
