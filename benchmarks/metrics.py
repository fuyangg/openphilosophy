"""Score delivery of evidence separately from answer correctness."""

import math
from collections import Counter
from statistics import mean

from .retrieval import ARMS


def ratio(n, d):
    return round(n / d, 3) if d else None


def outcomes(rows, tasks, baselines):
    trials = [(tasks[row["task"]], a) for row in rows for a in row["attempts"]]
    correct = sum(a["correct"] for _, a in trials)
    inputs = sum(a["input"] for _, a in trials)
    outputs = sum(a["output"] for _, a in trials)
    unrelated = [a["input"] + a["output"] for t, a in trials if t["group"] == "unrelated"]
    positions = Counter(
        "ABC"[a["order"].index(a["choice"])] if a["choice"] else "invalid" for _, a in trials
    )
    paired = {}
    for arm, baseline in baselines.items():
        wins = losses = 0
        for task, attempt in trials:
            previous = baseline[task["id"], attempt["order"]]
            wins += attempt["correct"] and not previous
            losses += previous and not attempt["correct"]
        paired[arm] = {"wins": wins, "losses": losses}

    def errors(label):
        eligible = [(t, a) for t, a in trials if label in t]
        return [sum(a["choice"] in list(t[label]) for t, a in eligible), len(eligible)]

    return {
        "correct": correct,
        "attempts": len(trials),
        "repeat": errors("mistake"),
        "stale": errors("stale"),
        "paired": paired,
        "positions": dict(positions),
        "input_tokens": inputs,
        "output_tokens": outputs,
        "tokens_per_correct": ratio(inputs + outputs, correct),
        "unrelated_mean_tokens": mean(unrelated) if unrelated else None,
    }


def summarize(rows, tasks):
    # Earlier v0.5.1 JSON traces used a different name for the same control.
    rows = [
        dict(row, arm="reference_evidence") if row["arm"] == "oracle" else row
        for row in rows
    ]
    baselines = {
        arm: {
            (r["task"], a["order"]): a["correct"]
            for r in rows
            if r["arm"] == arm
            for a in r.get("attempts", [])
        }
        for arm in ("markdown", "none")
    }
    summary = {}
    for arm in ARMS:
        group = [r for r in rows if r["arm"] == arm]
        times = sorted(r["ms"] for r in group)
        hits = needed = shown = fixes = revisions = 0
        missed = []
        for row in group:
            task = tasks[row["task"]]
            required = set(task["required"])
            visible = required.intersection(row["full"])
            hits += len(visible)
            needed += len(required)
            shown += len(row["shown"])
            if "stale" in task:
                fixes += len(visible)
                revisions += len(required)
            if required - visible:
                missed.append(task["id"])
        stats = {
            "evidence": [hits, needed],
            "corrections": [fixes, revisions],
            "precision": ratio(hits, shown),
            "missed": missed,
            "mean_context_bytes": round(mean(len(r["context"].encode()) for r in group), 1),
            "read_p95_ms": round(times[math.ceil(len(times) * 0.95) - 1], 3),
        }
        if baselines["none"]:
            stats.update(outcomes(group, tasks, baselines))
        summary[arm] = stats
    return summary


def report(summary):
    def pair(values):
        return "/".join(map(str, values))

    width = max(map(len, summary))
    print(f"{'arm':{width}} evidence@5  fixes   precision  context(B)  read p95(ms)  missed")
    for arm, s in summary.items():
        print(
            f"{arm:{width}} {pair(s['evidence']):11} {pair(s['corrections']):7} "
            f"{s['precision']!s:10} {s['mean_context_bytes']:10} {s['read_p95_ms']:13}  "
            f"{', '.join(s['missed'])}"
        )
    if "correct" not in summary["none"]:
        print("Retrieval only. No answers or model costs measured.")
        return
    print(f"{'arm':{width}} correct  repeat  stale   wins/losses vs markdown  tokens/correct")
    for arm, s in summary.items():
        md = s["paired"]["markdown"]
        delta = pair([md["wins"], md["losses"]])
        print(
            f"{arm:{width}} {s['correct']:2}/{s['attempts']:<5} {pair(s['repeat']):7} "
            f"{pair(s['stale']):7} {delta:24} {s['tokens_per_correct']}"
        )
