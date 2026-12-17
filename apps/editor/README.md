# Noesis Editor

A desktop editor for Noesis programs, evidence reports and decision records. Version 0.6.0. Open **Projects → Impossible count** to [review a portable artifact](../../docs/BUNDLE_EDITOR.md). The Noesis Review application uses a separate application identifier.

![The Noesis Editor window: files in the sidebar, a program in the editor, the decision preview below it and the decision path on the right](../../docs/images/editor/window.png)

You write a rule, supply a report, grant or withhold one assessment, and read the record that was kept. Every result on screen comes from the Noesis Rust core. The window only edits text and shows what the core returned.

Use **Projects** to build a repeatable test suite and check policies without recording decisions. The standalone editor remains available for grants, evidence forks and ledger work.

## Contents

- [Open it](#open-it)
- [Keep a regression](#keep-a-regression)
- [A first decision](#a-first-decision)
- [What it does](#what-it-does)
- [The window](#the-window)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [How it works](#how-it-works)
- [Where things are kept](#where-things-are-kept)
- [Security boundary](#security-boundary)
- [Project layout](#project-layout)
- [Checks](#checks)
- [Troubleshooting](#troubleshooting)
- [Limitations](#limitations)
- [Credits](#credits)

Design decisions, the host operation contract and the test strategy are in the [editor notes](../../docs/EDITOR.md). Changes are in the [changelog](CHANGELOG.md).

## Open it

You need:

- The workspace prerequisites from the [root README](../../README.md): Node 24, npm 11 and stable Rust.
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. On macOS that is the Xcode command line tools.
- The Tauri CLI:

  ```sh
  cargo install tauri-cli --version "^2" --locked
  ```

Then, from the repository root:

```sh
npm install
npm run editor
```

The first build compiles the desktop toolchain and takes a few minutes. Later starts take seconds. There is no frontend build step: the files in `ui/` are served as they are.

When the window opens, the terminal prints one line confirming the interface reached the host and naming the ledger in use:

```text
Noesis Editor  interface connected  ledger /Users/you/Library/Application Support/dev.opencoven.noesis.review/ledger.sqlite
```

## Keep a regression

Open **Projects** in the sidebar or quick actions. **Create project** starts with the current standalone draft source, including your edits. **Open example** loads a copy of [Decision lab](../../examples/decision-lab.noesis.json) with two programs, pinned baselines and named cases. **Back to drafts** returns to the standalone editor. Projects never read permission from a record or add decisions to history.

1. Start from the standalone patch example, create a project, select **Pin baseline** and **Add invariant**. Name it “Possible counts” and enter `passed <= total`. An invariant checks all passing reports. An assumption here would exclude the mistake from the search.
2. In the project source change `passed == total` to `passed >= total`. Automatic review finds wider acceptance and an invariant violation when Z3 is available. Expand **Inspect decision paths** to compare the guard, beliefs and checks.
3. Choose **Save as regression** on the violation, name the case, explicitly select **Expect failed** and choose **Save case**. The test reports a regression because the candidate passes impossible counts. Correct the comparison and watch both the case and the invariant pass.
4. Choose **Save project**, name the file and choose **Save file**. Return to **Library** and click the saved file. Repeat the edit. The suite detects the regression automatically. **Export report** saves a JSON review bound to the project. For intentional changes, **Accept intentional change** acknowledges a reviewed comparison. It does not alter test expectations.
5. Try **Reply continuity** in Decision lab. Change `hasReply and not withdrawn` to `hasReply or not withdrawn`. Inspect the violation for a withdrawn reply. The persisted case fails even if Z3 is unavailable.

Use **Run program**, **Run suite** or **Run case** for targeted checks. The explorer finds a case by name. Edit its evidence and choose explicit outcomes, eligibility or Boolean maps of beliefs and checks. If renamed checks break several cases, correct them one at a time in the explorer. Save case validates each repair against the current program. Save project validates the whole file. **Discover** can generate new examples and search for the smallest edit to a selected case that lets it pass. A valid alternative may have no proof of minimality. See the [project schema](../../docs/PROJECT_FORMAT.md) and [solver semantics](../../docs/COUNTERFACTUALS.md).

### Compare complete project revisions

Choose **Projects → Compare examples**. Both programs pass the current review. In **History**, compare them with Decision lab to see what the current rules omit. The patch rule now trusts the counts and drops a regression. The reply rule loses an invariant and changes an expected failure to a pass.

1. In **Patch review**, inspect the earlier violation. **Inspect decision paths** shows both executions on the same evidence. **Domain** tells you whether each policy admits that evidence. The earlier report still matters even when a new assumption excludes it.
2. Choose **Save as regression**, give the case a new name, select **Expect failed** and choose **Save case**. Observe that the current project now fails too.
3. Choose **Restore program → Confirm** to restore the previous source, policy, pinned baseline and original cases in this draft. Newly named cases survive. If the earlier inputs differ, repair any incompatible cases before saving.
4. Repeat for **Reply continuity**. Once both repairs pass, choose **Export history** and **Save project**. Keep both input files with the report for reproduction. Close and reopen the candidate, then choose **History → Use Decision lab** to repeat the comparison.

For your own snapshots, open or import the candidate first. Choose **History → From library** to select a saved earlier project or **Import earlier** to select a portable JSON file. The earlier snapshot stays fixed as you edit. Use **Change snapshot** to clear it or load a new copy after external edits. **Review** checks the current project alone. While a comparison is active, the top badge shows the historical result.

If the current project passes and historical differences require a decision, inspect all programs before selecting **Acknowledge changes → Confirm**. This applies only to the exact pair. Edits invalidate it. Export the review to retain the decision. Resolve any current baseline review separately in **Review**. Historical acknowledgement cannot clear failures, missing obligations that cannot be replayed or incomplete analysis.

### Save, share and recover

The desktop library lists ordinary `.noesis.json` files in `~/Noesis Projects`, or the folder named by `NOESIS_PROJECTS`. Use **Save project** or Command/Ctrl+S. External edits, deleted files and name collisions stop an overwrite. Use **Save as** to preserve local work under another name or **Reload** to reopen the file. Previous unsaved edits stay available in **Library**. **Import JSON** copies a file into a new draft. **Export JSON** and **Export report** write to Downloads or `NOESIS_EXPORTS`. A standalone analysis witness can also start a project via **Save as regression**.

The browser library lives in IndexedDB for one origin, including the port. Use **Export JSON** before changing origins or clearing site data. Each interface keeps a separate local recovery copy of unsaved project edits, including incomplete case forms. Choose **Recover** in the library to fork a new draft. Separate tabs can recover the same copy independently. Saving clears only that tab’s recovery copy. The original remains available until explicitly discarded. Recovery writes are asynchronous, so the most recent keystrokes may be lost on a sudden exit. Keep important versions in files. Drafts, project files and exports contain plaintext. Standalone workspaces, local grants and historical records are never migrated into projects automatically.

To build the optimized local macOS application, run `sh scripts/build-editor-macos.sh` from the repository root and launch the printed app path.

## A first decision

The editor opens on the shipped patch example: `patch.noe` is the program and `patch.json` is the report. The decision pane previews the result as you type. Nothing is recorded yet.

![A draft preview: three checks declared, the proposal is to assess, the grant is pending](../../docs/images/editor/draft.png)

1. **Read the preview.** The toolbar says **Eligible to assess**. The decision path on the right shows eligibility and the proposal resolved, with the host grant still pending.
2. **Allow one assessment.** Choose **Allow & run**, or press Cmd/Ctrl + Enter. The core compiles each check to WebAssembly, runs it, and writes an attempt and a receipt to the ledger.

   ![A saved decision: three of three checks passed](../../docs/images/editor/passed.png)

3. **Inspect it.** **Trace** shows the seven steps of the decision, the result of replaying the record, and its SHA-256 digests.

   ![The trace of a saved decision, with the decision path, the consistency check and five digests](../../docs/images/editor/trace.png)

4. **Change one fact.** Choose **Fork evidence**. The program is locked to the parent's. In `fork.json`, change `"passed": 12` to `11`, then allow the fork. **Changes** shows the fact, the belief and the check that moved.

   ![A failed fork compared with its parent: one fact, one belief and one check changed](../../docs/images/editor/fork-changes.png)

5. **Withhold a grant.** Open `patch.noe` again and choose **Record denial**. The same request is recorded with status `denied`, and no check runs.
6. **Review the ledger.** The second button in the title-bar switch opens run history.

   ![Run history listing a skipped, a denied, a failed and a passed decision](../../docs/images/editor/history.png)

The toolbar always names the draft: **Program** → **Evidence**. Opening a different program selects it and its same-named report. To pair a program with another report, such as `patch.noe` with `regression.json`, choose the report under **Evidence**. That choice stays while you move between the two files.

### Compare programs and replay a counterexample

1. Open `continuity.noe`. Choose **Analyze** in the toolbar or **Analyze draft program** in quick actions. Select **Pin baseline** and close the dialog with Escape.
2. Replace `hasReply and not withdrawn` with `hasReply or not withdrawn` in the draft. Open **Analyze** again. Expand **Baseline** or **Candidate** to inspect the exact source.
3. Select **Add invariant**, enter a unique name such as “Withdrawn replies never pass” and enter `not withdrawn` as the rule. Select **Run analysis**. The candidate accepts additional reports. Scroll to the violation for a withdrawn reply that the candidate accepts.
4. Select **Load candidate draft** on the violation. The editor opens a separate `witness.noe` and `witness.json` pair, choosing a numbered name if needed. The original files and ledger stay unchanged. Choose **Allow & run** only if you want to record the replay.

Analysis uses local Z3 on the host's PATH. If the solver is unavailable, analysis is unresolved and you can still preview and record decisions. The dialog analyzes the current draft program independently of the selected evidence. A pin and policy stay in memory until reload. Unpin and remove any old rules before changing to a different input schema. Assumptions restrict the reports considered during analysis. They have no effect on later assessments. Invariants describe what must hold on every passing candidate report. Both use input names and Boolean expressions.

To record the same three decisions as `noesis demo` in one step, open quick actions with Cmd/Ctrl + K and choose **Record the three demo decisions**.

## What it does

| Use | In the editor | CLI equivalent |
| --- | --- | --- |
| Check a program | The preview parses, type-checks and binds on every edit. A mistake is shown with its file, line and column, and the gutter marks the line. | `noesis check` |
| Preview a decision | Beliefs, the proposal condition and the rule planner's proposal, with nothing recorded | none |
| Grant one assessment | **Allow & run** | `noesis run --allow-assess` |
| Withhold the grant | **Record denial** | `noesis run` without `--allow-assess` |
| Fork evidence | **Fork evidence** on a saved decision. The fork needs its own grant. | `noesis fork` |
| Compare | **Changes** compares a fork with its parent, or the open decision with any other one that used the same program | `noesis compare` |
| Inspect | **Trace**: decision path, consistency check, digests, receipt JSON | `noesis show`, `noesis verify` |
| History | The 50 newest decisions, with search and status filters | `noesis history` |
| Verify a file | **Verify a record file** in run history replays an exported record | `noesis verify-file` |
| Export | The open record, the open file, or the whole workspace, as a file in your downloads folder | `noesis show --json` |
| Start a report | **New report from this program** in quick actions writes one zero value per declared input | none |
| Demo | **Record the three demo decisions** in quick actions | `noesis demo` |

A mistake in the draft blocks recording and says where it is:

![A program mistake: the status bar names the file and line, and the decision pane explains it](../../docs/images/editor/diagnostic.png)

Proposals come from the rule planner only. Use the CLI for optional local model proposals.

## The window

The frame follows the OpenCoven desktop shell used by Psyche Build. The sidebar sits directly on the canvas. The workspace is one raised card that holds the header, the panes and the status bar.

```text
┌───────────────────────────┬─────────────────────────────────────────────────────────┐
│ ● ● ●  [toggle]   [</>|↺] │ Decisions  patch.noe                                    │ title bar
├───────────────────────────┼──────────────────────────────────────────┬──────────────┤
│ [ + New file            ] │ PROGRAM [..] → EVIDENCE [..]   Deny | Allow & run       │ toolbar
│                           ├──────────────────────────────────────────┼──────────────┤
│ ▾ DECISIONS             8 │ patch.noe   patch.json   +               │ Draft preview│
│   ├─ patch.noe            │                                          │ 3 checks     │
│   ├─ patch.json           │   the program or report being edited     │ Proposal     │
│   ├─ regression.json      │                                          │ Host grant   │
│   └─ README.md            │ Ln 1, Col 1                  path · lines│ Wasm         │
│                           ├──────────────────────────────────────────┤              │
│   Import a file           │ Overview   Trace   Changes               │ Decision path│
│                           │                                          │ Environment  │
│                           │   the preview, or the saved decision     │ Fork evidence│
├───────────────────────────┼──────────────────────────────────────────┴──────────────┤
│ Settings               ⌘, │ ENGINE ● noesis/0.1 │ LEDGER … │ DECISIONS 4 │ STATE …  │ status bar
└───────────────────────────┴─────────────────────────────────────────────────────────┘
  sidebar, on the canvas      workspace, one raised card
```

| Area | What it holds |
| --- | --- |
| Title bar, left | The macOS window controls, the sidebar toggle, and the switch between the editor and run history |
| Title bar, right | The workspace name and a chip naming the open file. The empty part drags the window. |
| Sidebar | **New file**, the workspace's files as a tree with the open file marked, **Import a file**, and **Settings** |
| Toolbar | The program and report that make up the draft, whether the draft is eligible, and the two ways to decide the grant |
| Editor pane | Open files as tabs, the text, and a footer with the cursor position and any diagnostic |
| Decision pane | **Overview**, **Trace** and **Changes** for the draft preview or the open saved decision |
| Inspector | Status, checks, the decision path, the environment, and **Fork evidence** |
| Status bar | Engine connection, the ledger file, the number of decisions, and what the window is showing |

Collapse the sidebar with Cmd/Ctrl + B and the card takes the whole window. Drag the sidebar's right edge to resize it between 220 and 420 pixels.

![The sidebar collapsed: the workspace card fills the window](../../docs/images/editor/collapsed.png)

Quick actions hold everything that has no button of its own:

![The quick actions palette listing the editor's commands](../../docs/images/editor/quick-actions.png)

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Allow & run | Cmd/Ctrl + Enter |
| Record denial | Cmd/Ctrl + Shift + Enter |
| Quick actions | Cmd/Ctrl + K |
| Toggle the sidebar | Cmd/Ctrl + B |
| Settings | Cmd/Ctrl + , |
| Save the workspace now | Cmd/Ctrl + S |
| Editor | Alt + 1 |
| Run history | Alt + 2 |
| Indent | Tab |
| Shortcut list | ? |
| Close a dialog | Escape |

## How it works

### Architecture

The interface uses static files with no dependencies and no build step. It reaches the host through one application command. The host is a thin Tauri shell around a dispatcher, and the dispatcher calls the same `noesis-core` crate as the CLI and the workbench.

```mermaid
flowchart TB
  subgraph window["Window (system WebView)"]
    direction LR
    ui["ui/index.html · app.js · styles.css · analysis.js · analysis.css"]
    ws[("Workspace files<br/>localStorage")]
    ui <--> ws
  end
  subgraph host["Host process (Rust)"]
    direction LR
    cmd["lib.rs<br/>one command: noesis(op, input)"]
    eng["engine.rs<br/>dispatch"]
    core["noesis-core<br/>language · compiler · runtime · ledger"]
    cmd --> eng --> core
  end
  window -- "invoke('noesis', { op, input })<br/>returns JSON or a diagnostic" --> host
  host <--> db[("ledger.sqlite<br/>append-only")]
  host -- "export only" --> dl[/"Downloads folder"/]
```

### One decision

A preview and a recorded decision take the same path through the core. The difference is that a preview stops after planning and writes nothing.

```mermaid
sequenceDiagram
  actor You
  participant UI as Interface (app.js)
  participant Host as Host (engine.rs)
  participant Core as noesis-core
  participant Ledger as ledger.sqlite

  You->>UI: edit the program or the report
  UI->>Host: preview { source, evidence }
  Host->>Core: parse, bind, plan, propose
  Core-->>Host: plan, or a diagnostic with line and column
  Host-->>UI: preview (nothing recorded)
  You->>UI: Allow & run, or Record denial
  UI->>Host: run { source, evidence, granted, parent? }
  Host->>Core: run
  Core->>Ledger: begin the attempt
  Core->>Core: compile to Wasm, validate, execute (only when granted and eligible)
  Core->>Ledger: finish with the receipt
  Host->>Core: verify the record, compare with its parent
  Host-->>UI: { record, diff, validation }
  UI-->>You: Overview, Trace, Changes
```

### How a decision ends

The grant is the only thing the editor decides. The core decides everything else, in this order.

```mermaid
flowchart TD
  start(["Draft: program + report"]) --> guard{"Program condition true?"}
  guard -- no --> skipped["skipped<br/>The program condition is false."]
  guard -- yes --> grant{"Grant given for this attempt?"}
  grant -- "no: Record denial" --> denied["denied<br/>No check runs."]
  grant -- "yes: Allow & run" --> prepare{"Wasm module compiled<br/>and validated?"}
  prepare -- no --> blocked["blocked<br/>No fallback is used."]
  prepare -- yes --> exec{"Execution completed and<br/>matches the reference?"}
  exec -- no --> unknown["unknown<br/>No automatic retry."]
  exec -- yes --> checks{"Every check true?"}
  checks -- yes --> passed["passed"]
  checks -- no --> failed["failed"]
```

### Draft, saved decision, fork

The window is always in one of three modes. Editing a file that belongs to the draft returns to the draft preview.

```mermaid
stateDiagram-v2
  [*] --> Draft
  Draft --> NeedsFix: the program or report has a mistake
  NeedsFix --> Draft: fixed
  Draft --> Saved: Allow & run, or Record denial
  Saved --> Draft: edit a draft file, or Return to the draft
  Saved --> Fork: Fork evidence
  Fork --> Saved: decide the grant (Changes compares it with the parent)
  Fork --> Draft: Leave the fork
  Saved --> Saved: open another decision from run history
```

| Mode | Decision pane shows | Recording allowed |
| --- | --- | --- |
| Draft | The live preview of the selected program and report | Yes, when the preview has no diagnostic |
| Saved decision | The open record, verified when it was opened | A new decision from the current draft |
| Fork | The preview of the parent's program with your edited evidence | Yes. The parent's ID travels with the request. |

## Where things are kept

| What | Where | Notes |
| --- | --- | --- |
| Decisions | A SQLite ledger. By default `ledger.sqlite` in the application data directory, for example `~/Library/Application Support/dev.opencoven.noesis.review/` on macOS. | Plaintext and append-only. Same format as the CLI and the workbench. |
| Project files | `~/Noesis Projects` or `NOESIS_PROJECTS` | JSON files, up to 32 MiB each. The library shows files ending in `.noesis.json`. |
| Unsaved project drafts | IndexedDB | Separate recovery copies within the window data store. |
| Standalone files you edit | The window's local storage | Not written to disk until you export them. Up to 40 files. `fork.noe` and `fork.json` belong to the current fork and are rewritten by each new one. |
| Exports | Your downloads folder | An existing file is never replaced. A second export gets `-1`, `-2` and so on. |
| Settings | The window's local storage | Type size, sidebar width, sidebar open or collapsed |

To use another ledger, such as the one your CLI writes to, set `NOESIS_DB` before starting:

```sh
NOESIS_DB="$PWD/.noesis/ledger.sqlite" npm run editor
```

**About** in the status bar shows the ledger path in use. A first start seeds the workspace from `examples/`. **Settings → Restore the examples** adds them again.

## Security boundary

- **One command.** The interface can call `noesis(op, input)` and nothing else. The operations are `about`, `examples`, `check`, `preview`, `analyze`, project and discovery operations from the [host contract](../../docs/EDITOR.md#the-host-operation-contract), `run`, `history`, `open`, `compare`, `verify` and `export`. An unknown operation is refused.
- **One permission.** No Tauri plugin is installed. The `main-ui` capability grants `core:window:allow-start-dragging`, so the title bar the interface draws can move the window. The window has no shell, process, network or general filesystem access.
- **Scoped folders.** The host saves projects in the project library and writes exports to the downloads folder. JSON exports can be up to 128 MiB and other exports up to 8 MiB. The name must be a plain file name ending in `.json`, `.noe`, `.md` or `.txt`, so it cannot name another folder.
- **Bundle content only.** The content security policy allows scripts, styles, fonts and images from the application bundle only, with no inline scripts or styles. It forbids frames and form posts, and limits connections to Tauri's IPC.
- **Untrusted input.** Program text, reports and record files are parsed by the core. Everything the interface renders from them is escaped.
- **Sandboxed assessments.** Granted checks run as WebAssembly with no imports and a fuel limit, as they do under the CLI.

This is not an operating-system sandbox, and the editor is a single-user local tool. The ledger and the workspace are not encrypted.

## Project layout

| Path | Purpose |
| --- | --- |
| `ui/index.html` | The shell markup and the icon sprite |
| `ui/projects.js`, `ui/project-files.js`, `ui/projects.css` | Shared project workspace and portable persistence |
| `src-tauri/src/files.rs` | Native project listing, reading and saving |
| `ui/analysis.js`, `ui/analysis.css` | Program analysis dialog shared with the browser workbench |
| `ui/app.js` | State, rendering and event handling. No dependencies. |
| `ui/styles.css` | The Coven shell and the pane styles |
| `ui/assets/fonts/` | Inter, EB Garamond and JetBrains Mono, with their licenses |
| `src-tauri/src/engine.rs` | Every operation the interface can ask for, with its tests |
| `src-tauri/src/lib.rs` | The Tauri shell: opens the ledger and registers the one command |
| `src-tauri/examples/bridge.rs` | The same dispatcher over standard input and output, for the interface check |
| `src-tauri/capabilities/main-ui.json` | The window's single permission |
| `src-tauri/tauri.conf.json` | Window, content security policy and bundle settings |
| `src-tauri/tauri.macos.conf.json` | The macOS overlay title bar and window-control position |
| `tests/ui-check.mjs` | Drives the interface in headless Chromium against the real engine |

The editor is its own Cargo workspace with its own lockfile, so the root workspace stays free of the desktop WebView toolchain. It has no `package.json`: it uses the repository's Playwright and the installed Tauri CLI.

## Checks

```sh
npm run editor:test    # engine tests (cargo test)
npm run editor:check   # interface check (needs the Playwright browser from the root setup)
```

| Check | Covers |
| --- | --- |
| Engine tests | Every shipped example checks and previews, previews record nothing, diagnostics carry positions, grant, fork, denial, skipped decisions, verification of exported records, size limits, and that exports stay in their folder and never replace a file |
| Interface check | The journeys above through the real interface and engine, served under the window's content security policy: the shell's geometry, collapse and resize, the minimum window size, one record per press, a chosen pairing surviving tab changes, an unreadable ledger, files never replaced unasked, and that no page error is logged |

The interface check runs the page in Chromium with a stand-in for Tauri's IPC that forwards each call to the `bridge` example, which calls the same dispatcher as the desktop app:

```mermaid
flowchart TB
  pw["Playwright<br/>headless Chromium"] --> page["ui/ with a stand-in window.__TAURI__<br/>served under the window's content security policy"]
  page -- "POST /__invoke" --> srv["ui-check.mjs<br/>local server"]
  srv -- "one JSON line" --> bridge["bridge example"]
  bridge --> eng["engine.rs dispatch"]
  eng --> core["noesis-core"]
  core --> tmp[("scratch ledger")]
```

It does not exercise the native window or the system WebView. CI runs both checks on macOS.

To regenerate the screenshots in `docs/images/editor/`, give the check a folder:

```sh
EDITOR_SHOTS=/tmp/editor-shots npm run editor:check
```

## Troubleshooting

| Symptom | Cause and fix |
| --- | --- |
| `error: no such command: tauri` | Install the Tauri CLI: `cargo install tauri-cli --version "^2" --locked`. |
| The decision pane says **Host not connected** | The page was opened in a browser. Start it with `npm run editor`. |
| The status bar says **not connected** | The host did not answer. Read the terminal that started the editor for the error, usually a ledger that could not be opened. |
| **Could not complete this request. Consult history before retrying.** | A ledger error. Check that the ledger file is writable, then look at run history before recording again: the attempt may have been saved. |
| A decision made with the CLI is not in run history | The editor uses its own ledger unless `NOESIS_DB` is set. |
| Run history says it **could not be read**, and the status bar shows `unread` | The ledger did not answer, or a row failed its integrity check. Nothing is listed until it can be read. Check the ledger with `noesis history --db <path>`. |
| The draft says **Needs a fix** with no line number | The report is valid JSON but does not match the program's inputs. The message names the fact. |
| An exported file is missing | Exports go to the downloads folder. The notice after exporting shows the full path. |
| The window cannot be dragged | Drag the empty part of the title bar, to the right of the workspace name. |

## Limitations

- In-place edits outside the project directory. Import a copy or export JSON to move projects.
- Model proposals
- A light presentation
- Hiding the macOS window controls while the sidebar is collapsed, as Psyche Build does: here they stay, and the header starts past them
- The overlay title bar on Linux, which keeps its system title bar
- Windows support, which the core does not have
- Distribution signing, notarization and automatic updates. The optimized local macOS build is ad hoc signed.

## Credits

The interface started from the Atelier desktop skeleton and keeps its dependency-free approach. The window shell follows the OpenCoven desktop shell used by [Psyche Build](https://github.com/OpenCoven/psyche-build). Inter, EB Garamond and JetBrains Mono are bundled under the SIL Open Font License; each license is beside its font in `ui/assets/fonts/`.
