import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { casson } from "../../../examples/validation/casson.mjs";
import { pool } from "../../../examples/validation/pool.mjs";
import { call, session } from "../test-support/mcp.mjs";

const entryTitle = (entry) => entry.content.split("\n", 1)[0];

// Use only the keyword on reconnect. Existing pagination may return multiple title matches.
async function findCase(client, investigation) {
  let after;
  do {
    const page = await call(client, "ophi_list_cases", { query: investigation.query, limit: 1, after });
    const match = page.cases.find(({ title }) => title === investigation.title);
    if (match) return match;
    after = page.next_cursor;
  } while (after !== null);
  assert.fail(`Cannot find ${investigation.title}`);
}

async function readHistory(client, caseId) {
  const entries = [];
  const seen = new Set();
  let after;
  do {
    const page = await call(client, "ophi_get_history", { case_id: caseId, limit: 3, after });
    entries.push(...page.entries);
    after = page.next_cursor;
    assert.ok(!seen.has(after), "History cursors must advance");
    seen.add(after);
  } while (after !== null);
  return entries;
}

function writeRequest(entry) {
  const { case_id, kind, content, author, references } = entry;
  // The scenario supplies a stable operation key so the next process can retry it.
  const key = createHash("sha256").update(`validation:${case_id}:${entryTitle(entry)}`).digest("hex");
  return { case_id, kind, content, author, references, request_id: key };
}

async function checkError(client, request, code) {
  const result = await client.callTool({ name: "ophi_append_entry", arguments: request });
  assert.equal(result.isError, true);
  assert.equal(result.structuredContent.error.code, code);
}

test("long investigations survive ten write sessions and a separate read-only audit", async (t) => {
  const directory = await mkdtemp(join(tmpdir(), "ophi-investigations-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const db = join(directory, "investigations.db");
  // Keep original responses as the comparison oracle, separate from resume inputs.
  const originals = new Map();
  let retries = 0;

  for (const investigation of [casson, pool]) {
    const originalHistory = [];
    originals.set(investigation, originalHistory);
    for (const [index, stage] of investigation.stages.entries()) {
      await session(db, true, async (client) => {
        if (index === 0) {
          await call(client, "ophi_create_case", { title: investigation.title });
          await call(client, "ophi_create_case", { title: `${investigation.title} notes index` });
        }
        const found = await findCase(client, investigation);
        const { id: case_id } = await call(client, "ophi_get_case", { case_id: found.id });
        const history = await readHistory(client, case_id);
        assert.deepEqual(history, originalHistory, "Restart must preserve append order and all fields");

        if (history.length > 0) {
          const last = history.at(-1);
          const request = writeRequest(last);
          assert.deepEqual(await call(client, "ophi_append_entry", request), last);
          await checkError(client, { ...request, content: `${last.content}\nchanged input` }, "request_conflict");
          retries++;
        }

        const byTitle = new Map(history.map((entry) => [entryTitle(entry), entry]));
        for (const [title, kind, body, links = {}] of stage.run()) {
          assert.ok(!byTitle.has(title), `Duplicate scenario title: ${title}`);
          const references = [];
          for (const [relation, targets] of Object.entries(links)) {
            for (const target of targets) {
              assert.ok(byTitle.has(target), `Missing evidence: ${target}`);
              references.push({ target_id: byTitle.get(target).id, relation });
            }
          }
          const request = writeRequest({
            case_id, kind, content: `${title}\n${body}`, author: stage.author, references,
          });
          const saved = await call(client, "ophi_append_entry", request);
          assert.equal(saved.content, request.content);
          assert.equal(saved.case_id, case_id);
          assert.equal(saved.kind, kind);
          assert.equal(saved.author, stage.author);
          assert.deepEqual(saved.references, references);
          byTitle.set(title, saved);
          originalHistory.push(saved);
        }

        if (investigation === pool && index === 0) {
          const other = await findCase(client, casson);
          const target = (await readHistory(client, other.id))[0];
          await checkError(client, {
            case_id, kind: "evidence", author: stage.author,
            content: "Attempt to point directly to a record in the other investigation.",
            request_id: randomUUID(),
            references: [{ target_id: target.id, relation: "compares" }],
          }, "invalid_reference");
        }

        assert.deepEqual(await readHistory(client, case_id), originalHistory);
      });
    }
  }

  await session(db, false, async (client) => {
    const { tools } = await client.listTools();
    assert.equal(tools.length, 6);
    assert.equal(retries, 8);
    const bodyOnlyMatch = await call(client, "ophi_list_cases", { query: "held_after_drain" });
    assert.deepEqual(bodyOnlyMatch.cases, []);
    for (const [investigation, expected] of originals) {
      const found = await findCase(client, investigation);
      const history = await readHistory(client, found.id);
      const search = await call(client, "ophi_search_entries", { case_id: found.id, query: "held_after_drain" });
      assert.deepEqual(search.hits.map(hit => hit.entry_id),
        history.filter(entry => entry.content.includes("held_after_drain")).reverse().map(entry => entry.id));
      assert.equal(history.length, 20);
      assert.deepEqual(history, expected);

      const priorIds = new Set();
      let referenceCount = 0;
      for (const entry of history) {
        const original = await call(client, "ophi_get_entry", { entry_id: entry.id });
        assert.deepEqual(original, entry);
        assert.ok(!priorIds.has(entry.id));
        for (const { target_id } of original.references) {
          assert.ok(priorIds.has(target_id), "A reference must resolve to an earlier record in the Case");
          referenceCount++;
        }
        priorIds.add(entry.id);
      }

      const corrections = history.filter(({ kind }) => kind === "correction");
      assert.equal(corrections.length, investigation === casson ? 1 : 2);
      for (const correction of corrections) {
        const { target_id } = correction.references.find(({ relation }) => relation === "supersedes");
        const original = await call(client, "ophi_get_entry", { entry_id: target_id });
        assert.equal(original.kind, "hypothesis");
      }
      if (investigation === casson) {
        const verification = history.find((entry) => entryTitle(entry) === "Independent coefficient check");
        const submission = await call(client, "ophi_get_entry", { entry_id: verification.references[0].target_id });
        assert.equal(submission.kind, "proof_submitted");
      }
      t.diagnostic(`${investigation.title}: ${history.length} records, ${referenceCount} references, ${corrections.length} correction entries`);
    }
  });
});
