# Record model validation

Two reproducible investigations exercise the v0.2 record model with the real Rust CLI, SQLite, and the local MCP server. Each investigation spans five write sessions. A separate read-only session audits both cases. The scenarios run in CI and use one temporary database.

| Investigation | Entries | References | Corrections |
| --- | ---: | ---: | ---: |
| Casson surgery and normalization | 20 | 36 | 1 |
| Connection pool timeouts | 20 | 30 | 2 |

## What the investigations found

**Casson surgery.** Exact integer arithmetic on normalized Alexander polynomials gives +1 surgery values of 0 for the unknot, 1 for the right-handed trefoil, −1 for the figure-eight, and 3 for the cinquefoil. Multiplying the trefoil polynomial by a power of the variable preserves its value at 1 but can change the raw derivative. The investigation preserves that failed shortcut, its counterexample, and the correction. For the trefoil and figure-eight connected sum, polynomial multiplication gives 0 and a product-rule check gives the same result. A second arithmetic check uses the coefficients of positive powers. The surgery theorem and polynomial identifications are inputs to the scenario. [Scenario source](../examples/validation/casson.mjs)

**Connection pool timeouts.** In a deterministic two-lease pool, two failing handlers retain both leases. A later healthy request times out even after tripling its deadline. Releasing the leases on failure lets the probe complete. A separate four-request burst still causes two timeouts, but all leases return. The investigation records the distinct evidence for leakage and saturation, and checks the fix with six capacity and duration combinations. The simulator models lease ownership and a logical clock. Production driver behavior remains a separate question. [Scenario source](../examples/validation/pool.mjs)

## Checks and observations

| Check | Observed result |
| --- | --- |
| Resume with no saved Case or Entry IDs | Each stage discovers the Case by keyword and exact title, with a similarly titled Case present. It reconstructs the evidence map from the retrieved history. |
| Recover an entire history | The audit walks seven history pages per Case and retrieves all 40 entries individually. Records match their original responses, including order, IDs, timestamps, types, authors, text, and references. |
| Trace evidence and corrections | All 66 references resolve to earlier entries in their own Case. The three corrected hypotheses retain their original contents and kinds. The checked Casson submission retains its `proof_submitted` kind. |
| Recover from interruption and retry | Eight writes replayed in later sessions return their original records. Changing the content under the same request ID returns `request_conflict`. Neither operation adds an extra record. |
| Preserve Case boundaries | A direct cross-Case reference returns `invalid_reference` and leaves the history unchanged. The final session reads both Cases with the read-only tools. |

Discovery works when the title is known. A search for `held_after_drain`, which appears only in Entry bodies, returns no Cases. The v0.3 test uses ophi_search_entries to retrieve the same matches as a complete history traversal. The test locates records by a first-line label unique to each scenario. Long-lived investigations should use Entry IDs for references, since labels are plain content and can repeat.

Correction and verification links retain the evidence needed to reconstruct a conclusion. Multiple links can point to the same earlier claim, so a reader still has to assess the evidence and the scope of the checks. Cross-Case provenance, if needed, requires a separate design because direct references are Case-local. A client retrying an uncertain write has to retain its request ID and payload or reconstruct both exactly. The test derives stable IDs from its scenario labels to exercise that path.

This milestone establishes repeatable behavior for two scripted investigations and process restarts. It does not measure elapsed-week usability, human or agent comprehension in open-ended work, or performance with large databases.

## Reproduce

With Rust stable and Node.js 24, run from the repository root:

```sh
cargo build --bin ophi --locked
npm --prefix packages/typescript ci
npm --prefix packages/typescript run build
PATH="$PWD/target/debug:$PATH" node --test packages/typescript/test/investigations.test.mjs
```

The test reports record, reference, and correction counts for each investigation. It removes its temporary database when it finishes. [Integration test](../packages/typescript/test/investigations.test.mjs)

Run `PATH="$PWD/target/debug:$PATH" npm --prefix packages/typescript test` for the full local suite, including [installed MCP status recovery](mcp.md#install-from-source) and [experience report import](cloud-experience.md). The cloud import tests cover project routing, retries, and tool visibility over local stdio. The hosted Tunnel workflow has its own acceptance steps.
