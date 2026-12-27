import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { mkdtemp, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { OphiClient } from "../dist/client.js";
import { call, session } from "../test-support/mcp.mjs";

const readTools = ["ophi_recall", "ophi_get_lesson", "ophi_search_entries", "ophi_list_cases", "ophi_get_case", "ophi_get_history", "ophi_get_entry"];

async function withDatabase(run) {
  const dir = await mkdtemp(join(tmpdir(), "ophi-mcp-"));
  try {
    await run(join(dir, "casson.db"));
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

test("read-only MCP advertises only reads and does not create a missing database", async () => {
  await withDatabase(async (db) => {
    await session(db, false, async (client) => {
      const { tools } = await client.listTools();
      assert.deepEqual(tools.map((tool) => tool.name).sort(), [...readTools].sort());
      const denied = await client.callTool({ name: "ophi_create_case", arguments: { title: "Blocked" } });
      assert.equal(denied.isError, true);
      const missing = await client.callTool({ name: "ophi_list_cases", arguments: {} });
      assert.equal(missing.isError, true);
    });
    await assert.rejects(stat(db), { code: "ENOENT" });
  });
});

test("a new MCP session resumes Casson by title and concurrent retries append once", async () => {
  await withDatabase(async (db) => {
    await session(db, true, async (client) => {
      const { tools } = await client.listTools();
      assert.deepEqual(tools.map((tool) => tool.name).sort(),
        [...readTools, "ophi_remember", "ophi_publish_lesson", "ophi_create_case", "ophi_append_entry", "ophi_publish_status"].sort());
      const creation = { title: "Casson invariant of +1 trefoil surgery", request_id: randomUUID() };
      const investigation = await call(client, "ophi_create_case", creation);
      assert.deepEqual(await call(client, "ophi_create_case", creation), investigation);
      await call(client, "ophi_create_case", { title: "Casson formula references" });
      await call(client, "ophi_create_case", { title: "Other topology notes" });
      const base = { case_id: investigation.id, author: "first-session" };
      const attempt = await call(client, "ophi_append_entry", {
        ...base, kind: "failed_attempt", content: "Delta''(1)=2, so lambda=2 (missing the factor 1/2).",
      });
      const correction = await call(client, "ophi_append_entry", {
        ...base, kind: "correction", content: "Apply lambda=Delta''(1)/2=1.",
        references: [{ target_id: attempt.id, relation: "supersedes" }],
      });
      await call(client, "ophi_append_entry", {
        ...base, kind: "proof_submitted",
        content: "For Delta(t)=t-1+t^(-1), the stated +1 surgery convention gives lambda=1.",
        references: [{ target_id: correction.id, relation: "uses" }],
      });
    });

    // Reconnect using only a keyword. No Case or Entry IDs pass between sessions.
    await session(db, true, async (client) => {
      let page = await call(client, "ophi_list_cases", { query: "cAsSoN", limit: 1 });
      assert.ok(page.next_cursor);
      const matches = [...page.cases];
      page = await call(client, "ophi_list_cases", { query: "cAsSoN", after: page.next_cursor, limit: 1 });
      matches.push(...page.cases);
      assert.equal(page.next_cursor, null);
      assert.equal(matches.length, 2);
      const match = matches.find(({ title }) => title.includes("trefoil"));
      assert.deepEqual(Object.keys(match).sort(), ["created_at", "id", "title"]);
      const investigation = await call(client, "ophi_get_case", { case_id: match.id });
      assert.equal(investigation.title, match.title);

      const first = await call(client, "ophi_get_history", { case_id: match.id, limit: 1 });
      const second = await call(client, "ophi_get_history", {
        case_id: match.id, limit: 1, after: first.next_cursor,
      });
      assert.ok(second.next_cursor);
      const third = await call(client, "ophi_get_history", {
        case_id: match.id, limit: 1, after: second.next_cursor,
      });
      assert.equal(third.next_cursor, null);
      const submission = third.entries[0];
      const correction = second.entries[0];
      assert.equal(submission.kind, "proof_submitted");
      assert.equal(submission.references[0].target_id, correction.id);
      assert.equal(correction.kind, "correction");
      const attempt = await call(client, "ophi_get_entry", {
        entry_id: correction.references.find(({ relation }) => relation === "supersedes").target_id,
      });
      assert.deepEqual(attempt, first.entries[0]);
      assert.equal(attempt.kind, "failed_attempt");

      const trefoil = [[1, 1], [0, -1], [-1, 1]];
      const secondDerivative = trefoil.reduce(
        (sum, [power, coefficient]) => sum + coefficient * power * (power - 1), 0,
      );
      assert.equal(secondDerivative, 2);
      assert.equal(secondDerivative / 2, 1);
      const verification = {
        case_id: match.id, kind: "verification", author: "second-session",
        content: "Arithmetic only: the trefoil Laurent polynomial gives Delta''(1)=2 and 2/2=1.",
        references: [{ target_id: submission.id, relation: "checks" }],
        request_id: randomUUID(),
      };
      const [saved, retried] = await Promise.all([
        call(client, "ophi_append_entry", verification),
        call(client, "ophi_append_entry", verification),
      ]);
      assert.deepEqual(retried, saved);

      const conflict = await client.callTool({
        name: "ophi_append_entry", arguments: { ...verification, content: "Different input" },
      });
      assert.equal(conflict.isError, true);
      assert.equal(conflict.structuredContent.error.code, "request_conflict");
      const history = await call(client, "ophi_get_history", { case_id: match.id });
      assert.deepEqual(history.entries, [attempt, correction, submission, saved]);
    });

    // Use the SDK without MCP against the same persistent history.
    const sdk = new OphiClient({ db });
    const matches = await sdk.listCases({ query: "Casson" });
    assert.equal(matches.cases.length, 2);
    await assert.rejects(sdk.createCase({ title: "Blocked by SDK" }), { code: "read_only" });
  });
});

test("resume from a published status and page newer history in append order reversed", async () => {
  await withDatabase(async (db) => {
    const title = "Single-round spectator view";
    const { caseId, status, published, later, newestCursor, evidence } = await session(db, true, async (client) => {
      const investigation = await call(client, "ophi_create_case", { title });
      const caseId = investigation.id;
      const getCase = { case_id: caseId };
      const append = (kind, content) => call(client, "ophi_append_entry", {
        ...getCase, kind, content, author: "first-session",
      });
      const merge = await append("verification", "Spectator view merged in PR #7");
      const ci = await append("verification", "Main branch CI passed");
      const review = await append("observation", "Upload quota still needs a follow-up");

      assert.deepEqual(await call(client, "ophi_get_case", getCase), investigation);
      assert.deepEqual(await call(client, "ophi_get_case", { ...getCase, include_status: true }), {
        ...investigation, current_status: null, has_newer_entries: false,
      });
      const status = {
        conclusions: [{ text: "Spectator view merged", entry_ids: [merge.id] }],
        completed: [{ text: "Main branch CI passed", entry_ids: [ci.id] }],
        open_items: [{ text: "Add upload quotas", entry_ids: [review.id] }],
      };
      const request = { ...getCase, author: "first-session", request_id: randomUUID(), status };
      const published = await call(client, "ophi_publish_status", request);
      assert.deepEqual(await call(client, "ophi_publish_status", request), published);
      const original = await call(client, "ophi_get_entry", { entry_id: published.entry_id });
      const evidence = [merge, ci, review];
      assert.deepEqual(original.references, evidence.map(({ id }) => ({ target_id: id, relation: "summarizes" })));
      const foreignCase = await call(client, "ophi_create_case", { title: "Other project" });
      const invalid = await client.callTool({ name: "ophi_publish_status", arguments: {
        ...request, request_id: randomUUID(), case_id: foreignCase.id,
      } });
      assert.equal(invalid.structuredContent.error.code, "invalid_reference");
      assert.equal((await call(client, "ophi_get_case", { ...getCase, include_status: true })).has_newer_entries, false);
      const first = await call(client, "ophi_get_history", { ...getCase, order: "newest_first", limit: 1 });
      assert.equal(first.entries[0].id, published.entry_id);
      const later = await append("observation", "Upload quota follow-up started");
      return { caseId, status, published, later, newestCursor: first.next_cursor, evidence };
    });

    await session(db, false, async (client) => {
      const { cases } = await call(client, "ophi_list_cases", { query: title });
      assert.deepEqual(cases.map((entry) => entry.title), [title]);
      const getCase = { case_id: cases[0].id };
      const state = await call(client, "ophi_get_case", { ...getCase, include_status: true });
      assert.deepEqual(state.current_status, { ...status, entry_id: published.entry_id, created_at: published.created_at });
      const { conclusions, completed, open_items } = state.current_status;
      const evidenceIds = [...conclusions, ...completed, ...open_items].flatMap(({ entry_ids }) => entry_ids);
      const originals = await Promise.all(evidenceIds.map((entry_id) => call(client, "ophi_get_entry", { entry_id })));
      assert.deepEqual(originals, evidence);
      assert.equal(state.has_newer_entries, true);
      const latest = await call(client, "ophi_get_history", { ...getCase, order: "newest_first", limit: 1 });
      assert.equal(latest.entries[0].id, later.id);
      const older = await call(client, "ophi_get_history", {
        ...getCase, order: "newest_first", after: newestCursor, limit: 3,
      });
      assert.deepEqual(older.entries, [...evidence].reverse());
      assert.equal(older.next_cursor, null);
      const wrongOrder = await client.callTool({ name: "ophi_get_history", arguments: {
        ...getCase, after: newestCursor,
      } });
      assert.equal(wrongOrder.structuredContent.error.code, "invalid_input");
    });

    await session(db, true, async (client) => {
      const replacement = { ...status, open_items: [{ text: "Quota follow-up started", entry_ids: [later.id] }] };
      const next = await call(client, "ophi_publish_status", {
        case_id: caseId, author: "second-session", status: replacement,
      });
      const state = await call(client, "ophi_get_case", { case_id: caseId, include_status: true });
      assert.deepEqual(state.current_status, next);
      assert.equal(state.has_newer_entries, false);
    });
  });
});

test("scoped search exposes only literal matches from the configured Case", async () => {
  await withDatabase(async (db) => {
    const writer = new OphiClient({ db, allowWrite: true });
    const allowed = await writer.createCase({ title: "allowed" });
    const other = await writer.createCase({ title: "other" });
    const input = { author: "tester", kind: "result", content: "数据库锁超时" };
    const entry = await writer.appendEntry({ ...input, case_id: allowed.id });
    await writer.appendEntry({ ...input, case_id: other.id });
    await session(db, false, async (client) => {
      assert.deepEqual((await client.listTools()).tools.map(t => t.name), ["ophi_search_entries"]);
      const args = { case_id: allowed.id, query: "超时" };
      const result = await call(client, "ophi_search_entries", args);
      assert.deepEqual(result.hits.map(h => h.entry_id), [entry.id]);
      for (const change of [{ case_id: other.id }, { limit: 11 }]) {
        const denied = await client.callTool({ name: "ophi_search_entries", arguments: { ...args, ...change } });
        assert.equal(denied.isError, true);
      }
    }, ["--search-case", allowed.id]);
  });
});

test("lessons preserve evidence, show challenges and recheck source grants on every session", async () => {
  await withDatabase(async (db) => {
    const writer = new OphiClient({ db, allowWrite: true });
    const { id: case_id } = await writer.createCase({ title: "pool" });
    const source = await writer.createCase({ title: "other" });
    const base = { case_id, author: "reporter" };
    const local = await writer.appendEntry({ ...base, kind: "failure", content: "lease timeout" });
    const foreign = await writer.appendEntry({
      ...base, case_id: source.id, kind: "experiment", content: "other project result",
    });
    const locator = { case_id: source.id, entry_id: foreign.id };
    const lesson = {
      statement: "Release the lease in finally",
      applies_when: "pool lease held by a handler",
      limitations: "saturation still possible",
      evidence_ids: [local.id],
      external_evidence: [locator],
    };
    const body = { ...base, lesson, request_id: randomUUID() };
    await assert.rejects(writer.publishLesson(body), { code: "invalid_input" });
    const allowed = new OphiClient({ db, allowWrite: true, evidenceCases: [source.id] });
    const second = await writer.appendEntry({ ...base, kind: "test", content: "second local record" });
    await assert.rejects(allowed.publishLesson({ ...body, lesson: {
      ...lesson, external_evidence: [{ ...locator, entry_id: second.id }],
    } }), { code: "not_found" });
    await assert.rejects(allowed.publishLesson({ ...body, lesson: {
      ...lesson, external_evidence: [{ ...locator, entry_id: local.id }],
    } }), { code: "invalid_input" });
    await assert.rejects(allowed.publishLesson({ ...body, lesson: {
      ...lesson, evidence_ids: [foreign.id], external_evidence: [],
    } }), { code: "invalid_reference" });
    await assert.rejects(allowed.publishLesson({ ...body, lesson: {
      ...lesson, supersedes: local.id,
    } }), { code: "invalid_input" });

    let original;
    await session(db, true, async (client) => {
      original = await call(client, "ophi_publish_lesson", body);
      assert.deepEqual(await call(client, "ophi_publish_lesson", body), original);
      assert.deepEqual(original.references, [{ relation: "based_on", target_id: local.id }]);
      assert.ok(!original.content.includes(foreign.content));
      const view = await call(client, "ophi_get_lesson", { case_id, entry_id: original.id });
      assert.equal(view.resolved_evidence[0].excerpt, foreign.content);
    }, ["--evidence-case", source.id]);

    await assert.rejects(writer.appendEntry({ ...base, kind: "lesson", content: original.content,
      references: original.references }), { code: "invalid_input" });
    const check = await writer.appendEntry({ ...base, kind: "verification", content: "test passes",
      references: [{ target_id: original.id, relation: "verifies" }] });
    const challenge = await writer.appendEntry({ ...base, kind: "counterexample", content: "burst still saturates",
      references: [{ target_id: original.id, relation: "contradicts" }] });
    const revised = await writer.publishLesson({ ...base, lesson: {
      ...lesson, statement: "Bound concurrency too", evidence_ids: [challenge.id],
      supersedes: original.id, external_evidence: [],
    } });
    await session(db, false, async (client) => {
      const view = await call(client, "ophi_get_lesson", { case_id, entry_id: original.id });
      assert.deepEqual(view.resolved_evidence, []);
      assert.deepEqual(view.follow_ups.map(link => [link.relation, link.entry_id]), [
        ["supersedes", revised.id], ["contradicts", challenge.id], ["verifies", check.id],
      ]);
      assert.deepEqual(await writer.getEntry(original.id), original);
      const hits = await writer.searchEntries({ case_id, query: "Release", kind: "lesson" });
      assert.deepEqual(hits.hits.map(h => h.entry_id), [original.id]);
      await assert.rejects(writer.getLesson(source.id, original.id), { code: "not_found" });
      const denied = await client.callTool({ name: "ophi_get_lesson", arguments: {
        case_id, entry_id: original.id, evidenceCases: [source.id],
      } });
      assert.equal(denied.isError, true);
    });
  });
});

test("a fresh reader gets the full handoff and its correction in one recall", async () => {
  await withDatabase(async (db) => {
    const report = "Pool lease leak\n" + "复现记录\n".repeat(100) + "Increasing the timeout failed.";
    const correction = "Cancellation\n" + "验证记录\n".repeat(40) + "Release both leases in finally.";
    const case_id = await session(db, true, async (remote) => {
      const { id } = await call(remote, "ophi_create_case", { title: "Pool" });
      const saved = await call(remote, "ophi_remember", {
        case_id: id, author: "debugger", batch_id: randomUUID(),
        changes: [{ kind: "handoff", content: report }],
      });
      await call(remote, "ophi_append_entry", {
        case_id: id, author: "reviewer", kind: "verification", content: correction,
        references: [{ target_id: saved.entry_ids[0], relation: "supersedes" }],
      });
      return id;
    });
    await session(db, false, async (remote) => {
      const page = await call(remote, "ophi_recall", { case_id, task: "pool" });
      assert.equal(page.hits.length, 1);
      assert.equal(page.hits[0].excerpt, report);
      assert.equal(page.hits[0].corrections[0].excerpt, correction);
      assert.equal(page.next_cursor, null);
    });
  });
});

test("remember and recall across sessions preserve corrections, budgets and write permissions", async () => {
  await withDatabase(async (db) => {
    const client = new OphiClient({db, executable: process.env.OPHI_CLI, allowWrite: true});
    const { id: case_id } = await client.createCase({ title: "Retry" });
    const batch = {
      case_id, author: "audit", batch_id: randomUUID(),
      changes: [
        {kind: "observation", content: "Retry once on disconnect"},
        {kind: "check", content: "Retry may duplicate the operation"},
      ],
      status_delta: {conclusions: [{text: "Check receipts", change_indices: [0, 1]}]},
    };
    const saved = await session(db, true, async (remote) => {
      assert.equal(remote.getServerVersion().version, "0.5.0-dev.1");
      return call(remote, "ophi_remember", batch);
    });
    assert.equal(saved.entry_ids.length, 2);
    assert.deepEqual(await client.remember(batch), saved);
    await assert.rejects(client.remember({...batch, author:"changed"}), {code:"request_conflict"});
    const correction = await client.appendEntry({
      case_id, author: "audit", kind: "correction", content: "Use an idempotency key",
      references: [{target_id: saved.entry_ids[0], relation:"supersedes"}],
    });
    const query = { case_id, task: "retry disconnect", limit: 1, budget_tokens: 512 };
    await session(db, false, async (remote) => {
      const first = await call(remote, "ophi_recall", query);
      assert.ok(Buffer.byteLength(JSON.stringify(first)) <= query.budget_tokens);
      assert.equal(first.status_id, saved.status_id);
      assert.equal(first.has_newer_entries, true);
      assert.equal(first.hits[0].entry_id, saved.entry_ids[0]);
      assert.equal(first.hits[0].corrections[0].entry_id, correction.id);
      assert.ok(first.next_cursor);
      const second = await call(remote, "ophi_recall", {...query, after:first.next_cursor});
      assert.equal(second.hits[0].entry_id, saved.entry_ids[1]);
      assert.equal(second.next_cursor, null);
      const denied = await remote.callTool({ name:"ophi_remember", arguments:batch });
      assert.equal(denied.isError, true);
      for (const change of [{budget_tokens:511},{after:"newest:1"},{task:" "},{unknown:true}]) {
        const bad = await remote.callTool({ name:"ophi_recall", arguments:{...query, ...change} });
        assert.equal(bad.isError, true);
      }
    });
    const read = new OphiClient({db, executable: process.env.OPHI_CLI});
    await assert.rejects(read.remember(batch), {code:"read_only"});
    assert.equal((await read.recall({...query, task:"absent"})).hits.length, 0);
    assert.equal((await client.getHistory({case_id})).entries.length, 4);
  });
});
