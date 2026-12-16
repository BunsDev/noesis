# Project and durable decision measurements

## Reproduce

Run these commands from the repository root with Rust, Python 3, Z3 on PATH, the locked dependencies available offline and the pre-optimization commit in local Git history. The harnesses use synthetic evidence and disposable files. They leave raw timings under `target/qualification/perf`.

```sh
export CARGO_TARGET_DIR="$PWD/target/qualification/perf/build"
cargo test --offline --release --locked -j2 -p noesis-core --bench projects -- --ignored --nocapture
python3 crates/core/benches/projects/summarize.py target/qualification/perf/projects.csv
sh crates/core/benches/projects/paired.sh
```

For repeat measurements, the shell script accepts `build` and `run` separately. Rebuild both binaries after any code or dependency change. The raw columns record elapsed and process CPU nanoseconds per workload. Process CPU includes worker threads and excludes Z3 subprocess time. Elapsed analysis time includes solver startup and teardown.

## Project workload

The [suite harness](../crates/core/benches/projects.rs) generates one patch program, a comparison baseline, a count assumption and a clean-build invariant. Reports alternate passing, failing and skipped decisions with different test counts and revisions. Cases assert eligibility, outcome, a belief and a check. The harness checks each incremental result against owned evaluation before timing, then checks the suite and the comparison. One warmup precedes nine measured trials. Phase order reverses after each trial.

Each workload measures these separate boundaries.

- Preparation builds one uncached candidate with parsing, resolved slots and hashing. It is averaged over 50 calls.
- Owned and incremental evaluation traverse the suite using one prepared candidate, with fresh series setup per traversal for the incremental path. Small suites repeat to reach 5,000 reports per trial. The two-thread alternative splits each traversal in half, uses independent incremental state and includes spawning and joining a worker.
- Loading reads a warm filesystem file, decodes pretty JSON and validates the entire project including its hashes.
- Testing starts from a decoded request and calls `projectTest`. It includes validation, identity calculations, candidate and baseline evaluation, expectation comparison and construction of the complete result.
- Analysis compares the same two programs with the same policy in each size class. No case data enters this solver query.
- Serialization encodes the complete test result to compact JSON. All timings include dropping temporary results. These operations overlap, so adding the columns would misstate total latency.

## Matched durable runs

The [paired harness](../crates/core/benches/projects/paired.sh) compiles the same [driver](../crates/core/benches/projects/durable.rs) against the original Rust runtime at `22486ff4cc010e3708c690d85b7da92a2a749424c4956b8ec27d0dde8ce34ad8` and a copy of the current sources. The original is the baseline used by the [previous measurements](PERFORMANCE.md). It adds read-only assertions in both temporary copies to inspect the same SQLite connections used by the runtime. Both must have synchronous FULL, DELETE journaling, foreign keys enabled, fullfsync off and autocommit active before the batch.

Each of 24 paired trials runs the two binaries back to back, alternating which runs first. Each binary creates a new database per example, records four warmup requests and times 16 fresh granted decisions with matching IDs and alternating reports. This leaves both independent commits, worker execution and verified readback in the timed path. Setup and an additional verification of every stored decision are outside the timer. Paired differences subtract the original batch mean from its matching candidate mean before computing quantiles. A negative difference favors the candidate.

## Release observations

Local arm64 macOS measurements on 2026-12-16 with Rust 1.100.1 and Z3 5.5.0. The machine was shared, with a one-minute load average of 61.5 at suite start. Treat the elapsed results as observations under contention. Medians below are in milliseconds per suite except that preparation is per program.

| Cases | Prepare | Owned | Incremental | Two threads | Load | Test | Analysis | Serialize |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 0.0166 | 0.0012 | 0.0011 | 0.516 | 0.154 | 0.133 | 16.29 | 0.016 |
| 100 | 0.0109 | 0.0154 | 0.0122 | 0.244 | 0.633 | 1.134 | 12.73 | 0.040 |
| 1,000 | 0.0133 | 0.1332 | 0.1110 | 0.586 | 3.987 | 3.643 | 193.04 | 0.222 |
| 10,000 | 0.0159 | 1.3814 | 1.3130 | 0.862 | 42.088 | 38.043 | 12.64 | 2.023 |

The 1,000-case analysis trial had an elapsed interquartile range of 42.89–345.72 ms for the identical query used at every size. The 10,000-case project occupied 5,103,549 bytes. Its test phase had an elapsed interquartile range of 36.72–40.32 ms. The median CPU costs for loading, testing and serialization were 35.22, 33.47 and 1.82 ms respectively.

The incremental path used less CPU than owned evaluation at every size. At 10,000 cases, incremental CPU was 1.034 ms against 1.178 ms owned. Two threads reduced that traversal's median elapsed time by 0.451 ms but raised its CPU cost to 1.220 ms. At every smaller size the second thread increased elapsed time. This trial isolates a single candidate traversal and does not demonstrate a gain for the complete regression runner. Keeping a separate sequential series per program and baseline avoids worker setup while allowing case-by-case cancellation. Profile loading, validation, hashing and report construction before adding parallelism to scalar evaluation.

### Durable decisions under contention

The complete paired run lasted from 03:37:53 to 03:45:08 CST. The one-minute host load average was 66.92 at the beginning and 59.18 at the end. A disk sample during the run showed about 13,000 disk transfers per second and 3% idle CPU. The absolute elapsed times differ dramatically from the earlier submillisecond medians and should only be compared within this run. The candidate used the same ledger, runtime, compiler, language and prepared evaluator sources as `ad9bb05`.

| Example | Original elapsed ms | Candidate elapsed ms | Median paired change ms [Q1, Q3] | Faster pairs | Original CPU ms | Candidate CPU ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Patch | 148.40 | 156.39 | +29.05 [−32.53, +56.24] | 9/24 | 5.59 | 5.82 |
| Research | 141.96 | 154.39 | +20.19 [−21.78, +80.00] | 10/24 | 5.50 | 5.87 |
| Continuity | 170.37 | 153.34 | −5.96 [−28.36, +16.54] | 14/24 | 6.67 | 5.98 |

The candidate was slower on patch and research by both median metrics, faster on continuity. The paired elapsed and CPU interquartile ranges of the differences all span zero. The trial leaves the historical durable-write concern open. It gives no consistent direction across examples to justify changing the ledger. Preserve the two synchronous commits and verified readback. Repeat on a quiet disk before attributing the variation to runtime changes.

### Browser responsiveness

The release-backed Chromium project test imported 10,000 synthetic cases in 920 ms to the first visible result. The next edit took 5.8 ms from dispatching input to the second animation frame. An earlier run observed 924 ms and 6.9 ms. This includes browser work and transport and uses a different fixture from the Rust phase measurements. The frame measurement checks how quickly the page can paint while verification is pending. It excludes human typing latency and does not measure solver completion. Run `npm run verify` and look for the `10k upload` line. These two samples do not establish a latency guarantee.
