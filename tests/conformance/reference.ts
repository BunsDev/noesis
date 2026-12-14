import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

export async function reference() {
  const archive = process.env.NOESIS_ARCHIVE || join(homedir(), "Downloads/Noesis-0.1.0.zip");
  assert.equal(
    createHash("sha256").update(readFileSync(archive)).digest("hex"),
    "cf43686502c9fa50ac0c10b82d7348709c787c7a50644661ef6b039881116c9d",
  );
  const dir = mkdtempSync(join(tmpdir(), "noesis-reference-"));
  process.on("exit", () => rmSync(dir, { recursive: true, force: true }));
  execFileSync("unzip", ["-q", archive, "-d", dir]);
  const root = join(dir, "noesis");
  const load = (name: string) => import(pathToFileURL(join(root, "src", `${name}.js`)).href);
  const old = await load("index");
  const samples = await load("examples");
  const examples = samples.examples();
  const [patch] = examples;
  const requests = [
    ...examples.map((ex: { name: string }) => ({ ...ex, granted: true, id: ex.name })),
    { ...patch, id: "changed", parent: "patch", evidence: samples.regression(), granted: true },
    { ...patch, id: "denied" },
    {
      ...patch,
      id: "empty",
      evidence: { revision: "empty", facts: { ...patch.evidence.facts, total: 0 } },
    },
    {
      ...patch,
      id: "model",
      suggestion: {
        by: "ollama:test",
        action: "abstain",
        ...old.plan(patch.source, patch.evidence).snapshot,
      },
    },
    {
      ...patch,
      id: "unicode",
      granted: true,
      source: patch.source.replace("Patch review", "Résumé 🧪 結果").replaceAll("\n", "\r\n"),
    },
  ];
  const path = join(dir, "legacy.sqlite");
  const db = new old.Ledger(path);
  const records = requests.map((req) => old.run(db, req));
  const pending = new old.Ledger(path);
  pending.finish = () => {
    throw Error("interrupted");
  };
  assert.throws(() => old.run(pending, { ...patch, id: "pending", granted: true }), /interrupted/);
  pending.close();
  const history = db.list();
  db.close();
  const cases = [
    "",
    " ".repeat(33000),
    ...["false == 1", "not 1", "absent", "2147483648", `${"not ".repeat(33)}true`].map((x) =>
      patch.source.replace("flaky == 0", x),
    ),
  ];
  const diagnostics = cases.map((source) => {
    try {
      old.parse(source);
    } catch (e) {
      if (e instanceof Error) return e.message;
      throw e;
    }
    throw Error("expected rejection");
  });
  const plans = examples.map((ex: { source: string; evidence: unknown }) =>
    old.plan(ex.source, ex.evidence),
  );
  const modules = plans.map(({ program }: { program: unknown }) =>
    Buffer.from(old.compileWasm(program)).toString("base64"),
  );
  return {
    old,
    root,
    dir,
    path,
    examples,
    requests,
    cases,
    golden: { plans, modules, diagnostics, records, history },
  };
}
if (import.meta.main) {
  const { golden, root, path } = await reference();
  execFileSync(process.execPath, ["--test"], {
    cwd: root,
    stdio: "inherit",
    env: { ...process.env, NOESIS_DB: join(root, "scratch.sqlite") },
  });
  const fixture = "fixtures/legacy.json";
  if (process.argv.includes("--capture")) writeFileSync(fixture, `${JSON.stringify(golden, null, 2)}\n`);
  const saved = JSON.parse(readFileSync(fixture, "utf8"));
  for (const k of ["plans", "modules", "diagnostics"] as const) assert.deepEqual(golden[k], saved[k]);
  console.log("Verified archive, plans, modules and diagnostics. Disposable SQLite fixture:", path);
}
