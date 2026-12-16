# Discover missing tests and explain failures

Generation asks which behaviors the suite has yet to exercise. Explanation starts with one report and searches for a nearby passing report. Both operations are local, hypothetical and read-only. They use the [same typed predicates, assumptions and solver as analysis](ANALYSIS.md). They cannot authorize an assessment, create a receipt or change project expectations.

## Find gaps in a suite

Pass `source`, an optional [policy](LANGUAGE.md#analysis-policy-version-1) and an optional array of up to 10,000 existing evidence reports in `covered` to `generate`. Each report must type-check. Reports outside the assumptions do not count toward coverage. Expectations, revision labels and past outcomes do not determine coverage. The current program evaluates every supplied report.

The generator searches for these targets in order.

1. A pass, an eligible failure and a false guard. Seeing both eligible and skipped reports exercises a guard transition. Other facts may change between the reports.
2. An eligible report failing each check in isolation. Every other check must be true.
3. Each Boolean assignment for up to four Boolean inputs. With more inputs, the generator targets all four settings of each adjacent pair of Boolean inputs in declaration order.
4. Each integer input at zero, one and 2,147,483,647. For direct comparisons between that input and an integer literal in the program or policy, also try the literal and each in-range neighbor.

A successful result has `status: "complete"` and a `cases` array. Each item contains `evidence`, the observed `outcome` and a list of newly exercised `goals`. A single example may cover multiple targets, which are then removed from the search. Already covered and impossible targets produce no examples. An empty result means all reachable targets in this list are covered. It says nothing about every possible path or fault. The search does not minimize suite size.

Review an example before saving it. For instance, the edited patch rule might accept a report containing more passes than tests. The observed outcome would be `passed`. A regression intended to reject such a report should expect `failed`. With the assumption `passed <= total`, that report is excluded from generation.

## Find a nearby passing report

Pass `source`, optional `policy` and a typed `evidence` report to `explain`. The starting report can violate assumptions. Every proposed replacement must satisfy them, the guard and every check. Invariants remain independent properties for analysis. They never silently restrict the search.

- `failed` lists violated assumptions followed by either the false guard or failed checks on the original evidence.
- An entry in `checks` has `independent: true` when a report in the domain can satisfy the guard and all other checks while failing this check. Removing this check alone would widen acceptance. This does not require changing only one input.
- `changes` names the facts changed in the proposed `evidence` with their original and replacement values. `requiredChanges` is stronger. For each listed fact, keeping its original value makes passing impossible even when every other fact is free to change.

The objective first minimizes the number of differing input facts. For equal counts it minimizes `distance`, the sum of absolute differences across integer inputs. Boolean changes contribute to the count alone. Revision strings and derived beliefs never enter the cost. A change to one integer by a million units therefore beats changes to two facts by one unit each. A passing report inside the domain needs zero changes. Tied solutions can differ between solver versions.

The search starts with a concrete passing model and uses binary search over nonnegative integer bounds. A replayed model tightens the upper bound. Only an unsatisfiable query can increase the lower bound. After the count is proved minimal the search fixes that count and optimizes distance. Each model is checked against the original predicates, assumptions and active bounds.

| Status | Meaning |
| --- | --- |
| `minimum` | Both optimization stages finished with matching upper and lower bounds. |
| `alternative` | A replayed passing report is available but optimization was interrupted. Inspect `reason`. No minimality claim applies. |
| `unreachable` | The assumptions admit reports, but none can pass. |
| `contradictory` | No report satisfies the assumptions. Applies to generation too. |
| `unresolved` | The solver could not complete the required queries. Inspect `reason`. Applies to generation too. |

Both operations share the [local solver limits](RUNTIME.md#local-analysis). A missing solver or exhausted budget must never be interpreted as proof that a suite is adequate. Malformed requests and invalid evidence return diagnostics. Replay confirms behavior under the supplied rule. It does not show that a proposed fact is true in the world.

Run `cargo test --locked -p noesis-core --test generate -- --include-ignored` with Z3 installed. The finite oracle compares the optimization result for each of 18 starting reports across four programs with exhaustive enumeration of all 18 possible destinations in their restricted domain. Other tests exercise counts before distance, a distance exceeding signed 32-bit range, Boolean combinations, coverage suppression and solver absence.
