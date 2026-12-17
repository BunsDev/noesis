# Runtime and operating limits

## What happened in a run?

1. The host parses and type-checks the complete program. It binds inputs by declaration order and computes the derived beliefs and proposal condition.
2. The default planner proposes `assess` if eligible. An optional CLI adapter can ask a local Ollama endpoint for a structured proposal. A false condition or abstention ends as `skipped`.
3. The host checks the per-attempt grant. Missing permission yields `denied`. No grant is copied to a fork. A name appearing in the source has no authority.
4. For an allowed assessment the compiler creates one straight-line WebAssembly function per check. Only integer parameters, constants, comparisons and boolean operations are emitted. There is no memory, import table entry, call instruction, start function or user-supplied binary. Failure to prepare the module yields `blocked`.
5. The local SQLite ledger reserves the ID and persists the inputs, decision metadata, program and module identity before invoking the checks. On conflict the runtime returns the existing matching attempt or rejects changed request parameters.
6. The worker computes the boolean check vector. The host compares it to its own expression evaluator. A mismatch, exception, or incomplete receipt produces `unknown`. A dependable vector yields `passed` or `failed`. The ledger links the receipt digest to the attempt digest.

Both evaluators share a parser. Agreement can detect a compiler or execution discrepancy, but a shared parsing mistake could affect both. The worker runs in the Rust host process, including inside Node when using the SDK. WebAssembly constrains the generated instruction set. It supplies no operating-system isolation around the host.

## Recovery

An attempt can be observed while its receipt is pending. Reads conservatively return `unknown` with `started: null` until a receipt exists. Re-read the same ID first. If the process crashed and no receipt committed, the record stays unresolved. An explicit unknown receipt also remains unknown. There is no automated retry or retroactive success. Child forks of unknown attempts are refused. For this pure assessment, an operator can start a separately identified run after reviewing the original. This does not establish the earlier outcome.

Attempt IDs deduplicate local assessment requests. They do not claim exactly-once model inference, upstream data collection or any distributed effect. CLI model requests occur before reservation. Invalid sources, invalid reports and unsuccessful model requests do not create assessment receipts.

## Storage and exposure

The working directory's `.noesis` folder contains the database by default. It stores full source, facts, identifiers, proposal and results as plaintext. Source hashes cover the exact UTF-8 source string. Fact digests cover the validated revision and facts in declaration order. Records use SHA-256 over the runtime's JSON serialization. Preserve key ordering when transporting them. The consistency verifier checks digests and re-evaluates recorded predicates without running inference.

SQLite triggers reject routine updates and deletes through the application schema. A person with write access to the database or application can replace data and recompute hashes. Digests provide consistency checks only. Use a private folder, keep exports private, and use `--db :memory:` for ephemeral work. The application has no account system, encrypted history, signature authority or retention daemon.

The workbench binds only to IPv4 loopback. It checks the host, origin for writes, a per-start local header and request size. It never accepts paths, compiled modules, model endpoints or arbitrary tool requests. Anyone with access to the loopback service can load its page and session header. Keep it on a trusted single-user machine. Never expose this server through a tunnel or shared port.

The optional model adapter sends typed facts, the intent and the guard result to a fixed loopback endpoint. It limits response size and time, declines redirects, and records only model identity and proposed action. The service operator controls its downstream behavior. The default flow requires no network beyond the browser connection to the local workbench.

## Execution boundaries

The Pratt parser builds typed nodes and resolves references to scalar slots. The host evaluates both operands, appends each belief in order, and computes eligibility before applying any suggestion. A model proposal must name the exact source and evidence hashes. The workbench obtains the deterministic preview proposal from Rust. It cannot supply suggestions to the run endpoint.

The compiler uses wasm-encoder to write standard type, function, export and code sections. One shared signature takes up to 64 i32 arguments and returns one i32. Functions check0 through check31 use only local.get, i32.const, i32.eqz, eq, ne, signed ordering, and, or and end. Booleans use 0 and 1. No code is loaded from a report or a model. Emission is total for parser-generated ASTs. wasmi validates and instantiates with no imports, no start and a 100,000 fuel budget per prepared instance. The finite source and expression limits apply before execution. Validation failure blocks dispatch. An execution error or a non-boolean, short or disagreeing vector cannot pass. A separate Rust traversal supplies the expected results. The browser trace distinguishes compilation, validation and execution. A blocked historical record cannot identify which preparation substep failed.

Replay via verify reconstructs the plan, proposal, module bytes and expected checks without calling the model or starting a worker. The unknown outcome returns verified false. A bad digest or a decision inconsistent with replay is an error. A failed check vector can verify successfully. A standalone export checks the recorded parent ID but cannot establish that the parent exists in a separate database. Compare requires identical source hashes and reports changed facts, beliefs and check results, plus revision, planner, action, grant and status pairs. Missing check results compare as null.

## SQLite format and upgrading 0.1.0

Use a copy. Stop writers before copying the database or use a consistent SQLite online backup. Keep the original in a private directory. Never copy a live main file without accounting for its journal or WAL. For example, with sqlite3 installed and a new destination, run the following from the replacement root, substituting the old path and a known ID.

```sh
mkdir -m 700 migration
sqlite3 -readonly /path/to/old/ledger.sqlite ".backup migration/copy.sqlite"
target/release/noesis history --db migration/copy.sqlite --json
target/release/noesis verify KNOWN_ID --db migration/copy.sqlite
target/release/noesis studio --db migration/copy.sqlite --port 4175
```

Each open configures foreign keys, FULL synchronous writes and a three-second busy timeout. An immediate transaction creates or checks the two-table schema, installs missing append-only triggers and stamps user_version 1 on version 0. Unsupported versions fail. Opening a legacy copy does not rewrite rows, change IDs or generate receipts. The migration is structural. Verify records before adoption. To roll back, stop writers and return to the untouched original. Keep the upgraded copy to preserve later decisions.

| STRICT table | Fields |
| --- | --- |
| attempts | seq INTEGER PRIMARY KEY, id TEXT UNIQUE, body TEXT, hash TEXT |
| receipts | id TEXT PRIMARY KEY referencing attempts.id, body TEXT, hash TEXT |

The sequence gives newest-first history. Each table rejects UPDATE and DELETE via triggers. The attempt insert with conflict handling and receipt insert are intentionally separate SQLite autocommit transactions. A second caller can observe the committed reservation while the owner executes. A crash between commits cannot grant a retry. If a save request loses its response, check history by ID before creating another attempt.

The engine string remains noesis/0.1. The request key is the digest of the JSON array of engine, source hash, evidence hash, parent, granted and proposal. The attempt hash covers its exact compact JSON body. The receipt hash covers the JSON array of attempt hash and receipt. Canonical encoding mirrors JSON.stringify on the supported domain, using UTF-8 strings, array-index keys first, insertion order for other properties, and ECMAScript number formatting. Bound integer facts normalize negative zero. Null is explicit. Omitted object keys stay absent. Export object order matters, whitespace outside strings does not. No migration relies on user data for tests.

## Optional local inference

The CLI posts to http://127.0.0.1:11434/api/generate without a proxy, redirect, tool definitions or streaming. Timeout is 30 seconds and the response limit is 64 KiB. Only a completed envelope containing JSON with exactly one action of assess or abstain is accepted. Intent, facts and eligibility leave the CLI even if a grant is absent. Use a trusted local service. A cold or unavailable model can fail before any attempt is created. Historical model proposals remain verifiable without inference.

## Optional container

The multi-stage Dockerfile builds the static workbench and the native CLI. The default process is a non-root demo with an in-memory ledger. No port is published. Use the native installation for browser work. Image tags float, so pin reviewed digests before relying on reproducibility across dates.

```sh
docker build -t noesis-local:0.4 .
docker run --rm --network none --read-only --cap-drop ALL noesis-local:0.4 demo
```

## Local analysis

The Rust core shares [prepared programs](PERFORMANCE.md) across preview, replay, analysis and execution. Repeated source text can reuse parsing, resolved slots, a snapshot template and a validated module. Dispatch only requests a worker for eligible, authorized attempts. Each execution has a new store and fuel budget. An explicit check command can also validate a program without executing it. Neither a grant nor an evidence report enters the shared cache.

Analysis translates the prepared typed expressions into quantifier-free linear integer arithmetic with Boolean definitions. Fresh symbols represent facts and beliefs. Bounds constrain integers to the Noesis domain. Baseline input slots map by name and type. The translator defines acceptance as the conjunction of the guard and each check. It queries the common domain, candidate reachability, both set differences, accepted violations and individual check redundancy. Every satisfying assignment is bound and evaluated against its query, including assumptions. Comparisons replay both programs. The solver receives generated expressions over local pipes. It has no ledger operation or model adapter.

Each analysis starts one trusted `z3` from PATH. Up to eight solver sessions can run per process. Each uses a 256 MB Z3 memory limit, a 1,500 ms per-query timeout, a 256 KiB response budget and a five-second watchdog that terminates the solver, including any processes it started, and reaps it. Missing tools, invalid responses, timeouts and replay disagreements produce `unresolved`. The UI can discard obsolete responses while the previous local query finishes. The SDK call is synchronous. The HTTP and native hosts run analysis off the async executor without locking the ledger. The provided container does not include Z3.

## Project execution

Tests and change reviews share the immutable prepared program cache. Each traversal creates private incremental state for its candidate and baseline. The engine binds evidence and evaluates predicates without a model call, ledger reservation, host grant or Wasm execution. A review additionally asks the formal engine about acceptance and properties. Read [project semantics](PROJECT_FORMAT.md) and [measurements](PROJECT_PERFORMANCE.md) for bounds and costs.

Desktop commands use blocking workers for project files and analysis. Studio parses, computes and serializes these responses off its async executor. Dropping a studio review or test signals cancellation between cases and solver calls. An active solver can finish within its own budget. The UI discards results for superseded inputs. SDK calls are synchronous, so move large reviews off a latency-sensitive Node event loop.

The editor writes a same-directory temporary file and syncs its contents. Noesis writers serialize the final revision check and atomic replacement under a lock. Creation refuses existing paths. Opening and replacing require a regular file, and missing or changed files require a reload or a separate copy. On Unix the host also syncs the directory. An unrelated editor that writes in the narrow interval between the revision check and replacement does not participate in this lock. Review external edits before saving. A sync error after replacement requires rechecking the file on disk.

## Historical review

The [historical engine](HISTORY.md) runs current verification first, then replays earlier cases independently of either policy. Each matched program has a separate bounded solver session for [domain and property comparison](HISTORICAL_DOMAIN.md). The engine checks cancellation between cases and solver sessions. Once 30 seconds have elapsed since the start of the operation, it schedules no further historical solver calls and marks outstanding analysis unresolved. A running solve has its own timeout. Validation, concrete replay, serialization and transport also take time. The scheduling limit is not a response deadline. Saving historical evidence checks the pair identity and replays concrete facts locally without launching a solver.

## Portable artifact review

See [the version 1 bundle](BUNDLES.md) for independent verification, size and solver limits. The [CLI, Node and HTTP interfaces](BUNDLE_CLI.md) share the same ledger-free Rust operations. Keep supplied claims separate from local computations. Opening or extracting a bundle does not verify the policy.
