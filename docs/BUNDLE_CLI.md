# Offline review from a terminal

Build with `npm run build` and put local Z3 on PATH to reproduce formal checks. Use a fresh temporary directory to simulate a reviewer receiving a single file. The executable contains the verification engine. This example needs no Studio server, ledger, original project paths or network at review time.

```sh
tool="$PWD/target/release/noesis"
old=examples/decision-lab.noesis.json
new=examples/weakened.noesis.json
reviewer=$(mktemp -d)
"$tool" bundle compare "$old" "$new" --preview
"$tool" bundle compare "$old" "$new" > "$reviewer/change.noesis-bundle.json"
(
  cd "$reviewer" || exit 1
  "$tool" bundle inspect change.noesis-bundle.json
  "$tool" bundle verify change.noesis-bundle.json --json > review.json
  code=$?
  test "$code" -eq 1 && cat review.json
)
```

With Z3, expect `status: "reproduced"`, `policy: "failed"` and `local.currentStatus: "passed"`. Both revised programs meet their new obligations. The earlier impossible-count and withdrawn-reply tests still fail. Inspect `local.programs[].replay` for their original evidence, expected outcomes and source lines. Without Z3 the concrete results are still useful, but the formal claims remain unresolved.

## Commands

| Command following `noesis bundle` | Meaning |
| --- | --- |
| `create PROJECT` | Write the current project and its review as compact UTF-8 JSON to stdout. |
| `compare EARLIER CURRENT` | Write both snapshots and their historical review. For an intentional change that awaits review, supply `--acknowledge HASH` with the inspected `claim.comparisonHash` when recreating the bundle from the same snapshots. |
| `inspect BUNDLE` | Inspect contents and integrity without rerunning the claims. With `--json` this includes the full supplied bundle. |
| `verify BUNDLE` or `review BUNDLE` | Independently rerun verification. Use `--json` to save the complete report, including the local result, discrepancies and outstanding review decisions. |
| `extract BUNDLE --output NEW_DIRECTORY` | Require consistent identities and a new directory. Write `project.noesis.json` and, for a comparison, `previous.noesis.json`. Always verify separately before relying on the claims. |

Use `--preview` with create or compare to see the project and program names, case counts, overall claim and tools before writing the file. Review the source, baselines, policies, evidence, expectations and capture history for private material. The files contain complete snapshots. Use a new output path for shell redirection. A shell truncates an existing file before starting the command. If extraction is interrupted, retry with another new directory and check the earlier directory for partial output.

Each project file is limited to 32 MiB and each input bundle to 96 MiB. CLI operations reject ledger and execution flags. A matching content identity establishes internal consistency only. An independent party can produce a different bundle with new hashes. Confirm who produced an artifact separately.

## Exit codes

| Exit | Meaning |
| ---: | --- |
| 0 | Verification reproduced a passing policy, or the requested creation, preview, inspection or extraction succeeded. Only verification establishes reproduction. |
| 1 | Verification reproduced a failing policy. |
| 2 | The policy awaits review or lacks cases. |
| 3 | Verification remains unresolved. Check local Z3 and the resource limits. |
| 4 | Incompatible format, engine or policy inputs. |
| 5 | Inconsistent identities or supplied conclusions. |
| 64 | Invalid command, input or request. |
| 74 | File or stream I/O failure. |

With `--json`, read results from stdout including nonzero verification verdicts. Bundle request errors go to stderr with `bundle.invalid`, `bundle.incompatible` or `bundle.io`. The common argument parser can reject malformed flags before entering the bundle command. Check `status` and `policy` separately. A reproduced result can identify a real policy failure. Read `pending` before acting on a change.

## Typed Node SDK

```ts
import { readFileSync } from "node:fs";
import { bundleCreate, bundleExtract, bundleInspect, bundleVerify } from "noesis-local";

const input = { bundle: readFileSync("change.noesis-bundle.json", "utf8") };
const inspection = bundleInspect(input);
console.log(inspection.bundle.claim.status, inspection.integrity);
const result = bundleVerify(input);
console.log(result.status, result.policy, result.discrepancies);
if (result.status === "reproduced") {
  const draft = bundleExtract(input);
  // Edit the independent project copy here before exporting a new comparison.
  const next = bundleCreate(draft);
  console.log(next.contentHash);
}
```

These calls are synchronous. Use `bundleCreate({ project })` for a single project or `bundleCreate({ previous, project, acknowledgement })` for a reviewed pair. Omit the acknowledgement for a fresh review. Use `bundleExample({ name: "patch" })` to load a demonstration. Other names are `reply`, `tightening` and `inconsistent`. Pass original file text to inspect, verify or extract to preserve duplicate-key diagnostics. A pre-parsed object has already lost repeated keys. Extraction returns independent in-memory snapshots and leaves file writing to the caller.

Studio exposes `POST /api/bundleCreate`, `/api/bundleInspect`, `/api/bundleVerify` and `/api/bundleExample` under the [existing local session rules](INTERFACES.md). They use the same request shapes. The 193 MiB HTTP body ceiling accommodates a 96 MiB JSON file nested in a JSON string with escaped quotes and backslashes. The host performs no filesystem extraction. See [SDK types](../packages/sdk/src/contracts.ts) and [executable examples](../tests/integration/bundle.test.ts).
