# Changelog

Changes to Noesis Review, called Noesis Editor before 0.5.0. From 0.3.0 the application shares the version of the Noesis workspace.

## 0.6.0

### Added

- **References.** Choose **Pin reference** on an open project to keep a complete copy of a policy you approved. Give it a name and a reason, check its digest and accept it. Accepted references are stored outside the projects folder and never change a ledger.
- **My references.** The library lists every decision with its reason, revision, digest and the revision it replaced. Open a copy or export a reference as an ordinary project.
- **Verify against reference.** When you review a bundle, choose one of your references. The result shows separately what the sender claimed, how the sender's starting point differs from your reference, and whether the candidate meets your reference. Export the reference review to keep it.
- **Repair against reference.** Open the candidate with your reference as its earlier version, then save lost cases as regressions or restore programs as in History.
- **Reviewer acknowledgement.** A candidate that passes but changes your reference can be accepted for that exact pair, artifact, engine and solver only.

### Changed

- Reusing a reference name offers **Replace reference**. The earlier revision stays available, and a replacement made elsewhere in the meantime asks you to inspect again.
- **Import JSON** checks a project with the same strict reader as references.
- Reference names and reasons must be printable. Zero-width, direction and line separator characters are refused, so two references cannot look the same.
- The window title, the About dialog and the startup line now say Noesis Review everywhere. The identifier is unchanged.

## 0.5.0

### Added

- **Verification bundles.** Export a project, or a comparison with an earlier version, as one `.noesis-bundle.json` file. The preview lists everything the file will contain.
- **Independent review.** Open a bundle read-only, see what its author concluded, and choose **Verify locally** to recompute it. Supplied claims and local results are shown separately.
- **Replay and repair.** Replay a supplied example under both versions, look for a passing alternative, or create an editable copy to fix the rule.
- **Received bundles.** Bundle files in the projects folder are listed in the library. Four examples are built in.

### Changed

- **The application is now Noesis Review, with the identifier `dev.opencoven.noesis.review`.** It starts with its own empty ledger and no drafts. Decisions and drafts made in Noesis Editor stay where they were. To keep using the earlier ledger, set `NOESIS_DB` to its path. Projects in `~/Noesis Projects` are shared and unaffected.
- Exports are written whole or not at all, and never replace an existing file.

## 0.4.0

### Added

- **History.** Compare the open project with an earlier version. Earlier cases are replayed against the current programs, and changes to rules, policies and assumptions each get a concrete example.
- **Acceptance on all inputs.** A rule weakened outside the assumptions that both versions share is reported and needs review.
- **Capture and restore.** Save a lost protection as a regression, or bring back an earlier program with its policy, baseline and cases.
- **Acknowledge.** Accept reviewed changes for one exact pair of versions. Any later edit asks again.

### Changed

- The project name and description are locked while a case is open, because a capture is tied to the exact project it was found in.

### Fixed

- A save is announced only after its recovery copy is cleared. Closing the window right after a save could leave a copy of the saved project under unsaved drafts.

## 0.3.0

### Added

- **Analyze.** Compare a draft with a pinned baseline, check named invariants under named assumptions, and load a counterexample as a separate draft. It needs a local Z3 and records nothing.
- **Projects.** Programs, baselines, policies and expected cases in one `.noesis.json` file, saved in `~/Noesis Projects`. Tests run on every edit, Review explains what changed, and a counterexample can be saved as a regression.
- **Discover.** Suggested missing cases, and the nearest passing report for a failing one.
- **Recovery.** Unsaved project edits are kept and offered again after a restart.
- **A local macOS build.** `scripts/build-editor-macos.sh` makes an optimized, ad hoc signed application.

### Unchanged

- The application identifier is still `dev.opencoven.noesis.editor`, so the ledger and standalone drafts from 0.0.1 carry over.

## 0.0.1

The first version: a Tauri 2 desktop editor for the Noesis 0.2 core.

### Added

- **Drafts.** A draft pairs one program with one report. The preview parses, type-checks, binds and plans on every edit and records nothing. A mistake is reported with its file, line and column.
- **Decisions.** **Allow & run** grants one assessment. **Record denial** records the same request with the grant withheld. Both write an attempt and a receipt to the ledger.
- **Forks.** A saved decision can be forked with changed evidence. The program is locked to the parent's and the fork needs its own grant.
- **Inspection.** **Overview**, **Trace** and **Changes** for a draft or a saved decision, including the replay result and the SHA-256 digests.
- **Run history.** The 50 newest decisions, with search and status filters.
- **Verification.** An exported record file can be replayed and checked.
- **Exports.** A record, one file, or the whole workspace, written to the downloads folder without replacing an existing file.
- **Workspace.** Files kept in the window's local storage, seeded from the shipped examples. New programs arrive with a matching report, and a report template can be generated from a program's inputs.
- **Quick actions and shortcuts.** A command palette, and shortcuts for the grant, the sidebar, settings and navigation.
- **The Coven shell.** The window follows the OpenCoven desktop shell used by Psyche Build: an overlay title bar on macOS, the sidebar on the canvas, and the workspace as one raised card with a status bar. Inter, EB Garamond and JetBrains Mono are bundled.
- **Checks.** Engine tests, and an interface check that drives the real interface against the real engine in headless Chromium. Both run in CI on macOS.

### Reviewed before merge

A correctness and security review of the first version confirmed twelve findings, all fixed before this version was merged. The two that mattered most: moving between tabs could undo a chosen program and report pairing, and a double press or held shortcut could record a decision more than once. The [editor notes](../../docs/EDITOR.md#review-before-the-first-merge) list every finding, its fix, and the check that covers it.

### Boundary

- The interface reaches the host through one command with ten operations.
- The window's only permission is to start a window drag from its own title bar.
- No Tauri plugin is installed.
- The content security policy allows scripts, styles, fonts and images from the bundle only.

### Known limits

- Files are not opened or saved in place on disk.
- Proposals come from the rule planner only.
- One dark presentation.
- The macOS window controls stay visible while the sidebar is collapsed.
- Linux keeps its system title bar. Windows is not supported by the core.
- Packaging, signing and notarization are untested.
