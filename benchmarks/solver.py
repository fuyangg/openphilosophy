"""The solver receives only opaque request IDs and rendered prompts."""

import json
import math
import random
import re
import subprocess

LETTERS = "ABC"


def requests(rows, tasks):
    cases = []
    for row in rows:
        task = tasks[row["task"]]
        for shift in range(3):
            order = LETTERS[shift:] + LETTERS[:shift]
            options = [
                f"{label}. {task['choices'][LETTERS.index(key)]}"
                for label, key in zip(LETTERS, order)
            ]
            prompt = (
                "Select the correct answer. In the notes, higher numbers are newer. "
                "Prefer the latest applicable evidence. Reply with A, B or C only.\n"
                f"Notes:\n{row['context']}Question: {task['question']}\n" + "\n".join(options)
            )
            cases.append((row, order, prompt))
    random.Random(51).shuffle(cases)
    return cases


def grade(cases, output, tasks):
    pending = dict(enumerate(cases))
    hashes = set()
    for line in output.splitlines():
        reply = json.loads(line)
        index = reply["id"]
        if type(index) is not int or index not in pending:
            raise ValueError("unknown or duplicate response ID")
        row, order, _ = pending.pop(index)
        for field in ("input", "output"):
            if type(reply[field]) is not int or reply[field] < 0:
                raise ValueError("invalid token count")
        if (
            type(reply["ms"]) not in (float, int)
            or not math.isfinite(reply["ms"])
            or reply["ms"] < 0
        ):
            raise ValueError("invalid duration")
        if not re.fullmatch("[0-9a-f]{64}", reply["sha256"]):
            raise ValueError("invalid model SHA-256")
        hashes.add(reply["sha256"])
        task = tasks[row["task"]]
        answer = reply["answer"]
        choice = order[LETTERS.index(answer)] if answer in list(LETTERS) else None
        row.setdefault("attempts", []).append(
            {
                "order": order,
                "choice": choice,
                "correct": choice == task["gold"],
                "input": reply["input"],
                "output": reply["output"],
                "ms": reply["ms"],
            }
        )
    if pending or len(hashes) != 1:
        raise ValueError("incomplete or mixed solver run")
    return hashes.pop()


def solve(command, rows, tasks):
    cases = requests(rows, tasks)
    payload = "".join(
        json.dumps({"id": i, "prompt": prompt}, ensure_ascii=False) + "\n"
        for i, (_, _, prompt) in enumerate(cases)
    )
    result = subprocess.run(
        command,
        input=payload,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        check=True,
        timeout=1800,
    )
    return grade(cases, result.stdout, tasks)
