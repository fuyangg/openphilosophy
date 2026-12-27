"""Replay synthetic snapshots against temporary Cases and a maintained note."""

import json
import math
import subprocess
import tempfile
import time
from collections import Counter
from pathlib import Path

ARMS = ("none", "markdown", "search", "recall", "bigrams", "reference_evidence")
LIMIT = 5


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def cli(exe, db, *args, payload=None):
    proc = subprocess.run(
        [exe, "--db", db, *args],
        capture_output=True,
        check=False,
        input=compact(payload) if payload else None,
        text=True,
        encoding="utf-8",
        timeout=30,
    )
    if proc.returncode:
        raise RuntimeError(proc.stderr or proc.stdout)
    return json.loads(proc.stdout)["data"]


def bigrams(text):
    value = text.casefold()
    return Counter(value[i : i + 2] for i in range(len(value) - 1)) or Counter(value)


def rank(query, records):
    # Cosine over character bigram counts. Break ties newest first.
    q = bigrams(query)
    scored = []
    for key, content in records.items():
        v = Counter(content.casefold()) if len(query) == 1 else bigrams(content)
        dot = sum(q[k] * v[k] for k in q)
        if dot:
            scored.append((dot / math.hypot(*v.values()), key))
    return [key for _, key in sorted(scored, reverse=True)[:LIMIT]]


def excerpts(page, keys):
    for hit in page["hits"]:
        yield keys[hit["entry_id"]], hit["excerpt"]
        for link in hit.get("corrections", []):
            yield keys[link["entry_id"]], link["excerpt"]


def project(items, records, budget=None):
    # Apply the historical byte ceiling only when reproducing the old run.
    shown = {}
    size = 0
    for key, text in items:
        if not text or key in shown:
            continue
        line = f"- [{key}] {text}\n"
        if budget is not None:
            size += len(line.encode())
            if size > budget:
                break
        shown[key] = line
        if len(shown) == LIMIT:
            break
    full = [key for key, line in shown.items() if line == f"- [{key}] {records[key]}\n"]
    return {"context": "".join(shown.values()), "shown": list(shown), "full": full}


def read(arm, task, records, keys, note, legacy, current, db, case, budget=None):
    start = time.perf_counter()
    query = task["query"]
    if arm == "search":
        data = cli(legacy, db, "case", "search", case, "--query", query, "--limit", str(LIMIT))
        items = excerpts(data, keys)
    elif arm == "recall":
        payload = {"case_id": case, "task": query, "limit": LIMIT}
        if budget is not None:
            payload["budget_tokens"] = budget
        data = cli(current, db, "case", "recall", payload=payload)
        items = excerpts(data, keys)
    elif arm == "markdown":
        data = note.read_text(encoding="utf-8")
        items = [line.removeprefix("- [").split("] ", 1) for line in data.splitlines()]
    else:
        if arm == "bigrams":
            ids = rank(query, records)
        elif arm == "reference_evidence":
            ids = task["required"]
        else:
            ids = []
        data = [(key, records[key]) for key in ids]
        items = data
    row = project(items, records, budget)
    row["ms"] = (time.perf_counter() - start) * 1000
    row["response_bytes"] = (
        len((data if arm == "markdown" else compact(data)).encode()) if data else 0
    )
    return row


def replay(snapshots, current, legacy, budget=None):
    rows = []
    with tempfile.TemporaryDirectory() as root:
        db = Path(root) / "history.db"
        note = Path(root) / "MEMORY.md"
        case = cli(legacy, db, "case", "create", "--title", "Synthetic")["id"]
        records, ids = {}, {}
        for snapshot in snapshots:
            for key, content, *targets in snapshot["records"]:
                if key != f"{len(ids) + 1:02d}":
                    raise ValueError("expected consecutive evidence IDs")
                refs = [{"target_id": ids[t], "relation": "supersedes"} for t in targets]
                result = cli(
                    legacy,
                    db,
                    "entry",
                    "append",
                    payload={
                        "case_id": case,
                        "author": "fixture",
                        "kind": "finding",
                        "content": content,
                        "references": refs,
                    },
                )
                ids[key] = result["id"]
                records[key] = content
            keys = {value: key for key, value in ids.items()}
            note.write_text(
                "".join(f"- [{key}] {records[key]}\n" for key in snapshot["note"]), encoding="utf-8"
            )
            for task in snapshot["tasks"]:
                for arm in ARMS:
                    row = read(arm, task, records, keys, note, legacy, current, db, case, budget)
                    rows.append(dict(arm=arm, task=task["id"], **row))
    return rows
