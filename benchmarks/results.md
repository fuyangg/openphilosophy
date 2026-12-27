# First-read results for v0.5.1

These historical results use `--historical-800`. On the same fixture the
new full-text default delivered 10/12 required records and 4/5 corrections,
recovering `region` while still missing `retention` and `buried`. The model
scores and observations below belong to the original compact run.

**The preview missed three required facts, including a second correction.**
The maintained five-line note exposed every required fact on this small
fixture. Both CLI arms gave the model less context. No maintenance time
was charged to the note.

[Protocol and reproduction](README.md) · [Questions and labels](tasks.json) · [Per-task observations](observations.csv)

## Evidence delivered

Tested local debug builds of v0.4 (`a4e386f`, seed and search) and the v0.5
preview (`be9c850`, recall). Each arm ran on 15 questions, 12 requiring
memory, of which 5 involved corrections.

| Arm | Evidence@5 | Corrections | Precision | Mean note bytes |
| --- | ---: | ---: | ---: | ---: |
| None | 0/12 | 0/5 | — | 0 |
| Markdown | 12/12 | 5/5 | 16.0% | 258.3 |
| Search | 9/12 | 3/5 | 33.3% | 85.5 |
| Recall | 9/12 | 4/5 | 34.6% | 81.7 |
| Bigrams | 9/12 | 3/5 | 15.3% | 187.0 |
| Reference Evidence | 12/12 | 5/5 | 100% | 41.2 |

- On `build`, recall followed a direct correction missing the query word
  “Saffron”. Search returned only the obsolete version.
- On `region`, the 800-byte page stopped after four newer matches. Search
  reached the fifth. On `buried`, six newer matches displaced production
  evidence from both first reads.
- On `retention`, recall showed the change from 7 to 14 days. A second
  correction to 30 days lacked the query word “Elm” and was two links away.
  A consumer could act on a stale rule even after finding a correction.

## Model decisions

Qwen2.5 Instruct Q4_K_M, CPU, Node.js 24.24.0, node-llama-cpp 3.22.4.
The fixture SHA-256 was `fa17d8b5afbc20a9cb1bb938d874e37ffe0863d3b9a2f729d5d95d37c1b70a74`.
Each model answered 270 prompts, with three option rotations for the same
15 questions per arm. These are repeated observations. Each pair compares
the same question and order. Lower repeat and stale counts are better.

| Model | Arm | Correct /45 | Repeat /9 | Stale /15 | Wins/losses vs Markdown | Tokens/correct |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 0.5B | None | 15 | 3 | 7 | 2/8 | 394.6 |
| 0.5B | Markdown | 21 | 4 | 7 | 0/0 | 453.3 |
| 0.5B | Search | 15 | 3 | 7 | 2/8 | 477.6 |
| 0.5B | Recall | 16 | 3 | 7 | 3/8 | 444.8 |
| 0.5B | Bigrams | 16 | 4 | 10 | 1/6 | 534.4 |
| 0.5B | Reference Evidence | 20 | 3 | 6 | 5/6 | 324.2 |
| 1.5B | None | 19 | 2 | 7 | 3/10 | 311.5 |
| 1.5B | Markdown | 26 | 2 | 6 | 0/0 | 366.1 |
| 1.5B | Search | 25 | 0 | 10 | 7/8 | 286.6 |
| 1.5B | Recall | 28 | 0 | 7 | 8/6 | 254.1 |
| 1.5B | Bigrams | 24 | 2 | 8 | 7/9 | 356.3 |
| 1.5B | Reference Evidence | 39 | 0 | 1 | 14/1 | 166.2 |

In the CSV, `shown` lists evidence IDs in prompt order. Answer strings are
the three **displayed** letters for rotations ABC, BCA and CAB in that order.
For example, a response of ACB selects the original A in all three orders.
Each rotation used the indicated number of input tokens and one output token.

## Interpretation

- With 1.5B, recall used 7,116 model tokens for 28 correct answers. Markdown
  used 9,519 for 26. That is 30.6% fewer tokens per correct answer with recall.
  Requiring at least two correct rotations per question gives **8/15 for
  both**. On the 15 revision opportunities, recall selected stale choices
  seven times and Markdown six.
- With 0.5B, recall lost five correct answers relative to Markdown. The
  smaller model picked the last option on 42/45 trials without notes. The
  larger model did so on 40/45. Even with all required evidence, the smaller
  model got only 20/45 correct. Rotations make this position bias visible.
- For unrelated tasks, recall and no memory used the same mean 138.3 model
  tokens per trial. Recall still incurred one CLI read. The full Markdown
  note raised the mean to 218.3. A selective note reader could change this.

The direction changes with model size and scoring. These runs do not
establish a general advantage over Markdown or savings on real agent tasks.
The clearest engineering targets are multi-hop correction visibility and
recovering displaced evidence within a measured follow-up budget.
