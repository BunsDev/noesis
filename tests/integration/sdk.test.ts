import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import {
  bind,
  compare,
  compileWasm,
  type Decision,
  Diagnostic,
  type Evidence,
  Ledger,
  parse,
  plan,
  run,
  verify,
} from "noesis-local";

const example = (name: string) => ({
  source: readFileSync(`examples/${name}.noe`, "utf8"),
  evidence: JSON.parse(readFileSync(`examples/${name}.json`, "utf8")),
});
const patch = example("patch"),
  src = patch.source;
const regression = JSON.parse(readFileSync("examples/regression.json", "utf8"));
const golden = JSON.parse(readFileSync("fixtures/legacy.json", "utf8"));
const allowed = { ...patch, id: "base", granted: true };
test("01 provenance and golden plans, including CRLF", () => {
  for (const [i, name] of ["patch", "research", "continuity"].entries()) {
    const { source, evidence } = example(name);
    const p = plan(source, evidence);
    assert.deepEqual(p, golden.plans[i]);
    assert.deepEqual(bind(p.program, evidence), evidence);
    assert.equal(Buffer.from(compileWasm(p.program)).toString("base64"), golden.modules[i]);
  }
  assert.equal(parse(`# notes\r\n${src}`).checks.length, 3);
});
for (const [name, from, to] of [
  ["forward references", "flaky == 0", "other"],
  ["duplicate symbols", "input total", "input passed"],
  ["type confusion", "total > 0", "clean > 0"],
  ["mismatched equality", "flaky == 0", "flaky == false"],
  ["unsupported effects", "propose assess", "propose publish"],
  ["unsupported isolation", "sandbox wasm", "sandbox host"],
  ["undeclared view fields", "show clean", "show absent"],
  ["unsupported types", "total: int", "total: text"],
  ["non-boolean beliefs", "flaky == 0", "flaky"],
  ["oversize literals", "flaky == 0", "flaky == 2147483648"],
  ["oversize nesting", "flaky == 0", `${"not ".repeat(40)}true`],
  ["duplicate labels", "Clean build", "No flaky tests"],
  ["unterminated strings", '"Clean build"', '"oops'],
  ["unclosed block", "  }", " "],
  ["control characters", "Clean build", "Bad\\nstring"],
  ["trailing syntax", "\n}\n", "\n}\nunknown"],
]) {
  test(`compiler rejects ${name}`, () => {
    assert.throws(
      () => parse(src.replace(from, to)),
      (e) => e instanceof Diagnostic && (e.line ?? 0) >= 1 && (e.column ?? 0) >= 1,
    );
  });
}
test("18 size boundaries and declaration limits", () => {
  for (const s of [
    "",
    " ".repeat(33000),
    "a ".repeat(2050),
    src.replace("flaky == 0", `${"true and ".repeat(64)}true`),
    src.replace("total: int", "constructor: int"),
    src.replace("Clean build", "bad\\u200b"),
    src.replace("Clean build", "bad\\ud800"),
  ])
    assert.throws(() => parse(s), Diagnostic);
  const lines = (n: number, text: (i: number) => string) =>
    Array.from({ length: n }, (_, i) => text(i)).join("\n");
  for (const [at, limit, gen] of [
    ["input clean", 28, (i: number) => `input i${i}: int`],
    ["propose", 30, (i: number) => `belief b${i} = true`],
    ['view "', 29, (i: number) => `check "c${i}" = false`],
  ] as const) {
    parse(src.replace(at, `${lines(limit, gen)}\n${at}`));
    assert.throws(() => parse(src.replace(at, `${lines(limit + 1, gen)}\n${at}`)), Diagnostic);
  }
  const many = src.replace("propose", `${lines(9, (i) => `belief b${i} = true`)}\npropose`);
  for (const n of [8, 9]) {
    const s = many.replace("show clean", `${lines(n, (i) => `show b${i} "B${i}"`)}\nshow clean`);
    if (n === 8) parse(s);
    else assert.throws(() => parse(s), Diagnostic);
  }
});
test("19 closed report and numeric normalization", () => {
  const { facts } = patch.evidence;
  for (const bad of [
    { total: -1 },
    { clean: 1 },
    { passed: 0.25 },
    { flaky: "0" },
    { extra: false },
    { total: 2147483648 },
    { passed: undefined },
  ]) {
    assert.throws(() => plan(src, { revision: "r", facts: { ...facts, ...bad } }), Diagnostic);
  }
  for (const evidence of [
    { ...patch.evidence, revision: "" },
    { ...patch.evidence, granted: true },
    { facts: {} },
  ])
    assert.throws(() => plan(src, evidence as Evidence), Diagnostic);
  const p = plan(src, { revision: "r08", facts: { clean: true, passed: 12, flaky: -0, total: 12 } });
  assert.equal(p.snapshot.evidenceHash, golden.plans[0].snapshot.evidenceHash);
});
test("20–22 real modules, exported checks and precedence", () => {
  const source = src
    .replace("flaky == 0", "not false or false and false")
    .replace("= clean\n", "= complete == stable\n");
  const p = plan(source, patch.evidence);
  const m = new WebAssembly.Module(compileWasm(p.program));
  assert.deepEqual(WebAssembly.Module.imports(m), []);
  assert.deepEqual(
    WebAssembly.Module.exports(m).map((x) => x.kind),
    Array(3).fill("function"),
  );
  const worker = new WebAssembly.Instance(m);
  assert.equal(p.values.at(-1), true);
  assert.equal((worker.exports.check2 as CallableFunction)(...p.values.map(Number)), 1);
});
test("23–25, 28, 32 fork isolation, gates, idempotency and tampering", (t) => {
  const db = new Ledger(":memory:");
  t.after(() => db.close());
  const a = run(db, allowed);
  const b = run(db, { ...allowed, id: "fork", parent: a.id, evidence: regression });
  const diff = compare(a, b);
  assert.deepEqual(diff.status, ["passed", "failed"]);
  assert.deepEqual(
    diff.facts.map((f) => f.name),
    ["passed", "flaky"],
  );
  assert.deepEqual(
    diff.beliefs.map((f) => f.name),
    ["complete", "stable"],
  );
  assert.deepEqual(
    diff.checks.map((f) => f.name),
    ["Every test passed", "No flaky tests"],
  );
  assert.equal(b.receipt.checks.filter((c) => c.passed).length, 1);
  assert.ok(verify(b).verified);
  const denied = run(db, { ...patch, parent: a.id });
  assert.deepEqual(compare(a, denied).grant, [true, false]);
  assert.equal(denied.receipt.status, "denied");
  assert.equal(denied.receipt.started, false);
  assert.deepEqual(run(db, allowed), a);
  assert.deepEqual(db.get(a.id), a);
  assert.equal(db.list().length, 3);
  assert.throws(() => db.list(101), /limit/);
  assert.throws(() => run(db, { ...allowed, granted: false }), /different/);
  assert.throws(() => run(db, { ...allowed, evidence: regression }), /different/);
  assert.throws(() => run(db, { ...patch, parent: "missing" }), /preserve/);
  assert.throws(() => run(db, { ...example("research"), parent: a.id }), /preserve/);
  assert.throws(() => run(db, { ...patch, granted: 1 as unknown as boolean }), /explicit/);
  assert.throws(() => verify({ ...a, granted: false }), /digest/);
  assert.throws(() => verify({ ...a, receipt: b.receipt, receiptHash: b.receiptHash }), /digest/);
  assert.throws(() => verify({ ...a, engine: "unknown" }), /version/);
  for (const record of golden.records as Decision[]) assert.ok(verify(record).verified);
});
test("31 triggers reject changes and corrupted data fails reads", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "noesis-sdk-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const path = join(dir, "db.sqlite");
  const db = new Ledger(path);
  run(db, allowed);
  db.close();
  const con = new DatabaseSync(path);
  for (const table of ["attempts", "receipts"]) {
    assert.throws(() => con.exec(`DELETE FROM ${table}`), /Append-only/);
    assert.throws(() => con.exec(`UPDATE ${table} SET body='{}'`), /Append-only/);
  }
  con.exec("DROP TRIGGER no_UPDATE_receipts;UPDATE receipts SET body='{}'");
  con.close();
  const next = new Ledger(path);
  assert.throws(() => next.get("base"), /integrity/);
  next.close();
});
test("33 model is bound to input and has no authority", (t) => {
  const db = new Ledger(":memory:");
  t.after(() => db.close());
  const { sourceHash, evidenceHash } = plan(src, patch.evidence).snapshot;
  for (const action of ["assess", "abstain"] as const) {
    const suggestion = { by: "ollama:test", action, sourceHash, evidenceHash } as const;
    const r = run(db, { ...patch, suggestion });
    assert.equal(r.receipt.status, action === "assess" ? "denied" : "skipped");
    assert.ok(!r.receipt.started && verify(r).verified);
    assert.throws(() => run(db, { ...patch, evidence: regression, suggestion }), /does not match/);
  }
  const evidence = { revision: "zero", facts: { ...patch.evidence.facts, total: 0 } };
  const hash = plan(src, evidence).snapshot.evidenceHash;
  const r = run(db, {
    source: src,
    evidence,
    granted: true,
    suggestion: { by: "ollama:test", action: "assess", sourceHash, evidenceHash: hash },
  });
  assert.equal(r.receipt.status, "skipped");
  assert.equal(r.receipt.started, false);
});
test("35 continuity conditions fail independently", (t) => {
  const db = new Ledger(":memory:");
  t.after(() => db.close());
  const sample = example("continuity");
  const facts = { ...sample.evidence.facts, observedSession: 42 };
  for (const change of [
    {},
    { observedSession: 41 },
    { observedRun: 131 },
    { hasReply: false },
    { withdrawn: true },
  ]) {
    const r = run(db, {
      ...sample,
      granted: true,
      evidence: { revision: "recovered", facts: { ...facts, ...change } },
    });
    assert.equal(r.receipt.status, Object.keys(change).length ? "failed" : "passed");
    assert.equal(r.beliefs.at(-1)?.value, !Object.keys(change).length);
  }
});
