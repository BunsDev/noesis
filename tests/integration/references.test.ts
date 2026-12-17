import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  bundleCreate,
  bundleExample,
  historyExample,
  projectValidate,
  referenceAccept,
  referenceExport,
  referenceInspect,
  referenceList,
  referenceVerify,
} from "noesis-local";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

const file = "examples/references/sender.noesis-bundle.json";
const bundle = readFileSync(file, "utf8");
const reference = historyExample().previous;
const expected = projectValidate(reference).projectHash;
const request = { reference, expected, bundle };
const cli = "target/debug/noesis";

test("A sender-selected pass cannot hide either deleted case", async (t) => {
  const home = mkdtempSync(join(tmpdir(), "noesis-pins-"));
  const env = { ...process.env, NOESIS_REFERENCE_HOME: home };
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const args = [
    "reference",
    "accept",
    "examples/decision-lab.noesis.json",
    "Team",
    expected,
    "0",
    "First decision",
  ];
  const writers = [0, 1].map(() => once(spawn(cli, args, { env }), "exit"));
  assert.deepEqual((await Promise.all(writers)).map((r) => r[0]).sort(), [0, 64]);
  const result = spawnSync(cli, ["reference", "verify", "@1", expected, file, "--json"], {
    env,
    encoding: "utf8",
  });
  assert.equal(result.status, solver ? 1 : 3, result.stderr);
  const report = referenceVerify(request);
  assert.deepEqual(JSON.parse(result.stdout), report);
  assert.equal(report.sender.status, solver ? "reproduced" : "unresolved");
  assert.equal(report.status, solver ? "failed" : "unresolved");
  assert.equal(report.baseline?.status, solver ? "failed" : "unresolved");
  if (solver) assert.equal(report.sender.policy, "passed");
  for (const p of report.local.programs) {
    assert.equal(p.change, "matched");
    assert.equal(p.replay.failed, 1);
    assert.equal(p.replay.cases[0].actual, "passed");
    assert.equal(p.replay.cases[0].expect.outcome, "failed");
  }
  assert.throws(() => referenceVerify({ ...request, expected: "changed" }));
  assert.throws(() => referenceVerify({ ...request, acknowledgement: report.local.comparisonHash }));
  const server = await studio();
  t.after(server.close);
  const token =
    (await (await fetch(server.origin)).text()).match(
      /name="noesis-session" content="([a-f0-9]+)"/,
    )?.[1] ?? "";
  const headers = { origin: server.origin, "x-noesis": token, "content-type": "application/json" };
  const response = await fetch(`${server.origin}/api/referenceVerify`, {
    method: "POST",
    headers,
    body: JSON.stringify(request),
  });
  assert.deepEqual(await response.json(), report);
  assert.deepEqual(await (await fetch(`${server.origin}/api/history`, { headers })).json(), []);
});

test("Decisions survive replacement and stale writes cannot erase history", (t) => {
  const home = mkdtempSync(join(tmpdir(), "noesis-store-"));
  const original = process.env.NOESIS_REFERENCE_HOME;
  process.env.NOESIS_REFERENCE_HOME = home;
  t.after(() => {
    if (original === undefined) delete process.env.NOESIS_REFERENCE_HOME;
    else process.env.NOESIS_REFERENCE_HOME = original;
    rmSync(home, { recursive: true, force: true });
  });
  const first = { name: "Release", expected, project: reference, prior: 0, reason: "Approved" };
  assert.deepEqual(referenceList(), []);
  const saved = referenceAccept(first);
  const next = { ...first, project: { ...reference, name: "Revised" }, prior: saved.id };
  assert.throws(() => referenceAccept(next));
  next.expected = projectValidate(next.project).projectHash;
  const updated = referenceAccept(next);
  assert.throws(() => referenceAccept(next));
  assert.deepEqual(
    referenceList().map((d) => d.id),
    [updated.id, saved.id],
  );
  assert.deepEqual(referenceExport({ id: saved.id, expected }), reference);
  assert.throws(() => referenceExport({ id: updated.id, expected }));
  assert.throws(() => referenceExport({ id: 999, expected }));
});

test("Reviewer acknowledgement is independent of sender intent and exact to the change", {
  skip: !solver,
}, () => {
  const b = bundleExample({ name: "tightening" });
  assert.ok(b.previous);
  const pair = { previous: b.previous, project: b.project };
  const approved = bundleCreate({
    ...pair,
    acknowledgement: "comparisonHash" in b.claim ? b.claim.comparisonHash : "",
  });
  const inputs = {
    reference: b.previous,
    expected: projectValidate(b.previous).projectHash,
    bundle: approved,
  };
  const r = referenceVerify(inputs);
  assert.equal(r.sender.policy, "passed");
  assert.equal(r.status, "review");
  assert.ok(r.reviewHash);
  assert.throws(() => referenceVerify({ ...inputs, acknowledgement: approved.acknowledgement }));
  assert.equal(referenceVerify({ ...inputs, acknowledgement: r.reviewHash }).status, "passed");
  const changed = bundleCreate({ project: { ...b.project, name: "Changed" } });
  assert.throws(() => referenceVerify({ ...inputs, bundle: changed, acknowledgement: r.reviewHash }));
  const missing = bundleCreate({ project: { ...reference, programs: reference.programs.slice(0, 1) } });
  assert.equal(referenceVerify({ ...request, bundle: missing }).status, "incompatible");
  assert.equal(
    referenceVerify({ ...request, bundle: bundleExample({ name: "inconsistent" }) }).status,
    "inconsistent",
  );
});

test("Independent cases and policies stay separate for shared sources", { skip: !solver }, () => {
  const a = structuredClone(reference);
  const original = a.programs[0];
  a.programs = [original, { ...structuredClone(original), name: "Another patch" }];
  const c = structuredClone(a);
  c.programs[1].cases[0].expect.outcome = "failed";
  const changed = referenceVerify({
    reference: a,
    expected: projectValidate(a).projectHash,
    bundle: bundleCreate({ project: c }),
  });
  assert.equal(changed.status, "failed");
  assert.equal(changed.local.currentIssues[0].name, "Another patch");
  assert.equal(changed.local.programs.find((p) => p.name === original.name)?.status, "passed");
  const altered = structuredClone(a);
  altered.programs[1].policy = {
    version: 1,
    invariants: [{ name: "Exclude complete builds", rule: "passed < total" }],
  };
  const result = referenceVerify({
    reference: altered,
    expected: projectValidate(altered).projectHash,
    bundle: bundleCreate({ project: a }),
  });
  assert.equal(result.status, "failed");
  assert.equal(result.local.programs.find((p) => p.name === "Another patch")?.status, "failed");
});

test("Reference import preserves strict JSON and cannot change the chosen digest", () => {
  const text = readFileSync("examples/decision-lab.noesis.json", "utf8");
  const snapshot = referenceInspect(text);
  assert.equal(snapshot.projectHash, expected);
  assert.deepEqual(snapshot.project, reference);
  assert.throws(() => referenceInspect(text.replace("{", '{ "version": 1,')), /Duplicate/);
});
