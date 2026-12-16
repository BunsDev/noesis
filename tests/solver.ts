import { spawnSync } from "node:child_process";

// Z3 is optional for people using Noesis, so suites adapt when it is absent.
// Set NOESIS_REQUIRE_Z3=1 wherever a missing solver would hide skipped coverage.
export const solver = spawnSync("z3", ["-version"]).status === 0;
if (!solver && process.env.NOESIS_REQUIRE_Z3 === "1")
  throw Error("NOESIS_REQUIRE_Z3 is set but z3 did not start from PATH. Solver tests would be skipped.");
