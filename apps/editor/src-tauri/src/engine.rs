//! Every operation the editor's interface can ask of the host.
//!
//! The interface sends an operation name and a JSON input, and receives JSON or a
//! [`Diagnostic`]. Nothing here is specific to Tauri, so the same dispatcher runs
//! under `cargo test` and behind the `bridge` example used by the interface check.

use noesis_core::{
    Diagnostic, Result,
    compiler::{Worker, compile},
    ensure,
    language::{Type, parse},
    ledger::{Ledger, sha},
    runtime::{compare, plan, proposal, run, source, verify},
};
use serde_json::{Map, Value, json};
use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ENGINE: &str = "noesis/0.1";
const HISTORY: u32 = 50;
const EVIDENCE_LIMIT: usize = 64 * 1024;
const RECORD_LIMIT: usize = 1024 * 1024;
// A whole workspace fits: the window's local storage holds less than this.
const EXPORT_LIMIT: usize = 8 * 1024 * 1024;

/// The shipped programs and reports, in the order the explorer lists them.
const EXAMPLES: [(&str, &str); 7] = [
    ("patch.noe", include_str!("../../../../examples/patch.noe")),
    (
        "patch.json",
        include_str!("../../../../examples/patch.json"),
    ),
    (
        "regression.json",
        include_str!("../../../../examples/regression.json"),
    ),
    (
        "research.noe",
        include_str!("../../../../examples/research.noe"),
    ),
    (
        "research.json",
        include_str!("../../../../examples/research.json"),
    ),
    (
        "continuity.noe",
        include_str!("../../../../examples/continuity.noe"),
    ),
    (
        "continuity.json",
        include_str!("../../../../examples/continuity.json"),
    ),
];

pub struct Engine {
    db: Mutex<Ledger>,
    ledger: String,
    exports: PathBuf,
    projects: PathBuf,
}

impl Engine {
    /// Open or create the ledger at `ledger`. Exported files are written to `exports`.
    pub fn open(ledger: &str, exports: PathBuf) -> Result<Self> {
        let projects = exports.join("Projects");
        Self::open_with_projects(ledger, exports, projects)
    }
    pub fn open_with_projects(ledger: &str, exports: PathBuf, projects: PathBuf) -> Result<Self> {
        Ok(Self {
            projects,
            db: Mutex::new(Ledger::open(ledger)?),
            ledger: ledger.to_owned(),
            exports,
        })
    }

    pub fn ledger(&self) -> &str {
        &self.ledger
    }

    fn db(&self) -> Result<MutexGuard<'_, Ledger>> {
        self.db
            .lock()
            .map_err(|_| Diagnostic::new("storage", "Ledger unavailable"))
    }

    /// Run one operation. Storage failures are reported without internal detail,
    /// as the loopback workbench does.
    pub fn dispatch(&self, op: &str, input: &Value) -> Result<Value> {
        self.route(op, input).map_err(|d| {
            if d.phase == "storage" {
                Diagnostic::new(
                    "storage",
                    "Could not complete this request. Consult history before retrying.",
                )
            } else {
                d
            }
        })
    }

    fn route(&self, op: &str, input: &Value) -> Result<Value> {
        match op {
            op if noesis_core::authoring::supports(op) => {
                noesis_core::authoring::dispatch(op, input)
            }
            "projectFiles" | "projectSave" | "projectOpen" => {
                crate::files::operate(&self.projects, op, input)
            }
            "about" => Ok(json!({
                "version": VERSION,
                "engine": ENGINE,
                "ledger": self.ledger,
                "exports": self.exports.to_string_lossy(),
            })),
            "examples" => {
                let files: Map<String, Value> = EXAMPLES
                    .iter()
                    .map(|(name, text)| ((*name).to_owned(), json!(text)))
                    .collect();
                Ok(json!({ "files": files }))
            }
            "check" => check(input),
            "analyze" => noesis_core::analysis::analyze(input),
            "preview" => {
                let mut preview = plan(source(input)?, &evidence(input)?)?.snapshot;
                preview["proposal"] = proposal(&preview, &Value::Null)?;
                Ok(preview)
            }
            "run" => {
                ensure(
                    input["granted"].is_boolean(),
                    "Decide the grant first: allow the assessment or record a denial",
                )?;
                let mut request = json!({
                    "source": input["source"],
                    "evidence": evidence(input)?,
                    "granted": input["granted"],
                    "parent": input["parent"],
                });
                if !input["id"].is_null() {
                    request["id"] = input["id"].clone();
                }
                let db = self.db()?;
                let record = run(&db, &request)?;
                bundle(&db, record)
            }
            "history" => Ok(json!(self.db()?.list(HISTORY)?)),
            "open" => {
                let db = self.db()?;
                bundle(&db, find(&db, &input["id"])?)
            }
            "compare" => {
                let db = self.db()?;
                compare(&find(&db, &input["a"])?, &find(&db, &input["b"])?)
            }
            "verify" => {
                let record = json_text(
                    &input["record"],
                    "Record",
                    RECORD_LIMIT,
                    "Record exceeds 1 MiB",
                )?;
                Ok(verify(&record)
                    .unwrap_or_else(|d| json!({"verified": false, "error": d.message})))
            }
            "export" => self.export(input),
            _ => Err(Diagnostic::new("editor", "Unknown operation")),
        }
    }

    /// Write one text file into the exports directory. The name is a plain file
    /// name with a known extension, and an existing file is never replaced.
    fn export(&self, input: &Value) -> Result<Value> {
        let name = input["name"].as_str().unwrap_or_default();
        let Some(contents) = input["contents"].as_str() else {
            return Err(Diagnostic::new("export", "Nothing to export"));
        };
        let (stem, extension) = name.rsplit_once('.').unwrap_or_default();
        ensure(
            !stem.is_empty()
                && name.len() <= 80
                && !stem.starts_with('.')
                && stem
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
                && matches!(extension, "json" | "noe" | "md" | "txt"),
            "Use a plain file name ending in .json, .noe, .md or .txt",
        )?;
        if extension == "json" {
            ensure(
                contents.len() <= 128 * 1024 * 1024,
                "JSON export exceeds 128 MiB",
            )?;
        } else {
            ensure(contents.len() <= EXPORT_LIMIT, "Export exceeds 8 MiB")?;
        }
        let failed = |_| Diagnostic::new("export", "Could not write to the downloads folder");
        std::fs::create_dir_all(&self.exports).map_err(failed)?;
        for n in 0..100 {
            let file_name = if n == 0 {
                name.to_owned()
            } else {
                format!("{stem}-{n}.{extension}")
            };
            let path = self.exports.join(file_name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    // A file that could not be written whole is removed, not left cut short.
                    if let Err(e) = file.write_all(contents.as_bytes()) {
                        drop(file);
                        let _ = std::fs::remove_file(&path);
                        return Err(failed(e));
                    }
                    return Ok(json!({ "path": path.to_string_lossy() }));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(failed(e)),
            }
        }
        Err(Diagnostic::new("export", "Too many files share this name"))
    }
}

/// Parse a program, prepare its module, and describe what it declares.
fn check(input: &Value) -> Result<Value> {
    let program = parse(source(input)?)?;
    Worker::prepare(&program)?;
    let bytes = compile(&program);
    let facts: Map<String, Value> = program
        .inputs
        .iter()
        .map(|i| {
            let zero = match i.r#type {
                Type::Int => json!(0),
                Type::Bool => json!(false),
            };
            (i.name.clone(), zero)
        })
        .collect();
    Ok(json!({
        "familiar": program.familiar,
        "intent": program.intent,
        "title": program.view.title,
        "inputs": program.inputs,
        "beliefs": program.beliefs.len(),
        "checks": program.checks.len(),
        "imports": 0,
        "moduleBytes": bytes.len(),
        "moduleHash": sha(&bytes),
        "template": {"revision": "r01", "facts": facts},
    }))
}

/// The report for a draft. The interface sends the text of the evidence file, so a
/// JSON mistake comes back with the line and column it was found at.
fn evidence(input: &Value) -> Result<Value> {
    json_text(
        &input["evidence"],
        "Evidence",
        EVIDENCE_LIMIT,
        "Evidence exceeds 64 KiB",
    )
}

/// JSON sent as text is size-checked and parsed here, so a mistake keeps its position.
fn json_text(value: &Value, what: &str, limit: usize, over: &str) -> Result<Value> {
    let Some(text) = value.as_str() else {
        return Ok(value.clone());
    };
    ensure(text.len() <= limit, over)?;
    serde_json::from_str(text).map_err(|e| Diagnostic {
        message: format!("{what} is not valid JSON: {e}"),
        line: Some(e.line()),
        column: Some(e.column()),
        phase: "json",
    })
}

fn find(db: &Ledger, id: &Value) -> Result<Value> {
    db.get(id.as_str().unwrap_or_default())?
        .ok_or_else(|| Diagnostic::new("lookup", "No saved decision has this ID"))
}

/// A saved decision with its fork comparison and the result of verifying it.
/// An inconsistent record is still returned, marked as not verified.
fn bundle(db: &Ledger, record: Value) -> Result<Value> {
    let diff = match record["parent"].as_str() {
        Some(parent) => compare(&db.require(parent)?, &record)?,
        None => Value::Null,
    };
    let validation = verify(&record).unwrap_or_else(|d| {
        json!({
            "verified": false,
            "status": record["receipt"]["status"],
            "id": record["id"],
            "error": d.message,
        })
    });
    Ok(json!({"record": record, "diff": diff, "validation": validation}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> (Engine, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (
            Engine::open(":memory:", dir.path().join("exports")).unwrap(),
            dir,
        )
    }
    fn example(name: &str) -> &'static str {
        EXAMPLES.iter().find(|(n, _)| *n == name).unwrap().1
    }
    fn draft(program: &str, report: &str) -> Value {
        json!({"source": example(program), "evidence": example(report)})
    }
    fn record(e: &Engine, program: &str, report: &str, granted: bool, parent: Value) -> Value {
        let mut input = draft(program, report);
        input["granted"] = json!(granted);
        input["parent"] = parent;
        e.dispatch("run", &input).unwrap()
    }

    #[test]
    fn every_shipped_program_checks_and_previews_with_its_report() {
        let (e, _dir) = engine();
        let files = e.dispatch("examples", &Value::Null).unwrap();
        assert_eq!(files["files"].as_object().unwrap().len(), 7);
        for name in ["patch", "research", "continuity"] {
            let program = format!("{name}.noe");
            let checked = e
                .dispatch("check", &json!({"source": example(&program)}))
                .unwrap();
            assert_eq!(checked["imports"], 0);
            assert!(checked["checks"].as_u64().unwrap() >= 2);
            assert_eq!(checked["moduleHash"].as_str().unwrap().len(), 64);
            // The generated report template binds to the program it came from.
            let template = json!({"source": example(&program), "evidence": checked["template"]});
            e.dispatch("preview", &template).unwrap();
            let preview = e
                .dispatch("preview", &draft(&program, &format!("{name}.json")))
                .unwrap();
            assert_eq!(preview["engine"], ENGINE);
            assert_eq!(preview["proposal"]["by"], "rule");
        }
    }

    #[test]
    fn analysis_has_no_grant_or_ledger_effects() {
        let (e, _dir) = engine();
        let source = example("patch.noe");
        let result = e
            .dispatch("analyze", &json!({"source":source,"baseline":source}))
            .unwrap();
        if result["status"] == "complete" {
            assert_eq!(result["comparison"], "equivalent");
        } else {
            assert_eq!(result["status"], "unresolved");
            assert!(result["reason"].is_string());
        }
        assert!(
            e.dispatch("analyze", &json!({"source":source, "granted":true}))
                .is_err()
        );
        assert_eq!(e.dispatch("history", &Value::Null).unwrap(), json!([]));
    }

    #[test]
    fn a_preview_records_nothing() {
        let (e, _dir) = engine();
        e.dispatch("preview", &draft("patch.noe", "patch.json"))
            .unwrap();
        assert_eq!(e.dispatch("history", &Value::Null).unwrap(), json!([]));
    }

    #[test]
    fn diagnostics_carry_the_file_position() {
        let (e, _dir) = engine();
        let broken = e
            .dispatch(
                "check",
                &json!({"source": "familiar Hekate {\n  intent 12\n}"}),
            )
            .unwrap_err();
        assert_eq!((broken.phase, broken.line), ("source", Some(2)));
        let report = e
            .dispatch(
                "preview",
                &json!({"source": example("patch.noe"), "evidence": "{\n  \"revision\": \"r1\",\n  \"facts\": {,}\n}"}),
            )
            .unwrap_err();
        assert_eq!((report.phase, report.line), ("json", Some(3)));
        let missing = e
            .dispatch(
                "preview",
                &json!({"source": example("patch.noe"), "evidence": example("research.json")}),
            )
            .unwrap_err();
        assert_eq!(missing.line, None);
    }

    #[test]
    fn grant_fork_and_denial_follow_the_runtime() {
        let (e, _dir) = engine();
        let base = record(&e, "patch.noe", "patch.json", true, Value::Null);
        assert_eq!(base["record"]["receipt"]["status"], "passed");
        assert_eq!(base["validation"]["verified"], true);
        assert_eq!(base["diff"], Value::Null);
        let id = base["record"]["id"].clone();

        let fork = record(&e, "patch.noe", "regression.json", true, id.clone());
        assert_eq!(fork["record"]["receipt"]["status"], "failed");
        assert_eq!(fork["record"]["parent"], id);
        assert_eq!(fork["diff"]["facts"].as_array().unwrap().len(), 2);
        assert_eq!(fork["diff"]["status"], json!(["passed", "failed"]));

        // A fork never inherits its parent's grant.
        let denied = record(&e, "patch.noe", "patch.json", false, id.clone());
        assert_eq!(denied["record"]["receipt"]["status"], "denied");
        assert_eq!(denied["record"]["receipt"]["started"], false);

        // A fork keeps its parent's program.
        let mut other = draft("research.noe", "research.json");
        other["granted"] = json!(true);
        other["parent"] = id.clone();
        assert_eq!(
            e.dispatch("run", &other).unwrap_err().message,
            "Fork must preserve an existing program"
        );

        // The grant is never implied.
        let undecided = e
            .dispatch("run", &draft("patch.noe", "patch.json"))
            .unwrap_err();
        assert!(undecided.message.starts_with("Decide the grant first"));

        let history = e.dispatch("history", &Value::Null).unwrap();
        let statuses: Vec<_> = history
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["status"].as_str().unwrap())
            .collect();
        assert_eq!(statuses, ["denied", "failed", "passed"]);

        let opened = e
            .dispatch("open", &json!({"id": fork["record"]["id"]}))
            .unwrap();
        assert_eq!(opened, fork);
        let compared = e
            .dispatch("compare", &json!({"a": id, "b": denied["record"]["id"]}))
            .unwrap();
        assert_eq!(compared["grant"], json!([true, false]));
        let unknown = e.dispatch("open", &json!({"id": "missing"})).unwrap_err();
        assert_eq!(unknown.phase, "lookup");
    }

    #[test]
    fn a_false_condition_is_recorded_as_skipped() {
        let (e, _dir) = engine();
        let mut input = json!({
            "source": example("patch.noe"),
            "evidence": {"revision": "empty", "facts": {"total": 0, "passed": 0, "flaky": 0, "clean": true}},
            "granted": true,
        });
        let skipped = e.dispatch("run", &input).unwrap();
        assert_eq!(skipped["record"]["receipt"]["status"], "skipped");
        assert_eq!(skipped["record"]["proposal"]["action"], "abstain");
        input["id"] = json!("named-attempt");
        let named = e.dispatch("run", &input).unwrap();
        assert_eq!(named["record"]["id"], "named-attempt");
    }

    #[test]
    fn an_exported_record_verifies_and_a_changed_one_does_not() {
        let (e, _dir) = engine();
        let base = record(&e, "patch.noe", "patch.json", true, Value::Null);
        let text = serde_json::to_string_pretty(&base["record"]).unwrap();
        let ok = e.dispatch("verify", &json!({"record": text})).unwrap();
        assert_eq!(
            (&ok["verified"], &ok["status"]),
            (&json!(true), &json!("passed"))
        );
        let changed = text.replace("\"passed\": 12", "\"passed\": 13");
        let bad = e.dispatch("verify", &json!({"record": changed})).unwrap();
        assert_eq!(bad["verified"], false);
        assert!(bad["error"].is_string());
        let garbage = e.dispatch("verify", &json!({"record": "{"})).unwrap_err();
        assert_eq!(garbage.phase, "json");
    }

    #[test]
    fn exports_stay_in_their_folder_and_never_replace_a_file() {
        let (e, dir) = engine();
        let first = e
            .dispatch("export", &json!({"name": "record.json", "contents": "{}"}))
            .unwrap();
        let second = e
            .dispatch("export", &json!({"name": "record.json", "contents": "[]"}))
            .unwrap();
        assert!(
            first["path"]
                .as_str()
                .unwrap()
                .ends_with("exports/record.json")
        );
        assert!(
            second["path"]
                .as_str()
                .unwrap()
                .ends_with("exports/record-1.json")
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("exports/record.json")).unwrap(),
            "{}"
        );
        for name in [
            "../escape.json",
            "/tmp/escape.json",
            ".hidden.json",
            "a/b.json",
            "run.sh",
            "noext",
            "",
        ] {
            let refused = e.dispatch("export", &json!({"name": name, "contents": "x"}));
            assert!(refused.is_err(), "{name} should be refused");
        }
        // Contents must be text. A missing or structured value writes no file.
        for contents in [Value::Null, json!({"a": 1}), json!(7)] {
            let refused = e.dispatch("export", &json!({"name": "x.json", "contents": contents}));
            assert_eq!(refused.unwrap_err().phase, "export");
        }
        assert_eq!(
            std::fs::read_dir(dir.path().join("exports"))
                .unwrap()
                .count(),
            2
        );
    }

    #[test]
    fn oversized_text_is_refused_before_it_is_parsed() {
        let (e, _dir) = engine();
        let evidence = format!("{{\"pad\": \"{}\"}}", "x".repeat(EVIDENCE_LIMIT));
        let refused = e
            .dispatch(
                "preview",
                &json!({"source": example("patch.noe"), "evidence": evidence}),
            )
            .unwrap_err();
        assert_eq!(refused.message, "Evidence exceeds 64 KiB");
        let record = format!("{{\"pad\": \"{}\"}}", "x".repeat(RECORD_LIMIT));
        let refused = e
            .dispatch("verify", &json!({"record": record}))
            .unwrap_err();
        assert_eq!(refused.message, "Record exceeds 1 MiB");
        let export = "x".repeat(EXPORT_LIMIT + 1);
        let refused = e
            .dispatch("export", &json!({"name": "big.txt", "contents": export}))
            .unwrap_err();
        assert_eq!(refused.message, "Export exceeds 8 MiB");
    }

    #[test]
    fn an_unknown_operation_is_refused() {
        let (e, _dir) = engine();
        assert_eq!(
            e.dispatch("shell", &Value::Null).unwrap_err().phase,
            "editor"
        );
    }
}
