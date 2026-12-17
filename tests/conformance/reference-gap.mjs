import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { performance } from "node:perf_hooks";

const cli = process.argv[2] || "target/release/noesis";
const dir = mkdtempSync(join(tmpdir(), "noesis-gap-"));
const a = "examples/decision-lab.noesis.json";
const project = (name) => `examples/references/${name}.noesis.json`;
const bundle = join(dir, "sender.noesis-bundle.json");
function run(code, ...args) {
  const start = performance.now();
  const r = spawnSync(cli, [...args, "--json"], { encoding: "utf8" });
  console.log(args.join(" "), r.status, performance.now() - start);
  assert.equal(r.status, code, r.stderr || r.stdout.slice(0, 500));
  return JSON.parse(r.stdout);
}
for (const [name, code] of Object.entries({patch:1,reply:1,tightening:2,inconsistent:5})) {
  run(code, "bundle", "verify", `examples/bundles/${name}.noesis-bundle.json`);
}
const supplied = run(0, "bundle", "compare", project("B"), project("C"));
writeFileSync(bundle, JSON.stringify(supplied));
const sender = run(0, "bundle", "verify", bundle);
assert.equal(sender.status, "reproduced");
assert.equal(sender.policy, "passed");
const actual = run(1, "review-history", a, project("C"));
writeFileSync(join(dir, "historical.json"), JSON.stringify(actual));
assert.equal(actual.currentStatus, "passed");
assert.deepEqual(actual.programs.map(p=>[p.name,p.status,p.replay.failed]), [
  ["Patch review","failed",1],["Reply continuity","failed",1]
]);
for (const file of [a,project("equivalent"),project("repaired")]) {
  assert.equal(run(0,"review-history",a,file).status,"passed");
}
console.log(dir);
