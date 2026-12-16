"""Compare release CLIs after the Rust historical_profile creates the matched files."""
import csv
import json
import os
from pathlib import Path
from statistics import median, quantiles
import subprocess
import sys
import tempfile
from time import perf_counter_ns

OUT = Path("target/qualification/history-perf")
OLD = sys.argv[1] if len(sys.argv) > 1 else "../noesis-projects/target/release/noesis"
NEW = "target/release/noesis"


def measure(command, historical):
    # No shell, no pipe backpressure. Wait for this invocation's own resource statistics.
    with tempfile.TemporaryFile(dir=OUT) as output:
        start = perf_counter_ns()
        with subprocess.Popen([*command, "--json"], stdout=output) as process:
            _, status, usage = os.wait4(process.pid, 0)
            duration = perf_counter_ns() - start
            process.returncode = os.waitstatus_to_exitcode(status)
        assert process.returncode == int(historical), (command, process.returncode)
        size = output.tell()
        output.seek(0)
        report = json.load(output)
    assert report["status"] == ("failed" if historical else "passed")
    if historical:
        assert report["currentStatus"] == "passed" and report["programs"][0]["replay"]["failed"] == 1
    peak = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    return report, (duration, peak, size)


def summary(samples):
    q1, q2, q3 = quantiles(samples, n=4, method="inclusive")
    return f"{q2:.3f} [{q1:.3f}, {q3:.3f}]"


def paired(n, writer):
    now, old = OUT / f"project-{n}.json", OUT / f"previous-{n}.json"
    commands = [("prior", [OLD, "review", now]), ("current", [NEW, "review", now]),
                ("history", [NEW, "review-history", old, now])]
    samples = {key: [] for key, _ in commands}
    for trial in range(10):
        hashes = set()
        for key, command in commands:
            report, result = measure(command, key == "history")
            hashes.add(report["projectHash"])
            if trial:
                samples[key].append(result)
                writer.writerow([n, trial, key, *result])
        assert len(hashes) == 1
        commands.reverse()
    for key, rows in samples.items():
        print(n, key, "ms", summary([v[0]/1e6 for v in rows]), "MiB", summary([v[1]/2**20 for v in rows]), "bytes", median(v[2] for v in rows))
    for key in ["current", "history"]:
        print(n, key, "paired elapsed delta from prior (ms)", summary([(b[0]-a[0])/1e6 for a, b in zip(samples["prior"], samples[key])]))


with (OUT / "review.csv").open() as source:
    review = list(csv.DictReader(source))
with (OUT / "paired.csv").open("w", newline="") as sink:
    csv_out = csv.writer(sink)
    csv_out.writerow(["cases", "trial", "operation", "wall_ns", "maxrss_bytes", "output_bytes"])
    for size in [10, 100, 1000, 10000]:
        data = [row for row in review if int(row["cases"]) == size]
        assert len(data) == 9
        for field in ["review_ns", "replay_ns", "cancel_join_ns"]:
            values = [int(row[field])/1e6 for row in data if row[field]]
            print(size, field.removesuffix("_ns"), "ms", len(values), summary(values) if len(values) >= 2 else values)
        paired(size, csv_out)
