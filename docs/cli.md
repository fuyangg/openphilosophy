# CLI Guide

`ophi` stores an investigation in a local SQLite file. The database defaults to `ophi.db` in the current directory. Use `--db` explicitly when moving between sessions; its parent directory must already exist.

## Install

From the repository root, with Rust stable and a C compiler installed:

```bash
cargo install --path crates/ophi-cli --locked
```

For development, `cargo run --bin ophi -- --help` runs the same CLI without installing it.

See [recording and reusing findings](../spec/v0.5.md) for `case recall` and `case remember` with JSON on stdin.

## Find a Case from an earlier session

```bash
ophi --db ./ophi.db --read-only case list --query Casson --limit 20
```

Each result contains `id`, `title`, and `created_at`. Use `data.next_cursor` as `--after` with the same query for the next page. Search matches a literal substring and ignores ASCII letter case. Use `--read-only` when the database already exists and you want to avoid creation or migration.

## Create and retrieve a Case

```bash
ophi --db ./ophi.db case create --title "Investigate a conjecture"
```

Alternatively, supply JSON on stdin:

```bash
printf '%s' '{"title":"Investigate a conjecture"}' | ophi --db ./ophi.db case create
```

Copy `data.id` from the result. Retrieve the Case with:

```bash
ophi --db ./ophi.db case get <case-id>
```

Use `case get <case-id> --include-status` to include the latest published status. Pipe a JSON object with `case_id`, `author`, `status`, and optional `request_id` into `case publish-status`. The `status` object contains `conclusions`, `completed`, and `open_items` arrays. Each item has `text` and `entry_ids` for evidence in the same Case. See the [protocol](../spec/v0.2.md) for the response and limits.

## Append an Entry

Replace `<case-id>` with the returned ID:

```bash
ophi --db ./ophi.db entry append <<'JSON'
{
  "case_id": "<case-id>",
  "kind": "observation",
  "content": "The calculation depends on the choice of orientation.",
  "author": "human",
  "references": []
}
JSON
```

Core generates the record's `id`, `created_at`, and `schema_version`. Do not include them in the request. `references` is optional; all other fields shown are required.

## Link a correction to its original

Append another Entry with an appropriate reference:

```json
{
  "case_id": "<case-id>",
  "kind": "correction",
  "content": "State the orientation convention before comparing the signs.",
  "author": "human",
  "references": [{"target_id":"<original-entry-id>","relation":"supersedes"}]
}
```

The target must exist in the same Case. The original remains available with `entry get`; `supersedes` is an explicit relationship, not an instruction to replace data.

## Retrieve and paginate history

```bash
ophi --db ./ophi.db entry get <entry-id>
ophi --db ./ophi.db case history <case-id> --limit 2
```

The response contains `data.entries` and `data.next_cursor`. If the cursor is non-null, pass it to the next query:

```bash
ophi --db ./ophi.db case history <case-id> --limit 2 --after <next-cursor>
```

Results follow append order. Add `--order newest-first` to start with the most recent append. Reuse the same order with each cursor. Cursors belong to the original Case and database. See the [protocol specification](../spec/v0.2.md) for pagination behavior when new records arrive.

## Retry a write after a lost response

Provide the optional `request_id` in a Case creation, Entry append, or status publication request, or pass `--request-id` with `case create --title`. Retry with the same ID and input. The CLI returns the original result. Reusing the ID with different input returns `request_conflict`.

```bash
request_id="$(uuidgen)"
ophi --db ./ophi.db case create --title "Investigate a conjecture" --request-id "$request_id"
```

Save the generated ID along with the payload if you plan to retry this command. The [v0.2 protocol](../spec/v0.2.md) documents matching and database migration.

## Use the JSON interface

Successful commands write one JSON line to stdout with `protocol_version: 1` and a `data` field. Failures write a structured `error` to stderr and return a nonzero exit code. Help and version output are plain text.

A subprocess integration should pass JSON through stdin, parse stdout only on success, and inspect stderr and the exit code on failure. It should use an argument array rather than building a shell command from user input.

The [TypeScript client](typescript.md) and [local MCP server](mcp.md) use this interface. The [Casson invariant example](../examples/mathematics/casson_invariant.py) also demonstrates it using Python's standard library.

## Storage and limits

Each write is atomic. Multiple local processes may use the same database; SQLite serializes writes and waits up to five seconds for a lock. The CLI exposes no update or delete operation.

Requests and serialized records are each limited to 1 MiB. Unknown JSON fields are rejected. Field lengths, reference counts, error codes, and schema versions are specified in the [base protocol](../spec/v0.1.md) and its [v0.2 additions](../spec/v0.2.md).

Keep the database file and its IDs for later sessions. Use SQLite-aware backups or close all writers before copying the database. The CLI upgrades older databases automatically when opening them in writable mode. See [Case search, local indexing and portable backups](../spec/v0.3.md) for the new commands. To append a reviewed development report to one Case, use the separate [experience importer](cloud-experience.md).

Use [case publish-lesson and case lesson](../spec/v0.4.md) to record scoped lessons and read subsequent checks and corrections.
