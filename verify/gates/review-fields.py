#!/usr/bin/env python3
import os
import re
import sys

REQUIRED = ("Your move", "Why safe or risky", "Proof", "Builder", "Reviewer", "Review round")


def field(body: str, name: str) -> str | None:
    pat = re.compile(rf"^{re.escape(name)}:\s*(.+?)\s*$", re.M)
    match = pat.search(body)
    if not match:
        return None
    value = match.group(1).strip()
    return value or None


def check(body: str) -> list[str]:
    errors = []
    values = {}
    for name in REQUIRED:
        value = field(body, name)
        if value is None:
            errors.append(f"missing field: {name}")
        else:
            values[name] = value
    builder = values.get("Builder")
    reviewer = values.get("Reviewer")
    if builder and reviewer and builder.casefold() == reviewer.casefold():
        errors.append("Reviewer must differ from Builder")
    round_raw = values.get("Review round")
    if round_raw is not None:
        if not re.fullmatch(r"[0-9]+", round_raw):
            errors.append("Review round must be an integer")
        elif int(round_raw) > 2:
            errors.append("Review round must be 2 or less")
        elif int(round_raw) < 1:
            errors.append("Review round must be 1 or 2")
    return errors


def self_check() -> int:
    good = "\n".join(
        [
            "Your move: land the gates",
            "Why safe or risky: files only (merging to main re-runs the Pages publish with unchanged site content)",
            "Proof: https://example.invalid/run",
            "Builder: builder-agent",
            "Reviewer: review-agent",
            "Review round: 1",
        ]
    )
    cases = [
        (good, True),
        (good.replace("Reviewer: review-agent", "Reviewer: builder-agent"), False),
        (good.replace("Review round: 1", "Review round: 3"), False),
        (good.replace("Proof: https://example.invalid/run\n", ""), False),
        (good.replace("Builder: builder-agent\n", ""), False),
    ]
    failed = 0
    for body, expect_ok in cases:
        errors = check(body)
        ok = not errors
        if ok != expect_ok:
            print(f"self-check failed for body:\n{body}\nerrors={errors}", file=sys.stderr)
            failed += 1
    if failed:
        return 1
    print("self-check: review field rules trip on bad bodies")
    return 0


def main() -> int:
    if len(sys.argv) == 2 and sys.argv[1] == "self-check":
        return self_check()
    body = os.environ.get("PR_BODY")
    if body is None and len(sys.argv) == 2:
        body = open(sys.argv[1], encoding="utf-8").read()
    if body is None:
        print("PR_BODY is required", file=sys.stderr)
        return 1
    errors = check(body)
    if errors:
        for err in errors:
            print(err, file=sys.stderr)
        return 1
    print("review fields ok")
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as fh:
            fh.write("### Review fields\n\n- required fields present\n- Reviewer differs from Builder\n- Review round is 2 or less\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
