# Local HTTP and troubleshooting

Start studio from a built checkout. Only the printed IPv4 loopback host and port are accepted. The server serves the Vite index at /, JavaScript at /app.js and CSS at /style.css with no-store caching and a same-origin content policy. The default asset path points to the build checkout. Set NOESIS_ASSETS to a trusted directory containing those three artifacts if moving the executable.

Read the noesis-session meta tag from the index. All API requests need its current value in X-Noesis. Send the exact printed Origin for POST requests and Content-Type application/json. Bodies are JSON objects up to 96 KiB (1 MiB for analysis and 40 MiB for the project, generate and explain endpoints, 72 MiB for historical review and capture) with a ten-second body timeout. Two bodies above 1 MiB are handled at a time and later ones wait. Project and analysis bodies that repeat an object key are refused. Requests identifying a different origin, a foreign host or cross-site fetch context are refused. There is no multiuser authentication. The local header changes on restart.

| Method | Path | Contract |
| --- | --- | --- |
| GET | /api/examples | Array of name, source and evidence from the three embedded examples |
| GET | /api/history | Newest 50 summary rows, including parent, revision, status and createdAt |
| GET | /api/runs/ID | Full record, comparison with parent or null, and consistency validation |
| POST | /api/preview | Supply source and evidence. Returns a Snapshot. Add includeProposal true for a Preview with the Rust rule proposal. No writes. |
| POST | /api/analyze | Compare source with an optional baseline and check an optional versioned policy. Returns an AnalysisResult without a ledger write. |
| POST | /api/historyExample | Send `{}` for a pair containing Decision lab and its weakened revision |
| POST | /api/historicalReview | [Compare snapshots](HISTORY.md) using `previous`, `project` and optional `acknowledgement` |
| POST | /api/historicalCapture | Add a case to a copy of the candidate using both snapshots, `comparisonHash`, `program`, `name`, `evidence` and `expect` |
| GET | /api/projectExample | Decision lab as a portable project |
| POST | /api/projectValidate, /api/projectTest, /api/projectReview | [Project requests and reports](PROJECT_FORMAT.md) |
| POST | /api/projectCapture, /api/projectAccept | Return an edited project in memory. The caller chooses where to save it. |
| POST | /api/generate, /api/explain | [Coverage suggestions and counterfactuals](COUNTERFACTUALS.md) |
| POST | /api/run | Supply source, evidence, explicit boolean granted and a unique id. Optional parent fixes the source. Returns the same Detail as retrieval. Browser suggestions are ignored. |

IDs start with an ASCII letter or digit and contain up to 64 ASCII letters, digits, underscores or hyphens. A grant applies to that ID alone. Preview and run are separate requests. Repeat a request with the same ID only for identical parameters. See [the contract definitions](../packages/sdk/src/contracts.ts) and [live payload type checks](../tests/integration/contracts.test.ts).

A completed decision returns HTTP 200 even when checks failed. Invalid input returns 400 with error and, where available, phase, line and column. Session or local request failures return 403, missing runs and unknown routes 404, slow bodies 408 and internal failures 500. A lost response does not prove that a reservation failed.

## Sharing reports

Exported decisions contain full source, facts, identifiers and derived values. Keep private evidence, exports and database backups out of Git. A matching digest establishes consistency and does not make a record safe to share. Read [the pre-commit guide](SECRETS.md) before staging new fixtures.

## Recovery checklist

- **Address already in use** — use a different port or 0 and open the printed address. Use 127.0.0.1, including the port, instead of localhost.
- **Stale page** — save your draft and reload after restarting studio or rebuilding assets. Cached session headers expire on restart.
- **Missing binary or addon** — run npm ci followed by npm run build in the same checkout. Clear any external CARGO_TARGET_DIR override first. The launcher expects target/release and the SDK loads packages/sdk/noesis.node.
- **Missing browser** — install matching Playwright Chromium with npx playwright install chromium. On a Linux runner install the corresponding system dependencies.
- **Unavailable archive** — the reference, differential and benchmark commands require the original ZIP and unzip. The ordinary test suite uses committed fixtures.
- **Unexpected unknown** — inspect the attempt ID, wait for any active owner and re-read it. Never edit the receipt. Unresolved attempts cannot be forked.
- **Invalid ledger or digest** — preserve the files and compare with a consistent backup. Verification checks internal consistency, with no independent signature or guarantee of provenance.
- **Model unavailable** — confirm your installed service already has a structured-output model ready. A failed request exits 64. Omit the model flag for deterministic planning.

## Analysis interfaces

Use the same request for Rust `noesis_core::analysis::analyze(&request)`, SDK `analyze(request)`, editor operation `analyze` and `POST /api/analyze`. The request contains a required `source` string, an optional `baseline` string and an optional [policy](LANGUAGE.md#analysis-policy-version-1) object. Supplying grants, paths, evidence or other fields is an error. Diagnostics reject malformed programs, incompatible schemas and invalid policies before solver launch. A valid analysis returns HTTP 200 even when unresolved. The [SDK contracts](../packages/sdk/src/contracts.ts) define the normalized policy, result and trace shapes.

Use `noesis analyze PROGRAM.noe [--baseline OLD.noe] [--policy POLICY.json] [--json]`. The CLI reads at most 32 KiB per source and 512 KiB of policy JSON plus one byte for overflow detection. It does not open a ledger. Exit 0 means complete with reachable acceptance and no violated invariant, including a comparison that finds differences. Exit 1 means a violated invariant, 2 means contradictory assumptions or unreachable acceptance, 3 means unresolved analysis and 64 means an invalid request or file error. See [comparison and replay](ANALYSIS.md).

## Project interfaces

See [commands and SDK examples](PROJECTS.md). The server exposes only the in-memory operations. Native file operations belong to the [desktop host](EDITOR.md). A verification report captures the input identities and results. Retain its matching project to reproduce the inputs. Use the review status for automation, including when the count of failing cases is zero.

## Portable artifact review

See [the version 1 bundle](BUNDLES.md) for independent verification, size and solver limits. The [CLI, Node and HTTP interfaces](BUNDLE_CLI.md) share the same ledger-free Rust operations. Keep supplied claims separate from local computations. Opening or extracting a bundle does not verify the policy.
