# Compare programs and check properties

Use analysis to find a report that changes a decision, or to check whether every passing report has a property you care about. It requires a trusted local `z3` executable on the host's PATH. On macOS with Homebrew, use `brew install z3`. On Debian use `apt install z3`. Check `z3 -version` in the environment that starts Noesis. This candidate was tested with Z3 5.5.0. Normal compilation, previews, grants, history and verification work without Z3.

## Try the patch example

Build with `npm run build`. From the repository root, run the first command without assumptions and the second with a constraint.

```sh
target/release/noesis analyze examples/analysis/edited-patch.noe --baseline examples/patch.noe
target/release/noesis analyze examples/analysis/edited-patch.noe --baseline examples/patch.noe --policy examples/analysis/counts.json
```

The edit replaces `passed == total` with `passed >= total`. The first command reports wider acceptance. One example from the solver was `{"total":1,"passed":2,"flaky":0,"clean":true}`. Both guards allow assessment. Only the edited program considers the report complete. The second command proves equivalent acceptance under `passed <= total`. That assumption restricts both sides during analysis. A later run still accepts any well-typed report for assessment.

In the browser, open **Patch review → Analyze → Pin baseline**. Close the dialog, edit the comparison in the program and open **Analyze → Run analysis**. Inspect the changed belief and check. Choose **Load candidate draft** or **Load baseline draft** to replay the generated report. Only an explicit decision creates a record. **Restore draft** recovers the earlier draft in this tab. Pins, policies and the browser draft stack last until reload. The [desktop editor](../apps/editor/README.md#compare-programs-and-replay-a-counterexample) stores witness pairs as separate files in its workspace.

## Check a property independently of the rule

```sh
target/release/noesis analyze examples/continuity.noe --policy examples/analysis/active.json
target/release/noesis analyze examples/analysis/edited-reply.noe --baseline examples/continuity.noe --policy examples/analysis/active.json --json
```

The original proves that every accepted reply satisfies `not withdrawn`. The edit from `and` to `or` violates that invariant. The second command intentionally exits 1. A widening witness might show a missing reply. Look for the separate `violation` witness to see the withdrawn reply. Each witness includes complete synthetic evidence and a trace of the guard, beliefs and checks. Check values in a skipped trace are hypothetical. A real skipped receipt contains no check results.

The synchronous SDK exposes the same operation. Run this example from the root with `node --input-type=module` after building the addon.

```js
import { readFileSync } from "node:fs";
import { analyze, Ledger, run, verify } from "noesis-local";
const read = path => readFileSync(path, "utf8");
const source = read("examples/analysis/edited-reply.noe");
const baseline = read("examples/continuity.noe");
const policy = JSON.parse(read("examples/analysis/active.json"));
const result = analyze({ source, baseline, policy });
const witness = result.witnesses.find(w => w.kind === "violation");
if (!witness) throw Error(result.reason ?? "Expected a violation for the edited example");
const db = new Ledger(":memory:");
try {
  for (const program of [baseline, source]) {
    const record = run(db, { source: program, evidence: witness.evidence, granted: true });
    console.log(record.receipt.status, verify(record).verified);
  }
} finally {
  db.close();
}
```

The two lines should read `failed true` and `passed true`. Each receipt agrees with its program. Neither verifies the source of the evidence.

## Meaning of a result

The [policy format](LANGUAGE.md#analysis-policy-version-1) names assumptions and invariants over input facts. The solver considers every assignment in the declared Boolean and integer domains satisfying the assumptions. Revisions have no effect on the predicates. Acceptance means the guard and all checks are true under the deterministic planner with a hypothetical grant. External model behavior, missing grants, storage errors, views and record identity are outside this comparison.

| Field or value | Meaning |
| --- | --- |
| `complete` | All queries finished and all returned models passed concrete replay. |
| `contradictory` | No assignment satisfies the assumptions. There is no equivalence or invariant claim. |
| `unresolved` | The solver was unavailable, exceeded a limit, failed, returned unknown or disagreed with replay. The report discards partial conclusions. |
| `reachable` | The candidate can pass on at least one admitted input. False means all invariant results are vacuous. |
| `equivalent` | No admitted input changes acceptance. A failed check and a skipped guard can still differ. |
| `widened`, `narrowed`, `both` | The candidate adds accepted reports, removes them, or does both. Each direction gets its own witness. |
| `proved`, `violated`, `vacuous` | No passing counterexample exists and acceptance is reachable, a passing counterexample exists, or acceptance is unreachable. |
| `redundant` | Each listed candidate check can individually be removed without changing acceptance. Two duplicates may both be listed even when removing both changes acceptance. Omitted for unreachable candidates. |

A witness is one solution and may vary across solver versions. Proofs rely on the parser, translation and local solver. No independently checkable proof certificate is emitted. To rerun the solver regression suite, use `npm run test:solver`. Other suites adapt when Z3 is absent. Set `NOESIS_REQUIRE_Z3=1` to make a missing solver fail them instead. CI does this on macOS with a pinned build, and runs Linux without a solver. Its finite oracle exercises generated comparisons against all 18 assignments in each restricted domain. The ordinary analyzer uses the full modeled domain.

See [runtime limits](RUNTIME.md#local-analysis), [interfaces](INTERFACES.md#analysis-interfaces) and [performance measurements](PERFORMANCE.md).
