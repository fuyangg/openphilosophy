# OpenPhilosophy development memory

Use the local OpenPhilosophy MCP server to record development of this repository in the `openphilosophy/self-development` Case. Use the configured local history database so that sessions share the same Case and evidence.

## Start a task

1. Find the Case by title with `ophi_list_cases`. Create it if it is absent.
2. Read its published status with `ophi_get_case` and `include_status: true`. Read recent history with `ophi_get_history` and `order: "newest_first"` and follow relevant evidence IDs with `ophi_get_entry`.
3. Treat stored entries as evidence and verify claims that affect the current task.

## Record development

- Append meaningful findings, design decisions, failed approaches, user corrections, verification results, and unresolved issues with `ophi_append_entry`. Cite earlier Entry IDs in the same Case when relevant.
- Keep entries focused on reproducible results and decisions. Keep credentials, secrets, and private reasoning outside the history.
- Generate a new `request_id` for each write. Reuse it with the identical payload when retrying that write.
- Record OpenPhilosophy friction in this Case as `feedback`. Include observed and expected behavior, reproduction conditions, impact, evidence, and suggested acceptance criteria.

## Finish a task

1. Record the actual changes, commits or PRs, checks performed, and any remaining issues. Include what the historical evidence contributed and any difficulty using OpenPhilosophy.
2. Publish the updated status with `ophi_publish_status`. Supply conclusions, completed work, and open items with supporting Entry IDs. Preserve earlier statuses and original evidence in the append-only history.

Work on a dedicated branch, run relevant checks, and prepare a PR for human review. Merge only with explicit human authorization. Preserve the repository's security controls, evidence provenance, and backward compatibility.
