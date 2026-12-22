"""Strangler compare: Python pilot vs Rust port, same inputs.

Historical evidence harness (see estate-registries docs/estate-metrics/
12-migration-evidence.md). The Python pilot was deleted after this
harness reported zero mismatches; to re-run it, restore the pilot from
estate-registries at the commit before the deletion.

Two comparisons, both with a recorded mismatch budget of zero:

1. render: for each pilot snapshot, the managed block produced by the
   Python gen_readme must equal the Rust `render readme` output.
2. collect: for the shared fixture corpus, the metrics both
   implementations emit (cargo.*, ci.*, security.*, workspace.*) must
   have equal names and values. The Rust port is a superset by design
   (docs/git/graph/size families), so extra Rust rows are listed, not
   counted as mismatches.

Exit 0 only when both comparisons are clean.
"""

import json
import os
import subprocess
import sys
import tempfile

HOME = os.path.expanduser("~")
PILOT = f"{HOME}/dev/src/github.com/WyattAu/estate-registries/tools/metrics"
RUST = "/fast/cargo-target-estate-metrics/release/estate-metrics"
ESTATE = f"{HOME}/dev/src/github.com/WyattAu"
FIX = f"{PILOT}/tests/fixtures"
NOW = "2026-12-21T12:00:00Z"
PILOTS = ["fetch-kit", "civil-date", "tape-kit"]

mismatches = []


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def render_compare():
    for repo in PILOTS:
        snap = f"{ESTATE}/{repo}/.estate/metrics/snapshot.json"
        if not os.path.isfile(snap):
            mismatches.append(f"render {repo}: snapshot missing")
            continue
        with open(f"{ESTATE}/{repo}/README.md") as fh:
            readme = fh.read()
        with tempfile.TemporaryDirectory() as td:
            py, rs = f"{td}/py.md", f"{td}/rs.md"
            open(py, "w").write(readme)
            open(rs, "w").write(readme)
            p = run([sys.executable, f"{PILOT}/gen_readme.py", py, "--snapshot", snap])
            r = run([RUST, "render", "readme", rs, "--snapshot", snap])
            if p.returncode or r.returncode:
                mismatches.append(f"render {repo}: exit py={p.returncode} rs={r.returncode}")
                continue
            a, b = open(py).read(), open(rs).read()
            print(f"render {repo}: {'EQUAL' if a == b else 'DIFF'}")
            if a != b:
                mismatches.append(f"render {repo}: outputs differ")


def collect_compare():
    py = run([
        sys.executable, f"{PILOT}/collect_all.py",
        "--repo", f"{FIX}/repo", "--slug", "WyattAu/fixture",
        "--crates-file", f"{FIX}/crates_io.json",
        "--runs-file", f"{FIX}/gh_runs.json",
        "--audit-file", f"{FIX}/audit.json",
        "--now", NOW,
    ], cwd=PILOT)
    rs = run([
        RUST, "collect", "all",
        "--repo", f"{FIX}/repo", "--slug", "WyattAu/fixture",
        "--crates-file", f"{FIX}/crates_io.json",
        "--runs-file", f"{FIX}/gh_runs.json",
        "--audit-file", f"{FIX}/audit.json",
        "--now", NOW,
    ], cwd=PILOT)
    if py.returncode or rs.returncode:
        mismatches.append(f"collect: exit py={py.returncode} rs={rs.returncode}: {py.stderr[:120]} {rs.stderr[:120]}")
        return
    pj, rj = json.loads(py.stdout), json.loads(rs.stdout)
    prow = {m["name"]: m["value"] for m in pj["data"]["metrics"]}
    rrow = {m["name"]: m["value"] for m in rj["data"]["metrics"]}
    shared = sorted(set(prow) & set(rrow))
    only_rust = sorted(set(rrow) - set(prow))
    diffs = [n for n in shared if prow[n] != rrow[n]]
    print(f"collect: {len(shared)} shared metrics, {len(diffs)} differ, rust-only: {only_rust}")
    for n in diffs:
        mismatches.append(f"collect {n}: py={prow[n]!r} rs={rrow[n]!r}")


render_compare()
collect_compare()
if mismatches:
    print("\nMISMATCHES:")
    for m in mismatches:
        print(" ", m)
    sys.exit(1)
print("\nEQUIVALENT: zero mismatches within the recorded budget")
