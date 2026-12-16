# From a counterexample to a regression

A patch with two passing tests out of one is a useful test of a rule author’s intent. An equality check rejects it. Replacing equality with “at least” lets it through. The [example project](../examples/decision-lab.noesis.json) keeps the original broken program, the corrected baseline, the property and the evidence in one file. It also preserves a withdrawn reply that matched both IDs but should have failed. Open the project in either editor or run the commands below.

## Local commands

Build with `npm run build`. The following examples assume `target/release` is on PATH. Use a fresh directory for output. The default project is `project.noesis.json`. Every project command accepts an optional path except `example-project`, which prints a copy to stdout. Input files are limited to 32 MiB. Send edited JSON to a new file. Shell redirection to an input path would truncate it before the command starts.

```sh
noesis example-project > project.noesis.json
noesis test
noesis test project.noesis.json --program "Patch review" --filter "Impossible count" --json
noesis review --json > verification.json
noesis generate --program "Reply continuity"
noesis explain --program "Patch review" --input evidence.json
```

For the last command copy a case’s `evidence` object to `evidence.json`. Generation considers the selected program’s existing reports. Explanation minimizes changed facts first and integer distance second. See [how to interpret the results](COUNTERFACTUALS.md). Install [local Z3](ANALYSIS.md) for formal analysis. Ordinary tests work without it.

To capture a new counterexample, edit the current source only and review the project. Copy the program’s current `changeHash` into the shell variable `HASH`. For the patch edit, save the following as `case.json`. Choose the intended outcome yourself.

```json
{
  "name": "Reject excess passes",
  "kind": "violation",
  "property": "Impossible count must fail",
  "evidence": {
    "revision": "repro-1",
    "facts": { "total": 1, "passed": 2, "flaky": 0, "clean": true }
  },
  "expect": { "outcome": "failed" }
}
```

```sh
noesis capture --program "Patch review" --change-hash "$HASH" --input case.json > captured.noesis.json
noesis test captured.noesis.json --filter "Reject excess passes"
```

Correct the candidate source in the captured file and run `noesis review captured.noesis.json`. For an intentional change, review the exact new hash before using `noesis accept captured.noesis.json --program "Patch review" --change-hash "$HASH" > accepted.noesis.json`. This records a comparison decision. All cases and invariants must still pass. See [report identities](PROJECT_FORMAT.md#identity-and-staleness).

| Exit | Project commands |
| --- | --- |
| 0 | Passed suite or review, complete generation, proven minimum, or successful project output |
| 1 | Failed suite or review |
| 2 | Empty suite, pending intent review, contradictory generation or explanation, or unreachable explanation |
| 3 | Unresolved verification or an alternative without proven minimality |
| 64 | Invalid arguments, malformed input or operational error |

## Node SDK

After building, run this example from the repository root as an ES module. It repeats both journeys from the stored origins and never opens a ledger.

```js
import assert from "node:assert/strict"
import { projectExample, projectCapture, projectReview, projectTest } from "noesis-local"

for (const index of [0, 1]) {
  const project = projectExample()
  const candidate = project.programs[index]
  const program = candidate.name
  const original = candidate.cases.pop()
  candidate.source = original.origin.source
  const review = projectReview({ project, program })
  const { changeHash, analysis } = review.programs[0]
  assert.equal(analysis.status, "complete")
  const witness = analysis.witnesses.find(w => w.kind === "violation")
  const saved = projectCapture({
    project, program, changeHash, name: original.name,
    kind: witness.kind, property: witness.name, evidence: witness.evidence,
    expect: { outcome: "failed" }
  })
  assert.equal(projectTest({ project: saved }).failed, 1)
  saved.programs[index].source = candidate.baseline
  assert.equal(projectReview({ project: saved }).status, "passed")
  saved.programs[index].source = candidate.source
  assert.equal(projectTest({ project: saved }).failed, 1)
}
```

`projectValidate(project)` returns the project hash. `projectAccept({ project, program, changeHash })` returns the updated project. Use `generate({ source, policy, covered })` or `explain({ source, policy, evidence })` for discovery. See [typed SDK contracts](../packages/sdk/src/contracts.ts) for return fields and [integration tests](../tests/integration/projects.test.ts) for complete examples.

## Compatibility

The desktop build uses its own app data and defaults to `~/Noesis Projects` for saved files. Override the project directory with `NOESIS_PROJECTS` and the export directory with `NOESIS_EXPORTS`. The browser library belongs to the current origin. Export JSON before changing browsers, ports or profiles. A project can also be copied through Git. Evidence and source are plain text, so review their contents before sharing. Existing drafts, standalone sources, evidence, SQLite ledgers and decision receipts require no migration. Use an explicit export and import to bring earlier drafts into this editor.
