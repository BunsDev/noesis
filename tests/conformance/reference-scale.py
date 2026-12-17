"""Run from the repo root. Generate a corpus once, then reuse the same bytes."""
import argparse
import hashlib
import concurrent.futures
import copy
import json
import pathlib
import subprocess
import time

parser = argparse.ArgumentParser()
parser.add_argument("engine")
parser.add_argument("action", choices=["generate", "ordinary", "pinned"])
parser.add_argument("--jobs", type=int, default=4)
parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path("target/qualification/scale"))
args = parser.parse_args()
args.out.mkdir(parents=True, exist_ok=True)
base = json.loads(pathlib.Path("examples/decision-lab.noesis.json").read_text())

def measure(spec):
    shape, offset, size = spec
    path = args.out / f"{shape}-{offset}-{size}"
    path.mkdir(exist_ok=True)
    a, b, c, bundle = [path / name for name in ["a.json","b.json","c.json","bundle.json"]]
    if args.action == "generate":
        previous = dict(version=1, name="Reference", programs=[])
        for i in range(offset, offset+size):
            program = copy.deepcopy(base["programs"][0])
            program["name"] = f"Patch {i}"
            previous["programs"].append(program)
        a.write_text(json.dumps(previous))
        for i, program in enumerate(previous["programs"]):
            if shape == "dense" or i == 0:
                program["source"] = program["source"].replace("passed == total","total == passed")
        b.write_text(json.dumps(previous))
        previous["description"] = "Candidate"
        c.write_text(json.dumps(previous))
        command = ["bundle","compare",b,c]
    elif args.action == "ordinary":
        command = ["bundle","verify",bundle,"--json"]
    else:
        digest = hashlib.sha256(json.dumps(json.loads(a.read_text()),separators=(",",":"),ensure_ascii=False).encode()).hexdigest()
        command = ["reference","verify",a,digest,bundle,"--json"]
    start = time.perf_counter()
    result = subprocess.run(["/usr/bin/time","-l",args.engine,*command], capture_output=True)
    elapsed = time.perf_counter()-start
    if result.returncode:
        raise RuntimeError((spec,result.returncode,result.stderr[:400],result.stdout[:300]))
    doc = json.loads(result.stdout)
    if args.action == "generate":
        assert doc["claim"]["status"] == "passed"
        bundle.write_bytes(result.stdout)
    elif args.action == "ordinary":
        assert doc["status"] == "reproduced" and doc["policy"] == "passed"
    else:
        assert doc["status"] == "passed"
    rss = next(int(line.split()[0]) for line in result.stderr.splitlines() if b"maximum resident" in line)
    return dict(shape=shape,offset=offset,size=size,seconds=elapsed,rss=rss)

if __name__ == "__main__":
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for n in (10,100,1000,10000):
            for shape in ("sparse","dense"):
                start = time.perf_counter()
                specs = [(shape,i,min(32,n-i)) for i in range(0,n,32)]
                results = list(pool.map(measure,specs))
                print(json.dumps(dict(n=n,shape=shape,wall=time.perf_counter()-start,rows=results)),flush=True)
