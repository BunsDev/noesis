import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  type AnalysisRequest,
  type AnalysisResult,
  analyze,
  Diagnostic,
  Ledger,
  run,
  verify,
} from "noesis-local";
import { studio } from "../studio.ts";

const sample = (file: string) => readFileSync(`examples/${file}`, "utf8");
const reply: AnalysisRequest = {
  source: sample("analysis/edited-reply.noe"),
  baseline: sample("continuity.noe"),
  policy: JSON.parse(sample("analysis/active.json")),
};
const cli = "target/debug/noesis";
const args = [
  "analyze",
  "examples/analysis/edited-reply.noe",
  "--baseline",
  "examples/continuity.noe",
  "--policy",
  "examples/analysis/active.json",
];
const solver = spawnSync("z3", ["-version"]).status === 0;

function checkReply(r: AnalysisResult) {
  assert.equal(r.status, "complete", r.reason);
  assert.equal(r.comparison, "widened");
  assert.equal(r.invariants[0].status, "violated");
  const w = r.witnesses.find((item) => item.kind === "violation");
  assert.ok(w);
  assert.equal(w.evidence.facts.withdrawn, true);
  assert.equal(w.candidate.accepted, true);
  assert.equal(w.candidate.beliefs.find((b) => b.name === "available")?.value, true);
  assert.equal(w.candidate.checks[1].rule, "available");
  assert.ok(w.candidate.guardRule);
  return w.evidence;
}

test("SDK and CLI produce replayable evidence without opening a ledger", { skip: !solver }, (t) => {
  const dir = mkdtempSync(join(tmpdir(), "noesis-witness-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const dbFile = join(dir, "unused.sqlite");
  const env = { ...process.env, NOESIS_DB: dbFile };
  const result = spawnSync(cli, [...args, "--json"], { encoding: "utf8", env });
  assert.equal(result.status, 1, result.stderr);
  const db = new Ledger(":memory:");
  t.after(() => db.close());
  for (const evidence of [checkReply(analyze(reply)), checkReply(JSON.parse(result.stdout))]) {
    for (const [source, status] of [
      [reply.baseline ?? "", "failed"],
      [reply.source, "passed"],
    ] as const) {
      const record = run(db, { source, evidence, granted: true });
      assert.equal(record.receipt.status, status);
      assert.equal(verify(record).verified, true);
    }
  }
  const text = spawnSync(cli, args, { encoding: "utf8", env });
  assert.match(text.stdout, /violated · Withdrawn replies never pass/);
  assert.match(text.stdout, /baseline accepted = false/);
  assert.match(text.stdout, /candidate accepted = true/);
  assert.equal(existsSync(dbFile), false);
  const patch = [
    "analyze",
    "examples/analysis/edited-patch.noe",
    "--baseline",
    "examples/patch.noe",
    "--json",
  ];
  for (const [extra, want] of [
    [[], "widened"],
    [["--policy", "examples/analysis/counts.json"], "equivalent"],
  ] as const) {
    const p = spawnSync(cli, [...patch, ...extra], { encoding: "utf8", env });
    assert.equal(p.status, 0, p.stderr);
    assert.equal(JSON.parse(p.stdout).comparison, want);
  }
  const impossible = join(dir, "empty.json");
  writeFileSync(
    impossible,
    JSON.stringify({ version: 1, assumptions: [{ name: "empty", rule: "false" }] }),
  );
  assert.equal(spawnSync(cli, [...patch, "--policy", impossible], { env }).status, 2);
  assert.equal(existsSync(dbFile), false);
});

test("absent solver leaves ordinary execution available and no partial proof", () => {
  const env = { ...process.env, PATH: "/noesis/no-z3", NOESIS_DB: ":memory:" };
  const p = spawnSync(cli, [...args, "--json"], { encoding: "utf8", env });
  assert.equal(p.status, 3, p.stderr);
  const report = JSON.parse(p.stdout);
  assert.equal(report.status, "unresolved");
  assert.match(report.reason, /Z3/);
  assert.equal(report.comparison, undefined);
  assert.deepEqual(report.witnesses, []);
  assert.deepEqual(report.invariants, []);
  assert.equal(spawnSync(cli, ["demo"], { env }).status, 0);
  assert.equal(spawnSync(cli, [...args, "--allow-assess"], { env }).status, 64);
  assert.equal(
    spawnSync(cli, ["run", "examples/patch.noe", "--policy", "examples/analysis/counts.json"], { env })
      .status,
    64,
  );
  assert.throws(
    () =>
      analyze({
        ...reply,
        policy: { version: 1, invariants: [{ name: "wrong type", rule: "expectedRun" }] },
      }),
    Diagnostic,
  );
});

test("studio analysis observes local request checks and leaves history untouched", async (t) => {
  const { origin, close } = await studio();
  t.after(close);
  const token =
    (await (await fetch(origin)).text()).match(/name="noesis-session" content="([a-f0-9]+)"/)?.[1] ?? "";
  const headers = { origin, "x-noesis": token, "content-type": "application/json" };
  const post = (input: unknown, session = token) =>
    fetch(`${origin}/api/analyze`, {
      method: "POST",
      headers: { ...headers, "x-noesis": session },
      body: JSON.stringify(input),
    });
  assert.equal((await post(reply, "missing")).status, 403);
  assert.equal((await post({ ...reply, granted: true })).status, 400);
  assert.equal((await post({ ...reply, baseline: sample("patch.noe") })).status, 400);
  const padded = reply.source.padEnd(32000);
  const rules = (key: string) =>
    Array.from({ length: 16 }, (_, i) => ({ name: key + i, rule: "true".padEnd(2048) }));
  const large = await post({
    source: padded,
    baseline: padded,
    policy: { version: 1, assumptions: rules("A"), invariants: rules("I") },
  });
  assert.equal(large.status, 200);
  if (solver) assert.equal((await large.json()).comparison, "equivalent");
  assert.equal((await post({ source: "x".repeat(1024 * 1024) })).status, 400);
  const response = await post(reply);
  assert.equal(response.status, 200);
  const result = await response.json();
  if (solver) checkReply(result);
  else assert.equal(result.status, "unresolved");
  assert.deepEqual(await (await fetch(`${origin}/api/history`, { headers })).json(), []);
});

test("analysis limits files before parsing", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "noesis-limit-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const path = join(dir, "large");
  writeFileSync(path, " ".repeat(512 * 1024 + 1));
  for (const [params, limit] of [
    [["analyze", path], 32],
    [["analyze", "examples/patch.noe", "--policy", path], 512],
  ] as const) {
    const result = spawnSync(cli, params, { encoding: "utf8" });
    assert.equal(result.status, 64);
    assert.match(result.stderr, new RegExp(`exceeds ${limit} KiB`));
  }
});
