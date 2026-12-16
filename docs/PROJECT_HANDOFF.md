# Noesis 0.3 project handoff

Implementation started from the clean modern `feature/decision-analysis` candidate at `ad9bb05c77c92bd6236a4862d26e9d9ac109e3e1e82b82e4f11a5baf267a10e8` on 2026-12-16. The isolated sibling worktree is `noesis-projects` on `feature/noesis-projects`. The older checkout, earlier analysis build, sessions and ledgers stay separate.

## Initial checkpoint

The project engine owns strict schema validation, tests, review and witness capture. The solver extension owns coverage suggestions and counterfactuals. The interface connects both editors to the same Rust operations. Integration owns native storage, CLI, SDK, HTTP, performance comparisons and the local application build. A project is a portable JSON document with deliberately chosen expectations. Its operations must never issue a grant or write an assessment.

Acceptance requires both regression journeys, real native save and reopen, report export, successful qualification with and without Z3, paired disk measurements, independent review and a clean local branch. Use synthetic data throughout.

## Integration checkpoint

The release WebView in a separately identified QA copy created Count verification from the patch draft, pinned a baseline and added Possible counts. An edit to `passed >= total` produced a violation with total 1 and passed 2. The author chose `failed`, saved Reject impossible counts and saw one failure. Restoring equality cleared old results, passed the case and proved the property. The native library saved the project and reopened it with the rule, baseline, property and case intact. Reintroducing the mistake triggered the regression and enabled report export. Rebuilding the broken candidate from the saved case origin and running the CLI produced a JSON object equal to the exported report.

Local evidence is under `target/qualification/` in this worktree. The native file is `native-library/Count-verification.noesis.json`, the export is `native-exports/Count-verification.review.json` and the reconstructed candidate is `reproduced.noesis.json`. These are synthetic artifacts. Existing sessions were left alone.

Initial bridge checks waited on a concurrent Cargo build and timed out. Separate compilation from the UI timeout. Two overlapping desktop builds left rustdoc unable to locate a dependency during doctests. The isolated rerun passed. The native automation session lost its connection mid-edit and resumed against the same running window. Independent review identified conflicting backup IDs, stale baseline labeling, multi-case repair friction and unchecked witness labels. These items need targeted reruns.
