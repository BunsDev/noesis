# Measuring reference verification

Each workload contains 10, 100, 1,000 or 10,000 independently named programs. Project version 1 permits at most 32 per file, so each workload uses 1, 4, 32 or 313 files respectively. These are aggregate measurements across valid projects. No single 10,000-program project was accepted. The [0.5 measurements](BUNDLE_PERFORMANCE.md) increased cases within a program, a different workload.

Each program starts with the same patch rule and two regression cases. Sparse changes reverse the operands of equality for the first program in each file. Dense changes do so for every program. This preserves behavior. The supplied candidate adds a description change. Repetition measures common rules across named programs. A collection of unrelated policies may have little reuse.

## Reproduction

Use macOS with the [0.5 binary from the handoff](REFERENCE_HANDOFF.md), a release 0.6 CLI, Python 3 and local Z3. Use the same generated files throughout. Run the commands at the repository root. Generation and the prior engine can take several minutes.

```sh
set -e
q=target/qualification
bench=tests/conformance/reference-scale.py
python3 "$bench" "$q/noesis05" generate > "$q/generate.jsonl"
python3 "$bench" "$q/noesis05" ordinary > "$q/base-scale.jsonl"
for i in 1 2 3
do
  python3 "$bench" target/release/noesis ordinary > "$q/ordinary-$i.jsonl"
  python3 "$bench" target/release/noesis pinned > "$q/pinned-$i.jsonl"
done
for i in 2 3
do
  python3 "$bench" "$q/noesis05" ordinary > "$q/base-scale-$i.jsonl"
done
cargo test --release --locked -p noesis-core --test reference_profile -- --ignored
python3 tests/conformance/reference-summary.py
```

The first table reports elapsed seconds for a complete batch with up to four concurrent CLI processes. Each pair is median / nearest-rank p95 across three trials. With three observations p95 equals the maximum and gives only a rough indication of spread. Peak memory is the largest single invocation's maximum resident size in MiB from macOS **time -l** across all trials for each mode, in column order. It does not measure the combined process tree. The CLI reads the reference project and checks the independently supplied digest. These runs exclude selecting a local SQLite revision. The benchmark driver checks verdicts, invokes each CLI in a fresh process and reads JSON output.

The second table reports milliseconds for three serial trials per workload. Load includes reading the reference, strict decoding and hashing. Comparison includes project validation, current analysis, historical obligations and replay. Replay separately measures the original cases on both programs. Serialization encodes the complete reference report. These measurements overlap and run separately from parallel wall time. Each trial also checks that the pinned local report equals a direct historical comparison and survives JSON round-tripping.

## Why the timings differ

Each formal analysis starts a local solver. In 0.6, each project comparison can reuse a completed analysis for byte-identical formal inputs within that call. Current analysis includes candidate source, baseline and normalized policy. Historical analysis includes ordered earlier and candidate sources and policies. Separate caches keep the two questions distinct. An incomplete analysis is never reused. Every program's assertions, evidence, change hashes and acknowledgement checks still run. The change avoids repeated solver startup across copies of a rule. A dense file can have fewer distinct queries than a sparse file.

Ordinary verification checks the same 0.5 artifacts in both engines. Pinned verification adds the two comparisons against the reviewer's project. It also returns more evidence. Measurements used the optimized 0.6 engine at `9a7f1db` for the CLI batches. The later lookup and strict file import changes do not affect this benchmark's direct project path. The serial profile includes those later changes. The host also ran builds and tests during portions of the measurement window. Load, solver startup and process scheduling varied. The results support reuse on repeated programs and do not establish a universal runtime multiplier.

## Alternating build check

Run `python3 tests/conformance/reference-pairs.py target/qualification/noesis05 target/release/noesis` after generation. Each mode uses the same first 32-program file, one warm-up pair and six measured pairs with alternating engine order. Every recomputed local report was equal across both engines and all trials. The operation here is ordinary bundle verification. The new pinned mode has no direct predecessor in 0.5.

| Change mix | 0.5 median / p95 ms | 0.6 median / p95 ms | Median of paired ratios | Range of paired ratios |
| --- | ---: | ---: | ---: | ---: |
| Sparse | 1,109 / 2,600 | 101 / 190 | 14.1× | 5.2–17.7× |
| Dense | 2,288 / 10,463 | 147 / 239 | 16.0× | 8.5–149.9× |

The median ratio divides the older time by the newer time within each pair and then takes the median. It differs from dividing the two independent medians. One dense 0.5 trial exceeded ten seconds. These observations include background machine load. The repeated policies are particularly favorable for proof reuse. Do not extrapolate them to unique programs or to decision execution. Raw elapsed seconds and ratios are in `pairs.jsonl`.

## Full corpus measurements

Batch elapsed time is in seconds. Internal phase times are in milliseconds.

| Programs | Mix | 0.5 ordinary | 0.6 ordinary | 0.6 pinned | Peak MiB by mode |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10 | sparse | 0.32 / 0.52 | 0.08 / 0.41 | 0.21 / 0.25 | 27.0 / 27.0 / 27.0 |
| 10 | dense | 0.28 / 0.47 | 0.06 / 0.23 | 0.08 / 0.09 | 27.0 / 27.0 / 27.0 |
| 100 | sparse | 1.32 / 4.89 | 0.11 / 0.18 | 0.19 / 0.34 | 27.0 / 27.0 / 27.0 |
| 100 | dense | 1.50 / 2.03 | 0.08 / 0.21 | 0.12 / 0.14 | 27.0 / 27.0 / 27.0 |
| 1000 | sparse | 12.86 / 14.09 | 0.72 / 3.43 | 2.28 / 2.44 | 27.0 / 27.0 / 27.0 |
| 1000 | dense | 11.73 / 21.88 | 0.50 / 1.60 | 1.13 / 1.17 | 27.0 / 27.0 / 27.0 |
| 10000 | sparse | 176.21 / 214.95 | 10.59 / 16.91 | 26.04 / 29.49 | 27.0 / 27.0 / 27.0 |
| 10000 | dense | 167.02 / 176.11 | 5.27 / 9.38 | 10.72 / 15.87 | 27.0 / 27.0 / 27.0 |

| Programs | Mix | Load and hash | Compare | Earlier replay | Serialize |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10 | sparse | 0.46 / 0.48 | 50.35 / 64.78 | 0.04 / 0.05 | 0.02 / 0.02 |
| 10 | dense | 0.24 / 0.33 | 27.99 / 39.52 | 0.03 / 0.05 | 0.02 / 0.02 |
| 100 | sparse | 1.85 / 3.83 | 225.06 / 250.63 | 0.28 / 0.29 | 0.17 / 0.17 |
| 100 | dense | 2.05 / 3.31 | 119.34 / 138.63 | 0.38 / 0.46 | 0.15 / 0.19 |
| 1000 | sparse | 39.58 / 44.44 | 3884.08 / 4702.11 | 3.29 / 4.49 | 1.93 / 3.27 |
| 1000 | dense | 43.21 / 47.40 | 2175.77 / 3677.90 | 3.59 / 5.01 | 2.05 / 2.09 |
| 10000 | sparse | 390.49 / 391.92 | 29841.07 / 37929.46 | 38.35 / 44.75 | 17.56 / 17.91 |
| 10000 | dense | 396.58 / 481.84 | 22907.37 / 26998.88 | 43.37 / 49.75 | 22.44 / 28.05 |
