import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { mkdtemp, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { OphiClient } from "../dist/client.js";

const server = fileURLToPath(new URL("../dist/mcp.js", import.meta.url));
const readTools = ["ophi_list_cases", "ophi_get_case", "ophi_get_history", "ophi_get_entry"];

async function session(db, allowWrite, run) {
  const args = [server, "--db", db];
  if (allowWrite) args.push("--allow-write");
  const transport = new StdioClientTransport({ command: process.execPath, args });
  const client = new Client({ name: "ophi-integration-test", version: "0.2.0" });
  try {
    await client.connect(transport);
    return await run(client);
  } finally {
    await client.close();
  }
}

async function call(client, name, args = {}) {
  const result = await client.callTool({ name, arguments: args });
  assert.ifError(result.isError ? new Error(JSON.stringify(result.content)) : null);
  return result.structuredContent.data;
}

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
        [...readTools, "ophi_create_case", "ophi_append_entry"].sort());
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
