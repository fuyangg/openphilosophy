"""Measure calls and JSON tokens to retrieve identical complete Django issue titles."""

import argparse
import hashlib
import re
import tempfile
from collections import Counter
from itertools import groupby
from pathlib import Path

from .retrieval import LIMIT, cli, compact

DIGEST = "a45b1fe4e2f0c8390b2b2938ac83e92ed5979000856808f3679c07812e9e6dcd"
STOP = set("in on to with of an a for as by is not are the from if and or when it be at that using".split())


def query(title):
    words = re.findall("[a-z_][a-z_0-9]*", title.lower())
    terms = list(dict.fromkeys(w for w in words if w not in STOP and len(w) <= 64))[:8]
    return " ".join(terms)


def collect(exe, db, case, task, originals, cost, *, historical):
    ids = []
    counts = Counter()
    after = None
    while len(ids) < LIMIT:
        request = dict(case_id=case, task=task, limit=LIMIT - len(ids))
        if historical:
            request["budget_tokens"] = 800
        if after:
            request["after"] = after
        page = cli(exe, db, "case", "recall", payload=request)
        counts["pages"] += 1
        counts["read_tokens"] += cost(request) + cost(page)
        for hit in page["hits"]:
            key = hit["entry_id"]
            # Give compact mode perfect knowledge of when an extra read is needed.
            if historical and hit["excerpt"] != originals[key]:
                entry = cli(exe, db, "entry", "get", key)
                counts["gets"] += 1
                counts["read_tokens"] += cost({"entry_id": key}) + cost(entry)
                text = entry["content"]
            else:
                text = hit["excerpt"]
            if text != originals[key] or key in ids:
                raise ValueError("incomplete or repeated record")
            ids.append(key)
        after = page["next_cursor"]
        if not after:
            break
        if not page["hits"]:
            raise ValueError("cursor without progress")
    counts["reads"] = counts["pages"] + counts["gets"]
    counts["queries"] = 1
    return ids, counts


def main():
    import duckdb
    import tiktoken

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("parquet", type=Path)
    parser.add_argument("--cli", default="target/debug/ophi")
    args = parser.parse_args()
    if hashlib.sha256(args.parquet.read_bytes()).hexdigest() != DIGEST:
        parser.error("expected the pinned SWE-bench Verified test parquet")
    rows = duckdb.execute(
        """SELECT created_at, problem_statement FROM read_parquet(?)
           WHERE repo='django/django' ORDER BY created_at, instance_id""",
        [str(args.parquet)],
    ).fetchall()
    enc = tiktoken.get_encoding("o200k_base")

    def cost(value):
        return len(enc.encode_ordinary(compact(value)))

    totals = {"compact": Counter(gets=0), "full": Counter(gets=0)}
    originals = {}
    writes = 0
    with tempfile.TemporaryDirectory() as root:
        db = Path(root) / "history.db"
        case = cli(args.cli, db, "case", "create", "--title", "Django")["id"]
        for _, batch in groupby(rows, key=lambda row: row[0]):
            titles = [text.strip().splitlines()[0] for _, text in batch]
            for title in titles:
                results = {}
                for arm, counts in totals.items():
                    ids, usage = collect(
                        args.cli, db, case, query(title), originals, cost, historical=arm == "compact"
                    )
                    results[arm] = ids
                    counts.update(usage)
                if results["compact"] != results["full"]:
                    raise ValueError("retrieval order or membership changed")
            # All queries for a timestamp precede all writes for that timestamp.
            for title in titles:
                request = dict(case_id=case, author="fixture", kind="issue", content=title, references=[])
                saved = cli(args.cli, db, "entry", "append", payload=request)
                originals[saved["id"]] = title
                writes += cost(request) + cost(saved)
    for arm, counts in totals.items():
        print(arm, dict(counts, write_tokens=writes, total_tokens=writes + counts["read_tokens"]))


if __name__ == "__main__":
    main()
