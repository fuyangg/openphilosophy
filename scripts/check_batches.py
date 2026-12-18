"""Check Batch.tla and replay every complete trace on a temporary SQLite DB."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from urllib.request import urlopen
from uuid import UUID

ROOT = Path(__file__).resolve().parents[1]
URL = "https://github.com/tlaplus/tlaplus/releases/download/v1.8.0/tla2tools.jar"
SHA256 = "b6cd3c359d6b9f5ee8af6699fb8e0e87606cbbff644954fbe79fd8f4b68da6f7"


def replay(cli, db, trace):
    def run(*args, data=None, error=None):
        result = subprocess.run([cli, "--db", db, "case", *args],
                                input=json.dumps(data), text=True, capture_output=True)
        if error:
            assert result.returncode == 1 and json.loads(result.stderr)["error"]["code"] == error
            return None
        assert result.returncode == 0, result.stderr
        return json.loads(result.stdout)["data"]

    case = run("create", "--title", "batch")["id"]
    saved = {}
    for step in trace["steps"]:
        cmd, outcome = step["cmd"], step["outcome"]
        batch = dict(batch_id=str(UUID(int=cmd["key"])), case_id=case, author="test",
                     changes=[dict(kind=k, content=cmd["body"]) for k in ("observation", "test")])
        if cmd["delta"] != "none":
            index = 2 if cmd["delta"] == "invalid" else 1
            batch["status_delta"] = dict(completed=[dict(text=cmd["body"], change_indices=[index])])
        if outcome == "commit":
            assert cmd["key"] not in saved
            saved[cmd["key"]] = run("remember", data=batch)
        elif outcome == "replay":
            assert run("remember", data=batch) == saved[cmd["key"]]
        else:
            run("remember", data=batch, error=outcome)
    entries = run("history", case)["entries"]
    assert [e["kind"] for e in entries] == trace["kinds"]
    view = run("get", case, "--include-status")
    status = view["current_status"]
    completed = (status or {}).get("completed", [])
    assert [item["text"] for item in completed] == trace["completed"]
    updates = [result for result in saved.values() if result["status_id"]]
    assert [item["entry_ids"] for item in completed] == [[r["entry_ids"][1]] for r in updates]
    assert (status or {}).get("entry_id") == (updates[-1]["status_id"] if updates else None)
    assert view["has_newer_entries"] == bool(updates and entries[-1]["kind"] != "case_status")


def main():
    if not __debug__:
        raise SystemExit("Run without Python optimization so assertions are active")
    cli = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        jar = work / "tla2tools.jar"
        if os.environ.get("TLA2TOOLS_JAR"):
            shutil.copyfile(os.environ["TLA2TOOLS_JAR"], jar)
        else:
            with urlopen(URL, timeout=60) as response:
                jar.write_bytes(response.read())
        if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA256:
            raise SystemExit("Unexpected SHA-256 for tla2tools.jar v1.8.0")
        for name in ("Batch.tla", "Batch.cfg"):
            shutil.copyfile(ROOT / "spec/tla" / name, work / name)
        output = work / "traces"
        subprocess.run(["java", "-XX:+UseParallelGC", "-Xmx512m", "-cp", jar, "tlc2.TLC",
                        "-workers", "1", "-userFile", output, "Batch"], cwd=work, check=True)
        seen = set()
        for i, line in enumerate(output.read_text().splitlines()):
            trace = json.loads(json.loads(line))
            try:
                replay(cli, work / f"{i}.db", trace)
            except Exception:
                print("Failing trace", trace, file=sys.stderr)
                raise
            seen.add(json.dumps([step["cmd"] for step in trace["steps"]], sort_keys=True))
        assert len(seen) == 5 ** 3
        print(len(seen), "TLC batch traces replayed")


if __name__ == "__main__":
    main()
