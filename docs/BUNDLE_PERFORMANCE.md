# Portable verification measurements

At 10,000 cases with one changed row, the new historical review used 94.73 MiB of peak resident memory against 121.69 MiB for the merged 0.4 implementation. Independent bundle verification took 258.90 ms and 139.94 MiB in a fresh process. When every case changed, the bundle verifier needed 253.42 MiB. A small number of differences makes the final report much smaller, but the reviewer still reads and checks every case in both snapshots.

## Reproduce locally

Use the default Cargo target directory, Rust stable, Python 3.9+ on macOS or Linux and Z3 on PATH. The baseline is the merged 0.4 at `36ba4592f7900e686fa26418460aa60d0bf494655284f72305928a4394476d44`, including unrestricted acceptance checks and the delivery fixes. To recreate the reference binary from the same repository, use a fresh directory and the same toolchain. Skip this first block if you already have that executable in `target/qualification/noesis04`.

```sh
set -e
baseline=$(mktemp -d)
git archive 36ba4592f7900e686fa26418460aa60d0bf494655284f72305928a4394476d44 | tar -xf - -C "$baseline"
(cd "$baseline" && cargo build --locked --offline --release -j2 --bin noesis)
mkdir -p target/qualification
cp "$baseline/target/release/noesis" target/qualification/noesis04
```

Run from the 0.5 worktree root. The [history profile](HISTORY_PERFORMANCE.md) produces the two synthetic input files at each size. The [public profile](../crates/core/benches/bundle.rs) then writes the artifacts needed by the [internal profile](../crates/core/benches/bundle/private.rs) and the [CLI comparison](../crates/core/benches/bundle/paired.py).

```sh
cargo build --locked --offline --release -j2 --bin noesis
cargo test --locked --offline --release -j2 -p noesis-core --bench history -- --ignored --nocapture
cargo test --locked --offline --release -j2 -p noesis-core --bench bundle -- --ignored --nocapture
cargo test --locked --offline --release -j2 -p noesis-core --lib bundle::profile -- --ignored --nocapture
python3 crates/core/benches/bundle/paired.py target/release/noesis
```

The output directory is `target/qualification/bundle-perf/`. Inspect `phases.csv`, `internal.csv` and `paired.csv` for individual observations. The initial profile and optimized run are preserved locally under `target/qualification/bundle-measurement/` and `target/qualification/bundle-final/` respectively so subsequent runs can overwrite the working files. These are ignored build outputs. The scripts use synthetic data and never record decisions.

## What the checks establish

- **Unchanged** compares the earlier snapshot with itself. Both current and historical checks pass.
- **Sparse** changes equality to “at least,” excludes impossible counts and replaces one earlier two-out-of-one example with a normal one-out-of-one result. The candidate passes its own checks. Earlier obligations fail on the original example.
- **Dense** uses the sparse candidate and changes every evidence revision identifier. All rows require a before-and-after comparison, with one actual regression. The number of changed rows is separate from the number of broken assertions.

Each Rust run uses a warmup followed by five timed trials for each of the twelve combinations. Public checks compare exported bytes across repeated creates, compare serialized reports across repeated verifications and check the local finding against the fixture. Internal checks reconstruct identities, the historical report and the claim comparison from decoded inputs. These checks use the same solver build throughout. A different valid model can yield different bytes on another solver build.

The CLI driver uses a fresh empty working directory per workload, alternating forward and reverse order after a warmup. It checks all 216 timed calls across six trials per workload. Each triplet comprises 0.4 and 0.5 `review-history` on the same two files plus 0.5 `bundle verify` on the single portable artifact. Every parsed historical report must agree with the other two in that triplet, including the verdict, identities, changed-row count, failures and traces. The command writes JSON into a temporary file. Elapsed time covers launch through process exit. Output checks happen after timing. Peak RSS comes from per-invocation `wait4` statistics, converted to MiB. The figure excludes a simultaneous sum of CLI and solver memory.

## Results on arm64 macOS

The shared machine ran Cargo 1.100.1 and Z3 5.5.0 on 2026-12-16. Observed one-minute load averages ranged from about 76 to 266 in the optimized run and 61 to 284 during initial profiling. Short solver sessions were particularly variable. These medians describe a loaded host. They cannot establish a general speedup, a worst-case bound or a tenfold improvement.

| Cases per side | Changes | 0.4 history ms / MiB | 0.5 history ms / MiB | Paired history delta ms [Q1, Q3] | 0.5 verify ms / MiB |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10 | Unchanged | 72.42 / 26.98 | 94.65 / 26.98 | +26.28 [+5.29, +44.05] | 96.84 / 26.98 |
| 10 | Sparse | 63.33 / 26.95 | 81.19 / 26.97 | +6.72 [−7.39, +18.84] | 72.49 / 26.97 |
| 10 | Dense | 116.67 / 26.96 | 80.03 / 26.98 | +22.66 [−43.45, +79.62] | 101.09 / 26.94 |
| 100 | Unchanged | 145.38 / 27.00 | 96.78 / 26.98 | +18.09 [−56.28, +70.08] | 161.12 / 26.98 |
| 100 | Sparse | 145.22 / 26.96 | 140.45 / 26.97 | +0.45 [−92.22, +50.26] | 72.55 / 26.96 |
| 100 | Dense | 62.00 / 26.97 | 79.44 / 26.95 | +19.53 [+0.73, +51.14] | 107.79 / 26.95 |
| 1,000 | Unchanged | 138.00 / 26.98 | 116.62 / 27.01 | −36.34 [−67.03, +24.58] | 152.26 / 26.98 |
| 1,000 | Sparse | 124.56 / 26.97 | 86.78 / 26.96 | −43.43 [−87.72, +12.01] | 151.45 / 26.95 |
| 1,000 | Dense | 104.77 / 26.96 | 73.50 / 26.95 | −38.36 [−123.80, −1.13] | 112.93 / 33.46 |
| 10,000 | Unchanged | 209.76 / 122.82 | 201.08 / 94.20 | −19.65 [−23.82, −2.90] | 264.96 / 139.84 |
| 10,000 | Sparse | 191.84 / 121.69 | 170.47 / 94.73 | −25.40 [−31.80, −17.06] | 258.90 / 139.94 |
| 10,000 | Dense | 451.43 / 173.78 | 280.99 / 154.51 | −88.23 [−186.02, −13.09] | 399.47 / 253.42 |

Paired differences subtract 0.4 from 0.5 within each trial before taking the median. At 10 and 100 cases some paired runs were slower in 0.5. At 10,000 cases the paired elapsed time and RSS difference quartiles were negative across all three mixes. The historical path now counts successful current cases without constructing a detailed JSON row for each. It still evaluates every assertion and retains failing cases. The ordinary full project report keeps its successful rows.

### Repeated in-memory review

| Cases | Changes | Create ms | Inspect ms | Verify ms | Cancel to join ms | Bundle bytes | Review bytes |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | Unchanged | 58.35 | 0.28 | 37.23 | 20.33 | 13,742 | 1,182 |
| 10 | Sparse | 78.15 | 0.25 | 75.65 | 12.15 | 17,334 | 4,716 |
| 10 | Dense | 47.12 | 0.30 | 56.05 | 25.62 | 21,311 | 8,623 |
| 100 | Unchanged | 51.02 | 1.40 | 44.18 | 0.51 | 96,619 | 1,184 |
| 100 | Sparse | 50.24 | 1.35 | 78.08 | 11.57 | 100,214 | 4,721 |
| 100 | Dense | 45.93 | 2.46 | 41.11 | 0.35 | 144,105 | 47,912 |
| 1,000 | Unchanged | 44.92 | 12.18 | 55.33 | 2.48 | 931,836 | 1,186 |
| 1,000 | Sparse | 116.24 | 13.19 | 173.78 | 2.56 | 935,434 | 4,726 |
| 1,000 | Dense | 68.59 | 17.03 | 65.04 | 1.97 | 1,382,239 | 444,531 |
| 10,000 | Unchanged | 736.43 | 218.96 | 1,022.90 | 10.71 | 9,346,373 | 1,188 |
| 10,000 | Sparse | 308.60 | 186.13 | 238.30 | 6.45 | 9,349,974 | 4,731 |
| 10,000 | Dense | 492.03 | 251.13 | 423.60 | 11.60 | 13,861,316 | 4,446,073 |

These calls consume decoded JSON. Inspection returns a copy of the complete artifact. Verification performs its own integrity and policy checks. Export and review sizes are compact UTF-8 JSON. Cancellation runs on a separate worker with a signal after approximately one millisecond. All 60 measured requests returned cancellation diagnostics. The interval includes scheduling and joining the worker. A check can wait for an active solver call or serialization step. The unchanged 10,000-case in-memory run exceeded one second while the fresh CLI run finished in 265 ms. Host load changed between runs, so these measurements cannot establish a penalty for reuse.

### Where time goes at 10,000 cases

Times are independent median milliseconds. Several measurements overlap and the phases were run at different host loads. Do not sum or subtract them to estimate total elapsed time.

| Measurement | Sparse | Dense |
| --- | ---: | ---: |
| Read recently written bundle from disk | 0.8253 | 3.0555 |
| Strict JSON decoding | 59.4655 | 206.4431 |
| Structural checks on the decoded envelope | 0.0037 | 0.0059 |
| Build field and case identities for both revisions | 34.0629 | 33.9604 |
| Compute complete content hash | 33.7914 | 50.5277 |
| Prepare current source without cache | 0.0352 | 0.0343 |
| Reuse prepared current source | 0.0006 | 0.0008 |
| Compile current source to Wasm as a separate control | 0.0034 | 0.0033 |
| Validate current project including project hash | 26.3729 | 32.7565 |
| Current project digest alone | 9.1120 | 15.0710 |
| Current regression suite with full case report | 45.7663 | 47.4638 |
| Earlier case replay with changed rows | 14.0431 | 52.0069 |
| Formal current and historical analyses including solver startup | 81.0741 | 147.1402 |
| Replay historical witness traces | 0.0600 | 0.0606 |
| Construct local historical report including review and replay | 92.9107 | 123.6690 |
| Match supplied findings including witness validation | 0.0735 | 8.0141 |
| Serialize final review | 0.0108 | 4.9550 |

Wasm compilation is a control for language cost. Verification uses prepared programs without executing a grant. The cached preparation measurement reuses source-only state. The benchmark repeatedly checks every obligation and never reuses an earlier verdict.

The initial implementation copied the entire supplied claim for comparison. The 10,000-row dense workload spent 24.87 ms matching supplied findings against the local result, versus 0.10 ms for one changed row. The optimized verifier borrows the supplied claim and copies only when it must substitute an independently validated alternative witness. The size check now counts output bytes without retaining a second serialized buffer. The optimized dense comparison spent 8.01 ms matching findings and the median peak RSS of the dense verification CLI went from 325.33 MiB to 253.42 MiB. These were separate profiling runs at different loads, so the timings do not isolate the effect of each change. Neither change reuses an earlier verdict.

Rebuilding identities and decoding the two snapshots remain significant costs at large sizes. Measure streaming canonical hashes before increasing concurrency. Reusing a prepared source is cheap. Caching review results across edits would require correct invalidation of both revisions, policy inputs, expectations and solver configuration. Additional workers can overlap solver startup but increase peak memory. Repeat on a quieter host before choosing parallelism or changing solver scheduling. No SQLite settings or recording paths are involved.

## Editing and earlier qualification controls

The final solver-enabled Chromium run used a single project with repeated clean-build evidence and unique case names. Inspection includes file import and waiting for the unverified view. Verification runs from the button click to a visible local verdict. After creating a draft, the edit sample measures a synthetic source input to the second animation frame. It excludes subsequent solver time. These are individual observations from the automated browser run.

| Cases | Inspect ms | Verify ms | Edit ms |
| ---: | ---: | ---: | ---: |
| 10 | 42 | 107 | 15.8 |
| 100 | 28 | 105 | 12.8 |
| 1,000 | 114 | 115 | 10.9 |
| 10,000 | 1,098 | 267 | 15.8 |

Separate archive controls against 0.1 measured startup at 62.13 → 6.78 ms, execution at 0.135 → 0.072 ms and compilation at 0.031 → 0.037 ms. This compares different generations of the engine. No general tenfold speedup follows from these results. The [matched SQLite harness](PROJECT_PERFORMANCE.md) checked FULL synchronous commits and identical connection settings. Median elapsed time across 24 pairs per workload was 1.56 → 1.24 ms for patch, 1.46 → 1.25 ms for research and 1.36 → 1.25 ms for continuity against the historical control at `22486ff`. The research and continuity paired interquartile ranges crossed zero. Recording and recovery code did not change.
