import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { Ledger, verify } from "noesis-local";
import { studio } from "../studio.ts";

test("36–37 loopback HTTP, preview, run, conflict, fork and local request boundaries", async (t) => {
  const { origin, path, close } = await studio();
  t.after(close);
  const db = new Ledger(path);
  t.after(() => db.close());
  const home = await fetch(origin);
  assert.match(home.headers.get("content-security-policy") ?? "", /frame-ancestors 'none'/);
  const token = (await home.text()).match(/name="noesis-session" content="([a-f0-9]+)"/)?.[1] ?? "";
  assert.equal(token.length, 48);
  const headers = { origin, "x-noesis": token, "content-type": "application/json" };
  const get = async (p: string) => (await fetch(`${origin}/api/${p}`, { headers })).json();
  const post = (p: string, data: unknown, h: Record<string, string> = headers) =>
    fetch(`${origin}/api/${p}`, { headers: h, method: "POST", body: JSON.stringify(data) });
  for (const file of ["app.js", "style.css"])
    assert.equal((await fetch(`${origin}/${file}`)).status, 200);
  assert.equal((await fetch(`${origin}/api/history`)).status, 403);
  assert.equal((await post("run", {}, { ...headers, origin: "https://example.org" })).status, 403);
  assert.equal((await post("run", {}, { "x-noesis": token })).status, 403);
  assert.equal((await post("run", {}, { ...headers, "content-type": "text/plain" })).status, 400);
  assert.equal((await post("preview", { source: "a".repeat(98304) })).status, 400);
  assert.equal((await post("preview", { source: "FAKE" })).status, 400);
  const tooLong = await post("preview", { source: "a".repeat(32769) });
  assert.equal(tooLong.status, 400);
  assert.equal((await tooLong.json()).phase, "source");
  const samples = await get("examples");
  assert.equal(samples.length, 3);
  for (const sample of samples)
    assert.equal((await (await post("preview", sample)).json()).guard.value, true);
  assert.equal(db.list().length, 0);
  const req = { ...samples[0], id: "r1", granted: true, suggestion: { action: "abstain" } };
  const r = await (await post("run", req)).json();
  assert.equal(r.record.receipt.status, "passed");
  assert.ok(verify(r.record).verified);
  assert.deepEqual(await (await post("run", req)).json(), r);
  assert.equal((await post("run", { ...req, granted: false })).status, 400);
  const fork = await (
    await post("run", {
      ...req,
      id: "r2",
      parent: "r1",
      evidence: { revision: "r09", facts: { total: 12, passed: 11, flaky: 1, clean: true } },
    })
  ).json();
  assert.deepEqual(fork.diff.status, ["passed", "failed"]);
  assert.deepEqual(await get("runs/r2"), fork);
  assert.deepEqual(await get("history"), db.list());
  assert.equal(db.list().length, 2);
  assert.equal((await fetch(`${origin}/api/runs/missing`, { headers })).status, 404);
});
test("38 native CLI and database selection", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "noesis-cli-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const path = join(dir, "ledger.sqlite");
  const cli = (code: number, ...args: string[]) => {
    const proc = spawnSync("target/debug/noesis", [...args, "--json"], {
      env: { ...process.env, NOESIS_DB: path },
      encoding: "utf8",
    });
    assert.equal(proc.status, code, proc.stderr);
    return proc.stdout ? JSON.parse(proc.stdout) : null;
  };
  const args = ["run", "examples/patch.noe", "--input", "examples/patch.json"];
  assert.equal(cli(0, "check", args[1]).imports, 0);
  assert.equal(cli(2, ...args).receipt.status, "denied");
  const r = cli(0, ...args, "--allow-assess", "--id", "abc");
  assert.equal(cli(0, "show", "abc").receiptHash, r.receiptHash);
  assert.equal(cli(0, "verify", "abc").verified, true);
  const f = cli(1, "fork", "abc", "--input", "examples/regression.json", "--allow-assess");
  assert.deepEqual(cli(0, "compare", "abc", f.id).status, ["passed", "failed"]);
  assert.equal(cli(0, "history").length, 3);
  assert.deepEqual(cli(0, "history", "--db", ":memory:"), []);
  const exportPath = join(dir, "record.json");
  writeFileSync(exportPath, JSON.stringify(r));
  assert.equal(cli(0, "verify-file", exportPath).verified, true);
  assert.equal(cli(0, "demo").length, 3);
  cli(64, "verify", "missing");
  cli(64, ...args, "--model", "test", "--id", "bad");
  cli(64, "studio", "--port", "65536");
  cli(64, "check");
  const db = new Ledger(path);
  const { attemptHash, receiptHash, receipt, ...attempt } = r;
  db.begin({ ...attempt, id: "pending" });
  db.close();
  assert.equal(cli(3, "verify", "pending").verified, false);
  cli(64, "fork", "pending", "--input", "examples/patch.json");
});
