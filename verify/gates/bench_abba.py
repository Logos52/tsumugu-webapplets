#!/usr/bin/env python3
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ROUNDS = 5
TIME_LIMIT = 0.30
MEM_LIMIT = 0.10
BENCHES = ["fsrs_next", "fsrs_recall", "session_relearn", "pack_load"]


def run(cmd, cwd=None, env=None):
    return subprocess.run(cmd, cwd=cwd, env=env, check=True, text=True, capture_output=True)


def git(*args, cwd=ROOT):
    return run(["git", *args], cwd=cwd).stdout.strip()


def build(tree: Path, target: Path) -> Path:
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target)
    env["CARGO_PROFILE_RELEASE_LTO"] = "false"
    env["CARGO_PROFILE_RELEASE_CODEGEN_UNITS"] = "1"
    env["CARGO_PROFILE_RELEASE_OPT_LEVEL"] = "3"
    env["CARGO_PROFILE_RELEASE_INCREMENTAL"] = "false"
    env["RUSTFLAGS"] = f"--remap-path-prefix={tree}=/src -C codegen-units=1"
    subprocess.run(
        ["cargo", "build", "-p", "ts-bench", "--release", "--bin", "ts-bench"],
        cwd=tree,
        env=env,
        check=True,
    )
    binary = target / "release" / "ts-bench"
    if not binary.exists():
        raise SystemExit(f"missing bench binary {binary}")
    return binary


def measure(binary: Path) -> dict:
    out = {}
    for name in BENCHES:
        env = os.environ.copy()
        env["TS_PACKS_DIR"] = str(ROOT / "packs")
        timed = subprocess.run(
            ["/usr/bin/time", "-v", str(binary), "measure", name],
            check=True,
            text=True,
            capture_output=True,
            env=env,
        )
        ns = None
        rss = None
        for line in timed.stdout.splitlines():
            if line.startswith("bench="):
                parts = dict(p.split("=", 1) for p in line.split())
                ns = int(parts["ns"])
        for line in timed.stderr.splitlines():
            if "Maximum resident set size" in line:
                rss = int(line.rsplit(" ", 1)[-1])
        if ns is None or rss is None:
            raise SystemExit(f"could not parse measurement for {name}:\n{timed.stdout}\n{timed.stderr}")
        if ns <= 0:
            raise SystemExit(f"{name} reported 0 ns")
        out[name] = {"ns": ns, "rss_kb": rss}
    return out


def median(values):
    return statistics.median(values)


def pct(new, old):
    if old == 0:
        return 0.0
    return (new - old) / old


def summarize(label, samples):
    rows = []
    for name in BENCHES:
        times = [s[name]["ns"] for s in samples]
        mems = [s[name]["rss_kb"] for s in samples]
        rows.append((name, median(times), median(mems), min(times), max(times)))
    return rows


def write_summary(text: str):
    print(text)
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as fh:
            fh.write(text)
            if not text.endswith("\n"):
                fh.write("\n")


def copy_bench_crate(src_root: Path, dst_root: Path):
    src = src_root / "crates" / "ts-bench"
    dst = dst_root / "crates" / "ts-bench"
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(src, dst)


def main():
    start = time.time()
    base = os.environ.get("BASE_SHA") or ""
    if not base or base == "n/a" or set(base) == {"0"}:
        try:
            base = git("merge-base", "HEAD", "origin/main")
        except subprocess.CalledProcessError:
            base = git("rev-parse", "HEAD")

    head_bin_dir = ROOT / "target-abba-head"
    base_bin_dir = ROOT / "target-abba-base"
    head_bin = build(ROOT, head_bin_dir)

    listed = run([str(head_bin), "list"]).stdout.split()
    if listed != BENCHES:
        raise SystemExit(f"bench list mismatch: {listed}")

    work = Path(tempfile.mkdtemp(prefix="abba-base-"))
    base_tree = work / "base"
    try:
        subprocess.run(["git", "worktree", "add", "--detach", str(base_tree), base], cwd=ROOT, check=True)
        copy_bench_crate(ROOT, base_tree)
        base_has_crate = (base_tree / "crates" / "ts-sched").exists()
        if not base_has_crate:
            raise SystemExit("base tree is missing ts-sched")
        base_bin = build(base_tree, base_bin_dir)

        a_samples = []
        b_samples = []
        order = []
        for _ in range(ROUNDS):
            for side in ("A", "B", "B", "A"):
                binary = base_bin if side == "A" else head_bin
                sample = measure(binary)
                order.append(side)
                if side == "A":
                    a_samples.append(sample)
                else:
                    b_samples.append(sample)

        aa_first = []
        aa_second = []
        for _ in range(ROUNDS):
            for side in ("A", "B", "B", "A"):
                sample = measure(head_bin)
                if side == "A":
                    aa_first.append(sample)
                else:
                    aa_second.append(sample)

        measured = len(a_samples) * len(BENCHES) + len(b_samples) * len(BENCHES)
        if measured == 0:
            raise SystemExit("0 benches measured")

        lines = [
            "### ABBA bench gate",
            "",
            f"- rounds: {ROUNDS} of A B B A",
            f"- order: {' '.join(order)}",
            f"- time threshold: {TIME_LIMIT:.0%}",
            f"- memory threshold: {MEM_LIMIT:.0%}",
            f"- base SHA: `{base}`",
            "",
            "| bench | base median ns | head median ns | time delta | base median RSS KB | head median RSS KB | memory delta | A-vs-A time noise | A-vs-A memory noise |",
            "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
        ]
        failed = []
        noise_time = []
        noise_mem = []
        for name in BENCHES:
            a_ns = median([s[name]["ns"] for s in a_samples])
            b_ns = median([s[name]["ns"] for s in b_samples])
            a_rss = median([s[name]["rss_kb"] for s in a_samples])
            b_rss = median([s[name]["rss_kb"] for s in b_samples])
            aa_a_ns = median([s[name]["ns"] for s in aa_first])
            aa_b_ns = median([s[name]["ns"] for s in aa_second])
            aa_a_rss = median([s[name]["rss_kb"] for s in aa_first])
            aa_b_rss = median([s[name]["rss_kb"] for s in aa_second])
            dt = pct(b_ns, a_ns)
            dm = pct(b_rss, a_rss)
            nt = abs(pct(aa_b_ns, aa_a_ns))
            nm = abs(pct(aa_b_rss, aa_a_rss))
            noise_time.append(nt)
            noise_mem.append(nm)
            lines.append(
                f"| {name} | {a_ns:.0f} | {b_ns:.0f} | {dt:+.1%} | {a_rss:.0f} | {b_rss:.0f} | {dm:+.1%} | {nt:.1%} | {nm:.1%} |"
            )
            if dt > TIME_LIMIT:
                failed.append(f"{name} time regression {dt:.1%} exceeds {TIME_LIMIT:.0%}")
            if dm > MEM_LIMIT:
                failed.append(f"{name} memory regression {dm:.1%} exceeds {MEM_LIMIT:.0%}")

        elapsed = time.time() - start
        max_noise_t = max(noise_time) if noise_time else 0.0
        max_noise_m = max(noise_mem) if noise_mem else 0.0
        lines += [
            "",
            f"- benches measured: {measured}",
            f"- max A-vs-A time noise: {max_noise_t:.1%}",
            f"- max A-vs-A memory noise: {max_noise_m:.1%}",
            f"- wall time: {elapsed:.1f}s",
        ]
        write_summary("\n".join(lines) + "\n")

        Path("/tmp/benches-measured-count").write_text(str(measured), encoding="utf-8")
        if max_noise_t >= TIME_LIMIT:
            print(
                f"A-vs-A time noise {max_noise_t:.1%} is not below the {TIME_LIMIT:.0%} threshold",
                file=sys.stderr,
            )
            return 1
        if failed:
            for item in failed:
                print(item, file=sys.stderr)
            return 1
        print(f"bench gate passed in {elapsed:.1f}s")
        return 0
    finally:
        subprocess.run(["git", "worktree", "remove", "--force", str(base_tree)], cwd=ROOT)
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
