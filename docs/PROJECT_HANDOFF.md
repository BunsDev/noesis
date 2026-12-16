# Noesis 0.3 project handoff

Implementation started from the clean modern `feature/decision-analysis` candidate at `ad9bb05c77c92bd6236a4862d26e9d9ac109e3e1e82b82e4f11a5baf267a10e8` on 2026-12-16. The isolated sibling worktree is `noesis-projects` on `feature/noesis-projects`. The older checkout, earlier analysis build, sessions and ledgers stay separate.

## Initial checkpoint

The project engine owns strict schema validation, tests, review and witness capture. The solver extension owns coverage suggestions and counterfactuals. The interface connects both editors to the same Rust operations. Integration owns native storage, CLI, SDK, HTTP, performance comparisons and the local application build. A project is a portable JSON document with deliberately chosen expectations. Its operations must never issue a grant or write an assessment.

Acceptance requires both regression journeys, real native save and reopen, report export, successful qualification with and without Z3, paired disk measurements, independent review and a clean local branch. Use synthetic data throughout.
