import { spawnSync } from "node:child_process";
import { join } from "node:path";
import { performance } from "node:perf_hooks";
import * as sdk from "noesis-local";
import { reference } from "./reference.ts";

const { root, old, examples } = await reference();
const [sample] = examples;
const counts = { compile: 100, run: 30, verify: 100, history: 10, startup: 1 };
const cases = Object.keys(counts) as (keyof typeof counts)[];
function setup(api: typeof sdk, native: boolean) {
  const db = new api.Ledger(":memory:");
  const allowed = { ...sample, granted: true };
  const record = api.run(db, allowed);
  for (let i = 1; i < 50; i++) api.run(db, allowed);
  return {
    compile: () => api.compileWasm(api.parse(sample.source)),
    run: () => api.run(db, allowed),
    verify: () => api.verify(record),
    history: () => db.list(50),
    startup: () => {
      const args = ["check", "examples/patch.noe", "--json"];
      const r = native
        ? spawnSync("target/release/noesis", args)
        : spawnSync(process.execPath, [join(root, "bin/noesis.js"), ...args]);
      if (r.status !== 0) throw Error(r.stderr.toString());
    },
    close: () => db.close(),
  };
}
const pair = [setup(old, false), setup(sdk, true)];
const median = (values: number[]) =>
  Number(values.sort((a, b) => a - b)[Math.floor(values.length / 2)].toFixed(4));
console.log("Median ms/op across 21 alternating batches. CPU excludes child processes.");
for (const key of cases) {
  const times = pair.map(() => ({ wall: [] as number[], cpu: [] as number[] }));
  for (const impl of pair) impl[key]();
  for (let round = 0; round < 21; round++) {
    for (const index of round % 2 ? [1, 0] : [0, 1]) {
      const fn = pair[index][key];
      const start = performance.now(),
        before = process.cpuUsage();
      for (let i = 0; i < counts[key]; i++) fn();
      const used = process.cpuUsage(before);
      times[index].wall.push((performance.now() - start) / counts[key]);
      times[index].cpu.push((used.user + used.system) / 1000 / counts[key]);
    }
  }
  console.log(
    key,
    JSON.stringify(
      times.map(({ wall, cpu }, i) => ({
        name: i ? "native" : "0.1",
        wall: median(wall),
        cpu: key === "startup" ? undefined : median(cpu),
      })),
    ),
  );
}
for (const impl of pair) impl.close();
