import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { chmodSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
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

test("Reference output escapes characters from files and the store that could drive the terminal", (t) => {
  const home = mkdtempSync(join(tmpdir(), "noesis-pins-"));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const env = { ...process.env, NOESIS_REFERENCE_HOME: home, NOESIS_DB: join(home, "unused.sqlite") };
  const run = (...args: string[]) => spawnSync(cli, ["reference", ...args], { env, encoding: "utf8" });
  // Only line breaks and indentation may be invisible in the output.
  const hidden = (text: string) =>
    [...text]
      .map((c) => c.codePointAt(0) ?? 0)
      .filter(
        (c) =>
          (c < 32 && c !== 10) ||
          (c >= 0x7f && c <= 0x9f) ||
          c === 0xad ||
          (c >= 0x200b && c <= 0x200f) ||
          (c >= 0x2028 && c <= 0x202e) ||
          (c >= 0x2060 && c <= 0x206f) ||
          c === 0xfeff,
      );
  const hostile = "\u001b[2J\u007f\u009b2J\u202e\u200b\u2028";
  const project = structuredClone(reference);
  project.description = `Approved ${hostile} policy`;
  const file = join(home, "hostile.noesis.json");
  writeFileSync(file, JSON.stringify(project));
  const hash = projectValidate(project).projectHash;
  for (const json of [[], ["--json"]]) {
    const out = run("inspect", file, ...json);
    assert.equal(out.status, 0, out.stderr);
    assert.deepEqual(hidden(out.stdout), []);
    assert.equal(JSON.parse(out.stdout).project.description, project.description);
  }
  assert.equal(run("accept", file, "Release", hash, "0", "Reviewed").status, 0);
  const store = new DatabaseSync(join(home, "references.sqlite3"));
  store.prepare("UPDATE decisions SET name = ?, reason = ?").run(`Release${hostile}`, hostile);
  store.close();
  for (const args of [["list"], ["list", "--json"], ["export", "1", hash]]) {
    const out = run(...args);
    assert.equal(out.status, 0, out.stderr);
    assert.deepEqual(hidden(out.stdout), []);
    const value = JSON.parse(out.stdout);
    if (args[0] === "list") assert.equal(value[0].reason, hostile);
    else assert.deepEqual(value, project);
  }
  const verify = run("verify", "@1", hash, file);
  assert.notEqual(verify.status, 0);
  assert.deepEqual(hidden(verify.stderr), []);
  const text = run("verify", file, hash, "examples/references/sender.noesis-bundle.json");
  assert.deepEqual(hidden(text.stdout), []);
});

test("The reference store is private even in an existing shared directory", (t) => {
  const home = mkdtempSync(join(tmpdir(), "noesis-pins-"));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  chmodSync(home, 0o755);
  const env = { ...process.env, NOESIS_REFERENCE_HOME: home };
  const args = [
    "reference",
    "accept",
    "examples/decision-lab.noesis.json",
    "Team",
    expected,
    "0",
    "First",
  ];
  assert.equal(spawnSync(cli, args, { env, encoding: "utf8" }).status, 0);
  assert.equal(statSync(join(home, "references.sqlite3")).mode & 0o777, 0o600);
});
