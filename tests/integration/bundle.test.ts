import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import test, { type TestContext } from "node:test";
import {
  bundleCreate,
  bundleExample,
  bundleExtract,
  bundleInspect,
  bundleVerify,
  historyExample,
  type VerificationBundle,
} from "noesis-local";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

function workspace(t: TestContext) {
  const cwd = mkdtempSync(join(tmpdir(), "noesis-review-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const path = (name: string) => join(cwd, name);
  const write = (name: string, data: unknown) =>
    writeFileSync(path(name), typeof data === "string" ? data : JSON.stringify(data));
  const read = (name: string) => JSON.parse(readFileSync(path(name), "utf8"));
  function cli(code: number, args: string[], pathEnv = process.env.PATH) {
    const db = path("unused.sqlite");
    const out = spawnSync(resolve("target/debug/noesis"), ["bundle", ...args, "--json"], {
      cwd,
      env: { ...process.env, NOESIS_DB: db, PATH: pathEnv },
      encoding: "utf8",
    });
    assert.equal(out.status, code, out.stderr + out.stdout.slice(0, 200));
    assert.equal(existsSync(db), false);
    return JSON.parse(out.stdout || out.stderr);
  }
  return { write, read, cli };
}

test("Export once, independently verify, extract and reproduce in a fresh directory", {
  skip: !solver,
}, (t) => {
  const author = workspace(t),
    reviewer = workspace(t);
  const pair = historyExample();
  author.write("old", pair.previous);
  author.write("new", pair.project);
  const bundle = bundleCreate(pair);
  const exportArgs = ["compare", "old", "new"];
  assert.deepEqual(author.cli(0, exportArgs), bundle);
  assert.equal(author.cli(0, [...exportArgs, "--preview"]).contentHash, bundle.contentHash);
  assert.deepEqual(bundleCreate(pair), bundle);
  reviewer.write("artifact", JSON.stringify(bundle, null, 2));
  assert.deepEqual(reviewer.cli(0, ["inspect", "artifact"]), bundleInspect({ bundle }));
  const result = bundleVerify({ bundle });
  assert.equal(result.status, "reproduced");
  assert.equal(result.policy, "failed");
  assert.ok(result.witnessesChecked > 0);
  assert.deepEqual(reviewer.cli(1, ["verify", "artifact"]), result);
  assert.deepEqual(reviewer.cli(1, ["review", "artifact"]), result);
  const partial = reviewer.cli(3, ["verify", "artifact"], "");
  assert.equal(partial.status, "unresolved");
  assert.ok(partial.concrete.total > 0);
  const limited = author.cli(0, exportArgs, "");
  reviewer.write("incomplete", limited);
  const retried = reviewer.cli(3, ["verify", "incomplete"]);
  assert.equal(retried.formal, "complete");
  assert.equal(retried.discrepancies[0].code, "formal.supplied");
  const extract = ["extract", "artifact", "--output", "snapshots"];
  reviewer.cli(0, extract);
  reviewer.cli(74, extract);
  assert.deepEqual(reviewer.read("snapshots/previous.noesis.json"), pair.previous);
  assert.deepEqual(reviewer.read("snapshots/project.noesis.json"), pair.project);
  assert.deepEqual(bundleExtract({ bundle }), pair);
  assert.deepEqual(
    reviewer.cli(0, ["compare", "snapshots/previous.noesis.json", "snapshots/project.noesis.json"]),
    bundle,
  );
  const single = author.cli(0, ["create", "old"]);
  reviewer.write("single", single);
  assert.deepEqual(bundleExtract({ bundle: single }), { project: pair.previous });
  assert.equal(reviewer.cli(0, ["verify", "single"]).policy, "passed");
  bundle.claim.status = "passed";
  reviewer.write("wrong", bundle);
  assert.equal(reviewer.cli(5, ["verify", "wrong"]).status, "inconsistent");
});

test("Bundle boundaries reject execution flags, unreadable files, repeated keys and invalid data", (t) => {
  const { write, cli } = workspace(t);
  assert.equal(cli(74, ["verify", "missing"]).code, "bundle.io");
  for (const flags of [
    ["--db", "db"],
    ["--model", "test"],
    ["--allow-assess"],
    ["--acknowledge", "stale"],
    ["--preview"],
    ["--output", "file"],
    ["--program", "name"],
  ]) {
    assert.equal(cli(64, ["verify", "missing", ...flags]).code, "bundle.invalid");
  }
  const repeated = '{"version":1,"version":2}';
  write("future", { version: 99 });
  assert.equal(cli(4, ["inspect", "future"]).code, "bundle.incompatible");
  write("invalid", repeated);
  assert.throws(() => bundleInspect({ bundle: repeated }), /duplicate/i);
  assert.match(cli(64, ["inspect", "invalid"]).message, /duplicate/i);
  assert.throws(() => bundleCreate({ ...historyExample(), ...{ granted: true } }));
});

test("Tightening needs a deliberate, revision-specific review", { skip: !solver }, (t) => {
  const { cli, write } = workspace(t);
  const bundle = bundleExample({ name: "tightening" });
  assert.ok(bundle.previous && "comparisonHash" in bundle.claim);
  const hash = bundle.claim.comparisonHash;
  write("old", bundle.previous);
  write("new", bundle.project);
  write("pending", bundle);
  assert.equal(cli(2, ["verify", "pending"]).policy, "review");
  const args = ["compare", "old", "new", "--acknowledge", hash];
  const accepted: VerificationBundle = cli(0, args);
  write("accepted", accepted);
  assert.equal(cli(0, ["verify", "accepted"]).policy, "passed");
  write("new", { ...bundle.project, name: "A different snapshot" });
  cli(64, args);
});

test("The HTTP host reproduces the SDK result without recording a decision", async (t) => {
  const { origin, close } = await studio();
  t.after(close);
  const token =
    (await (await fetch(origin)).text()).match(/name="noesis-session" content="([a-f0-9]+)"/)?.[1] ?? "";
  const headers = { origin, "x-noesis": token, "content-type": "application/json" };
  const post = (op: string, data: unknown) =>
    fetch(`${origin}/api/${op}`, { method: "POST", headers, body: JSON.stringify(data) });
  const pair = historyExample();
  const bundle = bundleCreate(pair);
  assert.deepEqual(await (await post("bundleCreate", pair)).json(), bundle);
  assert.deepEqual(
    await (await post("bundleInspect", { bundle: JSON.stringify(bundle) })).json(),
    bundleInspect({ bundle }),
  );
  const result = bundleVerify({ bundle });
  assert.equal(result.status, solver ? "reproduced" : "unresolved");
  assert.deepEqual(await (await post("bundleVerify", { bundle })).json(), result);
  assert.equal((await post("bundleVerify", { bundle, granted: true })).status, 400);
  assert.deepEqual(await (await fetch(`${origin}/api/history`, { headers })).json(), []);
});
