# v0.5.1 evaluation

How often does the first read show the right evidence? Does a model use it to
make a better decision? This suite answers the questions separately. The CLI
under test stays at v0.5 preview. [Local results](results.md) include losses as
well as wins against a maintained note.

## Reproduce

From the repository root with Python 3.10+ and Rust, run

```sh
cargo build --bin ophi --locked
python3 -m unittest benchmarks.test_benchmark
python3 -m benchmarks --out /tmp/retrieval.json
```

The default run needs no model, network or Python dependencies. It creates
a temporary database, runs both commands on the local build and prints only
retrieval metrics. Pass `--legacy /path/to/v0.4/ophi` to seed and search with a
separate binary. Pass `--cli /path/to/new/ophi` to change the recall binary.
Each output file must be new. JSON contains CLI versions, fixture digest,
summary, rendered context, complete evidence IDs, response sizes and timings.
The default run has no recall or prompt byte ceiling (`budget: null`).
Use `--historical-800` before `--solver` to reproduce the earlier
[published model runs](results.md). Use a CLI from this revision for the
new default. Earlier preview binaries implicitly applied their own limit.

### Complete record replay

This optional experiment checks whether another session can recover the
same complete records in fewer calls. It uses the 231 Django issue titles
from [SWE-bench Verified](https://huggingface.co/datasets/princeton-nlp/SWE-bench_Verified).
Download the pinned test split to a temporary directory. The script checks
the file digest before reading it. The tokenizer may download its encoding.

```sh
work=$(mktemp -d)
curl -fLsS -o "$work/verified.parquet" \
  https://huggingface.co/datasets/princeton-nlp/SWE-bench_Verified/resolve/c104f840cc67f8b6eec6f759ebc8b2693d585d4a/data/test-00000-of-00001.parquet
uv run --no-project --with duckdb==2.0.1 --with tiktoken==0.14.0 python -m benchmarks.reuse "$work/verified.parquet"
```

Query before writing each title, grouping equal creation timestamps. Use up
to eight distinct words from the title. Both readers must recover the same
first five matches in order, or all matches if fewer exist. The compact
reader follows cursors and gets individual originals only when the fixture
shows a truncated title. This gives it free knowledge of truncation.

One local run, counting compact JSON arguments and data with `o200k_base`
including the same 231 writes per condition, produced these totals.

| Mode | Recall calls | Extra entry reads | Write tokens | Read tokens | Total tokens |
| --- | ---: | ---: | ---: | ---: | ---: |
| Explicit 800 bytes | 420 | 404 | 36,392 | 147,317 | 183,709 |
| Full text | 231 | 0 | 36,392 | 79,387 | 115,779 |

IDs and timestamps vary. This measures the cost of obtaining complete titles
when they are required. An agent able to act on partial text may make fewer
calls in compact mode. This excludes setup, transport wrappers, model work
and code execution. It cannot establish repair accuracy or total agent savings.

### Optional local inference

Example on Linux x86-64 with Node.js 24. The model and npm dependencies live
in a temporary directory. Downloads require network access. Inference is local.

```sh
work=$(mktemp -d)
npm install --prefix "$work" --ignore-scripts node-llama-cpp@3.22.4 @node-llama-cpp/linux-x64@3.22.4
cp benchmarks/qwen.mjs "$work/"
curl -fLsS -o "$work/qwen.gguf" \
  https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf
echo "74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db  $work/qwen.gguf" | sha256sum -c - &&
python3 -m benchmarks --out "$work/answers.json" --solver node "$work/qwen.mjs" "$work/qwen.gguf"
```

The second run uses
[Qwen2.5 1.5B Instruct Q4_K_M](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf),
SHA-256 `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`.
Change the filename, URL, checksum and output path together. CPU inference
uses four threads, a fresh chat per question, temperature zero and one
grammar-constrained answer token. Check output position counts for bias.

`--solver` must come last. It runs a trusted local program with a 30-minute
timeout. Its stdin receives one JSON object per line, with a shuffled integer
`id` and a `prompt`. No arm, task ID, answer key or grading metadata is sent.
The program must write one JSON line per request to stdout, e.g.

```json
{"id":0,"answer":"B","input":157,"output":1,"ms":287.6,"sha256":"<model file digest>"}
```

The solver can read local files. This interface separates prompts and grading
for a cooperative experiment. It provides no isolation from malicious solvers.
Invalid answers count as failures. Missing or duplicate rows, mixed models,
invalid usage or a failed process invalidate the run.

## Protocol

[The frozen fixture](tasks.json) appends 25 findings across three snapshots.
Each contains one prior failure, one revision, one interference task, one
unrelated task and the same deployment question as the policy changes.
The runner reads each snapshot before appending the next. The queries and
Case are given. The task requires at most one current record. Each arm receives
the same question and answer permutations.

| Arm | Source |
| --- | --- |
| none | Empty context |
| markdown | A manually curated five-line MEMORY.md per snapshot, shared across its questions. A strong control with all necessary facts retained and free maintenance. |
| search | One literal `case search` with a limit of five |
| recall | One `case recall` with a limit of five, including direct corrections |
| bigrams | Local lexical vector ranking by cosine on character bigrams, unigrams for a single character. No semantic embeddings. |
| reference_evidence | Reference Evidence supplies only the original records selected by the task's human annotators. The model still chooses an answer. |

This control skips retrieval so we can measure errors even when the model sees
all required evidence. When comparing older runs, map the former arm name
`oracle` to `reference_evidence`. The scorer accepts either label.

All arms show up to five distinct nonempty texts with short chronological
IDs. The first occurrence wins. The projection
preserves retrieval order, puts each correction after its hit and drops tool
metadata, including relation names. Only `--historical-800` caps the recall
page and each arm's projected context at 800 UTF-8 bytes apiece.
No pagination or follow-up reads. The rendered order and text can reveal the
source indirectly. No future records are available.

- Evidence@5 and corrections are micro counts of complete required texts
  shown over required texts, with corrections restricted to tasks with a
  stale choice. An ID or partial excerpt earns no credit. Precision divides
  complete hits by all displayed excerpts, including on unrelated tasks.
- Context bytes measure what enters the prompt from memory. Read p95 uses
  nearest rank on 15 observations and includes projection. CLI paths include
  process startup. The vector control runs in memory. These timings diagnose
  this harness, with too few observations for a latency benchmark.
- The solver sees three cyclic option orders for every task. Response letters
  map back to original choices before grading. The JSON records this original
  choice, the order, token counts and solver time. Paired wins and losses
  compare correctness on the same task and order against none and Markdown.
- Repeat and stale count the specific historical errors selected over eligible
  attempts. A wrong answer can be unrelated to any past error. These measures
  alone cannot establish whether a model relied on memory.
- Tokens per correct answer divides **all** model input and output tokens,
  including wrong answers, by correct answers. A zero denominator yields null.
  Each attempt has one inference and no retries. This excludes note upkeep,
  tool wire payloads, indexing, writes and developer time. See the separate
  [read/write comparison](../docs/validation.md#memory-cost-comparison).

CI runs deterministic retrieval and scoring checks only. The fixture is public
and small. The three rotations are correlated. Generalizing to engineering
work requires held-out tasks, independent acceptance tests, more projects
and accounting for retries and maintenance across sessions.
