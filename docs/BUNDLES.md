# Independent verification bundles

A reviewer receives one UTF-8 JSON file ending in `.noesis-bundle.json`. An installed Noesis engine and local Z3 reproduce formal results offline. The reviewer needs no original paths or ledger. Start with [the walkthrough](BUNDLE_EDITOR.md) or [the CLI and SDK](BUNDLE_CLI.md). The [examples](../examples/bundles/) use synthetic evidence.

## Questions to ask in order

1. Can this build read the artifact? Malformed JSON, repeated keys in original text, missing mandatory sections and invalid project schemas cause diagnostics. An unsupported bundle version requires a compatible reader.
2. Do the identities match? Inspection validates the snapshots and compares component and document digests. It does not run the formal comparison.
3. Can the claims be reproduced? Verification runs the local engine on the supplied inputs. The result can be reproduced, inconsistent, incompatible or unresolved.
4. What does the policy establish? Read the local policy status and program details. A reproduced failure means the author accurately reported a problem. A reproduced empty suite still has no cases. A passing project only describes the supplied evidence and modeled rules.
5. Which changes require a decision? Inspect pending program names, saved baseline intent and the exact historical acknowledgement. Independent verification checks applicability. Only the reviewer can judge whether the recorded decision was appropriate.

An author can change every field and recompute every digest. A file cannot establish the sender's identity, that facts were observed, or that the author included the right earlier project. Compare the input identity against a separately trusted revision where that matters. The [inconsistent example](../examples/bundles/inconsistent.noesis-bundle.json) has correct digests and claims a pass. Replay disproves it.

## Version 1

| Field | Contents |
| --- | --- |
| version | Integer 1 |
| engine, solver | Producer package version and Z3 version string, or unavailable for an unsuccessful version query |
| configuration | Language semantics and analysis budgets. The recipient uses local settings and checks compatibility. |
| project | Complete current [version 1 project](PROJECT_FORMAT.md), including sources, policies, baselines, evidence, cases and capture origins |
| previous | Optional complete earlier project. Its presence selects historical verification. |
| acknowledgement | Optional comparison hash for an intentional change with a passing current project |
| claim | Deterministic full project review or [historical report](HISTORY.md) with material replay rows, formal findings and examples |
| identities | Component digests in project, program and case order, with names for locating differences |
| contentHash | Digest of the ordered field digests |

Unknown envelope fields are rejected. Keep incidental timestamps, local paths, notes about handling and other machine metadata outside the file. Noesis adds no executable, credential, authorization or receipt. User-authored text, source, descriptions, facts and prior captures travel intact and can contain private information. Inspect the preview before sharing. Removing evidence creates a different project.

Use the [existing JSON identity rules](PROJECT_FORMAT.md#identity-and-staleness). Hash each of version, engine, solver, configuration, project, previous, acknowledgement, claim and identities in that order using lowercase SHA-256 of compact Noesis JSON. An absent optional field contributes JSON null to the list. Hash the two-element array containing the string `noesis/bundle/1` and that list. The envelope's key order and whitespace are immaterial. Nested key order and array order participate in the existing project identities. Preserve them when exchanging files. Component hashes use the JSON value of source, baseline, accepted, assumptions, invariants, evidence, expect and origin with null for absent values. The project format also uses raw source hashes in its own reports.

## Local checks and limits

The verifier validates both projects and recomputes the supplied review. It checks each supplied formal example on its original facts, including traces, domain membership and the precise claimed relation. An alternative valid model for the same ordered obligation is accepted. Historical invariant violations distinguish examples inside and outside the current assumptions. Other differing report fields remain significant. The 0.6 verifier accepts the 0.5.0 and 0.6.0 producers for version 1 with exactly matching settings. Older readers may require their original engine version. A different Z3 version can supply another valid witness. Keep the original solver build for byte-level comparisons.

The local report contains the engine, solver, supplied content identity, structural and integrity results, reproduction status, policy, pending programs, current case counts, formal status, witness count, discrepancies and the recomputed report. Look in each historical row's replay for earlier case totals and missing assertions. A supplied acknowledgement applies only to its exact pair and a pending comparison with a passing candidate. It cannot erase a failing case, an incompatible program or an unresolved proof. The editable copy starts a fresh comparison.

When formal work cannot finish, review the concrete test results and witnesses that could be checked. A concrete contradiction can disprove a claimed pass even when formal analysis remains unresolved. An incomplete supplied analysis warrants a fresh export. A diagnostic includes the failed operation or discrepancy path and the next action where possible. Invalid files can fail before a report exists.

The file limit is 96 MiB. The CLI accepts project files up to 32 MiB each. Each project has at most 32 programs and 10,000 cases. The [runtime limits](RUNTIME.md) apply to each solver session. The verifier checks at most 64 program rows per report group and 128 witnesses per row. Cancellation is cooperative and can wait for decoding, hashing or an active solver call. Expanded JSON and decision traces can take substantially more memory than file size. See [measurements](BUNDLE_PERFORMANCE.md).

Existing projects, historical reports, standalone programs and decision records keep their formats. Create a bundle from the original project files. An older report alone cannot restore missing snapshots. No automatic migration occurs.
