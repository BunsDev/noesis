"""Independent outcome oracle for both Decision lab rules, using unmodified 0.5 as sender."""
import copy
import hashlib
import itertools
import json
from pathlib import Path
import subprocess
import sys
import tempfile

producer, reviewer = (Path(arg).resolve() for arg in sys.argv[1:])
baseline = json.loads(Path("examples/decision-lab.noesis.json").read_text())
weak = json.loads(Path("examples/references/B.noesis.json").read_text())

def check(program, facts, weakened):
    if program == 0:
        consistent = facts["passed"] >= facts["total"] if weakened else facts["passed"] == facts["total"]
        return facts["total"] > 0 and consistent and facts["flaky"] == 0 and facts["clean"]
    linked = (facts["expectedRun"] == facts["observedRun"] and
              facts["expectedSession"] == facts["observedSession"])
    active = (facts["hasReply"] or not facts["withdrawn"]) if weakened else (facts["hasReply"] and not facts["withdrawn"])
    return linked and active

def run(tool, *args):
    result = subprocess.run([tool, *args, "--json"], cwd=directory, capture_output=True)
    assert result.returncode in (0, 1), (args, result.returncode, result.stderr[:256])
    return json.loads(result.stdout)

def save(name, data):
    raw = json.dumps(data, ensure_ascii=False, separators=(",",":")).encode()
    (directory/name).write_bytes(raw)
    return hashlib.sha256(raw).hexdigest()

with tempfile.TemporaryDirectory() as tmp:
    directory = Path(tmp)
    reference = copy.deepcopy(baseline)
    for i, p in enumerate(reference["programs"]):
        base = p["cases"][1]["evidence"]["facts"]
        grid = (dict(total=[1,2], passed=[0,1,2,3], flaky=[0,1], clean=[True,False]) if i == 0 else
                dict(hasReply=[False,True], withdrawn=[False,True], observedRun=[1,2], observedSession=[1,2]))
        for j, values in enumerate(itertools.product(*grid.values())):
            facts = {**base, **dict(zip(grid, values))}
            outcome = "passed" if check(i, facts, False) else "failed"
            p["cases"].append(dict(name=f"Independent {j}", evidence=dict(revision="oracle", facts=facts), expect=dict(outcome=outcome)))
    key = save("reference.json", reference)
    for flags in itertools.product([False,True], repeat=2):
        candidate = copy.deepcopy(reference)
        for i, flag in enumerate(flags):
            if flag:
                candidate["programs"][i] = weak["programs"][i]
        save("b.json",candidate)
        candidate["description"]="Formatting only"
        save("c.json",candidate)
        artifact = run(producer,"bundle","compare","b.json","c.json")
        assert artifact["claim"]["status"] == "passed"
        save("received.json",artifact)
        report = run(reviewer,"reference","verify","reference.json",key,"received.json")
        assert report["sender"]["status"]=="reproduced" and report["sender"]["policy"]=="passed"
        assert report["status"] == ("failed" if any(flags) else "passed")
        for i,p in enumerate(reference["programs"]):
            expected = {c["name"] for c in p["cases"] if check(i,c["evidence"]["facts"],flags[i]) != check(i,c["evidence"]["facts"],False)}
            row = next(r for r in report["local"]["programs"] if r["name"]==p["name"])
            observed = {c["name"] for c in row["replay"]["cases"] if c["status"]=="failed"}
            assert expected==observed,(flags,p["name"],expected,observed)
            print(flags,p["name"],len(expected),"of",len(p["cases"]),"mismatches verified")
