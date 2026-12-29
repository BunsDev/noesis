# Editor notes

Engineering notes for Noesis Review, the desktop application in `apps/editor`: what it is for, how it is built, why it is built that way, and what is known to be missing. For using the editor, read its [README](../apps/editor/README.md).

![The Noesis Review window](images/editor/window.png)

## Purpose and scope

The editor is the third way to reach the Noesis core, after the CLI and the browser workbench. It exists to try the language and its use cases in a native window: write a program, supply a report, decide one grant, and read the record.

Version 0.6.0 compares complete project snapshots as well as pinned program sources. Every decision, diagnostic, digest and comparison on screen is produced by `noesis-core`, the same crate the CLI and the workbench use, so a record made in the editor verifies under `noesis verify-file` and the other way round.

| In scope for 0.6.0 | Out of scope for 0.6.0 |
| --- | --- |
| Check, preview, grant, denial, fork, compare, history, verify, export | Model proposals |
| Scoped project files and standalone examples | In-place saves to arbitrary filesystem paths |
| One dark presentation, macOS first | Distribution signing, notarization, auto-update |
| A boundary with one command and one permission | Windows |

## Where it came from

Two sources shaped it.

- **The Atelier desktop skeleton** supplied the starting point: a Tauri 2 shell with no commands and no plugins, and a static, dependency-free interface with a JavaScript runner and a training lab. The runner and the lab were removed. The no-bundler approach, the command palette and the local workspace were kept.
- **The OpenCoven desktop shell used by Psyche Build** supplied the window frame. The editor's markup and stylesheet were rebuilt to its structure and tokens, read from `OpenCoven/psyche-build` at commit `550e552`.

## Architecture

```mermaid
flowchart TB
  subgraph surfaces["Three surfaces, one core"]
    cli["CLI<br/>crates/cli"]
    wb["Workbench<br/>apps/workbench over loopback HTTP"]
    ed["Editor<br/>apps/editor over Tauri IPC"]
  end
  core["noesis-core<br/>language · compiler · runtime · ledger"]
  cli --> core
  wb --> core
  ed --> core
  core --> fmt[("Ledger format<br/>attempts and receipts, append-only")]
```

Inside the editor there are three layers:

| Layer | Files | Responsibility |
| --- | --- | --- |
| Interface | `ui/index.html`, `ui/app.js`, `ui/styles.css`, `ui/analysis.js`, `ui/analysis.css`, `ui/projects.js`, `ui/project-files.js`, `ui/projects.css` | Edit text, hold the workspace, ask the host, render the answer. Decides nothing except the grant. |
| Shell | `src-tauri/src/lib.rs`, `tauri*.conf.json`, `capabilities/main-ui.json` | Open the window and the ledger, register one command, pass calls to the engine. |
| Engine | `src-tauri/src/engine.rs` | Map each operation to `noesis-core`, shape the result, guard exports. No Tauri types. |

The engine has no dependency on Tauri. That is what lets the same dispatcher run under `cargo test`, inside the desktop app, and behind the `bridge` example used by the interface check.

## Design decisions

### One command, not one per operation

The interface calls `invoke('noesis', { op, input })`. The host dispatches on `op`.

- **Why:** the boundary is one line in `generate_handler!` and one `match`. The list of things the window can ask for is readable in one place, and an unknown operation is refused by the default arm.
- **Cost:** no per-operation permission in Tauri's capability system. That is acceptable while every operation is safe for the one window that exists.

### Its own Cargo workspace

`apps/editor/src-tauri/Cargo.toml` carries an empty `[workspace]` table and depends on `noesis-core` by path.

- **Why:** the root workspace, its lockfile and its CI stay free of the WebView toolchain. `cargo build` at the root does not compile Tauri, and the Linux CI job needs no GTK packages.
- **Cost:** a second lockfile and a second `target` directory. The editor's checks are separate commands (`npm run editor:test`, `npm run editor:check`).

### No bundler and no package.json

`ui/` is served as it is. `withGlobalTauri` exposes `window.__TAURI__`, so the interface needs no npm import to reach the host.

- **Why:** nothing to build, nothing to install, and the root npm workspace and lockfile do not change. The browser workbench also imports the dependency-free analysis dialog and its stylesheet.
- **Cost:** one long `app.js` with hand-written rendering. That is reasonable at this size and would not be at three times it.

### No plugins and one permission

The capability grants `core:window:allow-start-dragging` and nothing else. No filesystem, dialog, shell, opener or clipboard plugin is installed.

- **Why:** the window should not be able to do what the product does not need. File import uses the WebView's own file input. File export is an engine operation with its own rules.
- **Why the one permission:** the macOS title bar is an overlay, so the interface draws the bar and must be allowed to start a window drag from it.

### Exports go through the engine

`export` writes one text file into the downloads folder.

- The name must have a non-empty stem of ASCII letters, digits, `.`, `_` and `-`, not start with a dot, be at most 80 characters, and end in `.json`, `.noe`, `.md` or `.txt`. A path separator is not in the allowed set, so the name cannot leave the folder.
- The file is opened with `create_new`, so an existing file is never replaced. A taken name gets a `-1` to `-99` suffix.
- Text exports are limited to 8 MiB and JSON exports to 128 MiB.
- A file that cannot be written whole is removed, not left cut short.

**Why not a save dialog:** it needs the dialog and filesystem plugins and a scope for wherever the user points. A fixed folder needs neither.

### The standalone workspace lives in local storage

Files are kept under the key `noesis.editor.workspace.v1`, at most 40 files, with settings alongside.

- **Why:** it came with the skeleton, it needs no permission, and it is enough for trying the language.
- **Cost:** files are not on disk until exported, and they belong to this application's WebView data. This is the first thing to replace when the editor grows up.

### Decision projects

The [project workflow](../apps/editor/README.md#keep-a-regression) uses the same static `ui/projects.js`, `ui/project-files.js` and `ui/projects.css` in both apps. The desktop host owns the scoped file library. The browser implements revision-checked saves in an IndexedDB transaction and uses downloads and file imports for portable copies. Each interface stores unsaved projects in a separate IndexedDB store. Recovery opens a new draft with its own storage identifier, preserving the original copy until explicit discard. A successful explicit save clears only that new draft. The Noesis Review identifier is `dev.opencoven.noesis.review`. Earlier ledgers and standalone drafts stay in their existing applications. Project files follow the shared library convention. The standalone workspace and decision ledger stay separate.

A source, policy, baseline or suite change clears displayed results and advances a revision before scheduling tests and full review. An open case form shows an untested state. Separate queues for tests, review and discovery suppress superseded work. Browser requests use abort signals. A native task already dispatched can finish, but only its current revision may update the screen. Results are paged in groups of 20, placing failed or changed cases first. Reports and captured origins come from the Rust engine.

### Portable verification

The shared [reviewer](BUNDLE_EDITOR.md) opens a frozen artifact. The desktop can read regular bundle files in the selected project library and export fresh copies. The browser uses local file import and downloads. Editing explicitly copies snapshots into the project workspace. A review never grants an assessment.

### Historical review

The History tab keeps an earlier project in memory beside the draft, separate from each program's pinned baseline. The candidate alone can pass even while the earlier cases or properties fail. The global badge therefore tracks historical status until the snapshot is cleared. The comparison view shows the current review separately. New edits clear results and acknowledgements immediately. The History tab defers a separate current-only analysis until the reviewer opens Review. Comparisons run in a separate queue, with cancellation and sequence checks for stale replies. Editing the capture form while its request runs discards that response without blocking the rest of the workspace. The shared `ui/projects.history.js` renders the Rust report and pages replay changes ten at a time.

Authoring never writes back to the earlier snapshot. Restoring one program replaces its source, policy, pinned baseline and original cases in the draft after confirmation. Cases with names absent from the earlier program stay in the draft. The core validates their compatibility during review and again before file save. The recovery copy includes the comparison input, while a saved candidate file contains only the project. Acknowledgement lasts for one live comparison and can be retained in an exported report. On reopening a candidate file, select the earlier snapshot again.

Drafts, recovery copies and the ledger carry over from earlier editor versions. Saved project files use the shared project directory. Choose **Save as** for a separate copy.

### The editor's ledger is its own

By default the ledger is `ledger.sqlite` in the application data directory. `NOESIS_DB` overrides it.

- **Why:** the CLI default is relative to the working directory (`.noesis/ledger.sqlite`), which means nothing for an application launched from a dock. A fixed per-user location is predictable.
- **Sharing:** set `NOESIS_DB` to the CLI's ledger to see the same history in both.

### The preview asks the core every time

Each edit schedules a `preview` 180 ms later. A sequence number discards a reply that arrives after a newer request.

- **Why:** the interface has no parser of its own, so it cannot drift from the language. Diagnostics come from the core with their line and column.
- **Before recording:** `record()` runs a fresh preview first, so the decision is never made from a stale one.

### Opening a file re-pairs the draft only when it changes it

Opening a program that is not yet the draft's program selects it and its same-named report. Opening a report that is not yet the evidence selects it and its same-named program. Returning to a file that is already in the draft changes nothing, and following a diagnostic never changes the draft.

- **Why:** the first version re-paired on every open, so a pairing chosen in the toolbar (`patch.noe` with `regression.json`) was silently undone by clicking back to the program's tab, and the next grant recorded a different decision from the one on screen.

### Compare acceptance from a draft

The [analysis journey](../apps/editor/README.md#compare-programs-and-replay-a-counterexample) uses a modal dialog. Its baseline and policy survive closing the dialog within one session. Changing the policy or pin clears the result and invalidates pending replies. Closing the dialog releases the draft for editing. The next analysis reads the newly selected program. Global recording shortcuts stay disabled inside the modal.

The host handles `analyze` separately from recording. The interface displays synthetic reports with the concrete guard, belief and check values returned by the core. Highlighted trace rows have changed truth values or appear on one side only. A witness opens as a separate draft using the same collision checks as opening a saved record. Loading clears the active fork link and carries no grant.

### One press, one record

`record()` reads the draft once, marks the window busy before its first await, previews that same draft, and sends that same draft. A repeated key event is ignored.

- **Why:** the ledger is append-only, so a duplicate cannot be undone. Two clicks in one moment, or a held shortcut, must not record twice, and what is sent must be what was previewed.

### A ledger that cannot be read is not an empty ledger

When `history` fails, run history says so, the status bar shows `unread` instead of a count, and nothing is listed.

- **Why:** one row failing its integrity check fails the whole listing, and a shared ledger can be busy. Showing "No decisions recorded yet" for either would be false.

### Files are never replaced without being asked

- **Open in editor** reuses its `run-<id>` pair only while the pair still holds that record's text. Otherwise it takes the next free name.
- **Restore the examples** names the edited files it would replace and asks first.
- `fork.noe` and `fork.json` are the fork's own scratch files. Each fork rewrites them, and they cannot be created or imported by hand, so an import cannot change what a locked fork appears to contain.

### A fork keeps the parent's program in state

Forking stores the parent's ID and source in `state.fork`, writes the source to a read-only `fork.noe`, and the parent's evidence to an editable `fork.json`.

- **Why:** the core refuses a fork whose program differs from its parent's. Keeping the source in state means editing or deleting `fork.noe` cannot change what is sent.

### Syntax colouring is cosmetic

The editor is a transparent `<textarea>` over a highlighted copy of its text. A small regular expression colours keywords, strings, numbers and comments.

- **Why:** it is enough for programs of this size and needs no dependency.
- **Limit:** the colouring is not a parser. A mistake is always reported by the core, never by the colours.

## The host operation contract

Every call is `noesis(op, input)`. A success is JSON. A failure is a diagnostic: `{ message, phase, line?, column? }`.

| Operation | Input | Result |
| --- | --- | --- |
| `projectFiles` | `{}` | `{directory, files}` |
| `projectOpen` | `{file}` | `{file, revision, project}` |
| `projectSave` | `{file, project, revision?}` | `{file, revision}` with create-only semantics if the revision is omitted |
| `historyExample` | `{}` | Earlier and weakened Decision lab snapshots |
| `historicalReview` | `{previous, project, acknowledgement?}` | Historical report including the independent current status |
| `historicalCapture` | `{previous, project, comparisonHash, program, name, evidence, expect}` | Candidate with the explicitly expected historical case |
| `projectExample` | none | Independent copy of Decision lab |
| `projectValidate`, `projectTest`, `projectReview`, `projectCapture`, `projectAccept` | [Project requests](PROJECT_FORMAT.md) | The corresponding core result |
| `generate`, `explain` | [Discovery requests](COUNTERFACTUALS.md) | Generated reports or counterfactual result |
| `about` | none | `{ version, engine, ledger, exports }` |
| `examples` | none | `{ files: { name: text } }` for the seven shipped files |
| `check` | `{ source }` | `{ familiar, intent, title, inputs, beliefs, checks, imports, moduleBytes, moduleHash, template }` |
| `preview` | `{ source, evidence }` | The plan snapshot with `proposal`. Records nothing. |
| `analyze` | `{ source, baseline?, policy? }` | Domain status, candidate reachability, optional acceptance comparison, invariant results and replayed witnesses |
| `run` | `{ source, evidence, granted, parent?, id? }` | `{ record, diff, validation }` |
| `history` | none | The 50 newest rows: `{ id, parent, title, familiar, revision, status, createdAt }` |
| `open` | `{ id }` | `{ record, diff, validation }` |
| `compare` | `{ a, b }` | `{ facts, beliefs, revision, status, grant, planner, proposal, checks }` |
| `verify` | `{ record }` as text or an object | `{ verified, status, id }`, or `{ verified: false, error }` |
| `export` | `{ name, contents }` | `{ path }` |

Notes:

- `evidence` is the text of the report file, at most 64 KiB. Sending text rather than a parsed object is what lets a JSON mistake come back with its line and column.
- `record` for `verify` is the text of a record file, at most 1 MiB.
- `contents` for `export` must be text. A missing or structured value is refused and writes nothing.
- `granted` must be a boolean. The engine refuses a `run` without it, so a grant can never be implied.
- `validation` in a bundle never fails the call. An inconsistent record is returned with `verified: false` and the reason, so it can still be shown.

### Diagnostic phases

| Phase | Raised by | Meaning | The interface points at |
| --- | --- | --- | --- |
| `source` | core | The program does not parse or type-check | The program, at its line and column |
| `json` | engine | The report or a record file is not valid JSON | The report, at its line and column |
| `binding`, `validation` | core | The report does not match the program's inputs, or breaks a limit | The report as a whole |
| `storage` | core | The ledger could not be read or written | Nothing. The detail is withheld and the message says to consult history. |
| `lookup` | engine | No saved decision has that ID | Nothing |
| `export` | engine | The file could not be written | Nothing |
| `editor` | engine and interface | An unknown operation, or a draft with no program or report | Nothing |
| `shell` | interface | The host is not connected | Nothing |

## The shell

The frame follows Psyche Build's Coven shell. The mapping:

| Psyche Build | Noesis Review |
| --- | --- |
| Overlay title bar, hidden title, window controls at 14, 25 | The same, in `tauri.macos.conf.json` |
| 42 px title bar, 4 px rim, 12 px card radius | The same tokens in `ui/styles.css` |
| Sidebar on the canvas, workspace as one inset card | The same grid: `.titlebar` and `.workbench` use `display: contents` so their children share one grid with the footer |
| Title-bar switch: Sessions and Files | Editor and Run history |
| Workspace header: project and branch chip | Workspace name and a chip naming the open file |
| **New Session** | **New file** |
| Session tree with trunk, branches and an accent reach | The file tree, with the reach drawn to the open file |
| Settings row level with the status bar | The same |
| Status bar: connection, performance, output | Engine, ledger, decisions, state |
| Panes tile the card with shared hairlines | The editor, the decision pane and the inspector |
| Coven dark ramp, ivory ink, lavender accent | The same values |
| Inter, EB Garamond, JetBrains Mono | The same files, bundled under the SIL Open Font License |

Differences, each on purpose:

- **Window controls while collapsed.** Psyche Build hides them with AppKit calls. The editor keeps them and starts the header past them, which needs no native code.
- **Vibrancy and transparency.** Psyche Build enables the macOS private API for a translucent window. The Coven theme paints solid surfaces, so the editor leaves it out.
- **One presentation.** The skeleton's light theme was removed, as Psyche Build ships one dark presentation.

## Testing

```mermaid
flowchart TB
  t1["Engine tests<br/>cargo test"] --> d["Engine::dispatch"]
  pw["Interface check<br/>Chromium, stand-in IPC"] --> br["bridge example"] --> d
  wv["Desktop app<br/>system WebView, Tauri IPC"] --> cmd["noesis command"] --> d
  d --> core["noesis-core"]
```

| Layer | Tool | What it proves |
| --- | --- | --- |
| Engine | `cargo test` in `src-tauri` | Each operation's result and refusals, against an in-memory ledger and a temporary export folder |
| Interface with engine | `tests/ui-check.mjs` | The journeys a person takes, through the real interface and the real dispatcher, plus the shell's geometry |
| Native window | A person | Rendering in the system WebView, window dragging, full screen |

The interface check replaces only the transport. `window.__TAURI__.core.invoke` is a function that posts to the test's own server, which writes one JSON line to the `bridge` example and returns its reply. Command name, argument shape, results and diagnostics are the ones the desktop app uses.

What the check asserts, in order: first start and seeding; a program mistake located by line; a report mistake attributed to the evidence; a grant; the trace and its digests; a fork and its changes; a denial; a skipped decision; history filters; comparison with another record; export and verification of the file and of a changed copy; a new program with its report; a generated report template; the three demo decisions; a restart; the shell's geometry; collapse; resize; settings; the palette; the minimum window size; a chosen pairing surviving tab changes; one record for a double press and for a held shortcut; a ledger read failure shown as unread; an altered status shown as text; files not replaced without asking; export of one file.

The page is served with the content security policy from `tauri.conf.json`, with only the connection source changed for the stand-in transport, so a change that needs a looser policy fails the check. It also fails on any page error or console error.

Where a count matters, the check asks the engine directly for the ledger's rows instead of reading a number off the page.

Neither automated layer opens the native window. Before a release, check by hand: the window controls line up with the toggle, the title bar drags the window, and text renders in the bundled fonts.

The project journey also exercises a real temporary file directory, a captured violation, regression repair and reintroduction, report export, conflicting writes and recovery after reload.

## Review before the first merge

The first version was reviewed for correctness and security before it was merged. Twelve findings were confirmed against the source and fixed. Each has a regression check where one could be written.

| Finding | Fix | Checked by |
| --- | --- | --- |
| Moving between tabs undid a pairing chosen in the toolbar, so a grant could record a different decision from the one on screen | Opening a file re-pairs the draft only when it changes it. A diagnostic never does. | Interface check 21 |
| A double press or a held shortcut could record the same decision more than once | The window is marked busy before the first await, one draft object is previewed and sent, and repeated key events are ignored | Interface check 22 |
| A ledger read failure looked like an empty ledger | Run history and the status bar show that the ledger is unread | Interface check 23 |
| A status from an altered ledger reached the page as markup | The status is escaped like every other host value | Interface check 24 |
| The content security policy allowed inline styles and `data:` images and fonts that nothing used | `style-src`, `img-src` and `font-src` are now `'self'` only | The interface check serves the page under the policy |
| **Open in editor**, **Restore the examples** and a new fork replaced files without asking | Free names, a confirmation that names the files, and reserved fork file names | Interface check 25 |
| A large workspace could not be exported, and export was the only way to get text out | The export limit is 8 MiB for text or 128 MiB for JSON, and **Export the open file** exports one file | Interface check 26, engine test |
| `export` wrote an empty file for missing contents, and could leave a partial file | Contents must be text, and a partial file is removed | Engine test |
| Importing `fork.noe` during a fork changed the displayed program but not the one sent | The fork's file names are reserved | Interface check 25 |
| A late reply could be shown against a different record, and fork controls stayed live during a run | Replies are matched to the record they were asked for, and fork controls wait for the run | By reading |
| On Linux, the editor failed to start when no downloads folder was defined | Falls back to `Downloads` under home, created on first export | By reading. Linux is untested. |
| The interface check ran without the content security policy, and two of its assertions could not fail | The policy is served, and counts are read from the engine | The check itself |

`verify` also gained a 1 MiB limit on record text, which previously had none on the host side.

## Known limits

| Limit | Effect | Direction |
| --- | --- | --- |
| Standalone workspace in local storage | Standalone files are tied to this application’s data | Export a copy or create a project from a draft |
| One window, one workspace | No side-by-side drafts | Multiple workspaces, each a folder |
| Rule planner only | No model proposals | Pass the CLI's optional proposal path through the engine, off by default |
| Regular-expression colouring | Colours can disagree with the parser on malformed text | Tokens from the core |
| Window controls shown while collapsed | A small difference from Psyche Build | The AppKit call it uses |
| Full screen | The space reserved for the window controls stays empty | Detect full screen in the host |
| History shows 50 rows | Older decisions are reachable only by ID from the CLI | Paging |
| Ad hoc signing | Local application only | Distribution signing and notarization |
| macOS first | Linux builds are untested and keep the system title bar. Windows is unsupported by the core. | Test Linux, then decide on Windows with the core |

## Working on it

```sh
npm run editor         # open the window (cargo tauri dev)
npm run editor:test    # engine tests
npm run editor:check   # interface check
```

- Changes to `ui/` appear when the window reloads. Changes under `src-tauri/` rebuild and restart it.
- Add an operation in three places: the `match` in `engine.rs`, a test beside it, and the call in `app.js`. Add a step to `ui-check.mjs` if a person can reach it.
- Anything from the host or from a file that reaches `innerHTML` goes through `escapeHTML`. That includes values the core normally writes, such as a status: `open` returns records that fail verification so they can be shown, so a record's fields are not trusted to be what the core wrote.
- The content security policy allows no inline styles. Set styles through classes or the element's `style` object, never a `style` attribute in markup.
- The stylesheet's two lint exceptions in `biome.json` apply to `ui/styles.css` only.
- Regenerate the documentation screenshots with `EDITOR_SHOTS=<folder> npm run editor:check`.
