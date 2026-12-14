# Noesis rewrite and qualification

The Rust and TypeScript rewrite preserves the Noesis 0.1 language, decision format, examples and all 39 original test behaviors. The starting checkout mixed incompatible SHA-1 and SHA-256 object stores. The original files, histories, ZIP and private ledger were preserved separately. Development used an isolated SHA-1 checkout. Delivery uses a clean branch based on the private GitHub repository’s SHA-256 main, with a snapshot of the qualified source. No prior local history or user data is needed to build this tree.

## Reference and architecture

The immutable Noesis-0.1.0.zip reference has SHA-256 cf43686502c9fa50ac0c10b82d7348709c787c7a50644661ef6b039881116c9d. The original suite passed 39 of 39 on Node 24.22.0. Use npm run reference with NOESIS_ARCHIVE to reproduce it. The reference harness checks the checksum before extraction and uses a disposable database. Synthetic captures live under fixtures.

Rust owns parsing, type checking, runtime decisions, canonical serialization, SQLite, the CLI, HTTP and optional inference. wasm-encoder emits the legacy byte layout. wasmi supplies a fuel-bounded interpreter. The synchronous Node binding preserves in-memory ledgers. React uses the loopback HTTP contract. See [Runtime](RUNTIME.md) for failure and replay behavior.

## Inventory and compatibility matrix

Baseline test numbers follow source order in language (1–22), runtime (23–35), surfaces (36–39). The table maps the original tests to the replacement suites.

| Original files and surfaces | Replacement | Acceptance |
| --- | --- | --- |
| src/index.js exports parse, bind, Diagnostic, Ledger, plan, run, verify, compare, compileWasm | native Rust library, typed Node SDK | SDK and differential |
| src/language.js grammar, type checks, eager evaluator, limits and binding | Rust language | 1 provenance, 2–17 all mutations in order, 18 program limits, 19 closed evidence, 22 precedence |
| src/wasm.js emitter and worker | Rust compiler | 20 imports/exports, 21 all operators and LEB, byte comparison |
| src/runtime.js plan, dispatch, comparison and verification | Rust runtime | 23 fork changes, 24 grant isolation, 25 skip/deny, 26 blocked, 27 lost/mismatch, 28 idempotency, 32 tamper, 35 continuity |
| src/ledger.js attempts, receipts, four UPDATE/DELETE triggers, ordered SHA-256 | Rust SQLite | 29 concurrent reservation, 30 interrupted finish, 31 append-only, archive migration |
| src/model.js fixed local generate | Rust CLI adapter | 33 scope and authority, 34 malformed response |
| src/examples.js, examples/{patch,research,continuity}.{noe,json}, regression.json | embedded original files | plans, runs, demo |
| src/server.js GET /, /app.js, /style.css, /api/examples, /api/history, /api/runs/:id and POST /api/preview, /api/run | Rust HTTP | 36 round trip, 37 origin, session and assets |
| bin/noesis.js demo, check, run, fork, history, show, verify, verify-file, compare, studio, help | native binary | 38 commands, flags, exit codes and ephemeral studio |
| web/index.html, app.js, style.css | React | 39 draft, source/evidence tabs, syntax/lines, preview, grant, denial, history, trace, fork, changes, restore, file open/save, JSON export, guide, narrow layout |
| test/{language,runtime,surfaces}.test.js | Rust, differential, integration and browser suites | all 39 above |
| README.md, docs/{LANGUAGE,RUNTIME}.md, package manifests, Dockerfile, .dockerignore, .gitignore, .gitattributes, .github/workflows/ci.yml | workspace, references, local and CI checks | fresh install, verify, build and launch |

## Local qualification

On macOS arm64, npm ci and npm run build passed in a fresh directory. npm run verify passed 12 Rust and 27 Node tests plus four Chromium scenarios. Biome, rustfmt, Clippy with warnings fatal, strict TypeScript and both native build profiles passed. Desktop and narrow browser workflows covered editing, validation, file I/O, permission, history, restoration after reload and side-by-side comparison. A separate live workbench exercise verified a pass, failed fork and denied fork through the CLI after restart. The optional local model initially exceeded the 30-second cold-load budget. Once warmed, it proposed assess on synthetic facts without a host grant. The resulting denied receipt verified.

Each number in the matrix above is covered. Tests 1–20 and 22 are in tests/integration/sdk.test.ts, including 16 separate rejection cases in the original order. Test 21 uses compiler::tests::signed_leb and generated with actual Wasm, plus direct V8 import and export inspection. Tests 23–25, 28, 31–33 and 35 exercise the SDK. Rust runtime tests no_unauthorized_work, preparation_and_worker_failures and contention_and_interruption cover 25–30 using unreachable worker paths, errors, disagreeing or incomplete vectors, separate connections and an aborted receipt write. Rust model tests scope and reject_untrusted cover 33–34. Tests 36–38 run against a real native process in tests/integration/surfaces.test.ts. Test 39 is replaced by real Chromium workflows in tests/e2e/workbench.spec.ts, extended to lost responses, unknown recovery and historical model forks. A too-large source diagnostic initially pointed the editor toward evidence. It now has the source phase and an HTTP regression assertion.

npm run differential regenerated a legacy database in a disposable directory and tested an independent copy. Eight records, a pending reservation, ordered history, full plans, unchanged IDs and exact emitted bytes matched. Both implementations verified each other's records over 120 generated assessments. The archive implementation reopened the upgraded copy. All 12 diagnostic strings matched. Captured Node JSON.stringify vectors cover index ordering, missing versus null, UTF-8, scientific notation, rounding and negative zero. No active ledger was used for migration. The uploaded ZIP stays external. No unresolved discrepancy was observed in the exercised valid programs. Compatibility boundaries include strict valid JSON SDK inputs, additive diagnostic fields, optional includeProposal on preview, a native terminal table and Rust-only backend test injection.

### Local benchmark

npm run benchmark on arm64 macOS, Node 24.22.0, release addon and binary. Median milliseconds per operation over 21 alternating batches using patch.noe. Parse plus emit and verification use 100 calls per batch, new granted in-memory runs 30, history 10 lists of 50, CLI startup one spawned check --json. The shared machine had fluctuating load. Report both elapsed and process CPU time to distinguish scheduling effects. Startup CPU excludes child work and is omitted.

| Operation | Original wall | Rust wall | Original CPU | Rust CPU |
| --- | ---: | ---: | ---: | ---: |
| Parse + compile via SDK | 0.0502 | 0.0541 | 0.0305 | 0.0390 |
| Run | 0.3953 | 0.1748 | 0.1850 | 0.1360 |
| Verify | 0.0987 | 0.1511 | 0.0610 | 0.0790 |
| History | 2.3595 | 2.5680 | 1.0849 | 0.8726 |
| CLI startup + check | 82.1484 | 8.4725 | — | — |

History CPU improved after the projection change. Elapsed time varied, including a prior 1.93 vs 1.94 ms result. SDK compilation still transports a full typed tree through JSON. A separate 20-batch CPU probe of 200 calls per batch measured 66.425 µs for the Rust verifier with pre-serialized input, 69.610 µs through the SDK and 3.075 µs for JSON.stringify alone. Most verification cost remains in native decoding, canonical digest checks and replay. These measurements do not justify skipping integrity work. Verification and compile CPU are remaining performance limitations.

## Repository safeguards

GitHub delivery adds repository-local [secret checks](SECRETS.md). Five hook tests exercise real Git commits across both object formats, including partially staged data, redaction, forced additions, scanner failure and preservation of existing hooks. The original eight request digests were recomputed before adding exact, path-specific exceptions. The private recovery log, original archive, on-disk ledgers, browser captures and machine-specific paths stay outside the shared tree.

For current status use the checks on the exact branch revision. The measurements above are local qualification evidence. Docker execution and human acceptance were outside that qualification.
