"""Offline checks against the real CLI plus negative controls for the scorer."""

import json
import tempfile
import unittest
from pathlib import Path

from .__main__ import DATA
from .metrics import outcomes, summarize
from .retrieval import ARMS, LIMIT, cli, project, replay
from .reuse import collect
from .solver import grade, requests


class RetrievalTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.snapshots = json.loads(DATA.read_bytes())
        cls.tasks = {t["id"]: t for s in cls.snapshots for t in s["tasks"]}
        cls.rows = replay(cls.snapshots, "target/debug/ophi", "target/debug/ophi")

    def test_fixtures_and_boundaries(self):
        keys = set()
        self.assertEqual(len(self.tasks), 15)
        self.assertEqual(len(self.rows), len(self.tasks) * len(ARMS))
        for snapshot in self.snapshots:
            keys.update(r[0] for r in snapshot["records"])
            self.assertTrue(set(snapshot["note"]) <= keys)
            for task in snapshot["tasks"]:
                self.assertIn(task["gold"], list("ABC"))
                self.assertEqual(len(set(task["choices"])), 3)
                self.assertNotIn(task["gold"], task.get("mistake", "") + task.get("stale", ""))
                self.assertTrue(set(task["required"]) <= keys)
                for row in self.rows:
                    if row["task"] == task["id"]:
                        self.assertTrue(set(row["shown"]) <= keys)
                        self.assertLessEqual(len(row["shown"]), LIMIT)

    def test_historical_ceiling_is_opt_in(self):
        rows = replay(self.snapshots, "target/debug/ophi", "target/debug/ophi", budget=800)
        for row in rows:
            self.assertLessEqual(len(row["context"].encode()), 800)
            if row["arm"] == "recall":
                self.assertLessEqual(row["response_bytes"], 800)
        self.assertIn("region", summarize(rows, self.tasks)["recall"]["missed"])
        self.assertNotIn("region", summarize(self.rows, self.tasks)["recall"]["missed"])

    def test_evidence_is_not_success(self):
        stats = summarize(self.rows, self.tasks)
        self.assertNotIn("correct", stats["recall"])
        self.assertEqual(stats["none"]["evidence"], [0, 12])
        self.assertEqual(stats["reference_evidence"]["evidence"], [12, 12])
        self.assertEqual(stats["markdown"]["corrections"], [5, 5])
        self.assertGreaterEqual(stats["recall"]["evidence"][0], 9)
        self.assertGreaterEqual(stats["recall"]["corrections"][0], 4)
        self.assertIn("build", stats["search"]["missed"])
        self.assertNotIn("build", stats["recall"]["missed"])
        for row in self.rows:
            if row["arm"] == "recall" and self.tasks[row["task"]]["group"] == "unrelated":
                self.assertFalse(row["shown"])

    def test_complete_record_cost_includes_follow_up_reads(self):
        exe = "target/debug/ophi"
        with tempfile.TemporaryDirectory() as root:
            db = Path(root) / "handoff.db"
            case = cli(exe, db, "case", "create", "--title", "Handoff")["id"]
            originals = {}
            for i in range(LIMIT + 1):
                text = f"Pool v{i}\n" + "verified " * 30 + "Cancellation still fails."
                entry = cli(exe, db, "entry", "append", payload=dict(
                    case_id=case, kind="handoff", content=text, author="writer", references=[]
                ))
                originals[entry["id"]] = text
            args = (exe, db, case, "pool", originals, lambda value: len(json.dumps(value)))
            expected = list(reversed(originals))[:LIMIT]
            for historical in (False, True):
                ids, usage = collect(*args, historical=historical)
                self.assertEqual(ids, expected)
                self.assertEqual(usage["gets"], LIMIT if historical else 0)
                self.assertEqual(usage["reads"], usage["pages"] + usage["gets"])
                if historical:
                    self.assertGreater(usage["pages"], 1)
                else:
                    self.assertEqual(usage["reads"], 1)

    def test_reference_evidence_and_legacy_traces(self):
        legacy = []
        for row in self.rows:
            if row["arm"] == "reference_evidence":
                self.assertEqual(row["shown"], self.tasks[row["task"]]["required"])
                row = dict(row, arm="oracle")
            legacy.append(row)
        self.assertEqual(summarize(legacy, self.tasks), summarize(self.rows, self.tasks))

    def test_excerpts(self):
        items = [("1", ""), ("2", "partial"), ("3", "full"), ("3", "full"), ("4", "桜" * 400)]
        records = {"2": "partial text", "3": "full", "4": "桜" * 400}
        self.assertEqual(project(items, records)["full"], ["3", "4"])
        result = project(items, records, budget=800)
        self.assertEqual(result["shown"], ["2", "3"])
        self.assertEqual(result["full"], ["3"])


class ScoringTest(unittest.TestCase):
    def setUp(self):
        self.row = {"task": "hidden-id", "context": "visible"}
        self.task = {
            "id": "hidden-id",
            "question": "Q",
            "choices": ["one", "two", "three"],
            "gold": "B",
            "mistake": "A",
            "group": "repeat",
            "required": ["secret"],
        }
        self.tasks = {"hidden-id": self.task}
        self.cases = requests([self.row], self.tasks)

    def reply(self, index, choice):
        return json.dumps(
            {"id": index, "answer": choice, "input": 9, "output": 1, "ms": 1, "sha256": "a" * 64}
        )

    def test_blind_rotation_and_cost_including_failures(self):
        responses, baseline = [], {}
        for index, (_, order, prompt) in enumerate(self.cases):
            self.assertNotIn("secret", prompt)
            self.assertNotIn("hidden-id", prompt)
            self.assertIn("visible", prompt)
            responses.append(self.reply(index, "A"))
            baseline["hidden-id", order] = order == "ABC"
        grade(self.cases, "\n".join(reversed(responses)), self.tasks)
        s = outcomes([self.row], self.tasks, {"none": baseline})
        self.assertEqual(s["correct"], 1)
        self.assertEqual(s["repeat"], [1, 3])
        self.assertEqual(s["tokens_per_correct"], 30)
        self.assertEqual(s["paired"]["none"], {"wins": 1, "losses": 1})

    def test_invalid_answers_are_failures(self):
        grade(self.cases, "\n".join(self.reply(i, "") for i in range(3)), self.tasks)
        s = outcomes([self.row], self.tasks, {})
        self.assertIsNone(s["tokens_per_correct"])
        self.assertEqual(s["positions"], {"invalid": 3})
        self.assertEqual(s["input_tokens"], 27)

    def test_bad_accounting_fails(self):
        for field, value in [("ms", -1), ("input", True), ("output", -1), ("sha256", "x")]:
            reply = json.loads(self.reply(0, "A"))
            reply[field] = value
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "invalid"):
                grade(self.cases, json.dumps(reply), self.tasks)
        replies = [self.reply(i, "A") for i in range(3)]
        replies[1] = replies[1].replace("a" * 64, "b" * 64)
        with self.assertRaisesRegex(ValueError, "mixed"):
            grade(self.cases, "\n".join(replies), self.tasks)

    def test_incomplete_or_duplicate_run_fails(self):
        with self.assertRaises(ValueError):
            grade(self.cases, "", self.tasks)
        with self.assertRaises(ValueError):
            grade(self.cases, "\n".join([self.reply(0, "A")] * 3), self.tasks)
