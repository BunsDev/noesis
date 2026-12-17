# Noesis 0.6 qualification

The [reviewer walkthrough](REFERENCES.md) starts with the complete Decision lab project and a genuine 0.5 bundle. The sender reports a pass. A separate reference recovers both dropped cases. The repaired project retains two new regressions and passes after restarting the editor.

## Scope and architecture

The qualified base was main at `66a9c87753c25cb525d49334505bd70bc7137cab109a58fc253d99626ce241a4`, including the portable verification merge at `34ec14d`. The implementation checkpoint is `10bf03146590f5171edd53ba90252634a7c029039839c177440588f47d5dc3e2` on `feature/reviewer-references`. The qualification logs below are local files under `target/qualification`. The fixtures and reproduction scripts are tracked separately from those logs.

Rust owns every verdict. The reference store deduplicates full projects by ordered project digest. Names have append-only decision histories and compare-and-swap replacement under an immediate SQLite transaction. The host selects the store. Bundle contents never specify a local name, database path or revision. Reads check the stored snapshot against the requested identity. Accepting a reference is separate from verifying it.

Reference verification first runs the version 1 verifier on the received artifact. Historical comparison separately checks the independently selected project against the candidate and, when different, the sender's earlier snapshot. A single-project bundle still receives the full candidate check. The starting point comparison can expose a problem already repaired in the candidate. A sender's acknowledgement is confined to the supplied comparison. Only a fresh reviewer decision bound to the exact inputs can resolve a pending local change. Existing history capture and restoration operate on an editable copy.

## Reproduction

Use Node 24, Rust stable and Z3 on PATH. Qualification used Node 24.22.0 and Z3 5.5.0 on Apple silicon. Start in the repository root. Keep the output directory private because project evidence can contain sensitive information.

```sh
npm ci
npm run build
q=target/qualification
mkdir -p "$q"
node tests/conformance/reference-gap.mjs target/release/noesis
python3 tests/conformance/reference-audit.py target/release/noesis "$q/audit"
NOESIS_REQUIRE_Z3=1 npm run verify
npm run test:solver
npm run editor:test
npm run editor:check
npm run reference
npm run differential
npm run benchmark
scripts/build-editor-macos.sh
```

For the prior engine and independent fixture check, use a new temporary checkout. The source archive does not include other worktree edits.

```sh
q="$PWD/target/qualification"
old=$(mktemp -d)
git archive 66a9c87 | tar -x -C "$old"
(cd "$old" && npm ci && npm run build)
cp "$old/target/release/noesis" "$q/noesis05"
node tests/conformance/reference-gap.mjs "$q/noesis05"
python3 tests/conformance/reference-oracle.py "$q/noesis05" target/release/noesis
```

The [original A](../examples/decision-lab.noesis.json), [weaker B](../examples/references/B.noesis.json), [description-only C](../examples/references/C.noesis.json) and [received comparison](../examples/references/sender.noesis-bundle.json) reproduce the discrepancy. The baseline command also checks an unchanged candidate, an [equivalent rewrite](../examples/references/equivalent.noesis.json), a [deliberate tightening](../examples/bundles/tightening.noesis-bundle.json), a [repair](../examples/references/repaired.noesis.json) and an inconsistent claim. See `gap.log` and `current-gap.log`.

## Independent review

A separately implemented Python evaluator computes patch and reply outcomes for 52 cases across all four combinations of weakened and intact programs. The unmodified 0.5 producer supplied four genuine passes. The 0.6 reviewer matched all 208 expected replay outcomes. Only the intact pair passed against the original policy. Patch weakening produced four mismatches, reply weakening three and joint weakening seven. See `oracle.log`. This experiment checks the example semantics and does not prove correctness for every Noesis program.

The fresh-process audit first discovered that looking up a missing revision created an empty database. Reads now leave a new profile untouched. Project import also uses the strict Rust decoder to reject duplicate keys before a snapshot can be accepted. See `audit-first.log`, `audit.log` and `test-final.log`. Concurrent writers produced one accepted decision and one conflict. A process exited with an uncommitted replacement and the next process recovered the exact original report. Altered claims, settings and projects, a corrupt stored snapshot, missing programs, changed digests, stale decisions and cancellation did not produce a pass. A sleeping solver and an absent solver both returned unresolved with both failing cases intact. See `audit/timeout.json` and `audit/absent.json`.

## Native and browser evidence

Desktop formatting, Clippy with warnings denied and strict ad hoc signature verification passed. The optimized application is `apps/editor/src-tauri/target/release/bundle/macos/Noesis Review.app`. The locally signed test copy used the separate identifier `dev.opencoven.noesis.referenceqa06`, isolated database, reference directory, projects and exports. Launch that copy with `target/qualification/launch.sh` in this worktree. Existing user sessions were left open.

In the native WebView, Decision lab was accepted as revision 1. The received bundle reproduced the author's pass and failed the independent reference. The impossible-count and withdrawal witnesses were saved as **Reject excess passes** and **Reject withdrawn replies** with failed expectations. Each made current review fail until the affected program was restored. The saved candidate contained six cases. After quitting and relaunching the isolated app, the same revision and digest were available. The corrected bundle reproduced the pass and failed zero of two earlier cases in each program. The UI automation connection needed reconnection during the second capture and after restart. Both observations resumed in the existing session.

The two native reports in `native/Projects/reference-1.independent.json` and `native/Projects/reference-1.independent-1.json` matched fresh CLI and SDK results field for field. The corrected candidate hash was `817483af55ff25ea12f231600210fee142cac89118e1b1b0b27d2b3ca390165d`. See `native-session1.log`, `native-session2.log` and `parity.log`. Chromium independently pinned, exported, captured both regressions, restored both rules, restarted the Studio server and rechecked the saved artifact. See [the browser test](../tests/e2e/references.spec.ts), `browser.log`, `failures.png` and `repaired.png`.

## Verification gates

| Gate | Evidence |
| --- | --- |
| npm run verify | 53 top-level Rust tests, 51 Node tests and 34 Chromium tests, plus type checking, lint and release builds. See `verify-final.log`. |
| npm run test:solver | Six solver tests and 45 integration tests including overlapping coverage. See `test:solver.log`. |
| npm run editor:test and npm run editor:check | 12 Rust tests and 129 Chromium interface checks against the native bridge. See `editor:test.log` and `editor:check.log`. |
| npm run reference | 39 archived tests and verification of the plans, binaries and diagnostics. See `reference.log`. |
| npm run differential | Eight archive attempts, pending reservation, 120 generated runs, 12 diagnostics, exact modules, bidirectional verification and SQLite reopening. See `differential.log`. |
| npm run benchmark | Archive controls for compilation, execution, receipt verification, history and startup. See `benchmark.log`. |
| Restricted PATH without Z3 | Node passed 41 with ten solver-dependent skips. The editor passed 122 checks. The focused browser test preserved the deleted cases and showed incomplete analysis. See `no-solver-node.log`, `no-solver-editor.log` and `no-solver-browser.log`. |

The [matched benchmark](REFERENCE_PERFORMANCE.md) covers sparse and dense changes over 10, 100, 1,000 and 10,000 programs. For one 32-program file of repeated rules, median paired ordinary verification speedups were 14.1× and 16.0×. The engine reuses complete formal results only within one review. Separate 0.1 archive controls measure different operations.

## Limits and next milestone

A reviewer must obtain their own reference through a trusted channel. The store does not authenticate people, guarantee complete history, establish that evidence was observed or prevent wholesale local replacement. A report can be replayed with its exact original inputs. Replaying a deliberate approval requires an explicit local decision. The 32-program project limit remains. The optimized app is ad hoc signed for local testing. No publishing, hosted qualification or distribution signing was part of this milestone.

The highest-value next milestone is offline team policy distribution. Let a recipient independently enroll a publisher, verify the exact approved reference and distinguish a valid current policy from an older superseded one. Keep authorship, policy correctness and permission to act separate.
