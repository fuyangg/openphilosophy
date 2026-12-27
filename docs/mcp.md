# Local MCP server

`ophi-mcp` connects any MCP client that supports stdio to one OpenPhilosophy database. It uses the same Rust CLI and record rules as a terminal session.

## Install from source

Use Node.js 24 for the CI-tested setup. The package supports Node.js 22 and newer. You also need Rust stable and a C compiler. From the repository root:

```sh
cargo install --path crates/ophi-cli --locked
npm --prefix packages/typescript ci
npm --prefix packages/typescript run build
npm pack ./packages/typescript
npm install --global ./openphilosophy-0.5.0-dev.1.tgz
```

Alternatively run `node /absolute/path/to/openphilosophy/packages/typescript/dist/mcp.js` after building. Run `ophi-mcp --help` to see the startup arguments.

Build and install both executables from the same revision, then reconnect your MCP client so it discovers the installed tools. To verify the exact executable paths you configured, run this command from a checkout of that revision after installing the TypeScript dependencies:

```sh
OPHI_MCP=/absolute/path/to/ophi-mcp OPHI_CLI=/absolute/path/to/ophi \
  node --test --test-name-pattern="resume from a published status" packages/typescript/test/mcp.test.mjs
```

The test uses a temporary database and launches separate MCP connections. It publishes a status, then starts a read-only connection that finds the Case by title and retrieves the status and its referenced entries.

## Configure a client

Set the command and arguments in your MCP client's configuration. For clients that use an `mcpServers` JSON object:

```json
{
  "mcpServers": {
    "openphilosophy": {
      "command": "ophi-mcp",
      "args": ["--db", "/absolute/path/to/history.db"]
    }
  }
}
```

Use `--ophi /absolute/path/to/ophi` if the MCP process cannot find the CLI on its PATH. Initialize a new database with `ophi --db /absolute/path/to/history.db case create --title "First investigation"`. In read-only mode, the database must already exist.

Add `--allow-write` to enable Case creation, Entry append, status and lesson publication, and batch writes in the configured database. Stored records are evidence whose claims should be checked in context. For a client that starts outside your shell, set its command to the absolute Node.js 24 executable and make the installed `ophi-mcp` path its first argument.

For cloud ingestion, use `--experience-case UUID` and `--experience-repository github.com/owner/repo` together. This mode exposes only `ophi_import_experience` and is mutually exclusive with `--allow-write`.

## Tools

Use `--search-case UUID` to expose only `ophi_search_entries` for that Case. This mode excludes writes and experience import. Ordinary mode trusts the client with the entire database.


| Tool | Inputs | Result |
| --- | --- | --- |
| [`ophi_recall`](../spec/v0.5.md#recall) | `case_id`, `task`, optional `limit`, `after`, `budget_tokens` | Full text and direct corrections by default. Supply `budget_tokens` only for compact excerpts. |
| [`ophi_remember`](../spec/v0.5.md#remember) | `case_id`, `batch_id` UUID, `author`, `changes`, optional `status_delta` | Atomic batch receipt. Requires write access. |
| `ophi_search_entries` | `case_id`, `query`, optional `kind`, `limit` | Up to 10 literal hits, newest first, plus index state. |
| `ophi_get_lesson` | `case_id`, `entry_id` | Lesson, follow-ups and explicitly enabled external evidence. |
| `ophi_publish_lesson` | `case_id`, `author`, `lesson`, optional `request_id` | Original lesson Entry. Requires write access. |
| `ophi_list_cases` | Optional `query`, `after`, `limit` | Case summaries and `next_cursor`. When paginating, keep the same query. |
| `ophi_get_case` | `case_id`, optional `include_status` | Case metadata and, when requested, the latest published status with evidence IDs. |
| `ophi_get_history` | `case_id`, optional `after`, `limit`, `order` | Entries and `next_cursor`. Use the same Case and order on the next page. |
| `ophi_get_entry` | `entry_id` | Original Entry, including its reference IDs |
| `ophi_create_case` | `title`, optional `request_id` | Persisted Case. Available with write access. |
| `ophi_append_entry` | `case_id`, `kind`, `content`, `author`, optional `references` and `request_id` | Persisted Entry. Available with write access. |
| `ophi_publish_status` | `case_id`, `author`, `status`, optional `request_id` | Appended status with its Entry ID and timestamp. Available with write access. |

The Case list defaults to 20 items and allows up to 100. Omit `query` to list all Cases. History defaults to 5 items and accepts 1 to 10. Its default order is `oldest_first`. Use `newest_first` to see the latest appends, and send that same order with each subsequent cursor. Follow a reference using `ophi_get_entry` with its `target_id`.

Successful tool calls return structured content with a `data` field. Operation failures carry `isError` and a structured `error` with `code` and `message`. Invalid tool names or arguments may be rejected by the MCP layer before an operation runs.

Use a fresh `batch_id` UUID for each new `ophi_remember` batch and keep it for identical retries. For individual writes, generate a fresh `request_id` such as a UUID. Retry with the same ID and payload if the response is lost. A successful retry returns the original record, including its ID and timestamp. Reusing the ID for different valid input returns `request_conflict`. Omitting it makes each successful call a new write. See the [v0.2 protocol additions](../spec/v0.2.md).

## Resume an investigation

Call `ophi_get_case` with `include_status: true` to read `current_status`. Each conclusion, completed item, and open item includes the IDs of its supporting entries. A `null` status means the Case has no published status. If `has_newer_entries` is true, read the latest history before relying on the status.

Use `ophi_publish_status` after a meaningful update. Supply the complete status with `conclusions`, `completed`, and `open_items` arrays. Each item contains `text` and `entry_ids` citing earlier entries in the same Case. Use empty arrays for sections with no items. Publishing appends an Entry and earlier statuses stay available by ID.

Run the [Casson example](../examples/mathematics/README.md) with `--db /absolute/path/to/history.db`. In a new MCP session, search for `Casson`, page through the Case history, and follow the correction's `supersedes` reference. In a session with writes enabled, append a `verification` Entry that cites the submission and describes the exact scope of the check.

`npm test` in `packages/typescript` runs a two-session version of this workflow against the real CLI. Put the matching `ophi` binary on PATH first.

For direct Node.js use of the same adapter, see the [TypeScript client guide](typescript.md).

For cloud-task handoff and the project-scoped write-only stdio mode, see [Cloud development experience](cloud-experience.md).

## Lesson evidence

In ordinary mode, repeat `--evidence-case UUID` for each permitted external lesson source. The host controls these flags. They govern linking and resolution through the [lesson tools](../spec/v0.4.md). Ordinary mode still has database-wide read access. Use a dedicated database or the restricted search or import modes for clients with narrower access.
