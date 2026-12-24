# Does this change honor my policy?

A sender can accurately report a pass after removing two safeguards from the start of their history. Keep a copy of the policy you approved separately. Noesis 0.6 compares the received candidate directly with that copy and explains the difference between the two starting points.

## Try it in Projects

1. Choose **Open example** to load [Decision lab](../examples/decision-lab.noesis.json). Inspect its two programs and four cases. Choose **Pin reference**, give it a local name, enter a reason and inspect the snapshot and digest. Choose **Accept reference**. Do this only for requirements you want to protect.
2. Return to **Library**. Choose **Open bundle** and select [the sender's comparison](../examples/references/sender.noesis-bundle.json). **Verify locally** reproduces the sender's pass with Z3. Choose **Choose reference**, select your revision and choose **Verify against reference**.
3. The sender started with [B](../examples/references/B.noesis.json). [C](../examples/references/C.noesis.json) only changes its description. Both lack the earlier rejection cases. The patch rule permits two passes out of one test, then excludes the count by assumption. The reply rule accepts a withdrawn reply and drops the earlier invariant. Read the original assertions, actual values and line numbers. Expand the starting point comparison and the source for each program. Use **Export reference review** to keep the result.
4. Choose **Repair against reference**. In History, save the earlier invariant witness as a regression with a new name and **Expect failed**. Watch the current suite fail. Choose **Restore program** and confirm. Restore replaces source, policy, baseline and prior cases while preserving new case names. Repeat for Reply continuity. Save the six-case project and export a bundle. Reopen the bundle after restart and verify it against your original reference.
5. **Library → My references** shows each decision, reason, revision, digest and prior revision. Export a reference as an ordinary project. On another machine, use **Import JSON**, compare its digest with the independently obtained value and explicitly accept it. Reusing a name offers **Replace reference**. The prior revision stays available. A concurrent replacement requires a fresh inspection.

## Terminal walkthrough

Build with `npm run build` and install local Z3. Run from the repository root with a fresh private directory. The digest below belongs to the exact example in this checkout. For real decisions, compare with a digest obtained from the reviewer independently of the sender.

```sh
export NOESIS_REFERENCE_HOME="$(mktemp -d)"
tool=target/release/noesis
a=examples/decision-lab.noesis.json
b=examples/references/sender.noesis-bundle.json
hash=0ff86e15a7959c9feac1c715a70c9b4d178f3a0247161dbc2e500dff678d094a
"$tool" reference inspect "$a"
"$tool" reference accept "$a" Release "$hash" 0 "Original count and reply policy"
"$tool" reference list
"$tool" bundle verify "$b" --json
"$tool" reference verify @1 "$hash" "$b" --json > "$NOESIS_REFERENCE_HOME/review.json"
test "$?" = 1
"$tool" reference export 1 "$hash" > "$NOESIS_REFERENCE_HOME/approved.json"
"$tool" reference verify "$NOESIS_REFERENCE_HOME/approved.json" "$hash" "$b"
```

Both reference checks deliberately return 1. Use the actual revision ID returned by accept outside a fresh directory. Replacement takes the latest decision ID for that name in place of zero and requires the new digest and reason. Use a separate output path to avoid truncating an input. For [witness capture and repair](HISTORY.md), extract the bundle's candidate, use the exported reference as the earlier project and use the local comparison hash. A report alone contains insufficient information to repeat a review.

## Automation

The typed SDK and Studio POST endpoints share the same operation names. Use the [local HTTP contract](INTERFACES.md) with the session header and origin. The native editor dispatches through the same Rust operations. The browser uses the Studio host's reference directory. Its draft library remains scoped to the browser origin.

| Operation | Request | Result |
| --- | --- | --- |
| referenceInspect | HTTP receives `{text}`. The SDK takes the original project text directly. | Validated project and projectHash |
| referenceAccept | project, expected digest, name, prior decision ID and reason | id, name, hash, prior, reason |
| referenceList | Empty object or no SDK arguments | All decisions newest first with UTC creation times |
| referenceExport | id, expected digest | Complete project checked against the stored identity |
| referenceVerify | reference project, expected digest, bundle text or object, optional acknowledgement | Sender result, starting point comparison and local candidate comparison |

```js
import { readFileSync } from "node:fs"
import { referenceInspect, referenceVerify } from "noesis-local"
const { project } = referenceInspect(readFileSync("approved.json", "utf8"))
const result = referenceVerify({
  reference: project,
  expected: process.env.REVIEWER_DIGEST,
  bundle: readFileSync("candidate.noesis-bundle.json", "utf8")
})
console.log(result.sender.status, result.sender.policy, result.baseline?.status, result.local.status)
if (result.status !== "passed") process.exitCode = 1
```

Check the top-level status. Exit 0 means the sender's claims reproduced and the candidate passed your reference, including any explicit reviewer decision. A sender can accurately report a different policy verdict. Inspect both fields if your process also requires the sender's policy to pass. A missing sender baseline is shown as null. An identical baseline needs no additional comparison. A differing baseline can fail while the candidate repairs the problem. Incompatibility or unresolved analysis prevents a successful review.

Exit 1 means failed obligations, 2 means pending review or empty evidence, 3 means unresolved, 4 means incompatible and 5 means inconsistent. Invalid requests including stale acknowledgements and unsupported formats return a nonzero diagnostic. An eligible change exposes reviewHash. Inspect it and use `--acknowledge HASH` or the SDK acknowledgement field only for a deliberate change. This digest binds the local reference, pair, exact artifact, engine, solver version and analysis configuration. An author's historical acknowledgement cannot serve as the reviewer's decision. A changed input requires another review. Review decisions are carried by the exported report and never silently applied to later reviews.

## Trust and recovery

The default store is `~/.noesis/references/references.sqlite3`. Set NOESIS_REFERENCE_HOME to an absolute private directory to isolate a profile. Keep it on a local filesystem. Each acceptance appends a decision in a synchronous SQLite transaction, verifies the snapshot and checks the prior decision under the write lock. If interrupted, reopen and inspect the list before retrying. An existing decision with the same name and a newer ID prevents accidental overwrite. Export important snapshots for backup. Store contents include original facts and source in plaintext. The store file is created readable only by its owner, even in an existing directory.

A name or reason is 1–256 bytes of printable text without leading or trailing spaces. Control, zero-width, direction and line separator characters are refused, so two names cannot look the same and a reason cannot rearrange the line it is shown on. The terminal output of every reference command escapes such characters wherever they come from, including project files and a store edited by another program. The JSON output stays equivalent.

Identity uses the [project JSON digest](PROJECT_FORMAT.md). A local name or ID can differ across machines. A matching hash says which snapshot was selected. It cannot establish authorship, truthful inputs, complete history, trusted time or protection against someone who replaces the entire local store. Keep a separately protected digest for consequential reviews. The local reviewer chooses the policy and judges its adequacy. A pin itself makes no claim that the policy passed verification. Verification never grants an assessment or records a ledger receipt.

The [bundle and project limits](BUNDLES.md) apply. A reference file is limited to 32 MiB. Each individual project holds up to 32 programs and 10,000 cases. Large reports can expand substantially in memory. The desktop export limit is 128 MiB. Always review evidence for private content before sharing.
