# Historical verification handoff

The clean modern branch `feature/noesis-projects` at `b6afd45b0df6fce84bcdfcdc2dd93d524ec239fe4ae4ea62f01c7c21d7a73a1f` includes the qualified 0.3 release and descends from `ad9bb05`. Work is isolated in `noesis-history` on `feature/historical-verification`. The analysis editor, earlier worktrees and drafts stay separate.

## Initial control

Use the old release CLI to review `examples/weakened.noesis.json` on its own. The patch assumes the counts are possible and drops the impossible-count test. The reply changes the expected outcome for withdrawal, drops its invariant and replaces the pinned baseline. Preserve this green control when building the comparison against `examples/decision-lab.noesis.json`. Logs and synthetic projects belong under `target/qualification`.

Parallel work separates predicate analysis, case replay and the shared interface. Integration covers paired identities, explicit review, capture, transports, benchmarks, independent review and native qualification. Follow [the brief](NEXT_GOAL.md) and [the earlier gates](PROJECT_HANDOFF.md).
