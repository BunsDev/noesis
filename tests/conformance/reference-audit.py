"""Check review outcomes from a fresh consumer process with no original workspace."""
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

tool = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True, exist_ok=True)
base = json.loads(Path("examples/decision-lab.noesis.json").read_text())
received = json.loads(Path("examples/references/sender.noesis-bundle.json").read_text())
def digest(obj):
    return hashlib.sha256(json.dumps(obj, ensure_ascii=False, separators=(",",":")).encode()).hexdigest()

with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    env = dict(os.environ, NOESIS_REFERENCE_HOME=str(root/"pins"), NOESIS_DB=str(root/"ledger"))
    def run(code,*args,environment=env):
        result=subprocess.run([tool,*args,"--json"],env=environment,cwd=root,capture_output=True)
        assert result.returncode == code, (args,result.returncode,result.stderr[:500],result.stdout[:120])
        return json.loads(result.stdout) if result.stdout else None
    def write(name,data):
        (root/name).write_text(json.dumps(data))
    write("approved.json",base)
    write("sender.json",received)
    key=digest(base)
    pin=run(0,"reference","accept","approved.json","Release",key,"0","Decision before receiving C")
    assert pin["hash"]==key
    args=["reference","verify","@1",key,"sender.json"]
    report=run(1,*args)
    assert report["sender"]["status"]=="reproduced" and report["sender"]["policy"]=="passed"
    assert report["baseline"]["status"]=="failed"
    rows=report["local"]["programs"]
    assert {p["name"] for p in rows}=={"Patch review","Reply continuity"}
    for p in rows:
        case=p["replay"]["cases"][0]
        assert case["change"]=="removed" and case["actual"]=="passed"
        assert case["expect"]["outcome"]=="failed" and case["differences"][0]["line"]>0
    (out/"received.json").write_text(json.dumps(report))
    fresh=dict(env,NOESIS_REFERENCE_HOME=str(root/"other"))
    run(64,*args,environment=fresh)
    assert run(1,"reference","verify","approved.json",key,"sender.json",environment=fresh)==report
    assert not (root/"other").exists()
    # Simulate abrupt process death in an uncommitted replacement.
    db=root/"pins/references.sqlite3"
    crash=subprocess.run([sys.executable,"-c",'''import os,sqlite3,sys
db=sqlite3.connect(sys.argv[1])
db.execute("BEGIN IMMEDIATE")
db.execute("UPDATE snapshots SET body=zeroblob(1000000)")
db.execute("DELETE FROM decisions")
os._exit(17)''',str(db)])
    assert crash.returncode==17
    assert run(1,*args)==report
    for k in ("claim","configuration","project"):
        altered=json.loads(json.dumps(received))
        if k=="claim": altered[k]["status"]="failed"
        elif k=="configuration": altered[k]["sessionMs"]=7
        else: altered[k]["description"]="silently changed"
        write("sender.json",altered)
        assert run(5,*args)["status"]=="inconsistent"
    write("sender.json",received)
    for label in ("absent","timeout"):
        folder=root/label
        folder.mkdir()
        if label=="timeout":
            z3=folder/"z3"
            z3.write_text("#!/bin/sh\nexec /bin/sleep 30\n")
            z3.chmod(0o700)
        partial=run(3,*args,environment=dict(env,PATH=str(folder)))
        assert partial["status"]=="unresolved"
        assert sum(p["replay"]["failed"] for p in partial["local"]["programs"])==2
        (out/f"{label}.json").write_text(json.dumps(partial))
    with sqlite3.connect(db) as conn:
        conn.execute("UPDATE snapshots SET body=?",(json.dumps(received["previous"]).encode(),))
    run(64,*args)
    assert not (root/"ledger").exists()
    print("Independent replay, interrupted writes, altered inputs, missing solver, timeout and corrupt snapshot passed")
