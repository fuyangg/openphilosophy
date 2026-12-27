# History protocol checks

Run `python3 scripts/check_tla.py` from the repository root with Java 21,
Python 3 and the Rust toolchain on `PATH`. CI runs this step in the `rust`
job after the ordinary workspace tests. Running only `cargo test` skips the
trace replay so it can run without Java or a network download.

The script downloads [tla2tools.jar v1.8.0](https://github.com/tlaplus/tlaplus/releases/tag/v1.8.0)
into a temporary directory. To use a local copy, set `TLA2TOOLS_JAR` to its
path. Both paths verify the pinned SHA-256 before launching TLC. Each replay
uses a new in-memory SQLite database.

## What the model checks

[History.tla](History.tla) models [append-only history](../v0.1.md) and
[retries and published status](../v0.2.md). Each step represents one
serialized SQLite write transaction. The model explores every ordering of
four attempts chosen from eight commands across two existing Cases. Commands
vary the Case, the operation, an optional request ID and a simulated failure
when inserting a receipt. A status cites the first global entry, which can be
missing, local or in the other Case.

| Invariant | Rule |
| --- | --- |
| `AppendOnly` | History contains exactly the successful new writes in commit order. |
| `LocalEvidence` | A published status cites earlier evidence in its own Case. |
| `AtomicReceipts` | Each used request ID maps to exactly one committed entry. |
| `RetrySafety` | Equivalent retries return the original ID. Conflicting reuse fails. |
| `StatusSnapshot` | The latest status and `has_newer_entries` agree with the history of that Case. |

TLC checks each prefix and exports all 4,096 complete traces. The
[Rust test](../../crates/ophi-core/src/sqlite/tests/tla.rs) maps model
positions to generated UUIDs, compares each reply and checks final histories,
reference and receipt counts, and both status snapshots. A temporary trigger
forces receipt insertion to fail after the entry and reference inserts.
TLC reports a counterexample on invariant failure. A replay mismatch prints
the failing JSON trace.

The bound in [History.cfg](History.cfg) and the command count are mirrored
in the Rust test. Update both when changing the search space. This check
covers fixed payloads at transaction boundaries. Lock scheduling, crashes,
arbitrary payloads, longer histories and other APIs remain outside the model.
