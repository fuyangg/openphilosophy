"""Compare JSON argument and result costs for the same scripted Case update."""
import argparse
import json
from pathlib import Path
import shutil
from statistics import mean
import subprocess
import tempfile
from uuid import uuid4

import tiktoken


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def run(cli, db, args, payload=None):
    result = subprocess.run([cli, "--db", db, *args], text=True, encoding="utf-8",
                            input=compact(payload), capture_output=True, check=True)
    return json.loads(result.stdout)["data"]


def seed(cli, db, term, size):
    case = run(cli, db, ["case", "create", "--title", term])["id"]

    def finding(text, refs):
        return run(cli, db, ["entry", "append"], dict(case_id=case, kind="finding",
                   author="seed", content=text, references=refs))["id"]

    first = finding(f"{term} — extend the deadline", [])
    fix = finding(f"{term} — release the lease on failure",
                  [dict(target_id=first, relation="supersedes")])
    completed = []
    for i in range(size):
        evidence = finding(f"Reproduce failure with {i+1} clients", [])
        completed.append(dict(text=f"Checked {term} with {i+1} clients", entry_ids=[evidence]))
        run(cli, db, ["case", "publish-status"], dict(case_id=case, author="seed",
            status=dict(completed=completed, conclusions=[], open_items=[])))
    return case, first, fix, completed


def measure(cli, db, fixture, term, batch, enc):
    case, first, fix, previous = fixture
    costs = []

    def call(args, params, stdin=True):
        output = run(cli, db, args, params if stdin else None)
        costs.append([len(enc.encode_ordinary(compact(v))) for v in (params, output)])
        return output

    changes = [dict(kind="test", content=f"Reproduced {term}"),
               dict(kind="verification", content="Both leases returned")]
    common = dict(case_id=case, author="agent")
    summary = "Confirmed the fix"
    if batch:
        page = call(["case", "recall"], dict(case_id=case, task=term))
        original = next(h for h in page["hits"] if h["entry_id"] == first)
        correction = original["corrections"][0]
        assert correction["entry_id"] == fix and correction["relation"] == "supersedes"
        assert "release the lease" in correction["excerpt"]
        result = call(["case", "remember"], dict(**common, batch_id=str(uuid4()), changes=changes,
                      status_delta=dict(completed=[dict(text=summary, change_indices=[0, 1])])))
        ids = result["entry_ids"]
    else:
        page = call(["case", "search", case, "--query", term, "--kind", "finding", "--limit", "2"],
                    dict(case_id=case, query=term, kind="finding", limit=2), False)
        correction, original = page["hits"]
        assert [correction["entry_id"], original["entry_id"]] == [fix, first]
        assert "release the lease" in correction["excerpt"]
        assert correction["references"] == [dict(target_id=first, relation="supersedes")]
        view = call(["case", "get", case, "--include-status"], dict(case_id=case, include_status=True), False)
        ids = [call(["entry", "append"], dict(**common, **change, request_id=str(uuid4())))["id"]
               for change in changes]
        status = view["current_status"] or dict(completed=[], conclusions=[], open_items=[])
        status["completed"].append(dict(text=summary, entry_ids=ids))
        call(["case", "publish-status"], dict(**common, request_id=str(uuid4()),
             status={k: status[k] for k in ("completed", "conclusions", "open_items")}))
    # Independent audit, outside the metered task.
    view = run(cli, db, ["case", "get", case, "--include-status"])
    assert view["current_status"]["completed"] == previous + [dict(text=summary, entry_ids=ids)]
    assert not view["has_newer_entries"]
    return len(costs), sum(c[1] for c in costs[:1 if batch else 2]), sum(map(sum, costs))


def markdown(path, fixture, term, enc, linked):
    # A small maintained note with links to the same original evidence.
    _, first, fix, previous = fixture
    if not linked:
        first, fix = "A", "B"
    notes = [f"# {term}", f"- {first} Extend the deadline",
             f"- {fix} Supersedes {first}: release the lease on failure"]
    for row in previous:
        link = f" ({row['entry_ids'][0]})" if linked else ""
        notes.append(f"- {row['text']}{link}")
    path.write_text("\n".join(notes) + "\n", encoding="utf-8")
    read = path.read_text(encoding="utf-8")
    assert first in read and fix in read and "release the lease" in read
    a, b = (uuid4(), uuid4()) if linked else ("C", "D")
    addition = (f"- {a} Reproduced {term}\n- {b} Both leases returned\n"
                f"- Confirmed the fix ({a}, {b})\n")
    with path.open("a", encoding="utf-8") as file:
        file.write(addition)
    assert path.read_text(encoding="utf-8") == read + addition
    tokens = len(enc.encode_ordinary(read))
    return 2, tokens, tokens + len(enc.encode_ordinary(addition))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("--baseline", type=Path, help="optional separate v0.4 executable")
    args = parser.parse_args()
    if not __debug__:
        parser.error("assertions must be enabled")
    base = args.baseline or args.cli
    enc = tiktoken.get_encoding("o200k_base")
    for size in (0, 8, 16):
        samples = [[], [], [], []]
        for term in ("timeout", "超时", "タイムアウト"):
            with tempfile.TemporaryDirectory() as tmp:
                db = Path(tmp) / "seed.db"
                fixture = seed(base, db, term, size)
                for i, linked in enumerate((True, False), 2):
                    samples[i].append(markdown(Path(tmp) / "MEMORY.md", fixture, term, enc, linked))
                for i, cli in enumerate((base, args.cli)):
                    copy = Path(tmp) / f"test{i}.db"
                    shutil.copyfile(db, copy)
                    samples[i].append(measure(cli, copy, fixture, term, bool(i), enc))
        old, new, note, short = [[round(mean(v)) for v in zip(*group)] for group in samples]
        print(f"{size} prior updates | calls, read tokens, all tokens | "
              f"legacy {old} | batch {new} | linked Markdown {note} | short Markdown {short} | reduction vs legacy {1 - new[2] / old[2]:.1%}")


if __name__ == "__main__":
    main()
