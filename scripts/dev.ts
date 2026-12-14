import { execFileSync, spawn } from "node:child_process";
import { build } from "vite";

execFileSync("cargo", ["build", "--locked", "--bin", "noesis"], { stdio: "inherit" });
const watcher = await build({ root: "apps/workbench", build: { watch: {} } });
if (!("on" in watcher)) throw Error("Expected Vite watch mode");
let child: ReturnType<typeof spawn> | undefined;
watcher.on("event", (event) => {
  if (event.code === "ERROR") console.error(event.error);
  if (event.code !== "END" || child) return;
  child = spawn("target/debug/noesis", ["studio", ...process.argv.slice(2)], { stdio: "inherit" });
  child.on("exit", async (code) => {
    await watcher.close();
    process.exitCode = code ?? 1;
  });
});
for (const signal of ["SIGINT", "SIGTERM"] as const)
  process.on(signal, () => {
    if (child) child.kill(signal);
    else void watcher.close();
  });
