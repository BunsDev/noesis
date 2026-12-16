# Review two project revisions

A current review answers whether a project meets its own requirements. Historical review asks a second question. Would this candidate still meet the requirements we used to have?

## Try the two hidden regressions

Open **Projects → Compare examples**. The earlier file is [Decision lab](../examples/decision-lab.noesis.json). The current file is [Green but weaker](../examples/weakened.noesis.json). Use local [Z3](ANALYSIS.md) for the formal checks. The current file passes all three cases.

| Program | How the problem disappears from current review | What history reveals |
| --- | --- | --- |
| Patch review | The edited source permits excess passes. An assumption excludes impossible counts and the old failing example disappears. | On shared inputs the rules agree. Outside the new domain, two passes out of one test violate the earlier invariant and replay the deleted case. |
| Reply continuity | A more permissive rule becomes its own pinned baseline. The withdrawal property is removed and the expectation changes to a pass. | The candidate accepts a withdrawn reply with matching run and session IDs. The old case and the earlier invariant both fail. |

1. Inspect the earlier invariant violation, the two decision traces and the domain flags. Choose **Save as regression**, give it a new case name and choose **Expect failed**. The current suite now detects the mistake.
2. Choose **Restore program** and confirm. This replaces the selected program's source, baseline, policy and earlier cases in the draft. It keeps cases whose names are new. Inspect any changes to existing cases before using restore. A file is written only when you save.
3. Repeat for the other program. Save the project and export the history report. After restarting, open the repaired file, choose **History → Use Decision lab** and compare again. Both programs should pass, including the two cases you added.
4. For your own snapshots open the current file first and select **History → Import earlier** or **From library**. The selected earlier snapshot stays fixed during editing. Reload it to compare against external edits. Export each input separately if you need a portable copy. A saved project retains its cases, while a fresh comparison needs the earlier snapshot again.

## CLI

Run these commands at the repository root after `npm run build`. Each file is limited to 32 MiB. Both ordinary project files remain untouched. To use a Git snapshot, extract it with `git show REVISION:path/to/file.noesis.json` into a fresh temporary file and pass that file as the first argument. The reviewer has no need to change the checkout or open a ledger.

```sh
old=examples/decision-lab.noesis.json
new=examples/weakened.noesis.json
target/release/noesis review "$new"
target/release/noesis review-history "$old" "$new"
target/release/noesis review-history "$old" "$new" --json
```

With Z3 the first command exits 0 and the two historical commands exit 1. For a concrete capture, copy the comparison hash from that report into the shell variable `HASH`. Save the following JSON as a new `case.json`. These facts replay the deleted patch case.

```json
{
  "name": "Never accept more passes than tests",
  "evidence": {
    "revision": "analysis-1",
    "facts": { "total": 1, "passed": 2, "flaky": 0, "clean": true }
  },
  "expect": { "outcome": "failed" }
}
```

```sh
target/release/noesis capture-history "$old" "$new" --comparison-hash "$HASH" --program "Patch review" --input case.json > with-case.noesis.json
target/release/noesis test with-case.noesis.json
```

Use a fresh output path. Shell redirection can truncate an input before the command starts. Capture checks the snapshot pair, then verifies that the evidence is a changed replay row or a concrete formal distinction with the solver revision label `analysis-1`. It evaluates facts directly, so another valid witness can be captured even when the solver would now pick a different model. It never infers intent. The new case retains the candidate source, pinned baseline if present, candidate policy and a `history HASH` origin linking the two original snapshots. Preserve those files for full reproduction.

## Reading the verdict

| Exit | Status | Interpretation |
| --- | --- | --- |
| 0 | `passed` | Current checks and earlier obligations pass. Inspect `acknowledged` for explicitly reviewed changes. |
| 1 | `failed` | A current check failed, an earlier case or property failed, assumptions contradict each other within a snapshot or a required property is vacuous. |
| 2 | `review` or `empty` | A material change needs a decision or a matched suite has no evidence. |
| 3 | `incompatible` or `unresolved` | Missing program, incompatible inputs, unavailable assertions, solver absence, timeout or incomplete verification. |
| 64 | Input or operational error | Check file paths, project schema, flags and snapshot hashes. |

Use the overall status. Precedence is unresolved, incompatible, failed, empty, review, passed. Acknowledgement applies only to pending historical changes with a passing current project. Use **Acknowledge changes** or `review-history EARLIER CURRENT --acknowledge HASH --json` after inspecting the exact pair. Acknowledgement records that decision in the returned report. Individual rows retain the underlying findings. A changed input invalidates the hash. Review any pending current baseline decision separately in the ordinary Review tab. No acknowledgement can excuse a failing case, lost program, missing assertion or incomplete analysis.

Programs and cases match by exact name. Renames appear as removals and additions. Removed programs are incompatible. Added programs need review. Added cases alone require no acknowledgement. A strict subset of the original assertions on unchanged evidence is weaker, a strict superset is stronger and a replacement is reported as changed. Earlier assertions always run on the original reports. An assertion about a missing belief or check is inapplicable. A single case can have both missing assertions and concrete mismatches. An equivalent source rewrite passes if all obligations still hold and no other material change requires review. Equivalent means over every declared input, including reports that the assumptions exclude. A saved `accepted` hash that is new or different in the current file also needs review when the current verdict relies on it.

Read [the formal comparison](HISTORICAL_DOMAIN.md) for domain membership, acceptance on shared inputs, predicate implications and independent replay of solver models. A historical check evaluates the current source against the earlier obligations. It makes no assumption that the earlier project itself passed. Select a trusted reference.

## SDK and automation

```js
import assert from "node:assert/strict"
import { historyExample, historicalReview, historicalCapture, projectTest } from "noesis-local"

const pair = historyExample()
const result = historicalReview(pair)
assert.equal(result.currentStatus, "passed")
assert.equal(result.status, "failed")
const program = result.programs.find(p => p.name === "Patch review")
const witness = program.analysis.witnesses.find(w => w.kind === "violation")
const project = historicalCapture({
  ...pair, comparisonHash: result.comparisonHash, program: program.name,
  name: "Reject impossible counts", evidence: witness.evidence, expect: { outcome: "failed" }
})
assert.equal(projectTest({project}).failed, 1)
```

The SDK is synchronous. The local HTTP host exposes the [same operations](INTERFACES.md). See [typed contracts](../packages/sdk/src/contracts.ts) and [executable tests](../tests/integration/historical.test.ts). Project operations cannot grant an assessment, use a planner or write a receipt.

The version 1 report binds `previousHash` and `projectHash` using the [project identity rules](PROJECT_FORMAT.md#identity-and-staleness). The comparison hash is the digest of `["noesis/history/1", previousHash, projectHash]`. It identifies the inputs and direction. It does not authenticate a reviewer. Programs sort by severity with stable input order for ties. Each matched program includes a compact replay summary with all changed, failing or unavailable rows, its formal findings and current status. `currentIssues` holds nonpassing current program reviews with only failing case rows retained. The report omits timings. Keep the exact solver build for reproducible witness choices. Resource exhaustion may yield unresolved results.

Existing version 1 project files, standalone drafts, language semantics and receipts require no migration. The desktop editor keeps its application data and uses the same project folder as 0.3. Browser and native file recovery follow the [project workflow](PROJECTS.md#compatibility).
