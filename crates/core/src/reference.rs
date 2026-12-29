//! Recipient-controlled policy history. No ledger or execution capability.
use crate::{Diagnostic, Result, bundle, ensure, historical, json::parse, ledger::digest, project};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

fn check(cancel: &AtomicBool) -> Result<()> {
    ensure(
        !cancel.load(Ordering::Relaxed),
        "Reference operation cancelled",
    )
}
fn storage(e: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::new("storage", e)
}
fn directory() -> Result<PathBuf> {
    let root = std::env::var_os("NOESIS_REFERENCE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .map(|h| PathBuf::from(h).join(".noesis/references"))
        })
        .ok_or_else(|| storage("Set NOESIS_REFERENCE_HOME to a private directory"))?;
    ensure(root.is_absolute(), "Reference directory must be absolute")?;
    Ok(root)
}
fn existing() -> Result<Option<Connection>> {
    let file = directory()?.join("references.sqlite3");
    if !file.try_exists().map_err(storage)? {
        return Ok(None);
    }
    // Allow SQLite to recover a hot journal but never create a store for a read.
    Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map(Some)
        .map_err(storage)
}
fn open() -> Result<Connection> {
    let root = directory()?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&root)
        .map_err(storage)?;
    let file = root.join("references.sqlite3");
    // The store holds facts and source in plaintext. Create it owner-only even
    // when the directory already existed with wider permissions. SQLite gives
    // its journal the same mode.
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&file)
        .map_err(storage)?;
    let db = Connection::open(file).map_err(storage)?;
    db.execute_batch("PRAGMA synchronous=FULL;
    CREATE TABLE IF NOT EXISTS snapshots(hash TEXT PRIMARY KEY, body BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS decisions(id INTEGER PRIMARY KEY,name TEXT NOT NULL,hash TEXT NOT NULL,prior INTEGER NOT NULL,reason TEXT NOT NULL,created TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
    CREATE INDEX IF NOT EXISTS by_name ON decisions(name,id);").map_err(storage)?;
    Ok(db)
}
fn latest(db: &Connection, name: &str) -> Result<i64> {
    db.query_row(
        "SELECT coalesce(max(id),0) FROM decisions WHERE name=?",
        [name],
        |row| row.get(0),
    )
    .map_err(storage)
}
fn read(db: &Connection, id: i64, expected: &str, cancel: &AtomicBool) -> Result<Value> {
    let (hash, body): (String, Vec<u8>) = db
        .query_row(
            "SELECT d.hash,s.body FROM decisions d JOIN snapshots s ON s.hash=d.hash WHERE d.id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?
        .ok_or_else(|| storage("Unknown reference revision"))?;
    ensure(hash == expected, "Reference selection changed")?;
    let snapshot = parse(&body)?;
    ensure(
        digest(&snapshot) == hash,
        "Stored reference does not match its identity",
    )?;
    project::validate(&snapshot, cancel)?;
    Ok(snapshot)
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| {
            !s.is_empty()
                && s.trim() == *s
                && s.len() <= 256
                && !s.chars().any(crate::language::unprintable)
        })
        .ok_or_else(|| {
            Diagnostic::new(
                "reference",
                format!("Expected printable {k} (1–256 bytes, no surrounding spaces)"),
            )
        })
}
fn revision(v: &Value, k: &str) -> Result<i64> {
    v[k].as_i64()
        .filter(|n| *n >= 0)
        .ok_or_else(|| Diagnostic::new("reference", format!("Expected nonnegative {k}")))
}
fn accept(db: &mut Connection, v: &Value, cancel: &AtomicBool) -> Result<Value> {
    bundle::keys(v, &["project", "name", "expected", "prior", "reason"])?;
    let name = field(v, "name")?;
    let reason = field(v, "reason")?;
    let prior = revision(v, "prior")?;
    let snapshot = &v["project"];
    project::validate(snapshot, cancel)?;
    let hash = digest(snapshot);
    ensure(
        v["expected"] == hash,
        "Inspect this exact project before accepting it",
    )?;
    let body = serde_json::to_vec(snapshot).map_err(storage)?;
    ensure(body.len() <= 32 * 1024 * 1024, "Reference exceeds 32 MiB")?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    ensure(
        latest(&tx, name)? == prior,
        "Reference changed. Inspect the current revision before replacing it.",
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO snapshots VALUES(?,?)",
        params![hash, body],
    )
    .map_err(storage)?;
    tx.execute(
        "INSERT INTO decisions(name,hash,prior,reason) VALUES(?,?,?,?)",
        params![name, hash, prior, reason],
    )
    .map_err(storage)?;
    let id = tx.last_insert_rowid();
    read(&tx, id, &hash, cancel)?;
    check(cancel)?;
    tx.commit().map_err(storage)?;
    Ok(json!({"id":id,"name":name,"hash":hash,"prior":prior,"reason":reason}))
}
fn list(db: &Connection) -> Result<Value> {
    let mut q = db
        .prepare("SELECT id,name,hash,prior,reason,created FROM decisions ORDER BY id DESC")
        .map_err(storage)?;
    let rows=q.query_map([],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"hash":r.get::<_,String>(2)?,"prior":r.get::<_,i64>(3)?,"reason":r.get::<_,String>(4)?,"created":r.get::<_,String>(5)?}))).map_err(storage)?;
    Ok(Value::Array(
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(storage)?,
    ))
}
pub fn dispatch(op: &str, input: &Value, cancel: &AtomicBool) -> Result<Value> {
    check(cancel)?;
    match op {
        "referenceInspect" => {
            bundle::keys(input, &["text"])?;
            let text = input["text"]
                .as_str()
                .ok_or_else(|| Diagnostic::new("reference", "Expected project text"))?;
            ensure(text.len() <= 32 * 1024 * 1024, "Reference exceeds 32 MiB")?;
            let snapshot = parse(text.as_bytes())?;
            project::validate(&snapshot, cancel)?;
            Ok(json!({"projectHash":digest(&snapshot),"project":snapshot}))
        }
        "referenceList" => {
            bundle::keys(input, &[])?;
            match existing()? {
                Some(db) => list(&db),
                None => Ok(json!([])),
            }
        }
        "referenceAccept" => accept(&mut open()?, input, cancel),
        "referenceExport" => {
            bundle::keys(input, &["id", "expected"])?;
            read(
                &existing()?.ok_or_else(|| storage("No saved references"))?,
                revision(input, "id")?,
                field(input, "expected")?,
                cancel,
            )
        }
        "referenceVerify" => verify(input, cancel),
        _ => Err(Diagnostic::new("reference", "Unknown reference operation")),
    }
}

fn verify(input: &Value, cancel: &AtomicBool) -> Result<Value> {
    bundle::keys(
        input,
        &["reference", "expected", "bundle", "acknowledgement"],
    )?;
    let reference = &input["reference"];
    let hash = field(input, "expected")?;
    ensure(
        hash == digest(reference),
        "Missing or changed reference. Check the independently selected digest.",
    )?;
    let parsed;
    let artifact = if let Some(text) = input["bundle"].as_str() {
        ensure(text.len() <= 96 * 1024 * 1024, "Bundle exceeds 96 MiB")?;
        parsed = parse(text.as_bytes())?;
        &parsed
    } else {
        &input["bundle"]
    };
    let sender = bundle::verify_artifact(artifact, cancel)?;
    let candidate = &artifact["project"];
    let mut local = historical::compare(reference, candidate, None, cancel)?;
    let baseline = match artifact.get("previous") {
        None => Value::Null,
        Some(old) if digest(old) == hash => json!({"status":"identical","projectHash":hash}),
        Some(old) => historical::compare(reference, old, None, cancel)?,
    };
    let key = digest(&json!([
        "noesis/reference/1",
        hash,
        local["comparisonHash"],
        sender["contentHash"],
        sender["engine"],
        sender["solver"],
        bundle::config()
    ]));
    let eligible = sender["status"] == "reproduced"
        && local["status"] == "review"
        && local["currentStatus"] == "passed";
    if let Some(ack) = input.get("acknowledgement") {
        ensure(
            eligible && *ack == key,
            "Stale or inapplicable reviewer acknowledgement",
        )?;
        local["status"] = json!("passed");
        local["acknowledged"] = json!(true);
    }
    let status = if sender["status"] != "reproduced" {
        sender["status"].clone()
    } else if matches!(
        baseline["status"].as_str(),
        Some("unresolved" | "incompatible")
    ) {
        baseline["status"].clone()
    } else {
        local["status"].clone()
    };
    let mut report = json!({"version":1,"status":status,"referenceHash":hash,"candidateHash":local["projectHash"],"configuration":bundle::config()});
    if eligible {
        report["reviewHash"] = json!(key);
    }
    report["sender"] = sender;
    report["baseline"] = baseline;
    report["local"] = local;
    check(cancel)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Value {
        let snapshot = parse(include_bytes!("../../../examples/decision-lab.noesis.json")).unwrap();
        json!({"reference":snapshot,"expected":digest(&snapshot),"bundle":include_str!("../../../examples/references/sender.noesis-bundle.json")})
    }
    #[test]
    fn cancellation_and_altered_inputs_do_not_approve() {
        let mut v = request();
        assert!(verify(&v, &AtomicBool::new(true)).is_err());
        v["reference"]["description"] = json!("altered");
        assert!(verify(&v, &AtomicBool::new(false)).is_err());
        let mut v = request();
        v["bundle"] = json!("{\"version\":1,\"version\":2}");
        assert!(verify(&v, &AtomicBool::new(false)).is_err());
    }
    #[test]
    fn names_and_reasons_reject_invisible_and_direction_characters() {
        let snapshot = parse(include_bytes!("../../../examples/decision-lab.noesis.json")).unwrap();
        let hash = digest(&snapshot);
        let mut db = Connection::open_in_memory().unwrap();
        let cancel = AtomicBool::new(false);
        for (name, reason) in [
            ("Release\u{200b}", "zero-width lookalike"),
            ("Safe\u{202e}esaeler", "direction override"),
            ("Release", "reason\u{2028}second line"),
            ("Release\u{2066}", "isolate"),
            ("Release", "soft\u{ad}hyphen"),
        ] {
            let request =
                json!({"project":snapshot,"expected":hash,"prior":0,"name":name,"reason":reason});
            let error = accept(&mut db, &request, &cancel).unwrap_err();
            assert_eq!(error.phase, "reference", "{name:?} {reason:?}");
        }
    }
    #[test]
    fn completed_proofs_are_scoped_to_ordered_solver_inputs() {
        let mut p = crate::analysis::Proofs::default();
        let key = json!(["source","baseline",{"invariants":[]}]);
        let pending = json!({"status":"unresolved"});
        assert_eq!(p.solve(&key, || Ok(pending.clone())).unwrap(), pending);
        let done = json!({"status":"complete"});
        assert_eq!(p.solve(&key, || Ok(done.clone())).unwrap(), done);
        assert_eq!(p.solve(&key, || panic!("recomputed")).unwrap(), done);
        for other in [
            json!(["baseline","source",{"invariants":[]}]),
            json!(["source","baseline",{"invariants":[1]}]),
        ] {
            assert_eq!(p.solve(other, || Ok(pending.clone())).unwrap(), pending);
        }
    }
}
