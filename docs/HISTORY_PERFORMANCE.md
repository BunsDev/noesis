# Historical review performance

## Reproduce

Run from the worktree root with the release CLI from `feature/noesis-projects` at `b6afd45` available in the sibling worktree. Supply a different path to the 0.3 executable as the script argument if necessary. Use Python 3.9+ on macOS or Linux, local Z3 on PATH, the default Cargo target directory and locked dependencies available offline.

```sh
cargo build --locked --offline --release --bin noesis
cargo test --locked --offline --release -p noesis-core --bench history -- --ignored --nocapture
python3 crates/core/benches/history/paired.py ../noesis-projects/target/release/noesis
```

The [Rust harness](../crates/core/benches/history.rs) writes synthetic project pairs and `review.csv` under `target/qualification/history-perf`. The [CLI driver](../crates/core/benches/history/paired.py) writes `paired.csv` in the same directory and prints medians with inclusive quartiles. Both harnesses use one warmup and nine timed runs at each size. Neither writes decisions.

## What each trial checks

The workload follows the [0.3 patch mix](PROJECT_PERFORMANCE.md) with an explicit eligibility, outcome, belief and check assertion per case. The earlier final case reports two passes for one test. The candidate permits excess passes, replaces that report with one pass out of one, changes the expected outcome and belief, and adds an assumption excluding excess passes from formal analysis. The old rule stays pinned. The new project passes its own review. Historical review must fail exactly one earlier case, including at 10,000 cases. The in-memory runs require identical serialized reports at each size.

- In-memory review starts with two decoded projects. It measures validation, hashing, current review, earlier case replay, historical formal analysis and report construction. Solver startup is included. File I/O, JSON decoding, final report serialization and dropping the returned object are excluded.
- Replay alone uses the same program objects and their existing prepared-program cache. It runs every earlier case through both sources. The report retains the changed row and counts. This measurement overlaps review.
- A separate cancellation trial starts a review on a worker thread, waits approximately one millisecond, signals cancellation and times the interval from the signal until the worker returns a cancellation diagnostic. A review already finished is excluded from cancellation latency. Scheduling can delay the worker or the signal. These samples cannot establish a worst-case bound. Cancellation is cooperative and can wait for an in-flight solver call.
- CLI trials alternate between forward and reverse order. They compare 0.3 and current single-project review on the same candidate file, then compare both to current historical review with the earlier file too. They check matching candidate hashes and expected exit codes. Timing spans process launch through exit, including file reads and writing JSON to a temporary file. Output checks run after timing. Peak resident memory uses the operating system's per-invocation `wait4` high-water mark, converted to MiB. It is neither a heap allocation count nor the sum of simultaneous CLI and solver memory.

## Release observations

These are medians from a shared arm64 macOS machine on 2026-12-16, with Rust 1.100.1 and Z3 5.5.0. One-minute load averages were about 101 at the start and end of the run. The timings varied sharply even for queries with the same formal structure. In-memory trials ran before the CLI trials. Comparing the two tables by subtraction would confound host load and measurement boundaries.

| Cases per snapshot | In-memory historical review, ms | Earlier case replay alone, ms | Cancellation to worker return, ms |
| ---: | ---: | ---: | ---: |
| 10 | 190.14 | 0.025 | 55.61 |
| 100 | 267.38 | 0.120 | 120.76 |
| 1,000 | 373.30 | 1.192 | 0.70 |
| 10,000 | 798.71 | 14.404 | 5.97 |

Every timed cancellation request produced a cancellation diagnostic. The long delays for smaller suites are consistent with reaching solver work before the signal. Larger suites can encounter the cancellation flag during validation. The actual cancellation phase was not instrumented. Keep editing independent from waiting for any one worker.

| Cases | 0.3 review, ms / MiB | 0.4 review, ms / MiB | 0.4 historical review, ms / MiB | Paired historical minus 0.3, ms [Q1, Q3] |
| ---: | ---: | ---: | ---: | ---: |
| 10 | 180.71 / 26.95 | 164.74 / 26.97 | 318.27 / 26.97 | +124.51 [49.13, 217.35] |
| 100 | 25.56 / 26.95 | 24.89 / 26.95 | 36.70 / 26.97 | +10.95 [10.79, 15.29] |
| 1,000 | 57.74 / 26.97 | 37.41 / 26.95 | 126.40 / 26.97 | +58.77 [44.73, 100.91] |
| 10,000 | 126.92 / 83.88 | 211.07 / 84.14 | 334.06 / 121.44 | +144.99 [117.88, 198.64] |

The paired deltas subtract each matching trial before taking the median. On the identical single-file operation at 10,000 cases, the median paired change was +10.50 ms with quartiles −21.22 and +94.18 ms. The single-file delta quartiles spanned zero at all sizes. Repeat on a quiet host before attributing the difference to a code change. Historical review performs additional work and detected the violation in every trial. The single-file reviews all passed.

Each 10,000-case input occupied about 5.1 MB. The historical CLI emitted 7,705 bytes for the one changed row and associated analysis, compared with 4,880,317 bytes for the ordinary full report. The historical report can grow with the number of changed cases. In this workload, a compact report still required two decoded input documents and current project verification. Profile the peak cost of constructing the current case report before adding more replay workers. The replay traversal alone was a small share of the full review. No changes to ledger settings or durability enter these tests.

## Browser and durable decisions

The Playwright history tests compared a saved snapshot with the same draft in Chromium. One observation per size from the solver-enabled verification run includes the library selection, transport, review and wait until the result appeared. The edit column measures a synthetic textarea input through the second animation frame after review. It excludes the time to finish rechecking the edit. These observations describe the automated run under load and give no latency guarantee.

| Cases | Selection to visible result, ms | Edit to second frame, ms |
| ---: | ---: | ---: |
| 10 | 405 | 14.9 |
| 100 | 237 | 6.4 |
| 1,000 | 116 | 13.2 |
| 10,000 | 286 | 15.4 |

The separate `sh crates/core/benches/projects/paired.sh` durability check compared `22486ff` with this candidate across 24 matched pairs per workload under identical SQLite settings. Median elapsed times in milliseconds were 11.74 → 11.00 for patch, 11.85 → 11.94 for research and 14.67 → 8.93 for continuity. All three paired elapsed difference interquartile ranges crossed zero. Leave synchronous commits, reservation handling and recovery unchanged.

The archive benchmark against 0.1 measured median startup at 127.76 → 7.87 ms and in-memory execution at 0.173 → 0.080 ms. Compilation took 0.049 → 0.094 ms. Startup includes process overhead. These comparisons cannot establish a general tenfold speedup or isolate the contribution of historical review.
