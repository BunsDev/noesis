"""Compare matched release history runs and measure fresh offline verification.

Run from the repository root after the Rust profile. See docs/BUNDLE_PERFORMANCE.md.
"""
import csv
import json
import os
from pathlib import Path
from statistics import median, quantiles
import subprocess
import sys
import tempfile
from time import perf_counter_ns

ROOT = Path("target/qualification").resolve()
OUT = ROOT / "bundle-perf"
INPUT = ROOT / "history-perf"
OLD = ROOT / "noesis04"
NEW = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/noesis").resolve()


def measure(command, directory, expected):
    with tempfile.TemporaryFile(dir=OUT) as out:
        start = perf_counter_ns()
        with subprocess.Popen([*command, "--json"], cwd=directory, stdout=out) as process:
            _, status, usage = os.wait4(process.pid, 0)
            wall = perf_counter_ns() - start
            process.returncode = os.waitstatus_to_exitcode(status)
        assert process.returncode == expected, (command, process.returncode)
        size = out.tell()
        out.seek(0)
        report = json.load(out)
    rss = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    return report, (wall, rss, size)


def distribution(data):
    q1, q2, q3 = quantiles(data, n=4, method="inclusive")
    return f"{q2:.3f} [{q1:.3f}, {q3:.3f}]"


def paired(n, shape, writer):
    previous = INPUT / f"previous-{n}.json"
    current = {"unchanged": previous, "sparse": INPUT / f"project-{n}.json",
               "dense": OUT / f"dense-{n}.json"}[shape]
    bundle = OUT / f"{shape}-{n}.noesis-bundle.json"
    history = ["review-history", previous, current]
    commands = [("prior", [OLD, *history]), ("current", [NEW, *history]),
                ("verify", [NEW, "bundle", "verify", bundle])]
    samples = {key: [] for key, _ in commands}
    failed = int(shape != "unchanged")
    expected_changes = {"unchanged": 0, "sparse": 1, "dense": n}[shape]
    with tempfile.TemporaryDirectory(dir=OUT) as cwd:
        for trial in range(7):
            reference = None
            for key, cmd in commands:
                result, stats = measure(cmd, cwd, failed)
                if key == "verify":
                    assert result["status"] == "reproduced" and result["integrity"]
                    result = result["local"]
                assert result["status"] == ("failed" if failed else "passed")
                assert result["currentStatus"] == "passed"
                replay = result["programs"][0]["replay"]
                assert replay["total"] == n and replay["changed"] == expected_changes
                assert replay["failed"] == failed
                if reference is None:
                    reference = result
                else:
                    assert reference == result, (n, trial, shape, key)
                if trial:
                    writer.writerow([n, shape, trial, key, *stats])
                    samples[key].append(stats)
            commands.reverse()
    for key, data in samples.items():
        print(n, shape, key, "ms", distribution([t / 1e6 for t, _, _ in data]),
              "MiB", distribution([m / 2**20 for _, m, _ in data]))
    for field, unit, factor in [(0, "ms", 1e6), (1, "MiB", 2**20)]:
        print(n, shape, "history 0.5 - 0.4", unit,
              distribution([(b[field] - a[field]) / factor
                            for a, b in zip(samples["prior"], samples["current"])]), flush=True)


with (OUT / "phases.csv").open() as source:
    phases = list(csv.DictReader(source))
with (OUT / "paired.csv").open("w", newline="") as sink:
    rows = csv.writer(sink)
    rows.writerow(["cases", "shape", "trial", "operation", "wall_ns", "maxrss_bytes", "output_bytes"])
    for cases in [10, 100, 1000, 10000]:
        for workload in ["unchanged", "sparse", "dense"]:
            selected = [r for r in phases if int(r["cases"]) == cases and r["shape"] == workload]
            for name in sorted({row["phase"] for row in selected}):
                times = [int(row["wall_ns"]) for row in selected if row["phase"] == name]
                print(cases, workload, name, "ms", f"{median(times)/1e6:.4f}", "count", len(times))
            assert sum(row["phase"] == "verify" for row in selected) == 5
            paired(cases, workload, rows)
            sink.flush()
