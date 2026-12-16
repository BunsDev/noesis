# Historical policy comparison

An assumption decides which reports count for analysis. An invariant describes what a passing report must satisfy. If a new assumption excludes impossible test counts, two patch rules can agree on every remaining report while the edited rule still accepts two passes from one test. Historical verification keeps the old obligations visible.

## Reading a comparison

Rust `analysis::historical(old, new)` reads the source and policy of each matched program. Input names and types must match. Declaration order can change. Both policies refer to the same input facts. An absent policy imposes no restrictions or properties.

| Field | Question |
| --- | --- |
| `domain` | Did the set of reports satisfying all assumptions widen, narrow, change in both directions or remain equivalent? |
| `comparison` | Among reports allowed by both policies, did the set passing the guard and all checks widen, narrow, change in both directions or remain equivalent? |
| `unrestricted` | Over every declared input, regardless of either policy, did acceptance widen, narrow, change in both directions or remain equivalent? |
| `historicalInvariants` | Does the candidate satisfy each earlier invariant across the earlier domain, including excluded reports and deleted properties? |
| `predicates` | Which named assumptions or invariants were added, removed or rewritten? |
| `witnesses` | Which concrete reports demonstrate these findings, and how does each source evaluate them? |

The directional labels are `widened`, `narrowed`, `both` and `equivalent`. Assumptions limit analysis. They never limit the reports a program accepts at run time. A rule weakened outside assumptions that both revisions share leaves `comparison` equivalent, so any difference in `unrestricted` also needs review. An empty intersection yields `comparison: "disjoint"`. Disjoint domains give no evidence of common behavior. A property is `violated` when a candidate pass in the old domain falsifies it, `proved` when candidate passes exist in that domain and none falsifies it, or `vacuous` when there are no such passes. A violation can predate the change. Inspect the baseline trace before attributing it to the edit.

Names are matched exactly within each group. A rename appears as a removal and an addition. A rewritten rule is `weakened` if it admits a strict superset of the earlier predicate’s true inputs, `strengthened` for a strict subset, `changed` when it gains and loses inputs, or `equivalent` for identical sets. These comparisons cover all declared Boolean and nonnegative 32-bit integer inputs, independent of other assumptions and program acceptance. For example, weakening a redundant assumption can leave the effective domain unchanged. A stronger assumption can hide a failure by narrowing coverage.

## Evidence and limits

- `admitted` and `excluded` demonstrate gained or lost domain membership. `widened` and `narrowed` demonstrate acceptance changes within the intersection. `widenedOutside` and `narrowedOutside` demonstrate them on reports that at least one policy excludes.
- `violation` identifies a historical property by name. Where possible the report includes separate examples from excluded and still-admitted parts of the old domain.
- `predicateGained` and `predicateLost` show a single rewritten rule changing from false to true or true to false. Either example can lie outside both domains.
- Every witness carries typed evidence, a baseline trace, a candidate trace and the flags `oldDomain` and `newDomain`. Both traces are hypothetical evaluations even when a flag is false.

The comparison uses one bounded [local solver session](RUNTIME.md#local-analysis). Each model is evaluated by both prepared programs and checked against the requested relation. A missing solver, timeout, inconclusive answer or replay disagreement returns `unresolved` without partial claims. An input mismatch returns `incompatible`. Empty assumption domains return `contradictory` and identify the affected side. A `complete` solver status describes a finished comparison and can include actual violations. Use the whole project verdict for automation. Models illustrate the result and may differ across solver versions.

Run `cargo test --locked -p noesis-core --test historical_domain -- --include-ignored` with Z3 available. The oracle uses independent truth tables for all four two-Boolean assignments across 36 paired configurations, including reordered declarations. Further checks exercise removed invariants, contradictory assumptions, an incompatible schema and a child process without Z3.
