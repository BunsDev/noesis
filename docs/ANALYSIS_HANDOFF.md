# Decision analysis handoff

Local branch `feature/decision-analysis` in the sibling worktree `noesis-analysis` started at `22486ff4cc010e3708c690d85b7da92a2a749424c4956b8ec27d0dde8ce34ad8`. The original checkout still holds the author's notes and README link. Those files were copied into this worktree. See the [implementation brief](DECISION_ANALYSIS.md#overnight-implementation-brief).

## Initial checkpoint

The clean install used Node 24.22.0 and the offline npm cache. Local Z3 5.5.0 accepted bounded integer and boolean queries over standard input. The 0.1 archive is available for conformance checks. Use disposable ledgers throughout. No remote delivery is requested.

Parallel ownership separates the prepared runtime and benchmarks, the formal translation and policy tests, and the two UI clients. Integration owns solver process limits, host interfaces, documentation and final qualification. The first gate is a release baseline before optimization. The final gate includes actual witness replay, comparison with the archived implementation, browser and editor exercises and independent review.

## Qualified candidate on 2026-12-16

The final implementation commit is `484e57f9827e0366d7e0e29590b23805f16068203d56a43e05f98efabc3dca44`. The following commit adds documentation only. Use `git log -1 --format=%H -- docs/ANALYSIS_HANDOFF.md` to resolve that handoff commit. The branch is local. No push, hosted workflow, deployment or release was performed. The original checkout remains on its previous commit with its two prior documentation changes.

- [Performance](PERFORMANCE.md) records both baselines, medians, variability and reproduction commands. The patch's repeated owned evaluation used 0.068 µs of CPU against 0.865 µs with the original parsed program. Complete in-memory recording fell from 89.333 to 35.466 µs. Disk CPU increased on three of four workloads. The two independent commits and verified readback remain intact.
- [Analysis](ANALYSIS.md) covers solver setup, the two edits, CLI commands, SDK replay, interpretation and limitations. The reply edit admitted a withdrawn reply with matching IDs. The patch edit admitted two passed tests out of one. Restricting both sides to possible counts yielded equivalent acceptance. The SDK walkthrough produced `failed true` then `passed true`.
- [Language](LANGUAGE.md#analysis-policy-version-1) keeps properties over inputs in a separate versioned file. Z3 remains optional. Equivalence covers acceptance in the modeled domain. Proofs depend on the translator and solver, and do not establish evidence provenance.
- The [editor](EDITOR.md#compare-acceptance-from-a-draft) and workbench share a dialog with a pinned baseline and draft replay. The browser restores previous drafts and prompts before discarding new edits. Desktop replay uses separate workspace files. The native candidate was exercised using an isolated local macOS app wrapper around the debug executable with an in-memory ledger. Pinning the original, changing equality, loading synthetic evidence and separately granting both sides yielded exactly two decisions, a pass and a failure. No packaging, signing or distribution qualification was attempted.

## Verification record

From the worktree root, run the commands below with the checked archive, matching Playwright Chromium, Rust, Node and local Z3 available. Local logs and synthetic interface captures from this run are in the ignored `target/qualification/` directory. These are disposable and may disappear after a clean build.

| Command | Result |
| --- | --- |
| `npm run verify` | 26 Rust tests, 31 Node tests, seven Chromium journeys, release build, TypeScript, Biome, rustfmt and Clippy passed. Four optional solver tests and the benchmark ran separately. |
| `cargo test --locked -p noesis-core --test analysis -- --include-ignored` | Five passed including the malformed-input test also in verify. Twenty-four generated pairs covered 432 assignments and all four comparison directions. |
| `npm run editor:test` and `npm run editor:check` | Ten Rust tests and 108 interface assertions passed with Z3. The latter uses Chromium and the real engine bridge. |
| `cargo fmt --manifest-path apps/editor/src-tauri/Cargo.toml --check` and `cargo clippy --manifest-path apps/editor/src-tauri/Cargo.toml --locked --all-targets -- -D warnings` | Both passed. |
| `npm run reference` and `npm run differential` | All 39 archive tests passed. Eight attempts, one pending reservation, 120 generated runs, 12 diagnostics, exact module bytes, mutual verification and SQLite reopening passed. |
| `npm run benchmark` and the [release profile](PERFORMANCE.md#reproduce) | Both completed. The separate baseline script was checked against the starting commit. |
| `node_modules/.bin/playwright test tests/e2e/analysis.spec.ts` and `node apps/editor/tests/ui-check.mjs` with Z3 removed from PATH | Three browser scenarios and 103 editor assertions passed. Missing-solver CLI analysis returned unresolved, with normal demo execution still available. |

## Failures and review

Early benchmark compilation needed a missing import. The incremental evaluator initially failed borrow checking with E0499. The fix checks initialization before borrowing the previous result. The contradictory-domain test initially indexed beyond its fixture. It now appends the extra condition. Building the editor placed compressed assets with TypeScript extensions under the Tauri target tree. The root type checker now excludes that generated tree. An accessibility client could not select the raw debug executable. A dedicated local wrapper exposed the WebView. After a later automation interruption, the native ledger count was rechecked before granting the outstanding baseline once.

An independent reviewer exercised 65 generated Boolean comparisons over 520 assignments, replayed 139 witnesses and checked 48 report orderings. Review led to bounded source and policy reads, a separate bounded HTTP limit for two programs plus policy, confirmation before losing edited witness drafts and explicit separation of parsed and fresh benchmark baselines. The follow-up review found no remaining material issue.

The next performance investigation is paired file-ledger measurement on a quiet disk with the same synchronous settings. Timing noise and filesystem costs limit conclusions about durable throughput. No further action is required to run the local candidate. Use `npm start -- --db :memory:` to explore without writing a persistent ledger.

## Delivery review

A second independent review covered the whole branch before it was proposed for main. It compared the previous and current addons over 60,000 ledger operations, 40,000 verifications of mutated records and 20,000 plans without finding a difference, and 250 random program pairs against brute-force evaluation without a mismatch. It reproduced two minor defects, both fixed here with regression tests.

- A comment in a policy rule could carry terminal escapes into the CLI report and disguise a `violated` line as `proved`. Policy rules now reject control and formatting characters. The exit code and JSON were always correct.
- The five-second watchdog ended only the direct child, so a wrapper script named `z3` could hold the call open through its own child. The watchdog now ends the whole process group. The result was always `unresolved`.

One solver unit test returned early and counted as a pass when Z3 was absent. It is now an explicit opt-in test. `npm run test:solver` runs the solver-dependent Rust tests, and `NOESIS_REQUIRE_Z3=1` turns a missing solver into a failure in every suite. Hosted CI runs macOS with a pinned, checksum-verified Z3 5.5.0 and Linux without a solver.
