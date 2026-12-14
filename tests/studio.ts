import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
export async function studio(profile = "debug") {
  const dir = mkdtempSync(join(tmpdir(), "noesis-studio-"));
  const path = join(dir, "db.sqlite");
  const server = spawn(`target/${profile}/noesis`, ["studio", "--port", "0", "--db", path], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const origin = await new Promise<string>((resolve, reject) => {
    server.on("error", reject);
    server.on("exit", (code) => reject(Error(`Studio exited ${code}`)));
    server.stdout.once("data", (data) => resolve(data.toString().trim().split(" ").at(-1)));
  });
  return {
    origin,
    path,
    async close() {
      if (server.exitCode === null && server.signalCode === null) {
        const done = once(server, "exit");
        server.kill();
        await done;
      }
      rmSync(dir, { force: true, recursive: true });
    },
  };
}
