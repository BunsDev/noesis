import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import test from "node:test";
import { plan } from "noesis-local";
import { studio } from "../studio.ts";

// Type-check fresh literal payloads (including excess properties) against public contracts.
test("Rust JSON satisfies SDK and browser contracts", async (t) => {
  const { origin, close } = await studio();
  t.after(close);
  const html = await (await fetch(origin)).text();
  const headers = {
    origin,
    "content-type": "application/json",
    "x-noesis": html.match(/name="noesis-session" content="(.*?)"/)?.[1] ?? "",
  };
  const api = async (path: string, body?: unknown) => {
    const r = await fetch(`${origin}/api/${path}`, {
      headers,
      method: body ? "POST" : "GET",
      body: JSON.stringify(body),
    });
    if (!r.ok) throw Error(await r.text());
    return r.json();
  };
  const examples = await api("examples");
  const checks = [["Example[]", examples]];
  for (const ex of examples) {
    checks.push(
      ["Plan", plan(ex.source, ex.evidence)],
      ["Preview", await api("preview", { ...ex, includeProposal: true })],
    );
    checks.push(["Detail", await api("run", { ...ex, id: ex.name, granted: true })]);
    checks.push([
      "Detail",
      await api("run", { ...ex, id: `${ex.name}child`, parent: ex.name, granted: false }),
    ]);
  }
  checks.push(["HistoryRow[]", await api("history")]);
  const file = "target/contracts.mts";
  mkdirSync("target", { recursive: true });
  t.after(() => rmSync(file, { force: true }));
  writeFileSync(
    file,
    `import type * as C from "noesis-local";\n${checks.map(([type, value]) => `(${JSON.stringify(value)} satisfies C.${type});`).join("\n")}`,
  );
  execFileSync(
    "node_modules/.bin/tsc",
    ["--module", "NodeNext", "--strict", "--noEmit", "--skipLibCheck", file],
    { stdio: "inherit" },
  );
});
