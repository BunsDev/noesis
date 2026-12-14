import assert from "node:assert/strict";
import { copyFileSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import * as api from "noesis-local";
import { reference } from "./reference.ts";

const { old, examples, requests, cases, path, dir, golden } = await reference();
const saved = JSON.parse(readFileSync("fixtures/legacy.json", "utf8"));
const copy = join(dir, "copy.sqlite");
copyFileSync(path, copy);
const db = new api.Ledger(copy);
assert.deepEqual(db.list(), golden.history);
const pending = db.get("pending");
assert.equal(api.verify(pending).verified, false);
for (const record of golden.records) {
  assert.deepEqual(db.get(record.id), record);
  assert.deepEqual(api.verify(record), old.verify(record));
}
for (const [i, req] of requests.entries()) {
  assert.deepEqual(api.run(db, req), golden.records[i]);
  const p = api.plan(req.source, req.evidence);
  assert.equal(JSON.stringify(p), JSON.stringify(old.plan(req.source, req.evidence)));
  assert.deepEqual(api.bind(p.program, req.evidence), p.snapshot.evidence);
  const bytes = api.compileWasm(p.program);
  assert.deepEqual(bytes, old.compileWasm(p.program));
  if (i < 3) assert.equal(Buffer.from(bytes).toString("base64"), saved.modules[i]);
}
const [patch] = examples;
const original = new old.Ledger(path);
const normal = (record: api.Decision) => {
  const {
    attemptHash,
    receiptHash,
    createdAt,
    receipt: { finishedAt, ...receipt },
    ...attempt
  } = record;
  return { attempt, receipt };
};
for (let i = 0; i < 120; i++) {
  const op = ["<", "<=", ">", ">=", "==", "!="][i % 6];
  const literal = [0, 1, 63, 64, 127, 128, 8191, 8192, 2147483647, 65535][Math.floor(i / 6) % 10];
  const source = patch.source.replace(
    "= clean\n",
    `= not (passed ${op} ${literal}) or false and clean\n`,
  );
  const req = {
    source,
    evidence: {
      revision: "diff",
      facts: { flaky: -0, passed: i < 60 ? literal : i, clean: true, total: 1 },
    },
    id: `g${i}`,
    granted: true,
  };
  const p = api.parse(source);
  assert.deepEqual(p, old.parse(source));
  assert.deepEqual(api.compileWasm(p), old.compileWasm(p));
  const a = api.run(db, req),
    b = old.run(original, req);
  assert.deepEqual(normal(a), normal(b));
  assert.ok(old.verify(a).verified && api.verify(b).verified);
}
db.close();
original.close();
const back = new old.Ledger(copy);
assert.ok(old.verify(back.get("g119")).verified);
back.close();
const sql = new DatabaseSync(copy);
assert.equal(sql.prepare("PRAGMA user_version").get()?.user_version, 1);
sql.close();
const errors = (fn: () => unknown) => {
  try {
    fn();
  } catch (e) {
    if (e instanceof Error) return e.message;
    throw e;
  }
  throw Error("Unexpected acceptance");
};
for (const source of [
  ...cases,
  ...["1", "0 != true", "not false and 1", "_", `${"true and ".repeat(64)}true`].map((x) =>
    patch.source.replace("flaky == 0", x),
  ),
]) {
  assert.equal(
    errors(() => api.parse(source)),
    errors(() => old.parse(source)),
  );
}
console.log(
  "Parity: 8 archive attempts + pending reservation, 120 generated runs, 12 diagnostics, exact modules, bidirectional verification and SQLite reopen",
);
