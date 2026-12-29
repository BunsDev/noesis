# Historical verification handoff

The clean modern branch `feature/noesis-projects` at `b6afd45b0df6fce84bcdfcdc2dd93d524ec239fe4ae4ea62f01c7c21d7a73a1f` includes the qualified 0.3 release and descends from `ad9bb05`. Work is isolated in `noesis-history` on `feature/historical-verification`. The analysis editor, earlier worktrees and drafts stay separate.

## Initial control

Use the old release CLI to review `examples/weakened.noesis.json` on its own. The patch assumes the counts are possible and drops the impossible-count test. The reply changes the expected outcome for withdrawal, drops its invariant and replaces the pinned baseline. Preserve this green control when building the comparison against `examples/decision-lab.noesis.json`. Logs and synthetic projects belong under `target/qualification`.

Parallel work separates predicate analysis, case replay and the shared interface. Integration covers paired identities, explicit review, capture, transports, benchmarks, independent review and native qualification. Follow [the earlier gates](PROJECT_HANDOFF.md).

## Integration checkpoint

Rust, CLI, SDK and HTTP now compare immutable snapshot pairs. The earlier impossible-count case was removed. Its evidence still passes the new source, even though a new assumption excludes it. The old reply invariant fails and the earlier expected failure has been changed to a pass. Both findings reproduce in the SDK and CLI. The two source files and decision policies are kept independent throughout comparison.

Independent review flagged four issues. Empty earlier suites now remain empty, current failures include diagnostics, selecting History defers duplicate current review, and saving a witness uses concrete replay without waiting for a fresh solver session. A delayed response cannot overwrite an edited draft. The predicate evidence labels describe the truth value for a single report. Tests cover deliberate tightening, equivalent refactoring, stale acknowledgements, removed programs, malformed requests and absent solvers.

The 0.4 app uses a separate bundle identifier and retains the user-selected project library convention. Desktop exercises use only a QA copy, a disposable library and an in-memory ledger. The initial SDK test required an explicit type narrowing for the captured case. Earlier independent builds briefly competed for Cargo locks.

## Local qualification on 2026-12-16

The implementation commit is `b948559991de68bc595505db6f3441a82852b6987b4d5f564b3bd1f5bffbdebd`. Its follow-up updates only this handoff and [the performance report](HISTORY_PERFORMANCE.md). Resolve the delivery commit with `git log -1 --format=%H -- docs/HISTORY_HANDOFF.md`. Version 0.4.0 identifies this local candidate. No push, hosted CI, merge, install or publication was performed.

The qualified application was an optimized arm64 local build named Noesis History with its own identifier. Its ad hoc signature passed strict local verification. On main the app was then the Noesis Editor with its existing identifier. From 0.5.0 it is Noesis Review, `dev.opencoven.noesis.review`. Build it with `scripts/build-editor-macos.sh`. Distribution signing and notarization remain open.

### Observed desktop journey

In the optimized macOS WebView, **Projects → Compare examples** showed a passing current project and failed history. Patch review accepted two passes out of one with zero flaky tests and a clean result. The new assumption excluded this evidence. The old case failed on line 11. I saved “Keep impossible counts out” with an explicit expected failure, observed the new failure and restored the earlier program. The added case survived and the patch invariant held. Reply history still failed.

A withdrawn reply with matching run and session IDs of 1 passed on line 15 despite the earlier expectation. The comparison exposed the missing invariant, changed baseline and changed case. I saved “Respect withdrawal” with an expected failure, observed the failing case and restored that program. Both earlier invariants then held. I saved the six-case project, exported history, quit the disposable process, restarted it, reopened the project and compared again with Decision lab. Both new cases remained and all four earlier cases passed.

The first editor check failed on a stale 0.3 label. I updated the static version and assertion, reran the desktop gates and rebuilt. In a separate QA copy of this final build I opened Candidate and selected Reference via **History → From library**. The failed report exactly matched the built-in comparison. The earlier editor session was preserved. Browser checks included visual inspection and automated editing, capture, acknowledgement and stale response tests.

### Evidence

Local artifacts below are relative to `target/qualification/`. They are ignored build outputs. Keep them before cleaning the target directory. The [walkthrough](HISTORY.md) and committed examples reproduce the workflow without these artifacts.

- `native-library/Reference.noesis.json`, `Candidate.noesis.json` and `Historical repairs.noesis.json` in the same directory contain the earlier, weakened and repaired snapshots.
- In `native-exports/`, `Green-but-weaker.history.json` and its `-3` copy are byte-identical failures. The `-1` and `-2` exports are byte-identical passes across restart. Release CLI JSON in `cli.json`, `cli-1.json` and `cli-2.json` matched the corresponding parsed exports.
- `browser-history.png`, `narrow-history.png`, `final-shots/`, `history-perf/review.csv`, `history-perf/paired.csv` and `perf/paired.csv` hold visual and measurement evidence. The first benchmark fixture left the candidate under review. Replacing the final impossible report with one pass out of one made the candidate independently green before timing.

| Gate | Result | Local log |
| --- | --- | --- |
| `npm run verify` | Build and lint passed, 46 top-level Rust passed with 16 opt-in, 41 Node passed, 21 browser passed | `final-verify.log` |
| `cargo test --locked -p noesis-core --test analysis --test generate --test project --test history_replay --test historical_domain -- --include-ignored` | 36 passed including overlapping standard tests and finite-domain cross-checks | `solver.log` |
| `npm run editor:test` and `npm run editor:check` | 11 Rust and 123 interface checks passed | `final-editor-test.log`, `final-editor-check.log` |
| Desktop Cargo fmt and Clippy with warnings denied, then `scripts/build-editor-macos.sh` | Passed | `final-editor-fmt.log`, `final-editor-lint.log`, `final-app.log` |
| PATH without Z3, Node integration, Playwright and editor checks | 35 Node passed, six solver-dependent skips, 21 browser passed, 116 interface checks passed. Formal results remained unresolved. | `absent-node.log`, `absent-browser.log`, `absent-editor.log` |
| `npm run reference` and `npm run differential` | 39 archive tests, eight attempts, pending reservation, 120 generated runs, 12 diagnostics, exact modules, mutual verification and SQLite reopen passed | `reference.log`, `final-differential.log` |
| `npm run benchmark`, release decision profile, project and history harnesses | Completed under high contention, including 36 historical trials, 36 cancellations and 108 timed CLI trials | `final-benchmark.log`, `profile.log`, `projects-perf.log`, `paired.log`, `history-perf/` |

### Remaining decision

Preserve both project files and the solver version for independent replay. The report identifies both snapshots but does not embed them. Acknowledgement records an explicit choice for that comparison only and carries no authority. Cancellation can wait for a solver call. At 10,000 cases the historical CLI median was 334.06 ms and 121.44 MiB peak resident memory. Replay alone took 14.404 ms. Before adding concurrency, profile current report construction on a quieter host. The next product decision is whether reviewers need a portable bundle containing both snapshots and the report. Test that need with a second reviewer using a real, approved project pair.

## Delivery review

An independent review compared 600 generated program pairs with a brute-force model and found no mismatch, confirmed every witness it captured, and stopped the solver at each of its queries without seeing a false pass. It found one gap and two smaller problems, fixed before merging with regression tests:

- A regression split over two revisions could pass the second step. The first added an assumption, and the second weakened a rule only outside it. The comparison looked only at inputs that both policies allow. It now also reports acceptance over every declared input as `unrestricted`, with a concrete report, and a difference needs review.
- Adding a saved `accepted` hash could move a project from `review` to `passed` without a trace. The report now has `acceptedChanged`, and a hash that the current verdict relies on needs review.
- Editing the project name or description while a capture was open made that capture impossible to save. Those fields are locked while a case is open.

The performance figures were measured before the two extra acceptance queries were added.
