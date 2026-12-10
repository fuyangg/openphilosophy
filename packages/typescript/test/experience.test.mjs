import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { OphiClient, OphiError } from "../dist/client.js";
import { importExperience } from "../dist/experience.js";
import { call } from "../test-support/mcp.mjs";

const report = {
  schema_version: 1, repository: "github.com/example/project", task_id: "pr-7",
  commit_sha: "a".repeat(40), pull_request: 7,
  source: { kind: "codex-cloud", reference: "task-123" },
  observations: ["Scenario reproduced"], decisions: [], failed_attempts: [],
  verification_results: [], lessons_learned: [], openphilosophy_feedback: [],
};

test("offline import and scoped MCP share a receipt and cannot access a private Case", async () => {
  const directory = await mkdtemp(join(tmpdir(), "ophi-experience-"));
  const db = join(directory, "candidate.db");
  const local = new OphiClient({ db, allowWrite: true });
  const remote = new Client({ name: "experience-test", version: "1.0.0" });
  try {
    const target = await local.createCase({ title: "Project inbox" });
    const privateCase = await local.createCase({ title: "Private" });
    const secret = await local.appendEntry({
      case_id: privateCase.id, kind: "note", author: "local", content: "private memo",
    });
    const flags = ["--db", db];
    const cliTarget = ["--case", target.id, "--repository", report.repository];
    const path = join(directory, "report.json");
    await writeFile(path, JSON.stringify(report));
    const importer = fileURLToPath(new URL("../dist/import-experience.js", import.meta.url));
    const offline = async () => JSON.parse((await promisify(execFile)(process.execPath, [
      importer, ...flags, ...cliTarget, "--report", path,
    ])).stdout);
    await remote.connect(new StdioClientTransport({
      command: process.execPath,
      args: [fileURLToPath(new URL("../dist/mcp.js", import.meta.url)), ...flags,
        "--experience-case", target.id, "--experience-repository", report.repository],
    }));
    assert.deepEqual((await remote.listTools()).tools.map(tool => tool.name), ["ophi_import_experience"]);
    const reversed = Object.fromEntries(Object.entries(report).reverse());
    const [receipt, duplicate] = await Promise.all([
      offline(), call(remote, "ophi_import_experience", { report: reversed }),
    ]);
    assert.deepEqual(receipt, duplicate);
    assert.deepEqual(await offline(), receipt);
    assert.equal((await local.getHistory({ case_id: target.id })).entries.length, 1);
    assert.deepEqual(JSON.parse((await local.getEntry(receipt.entry_id)).content), report);
    for (const [name, args] of [
      ["ophi_list_cases", {}], ["ophi_get_case", { case_id: privateCase.id }],
      ["ophi_get_history", { case_id: privateCase.id }], ["ophi_get_entry", { entry_id: secret.id }],
      ["ophi_import_experience", { report: { ...report, case_id: privateCase.id } }],
      ["ophi_import_experience", { report: { ...report, repository: "github.com/example/other" } }],
      ["ophi_import_experience", { report: { ...report, commit_sha: "invalid" } }],
    ]) {
      assert.equal((await remote.callTool({ name, arguments: args })).isError, true);
    }
    assert.equal((await local.getHistory({ case_id: privateCase.id })).entries.length, 1);
    await writeFile(path, JSON.stringify({ ...report, schema_version: 2 }));
    await assert.rejects(offline);
    assert.equal((await local.getHistory({ case_id: target.id })).entries.length, 1);
  } finally {
    await remote.close();
    await rm(directory, { recursive: true, force: true });
  }
});

test("ambiguous failures retry the identical append payload; conflicts stop", async () => {
  const target = { repository: report.repository, caseId: "00000000-0000-0000-0000-000000000001" };
  const writes = [];
  const client = { async appendEntry(entry) {
    writes.push(entry);
    if (writes.length === 1) throw new OphiError("cli_failed", "Response lost");
    return { id: "prior-entry" };
  } };
  assert.equal((await importExperience(client, target, report)).entry_id, "prior-entry");
  assert.equal(writes.length, 2);
  assert.deepEqual(writes[0], writes[1]);
  let conflicts = 0;
  await assert.rejects(importExperience({ async appendEntry() {
    conflicts++;
    throw new OphiError("request_conflict", "Conflict");
  } }, target, report), { code: "request_conflict" });
  assert.equal(conflicts, 1);
});
