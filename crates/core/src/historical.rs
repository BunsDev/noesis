//! Compare immutable projects. New assumptions never filter the earlier cases.
use crate::{Diagnostic, Result, analysis, ensure, ledger::digest, project};
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn named<'a>(p: &'a Value, name: &Value) -> Option<&'a Value> {
    list(&p["programs"]).iter().find(|x| x["name"] == *name)
}
fn cancelled(cancel: &AtomicBool) -> Result<()> {
    ensure(
        !cancel.load(Ordering::Relaxed),
        "Historical review cancelled",
    )
}

fn status(a: &Value, r: &Value) -> &'static str {
    match a["status"].as_str() {
        Some("incompatible") => return "incompatible",
        Some("contradictory") => return "failed",
        Some("complete") => {}
        _ => return "unresolved",
    }
    if r["inapplicable"] != 0 {
        return "incompatible";
    }
    if r["failed"] != 0
        || list(&a["historicalInvariants"])
            .iter()
            .any(|item| item["status"] != "proved")
    {
        return "failed";
    }
    if r["total"] == 0 {
        return "empty";
    }
    if a["comparison"] != "equivalent"
        || a["unrestricted"] != "equivalent"
        || a["domain"] != "equivalent"
        || list(&a["predicates"])
            .iter()
            .any(|p| p["change"] != "equivalent")
        || list(&r["cases"]).iter().any(|c| {
            c["change"] != "unchanged" || c["before"] != c["actual"] || c["evidenceChanged"] == true
        })
    {
        return "review";
    }
    "passed"
}

const PRIORITY: [&str; 6] = [
    "unresolved",
    "incompatible",
    "failed",
    "empty",
    "review",
    "passed",
];
fn rank(s: &Value) -> usize {
    PRIORITY.iter().position(|x| s == x).unwrap_or(0)
}

fn pair_hash(previous: &str, current: &Value) -> String {
    digest(&json!(["noesis/history/1", previous, current]))
}

pub(crate) fn compare(
    old: &Value,
    new: &Value,
    ack: Option<&Value>,
    cancel: &AtomicBool,
) -> Result<Value> {
    let start = Instant::now();
    project::validate(old, cancel)?;
    cancelled(cancel)?;
    let mut current = project::review_snapshot(new, true, cancel)?;
    let previous_hash = digest(old);
    let comparison = pair_hash(&previous_hash, &current["projectHash"]);

    if let Some(value) = ack {
        ensure(
            value == &comparison,
            "Stale acknowledgement. Compare the current snapshots again.",
        )?;
    }
    let mut programs = Vec::new();
    let mut proofs = analysis::Proofs::default();
    for prior in list(&old["programs"]) {
        cancelled(cancel)?;
        let name = &prior["name"];
        let Some(candidate) = named(new, name) else {
            programs.push(json!({"name":name,"change":"removed","status":"incompatible","reason":"Previous program missing. Its obligations cannot be replayed.","lostCases":list(&prior["cases"]).len(),"lostPolicy":prior["policy"]}));
            continue;
        };
        let replay = project::historical_cases(prior, candidate, cancel)?;
        cancelled(cancel)?;
        let analysis = if start.elapsed() >= Duration::from_secs(30) {
            json!({"status":"unresolved","reason":"Historical review exceeded its budget","historicalInvariants":[],"predicates":[],"witnesses":[]})
        } else {
            // Historical analysis consumes exactly these inputs in this order.
            proofs.solve(
                [
                    &prior["source"],
                    &prior["policy"],
                    &candidate["source"],
                    &candidate["policy"],
                ],
                || analysis::historical(prior, candidate),
            )?
        };
        let live = named(&current, name).expect("validated program");
        let mut historical = status(&analysis, &replay);
        // A saved intent hash can be the only thing that turns a pending baseline
        // change into a pass, so a new one is itself a change to review.
        let accepted_changed = prior["accepted"] != candidate["accepted"];
        if historical == "passed"
            && (prior["baseline"] != candidate["baseline"]
                || accepted_changed && live["accepted"] == true)
        {
            historical = "review";
        }
        let mut row = json!({"name":name,"change":"matched","sourceChanged":prior["source"]!=candidate["source"],"baselineChanged":prior["baseline"]!=candidate["baseline"],"acceptedChanged":accepted_changed,"status":historical,"currentStatus":live["status"],"changeHash":live["changeHash"]});
        if rank(&live["status"]) < rank(&row["status"]) {
            row["status"] = live["status"].clone();
        }
        row["analysis"] = analysis;
        row["replay"] = replay;
        programs.push(row);
    }
    for item in list(&current["programs"]) {
        if named(old, &item["name"]).is_none() {
            let status = if item["status"] == "passed" {
                json!("review")
            } else {
                item["status"].clone()
            };
            programs.push(json!({"name":item["name"],"change":"added","currentStatus":item["status"],"status":status}));
        }
    }
    cancelled(cancel)?;
    programs.sort_by_key(|row| rank(&row["status"]));
    let mut overall = PRIORITY[rank(&programs[0]["status"])];
    let acknowledged = ack.is_some() && overall == "review" && current["status"] == "passed";
    if acknowledged {
        overall = "passed";
    }
    let mut report = json!({"version":1,"previousHash":previous_hash,"projectHash":current["projectHash"],"comparisonHash":comparison,"status":overall,"currentStatus":current["status"],"acknowledged":acknowledged});
    report["programs"] = Value::Array(programs);
    // Retain diagnostics for failed current obligations without copying every
    // successful case into a second report.
    let issues = current["programs"].as_array_mut().unwrap();
    issues.retain(|p| p["status"] != "passed");
    report["currentIssues"] = current["programs"].take();
    Ok(report)
}

pub fn dispatch<'a>(op: &str, input: &'a Value, cancel: &AtomicBool) -> Result<Value> {
    cancelled(cancel)?;
    let keys: &[&str] = match op {
        "historicalReview" => &["previous", "project", "acknowledgement"],
        "historicalCapture" => &[
            "previous",
            "project",
            "program",
            "comparisonHash",
            "evidence",
            "name",
            "expect",
        ],
        _ => return Err(Diagnostic::new("history", "Unknown historical operation")),
    };
    let object = input
        .as_object()
        .ok_or_else(|| Diagnostic::new("history", "Expected snapshot request"))?;
    for key in object.keys() {
        ensure(
            keys.contains(&key.as_str()),
            format!("Unexpected historical field {key}"),
        )?;
    }
    if op == "historicalReview" {
        return compare(
            &input["previous"],
            &input["project"],
            input.get("acknowledgement"),
            cancel,
        );
    }
    let old = &input["previous"];
    let new = &input["project"];
    project::validate(old, cancel)?;
    project::validate(new, cancel)?;
    let hash = pair_hash(&digest(old), &json!(digest(new)));
    ensure(
        input["comparisonHash"] == hash,
        "Stale capture. Compare the current snapshots again.",
    )?;
    let selected = |snapshot: &'a Value| {
        named(snapshot, &input["program"])
            .ok_or_else(|| Diagnostic::new("history", "Capture needs two matching programs"))
    };
    let prior = selected(old)?;
    let candidate = selected(new)?;
    let evidence = &input["evidence"];
    let concrete = list(&prior["cases"])
        .iter()
        .any(|c| c["evidence"] == *evidence)
        && list(&project::historical_cases(prior, candidate, cancel)?["cases"])
            .iter()
            .any(|c| c["evidence"] == *evidence && !c["actual"].is_null());
    ensure(
        concrete
            || (evidence["revision"] == "analysis-1"
                && analysis::distinguishes(prior, candidate, evidence)?),
        "Evidence does not demonstrate a historical difference. Refresh the review.",
    )?;
    let kind = format!("history {hash}");
    let request = json!({"project":new,"program":input["program"],"changeHash":project::change_hash(candidate)?,"name":input["name"],"expect":input["expect"],"evidence":evidence,"kind":kind});
    project::dispatch_with_cancel("projectCapture", &request, cancel)
}
