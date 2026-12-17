# Portable verification checkpoint

The 0.5 work builds on the merged 0.4 implementation at `36ba4592f7900e686fa26418460aa60d0bf494655284f72305928a4394476d44`. This retains unrestricted acceptance checks, explicit changes in prior intent, duplicate key rejection and save recovery repairs.

## Before implementation

A separate reviewer received only the historical report and HISTORY.md in a fresh directory. The reviewer could reconstruct the directional comparison hash and describe the impossible count and withdrawn reply. They could not check either input identity, recover the full policy or baseline, see all unchanged cases, rerun the comparison, identify the solver build or validate a repair. The first example of a domain change can reject on both sides. Lead with the invariant violation and explain where it occurs.

With both ordinary files and the release executable supplied separately, the reviewer used Z3 5.5.0 and reproduced 4/4 earlier and 3/3 current tests passing, two historical failures and byte-identical JSON. The earlier reviewer could now confirm the patch assumed its invariant and the reply made the weakened source its own baseline.

Acceptance requires delivering this second experience from a single artifact and a local installation. Keep supplied claims separate from local results, verify concrete evidence even without a solver, explain mismatches and preserve a route from an immutable review to an editable repair. A fully reproduced failure is a useful result. Matching hashes convey no authorship.

## Integration

The version 1 bundle now embeds a current project and optional earlier project. A single snapshot carries a project review. A pair carries the historical comparison, which includes any failing current rows. A reviewer can inspect the package without Z3, recompute the verdict, export a separate review or create an editable draft. The original stays unchanged. Four committed examples cover impossible counts, withdrawal, an intentional minimum test count and a false pass with internally matching digests.

An independent enumeration checked witness relationships. The CLI reproduced the two earlier failures on lines 11 and 15. The inconsistent example first returned only unresolved when Z3 was absent. Concrete earlier failures now refute a claimed pass even without formal analysis. Both the formal limit and the discrepancy remain visible. The initial desktop build ran before the new dispatch function was available. The subsequent build and tests use the integrated crate and complete examples.

The first profile showed that current historical review materialized successful case records only to discard them. It now tracks counts and outcome changes during evaluation and constructs only failing current rows. Single-project reviews retain every row. The dense comparison also copied the entire supplied report. Matching models now borrow it and only a different valid model requires normalization. Preserve raw measurements under the ignored local directory `target/qualification`.

## Qualification on 2026-12-16

Version 0.5.0 includes four examples, reviewer interfaces, benchmarks and documentation. The application identifier `dev.opencoven.noesis.review` keeps earlier app sessions and drafts separate. No project or ledger migration was performed.

```sh
scripts/build-editor-macos.sh
open "apps/editor/src-tauri/target/release/bundle/macos/Noesis Review.app"
```

### Independent review

Another reviewer used a clean temporary directory with the release CLI, local Z3 5.5.0, the synthetic artifacts and ordinary instructions. Both hidden regressions reproduced with exit 1. The reviewer extracted the snapshots, restored the earlier rules and obtained exit 0 on both repairs. The tighter policy returned 2 until the exact change was acknowledged. An edit invalidated the acknowledgement. The inconsistent bundle passed inspection but returned 5 after replay. Removing Z3 kept the concrete findings and returned 3 for the genuine historical failure.

Review found that a locally complete rerun of an incomplete supplied report could misleadingly suggest installing Z3 again. The verifier now identifies missing producer analysis separately, reports the local formal result and recommends recreating the source bundle. A cross-process regression test creates an artifact without a solver and verifies it with one.

### Native evidence

Local evidence paths below are relative to `target/qualification/` in the original test checkout. Logs and native exports are ignored build outputs. The committed examples and [walkthrough](BUNDLE_EDITOR.md) reproduce the workflow.

Using disposable copies of the optimized macOS app with separate identifiers, libraries and in-memory ledgers, I opened `author/library/Original.noesis.json`. Changing equality to greater than or equal made line 11 fail. Adding the count assumption still left the concrete case failing. Deleting the impossible count case made the current suite green. Comparing with the original file showed the lost protection. I inspected the sharing preview, exported the proposed bundle, checked the original file was unchanged and closed the author process.

The recipient's project library contained only `recipient/library/Received.noesis-bundle.json`. The interface showed unverified claims until explicit recomputation. Three witnesses checked out. Local replay changed failure to pass for two reported passes in one test. The earlier minimum alternative reduced the pass count to one. I exported a separate independent report, created an editable copy and saved “Reject excess passes” with the explicit expected outcome failed. The current suite failed. Restoring the program retained the new regression alongside both earlier cases. The invariant was proved and both reviews passed. Keyboard selection completed the case after the macOS automation connection timed out during menu interaction.

After a process restart the recipient reopened `recipient/library/Corrected.noesis-bundle.json` and verified it locally. All three current and both earlier cases passed. Both received and repaired JSON review exports in `recipient/exports/` matched the release CLI and typed SDK results exactly as parsed objects. See `cross.log`, `Received.noesis-bundle.json.review.json` and `Corrected.noesis-bundle.json.review.json`. The original and copied received files match byte for byte. The read-only inconsistent example initially displayed matching hashes, then identified a discrepancy at `claim.status`. The tightening example narrowed acceptance for a single passing test. I acknowledged that exact pair and saw the status pass. Editing the description immediately removed the pass and required fresh review.

The author and recipient used isolated QA identities. The last build also corrects a singular case label noticed in the native view. The author session preceded the improvement to incomplete producer diagnostics. The fresh recipient saw the new diagnostics code, and the restarted reviewer used the final build. The project libraries were independent under one macOS account. This was local qualification on arm64, with no distribution signature, notarization, installation or separate physical machine.

### Local gates

| Verification | Result | Evidence |
| --- | --- | --- |
| `npm run verify` | 51 top-level Rust tests, 46 Node tests, 33 Chromium tests, compilation, formatting, type checks and lint passed | `verify.log` |
| `npm run test:solver` | 6 solver tests and 45 integration tests passed, overlapping the standard suite. Counts exclude nested child test output. | `solver.log` |
| `npm run editor:test` and `npm run editor:check` | 12 desktop Rust tests and 129 interface checks passed | `editor-test.log`, `final-bridge.log` |
| Desktop Cargo fmt and Clippy with warnings denied, then `scripts/build-editor-macos.sh` | Passed with strict local ad hoc signature verification | `editor-fmt.log`, `editor-clippy.log`, `final-app.log` |
| `npm run reference` and `npm run differential` | All 39 archive tests, eight attempts, pending reservation, 120 generated runs, 12 diagnostics, exact modules, bidirectional verification and SQLite reopening passed | `reference.log`, `differential.log` |
| `npm run benchmark` and release decision, project, durable and historical profiles | Completed with 24 matched pairs per SQLite workload and 108 historical CLI trials | `benchmark.log`, `decision.log`, `projects.log`, `durable.log`, `history.log`, `history-cli.log` |
| [Bundle harnesses](BUNDLE_PERFORMANCE.md) | 60 repeated deterministic checks, 60 cancellations, 60 internal phase trials and 216 timed CLI runs passed | `bundle-final/` |
| Forced timeout with a local sleeping solver substitute | Exit 3 and unresolved formal work with the earlier failure and three concrete witnesses preserved | `timeout.json` |

The solver-free runs used a restricted PATH with no Z3. Node passed 38 tests with eight solver-specific skips. Chromium passed 31 with two skips. The editor passed 122 checks. The focused Rust tests passed four with three solver-dependent tests deferred. See `absent-node.log`, `absent-browser.log`, `absent-editor.log` and `absent-rust.log`. The browser and WebView were inspected visually. See `browser-review.png` and `browser-narrow.png` for the Chromium views.

### Next decision

A bundle proves no authorship or completeness of the chosen history. The reviewer still needs a way to know which earlier policy the team meant to protect. The recommended next milestone is a local reviewer-selected reference project. Let the recipient pin a trusted snapshot independently, check the author's chosen starting point against it and replay the candidate against the recipient's reference with clear differences. Avoid treating a sender-selected baseline as evidence of agreement.
