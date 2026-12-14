import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { join } from "node:path";

const target = ".githooks";
const configured = spawnSync("git", ["config", "--get", "core.hooksPath"], { encoding: "utf8" });
if (configured.error || ![0, 1].includes(configured.status ?? -1))
  throw Error("Unable to inspect Git hook configuration");
if (configured.status === 0 && configured.stdout.trim() === target) process.exit(0);
const hooks = execFileSync("git", ["rev-parse", "--git-path", "hooks"], { encoding: "utf8" }).trim();
if (
  configured.status === 0 ||
  (existsSync(hooks) &&
    readdirSync(hooks).some((name) => !name.endsWith(".sample") && existsSync(join(hooks, name))))
) {
  console.warn(
    "Preserving existing Git hooks. Chain .githooks/pre-commit from your pre-commit hook. See docs/SECRETS.md.",
  );
  if (process.argv.includes("--explicit")) process.exitCode = 1;
} else {
  execFileSync("git", ["config", "--local", "core.hooksPath", target]);
  console.log("Enabled the Noesis pre-commit check for this repository.");
}
