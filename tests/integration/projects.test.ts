import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { request } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import test from "node:test";
import {
  explain,
  generate,
  type Project,
  projectAccept,
  projectCapture,
  projectExample,
  projectReview,
  projectTest,
  projectValidate,
} from "noesis-local";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

const bin = resolve("target/debug/noesis");
function setup() {
  const cwd = mkdtempSync(join(tmpdir(), "noesis-project-"));
  const project = projectExample();
  const db = join(cwd, "must-not-exist");
  const save = (p: Project) => writeFileSync(join(cwd, "project.noesis.json"), JSON.stringify(p));
  save(project);
  function cli(code: number, args: string[], path = process.env.PATH) {
    const r = spawnSync(bin, [...args, "--json"], {
      cwd,
      env: { ...process.env, PATH: path, NOESIS_DB: db },
      encoding: "utf8",
    });
    assert.equal(r.status, code, r.stderr + r.stdout.slice(0, 100));
    assert.equal(existsSync(db), false);
    return code === 64 ? r.stderr : JSON.parse(r.stdout);
  }
  return { cwd, project, save, cli, close: () => rmSync(cwd, { recursive: true, force: true }) };
}

test("project commands require no ledger or solver and fail closed on incomplete reviews", (t) => {
  const { project, cli, cwd, save, close } = setup();
  t.after(close);
  assert.deepEqual(cli(0, ["example-project"]), project);
  assert.equal(cli(0, ["test"], "").total, 4);
  assert.equal(cli(3, ["review"], "").status, "unresolved");
  assert.equal(cli(3, ["generate", "--program", project.programs[0].name], "").status, "unresolved");
  cli(64, ["test", "--allow-assess"]);
  cli(64, ["review", "--model", "none"]);
  cli(64, ["test", "--filter", "no match"]);
  // A repeated key would otherwise drop the expectation written first.
  const text = JSON.stringify(project);
  const repeated = text.replace('"expect":{', '"expect":{"outcome":"skipped"},"expect":{');
  assert.notEqual(repeated, text);
  writeFileSync(join(cwd, "project.noesis.json"), repeated);
  assert.match(cli(64, ["test"]), /Duplicate key "expect"/);
  save(project);
  const h = projectValidate(project).projectHash;
  assert.equal(projectTest({ project }).projectHash, h);
  assert.throws(() => projectTest({ project, ...{ granted: true } }));
});

for (const index of [0, 1]) {
  test("SDK and CLI preserve, repair and redetect " +
    ["impossible counts", "withdrawn replies"][index], { skip: !solver }, (t) => {
    const { project, save, cli, cwd, close } = setup();
    t.after(close);
    const p = project.programs[index],
      program = p.name;
    const original = p.cases.pop()?.origin;
    assert.ok(original);
    p.source = original.source;
    save(project);
    const request = { project, program };
    const r = projectReview(request);
    assert.equal(r.status, "failed");
    assert.deepEqual(cli(1, ["review", "--program", program]), r);
    const { analysis, changeHash } = r.programs[0];
    const w = analysis.witnesses.find((x) => x.kind === "violation");
    assert.ok(w);
    const c = {
      name: "Remember",
      kind: w.kind,
      property: w.name,
      evidence: w.evidence,
      expect: { outcome: "failed" as const },
    };
    writeFileSync(join(cwd, "case.json"), JSON.stringify(c));
    const flags = ["--program", program, "--change-hash", changeHash];
    const updated = projectCapture({ ...request, ...c, changeHash });
    assert.deepEqual(cli(0, ["capture", ...flags, "--input", "case.json"]), updated);
    assert.deepEqual(cli(0, ["accept", ...flags]), projectAccept({ ...request, changeHash }));
    assert.equal(
      projectReview({ project: projectAccept({ ...request, changeHash }), program }).status,
      "failed",
    );
    save(updated);
    cli(64, ["accept", ...flags]);
    const run = () => projectTest({ project: updated, program, filter: c.name });
    assert.equal(run().failed, 1);
    assert.equal(cli(1, ["test", "--filter", c.name]).failed, 1);
    updated.programs[index].source = p.baseline as string;
    save(updated);
    assert.equal(run().failed, 0);
    assert.equal(cli(0, ["review"]).status, "passed");
    const source = updated.programs[index].source;
    assert.equal(projectReview({ project: updated }).status, "passed");
    writeFileSync(join(cwd, "bad.json"), JSON.stringify(w.evidence));
    assert.equal(cli(0, ["explain", "--program", program, "--input", "bad.json"]).status, "minimum");
    assert.equal(explain({ source, evidence: w.evidence }).changes?.length, 1);
    assert.equal(cli(0, ["generate", "--program", program]).status, "complete");
    assert.equal(generate({ source }).status, "complete");
    updated.programs[index].source = p.source;
    save(updated);
    assert.equal(run().failed, 1);
    assert.equal(cli(1, ["review"]).failed, 1);
  });
}

test("HTTP authoring shares the SDK contract and never exposes desktop project files", async (t) => {
  const { origin, close } = await studio();
  t.after(close);
  const token =
    (await (await fetch(origin)).text()).match(/name="noesis-session" content="([a-f0-9]+)"/)?.[1] ?? "";
  const headers = { origin, "x-noesis": token, "content-type": "application/json" };
  const post = (op: string, input: unknown) =>
    fetch(`${origin}/api/${op}`, { method: "POST", headers, body: JSON.stringify(input) });
  const project = projectExample();
  assert.deepEqual(await (await fetch(`${origin}/api/projectExample`, { headers })).json(), project);
  assert.equal((await post("projectSave", { project })).status, 404);
  assert.equal((await post("projectTest", { project, granted: true })).status, 400);
  const repeated = await fetch(`${origin}/api/projectValidate`, {
    method: "POST",
    headers,
    body: '{"project":{},"project":{}}',
  });
  assert.equal(repeated.status, 400);
  assert.match((await repeated.json()).error, /Duplicate key "project"/);
  assert.deepEqual(await (await post("projectValidate", { project })).json(), projectValidate(project));
  assert.deepEqual(await (await post("projectReview", { project })).json(), projectReview({ project }));
  assert.deepEqual(await (await fetch(`${origin}/api/history`, { headers })).json(), []);
});

test("Large HTTP projects take turns without delaying small requests", async (t) => {
  const { origin, close } = await studio();
  const token =
    (await (await fetch(origin)).text()).match(/name="noesis-session" content="([a-f0-9]+)"/)?.[1] ?? "";
  const headers = { origin, "x-noesis": token, "content-type": "application/json" };
  const size = 2 * 1024 * 1024;
  // Two large requests announce a body and never finish sending it.
  const stalled = [0, 1].map(() => {
    const r = request(`${origin}/api/projectValidate`, {
      method: "POST",
      headers: { ...headers, "content-length": size },
    });
    r.on("error", () => {});
    r.write("{");
    return r;
  });
  t.after(async () => {
    for (const r of stalled) r.destroy();
    await close();
  });
  await new Promise((resolve) => setTimeout(resolve, 300));
  const body = JSON.stringify({ project: projectExample() });
  const post = (text: string) =>
    fetch(`${origin}/api/projectValidate`, { method: "POST", headers, body: text });
  let settled = false;
  const third = post(body.padEnd(size)).then((r) => {
    settled = true;
    return r.status;
  });
  assert.equal((await post(body)).status, 200);
  await new Promise((resolve) => setTimeout(resolve, 1000));
  assert.equal(settled, false);
  for (const r of stalled) r.destroy();
  assert.equal(await third, 200);
});
