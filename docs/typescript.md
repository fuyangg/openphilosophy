# TypeScript client

The package provides a typed Node.js client for `ophi` and the `ophi-mcp` executable. Install Node.js 22 or later and [the v0.2 CLI](cli.md), then build the package from the repository root:

```sh
npm --prefix packages/typescript ci
npm --prefix packages/typescript run build
```

Install the built package in your Node.js project with `npm install /absolute/path/to/openphilosophy/packages/typescript`.

```ts
import { randomUUID } from "node:crypto";
import { OphiClient } from "openphilosophy";

const client = new OphiClient({
  db: "/absolute/path/to/history.db",
  allowWrite: true,
});

const investigation = await client.createCase({
  title: "Casson invariant of +1 trefoil surgery",
  request_id: randomUUID(),
});

const request = {
  case_id: investigation.id,
  kind: "observation",
  content: "Under the stated surgery convention, the calculation gives 1.",
  author: "example",
  request_id: randomUUID(),
};
const entry = await client.appendEntry(request);
console.log(await client.getEntry(entry.id));
```

Keep the request and its `request_id` to retry after a lost response. The client defaults to read-only mode. Set `executable` if `ophi` is outside PATH. Methods also include `listCases`, `getCase`, and `getHistory`. List and history return `next_cursor`, which you pass back as `after` for the same query or Case.

Use `getCaseWithStatus(caseId)` to retrieve the latest published status and `has_newer_entries`. In write-enabled clients, `publishStatus` accepts the same payload as the MCP tool. Set `order: "newest_first"` in `getHistory` to read from the latest append and reuse that order on subsequent pages. These options require an updated CLI.

The client validates the protocol envelope and returns typed records. `OphiError.code` preserves CLI error codes, including `request_conflict`. The adapter supplies its own codes for transport failures such as `cli_unavailable` and `response_too_large`. CLI calls time out after 30 seconds. Responses are capped at 16 MiB. Use a smaller page if a history response exceeds that limit.
