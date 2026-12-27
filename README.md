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
every Case in that database. Keep it on loopback. The [development preview](docs/dashboard.md)
adds a pixel-neon overview, light and dark themes, and a timeline of evidence for each task.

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
python3 scripts/check_batches.py target/debug/ophi
python3 -m unittest benchmarks.test_benchmark
npm --prefix packages/typescript ci
PATH="$PWD/target/debug:$PATH" npm --prefix packages/typescript test
PATH="$PWD/target/debug:$PATH" python3 examples/mathematics/casson_invariant.py
cargo install cargo-audit --locked
cargo audit
```

CI runs both examples and exercises MCP workflows, including status recovery after reconnect, two longer investigations across eleven sessions, and offline and scoped MCP experience import. See the [record model validation report](docs/validation.md). The `rust` and `audit` jobs cover the test suite and dependency checks.

The project's crates forbid unsafe Rust; dependencies may use it internally. Database triggers prevent accidental overwrites, but people with write access to the database file can change it. `author` is a caller-supplied label. Manage file permissions and backups accordingly.

## Roadmap

**Next priority · Accurate handoffs between agents.** Record the diagnosis,
failed attempts and verification once. Measure how often a fresh agent
locates the fault and passes regression tests without repeating failed work.

**On `main` · v0.5 preview.** The CLI, TypeScript client and MCP server share
an append-only SQLite history. You can [resume a Case](#resume-an-investigation),
[import a cloud report](docs/cloud-experience.md), [search and restore history](spec/v0.3.md)
and [trace lessons to evidence and corrections](spec/v0.4.md).
The [bilingual dashboard](docs/dashboard.md) and packaging workflow landed in
[PR #8](https://github.com/fuyangg/openphilosophy/pull/8).
[Release verification](https://github.com/fuyangg/openphilosophy/issues/7) for
Linux, macOS, Windows and Docker can proceed in parallel.

The core runs offline without a model. Future milestones are proposals.

| Target | What changes | How we'll verify it |
| --- | --- | --- |
| **v0.5** · Preview | [Record a batch and reuse complete findings](spec/v0.5.md) with `ophi_remember` and `ophi_recall`. | Check retries, rollback and evidence links with [history](spec/tla/README.md) and [batch](spec/v0.5.md#verification) trace replays. |
| **v0.5.1** · Evaluation | [Measure evidence delivery and follow-up reads](benchmarks/README.md). | Compare the same tasks with no memory, a maintained note and local retrieval. Track missed corrections, error rates and total tokens including writes and retries. |
| **v0.6** | Track how lessons affect later tasks | Link outcomes and counterexamples to the original lesson. Measure repeat failures and harm from outdated advice on independent tasks. |
| **v0.7** | Share Cases between authenticated agents | Test grants and revocation across search, history, direct reads and evidence links. |
| **v1.0** | Stabilize the record format, CLI, SDK and MCP contracts | Restore older databases and verify references, corrections and write retries. |

**What counts as progress?** [Current measurements](docs/validation.md) cover
session recovery and tool costs. The next step is to test fresh sandboxes on
large projects. Check retrieval on held-out English, Chinese and Japanese queries. Measure
fault localization and successful repairs first, then
total tokens per solved task across all agents. Full-text recall has no
default token budget.

**When would we adopt Milvus?** First [compare local search and vector retrieval](https://github.com/fuyangg/openphilosophy/issues/4).
Only trial an optional service if the measured gains justify operating it.
Restrict candidates to authorized Cases before ranking. Keep indexes rebuildable
from SQLite and local reads and writes available during outages.

<details>
<summary>中文路线图</summary>

**近期重点 · 提高跨 Agent 交接的准确率。** 在排查时一次记录诊断、失败尝试和验证结果，
再检验全新沙箱里的 Agent 能否准确定位故障、通过回归测试并避免重复试错。

**主线现状 · v0.5 预览版。** CLI、TypeScript 客户端和 MCP 服务共用只追加的 SQLite 历史。
目前可以[恢复调查](#resume-an-investigation)、[导入云端报告](docs/cloud-experience.md)、
[检索记录和恢复备份](spec/v0.3.md)，并[追溯经验的证据、反例和修订](spec/v0.4.md)。
[双语仪表盘](docs/dashboard.md)和打包流程已通过 [PR #8](https://github.com/fuyangg/openphilosophy/pull/8)
合入主线。Linux、macOS、Windows 安装包和 Docker 镜像的[发布验证](https://github.com/fuyangg/openphilosophy/issues/7)可并行推进。

核心流程仍可离线使用，无需模型。后续里程碑为提案。

| 目标版本 | 工作重点 | 验收方式 |
| --- | --- | --- |
| **v0.5** · 预览版 | 用 `ophi_remember` 和 `ophi_recall` [批量写入并复用完整记录](spec/v0.5.md) | 通过[历史记录](spec/tla/README.md)与[批量写入](spec/v0.5.md#verification)轨迹回放，验证重试、回滚和证据引用。 |
| **v0.5.1** · 评测 | [评测证据覆盖和补读次数](benchmarks/README.md) | 在相同任务上对比无记忆、持续维护的笔记和本地检索。记录遗漏的修订、错误率及包含写入和重试的总 Token。 |
| **v0.6** | 追踪经验在后续任务中的效果 | 把应用结果和反例关联到原始经验，用独立任务衡量重复失败率和过期经验造成的误导。 |
| **v0.7** | 支持通过身份验证的多 Agent 共享案例 | 验证授权和撤权对搜索、历史、按 ID 读取及证据链接均生效。 |
| **v1.0** | 稳定记录格式、CLI、SDK 和 MCP 接口 | 恢复旧版数据库，核对引用、修订和写入重试。 |

**如何判断改进效果？** [现有测量](docs/validation.md)覆盖跨会话恢复和工具成本。
接下来用预留的中英日查询检查检索效果，并在大型项目的全新沙箱中评估定位准确率和修复成功率，
再统计每解决一个任务时
所有 Agent 合计消耗的 Token。默认全文读取不设 Token 预算。

**何时考虑 Milvus？** 先[对比本地搜索与向量检索](https://github.com/fuyangg/openphilosophy/issues/4)。
只有实测收益足以抵消运维成本，才试验可选服务。排序前先限定有权访问的案例。
索引须能从 SQLite 重建，服务离线时本地读写仍应可用。

</details>

Feedback from real investigations is welcome in [Issues](https://github.com/fuyangg/openphilosophy/issues). Include the command, expected behavior, and a small reproducible example.

## License

[MIT](LICENSE) · OpenPhilosophy contributors
