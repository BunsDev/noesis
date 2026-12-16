import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import test from "node:test";
import {
  type HistoricalReport,
  historicalCapture,
  historicalReview,
  historyExample,
  type Project,
  projectReview,
  projectTest,
} from "noesis-local";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

const example = (file: string): Project =>
  JSON.parse(readFileSync(`examples/${file}.noesis.json`, "utf8"));
function fixture() {
  const dir = mkdtempSync(join(tmpdir(), "historical-"));
  const pair = historyExample();
  const save = (name: string, value: unknown) => writeFileSync(join(dir, name), JSON.stringify(value));
  const db = join(dir, "unused.sqlite");
  save("old", pair.previous);
  save("new", pair.project);
  function cli(code: number, args: string[] = [], path = process.env.PATH, op = "review-history") {
    const out = spawnSync(resolve("target/debug/noesis"), [op, "old", "new", "--json", ...args], {
      cwd: dir,
      env: { ...process.env, PATH: path, NOESIS_DB: db },
      encoding: "utf8",
    });
    assert.equal(out.status, code, out.stderr + out.stdout.slice(0, 100));
    assert.equal(existsSync(db), false);
    return code === 64 ? out.stderr : JSON.parse(out.stdout);
  }
  return { pair, save, cli, close: () => rmSync(dir, { recursive: true, force: true }) };
}

test("History has no authority and unresolved analysis retains old failing cases", (t) => {
  const { pair, cli, close } = fixture();
  t.after(close);
  assert.deepEqual(pair, { previous: example("decision-lab"), project: example("weakened") });
  const r: HistoricalReport = cli(3, [], "");
  assert.equal(r.status, "unresolved");
  for (const p of r.programs) {
    assert.ok(p.change === "matched");
    assert.equal(p.replay.failed, 1);
    assert.equal(p.analysis.status, "unresolved");
  }
  assert.equal(cli(3, ["--acknowledge", r.comparisonHash], "").acknowledged, false);
  for (const args of [["--allow-assess"], ["--db", "other"], ["--model", "model"], ["--filter", "case"]])
    cli(64, args);
  assert.throws(() => historicalReview({ ...pair, ...{ granted: true } }));
  assert.throws(() => historicalReview({ ...pair, previous: { ...pair.previous, programs: [] } }));
});

test("Two green regressions, explicit capture and historical repair reproduce through CLI and SDK", {
  skip: !solver,
}, (t) => {
  const { pair, cli, save, close } = fixture();
  t.after(close);
  assert.equal(projectReview({ project: pair.project }).status, "passed");
  const input = JSON.stringify(pair);
  let report = historicalReview(pair);
  assert.deepEqual(cli(1), report);
  assert.equal(JSON.stringify(pair), input);
  assert.equal(report.currentStatus, "passed");
  assert.equal(historicalReview({ ...pair, acknowledgement: report.comparisonHash }).status, "failed");
  for (const [index, program] of pair.project.programs.entries()) {
    const item = report.programs.find((x) => x.name === program.name);
    assert.ok(item?.change === "matched");
    assert.equal(item.replay.failed, 1);
    assert.equal(item.replay.cases[0].change, index ? "changed" : "removed");
    const w = item.analysis.witnesses.find((w) => w.kind === "violation");
    assert.ok(w);
    assert.equal(w.newDomain, Boolean(index));
    const c = {
      evidence: w.evidence,
      name: `Remember ${index}`,
      expect: { outcome: "failed" as const },
    };
    const request = { ...pair, ...c, comparisonHash: report.comparisonHash, program: program.name };
    assert.throws(() => historicalCapture({ ...request, comparisonHash: "stale" }));
    assert.throws(() =>
      historicalCapture({ ...request, evidence: { ...c.evidence, revision: "other" } }),
    );
    assert.throws(() => historicalCapture({ ...request, expect: JSON.parse("{}") }));
    const next = historicalCapture(request);
    save("case", c);
    assert.deepEqual(
      cli(
        0,
        ["--program", program.name, "--comparison-hash", report.comparisonHash, "--input", "case"],
        undefined,
        "capture-history",
      ),
      next,
    );
    assert.equal(projectTest({ project: next }).failed, 1);
    const captured = next.programs[index].cases.at(-1);
    assert.ok(captured);
    assert.ok(captured.origin?.kind.includes(report.comparisonHash));
    next.programs[index] = structuredClone(pair.previous.programs[index]);
    next.programs[index].cases.push(captured);
    pair.project = next;
    save("new", next);
    report = historicalReview(pair);
    assert.deepEqual(cli(index ? 0 : 1), report);
  }
  assert.equal(report.status, "passed");
  assert.equal(projectTest({ project: pair.project }).total, 6);
});

test("Legitimate tightening requires a deliberate decision, while equivalent source changes pass", {
  skip: !solver,
}, (t) => {
  const { pair, cli, save, close } = fixture();
  t.after(close);
  pair.project = structuredClone(pair.previous);
  const p = pair.project.programs[0];
  p.source = p.source.replace("passed == total", "total == passed");
  assert.equal(historicalReview(pair).status, "passed");
  p.source = p.source.replace("total == passed", "total == passed and total > 1");
  delete p.baseline;
  save("new", pair.project);
  const r = historicalReview(pair);
  assert.equal(r.status, "review");
  assert.deepEqual(cli(2), r);
  const args = ["--acknowledge", r.comparisonHash];
  assert.equal(cli(0, args).acknowledged, true);
  const acknowledged = () => historicalReview({ ...pair, acknowledgement: r.comparisonHash });
  assert.equal(acknowledged().status, "passed");
  pair.previous.name += " earlier";
  assert.throws(acknowledged, /Stale/);
  save("old", pair.previous);
  cli(64, args);
  pair.previous = example("decision-lab");
  p.cases[0].name += " modified";
  assert.throws(acknowledged, /Stale/);
  p.name = "different";
  const renamed = historicalReview(pair);
  assert.equal(renamed.status, "incompatible");
  assert.deepEqual(
    renamed.programs.map((x) => x.change),
    ["removed", "added", "matched"],
  );
});

test("Loopback comparisons reproduce the SDK result without creating a record", async (t) => {
  const { origin, close } = await studio();
  t.after(close);
  const token =
    (await (await fetch(origin)).text()).match(/name="noesis-session" content="([a-f0-9]+)"/)?.[1] ?? "";
  const headers = { origin, "x-noesis": token, "content-type": "application/json" };
  const request = (value: unknown) =>
    fetch(`${origin}/api/historicalReview`, { method: "POST", headers, body: JSON.stringify(value) });
  const pair = historyExample();
  assert.deepEqual(await (await request(pair)).json(), historicalReview(pair));
  assert.equal((await request({ ...pair, model: "x" })).status, 400);
  assert.deepEqual(await (await fetch(`${origin}/api/history`, { headers })).json(), []);
});

test("Missing earlier evidence and newly failing obligations cannot be acknowledged away", {
  skip: !solver,
}, () => {
  const { previous } = historyExample();
  const project = structuredClone(previous);
  const old = previous.programs[0];
  old.cases = [];
  const empty = historicalReview({ previous, project });
  assert.equal(empty.status, "empty");
  assert.equal(
    historicalReview({ previous, project, acknowledgement: empty.comparisonHash }).status,
    "empty",
  );
  old.cases = structuredClone(project.programs[0].cases);
  project.programs[0].cases.push({
    ...old.cases[0],
    name: "Additional failure",
    expect: { outcome: "failed" },
  });
  const r = historicalReview({ previous, project });
  assert.equal(r.status, "failed");
  assert.equal(r.currentIssues.length, 1);
  assert.equal(r.currentIssues[0].cases[0].name, "Additional failure");
  assert.equal(r.currentIssues[0].cases[0].differences[0].actual, "passed");
});

test("Captured evidence replays without a solver, grants or a candidate judgement", (t) => {
  const { pair, cli, save, close } = fixture();
  t.after(close);
  const r: HistoricalReport = cli(3, [], "");
  const program = pair.previous.programs[0];
  const args = ["--program", program.name, "--comparison-hash", r.comparisonHash, "--input", "case"];
  const item = { name: "Remember", evidence: program.cases[1].evidence, expect: { outcome: "failed" } };
  save("case", item);
  assert.equal(projectTest({ project: cli(0, args, "", "capture-history") }).failed, 1);
  save("case", { ...item, evidence: { ...program.cases[0].evidence, revision: "analysis-1" } });
  cli(64, args, "", "capture-history");
  save("case", { ...item, expect: { eligible: true } });
  cli(64, args, "", "capture-history");
});
