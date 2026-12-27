<p align="center">
  <img src="docs/assets/banner.svg" alt="OpenPhilosophy — exploration history for humans and agents" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/fuyangg/openphilosophy/actions/workflows/ci.yml"><img src="https://github.com/fuyangg/openphilosophy/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-86efac?labelColor=17252a" alt="MIT license" /></a>
  <img src="https://img.shields.io/badge/core-Rust-f5b98b?labelColor=17252a" alt="Rust core" />
  <img src="https://img.shields.io/badge/status-v0.5_preview-a5b4fc?labelColor=17252a" alt="v0.5 development preview" />
</p>

<p align="center">
  <strong>Keep the reasoning. Keep the record.</strong><br />
  Local-first, append-only exploration history for humans and agents.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#resume-an-investigation">Resume an investigation</a> ·
  <a href="#roadmap">Roadmap · 路线图</a> ·
  <a href="docs/cli.md">CLI guide</a> ·
  <a href="docs/mcp.md">MCP setup</a> ·
  <a href="examples/mathematics/README.md">Casson invariant example</a> ·
  <a href="spec/v0.1.md">Specification</a>
</p>

---

OpenPhilosophy preserves the failures, discoveries, and evidence behind an investigation. Write a record today, then retrieve its original content and references in a later session. The Rust core works without an LLM or an external service.

### Built around the history

| Principle | What it means |
| --- | --- |
| **Append-only** | Corrections become new entries. Earlier records remain addressable. |
| **Addressable** | Stable IDs and explicit references connect a finding to its evidence. |
| **Local-first** | SQLite transactions keep each write atomic in a local database. |
| **Model-agnostic** | Open entry kinds and a JSON CLI work with human or agent workflows. |

**v0.5 development preview.** [Record findings once and recall their full text in another session](spec/v0.5.md). See [the cost of retrieving the same complete records](benchmarks/README.md#complete-record-replay).
[Run the v0.5.1 evaluation](benchmarks/README.md) to compare first-read evidence and model answers against a maintained Markdown note.

[Record a lesson and trace later counterexamples](spec/v0.4.md). [Search evidence and export a portable snapshot](spec/v0.3.md). Find a Case by title and pick up from its latest published conclusions, completed work, and open items. Each status item links to its evidence. Read recent entries first when the investigation has moved on.

## Quick start

**[Dashboard, prebuilt binaries and Docker](docs/dashboard.md)** · Use a dashboard-enabled
release archive for a single executable with the responsive Vue 3 viewer built in.
Run `./ophi --db ./history.db dashboard` with an existing database, then open
[127.0.0.1:8787](http://127.0.0.1:8787/). The viewer is read-only and can see
every Case in that database. Keep it on loopback.

To build the CLI alone from source, install Rust stable and a C compiler for bundled SQLite.

```bash
git clone https://github.com/fuyangg/openphilosophy.git
cd openphilosophy
cargo install --path crates/ophi-cli --locked
ophi --help
```

Create an investigation and copy `data.id` from the response:

```bash
ophi --db ./ophi.db case create --title "Investigate intermittent timeouts"
```

Replace `<case-id>` below, then append a record:

```bash
ophi --db ./ophi.db entry append <<'JSON'
{
  "case_id": "<case-id>",
  "kind": "failure",
  "content": "Increasing the request timeout did not prevent connection pool exhaustion.",
  "author": "human",
  "references": []
}
JSON
```

Open another terminal or return in a later session with the same database file. Search by title to recover the Case ID:

```bash
ophi --db ./ophi.db case list --query timeouts
ophi --db ./ophi.db entry get <entry-id>
ophi --db ./ophi.db case history <case-id> --limit 100
```

To revise a finding, append a new entry with a reference such as
`{"target_id":"<old-entry-id>","relation":"supersedes"}`. The original stays intact.

## Connect an agent

The local stdio server exposes read tools for finding Cases, reading status and history, and following references. Start it with `--allow-write` to create Cases, append entries, and publish status. Reuse the same `request_id` and payload to retry a write without creating a duplicate. See the [MCP setup guide](docs/mcp.md) and [TypeScript client guide](docs/typescript.md).

### Resume an investigation

1. Find the Case with `ophi_list_cases`, then call `ophi_get_case` with `include_status: true`. The published status includes conclusions, completed work, open items, and the Entry IDs that support each item.
2. If the Case has no published status or `has_newer_entries` is true, call `ophi_get_history` with `order: "newest_first"` to see the latest changes. Follow an evidence ID with `ophi_get_entry`.
3. After meaningful progress, call `ophi_publish_status` with the complete updated status and its evidence IDs. Each publication appends a record and keeps earlier statuses available.

The CLI can read the same view and recent history:

```bash
ophi --db ./ophi.db case get <case-id> --include-status
ophi --db ./ophi.db case history <case-id> --order newest-first --limit 5
```

To bring development experience back from a cloud task, import a reviewed report into the local Case with `ophi-import-experience`. The optional project-scoped MCP mode accepts reports for one configured repository and Case and returns an import receipt. See the [cloud experience guide](docs/cloud-experience.md).

## Try an exploration

### Mathematics: the Casson invariant

Follow a small calculation through an incorrect attempt, a correction, and a separate arithmetic check:

```bash
python3 examples/mathematics/casson_invariant.py --db ./casson.db
```

Using the stated surgery convention, the example obtains **0 for the unknot control** and **1 for +1 surgery on the right-handed trefoil**. It checks the arithmetic and the stored history; it does not prove the surgery theorem. See the [assumptions and walkthrough](examples/mathematics/README.md).

### Debugging: connection pool exhaustion

```bash
python3 examples/debugging/demo.py
```

Both examples use Python 3's standard library and start a new CLI process for every operation.

## How it fits together

```mermaid
flowchart LR
    A[Agent] -->|MCP over stdio| M[ophi-mcp]
    M --> T[TypeScript client]
    T -->|JSON stdin / stdout| B[ophi CLI]
    H[Human] --> B
    B --> C[Rust Core]
    C -->|Repository interface| D[(Local SQLite)]
```

| Location | Responsibility |
| --- | --- |
| [`crates/ophi-core`](crates/ophi-core) | Records, validation, references, and transactional persistence |
| [`crates/ophi-cli`](crates/ophi-cli) | Command parsing and the versioned JSON interface |
| [`packages/typescript`](packages/typescript) | Typed CLI client and stdio MCP server |
| [`spec`](spec) | Record semantics and the public JSON Schema |
| [`examples`](examples) | Runnable investigations |

Core generates IDs and UTC timestamps. References must target existing entries in the same Case. History pages use append sequence and can start at either end. Input is strict JSON with a 1 MiB request and record limit. Entry kinds do not imply truth: `proof_submitted` never automatically becomes `verified`.

Read the [CLI guide](docs/cli.md), [history and protocol specification](spec/v0.1.md), [v0.2 additions](spec/v0.2.md), and [record schema](spec/record.schema.json) for details.

## Development

Use Rust stable, a C compiler, and Node.js 24. GitHub Actions uses Node.js 24.24.0 for the TypeScript checks. The TypeScript package supports Node.js 22 and newer. The [TLA+ protocol check](spec/tla/README.md) also uses Python 3 and Java 21.

```bash
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 scripts/check_tla.py
cargo build --bin ophi --locked
npm --prefix packages/typescript ci
PATH="$PWD/target/debug:$PATH" npm --prefix packages/typescript test
PATH="$PWD/target/debug:$PATH" python3 examples/mathematics/casson_invariant.py
cargo install cargo-audit --locked
cargo audit
```

CI runs both examples and exercises MCP workflows, including status recovery after reconnect, two longer investigations across eleven sessions, and offline and scoped MCP experience import. See the [record model validation report](docs/validation.md). The `rust` and `audit` jobs cover the test suite and dependency checks.

The project's crates forbid unsafe Rust; dependencies may use it internally. Database triggers prevent accidental overwrites, but people with write access to the database file can change it. `author` is a caller-supplied label. Manage file permissions and backups accordingly.

## Roadmap

**Next priority · Lower the cost of memory.** Can an agent finish a task with
fewer tokens and tool calls while still finding the evidence that corrects an
earlier mistake? We'll measure that before adding a retrieval service.

**On `main` · v0.4 preview.** The CLI, TypeScript client and MCP server share
an append-only SQLite history. You can [resume a Case](#resume-an-investigation),
[import a cloud report](docs/cloud-experience.md), [search and restore history](spec/v0.3.md)
and [trace lessons to evidence and corrections](spec/v0.4.md).
The [bilingual dashboard](docs/dashboard.md) and packaging workflow landed in
[PR #8](https://github.com/fuyangg/openphilosophy/pull/8).
[Release verification](https://github.com/fuyangg/openphilosophy/issues/7) for
Linux, macOS, Windows and Docker can proceed in parallel.

The milestones and tool names below are proposals. Core workflows will continue
to work offline without a model.

| Target | What changes | How we'll verify it |
| --- | --- | --- |
| **v0.4.1** | Measure memory costs across sessions | Repeat the same tasks with the same model and budget using no persistent memory, a maintained `MEMORY.md` and v0.4. Report success, repeat mistakes, elapsed time, tool calls and total tokens including reads and writes. |
| **v0.4.2** | Paginate search, collapse repeated status summaries and limit response size | Check that every original match stays reachable. Measure Recall@5, missed corrections and p95 latency on held-out English, Chinese and Japanese queries. |
| **v0.5** | Retrieve evidence and corrections within a budget with `ophi_recall`. Batch writes and incremental status updates with `ophi_remember`. | Test retries, rollback and rebuilding the working memory view from SQLite. Extend the [proposed TLA+ checks](https://github.com/fuyangg/openphilosophy/pull/10) to cover these operations. |
| **v0.6** | Track how lessons affect later tasks | Link outcomes and counterexamples to the original lesson. Measure repeat failures and harm from outdated advice on independent tasks. |
| **v0.7** | Share Cases between authenticated agents | Test grants and revocation across search, history, direct reads and evidence links. |
| **v1.0** | Stabilize the record format, CLI, SDK and MCP contracts | Restore older databases and verify references, corrections and write retries. |

**Proposed v0.5 targets for routine tasks.** Aim for at most two memory calls per task
and an average of at most 800 tokens read from memory. Cut memory read and write
tokens by at least 60% compared with v0.4, with no drop in task success and
no missed critical corrections. The [current validation scenarios](docs/validation.md)
cover recovery across sessions. These cost targets still need testing.

**When would we adopt Milvus?** First [compare local search and vector retrieval](https://github.com/fuyangg/openphilosophy/issues/4).
Only trial an optional service if the measured gains justify operating it.
Restrict candidates to authorized Cases before ranking. Keep indexes rebuildable
from SQLite and local reads and writes available during outages.

<details>
<summary>中文路线图</summary>

**近期重点 · 降低记忆使用成本。** Agent 能否用更少的 Token 和工具调用完成任务，
同时找到纠正旧结论的关键证据？我们会先做对照评测，再决定是否引入额外的检索服务。

**主线现状 · v0.4 预览版。** CLI、TypeScript 客户端和 MCP 服务共用只追加的 SQLite 历史。
目前可以[恢复调查](#resume-an-investigation)、[导入云端报告](docs/cloud-experience.md)、
[检索记录和恢复备份](spec/v0.3.md)，并[追溯经验的证据、反例和修订](spec/v0.4.md)。
[双语仪表盘](docs/dashboard.md)和打包流程已通过 [PR #8](https://github.com/fuyangg/openphilosophy/pull/8)
合入主线。Linux、macOS、Windows 安装包和 Docker 镜像的[发布验证](https://github.com/fuyangg/openphilosophy/issues/7)可并行推进。

下列里程碑和工具名称均为提案。核心流程仍可离线使用，无需模型。

| 目标版本 | 工作重点 | 验收方式 |
| --- | --- | --- |
| **v0.4.1** | 评测跨会话记忆成本 | 固定模型、任务和预算，分别用无长期记忆、持续维护的 `MEMORY.md` 和 v0.4 重复测试。报告成功率、重复错误率、耗时、工具调用次数及包含记忆读写的总 Token 数。 |
| **v0.4.2** | 搜索分页、折叠重复状态摘要、限制返回长度 | 确认所有匹配的原始记录仍可找到。用预留的中英日查询测量前五条结果的召回率、遗漏修订率和 p95 延迟。 |
| **v0.5** | 用 `ophi_recall` 在预算内召回证据和修订，用 `ophi_remember` 批量写入并增量更新状态 | 验证重试、回滚以及从 SQLite 重建工作记忆视图。将[提议中的 TLA+ 检查](https://github.com/fuyangg/openphilosophy/pull/10)扩展到这些操作。 |
| **v0.6** | 追踪经验在后续任务中的效果 | 把应用结果和反例关联到原始经验，用独立任务衡量重复失败率和过期经验造成的误导。 |
| **v0.7** | 支持通过身份验证的多 Agent 共享案例 | 验证授权和撤权对搜索、历史、按 ID 读取及证据链接均生效。 |
| **v1.0** | 稳定记录格式、CLI、SDK 和 MCP 接口 | 恢复旧版数据库，核对引用、修订和写入重试。 |

**v0.5 日常任务的候选目标。** 每项任务最多调用两次记忆工具，平均读取不超过 800 个 Token，
记忆读写消耗的 Token 比 v0.4 至少减少 60%，同时保持任务成功率且不遗漏关键修订。
[现有验证场景](docs/validation.md)覆盖跨会话恢复，上述成本目标仍待实测。

**何时考虑 Milvus？** 先[对比本地搜索与向量检索](https://github.com/fuyangg/openphilosophy/issues/4)。
只有实测收益足以抵消运维成本，才试验可选服务。排序前先限定有权访问的案例。
索引须能从 SQLite 重建，服务离线时本地读写仍应可用。

</details>

Feedback from real investigations is welcome in [Issues](https://github.com/fuyangg/openphilosophy/issues). Include the command, expected behavior, and a small reproducible example.

## License

[MIT](LICENSE) · OpenPhilosophy contributors
