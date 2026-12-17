//! Portable authoring artifacts. Inspection never executes a solver or trusts a verdict.
use crate::{
    Diagnostic, Result, analysis, ensure, historical, json::parse, ledger::digest, project,
    solver::Solver,
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
const ENGINE: &str = env!("CARGO_PKG_VERSION");
const MAX: usize = 96 * 1024 * 1024;
const FIELDS: &[&str] = &[
    "version",
    "engine",
    "solver",
    "configuration",
    "project",
    "previous",
    "acknowledgement",
    "claim",
    "identities",
    "contentHash",
];
// Bound serialized output without allocating another full-size document.
fn within_limit(v: &Value, pretty: bool) -> bool {
    struct Budget(usize);
    impl std::io::Write for Budget {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self
                .0
                .checked_sub(bytes.len())
                .ok_or_else(|| std::io::Error::other("Size limit"))?;
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    if pretty {
        serde_json::to_writer_pretty(Budget(MAX - 1), v).is_ok()
    } else {
        serde_json::to_writer(Budget(MAX), v).is_ok()
    }
}
pub(crate) fn config() -> Value {
    json!({"semantics":"noesis/1","queriesMs":1500,"sessionMs":5000,"solverMiB":256,"projectSeconds":15,"historySeconds":30})
}
fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn named<'a>(p: &'a Value, n: &Value) -> Option<&'a Value> {
    rows(&p["programs"]).iter().find(|x| x["name"] == *n)
}
fn check(cancel: &AtomicBool) -> Result<()> {
    ensure(
        !cancel.load(Ordering::Relaxed),
        "Bundle verification cancelled",
    )
}
pub(crate) fn keys(v: &Value, allowed: &[&str]) -> Result<()> {
    let o = v
        .as_object()
        .ok_or_else(|| Diagnostic::new("bundle", "Expected a bundle object"))?;
    for key in o.keys() {
        ensure(
            allowed.contains(&key.as_str()),
            format!("Unexpected bundle field {key}"),
        )?;
    }
    Ok(())
}
fn example(name: &Value) -> Result<Value> {
    parse(match name.as_str() {
        Some("patch") => include_bytes!("../../../examples/bundles/patch.noesis-bundle.json"),
        Some("reply") => include_bytes!("../../../examples/bundles/reply.noesis-bundle.json"),
        Some("tightening") => {
            include_bytes!("../../../examples/bundles/tightening.noesis-bundle.json")
        }
        Some("inconsistent") => {
            include_bytes!("../../../examples/bundles/inconsistent.noesis-bundle.json")
        }
        _ => return Err(Diagnostic::new("bundle", "Unknown bundle example")),
    })
}
fn identities(v: &Value, cancel: &AtomicBool) -> Result<Value> {
    let mut ids = json!({});
    for side in ["previous", "project"] {
        let Some(snapshot) = v.get(side) else {
            continue;
        };
        let mut programs = Vec::new();
        for p in rows(&snapshot["programs"]) {
            check(cancel)?;
            let mut hashes = json!({"name":p["name"]});
            for key in ["source", "baseline", "accepted"] {
                hashes[key] = json!(digest(&p[key]));
            }
            for key in ["assumptions", "invariants"] {
                hashes[key] = json!(digest(&p["policy"][key]));
            }
            let mut cases = Vec::new();
            for case in rows(&p["cases"]) {
                check(cancel)?;
                cases.push(json!({"name":case["name"],"evidence":digest(&case["evidence"]),"expect":digest(&case["expect"]),"origin":digest(&case["origin"])}));
            }
            hashes["cases"] = Value::Array(cases);
            programs.push(hashes);
        }
        ids[side] = Value::Array(programs);
    }
    Ok(ids)
}
// Bind each field in schema order without cloning either snapshot.
fn content_hash(b: &Value) -> String {
    bound_hash(b, |_, _| {})
}
fn bound_hash(b: &Value, mut observe: impl FnMut(&str, &str)) -> String {
    let parts: Vec<_> = FIELDS
        .iter()
        .filter(|k| **k != "contentHash")
        .map(|k| {
            b.get(*k).map(|v| {
                let hash = digest(v);
                observe(k, &hash);
                hash
            })
        })
        .collect();
    digest(&json!(["noesis/bundle/1", parts]))
}
fn compare(v: &Value, ack: Option<&Value>, cancel: &AtomicBool) -> Result<Value> {
    if let Some(old) = v.get("previous") {
        historical::compare(old, &v["project"], ack, cancel)
    } else {
        ensure(ack.is_none(), "Acknowledgement requires two revisions")?;
        project::review_snapshot(&v["project"], false, cancel)
    }
}
fn create(input: &Value, cancel: &AtomicBool) -> Result<Value> {
    keys(input, &["project", "previous", "acknowledgement"])?;
    let claim = compare(input, input.get("acknowledgement"), cancel)?;
    ensure(
        input.get("acknowledgement").is_none() || claim["acknowledged"] == true,
        "Only a pending comparison with passing current checks may be acknowledged",
    )?;
    let mut b =
        json!({"version":1,"engine":ENGINE,"solver":Solver::version(),"configuration":config()});
    for k in ["project", "previous", "acknowledgement"] {
        if let Some(v) = input.get(k) {
            b[k] = v.clone()
        }
    }
    b["claim"] = claim;
    b["identities"] = identities(&b, cancel)?;
    b["contentHash"] = json!(content_hash(&b));
    ensure(
        within_limit(&b, true),
        "Bundle exceeds 96 MiB. Reduce the number of cases.",
    )?;
    check(cancel)?;
    Ok(b)
}
fn issue(code: &str, path: &str, message: &str, action: &str) -> Value {
    json!({"code":code,"path":path,"message":message,"action":action})
}
// Return one path to the first cause rather than flooding the reviewer with derivatives.
fn difference(a: &Value, b: &Value, path: &str, code: &str) -> Option<Value> {
    if a == b {
        return None;
    }
    if let (Some(x), Some(y)) = (a.as_object(), b.as_object()) {
        for (k, v) in x {
            if let Some(w) = y.get(k) {
                if let Some(d) = difference(v, w, &format!("{path}.{k}"), code) {
                    return Some(d);
                }
            } else {
                return Some(issue(
                    code,
                    &format!("{path}.{k}"),
                    "Unexpected field in supplied result",
                    "Check the export and format version",
                ));
            }
        }
        if let Some(k) = y.keys().find(|k| !x.contains_key(*k)) {
            return Some(issue(
                code,
                &format!("{path}.{k}"),
                "Required field is missing",
                "Export again with all evidence",
            ));
        }
    }
    if let (Some(x), Some(y)) = (a.as_array(), b.as_array()) {
        for (i, (v, w)) in x.iter().zip(y).enumerate() {
            let tag = w["name"]
                .as_str()
                .map_or_else(|| i.to_string(), String::from);
            if let Some(d) = difference(v, w, &format!("{path}[{tag}]"), code) {
                return Some(d);
            }
        }
        return difference(
            &json!(x.len()),
            &json!(y.len()),
            &format!("{path}.length"),
            code,
        );
    }
    let mut d = issue(
        code,
        path,
        "Supplied value differs from local computation",
        "Inspect both values and the matching project entry. Recreate the artifact from the intended files.",
    );
    for (k, v) in [("supplied", a), ("computed", b)] {
        if !v.is_object() && !v.is_array() {
            d[k] = v.clone()
        }
    }
    Some(d)
}
fn validate(b: &Value) -> Result<()> {
    ensure(b.get("version").is_some(), "Missing bundle version")?;
    if b["version"] != 1 {
        return Err(Diagnostic::new(
            "incompatible",
            "Unsupported bundle version. Use a compatible Noesis build.",
        ));
    }
    keys(b, FIELDS)?;
    for key in ["engine", "solver", "contentHash"] {
        ensure(
            b[key]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.len() <= 128),
            format!("Missing or invalid {key}"),
        )?;
    }
    for key in ["configuration", "project", "identities", "claim"] {
        ensure(b[key].is_object(), format!("Missing or invalid {key}"))?;
    }
    if let Some(p) = b.get("previous") {
        ensure(p.is_object(), "Invalid earlier snapshot")?;
    }
    if let Some(a) = b.get("acknowledgement") {
        ensure(
            a.is_string() && b.get("previous").is_some(),
            "Invalid acknowledgement",
        )?;
    }
    ensure(b["claim"]["version"] == 1, "Unsupported report version")?;
    ensure(
        b["claim"]["status"].as_str().is_some_and(|x| {
            matches!(
                x,
                "passed" | "failed" | "review" | "incompatible" | "empty" | "unresolved"
            )
        }),
        "Unknown policy status",
    )?;
    ensure(
        b["claim"]["programs"].is_array() && b["claim"]["status"].is_string(),
        "Incomplete supplied report",
    )?;
    Ok(())
}
fn integrity(b: &Value, cancel: &AtomicBool) -> Result<Vec<Value>> {
    let mut issues = vec![];
    let actual = bound_hash(b, |side, hash| {
        let key = match side {
            "project" => "projectHash",
            "previous" => "previousHash",
            _ => return,
        };
        if b["claim"][key] != hash {
            issues.push(issue(
                "snapshot.hash",
                side,
                "Report identifies a different project revision",
                "Check the exact project files and comparison direction",
            ));
        }
    });
    if let Some(d) = difference(
        &b["identities"],
        &identities(b, cancel)?,
        "identities",
        "snapshot.changed",
    ) {
        issues.insert(0, d)
    }
    if b["contentHash"] != actual {
        issues.push(issue(
            "hash.mismatch",
            "contentHash",
            "Artifact contents differ from the recorded digest",
            "Check the original export before relying on this file",
        ))
    }
    Ok(issues)
}

// A solver can choose a different example of the same relation. Check each
// supplied trace locally, then compare only the obligation that selected it.
fn same_obligation(a: &Value, b: &Value) -> bool {
    ["kind", "name", "group"]
        .iter()
        .all(|k| a.get(*k) == b.get(*k))
        && (a["kind"] != "violation" || a.get("newDomain") == b.get("newDomain"))
}
fn replay(
    b: &Value,
    local: &Value,
    partial: bool,
    cancel: &AtomicBool,
    issues: &mut Vec<Value>,
) -> Result<usize> {
    let mut checked = 0;
    // Most models match exactly. Copy only if we need to normalize an alternative.
    let mut supplied = std::borrow::Cow::Borrowed(&b["claim"]);
    for group in ["programs", "currentIssues"] {
        let historical = group == "programs" && b.get("previous").is_some();
        let Some(items) = b["claim"].get(group).and_then(Value::as_array) else {
            continue;
        };
        ensure(items.len() <= 64, "Too many program claims")?;
        for (index, row) in items.iter().enumerate() {
            let name = &row["name"];
            let earlier = if historical {
                named(&b["previous"], name)
            } else {
                None
            };
            let matching = rows(&local[group]).iter().find(|v| v["name"] == *name);
            if partial && let Some(other) = matching {
                let k = if historical { "replay" } else { "cases" };
                if let Some(d) = difference(
                    &row[k],
                    &other[k],
                    &format!("{group}[{name}].{k}"),
                    "case.mismatch",
                ) {
                    issues.push(d);
                }
            }
            let Some(witnesses) = row
                .get("analysis")
                .and_then(|a| a.get("witnesses"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            ensure(witnesses.len() <= 128, "Too many witnesses")?;
            for (i, w) in witnesses.iter().enumerate() {
                check(cancel)?;
                let Some(p) = named(&b["project"], name) else {
                    continue;
                };
                if let Err(e) = analysis::check_witness(earlier, p, w) {
                    let mut d = issue(
                        "witness.invalid",
                        &format!("{group}[{name}].analysis.witnesses[{i}]"),
                        &e.message,
                        "Replay this evidence against the embedded sources and policy",
                    );
                    d["supplied"] = w["evidence"].clone();
                    issues.push(d);
                    return Ok(checked);
                }
                checked += 1;
                if let Some(other) = matching.and_then(|v| v["analysis"]["witnesses"].get(i))
                    && w != other
                    && same_obligation(w, other)
                {
                    supplied.to_mut()[group][index]["analysis"]["witnesses"][i] = other.clone();
                }
            }
        }
    }
    if !partial && let Some(d) = difference(&supplied, local, "claim", "claim.mismatch") {
        issues.push(d)
    }
    Ok(checked)
}
fn verify(b: &Value, mut issues: Vec<Value>, cancel: &AtomicBool) -> Result<Value> {
    let integrity = issues.is_empty();
    let mut local = compare(b, None, cancel)?;
    let paired = b.get("previous").is_some();
    let local_incomplete = local["status"] == "unresolved";
    let partial = local_incomplete || b["claim"]["status"] == "unresolved";
    let objects = rows(&local["programs"]);
    // A concrete failure disproves a claimed pass even when Z3 is absent.
    if partial
        && b["claim"]["status"] == "passed"
        && (local["failed"].as_u64().is_some_and(|n| n > 0)
            || objects
                .iter()
                .any(|row| row["replay"]["failed"].as_u64().is_some_and(|n| n > 0))
            || rows(&local["currentIssues"])
                .iter()
                .any(|p| !rows(&p["cases"]).is_empty()))
    {
        issues.push(issue(
            "case.contradiction",
            "claim.status",
            "The supplied pass conflicts with a failing concrete case",
            "Inspect the failing case and replay its evidence",
        ));
    }
    let pending: Vec<_> = objects
        .iter()
        .filter(|p| p["status"] == "review")
        .map(|p| &p["name"])
        .cloned()
        .collect();
    if let Some(ack) = b.get("acknowledgement") {
        if ack != &local["comparisonHash"]
            || (!partial && (local["status"] != "review" || local["currentStatus"] != "passed"))
        {
            issues.push(issue(
                "acknowledgement.stale",
                "acknowledgement",
                "This acknowledgement cannot apply to the current comparison",
                "Review the exact pair again",
            ));
        } else if !partial {
            local["acknowledged"] = json!(true);
            local["status"] = json!("passed");
        }
    }
    let pending = if local["acknowledged"] == true {
        vec![]
    } else {
        pending
    };
    let witnesses = replay(b, &local, partial, cancel, &mut issues)?;
    // Version 1 semantics and analysis settings are unchanged since 0.5.
    let incompatible = (b["engine"] != ENGINE && b["engine"] != "0.5.0")
        || b["configuration"] != config()
        || local["status"] == "incompatible";
    let mismatch = !issues.is_empty();
    if incompatible {
        issues.push(issue(
            "engine.incompatible",
            "configuration",
            "Engine, analysis configuration or program schemas differ",
            "Use the matching engine and compatible input declarations",
        ))
    }
    if b["claim"]["status"] == "unresolved" {
        issues.push(issue(
            "formal.supplied",
            "claim.status",
            "The supplied analysis was incomplete. Local findings are shown separately.",
            "Regenerate the source bundle with a complete analysis before comparing conclusions.",
        ));
    }
    if local_incomplete {
        issues.push(issue(
            "formal.unresolved",
            "claim",
            "Formal analysis is incomplete. Concrete replay cannot establish all obligations.",
            "Inspect the analysis reason, check Z3 and retry with complete inputs",
        ))
    }
    let solver = Solver::version();
    let status = if !integrity {
        "inconsistent"
    } else if incompatible {
        "incompatible"
    } else if mismatch {
        "inconsistent"
    } else if partial {
        "unresolved"
    } else {
        "reproduced"
    };
    let total: usize = rows(&b["project"]["programs"])
        .iter()
        .map(|p| rows(&p["cases"]).len())
        .sum();
    let failed = if paired {
        rows(&local["currentIssues"])
            .iter()
            .map(|p| rows(&p["cases"]).len())
            .sum::<usize>()
    } else {
        local["failed"].as_u64().unwrap_or_default() as usize
    };
    let mut report = json!({"structure":true,"contentHash":b["contentHash"],"engine":ENGINE,"solver":solver,"integrity":integrity,"status":status,"policy":local["status"],"pending":pending,"witnessesChecked":witnesses,"concrete":{"total":total,"failed":failed},"formal":if local_incomplete{"unresolved"}else if incompatible{"incompatible"}else{"complete"},"discrepancies":issues});
    report["local"] = local;
    check(cancel)?;
    Ok(report)
}
pub(crate) fn verify_artifact(b: &Value, cancel: &AtomicBool) -> Result<Value> {
    ensure(within_limit(b, false), "Bundle exceeds 96 MiB")?;
    validate(b)?;
    verify(b, integrity(b, cancel)?, cancel)
}
pub fn dispatch(op: &str, input: &Value, cancel: &AtomicBool) -> Result<Value> {
    check(cancel)?;
    match op {
        "bundleExample" => {
            keys(input, &["name"])?;
            example(&input["name"])
        }
        "bundleCreate" => create(input, cancel),
        "bundleInspect" | "bundleVerify" => {
            keys(input, &["bundle"])?;
            let parsed;
            let b = if let Some(text) = input["bundle"].as_str() {
                ensure(text.len() <= MAX, "Bundle exceeds 96 MiB")?;
                parsed = parse(text.as_bytes())?;
                &parsed
            } else {
                ensure(
                    within_limit(&input["bundle"], false),
                    "Bundle exceeds 96 MiB",
                )?;
                &input["bundle"]
            };
            validate(b)?;
            check(cancel)?;
            let issues = integrity(b, cancel)?;
            if op == "bundleInspect" {
                project::validate(&b["project"], cancel)?;
                if let Some(old) = b.get("previous") {
                    project::validate(old, cancel)?
                }
                Ok(json!({"bundle":b,"integrity":issues.is_empty(),"discrepancies":issues}))
            } else {
                verify(b, issues, cancel)
            }
        }
        _ => Err(Diagnostic::new("bundle", "Unknown bundle operation")),
    }
}

#[cfg(test)]
#[path = "../benches/bundle/private.rs"]
mod profile;
