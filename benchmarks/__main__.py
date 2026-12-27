"""Run the synthetic v0.5.1 benchmark from the repository root."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from .metrics import report, summarize
from .retrieval import LIMIT, replay
from .solver import solve

DATA = Path(__file__).with_name("tasks.json")


def version(exe):
    return subprocess.check_output([exe, "--version"], text=True, timeout=10).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="target/debug/ophi")
    parser.add_argument("--legacy", help="separate binary for seeding and case search")
    parser.add_argument("--out", type=Path, help="new JSON trace file")
    parser.add_argument(
        "--historical-800", dest="budget", action="store_const", const=800,
        help="reproduce the published 800-byte recall and prompt limits",
    )
    parser.add_argument(
        "--solver", nargs=argparse.REMAINDER, help="optional local command and args"
    )
    args = parser.parse_args()
    if args.solver == []:
        parser.error("expected a solver command")
    if args.out and args.out.exists():
        parser.error("output file already exists")
    legacy = args.legacy or args.cli
    data = DATA.read_bytes()
    snapshots = json.loads(data)
    tasks = {t["id"]: t for snapshot in snapshots for t in snapshot["tasks"]}
    run = {
        "suite": "0.5.1",
        "fixture_sha256": hashlib.sha256(data).hexdigest(),
        "search": version(legacy),
        "recall": version(args.cli),
        "budget": args.budget,
        "limit": LIMIT,
    }
    rows = replay(snapshots, args.cli, legacy, budget=args.budget)
    if args.solver:
        run["model_sha256"] = solve(args.solver, rows, tasks)
    stats = summarize(rows, tasks)
    if args.out:
        with args.out.open("x", encoding="utf-8") as output:
            json.dump(
                {"run": run, "summary": stats, "rows": rows}, output, ensure_ascii=False, indent=2
            )
            output.write("\n")
    print(run)
    report(stats)


if __name__ == "__main__":
    main()
