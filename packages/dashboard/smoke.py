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
        assert len(info["cases"]) == 2 and info["references"] == 5 and info["authors"] == 2
        assert info["kinds"] == {"observation": 21, "case_status": 1, "lesson": 1, "check": 3}
        assert sum(info["days"].values()) == 26
        assert not request("/api/entries?case_id=" + other)["entries"]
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
