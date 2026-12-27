"""Black-box test of the packaged HTTP server. Uses a private temporary DB."""
from hashlib import sha256
import http.client
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def check(exe, db):
    def cli(*args, payload=None):
        output = subprocess.check_output(
            [exe, "--db", db, *args], input=json.dumps(payload).encode()
        )
        return json.loads(output)["data"]

    missing = subprocess.run([exe, "--db", db, "dashboard"], capture_output=True, timeout=5)
    assert missing.returncode and not db.exists()
    case = cli("case", "create", "--title", "Proof")["id"]
    other = cli("case", "create", "--title", "Empty")["id"]
    for n in range(21):
        record = cli("entry", "append", payload={
            "author": "test", "case_id": case, "content": f"字面 %_ {n}", "kind": "observation"
        })
    item = {"text": "Conclusion", "entry_ids": [record["id"]]}
    cli("case", "publish-status", payload={
        "case_id": case, "author": "agent",
        "status": {"conclusions": [item], "completed": [], "open_items": []},
    })
    lesson = cli("case", "publish-lesson", payload={
        "case_id": case, "author": "agent",
        "lesson": {"statement": "Check", "applies_when": "Local", "limitations": "One run",
                   "evidence_ids": [record["id"]]},
    })
    for relation in ["verifies", "contradicts", "supersedes"]:
        cli("entry", "append", payload={
            "case_id": case, "author": "test", "kind": "check", "content": relation,
            "references": [{"target_id": lesson["id"], "relation": relation}],
        })
    # Later publications replace, rather than accumulate, the visible tasks.
    for title in ["A", "B"]:
        extra = cli("case", "create", "--title", title)["id"]
        source = cli("entry", "append", payload={
            "author": "test", "case_id": extra, "kind": "observation", "content": title,
        })["id"]
        for labels in [["obsolete"], [f"{title} %_ {i}" for i in range(11)]]:
            tasks = [{"text": text, "entry_ids": [source]} for text in labels]
            cli("case", "publish-status", payload={
                "case_id": extra, "author": "agent",
                "status": {"conclusions": [], "completed": [{"text": title, "entry_ids": [source]}],
                           "open_items": tasks},
            })
    before = sha256(db.read_bytes()).digest()
    server = subprocess.Popen([exe, "--db", db, "dashboard", "--port", "0"], stderr=subprocess.PIPE)
    try:
        port = int(re.search(rb"127\.0\.0\.1:(\d+)", server.stderr.readline())[1])

        def request(path, code=200, *, method="GET", headers=None):
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
            try:
                conn.request(method, path, headers={"X-Ophi": "1"} if headers is None else headers)
                response = conn.getresponse()
                assert response.status == code, (path, response.status)
                body = response.read()
                if code == 200:
                    assert response.getheader("cache-control") == "no-store"
                    return json.loads(body) if path.startswith("/api/") else body
            finally:
                conn.close()

        assert b"/app.js" in request("/") and request("/app.js") and request("/app.css")
        request("/api/overview", 403, headers={})
        request("/api/entries", 403, headers={"Host": "untrusted.example", "X-Ophi": "1"})
        request("/api/entries", 403, headers={"Sec-Fetch-Site": "cross-site", "X-Ophi": "1"})
        request("/api/entries", 405, method="POST")
        request("/api/entries?before=invalid", 400)
        summary = request("/api/overview?case_id=" + case)
        assert summary["selected"]["current_status"]["conclusions"] == [item]
        info = summary["overview"]
        assert len(info["cases"]) == 4 and info["references"] == 5 and info["authors"] == 2
        assert info["kinds"] == {"observation": 21, "case_status": 1, "lesson": 1, "check": 3}
        assert sum(info["days"].values()) == 26
        assert not request("/api/entries?case_id=" + other)["entries"]
        progress = {c["id"]: c["progress"] for c in info["cases"]}
        assert progress[other] is None and progress[case]["has_newer_entries"]
        assert progress[case]["conclusions"] == 1 and progress[case]["open_items"] == 0
        assert not progress[extra]["has_newer_entries"]
        assert progress[extra]["completed"] == 1 and progress[extra]["open_items"] == 11
        tasks = "/api/tasks?section=open_items"
        request(tasks, 403, headers={})
        request(tasks, 405, method="POST")
        request(tasks + "&offset=-1", 400)
        request(tasks + "&q=" + "x" * 513, 400)
        request("/api/tasks?section=unknown", 400)
        first = request(tasks)
        assert len(first["items"]) == first["next_offset"] == 20
        assert first["items"][0] == {"text": "B %_ 0", "entry_ids": [source],
                                     "case_id": extra, "status_id": progress[extra]["entry_id"]}
        last = request(tasks + "&offset=20")
        assert [x["text"] for x in last["items"]] == ["A %_ 9", "A %_ 10"]
        assert last["next_offset"] is None
        assert not request(tasks + "&q=obsolete")["items"]
        assert not request(tasks + "&q=b")["items"]
        scoped = request(tasks + "&q=%25_%201&case_id=" + extra)
        assert [x["text"] for x in scoped["items"]] == ["B %_ 1", "B %_ 10"]
        assert len(request("/api/tasks?section=completed")["items"]) == 2
        assert request("/api/tasks?section=conclusions")["items"][0]["entry_ids"] == item["entry_ids"]
        path = "/api/entries?kind=observation&q=%25_&case_id=" + case
        page = request(path)
        assert len(page["entries"]) == 20 and page["entries"][0]["id"] == record["id"]
        last = request(path + "&before=" + page["next_cursor"])
        assert last["next_cursor"] is None and len(last["entries"]) == 1
        assert last["entries"][0]["preview"] == "字面 %_ 0"
        graph = request("/api/entries/" + lesson["id"])
        assert graph["entry"] == lesson and graph["lesson"]["limitations"] == "One run"
        assert [r["id"] for r in graph["sources"]] == [record["id"]]
        assert [r["relation"] for r in graph["follow_ups"]] == [
            "supersedes", "contradicts", "verifies"
        ]
        original = request("/api/entries/" + record["id"])
        assert original["entry"] == record and original["lesson"] is None
        assert [r["relation"] for r in original["follow_ups"]] == ["based_on", "summarizes"]
    finally:
        server.terminate()
        server.wait(timeout=5)
    assert before == sha256(db.read_bytes()).digest()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(sys.argv[1], Path(directory) / "test.db")
