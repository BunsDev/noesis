import { execFileSync, spawnSync } from "node:child_process";
import { closeSync, mkdirSync, mkdtempSync, openSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

// Inspect the whole index, including forced additions and partially staged files.
// Materialize raw blobs without checkout filters or following symbolic links.
const privatePath =
  /(?:^|\/)(?:\.noesis(?:\/|$)|\.env(?:$|\.)|\.npmrc$|\.netrc$|id_(?:rsa|dsa|ecdsa|ed25519)$|[^/]*\.(?:key|pem|p12|pfx|db|sqlite\d*)(?:$|[-.]))/i;

function scan(dir: string) {
  const index = execFileSync("git", ["ls-files", "--stage", "-z"], { maxBuffer: 32 * 1024 * 1024 });
  if (!index.equals(Buffer.from(index.toString()))) throw Error("Invalid index path encoding");
  const files = join(dir, "index");
  mkdirSync(files);
  for (const entry of index.toString().split("\0")) {
    if (!entry) continue;
    const match = /^(100644|100755|120000) ([0-9a-f]+) 0\t(.+)$/s.exec(entry);
    if (!match) throw Error("Unsupported or unmerged index entry");
    const [, , hash, name] = match;
    if (privatePath.test(name)) {
      console.error("Commit blocked. Remove private files from the index:", JSON.stringify(name));
      return 1;
    }
    const path = join(files, name);
    mkdirSync(dirname(path), { recursive: true });
    const file = openSync(path, "wx", 0o600);
    try {
      execFileSync("git", ["cat-file", "blob", hash], { stdio: ["ignore", file, "pipe"] });
    } finally {
      closeSync(file);
    }
  }
  // Use only the staged configuration, never a local ignore file or inline allow comments.
  writeFileSync(join(dir, "empty.ignore"), "");
  const result = spawnSync(
    "gitleaks",
    [
      "dir",
      "index",
      "--config",
      "index/.gitleaks.toml",
      "--gitleaks-ignore-path",
      "empty.ignore",
      "--ignore-gitleaks-allow",
      "--no-banner",
      "--redact=100",
      "--exit-code",
      "42",
      "--report-format",
      "json",
      "--report-path",
      "-",
    ],
    { cwd: dir, encoding: "utf8" },
  );
  if (result.status === 0) return 0;
  if (result.status !== 42) {
    console.error(
      "Commit blocked. Gitleaks could not complete. Install Gitleaks 8.30.1 and check PATH. See docs/SECRETS.md.",
    );
    return 1;
  }
  console.error("Commit blocked. Potential secrets in the Git index:");
  // Never forward raw scanner output, source lines, or matching values.
  for (const finding of JSON.parse(result.stdout)) {
    console.error(
      JSON.stringify(String(finding.File).replace(/^index\//, "")),
      "line",
      finding.StartLine,
      finding.RuleID,
    );
  }
  console.error("Remove the sensitive data, stage the corrections and run npm run secrets:check.");
  return 1;
}
let scratch: string | undefined;
try {
  scratch = mkdtempSync(join(tmpdir(), "noesis-scan-"));
  process.exitCode = scan(scratch);
} catch {
  console.error("Commit blocked. Could not inspect the complete Git index. See docs/SECRETS.md.");
  process.exitCode = 1;
} finally {
  if (scratch) rmSync(scratch, { recursive: true, force: true });
}
