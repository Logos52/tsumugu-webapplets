#!/usr/bin/env bash
set -euo pipefail

under=$(git rev-parse HEAD)
base=${BASE_SHA:-}
head=${HEAD_SHA:-}
event=${EVENT_NAME:-unknown}
github_sha=${GITHUB_SHA:-}

if [[ -z "$base" ]]; then
  base=n/a
fi
if [[ -z "$head" ]]; then
  head=n/a
fi

{
  echo "### SHA under test"
  echo
  echo "- SHA under test: \`$under\`"
  echo "- base SHA: \`$base\`"
  echo "- head SHA: \`$head\`"
  echo "- event: \`$event\`"
  echo "- GITHUB_SHA: \`${github_sha:-n/a}\`"
} | if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then tee -a "$GITHUB_STEP_SUMMARY"; else cat; fi

echo "SHA under test: $under"
echo "base SHA: $base"
echo "head SHA: $head"

if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  {
    echo "sha_under_test=$under"
    echo "base_sha=$base"
    echo "head_sha=$head"
  } >>"$GITHUB_OUTPUT"
fi

if [[ "$event" == "pull_request" || "$event" == "merge_group" ]]; then
  if [[ -n "$github_sha" && "$under" != "$github_sha" ]]; then
    echo "checked out $under but GITHUB_SHA is $github_sha" >&2
    exit 1
  fi
fi

if [[ "$event" == "pull_request" && "$head" != "n/a" && "$under" == "$head" ]]; then
  echo "HEAD is the pull request head commit; expected the merge commit GitHub creates" >&2
  exit 1
fi
