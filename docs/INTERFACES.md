# Local HTTP and troubleshooting

Start studio from a built checkout. Only the printed IPv4 loopback host and port are accepted. The server serves the Vite index at /, JavaScript at /app.js and CSS at /style.css with no-store caching and a same-origin content policy. The default asset path points to the build checkout. Set NOESIS_ASSETS to a trusted directory containing those three artifacts if moving the executable.

Read the noesis-session meta tag from the index. All API requests need its current value in X-Noesis. Send the exact printed Origin for POST requests and Content-Type application/json. Bodies are JSON objects up to 96 KiB with a ten-second body timeout. Requests identifying a different origin, a foreign host or cross-site fetch context are refused. There is no multiuser authentication. The local header changes on restart.

| Method | Path | Contract |
| --- | --- | --- |
| GET | /api/examples | Array of name, source and evidence from the three embedded examples |
| GET | /api/history | Newest 50 summary rows, including parent, revision, status and createdAt |
| GET | /api/runs/ID | Full record, comparison with parent or null, and consistency validation |
| POST | /api/preview | Supply source and evidence. Returns a Snapshot. Add includeProposal true for a Preview with the Rust rule proposal. No writes. |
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
