import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { type TestContext, test } from "node:test";

function setup(t: TestContext, format: string) {
  const cwd = mkdtempSync(join(tmpdir(), "noesis-hook-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const env = {
    ...process.env,
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_AUTHOR_NAME: "Hook test",
    GIT_AUTHOR_EMAIL: "test@example.invalid",
    GIT_COMMITTER_NAME: "Hook test",
    GIT_COMMITTER_EMAIL: "test@example.invalid",
  };
  const git = (...args: string[]) => {
    const r = spawnSync("git", args, { cwd, encoding: "utf8", env });
    assert.equal(r.status, 0, r.stderr);
    return r.stdout.trim();
  };
  git("init", "-q", `--object-format=${format}`);
  for (const path of [
    ".githooks/pre-commit",
    ".gitleaks.toml",
    "scripts/check-secrets.ts",
    "scripts/install-hooks.ts",
    "fixtures/legacy.json",
  ]) {
    mkdirSync(dirname(join(cwd, path)), { recursive: true });
    copyFileSync(path, join(cwd, path));
  }
  function install() {
    const r = spawnSync(process.execPath, ["scripts/install-hooks.ts", "--explicit"], {
      cwd,
      encoding: "utf8",
      env,
    });
    return r.status;
  }
  function commit(path = process.env.PATH) {
    return spawnSync("git", ["commit", "-q", "-m", "synthetic hook test"], {
      cwd,
      encoding: "utf8",
      env: { ...env, PATH: path },
    });
  }
  function write(name: string, value: string) {
    mkdirSync(dirname(join(cwd, name)), { recursive: true });
    writeFileSync(join(cwd, name), value);
  }
  return { cwd, git, install, commit, write };
}

for (const format of ["sha1", "sha256"]) {
  test(`pre-commit checks exactly the index on ${format} and redacts findings`, (t) => {
    const { git, install, commit, write } = setup(t, format);
    assert.equal(install(), 0);
    assert.equal(install(), 0);
    assert.equal(git("config", "--local", "core.hooksPath"), ".githooks");
    git("add", ".");
    git("commit", "-q", "-m", "valid synthetic fixtures");
    const head = git("rev-parse", "HEAD");
    const fake = randomBytes(32).toString("hex");
    write("fixtures/legacy.json", JSON.stringify({ key: fake }, null, 2));
    git("add", "fixtures/legacy.json");
    write("fixtures/legacy.json", "{}");
    const blocked = commit();
    assert.notEqual(blocked.status, 0);
    assert.match(blocked.stderr, /generic-api-key/);
    assert.ok(!blocked.stderr.includes(fake) && !blocked.stdout.includes(fake));
    assert.equal(git("rev-parse", "HEAD"), head);
    git("add", "fixtures/legacy.json");
    write("fixtures/legacy.json", JSON.stringify({ key: fake }));
    git("commit", "-q", "-m", "only safe changes staged");
    assert.notEqual(git("rev-parse", "HEAD"), head);
    const odd = "two words\nand a newline.txt";
    write(odd, `api_key = "${fake}" # gitleaks:allow`);
    git("add", odd);
    const finding = commit();
    assert.notEqual(finding.status, 0);
    assert.match(finding.stderr, /generic-api-key/);
    assert.ok(!finding.stderr.includes(fake));
  });
}
test("private paths are rejected even after a forced add", (t) => {
  const { write, git, install, commit } = setup(t, "sha256");
  assert.equal(install(), 0);
  git("add", ".");
  for (const name of [
    ".env.local",
    "nested/.noesis/history",
    "local.db-wal",
    "keys/client.pem",
    "test.sqlite3",
  ]) {
    write(name, "synthetic");
    git("add", "-f", name);
    const r = commit();
    assert.notEqual(r.status, 0);
    assert.match(r.stderr, /private files/);
    git("rm", "--cached", name);
  }
});
test("a missing scanner fails closed", (t) => {
  const { git, install, cwd, commit } = setup(t, "sha256");
  assert.equal(install(), 0);
  git("add", ".");
  const bin = join(cwd, "bin");
  mkdirSync(bin);
  symlinkSync(process.execPath, join(bin, "node"));
  const gitPath = spawnSync("sh", ["-c", "command -v git"], { encoding: "utf8" }).stdout.trim();
  symlinkSync(gitPath, join(bin, "git"));
  const r = commit(bin);
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /Gitleaks could not complete/);
});
test("hook installation preserves other hook setups", (t) => {
  const { write, git, install } = setup(t, "sha1");
  write(".git/hooks/pre-commit", "#!/bin/sh\nexit 0\n");
  assert.equal(install(), 1);
  git("config", "core.hooksPath", "custom");
  assert.equal(install(), 1);
  assert.equal(git("config", "core.hooksPath"), "custom");
});
