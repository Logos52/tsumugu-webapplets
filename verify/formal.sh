#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

tla_jar=${TLA2TOOLS:-"$root/verify/tla2tools.jar"}
kani_timeout=${KANI_TIMEOUT:-300}

if ! command -v cargo-kani >/dev/null 2>&1; then
  echo "cargo-kani is required" >&2
  exit 1
fi
if [[ ! -f "$tla_jar" ]]; then
  echo "missing $tla_jar" >&2
  exit 1
fi
if ! command -v java >/dev/null 2>&1; then
  echo "java is required" >&2
  exit 1
fi

mapfile -t harnesses < <(python3 - "$root" <<'PY'
import pathlib, re, sys
root = pathlib.Path(sys.argv[1])
pat = re.compile(r"#\[kani::proof\]\s*(?:#\[[^\]]+\]\s*)*fn\s+([A-Za-z0-9_]+)", re.M)
found = []
for path in sorted(root.rglob("*.rs")):
    if "target" in path.parts or "dist" in path.parts:
        continue
    text = path.read_text()
    crate = None
    for parent in path.parents:
        cargo = parent / "Cargo.toml"
        if cargo.exists() and parent != root:
            name = None
            for line in cargo.read_text().splitlines():
                if line.startswith("name"):
                    name = line.split("=", 1)[1].strip().strip('"')
                    break
            crate = name
            break
    if crate is None:
        raise SystemExit(f"no crate for {path}")
    for name in pat.findall(text):
        found.append(f"{crate} {name}")
if not found:
    raise SystemExit("no Kani harnesses found")
print("\n".join(found))
PY
)

echo "Kani harnesses: ${#harnesses[@]}"
for row in "${harnesses[@]}"; do
  crate=${row%% *}
  harness=${row##* }
  echo "===== Kani $crate::$harness ====="
  start=$(date +%s)
  set +e
  output=$(timeout "$kani_timeout" cargo kani -p "$crate" --harness "$harness" --output-format=terse 2>&1)
  status=$?
  set -e
  printf '%s\n' "$output"
  elapsed=$(( $(date +%s) - start ))
  if [[ $status -ne 0 ]]; then
    echo "Kani $crate::$harness failed after ${elapsed}s" >&2
    exit 1
  fi
  if ! grep -q "VERIFICATION:- SUCCESSFUL" <<<"$output"; then
    echo "Kani $crate::$harness did not report success" >&2
    exit 1
  fi
  if grep -q "VERIFICATION:- FAILED" <<<"$output"; then
    echo "Kani $crate::$harness reported failure" >&2
    exit 1
  fi
  echo "Kani $crate::$harness succeeded in ${elapsed}s"
done

mapfile -t specs < <(find "$root/verify/tla" -maxdepth 1 -name '*.tla' | sort)
if [[ ${#specs[@]} -eq 0 ]]; then
  echo "no TLA+ specs found" >&2
  exit 1
fi
echo "TLC specs: ${#specs[@]}"
meta=$(mktemp -d)
trap 'rm -rf "$meta"' EXIT
for tla in "${specs[@]}"; do
  spec=$(basename "$tla" .tla)
  cfg="$root/verify/tla/${spec}.cfg"
  if [[ ! -f "$cfg" ]]; then
    echo "missing $cfg" >&2
    exit 1
  fi
  echo "===== TLC $spec ====="
  start=$(date +%s)
  set +e
  output=$(java -XX:+UseParallelGC -jar "$tla_jar" -metadir "$meta/$spec" -config "$cfg" "$tla" 2>&1)
  status=$?
  set -e
  printf '%s\n' "$output"
  elapsed=$(( $(date +%s) - start ))
  if [[ $status -ne 0 ]]; then
    echo "TLC $spec failed after ${elapsed}s" >&2
    exit 1
  fi
  if ! grep -q "Model checking completed. No error has been found." <<<"$output"; then
    echo "TLC $spec did not complete cleanly" >&2
    exit 1
  fi
  echo "TLC $spec succeeded in ${elapsed}s"
done

echo "formal checks passed: ${#harnesses[@]} Kani harnesses, ${#specs[@]} TLC specs"
