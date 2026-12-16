# Prepared programs and the runtime benchmark

## Reuse a program in Rust

`prepared::prepare` returns a shared immutable program. Its typed AST, resolved view slots, source digest and lazily built preview template depend only on source. The process-wide FIFO holds up to 16 entries and 128 KiB of exact UTF-8 source, including comments and original line endings. Existing grammar caps bound each entry's other allocations. The parser version and Wasm configuration are fixed for the process lifetime. Eviction releases the cache's reference. Other owners can keep their handles. Call `Prepared::new` to bypass the cache.

```rust
use noesis_core::prepared::prepare;
use serde_json::Value;

fn analyze_reports(source: &str, reports: &[Value]) -> noesis_core::Result<()> {
    let program = prepare(source)?;
    let mut series = program.series();
    for report in reports {
        let result = series.evaluate(report)?;
        println!("guard={} checks={:?}", result.guard, result.checks);
    }
    Ok(())
}
```

`Prepared::evaluate` validates the complete report and returns owned scalar slots, guard and check results for hypothetical rule analysis. Slots contain inputs followed by beliefs in declaration order. Binding checks keys in place when reports follow declaration order and falls back to lookup by name for reordered facts. A caller-owned `Series` reuses a private binding buffer, validates each new report before updating the last successful result, tracks changed slots using direct dependency masks, propagates changed beliefs in declaration order and reuses unaffected checks. It returns a borrowed result. Drop the series to release retained values. Neither analysis API issues grants, runs Wasm or writes receipts.

Existing previews, runs and verification use the shared prepared representation. Rust's `Plan.program` now holds an `Arc<Prepared>` that dereferences to `Program` and serializes as before. Preview still stops at the guard and display data. Granted dispatch lazily validates the module and instantiates a fresh worker with its own store, fuel and arguments. The attempt is committed before executing checks. An independent native evaluation still checks the worker's results. Verification regenerates the module bytes from the typed tree and replays the recorded decision.

The ledger reuses prepared INSERT statements and the digest computed when reserving the attempt. Each write still commits independently with synchronous FULL. Readback validates the stored record. Canonical encoding streams escaped strings to one buffer, sorts keys only when array indices occur, and retains JavaScript number formatting. Verification omits receipt fields during attempt hashing without cloning the full record. It checks generated snapshot fields in insertion order since identifiers cannot be numeric keys.

## Reproduce

From the repository root after installing the locked Rust dependencies, run each command separately on an idle machine.

```sh
sh crates/core/benches/decision/baseline.sh
cargo test --release --locked --offline -p noesis-core --lib decision_profile -- --ignored --nocapture
```

The first command exports commit `22486ff4cc010e3708c690d85b7da92a2a749424c4956b8ec27d0dde8ce34ad8` into a temporary directory under target, adds the same [harness](../crates/core/benches/decision/mod.rs) excluding prepared-only operations and removes that temporary directory on exit. The second command measures the current checkout. Neither needs a solver or the 0.1 private archive. The separate SDK comparison in [rewrite progress](REWRITE_PROGRESS.md) has different inputs and timing boundaries.

The harness runs one warmup batch and 15 measured batches for each operation. Reports alternate within each batch, reversing order on successive batches. Each pair differs in revision and one fact. The generated large program uses 32 inputs, 32 beliefs and 32 checks. The harness compares both reports' slots, guard and check vectors across evaluation strategies, checks Wasm agreement and verifies sample receipts before timing. Each new granted decision uses a fresh attempt ID. The file ledger uses a disposable directory. Output includes calls per batch, median nanoseconds per call and the interquartile range for both elapsed and process CPU time.

## Local measurements

Release builds on arm64 macOS. Baseline and candidate were separate runs on a shared machine. Columns show medians in microseconds. Cold preparation includes parsing, view resolution and source hashing. Wasm timing starts with bound slots. Recorded runs include the full write and readback path. Timings overlap and should not be added.

| Patch review | CPU before | CPU after | Elapsed before | Elapsed after |
| --- | ---: | ---: | ---: | ---: |
| Parse + emit | 8.730 | 6.330 | 8.870 | 6.330 |
| Cold preparation | — | 7.490 | — | 7.493 |
| Fresh parse, bind and evaluate | 8.220 | 6.290 | 8.255 | 6.312 |
| Repeated evaluation with an existing parsed tree or prepared handle | 0.865 | 0.068 | 0.882 | 0.068 |
| Incremental evaluation, borrowed result | — | 0.049 | — | 0.049 |
| Full preview | 18.560 | 2.900 | 18.920 | 2.901 |
| Wasm setup + execution, now reusing validation | 4.690 | 0.430 | 4.729 | 0.437 |
| Granted run in memory | 89.333 | 35.466 | 90.548 | 35.475 |
| Granted run on disk | 685.000 | 767.000 | 902.166 | 875.364 |
| Verify | 44.083 | 13.466 | 44.095 | 13.475 |
| Canonical record | 5.800 | 2.360 | 5.795 | 2.362 |
| History of 50 | 572.250 | 462.500 | 573.125 | 462.614 |

| CPU per report in µs | Before with parse | Before already parsed | Warm owned | Incremental borrowed | Preview before → after | In-memory run before → after | Verify before → after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Patch | 8.220 | 0.865 | 0.068 | 0.049 | 18.56 → 2.90 | 89.33 → 35.47 | 44.08 → 13.47 |
| Research | 7.390 | 0.666 | 0.071 | 0.035 | 15.40 → 2.98 | 74.33 → 38.83 | 43.82 → 13.00 |
| Continuity | 9.450 | 0.898 | 0.091 | 0.074 | 18.17 → 3.45 | 80.33 → 39.03 | 49.38 → 15.00 |
| Large | 64.720 | 4.115 | 0.703 | 0.202 | 135.50 → 16.73 | 477.27 → 179.20 | 329.42 → 70.92 |

These are the initial baseline and the qualification run at `484e57f`. For the same owned scalar outputs, keeping a prepared handle saved 5.9–12.7× CPU relative to keeping the original parsed tree. The public binder previously constructed ordered JSON that the scalar caller discarded. Even with the candidate's faster binder, requesting this additional JSON cost 0.337 µs total on patch. The scalar path still validates the full input. The separately measured incremental path returns borrowed results and was 12.1–20.4× faster than the original parsed path in these one-fact edits. It excludes setup and depends on which expressions change. Inputs already in declaration order benefit most. The old fresh-parse column includes work that callers retaining a parsed tree already avoided.

Patch warm evaluation had a CPU interquartile range of 0.066–0.070 µs and preview 2.82–2.95 µs. The patch file ledger's elapsed interquartile ranges overlapped (787–1,117 µs before and 834–1,014 µs after). Its median CPU rose 12%. Research and continuity file elapsed medians rose from 814 to 915 µs and 715 to 905 µs, respectively. The large program fell from 1,421 to 1,192 µs. File timings were variable across runs. Preserving both synchronous commits and verified readback takes precedence over chasing small differences in disk timing.

The separate `npm run benchmark` compares the archived 0.1 SDK with this candidate. Median elapsed milliseconds from 21 alternating batches were 0.0179 → 0.0260 for SDK compilation, 0.0703 → 0.0469 for new in-memory runs, 0.0394 → 0.0277 for verification, 0.6843 → 0.5596 for history and 42.3711 → 4.7174 for CLI startup with a check. SDK compilation still carries the full typed tree across the addon boundary.

## Project workloads

The [0.3 follow-up](PROJECT_PERFORMANCE.md) separates file loading, incremental evaluation, whole-suite costs, solver work and browser interaction. It also repeats the durable comparison in alternating pairs with the same SQLite settings. Read the timing conditions before comparing across machines or runs.
