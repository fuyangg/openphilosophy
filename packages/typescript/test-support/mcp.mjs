import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const server = fileURLToPath(new URL("../dist/mcp.js", import.meta.url));

export async function session(db, allowWrite, run, extraArgs = []) {
  const installedServer = process.env.OPHI_MCP;
  const args = installedServer ? [] : [server];
  args.push("--db", db, ...extraArgs);
  if (process.env.OPHI_CLI) args.push("--ophi", process.env.OPHI_CLI);
  if (allowWrite) args.push("--allow-write");
  const transport = new StdioClientTransport({ command: installedServer || process.execPath, args });
  const client = new Client({ name: "ophi-integration-test", version: "0.2.0" });
  try {
    await client.connect(transport);
    return await run(client);
  } finally {
    await client.close();
  }
}

export async function call(client, name, args = {}) {
  const result = await client.callTool({ name, arguments: args });
  assert.ifError(result.isError ? new Error(JSON.stringify(result.content)) : null);
  return result.structuredContent.data;
}
