"""Alternate the two release builds on one complete shard and check semantic parity."""
import json
import subprocess
import sys
from pathlib import Path
from statistics import median
from time import perf_counter

old,new = sys.argv[1:]
for shape in ["sparse","dense"]:
    bundle = Path(f"target/qualification/scale/{shape}-0-32/bundle.json")
    samples = []
    control = None
    for trial in range(7):
        row = {}
        for engine in ([old,new] if trial%2 else [new,old]):
            start = perf_counter()
            output = subprocess.check_output([engine,"bundle","verify",bundle,"--json"])
            row[engine] = perf_counter()-start
            report = json.loads(output)
            assert report["status"]=="reproduced" and report["policy"]=="passed"
            assert len(report["local"]["programs"])==32
            if control is None:
                control=report["local"]
            assert report["local"]==control
        if trial:
            samples.append([row[old],row[new],row[old]/row[new]])
    print(json.dumps(dict(shape=shape,seconds_and_ratio=samples,medians=list(map(median,zip(*samples))))),flush=True)
