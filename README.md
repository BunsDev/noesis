# Noesis

Noesis is a local language and workbench for bounded decisions. Write a typed rule, supply a report, grant or withhold one assessment, then fork the report to see what changed. A pass describes the supplied evidence. It cannot establish that a build occurred or that a source is trustworthy.

Version 0.6 uses Rust for every decision and TypeScript for the Node SDK and React workbench. It preserves the noesis/0.1 record format, including exact source and Wasm identities. The project is standalone and is not published to a package registry.

## Verify against your own policy

A sender can report an accurate pass after dropping earlier requirements. [Pin your own reference](docs/REFERENCES.md), replay both histories and turn a missing protection into a regression test. See [0.6 qualification](docs/REFERENCE_HANDOFF.md).

## Try an independent review

Can a build pass two tests when it ran only one? Open **Projects → Impossible count** and choose **Verify locally** with Z3 installed. The proposed policy passes every current case. It also assumes the impossible count away. An earlier test still exposes the mistake. Choose **Replay evidence** to see the same facts fail the old rule and pass the new one.

After building, run these commands in the repository root. The first reproduces a real policy failure and exits 1. The second catches a false claim in an artifact whose digests match and exits 5. Without Z3, formal claims stay unresolved.

```sh
target/release/noesis bundle verify examples/bundles/patch.noesis-bundle.json
target/release/noesis bundle verify examples/bundles/inconsistent.noesis-bundle.json
```

Each [portable example](examples/bundles/) includes its own inputs. A reviewer with a local installation needs only the file. See [the desktop and browser walkthrough](docs/BUNDLE_EDITOR.md), [terminal and SDK commands](docs/BUNDLE_CLI.md), [format and limits](docs/BUNDLES.md), [measurements](docs/BUNDLE_PERFORMANCE.md) and [qualification](docs/BUNDLE_HANDOFF.md).

## Get started

Use macOS or Linux with a C toolchain, stable Rust with Cargo, rustfmt and Clippy, and Node 24.2+ with npm. Use a current Node 24 LTS patch. Install Xcode Command Line Tools on macOS or build-essential on Debian-based Linux. SQLite is compiled from the locked bundled dependency. Use the default Cargo target directory. Initial dependency installation needs registry access. Normal decisions run offline.

```sh
npm ci
npm run build
npm run demo
npm start
```

Open [127.0.0.1:4173](http://127.0.0.1:4173). If busy, use `npm start -- --port 4175`. Demo writes a pass, failed fork and denial to the same working-directory ledger as studio. Use `npm run demo -- --db :memory:` to avoid persisting them.

For development, `npm run dev -- --port 4175` builds the debug CLI and watches the Vite assets. Reload the browser after a web change. Restart for Rust or embedded example changes. Stop with Ctrl+C. Development and production both serve through Rust on the printed loopback origin.

## Find a regression hidden by new expectations

Choose **Projects → Compare examples**. Both edited rules pass their current checks. Compare them with Decision lab to see the deleted test, excluded evidence, changed expectation and lost invariant. Save the evidence with an explicit intended outcome, restore each program and export the passing comparison. See [historical verification](docs/HISTORY.md).

```sh
target/release/noesis review examples/weakened.noesis.json
target/release/noesis review-history examples/decision-lab.noesis.json examples/weakened.noesis.json --json
```

The first command succeeds. The second reports both regressions and exits 1 with Z3 available. Use [the qualification handoff](docs/HISTORY_HANDOFF.md) for reproduction and limits.

## Keep a mistake from coming back

Open **Projects → Open example** in the desktop editor or browser. Decision lab contains two corrected programs and the evidence that exposed their earlier mistakes. In Patch review, change `passed == total` to `passed >= total`. A report with two passes from one test now passes the rule. The saved case immediately flags the regression. With local Z3 available, Review also explains why acceptance widened and which property failed.

Choose **Save as regression** on a witness, name the case and choose the intended outcome. Restore equality, verify the fix and save the project. Reopen it to try the same edit again. For Reply continuity, change `hasReply and not withdrawn` to `hasReply or not withdrawn`. See the [walkthrough and SDK example](docs/PROJECTS.md), [file format](docs/PROJECT_FORMAT.md), [generation and explanations](docs/COUNTERFACTUALS.md) and [measurements](docs/PROJECT_PERFORMANCE.md).

```sh
target/release/noesis test examples/decision-lab.noesis.json
target/release/noesis review examples/decision-lab.noesis.json --json
```

## Before committing

Install [Gitleaks](https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1) on your PATH. On macOS use `brew install gitleaks`. A normal `npm ci` in a Git checkout enables the repository-local hook unless you already have a hook setup. To enable it in an existing checkout, run the following.

```sh
npm run hooks:install
npm run secrets:check
```

The pre-commit hook checks the full Git index, including partially staged files. It blocks suspected credentials, private key files, environment files and local ledger data. A missing or failing scanner blocks the commit. Keep real reports, exported receipts and credentials outside version control. See [Secret checks and recovery](docs/SECRETS.md) for existing hooks, testing, exceptions and remediation.

## Follow a decision

1. Select **Patch review**. On small screens use the menu button. **Program** shows typed inputs, beliefs, a proposal condition, sandbox, checks and view. **Evidence** shows their JSON report. The preview computes beliefs and eligibility without creating a record.
2. Select **Allow & run**. A passing receipt appears. Inspect **Trace** for the rule, grant, Wasm validation, execution, hashes and verification. Use **Export JSON** to save the complete decision.
3. Choose **Fork evidence**. Change passed from 12 to 11 and authorize once. **Changes** compares the fork with its parent. The complete belief and first check change. The parent stays intact.
4. Open the parent and fork again. **Record denial** saves the refusal without dispatching the checks. A false condition instead offers **Record abstention**.
5. Search the latest 50 runs by title, ID, familiar, revision or status. Open a record to restore the saved source and evidence. The current saved selection survives reload within the same tab. Drafts are transient. Use the folder and download buttons on each editor tab to open or save local files before switching. Select a source error to jump to its location.

| Example | Report | First granted result |
| --- | --- | --- |
| [Patch review](examples/patch.noe) | [Tests](examples/patch.json) | Passed, then failed with [regression](examples/regression.json) |
| [Research brief](examples/research.noe) | [Sources](examples/research.json) | Failed on attribution and review |
| [Reply continuity](examples/continuity.noe) | [Synthetic IDs](examples/continuity.json) | Failed on session mismatch |

## Analyze a rule before granting it

With a local `z3` on PATH, open **Analyze** in a draft to compare an edit with a pinned baseline or check a property over every admissible input. A counterexample can be loaded as synthetic evidence for a separate replay. Analysis creates no receipt. Try the [worked examples](docs/ANALYSIS.md) or run these commands after building.

```sh
target/release/noesis analyze examples/analysis/edited-patch.noe --baseline examples/patch.noe
target/release/noesis analyze examples/analysis/edited-patch.noe --baseline examples/patch.noe --policy examples/analysis/counts.json
```

Changing equality to “at least” admits impossible test counts. The two rules accept exactly the same reports once the analysis assumes that passed tests cannot exceed total tests. The assumption leaves ordinary execution unchanged.

## Native CLI

After building, use `target/release/noesis`. The tiny `node bin/noesis.js` launcher forwards arguments, signals and exit codes to that binary. Use `--json` for machine-readable output. The ledger path resolves from `--db FILE`, then nonempty `NOESIS_DB`, then `.noesis/ledger.sqlite` under the calling directory. Use `:memory:` for a process-local ledger.

```sh
target/release/noesis help
target/release/noesis demo
target/release/noesis check examples/patch.noe
target/release/noesis run examples/patch.noe --input examples/patch.json --allow-assess --id base
target/release/noesis fork base --input examples/regression.json --allow-assess --id changed
target/release/noesis history
target/release/noesis show base --json > base.json
target/release/noesis verify base
target/release/noesis verify-file base.json
target/release/noesis compare base changed
target/release/noesis studio --port 4175
```

The failed fork exits 1 intentionally. Run and fork accept `--input FILE` (required), `--allow-assess`, `--id KEY` and `--model NAME`. Omit the grant to deny an eligible proposal. Omit the ID to allocate a UUID. The same ID and request retrieve the original result. A changed request conflicts. A fork fixes source and starts with no permission.

| Exit | Meaning |
| --- | --- |
| 0 | Completed command, successful verification or passed assessment |
| 1 | Failed assessment |
| 2 | Denied, skipped or blocked assessment |
| 3 | Unknown assessment or unresolved verification |
| 64 | Invalid input, invalid record, service or operational failure |

Verification always prints JSON. A consistent failed decision verifies with exit 0. Only run and fork use the assessment exit mapping. The [analysis exit codes](docs/INTERFACES.md#analysis-interfaces) distinguish violations, empty domains and unresolved analysis. Studio accepts ports 0–65535, with 0 asking the OS for a free port.

## Desktop editor

![The Noesis Editor: a program, its decision preview and the decision path in one window](docs/images/editor/window.png)

The Noesis Review 0.6 desktop editor lives in [apps/editor](apps/editor/README.md). It drafts a program and a report, previews the decision as you type, records a grant or a denial, forks evidence, and verifies records, all through the same Rust core and ledger format as the CLI.

```sh
cargo install tauri-cli --version "^2" --locked
npm run editor
```

The window has one host command and one permission, and it keeps its own ledger unless `NOESIS_DB` is set. On macOS, run `scripts/build-editor-macos.sh` for a local optimized, ad hoc signed application at `apps/editor/src-tauri/target/release/bundle/macos/Noesis Review.app`. The build needs Python 3 and the macOS development tools. It uses a separate identifier, ledger and draft store. Earlier editor data stays in place. It has no distribution signature or notarization. See the [editor README](apps/editor/README.md) for a walkthrough with screenshots and the [editor notes](docs/EDITOR.md) for its design.

## Embedding

After `npm run build`, the private workspace exports a synchronous Node SDK. The Node-API addon belongs to the current platform and must be rebuilt after changing OS or CPU architecture.

```ts
import { readFileSync } from "node:fs"
import { Ledger, parse, bind, plan, run, verify, compare, compileWasm } from "noesis-local"

const source = readFileSync("examples/patch.noe", "utf8")
const program = parse(source)
const evidence = bind(program, JSON.parse(readFileSync("examples/patch.json", "utf8")))
console.log(plan(source, evidence).snapshot, compileWasm(program).byteLength)
const db = new Ledger(":memory:")
try {
  const base = run(db, { source, evidence, granted: true })
  const child = run(db, { source, evidence, parent: base.id })
  console.log(verify(child), compare(base, child), db.list())
} finally {
  db.close()
}
```

See [the public functions](packages/sdk/src/index.ts) and [shared types](packages/sdk/src/contracts.ts). Diagnostic extends Error with phase and optional line and column. Ledger.get returns a decision or null. Ledger.list accepts 1–100. Use run for normal writes. Low-level begin and finish are trusted host operations. SDK inputs must be JSON-compatible, and programs passed to bind and compileWasm must come from parse or plan. The Rust implementation controls evaluation and dispatch, including backend selection. The legacy JS worker injection hook is replaced by internal Rust test seams.

## Optional proposals

Only an explicit CLI `--model NAME` sends intent, facts and eligibility to the fixed local Ollama service. Use an already installed model trusted to stay local and synthetic input first. Do not combine a model with an ID. For example, substitute your own local model in `target/release/noesis run examples/patch.noe --input examples/patch.json --model YOUR_LOCAL_MODEL`. The model can propose assess or abstain. It cannot supply permission, evidence, instructions or an alternate effect. Browser forks always return to rule proposals.

## Implementation and qualification

- [Language grammar and limits](docs/LANGUAGE.md) and [runtime, migration and recovery](docs/RUNTIME.md)
- [HTTP contract and troubleshooting](docs/INTERFACES.md)
- [Rust core](crates/core/src), [CLI, server and model](crates/cli/src), [Node binding](crates/bindings/src), [React application](apps/workbench/src)
- [Parity matrix and measured results](docs/REWRITE_PROGRESS.md)
- [Reusable programs and release benchmarks](docs/PERFORMANCE.md)
- [Semantic comparison and invariants](docs/ANALYSIS.md) and [original research notes](docs/DECISION_ANALYSIS.md)
- [Evaluation benchmarks, semantic diff and invariant analysis plan](docs/DECISION_ANALYSIS.md)

Run `npm run check` for the sample language check and strict TypeScript, `npm test` for built assets, native tests, SDK, contract, HTTP and CLI tests, and `npm run lint` for Biome, rustfmt and warning-free Clippy. Install the Chromium version used by Playwright with `npx playwright install chromium` (on Linux use `--with-deps` if needed). Run `npm run verify` for all those checks, release builds and real browser tests. Screenshots are under test-results. Use `npm run e2e` separately after building.

The archive is intentionally external. Set `NOESIS_ARCHIVE` or use ~/Downloads/Noesis-0.1.0.zip with unzip available. After building, run `npm run reference` to verify the archive and run its 39 tests, `npm run differential` for generated programs and cross-version SQLite checks, and `npm run benchmark` for comparative medians. Use a release build for timings. CI runs the standalone checks with committed fixtures and requires no private ZIP, model or hosted service.
