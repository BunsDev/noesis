# Keeping secrets out of commits

Noesis stores source, evidence and decisions locally. A private repository still distributes committed data to every authorized clone. Use invented examples and disposable databases for tests.

## Setup

Install Node 24.2 or later, Git and [Gitleaks 8.30.1](https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1). On macOS use `brew install gitleaks`. On Linux install the release for your architecture after checking its published checksum. Make sure your terminal and Git client can find both node and gitleaks.

Run `npm ci` from a trusted checkout. Its prepare script sets the local Git setting core.hooksPath to .githooks. Run `npm run hooks:install` explicitly if you already installed dependencies or use disabled lifecycle scripts. Verify with `git config --get core.hooksPath` and `npm run secrets:check`. Each clone needs setup.

An existing hooks path or custom hook is preserved. The explicit installer reports a conflict in that case. Have the existing pre-commit hook run `.githooks/pre-commit` from the repository root and propagate any failure. For example, use the following in a shell hook before its final successful exit.

```sh
.githooks/pre-commit || exit 1
```

## What runs

The [hook](../.githooks/pre-commit) calls the [index checker](../scripts/check-secrets.ts). It inspects the complete staged snapshot, including unchanged tracked files and forced additions. Unstaged edits and untracked files do not supply scan content. A private temporary directory holds raw Git blobs for scanning and is removed on normal completion or handled failure. Symbolic links are scanned as stored text. No report or file is sent to a remote scanner.

The path guard rejects .noesis directories, environment files, local credential configuration, common private key paths and SQLite database files. Git ignore rules also reduce accidental staging. Gitleaks applies its default detection rules with the staged [.gitleaks.toml](../.gitleaks.toml). The only exceptions are eight known synthetic request digests, scoped to the generic API key rule in fixtures/legacy.json. The checker ignores inline allow comments and local ignore files. It prints the path, line and rule for a detection without printing the matching value. Unsupported index entries, an unreadable index, a missing scanner or a nonzero scanner result stop the commit.

Run `npm run test:hooks` to exercise actual commits in disposable SHA-1 and SHA-256 repositories. The Linux CI job independently runs both the index scan and hook tests. Local hooks can be bypassed, and pattern matching cannot detect every credential, encrypted file, binary payload or private report. The check does not inspect commit messages, earlier commits or untracked exports. Review the complete changes locally before pushing.

## If a commit is blocked

1. Use `git status --short` to identify staged paths. Remove an accidentally staged file with `git restore --staged -- PATH`. Keep the local copy private.
2. Replace sensitive values in tracked files with synthetic data or environment-variable references. Stage the corrected files and rerun `npm run secrets:check` before committing. Editing only the working copy leaves the old staged content in place.
3. For a suspected false positive, verify the value's origin. Prefer a clearer fixture. If an exception is necessary, scope it to an exact verified non-secret value, path and rule, and test that a different value still fails. Never add a real credential to an allowlist.
4. If a credential was shared, revoke or rotate it at its issuer immediately and notify the repository owner privately. Review affected commits, logs and artifacts without copying the credential into tickets. Removing the latest copy leaves previous commits intact. Coordinate any history cleanup separately.
