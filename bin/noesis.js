#!/usr/bin/env node
// Preserve the 0.1 invocation and caller's working directory. Rust owns argument parsing.
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const binary = fileURLToPath(new URL("../target/release/noesis", import.meta.url));
const child = spawn(binary, process.argv.slice(2), { stdio: "inherit" });
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => child.kill(signal));
child.on("error", (e) => {
  console.error("Noesis · Run npm run build first.", e.message);
  process.exitCode = 64;
});
child.on("exit", (code) => {
  process.exitCode = code ?? 64;
});
