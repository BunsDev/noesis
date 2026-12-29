# Noesis 0.3 project handoff

Implementation started from the clean modern `feature/decision-analysis` candidate at `ad9bb05c77c92bd6236a4862d26e9d9ac109e3e1e82b82e4f11a5baf267a10e8` on 2026-12-16. The isolated sibling worktree is `noesis-projects` on `feature/noesis-projects`. The older checkout, earlier analysis build, sessions and ledgers stay separate.

## Initial checkpoint

The project engine owns strict schema validation, tests, review and witness capture. The solver extension owns coverage suggestions and counterfactuals. The interface connects both editors to the same Rust operations. Integration owns native storage, CLI, SDK, HTTP, performance comparisons and the local application build. A project is a portable JSON document with deliberately chosen expectations. Its operations must never issue a grant or write an assessment.

Acceptance requires both regression journeys, real native save and reopen, report export, successful qualification with and without Z3, paired disk measurements, independent review and a clean local branch. Use synthetic data throughout.

## Integration checkpoint

The release WebView in a separately identified QA copy created Count verification from the patch draft, pinned a baseline and added Possible counts. An edit to `passed >= total` produced a violation with total 1 and passed 2. The author chose `failed`, saved Reject impossible counts and saw one failure. Restoring equality cleared old results, passed the case and proved the property. The native library saved the project and reopened it with the rule, baseline, property and case intact. Reintroducing the mistake triggered the regression and enabled report export. Rebuilding the broken candidate from the saved case origin and running the CLI produced a JSON object equal to the exported report.

Local evidence is under `target/qualification/` in this worktree. The native file is `native-library/Count-verification.noesis.json`, the export is `native-exports/Count-verification.review.json` and the reconstructed candidate is `reproduced.noesis.json`. These are synthetic artifacts. Existing sessions were left alone.

Initial bridge checks waited on a concurrent Cargo build and timed out. Separate compilation from the UI timeout. Two overlapping desktop builds left rustdoc unable to locate a dependency during doctests. The isolated rerun passed. The native automation session lost its connection mid-edit and resumed against the same running window. Independent review identified conflicting backup IDs, stale baseline labeling, multi-case repair friction and unchecked witness labels. These items need targeted reruns.

## Qualified local delivery

The local `feature/noesis-projects` branch contains the implementation at `8ac18fca638031bc5afed412d88336348e13881dcf8a6dc2b58c20b72a0a0893`. Commit `1b970c5b099021527584ae55accdb319f6cb5d0ccf2aacfca36bd465564e7656` fixes the solver-absent test driver only. The following handoff commit is documentation only. Resolve its exact ID with `git log -1 --format=%H -- docs/PROJECT_HANDOFF.md`. All work stayed local.

The qualified application was a local build named Noesis Projects with its own identifier. On main the app was then the Noesis Editor again. From 0.5.0 it is Noesis Review, `dev.opencoven.noesis.review`. Build it with `scripts/build-editor-macos.sh` and choose **Projects → Open example**. Read the [walkthrough](PROJECTS.md), [format](PROJECT_FORMAT.md), [solver objectives](COUNTERFACTUALS.md) and [performance report](PROJECT_PERFORMANCE.md). This is an optimized arm64 local build with an ad hoc signature checked by `codesign --verify --strict`. No notarization, distribution signing, installation or non-macOS desktop qualification was attempted. The native test used the release executable copied to an isolated QA bundle with a different application identifier, temporary directories and an in-memory ledger. The prior analysis session stayed open.

### Review and recovery evidence

Independent review led to unique recovery IDs per open copy, a test for two simultaneous recoveries, individual case repair when several expectations refer to a renamed check, corrected storage documentation, replay validation of formal witness labels and accurate baseline display. The first recovery test needed a more specific selector. The solver-absent bridge check initially left a modal covering the next test. Explicitly closing it and waiting for it to disappear fixed the test driver. Reruns passed in both environments.

After terminating only the disposable QA process, the rebuilt WebView recovered the unsaved broken rule into a new draft while retaining the original recovery copy. It again flagged one regression and wider acceptance. Its exported `Count-verification.review-1.json` matched the earlier export byte for byte. Opening the saved file instead still showed equality, the baseline, one passing case and a proved invariant. Its export is `Count-verification.review-2.json`. The release CLI reproduced both JSON objects. The native walkthrough exercised the patch example. The browser, CLI, Rust and SDK exercised both patch and withdrawn-reply journeys. Visual inspection covered the real macOS window and Chromium. Recovery is best effort until a draft transaction finishes. Save important work explicitly. The [storage notes](RUNTIME.md#project-execution) describe competing writers.

### Reproduce the gates

Use Node 24.22.0, Rust 1.100.1, local Z3 5.5.0, the pinned Chromium and the checked 0.1 archive. Run from the worktree root after installing dependencies. Keep the editor Cargo invocations sequential. Logs below are in the ignored `target/qualification/` directory.

| Command | Observed result | Log |
| --- | --- | --- |
| `npm run verify` | 37 top-level Rust tests passed and 13 opt-in tests deferred to explicit runs, 35 Node tests and 14 browser tests passed, build and lint passed | `final-verify.log` |
| `cargo test --locked -p noesis-core --test analysis --test generate --test project -- --include-ignored` | 5 analysis, 6 generation and 13 project tests passed, including the opt-in solver cases. Counts overlap the normal run. | `solver.log` |
| `cargo test --release --locked -p noesis-core --lib decision_profile -- --ignored --nocapture` | Release profile passed | `profile.log` |
| `npm run editor:test` and `npm run editor:check` | 11 Rust tests and 117 interface checks passed | `final-editor-test.log`, `recheck-editor.log` |
| `cargo fmt --manifest-path apps/editor/src-tauri/Cargo.toml --check` and `cargo clippy --manifest-path apps/editor/src-tauri/Cargo.toml --locked --all-targets -- -D warnings` | Passed | `final-editor-fmt.log`, `final-editor-lint.log` |
| `npm run reference` and `npm run differential` | 39 archive tests, 8 archived attempts, pending reservation, 120 generated runs, 12 diagnostics, exact modules, mutual verification and SQLite reopening passed | `reference.log`, `final-differential.log` |
| `npm run benchmark` and [project benchmarks](PROJECT_PERFORMANCE.md#reproduce) | Finished, including 24 matched pairs for each of three durable workloads | `final-benchmark.log`, `perf/*.csv` |
| `scripts/build-editor-macos.sh` | Optimized build and signature verification passed | `final-app.log` |

With Z3 excluded from PATH, `node --test tests/integration/*.test.ts` passed 32 tests with three solver-dependent skips, `npm run e2e` via Playwright passed all 14 tests and `npm run editor:check` passed 111 checks. Logs are `absent-node.log`, `absent-browser.log` and `absent-editor2.log`. Missing formal analysis remains unresolved. Ordinary regression tests still run.

### Interpretation and next work

At 10,000 cases the measured medians were 42.09 ms for loading and validation, 38.04 ms for testing and 2.02 ms for serialization. Browser import to first visible result took 920 ms. In the alternating archive comparison, startup moved from 62.45 to 6.38 ms and an in-memory run from 0.1472 to 0.0785 ms. Compilation rose from 0.0374 to 0.0451 ms. These are different operations. A general tenfold improvement is unsupported. The paired disk trials were noisy and two of three medians increased. Neither the durability settings nor the ledger implementation changed.

The next recommended step is to compare complete project revisions, including changes to assumptions and expectations that can mask a regression.

## Delivery review

An independent review of the whole 0.3 diff confirmed that project operations never grant authority or open a ledger, that a missing, hanging or crashing solver is never a pass, and that native files are revision checked. It found two ways to lose an edit and five smaller problems. These were fixed before merging, with tests that fail without each interface and server fix:

- Opening a confirmation and then saving left the confirmation live during the save. Confirming it could mark an unsaved baseline as saved, or overwrite the case beside a deleted one. Starting a task now withdraws open prompts, and a save only clears the unsaved mark if nothing changed meanwhile.
- A project file that repeated an object key kept only the last value, which could drop an expectation. The CLI, HTTP API and desktop library now refuse it.
- Saving from the desktop changed a shared file to owner-only access. It now keeps the access the file had.
- Parsing a 40 MB body can need over 1 GB of memory. The local server now handles two large bodies at a time.
- Cancelling an untouched case marked a saved project as unsaved, and the first click after a rename was lost.

Two limits remain. Browser import and the Node SDK receive already parsed JSON, so they cannot see a repeated key. A suite with thousands of cases and very long labels can produce a test report above the desktop export limit of 128 MiB, which the desktop refuses.
