# Noesis decision projects

A project is a UTF-8 JSON object. Start with [Decision lab](../examples/decision-lab.noesis.json) or save this as `gate.noesis.json`. Sources, baselines, rules and evidence travel together. Existing `.noe` files and JSON evidence reports keep their original formats. To create a project from them, copy the source text into `source` and each report into a named case, then choose expectations.

```json
{
  "version": 1,
  "name": "Mail",
  "description": "Keep withdrawn replies private",
  "programs": [
    {
      "name": "Reply",
      "source": "familiar Reply {\n  intent \"Check withdrawal\"\n  input withdrawn: bool\n  belief active = not withdrawn\n  propose assess when true\n  sandbox wasm\n  check \"Active\" = active\n  view \"Reply\" { show active \"Active\" }\n}",
      "policy": {
        "version": 1,
        "invariants": [{ "name": "Active only", "rule": "not withdrawn" }]
      },
      "cases": [
        {
          "name": "Withdrawn",
          "evidence": { "revision": "r1", "facts": { "withdrawn": true } },
          "expect": {
            "eligible": true,
            "outcome": "failed",
            "beliefs": { "active": false },
            "checks": { "Active": false }
          }
        }
      ]
    }
  ]
}
```

## Version 1

Unknown fields, unsupported versions, invalid programs, ill-typed evidence and invalid expectations produce diagnostics. Omit optional fields when absent. Use unique object keys. The CLI, the HTTP API and the desktop library refuse a file that repeats one, because most JSON parsers would silently keep only the last value. **Import JSON** and the Node SDK receive already parsed values, where the last one has won. The desktop project file limit is 32 MiB.

| Object | Required fields | Optional fields |
| --- | --- | --- |
| Project | `version` equal to 1, `name`, `programs` array of 1–32 items | `description` string up to 4,096 UTF-8 bytes |
| Program | `name`, `source` string, `cases` array | `baseline` source string, `policy`, `accepted` change hash |
| Case | `name`, `evidence`, `expect` | `origin` capture snapshot |
| Evidence | `revision`, `facts` | None |
| Expectation | At least one assertion | `eligible` boolean, `outcome` string, `beliefs` and `checks` maps of names to booleans |
| Policy | `version` equal to 1 | `assumptions` and `invariants` arrays of named predicates |
| Predicate | `name`, `rule` string | None |
| Origin | `kind`, `source`, `evidenceHash`, `contextHash` | `baseline`, `policy`, `property` invariant name |

Names and capture kinds are printable, nonblank labels of at most 120 UTF-16 code units. Program names are unique per project, case names per program and predicate names per policy. Matching uses the exact string, including case. A project can hold up to 10,000 cases across all programs. A test report repeats the observed beliefs and checks of every case, so a suite with thousands of cases and long labels can produce a report far larger than its project. The desktop refuses to export a report above 128 MiB. Use `--filter` or `--program` to narrow it. An empty suite is allowed during authoring.

Each source uses the [Noesis language](LANGUAGE.md). The optional baseline must declare exactly the same input names and types, in any order. A report supplies every declared input once as a boolean or nonnegative integer in the inclusive range 0..2147483647. Its revision starts with an ASCII letter or digit and can contain up to 80 ASCII letters, digits, periods, underscores, slashes or hyphens in total. The policy allows up to 16 assumptions and 16 invariants over input facts. See [formal analysis](ANALYSIS.md) for domains and solver requirements.

## Running cases

Project testing is hypothetical. The Rust engine evaluates the guard, beliefs and checks using an incremental evaluator per suite and per side of the comparison. It accepts no grant, runs no sandbox, writes no ledger and creates no receipt. All cases run against the supplied evidence even outside the policy assumptions. Those assumptions constrain solver queries.

The guard controls eligibility. A false guard gives `skipped`. An eligible decision gives `passed` when all checks hold and `failed` otherwise. A test passes when every explicit assertion matches, including a requested failure or skip. Belief keys are identifiers and check keys are exact quoted labels without the quotes. Hypothetical check values remain available even when the guard is false.

The Rust operations consume JSON objects. All validate the entire input project, including unselected cases. Tests use no solver. Only the update operations return a changed project and the caller chooses when to persist it.

| Operation | Input fields | Result |
| --- | --- | --- |
| `projectValidate` | `project` | `projectHash` |
| `projectTest` | `project`, optional `program` and `filter` | Test report |
| `projectReview` | `project`, optional `program` | Verification report with tests and formal analysis |
| `projectCapture` | `project`, `program`, `changeHash`, case `name`, `kind`, `evidence`, `expect`, optional `property` | Updated project with a new case |
| `projectAccept` | `project`, `program`, `changeHash` | Updated project with recorded intent |

A filter selects an exact case name across the selected programs. A selector matching nothing is an error. A filtered run only speaks for its selected cases. Run a full review before treating a project as verified.

## Reading a report

Reports carry `version: 1`, `projectHash`, `status`, selected case count `total`, failing case count `failed` and ordered `programs`. Each program includes its name, identities, boolean `accepted`, status and ordered cases. Each case includes `name`, boolean `passed`, `actual` with the four expectation fields, an optional baseline outcome `before` and a `differences` array. Each difference records the field, expected and actual values and one-based candidate source line. Outcome mismatches point to the first failing check or the guard. Test reports add variable `elapsedUs` for the suite run and project digest, excluding initial source preparation, suite hashing, transport and final serialization.

Review adds each program's `analysis` with the effective policy, solver status and any comparison, witnesses, reachability, invariant and redundancy results. Compare case `before` to `actual.outcome` to find changed examples, including skipped versus failed decisions that can leave overall acceptance equivalent. Use the matching project case for exact evidence. `analysis.redundant` lists checks removable individually. When comparing a reachable candidate to a baseline, `newlyRedundant` lists redundant labels absent from the prior redundant set. Labels are matched literally. The list is empty if the candidate has no redundant checks or the sources coincide. It is omitted without a comparison, for incomplete analysis or when a required redundancy set is undefined because acceptance is unreachable.

Use the overall status for automation. The first applicable row wins across selected programs. A zero failing-case count alone cannot establish verification.

| Status | Meaning |
| --- | --- |
| `unresolved` | Solver unavailable, resource limit, timeout or incomplete analysis |
| `failed` | A case mismatch, contradictory assumptions, unreachable acceptance or an unproved invariant in a completed review |
| `review` | A changed acceptance set or baseline case outcome still awaits an explicit intent decision |
| `empty` | A selected program has no cases |
| `passed` | All requested checks succeeded |

The review starts solver sessions serially and stops scheduling after 15 seconds, with a five-second budget for an already running session. A second baseline analysis is needed only when candidate redundancy requires comparison. The process allows up to eight simultaneous solver sessions. The Rust cancellation flag is polled between cases and before solver calls. A running solve can finish before cancellation takes effect.

## Preserving a mistake and acknowledging a change

1. Open a copy of Decision lab. Keep the pinned baseline. In Patch review, change `passed == total` to `passed >= total`. In Reply continuity, change `hasReply and not withdrawn` to `hasReply or not withdrawn`.
2. Review each program. Inspect the widened acceptance and invariant violation. Select a violation, inspect its evidence and save a new uniquely named case with the intended outcome `failed`. The existing cases also cover both mistakes.
3. Save and reopen the project. The new tests fail because these candidates incorrectly pass. Restore each original rule and review again. The tests pass and the invariants hold. Reintroducing either edit detects the regression.
4. For an intentional change, inspect the comparison, revise only the expectations you intend to change and review again. Accept the exact current change using its `changeHash` when ready. Acceptance requires a pinned baseline and records intent only. It never advances the baseline, changes expectations or overrides a failed, unresolved or empty review.

Capture requires an explicit outcome. The engine replays formal witnesses against the original snapshot at capture and during validation. A `violation` requires the exact invariant name in `property`, acceptance by the captured candidate and a false invariant. A `widened` witness must pass only the candidate and a `narrowed` witness must pass only the baseline. All three require evidence satisfying the captured assumptions. Omit `property` for every other kind. Manual, generated and counterfactual examples may exercise inputs outside those assumptions.

Capture snapshots candidate source, optional baseline and policy, a descriptive kind, an optional invariant name and hashes binding the snapshot to the case evidence. To reproduce the originating problem, analyze the snapshot's source, baseline and policy and evaluate the saved evidence against the snapshot. A solver may find another valid witness. Editing the intended expectation preserves the origin. To change the evidence, remove the origin and author a separate case. These editable files convey no authority or cryptographic proof of who found or approved a witness.

## Identity and staleness

Hashes use lowercase hexadecimal SHA-256. Source hashes cover the exact UTF-8 text including line endings. Other hashes use Noesis's compact JSON serialization, with JavaScript object key enumeration order and number formatting. Reformatting JSON whitespace preserves identity. Reordering named properties, including nested evidence keys, can change identity.

- `projectHash` covers the entire project, including saved intent. `sourceHash` and `baselineHash` identify the two sources, with a null baseline hash when absent.
- `policyHash` covers the supplied policy or JSON null. `suiteHash` covers the complete ordered cases including origins and expectations, even under a filter.
- `changeHash` covers the array `["noesis/change/1", name, sourceHash, baselineHash, policyHash, suiteHash]`. Both update operations require this current hash. A saved `accepted` hash takes effect only on exact match. Capturing another case clears it.
- `evidenceHash` covers the saved evidence. `contextHash` covers `["noesis/origin/1", kind, property, source, baseline, policy, evidenceHash]` using null for missing fields.

Discard a displayed report if its project identity or selection no longer matches the current draft. A file revision for conflict detection can change even when the parsed project hash stays the same.
