#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)

usage() {
  echo "usage: zero-work.sh check <kind> <count>" >&2
  echo "       zero-work.sh self-check" >&2
  echo "       zero-work.sh parse-tests <logfile>" >&2
  echo "       zero-work.sh parse-formal <logfile>" >&2
  echo "       zero-work.sh parse-lint <count>" >&2
  exit 2
}

check() {
  local kind=$1
  local count=$2
  if ! [[ "$count" =~ ^[0-9]+$ ]]; then
    echo "zero-work: $kind count is not a number: $count" >&2
    exit 1
  fi
  if [[ "$count" -eq 0 ]]; then
    echo "zero-work: $kind ran 0 work" >&2
    exit 1
  fi
  echo "zero-work: $kind ran $count"
}

parse_tests() {
  local log=$1
  python3 - "$log" <<'PY'
import re, sys
text = open(sys.argv[1], encoding="utf-8", errors="replace").read()
passed = sum(int(n) for n in re.findall(r"(\d+) passed", text))
failed = sum(int(n) for n in re.findall(r"(\d+) failed", text))
print(passed + failed)
PY
}

parse_formal() {
  local log=$1
  python3 - "$log" <<'PY'
import re, sys
text = open(sys.argv[1], encoding="utf-8", errors="replace").read()
kani = re.search(r"Kani harnesses: (\d+)", text)
tlc = re.search(r"TLC specs: (\d+)", text)
kani_ok = len(re.findall(r"^Kani \S+ succeeded", text, re.M))
tlc_ok = len(re.findall(r"^TLC \S+ succeeded", text, re.M))
print(f"kani_listed={kani.group(1) if kani else 0}")
print(f"tlc_listed={tlc.group(1) if tlc else 0}")
print(f"kani_ok={kani_ok}")
print(f"tlc_ok={tlc_ok}")
PY
}

self_check() {
  local kinds=(tests kani tlc benches mutants lint)
  local kind
  for kind in "${kinds[@]}"; do
    if bash "$0" check "$kind" 0; then
      echo "self-check: $kind guard did not trip on 0" >&2
      exit 1
    fi
    bash "$0" check "$kind" 3 >/dev/null
  done

  local tmp
  tmp=$(mktemp)
  printf '%s\n' 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out' >"$tmp"
  local parsed
  parsed=$(parse_tests "$tmp")
  if bash "$0" check tests "$parsed"; then
    echo "self-check: parse-tests did not trip on a zero-test log" >&2
    rm -f "$tmp"
    exit 1
  fi
  printf '%s\n' 'test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out' >"$tmp"
  parsed=$(parse_tests "$tmp")
  bash "$0" check tests "$parsed" >/dev/null

  printf '%s\n' 'Kani harnesses: 0' 'TLC specs: 0' >"$tmp"
  local kani_listed tlc_listed
  kani_listed=$(parse_formal "$tmp" | awk -F= '/^kani_listed=/{print $2}')
  tlc_listed=$(parse_formal "$tmp" | awk -F= '/^tlc_listed=/{print $2}')
  if bash "$0" check kani "$kani_listed"; then
    echo "self-check: parse-formal did not trip on 0 Kani harnesses" >&2
    rm -f "$tmp"
    exit 1
  fi
  if bash "$0" check tlc "$tlc_listed"; then
    echo "self-check: parse-formal did not trip on 0 TLC specs" >&2
    rm -f "$tmp"
    exit 1
  fi
  rm -f "$tmp"
  echo "self-check: every guard trips on a zero count"
}

cmd=${1:-}
case "$cmd" in
  check)
    [[ $# -eq 3 ]] || usage
    check "$2" "$3"
    ;;
  self-check)
    self_check
    ;;
  parse-tests)
    [[ $# -eq 2 ]] || usage
    parse_tests "$2"
    ;;
  parse-formal)
    [[ $# -eq 2 ]] || usage
    parse_formal "$2"
    ;;
  parse-lint)
    [[ $# -eq 2 ]] || usage
    check lint "$2"
    ;;
  *)
    usage
    ;;
esac
