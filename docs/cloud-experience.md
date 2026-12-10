# Cloud development experience

A cloud task can hand off a short JSON report for a local OpenPhilosophy Case. The file importer and the optional stdio tool both append one `cloud_experience` Entry through the existing v0.2 adapter and CLI. Each Entry keeps the full validated summary and its claimed source.

## Report v1

```json
{
  "schema_version": 1,
  "repository": "github.com/example/project",
  "task_id": "pr-7",
  "commit_sha": "0123456789abcdef0123456789abcdef01234567",
  "pull_request": 7,
  "source": { "kind": "codex-cloud", "reference": "task-123" },
  "observations": ["A failing check was reproduced against the branch."],
  "decisions": [],
  "failed_attempts": [],
  "verification_results": [],
  "lessons_learned": [],
  "openphilosophy_feedback": []
}
```

Use the lowercase GitHub repository path, a stable task ID, and the full lowercase Git SHA examined. The PR number refers to that repository. Use `null` before a PR exists. Use `github-backfill` with a GitHub evidence locator when reconstructing a report from public development records. Reported source values and outcomes are claims to check against the cited evidence.

All keys are required. The validator rejects unknown keys, unsupported versions, and reports with all six arrays empty. Each array allows up to 20 nonblank strings of up to 4,000 characters. The task ID and source reference allow up to 200 and 500 characters, respectively. The file and canonical report are limited to 256 KiB. Label skipped checks and distinguish historical results from checks performed by the current task.

## Offline transfer into WSL

Have the cloud task return the JSON in its task handoff or as a privately shared file. Copy or download it into a private local inbox outside the worktree. Review each report for credentials, private logs, and the evidence scope before importing. Keep the original until you have a receipt. This workflow uses an explicit local file handoff.

Install the CLI and TypeScript package from the same revision using the [MCP setup instructions](mcp.md). Create a dedicated Case through the local CLI or select an existing project Case. Supply the local database and Case ID explicitly.

```sh
ophi-import-experience \
  --db /absolute/path/to/history.db \
  --case PROJECT_CASE_UUID \
  --repository github.com/example/project \
  --report /absolute/path/to/private-inbox/report.json
```

If you built without installing the package, substitute `node packages/typescript/dist/import-experience.js`. Use `--ophi /absolute/path/to/ophi` when the CLI is outside PATH.

A successful import returns `entry_id` and `request_id`. Fetch the Entry via `ophi entry get ENTRY_ID` with the same `--db`. Retrying the same report in the same Case returns the original Entry. JSON formatting and object key order do not affect the request ID. Array order and substantive edits affect identity. To correct a report, submit a new report that names the original receipt in the relevant observation. Concurrent or lost-response retries use SQLite's existing write receipt transaction. Transient CLI and storage errors receive bounded retries. Validation, routing and receipt conflicts fail directly.

## Optional Secure MCP Tunnel

The official client can launch a local stdio command from WSL and use outbound HTTPS to OpenAI. The SQLite file stays in WSL and the MCP process needs no listening port. Tunnel organization/workspace access controls and project Case routing are independent. Availability in the target Codex Cloud workspace must be checked with an actual task. [Secure MCP Tunnel](https://developers.openai.com/api/docs/guides/secure-mcp-tunnels) · [tunnel-client](https://github.com/openai/tunnel-client)

Create or select a tunnel in the proper Platform organization, associate the intended workspace, and provide a restricted runtime key locally through the documented environment/secret mechanism. Create/manage requires Tunnels Read + Manage. Running the client and selecting the tunnel requires Tunnels Read + Use plus the workspace capability to attach the tool. Configure the stdio profile with the following local command (replace placeholders and use absolute paths).

```sh
tunnel-client init --sample sample_mcp_stdio_local --profile cs2-experience \
  --tunnel-id TUNNEL_ID \
  --mcp-command '/absolute/path/to/node /absolute/path/to/dist/mcp.js --ophi /absolute/path/to/ophi --db /absolute/path/to/project-inbox.db --experience-case PROJECT_CASE_UUID --experience-repository github.com/example/project'
tunnel-client doctor --profile cs2-experience --explain
tunnel-client run --profile cs2-experience
```

Use one dedicated inbox database per remote project for filesystem-level isolation where practical. Keep the local history database outside the tunnel process's file permissions in that setup. Use the offline importer to promote a reviewed report into the long-term Case. The stdio experience mode fixes the destination and repository at startup and only registers `ophi_import_experience`. It returns a receipt without returning stored history. It cannot be combined with the ordinary database-wide `--allow-write` flag. A report's repository claim does not authenticate its sender. Give each project its own tunnel access and process configuration.

To accept the online integration, discover the tool in a real Cloud task, submit one report, confirm the receipt locally, retry for the same Entry ID, and try an unrelated repository. Confirm the discovery result exposes only the ingestion tool. The tests in this repository exercise the stdio boundary locally. Hosted tunnel credentials and workspace access are needed for the Cloud portion.
