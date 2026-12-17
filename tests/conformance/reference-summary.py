"""Render qualification tables from three complete runs per engine and workload."""
import csv
import json
from pathlib import Path
from statistics import median

q = Path("target/qualification")
def sample(values):
    assert len(values)==3
    return f"{median(values):.2f} / {max(values):.2f}"

runs = {}
for key in ["base-scale","ordinary","pinned"]:
    trials = []
    for n in [1,2,3]:
        name = key if key=="base-scale" and n==1 else f"{key}-{n}"
        docs = [json.loads(row) for row in (q/f"{name}.jsonl").read_text().splitlines()]
        assert len(docs)==8
        for d in docs:
            assert sum(r["size"] for r in d["rows"]) == d["n"]
            assert all(r["rss"]>0 and r["seconds"]>0 for r in d["rows"])
        trials.append({(d["n"],d["shape"]):d for d in docs})
    runs[key]=trials

print("| Programs | Mix | 0.5 ordinary | 0.6 ordinary | 0.6 pinned | Peak MiB by mode |")
print("| ---: | --- | ---: | ---: | ---: | ---: |")
for group in runs["base-scale"][0]:
    fields=[]
    memory=[]
    for trials in runs.values():
        fields.append(sample([t[group]["wall"] for t in trials]))
        memory.append(f'{max(r["rss"] for t in trials for r in t[group]["rows"])/1048576:.1f}')
    print("|",group[0],"|",group[1],"|"," | ".join(fields),"|"," / ".join(memory),"|")
print()
print("| Programs | Mix | Load and hash | Compare | Earlier replay | Serialize |")
print("| ---: | --- | ---: | ---: | ---: | ---: |")
with (q/"reference-phases.csv").open() as f:
    phases=list(csv.DictReader(f))
for group in runs["base-scale"][0]:
    rows=[d for d in phases if (int(d["programs"]),d["shape"])==group]
    assert sorted(r["trial"] for r in rows)==["0","1","2"]
    fields=[sample([int(d[k+"_ns"])/1e6 for d in rows]) for k in ["load","compare","replay","serialize"]]
    print("|",group[0],"|",group[1],"|"," | ".join(fields),"|")
