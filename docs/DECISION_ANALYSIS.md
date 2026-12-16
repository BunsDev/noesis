# Faster evaluation and decision analysis

For the implemented candidate, see [program analysis](ANALYSIS.md), [benchmarks](PERFORMANCE.md) and the [qualification handoff](ANALYSIS_HANDOFF.md).


Engineering notes from 2026-12-15 at `22486ff4cc010e3708c690d85b7da92a2a749424c4956b8ec27d0dde8ce34ad8`. The measurements and replay examples describe existing behavior. Prepared programs, semantic diff, constraints and invariants below are proposals. See the [overnight implementation brief](#overnight-implementation-brief) for acceptance criteria.

## Where the time goes

The roughly 10× gain we reproduced was launching a fresh CLI to check a file. In an already running process, a new granted decision with an in-memory ledger was about 1.27× faster by elapsed time. Verification took longer. The [earlier rewrite measurements](REWRITE_PROGRESS.md#local-benchmark) also show how much elapsed time varies with load.

The [comparison harness](../tests/conformance/benchmark.ts) ran with Node 24.22.0 on arm64 macOS against the checksum-verified 0.1 archive and the existing native release artifacts. These are medians in milliseconds per operation across 21 alternating batches. Startup includes checking the patch example and printing JSON. CPU measurements exclude children.

| Operation | 0.1 elapsed | Native elapsed | 0.1 CPU | Native CPU |
| --- | ---: | ---: | ---: | ---: |
| CLI startup + check | 84.8385 | 7.0887 | — | — |
| Parse + compile through SDK | 0.0458 | 0.0488 | 0.0302 | 0.0337 |
| New granted run | 0.3860 | 0.3046 | 0.1545 | 0.1366 |
| Verify | 0.1255 | 0.4479 | 0.0631 | 0.0786 |
| History of 50 | 6.3364 | 2.5981 | 0.9551 | 0.8211 |

A separate temporary release probe in a copy of the Rust core exposed the private reference evaluator for timing. It used process CPU time, 21 batches per operation, the patch program and its passing report. The ranges below span the medians from two runs. The probe was exploratory and is outside the repository. The first implementation milestone should make these measurements reproducible.

| Operation | Calls per batch | CPU per call in µs |
| --- | ---: | ---: |
| Parse | 500 | 7.52–7.70 |
| Plan including parse, bind, beliefs, guard and snapshot | 300 | 19.64–19.90 |
| Prepare Wasm | 300 | 4.36–4.39 |
| Prepare and execute Wasm | 300 | 4.79–4.92 |
| Evaluate three native checks with values already prepared | 20,000 | 0.015 |
| New granted run with in-memory SQLite | 100 | 110.71–113.58 |

These timings overlap. The 15 ns measurement excludes even the calculation of beliefs. It cannot serve as a baseline for a complete decision. Preparing and running Wasm accounts for roughly 4% of recorded CPU time in this example. Profile snapshot construction, canonicalization, hashing, SQLite writes and readback before prioritizing further changes. A 10× improvement for repeated evaluation is a hypothesis to test with equivalent work on both sides.

## Two cases worth keeping as regression tests

Both examples were replayed with fresh grants, temporary source copies and in-memory ledgers. In each case the original failed, the edit passed, and `verify-file` returned `verified: true` for both receipts.

| Program | One edit | Evidence |
| --- | --- | --- |
| [Reply continuity](../examples/continuity.noe) | Replace `hasReply and not withdrawn` with `hasReply or not withdrawn` | Use [the supplied report](../examples/continuity.json) with both session IDs set to 42, both run IDs set to 130, `hasReply = true` and `withdrawn = true`. |
| [Patch review](../examples/patch.noe) | Replace `passed == total` with `passed >= total` | Use [the supplied report](../examples/patch.json) with 13 passed out of 12, zero flaky tests and a clean build. |

Receipt verification checks consistency with the recorded program. It cannot establish that the author expressed the intended policy or that a report describes real events. Both current evaluators also share a parser. See the [runtime contract](RUNTIME.md).

The patch example illustrates why the input domain matters. Under the current type rules, 13 out of 12 is representable. Under a separately declared assumption `passed <= total`, those two predicates agree for every admitted report. The continuity example needs an independent safety property such as “a withdrawn reply must never pass.” Excluding withdrawn replies from the input domain would hide the very error we want to catch.

## Proposed design

Prepare one immutable typed program from the exact source. Use its resolved slots and dependency information for repeated concrete evaluation and for translating predicates to solver expressions. Keep grants, evidence, mutable execution state and receipts separate for each attempt. Treat authoring analysis as read-only. A solver result cannot grant authority or produce a receipt.

For semantic diff, compare two programs on the same facts under a stated domain. Define acceptance as a true guard and all checks true, assuming the rule planner and an explicit hypothetical grant. Ask whether the domain permits acceptance by one program and rejection by the other. Query both directions separately to distinguish widening, narrowing and changes in both directions. Show guard and check differences on the witness. Equal acceptance sets can still have different skipped and failed outcomes, explanations, views and record identities.

For an invariant, ask whether any admitted input both passes and violates the property. A satisfying model supplies a candidate report. Replay it through the core before showing it. An unsatisfiable query supports a conclusion only for the modeled semantics and stated domain. Check domain satisfiability and whether passing is reachable to flag vacuous results. Incomplete or failed analysis must remain unresolved.

A first implementation can use a versioned analysis file with named assumptions and properties while preserving the 0.1 grammar. For example, bind a property named “Withdrawn replies never pass” to the condition `not withdrawn` on accepted reports. Keep the outcome distinct from an input named `passed`. A future language revision could add explicit declarations. Other follow-ups include redundant checks, unused beliefs, generated boundary tests and minimal evidence changes. A solver's first witness need not be minimal.

## Overnight implementation brief

Deliver working code, tests, benchmarks and documentation for all three milestones. Follow the repository instructions and preserve existing records and clients. The original comparison point is the commit above. Record the actual starting commit and any drift.

### 1. Prepare once and measure equivalent work

- Capture a release baseline before optimizing. Add a repeatable harness covering cold preparation, warm evaluation with changing reports, full preview, granted recording with memory and temporary file ledgers, and verification. Measure elapsed and CPU time where available. Use alternating batches, report medians and variability, and check outputs for equality. Include the shipped examples and a larger valid program.
- Implement an immutable prepared program in Rust. Reuse it in repeated preview and evaluation paths. Bound any cache by count and size, key by exact source and relevant versions and configuration, and test invalidation, eviction and concurrency. Keep evaluation state per request. Measure dependency-based recomputation and validated module reuse. Retain them where beneficial and safe. Keep Wasm preparation behind authorization and give each execution a fresh store and fuel budget.
- Preserve exact source and module identities, eager expression semantics, binding diagnostics, current preview boundaries, grant and fork isolation, reservation before dispatch, idempotency, independent runtime comparison, canonical digests, receipt readback and recovery. Never turn a preview into an assessment. Report measured speedups and regressions per workload even if the 10× target is missed.

### 2. Find and replay differences

- Implement a Rust analysis API and local CLI with human and machine-readable output. Support an optional local solver such as Z3. Keep normal builds, evaluation and verification usable offline without a solver. Translate the typed nodes directly, with fresh symbols, explicit sorts and integer bounds of 0 through 2,147,483,647. Reject incompatible input schemas with an actionable diagnostic.
- Bound solver time, output and resource use. Handle absent tools, timeout, unknown, malformed models and replay disagreement explicitly. Keep analysis free of ledger writes, real grants, model calls and network access. Reconstruct complete typed reports with synthetic revisions. Validate each witness through ordinary binding and concrete evaluation. In tests, independently replay both sides using temporary granted runs.
- Expose program comparison in the desktop editor and browser workbench. Let the author preserve a baseline, edit a candidate, inspect the direction of change and load a witness into a draft without losing unsaved work. Invalidate stale results on edits. Keep existing evidence forks and receipt comparison separate.
- Cover both examples above, equivalent rewrites, guard-only differences, both directions, different schemas, boundary integers, missing solver and forced timeout. Cross-check generated small cases against exhaustive concrete evaluation over explicitly restricted finite domains. Never infer full-domain equivalence from samples.

### 3. Check assumptions and invariants

- Add a documented, versioned way to express named domain constraints and independent properties over accepted reports. Use the existing type rules with precise diagnostics. Make the selected domain visible in CLI and editor results. Keep these assumptions analysis-only and leave legacy record semantics unchanged.
- Show a replayable withdrawn-reply violation for the edited rule and prove the original excludes it under the modeled semantics. Show the patch difference without constraints and acceptance equivalence under `passed <= total`. Test contradictory assumptions, unreachable acceptance, unsupported input and solver failure. Distinguish these from a meaningful successful proof.
- Document commands, sample output, solver setup, compatibility, limitations and the difference between an analysis result, a verified receipt and evidence provenance.

### Qualification and handoff

Use synthetic reports and disposable ledgers. Run focused tests during development, then `npm run verify`, `npm run editor:test` and `npm run editor:check`. Exercise the new CLI and browser flows directly and check the native editor when possible. Inspect the actual UI with long labels, error states and keyboard navigation. Distinguish automated UI checks from native interaction. With a release build and the private archive available, run `npm run reference`, `npm run differential` and `npm run benchmark` as well as the new benchmark. Verify normal operation with the solver absent and run positive analysis tests with a real solver.

Write a durable handoff with worktree, branch, starting and ending commits, uncommitted state, reproduction commands, measurements, witnesses, test counts, first failures, remaining limitations and the next specific action. Preserve failures even after recovery. If one dependency is unavailable, continue independent work and identify the exact unverified surface. Never substitute a mock or a skipped test for an observed result.
