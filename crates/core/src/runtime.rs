use crate::{
    Diagnostic, Result,
    compiler::{Worker, compile},
    ensure,
    language::{Scalar, bind},
    ledger::{Ledger, attempt_digest, digest, missing, receipt_digest, sha, valid_id},
    prepared::{Prepared, prepare},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

const ENGINE: &str = "noesis/0.1";
fn stamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
pub fn source(v: &Value) -> Result<&str> {
    v["source"]
        .as_str()
        .ok_or_else(|| Diagnostic::new("source", "Expected up to 32 KiB of Noesis source"))
}
#[derive(Serialize)]
pub struct Plan {
    #[serde(serialize_with = "serialize_program")]
    pub program: Arc<Prepared>,
    pub values: Vec<Scalar>,
    pub snapshot: Value,
}
fn serialize_program<S: serde::Serializer>(
    program: &Prepared,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    program.serialize(serializer)
}

// Keep insertion order identical to legacy receipts, including each rule's line.
fn template(program: &Prepared) -> Value {
    let beliefs: Vec<_> = program
        .beliefs
        .iter()
        .map(|b| {
            let mut item = json!({"name":b.name,"value":null});
            if let Value::Object(rule) = json!(b.predicate.rule) {
                item.as_object_mut().unwrap().extend(rule);
            }
            item
        })
        .collect();
    let fields: Vec<_> = program
        .view
        .fields
        .iter()
        .map(|f| json!({"name":f.name,"label":f.label,"value":null}))
        .collect();
    let rules: Vec<_> = program
        .checks
        .iter()
        .map(|c| {
            let mut item = json!({"label":c.label});
            if let Value::Object(rule) = json!(c.predicate.rule) {
                item.as_object_mut().unwrap().extend(rule);
            }
            item
        })
        .collect();
    json!({"engine":ENGINE,"familiar":program.familiar,"intent":program.intent,"sourceHash":program.hash,
        "evidenceHash":null,"evidence":null,"beliefs":beliefs,"view":{"title":program.view.title,"fields":fields},
        "guard":{"rule":program.when.rule.rule,"depends":program.when.rule.depends,"value":null},"rules":rules})
}

pub fn plan(source: &str, input: &Value) -> Result<Plan> {
    let program = prepare(source)?;
    let (evidence, mut values) = bind(&program, input)?;
    let mut snapshot = program.template.get_or_init(|| template(&program)).clone();
    for (i, b) in program.beliefs.iter().enumerate() {
        let value = b.predicate.node.eval(&values);
        values.push(value);
        snapshot["beliefs"][i]["value"] = json!(value);
    }
    snapshot["guard"]["value"] = json!(program.when.node.eval(&values));
    for (i, slot) in program.fields.iter().enumerate() {
        snapshot["view"]["fields"][i]["value"] = json!(values[*slot]);
    }
    snapshot["evidenceHash"] = json!(digest(&evidence));
    snapshot["evidence"] = evidence;
    Ok(Plan {
        program,
        values,
        snapshot,
    })
}
pub fn valid_model(model: &str) -> bool {
    (1..=96).contains(&model.len())
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.:/-".contains(c))
}
pub fn proposal(snapshot: &Value, suggestion: &Value) -> Result<Value> {
    if suggestion.is_null() {
        return Ok(
            json!({"by":"rule","action":if snapshot["guard"]["value"]==true{"assess"}else{"abstain"}}),
        );
    }
    let by = suggestion["by"].as_str().unwrap_or_default();
    ensure(
        matches!(suggestion["action"].as_str(), Some("assess" | "abstain"))
            && by.strip_prefix("ollama:").is_some_and(valid_model),
        "Invalid model proposal",
    )?;
    ensure(
        suggestion["sourceHash"] == snapshot["sourceHash"]
            && suggestion["evidenceHash"] == snapshot["evidenceHash"],
        "Model proposal does not match this source and evidence",
    )?;
    Ok(json!({"by":by,"action":suggestion["action"]}))
}

fn request_key(r: &Value) -> String {
    digest(&json!([
        ENGINE,
        r["sourceHash"],
        r["evidenceHash"],
        r["parent"],
        r["granted"],
        r["proposal"]
    ]))
}
fn before_dispatch(a: &Value) -> Option<(&'static str, &'static str)> {
    if a["guard"]["value"] != true {
        Some(("skipped", "The program condition is false."))
    } else if a["proposal"]["action"] == "abstain" {
        Some(("skipped", "The model abstained."))
    } else if a["granted"] != true {
        Some(("denied", "The host did not grant assess for this attempt."))
    } else {
        None
    }
}
const BLOCKED: (&str, &str) = (
    "blocked",
    "WebAssembly isolation is unavailable. No fallback was used.",
);
const UNKNOWN: (&str, &str) = (
    "unknown",
    "Worker completion could not be verified. No automatic retry.",
);
fn reference(plan: &Plan) -> Vec<bool> {
    plan.program
        .checks
        .iter()
        .map(|c| c.predicate.node.eval(&plan.values) == Scalar::Bool(true))
        .collect()
}
fn checks(snapshot: &Value, results: &[bool]) -> Value {
    let mut rules = snapshot["rules"].clone();
    for (i, passed) in results.iter().enumerate() {
        rules[i]["passed"] = json!(passed);
    }
    rules
}
fn outcome(results: &[bool]) -> (&'static str, String) {
    let failures = results.iter().filter(|&&v| !v).count();
    if failures == 0 {
        ("passed", "All declared checks passed.".into())
    } else {
        (
            "failed",
            format!("{failures} of {} checks failed.", results.len()),
        )
    }
}

pub fn run(db: &Ledger, req: &Value) -> Result<Value> {
    dispatch(db, req, Prepared::worker, Worker::execute)
}

fn dispatch(
    db: &Ledger,
    req: &Value,
    prepare: impl FnOnce(&Prepared) -> Result<Worker>,
    execute: impl FnOnce(&mut Worker, &[Scalar]) -> Result<Vec<bool>>,
) -> Result<Value> {
    let id = req
        .get("id")
        .cloned()
        .unwrap_or_else(|| json!(Uuid::new_v4().to_string()));
    let id = id.as_str().unwrap_or_default();
    ensure(valid_id(id), "Invalid attempt ID")?;
    let granted = req.get("granted").unwrap_or(&Value::Bool(false));
    ensure(granted.is_boolean(), "Grant must be explicit")?;
    let source = source(req)?;
    let mut plan = plan(source, &req["evidence"])?;
    let snapshot = &plan.snapshot;
    let proposal = proposal(snapshot, &req["suggestion"])?;
    let parent = &req["parent"];
    if !parent.is_null() {
        let old = db
            .get(parent.as_str().unwrap_or_default())?
            .unwrap_or_default();
        ensure(
            old["sourceHash"] == snapshot["sourceHash"],
            "Fork must preserve an existing program",
        )?;
        ensure(
            old["receipt"]["status"] != "unknown",
            "Resolve the missing receipt before forking this attempt",
        )?;
    }
    let mut a = json!({"id":id,"key":null,"parent":parent,"createdAt":stamp(),"source":source});
    if let Value::Object(fields) = plan.snapshot.take() {
        a.as_object_mut().unwrap().extend(fields);
    }
    a["proposal"] = proposal;
    a["granted"] = granted.clone();
    a["sandbox"] = json!({"backend":"wasm","moduleHash":null,"imports":null});
    let key = request_key(&a);
    a["key"] = json!(key);
    let prior = |old: Value| -> Result<Value> {
        ensure(
            old["key"] == key,
            "Attempt ID already belongs to a different request",
        )?;
        Ok(old)
    };
    if let Some(old) = db.get(id)? {
        return prior(old);
    }
    let mut decision = before_dispatch(&a);
    let mut worker = None;
    if decision.is_none() {
        match prepare(&plan.program) {
            Ok(w) => {
                a["sandbox"]["moduleHash"] = json!(sha(&w.bytes));
                a["sandbox"]["imports"] = json!(0);
                worker = Some(w);
            }
            Err(_) => decision = Some(BLOCKED),
        }
    }
    let Some(hash) = db.reserve(&a)? else {
        return prior(db.require(id)?);
    };
    let started = worker.is_some();
    let mut results = json!([]);
    let (status, reason) = if let Some(mut w) = worker {
        match execute(&mut w, &plan.values) {
            Ok(v) if v == reference(&plan) => {
                results = checks(&a, &v);
                outcome(&v)
            }
            _ => (UNKNOWN.0, UNKNOWN.1.to_owned()),
        }
    } else {
        let (status, reason) = decision.expect("non-executing decision");
        (status, reason.to_owned())
    };
    db.finish_reserved(Some(id),&hash,&json!({"status":status,"reason":reason,"started":started,"checks":results,"finishedAt":stamp()}))?;
    db.require(id)
}

pub fn verify(r: &Value) -> Result<Value> {
    ensure(r["engine"] == ENGINE, "Unsupported engine version")?;
    let Some(hash) = r["attemptHash"]
        .as_str()
        .filter(|h| *h == attempt_digest(r))
    else {
        return Err(Diagnostic::new("validation", "Attempt digest mismatch"));
    };
    let receipt = &r["receipt"];
    if r["receiptHash"].is_null() {
        ensure(
            r.get("receiptHash").is_some() && receipt == &missing(),
            "Missing receipt",
        )?;
    } else {
        ensure(
            r["receiptHash"] == receipt_digest(hash, receipt),
            "Receipt digest mismatch",
        )?;
    }
    ensure(
        r["id"].as_str().is_some_and(valid_id)
            && r["granted"].is_boolean()
            && (r["parent"].is_null() || r["parent"].as_str().is_some_and(valid_id))
            && r["parent"] != r["id"],
        "Invalid attempt",
    )?;
    ensure(r["key"] == request_key(r), "Request key mismatch")?;
    let p = plan(source(r)?, &r["evidence"])?;
    for (k, v) in p.snapshot.as_object().unwrap() {
        if !snapshot_eq(v, &r[k]) {
            return Err(Diagnostic::new(
                "validation",
                format!("Snapshot mismatch at {k}"),
            ));
        }
    }
    let suggestion = if r["proposal"]["by"] == "rule" {
        Value::Null
    } else {
        json!({"by":r["proposal"]["by"],"action":r["proposal"]["action"],"sourceHash":r["sourceHash"],"evidenceHash":r["evidenceHash"]})
    };
    ensure(
        snapshot_eq(&proposal(&p.snapshot, &suggestion)?, &r["proposal"]),
        "Proposal mismatch",
    )?;
    let status = &receipt["status"];
    if status == "unknown" {
        return Ok(json!({"verified":false,"status":status,"id":r["id"]}));
    }
    if receipt["started"] == true {
        ensure(
            r["sandbox"]["backend"] == "wasm"
                && r["sandbox"]["imports"] == 0
                && r["sandbox"]["moduleHash"] == sha(compile(&p.program)),
            "Module mismatch",
        )?;
        let values = reference(&p);
        ensure(
            before_dispatch(r).is_none()
                && snapshot_eq(&checks(&p.snapshot, &values), &receipt["checks"])
                && *status == outcome(&values).0,
            "Assessment mismatch",
        )?;
    } else {
        ensure(
            receipt["started"] == false
                && *status == before_dispatch(r).unwrap_or(BLOCKED).0
                && receipt["checks"] == json!([]),
            "Decision mismatch",
        )?;
    }
    Ok(json!({"verified":true,"status":status,"id":r["id"]}))
}
fn snapshot_eq(a: &Value, b: &Value) -> bool {
    // The left side is always generated by this runtime. Neither its fixed keys
    // nor identifiers can be array-index keys. Compare in canonical insertion order.
    match (a, b) {
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|((k, x), (l, y))| k == l && snapshot_eq(x, y))
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(x, y)| snapshot_eq(x, y))
        }
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}
pub fn compare(a: &Value, b: &Value) -> Result<Value> {
    ensure(
        a["sourceHash"] == b["sourceHash"] && a["sourceHash"].is_string(),
        "A comparison requires the same program",
    )?;
    let invalid = || Diagnostic::new("comparison", "Invalid record");
    let mut facts = vec![];
    for (k, v) in a["evidence"]["facts"].as_object().ok_or_else(invalid)? {
        let to = &b["evidence"]["facts"][k];
        if v != to {
            facts.push(json!({"name":k,"from":v,"to":to}))
        }
    }
    let mut beliefs = vec![];
    for (i, v) in a["beliefs"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .enumerate()
    {
        let to = &b["beliefs"][i]["value"];
        if v["value"] != *to {
            beliefs.push(json!({"name":v["name"],"from":v["value"],"to":to}))
        }
    }
    let mut changes = vec![];
    for (i, r) in a["rules"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .enumerate()
    {
        let from = &a["receipt"]["checks"][i]["passed"];
        let to = &b["receipt"]["checks"][i]["passed"];
        if from != to {
            changes.push(json!({"name":r["label"],"from":from,"to":to}))
        }
    }
    Ok(
        json!({"facts":facts,"beliefs":beliefs,"revision":[a["evidence"]["revision"],b["evidence"]["revision"]],
        "status":[a["receipt"]["status"],b["receipt"]["status"]],"grant":[a["granted"],b["granted"]],
        "planner":[a["proposal"]["by"],b["proposal"]["by"]],"proposal":[a["proposal"]["action"],b["proposal"]["action"]],"checks":changes}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    fn request() -> Value {
        json!({"id":"base","source":include_str!("../../../examples/patch.noe"),"evidence":serde_json::from_str::<Value>(include_str!("../../../examples/patch.json")).unwrap(),"granted":true})
    }
    #[test]
    fn verification_respects_key_order_and_javascript_numbers() {
        let db = Ledger::open(":memory:").unwrap();
        let mut r = run(&db, &request()).unwrap();
        r["evidence"]["facts"]["total"] = json!(12.0);
        assert_eq!(verify(&r).unwrap()["verified"], true);
        let facts = r["evidence"]["facts"].as_object_mut().unwrap();
        let first = facts.shift_remove("total").unwrap();
        facts.insert("total".to_owned(), first);
        r["attemptHash"] = json!(attempt_digest(&r));
        r["receiptHash"] = json!(receipt_digest(
            r["attemptHash"].as_str().unwrap(),
            &r["receipt"]
        ));
        assert_eq!(
            verify(&r).unwrap_err().message,
            "Snapshot mismatch at evidence"
        );
    }
    #[test]
    fn legacy() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../fixtures/legacy.json")).unwrap();
        for record in fixture["records"].as_array().unwrap() {
            assert_eq!(verify(record).unwrap()["verified"], true);
        }
    }
    #[test]
    fn no_unauthorized_work() {
        let db = Ledger::open(":memory:").unwrap();
        let mut req = request();
        for status in ["denied", "skipped"] {
            req["id"] = json!(status);
            req["granted"] = json!(status == "skipped");
            if status == "skipped" {
                req["evidence"]["facts"]["total"] = json!(0)
            }
            let r = dispatch(&db, &req, |_| panic!(), |_, _| panic!()).unwrap();
            assert_eq!(verify(&r).unwrap()["status"], status);
        }
    }
    #[test]
    fn preparation_and_worker_failures() {
        let db = Ledger::open(":memory:").unwrap();
        let mut req = request();
        let r = dispatch(
            &db,
            &req,
            |_| Err(Diagnostic::new("validation", "unavailable")),
            |_, _| panic!(),
        )
        .unwrap();
        assert_eq!(verify(&r).unwrap()["status"], "blocked");
        for (i, result) in [
            Ok(vec![]),
            Ok(vec![true, false, true]),
            Err(Diagnostic::new("execution", "lost")),
        ]
        .into_iter()
        .enumerate()
        {
            req["id"] = json!(format!("bad{i}"));
            let r = dispatch(&db, &req, Prepared::worker, |_, _| result).unwrap();
            assert_eq!(r["receipt"]["started"], true);
            assert_eq!(verify(&r).unwrap()["verified"], false);
            let mut fork = request();
            fork["parent"] = r["id"].clone();
            assert!(run(&db, &fork).unwrap_err().message.contains("receipt"));
        }
    }
    #[test]
    fn contention_and_interruption() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite");
        let path = path.to_str().unwrap();
        let db = Ledger::open(path).unwrap();
        let other = Ledger::open(path).unwrap();
        let mut req = request();
        let r = dispatch(&db, &req, Prepared::worker, |w, args| {
            let seen = dispatch(&other, &req, |_| panic!(), |_, _| panic!())?;
            assert_eq!(seen["receipt"], missing());
            w.execute(args)
        })
        .unwrap();
        assert_eq!(other.require("base").unwrap(), r);
        drop(other);
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("CREATE TRIGGER full_disk BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT,'disk failure'); END;").unwrap();
        req["id"] = json!("crash");
        assert!(run(&db, &req).unwrap_err().message.contains("disk failure"));
        drop(db);
        drop(conn);
        let reopened = Ledger::open(path).unwrap();
        let record = run(&reopened, &req).unwrap();
        assert_eq!(record["receipt"], missing());
        assert_eq!(verify(&record).unwrap()["verified"], false);
        assert_eq!(reopened.list(50).unwrap().len(), 2);
    }
}

#[cfg(test)]
#[path = "../benches/decision/mod.rs"]
mod bench;
