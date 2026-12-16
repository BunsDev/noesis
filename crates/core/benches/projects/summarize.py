"""Summarize project phases and matched SQLite trials in microseconds."""
import csv
import statistics
import sys
from collections import defaultdict


def summary(values):
    lo, mid, hi = statistics.quantiles(values, n=4, method="inclusive")
    return f"{mid/1000:.2f} [{lo/1000:.2f}, {hi/1000:.2f}]"


def describe(path):
    data = defaultdict(list)
    with open(path, encoding="utf-8", newline="") as source:
        for key, name, wall, cpu in list(csv.reader(source))[1:]:
            data[key, name].append((int(wall), int(cpu)))

    print(path, "median [Q1, Q3] in microseconds, wall then CPU")
    for (key, name), samples in data.items():
        print(key, name, len(samples), *map(summary, zip(*samples)))
        if key == "candidate":
            old = data["original", name]
            assert len(old) == len(samples) == 24
            delta = [(w-a, c-b) for (w, c), (a, b) in zip(samples, old)]
            print("paired delta", name, *map(summary, zip(*delta)),
                  "elapsed wins", sum(w < 0 for w, _ in delta))


for filename in sys.argv[1:]:
    describe(filename)
