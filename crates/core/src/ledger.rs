use crate::{Diagnostic, Result, ensure, language::valid_label};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, path::Path};

pub fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// JSON.stringify enumerates array-index keys first, then names in insertion order.
// Schema-valid evidence uses only named properties and finite i32 numbers.
pub fn canonical(value: &Value) -> String {
    fn write(v: &Value, out: &mut String) {
        match v {
            Value::Object(m) => {
                out.push('{');
                let mut entries: Vec<_> = m.iter().collect();
                entries.sort_by_key(|(k, _)| {
                    k.parse::<u32>()
                        .ok()
                        .filter(|n| n.to_string() == **k)
                        .unwrap_or(u32::MAX)
                });
                for (i, (key, value)) in entries.into_iter().enumerate() {
                    if i > 0 {
                        out.push(',')
                    }
                    out.push_str(&serde_json::to_string(key).unwrap());
                    out.push(':');
                    write(value, out);
                }
                out.push('}');
            }
            Value::Array(a) => {
                out.push('[');
                for (i, item) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',')
                    }
                    write(item, out);
                }
                out.push(']');
            }
            Value::Number(n) => out.push_str(ryu_js::Buffer::new().format(n.as_f64().unwrap())),
            _ => out.push_str(&v.to_string()),
        }
    }
    let mut out = String::new();
    write(value, &mut out);
    out
}
pub fn digest(v: &Value) -> String {
    sha(canonical(v))
}
pub fn valid_id(s: &str) -> bool {
    valid_label(s, 64, "_-")
}

impl From<rusqlite::Error> for Diagnostic {
    fn from(e: rusqlite::Error) -> Self {
        Self::new("storage", e)
    }
}

pub struct Ledger(Connection);
pub fn default_path() -> String {
    std::env::var("NOESIS_DB")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| ".noesis/ledger.sqlite".into())
}
pub fn missing() -> Value {
    json!({"status":"unknown","reason":"No final receipt. Check the original attempt before starting another.","started":null,"checks":[],"finishedAt":null})
}
impl Ledger {
    pub fn open(path: &str) -> Result<Self> {
        if path != ":memory:"
            && let Some(dir) = Path::new(path).parent()
        {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(|e| Diagnostic::new("storage", e))?;
        }
        let mut db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA busy_timeout=3000; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;",
        )?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure(matches!(version, 0 | 1), "Unsupported ledger schema")?;
        let tables: i64 = tx.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            [],
            |r| r.get(0),
        )?;
        if tables == 0 && version == 0 {
            tx.execute_batch("CREATE TABLE attempts(seq INTEGER PRIMARY KEY,id TEXT NOT NULL UNIQUE,body TEXT NOT NULL,hash TEXT NOT NULL) STRICT;
            CREATE TABLE receipts(id TEXT PRIMARY KEY REFERENCES attempts(id),body TEXT NOT NULL,hash TEXT NOT NULL) STRICT;")?;
        } else {
            ensure(tables == 2, "Unexpected ledger tables")?;
            tx.prepare("SELECT a.seq,a.id,a.body,a.hash,r.id,r.body,r.hash FROM attempts a LEFT JOIN receipts r USING(id)")?;
        }
        for table in ["attempts", "receipts"] {
            for op in ["UPDATE", "DELETE"] {
                tx.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS no_{op}_{table} BEFORE {op} ON {table} BEGIN SELECT RAISE(ABORT,'Append-only ledger'); END"))?;
            }
        }
        if version == 0 {
            tx.pragma_update(None, "user_version", 1)?;
        }
        tx.commit()?;
        Ok(Self(db))
    }
    // Each INSERT commits independently. Never hold a transaction across execution.
    pub fn begin(&self, a: &Value) -> Result<bool> {
        let body = canonical(a);
        let id = a["id"].as_str().unwrap_or_default();
        ensure(valid_id(id), "Invalid attempt ID")?;
        Ok(self.0.execute(
            "INSERT INTO attempts(id,body,hash) VALUES (?,?,?) ON CONFLICT(id) DO NOTHING",
            params![id, body, sha(&body)],
        )? == 1)
    }
    pub fn finish(&self, a: &Value, r: &Value) -> Result<()> {
        self.0.execute(
            "INSERT INTO receipts(id,body,hash) VALUES (?,?,?)",
            params![
                a["id"].as_str(),
                canonical(r),
                digest(&json!([digest(a), r]))
            ],
        )?;
        Ok(())
    }
    pub fn get(&self, id: &str) -> Result<Option<Value>> {
        ensure(valid_id(id), "Invalid attempt ID")?;
        let row=self.0.prepare_cached("SELECT a.body,a.hash,r.body,r.hash FROM attempts a LEFT JOIN receipts r USING(id) WHERE a.id=?")?
            .query_row([id],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,Option<String>>(2)?,row.get::<_,Option<String>>(3)?))).optional()?;
        let Some((body, hash, result, receipt_hash)) = row else {
            return Ok(None);
        };
        let mut a: Value = serde_json::from_str(&body)
            .map_err(|_| Diagnostic::new("storage", "Invalid attempt JSON"))?;
        ensure(
            a["id"] == id && sha(&body) == hash,
            "Attempt integrity check failed",
        )?;
        let receipt = if let Some(s) = result {
            checked_receipt(&s, &hash, receipt_hash.clone())?
        } else {
            missing()
        };
        a["receipt"] = receipt;
        a["attemptHash"] = json!(hash);
        a["receiptHash"] = json!(receipt_hash);
        Ok(Some(a))
    }
    pub fn require(&self, id: &str) -> Result<Value> {
        self.get(id)?
            .ok_or_else(|| Diagnostic::new("storage", "No such attempt"))
    }
    pub fn list(&self, limit: u32) -> Result<Vec<Value>> {
        ensure((1..=100).contains(&limit), "Invalid history limit")?;
        // A single read snapshot. Deserialize just the header, but still check
        // both bodies and the receipt linkage before projecting any history fields.
        #[derive(serde::Deserialize)]
        struct Header {
            id: String,
            parent: Option<String>,
            view: Title,
            familiar: String,
            evidence: Revision,
            #[serde(rename = "createdAt")]
            created_at: String,
        }
        #[derive(serde::Deserialize)]
        struct Title {
            title: String,
        }
        #[derive(serde::Deserialize)]
        struct Revision {
            revision: String,
        }
        let mut stmt=self.0.prepare("SELECT a.id,a.body,a.hash,r.body,r.hash FROM attempts a LEFT JOIN receipts r USING(id) ORDER BY a.seq DESC LIMIT ?")?;
        let mut rows = stmt.query([limit])?;
        let mut results = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let body: String = row.get(1)?;
            let hash: String = row.get(2)?;
            let a: Header = serde_json::from_str(&body)
                .map_err(|_| Diagnostic::new("storage", "Invalid attempt JSON"))?;
            ensure(
                valid_id(&id) && a.id == id && sha(&body) == hash,
                "Attempt integrity check failed",
            )?;
            let status = if let Some(s) = row.get::<_, Option<String>>(3)? {
                let r = checked_receipt(&s, &hash, row.get(4)?)?;
                r["status"].clone()
            } else {
                json!("unknown")
            };
            results.push(json!({"id":id,"parent":a.parent,"title":a.view.title,"familiar":a.familiar,"revision":a.evidence.revision,"status":status,"createdAt":a.created_at}));
        }
        Ok(results)
    }
}

fn checked_receipt(body: &str, hash: &str, expected: Option<String>) -> Result<Value> {
    let r: Value = serde_json::from_str(body)
        .map_err(|_| Diagnostic::new("storage", "Invalid receipt JSON"))?;
    ensure(
        expected == Some(digest(&json!([hash, r]))),
        "Receipt integrity check failed",
    )?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn js_stringify_vectors() {
        let cases: Value =
            serde_json::from_str(include_str!("../../../fixtures/canonical.json")).unwrap();
        for v in cases.as_array().unwrap() {
            assert_eq!(
                canonical(&serde_json::from_str(v["input"].as_str().unwrap()).unwrap()),
                v["expected"]
            );
        }
    }
    #[test]
    fn refuses_future_versions_without_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("future.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA user_version=2").unwrap();
        assert!(Ledger::open(path.to_str().unwrap()).is_err());
        assert_eq!(
            conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row
                .get::<_, i32>(0))
                .unwrap(),
            0
        );
    }
}
