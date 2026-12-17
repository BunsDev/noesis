//! Versioned project validation, hypothetical tests and semantic change review.
//! No ledger, grants or Wasm execution enter this API.
use crate::{
    Diagnostic, Result,
    analysis::{Policy, Proofs, analyze},
    ensure,
    language::{Program, bind_values, valid_title},
    ledger::digest,
    prepared::{Evaluation, Prepared, prepare},
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn fields(value: &Value, label: &str, allowed: &[&str]) -> Result<()> {
    let object = value
        .as_object()
        .ok_or_else(|| Diagnostic::new("project", format!("Expected {label} object")))?;
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(Diagnostic::new(
                "project",
                format!("Unexpected {label} field {key}"),
            ));
        }
    }
    Ok(())
}

fn title<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().filter(|s| valid_title(s)).ok_or_else(|| {
        Diagnostic::new(
            "project",
            format!("Expected printable {key} up to 120 UTF-16 units"),
        )
    })
}

fn array<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    v[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| Diagnostic::new("project", format!("Expected {key} array")))
}

fn context(mut d: Diagnostic, name: &str) -> Diagnostic {
    d.message = format!("{name} · {}", d.message);
    d
}

fn load(v: &Value, key: &str) -> Result<Arc<Prepared>> {
    let src = v[key]
        .as_str()
        .ok_or_else(|| Diagnostic::new("project", format!("Expected {key} string")))?;
    prepare(src).map_err(|e| context(e, key))
}

mod replay;
pub use replay::historical_cases;

fn matching_inputs(old: &Program, current: &Program) -> bool {
    old.inputs.len() == current.inputs.len()
        && old.inputs.iter().all(|i| {
            current
                .inputs
                .iter()
                .any(|j| i.name == j.name && i.r#type == j.r#type)
        })
}

struct Pair {
    policy: Policy,
    current: Arc<Prepared>,
    baseline: Option<Arc<Prepared>>,
}

fn pair(raw: &Value) -> Result<Pair> {
    let current = load(raw, "source")?;
    let policy = Policy::parse(raw, &current.inputs)?;
    let baseline = raw
        .get("baseline")
        .map(|_| load(raw, "baseline"))
        .transpose()?;
    if let Some(old) = &baseline {
        ensure(
            matching_inputs(old, &current),
            "Baseline and candidate need matching input names and types",
        )?;
    }
    Ok(Pair {
        current,
        baseline,
        policy,
    })
}

fn expectation(p: &Program, e: &Value) -> Result<()> {
    fields(e, "expect", &["eligible", "outcome", "beliefs", "checks"])?;
    if let Some(o) = e.get("outcome") {
        ensure(
            matches!(o.as_str(), Some("passed" | "failed" | "skipped")),
            "Expected outcome passed, failed or skipped",
        )?;
    }
    if let Some(b) = e.get("eligible") {
        ensure(b.is_boolean(), "Expected eligible boolean")?;
    }
    let mut explicit = e.get("eligible").is_some() || e.get("outcome").is_some();
    for key in ["beliefs", "checks"] {
        if let Some(group) = e.get(key) {
            let map = group
                .as_object()
                .ok_or_else(|| Diagnostic::new("project", format!("Expected {key} object")))?;
            for (name, value) in map {
                let known = if key == "beliefs" {
                    p.beliefs.iter().any(|b| &b.name == name)
                } else {
                    p.checks.iter().any(|c| &c.label == name)
                };
                if !known || !value.is_boolean() {
                    return Err(Diagnostic::new(
                        "project",
                        format!("Expected known {key} name and boolean value for {name}"),
                    ));
                }
                explicit = true;
            }
        }
    }
    ensure(explicit, "Provide an explicit expectation")
}

fn context_hash(origin: &Value) -> String {
    digest(&json!([
        "noesis/origin/1",
        origin["kind"],
        origin["property"],
        origin["source"],
        origin["baseline"],
        origin["policy"],
        origin["evidenceHash"]
    ]))
}

fn validate_case(p: &Program, case: &Value) -> Result<()> {
    fields(case, "case", &["name", "evidence", "expect", "origin"])?;
    expectation(p, &case["expect"])?;
    if let Some(origin) = case.get("origin") {
        fields(
            origin,
            "origin",
            &[
                "source",
                "baseline",
                "policy",
                "kind",
                "property",
                "evidenceHash",
                "contextHash",
            ],
        )?;
        let kind = title(origin, "kind")?;
        ensure(
            origin["evidenceHash"] == digest(&case["evidence"]),
            "Evidence differs from capture. Remove origin to author a new case",
        )?;
        ensure(
            origin["contextHash"] == context_hash(origin),
            "Capture metadata changed. Remove origin to author a new case",
        )?;
        let original = pair(origin).map_err(|e| context(e, "origin"))?;
        let property = if kind == "violation" {
            Some(title(origin, "property")?)
        } else {
            ensure(
                origin.get("property").is_none(),
                "Only violation witnesses have a property",
            )?;
            None
        };
        let evidence = &case["evidence"];
        if matches!(kind, "violation" | "widened" | "narrowed") {
            let result = original.current.evaluate(evidence)?;
            original.policy.validate_witness(&result.values, property)?;
            let passed = outcome(&result) == "passed";
            if kind == "violation" {
                ensure(passed, "A violation witness must pass the captured program")?;
            } else {
                let old = original.baseline.ok_or_else(|| {
                    Diagnostic::new("project", "Comparison witnesses need a captured baseline")
                })?;
                let before = outcome(&old.evaluate(evidence)?) == "passed";
                ensure(
                    before != passed && passed == (kind == "widened"),
                    format!("Evidence does not demonstrate {kind} acceptance"),
                )?;
            }
        } else {
            bind_values(&original.current, evidence)?;
        }
    }
    Ok(())
}

fn outcome(e: &Evaluation) -> &'static str {
    if !e.guard {
        "skipped"
    } else if e.checks.iter().all(|x| *x) {
        "passed"
    } else {
        "failed"
    }
}

fn differences(p: &Program, expect: &Value, e: &Evaluation) -> Vec<Value> {
    let status = outcome(e);
    let mut differences = Vec::new();
    let mut compare = |field: &str, key: Option<&str>, actual: &Value, line: usize| {
        let expected = key.map_or(&expect[field], |k| &expect[field][k]);
        if !expected.is_null() && expected != actual {
            let path = key.map_or_else(|| field.to_owned(), |k| format!("{field}.{k}"));
            differences.push(json!({"field":path,"expected":expected,"actual":actual,"line":line}));
        }
    };
    let guard_line = p.when.rule.line;
    let decision_line = if status == "failed" {
        p.checks[e.checks.iter().position(|x| !x).unwrap()]
            .predicate
            .rule
            .line
    } else {
        guard_line
    };
    compare("outcome", None, &json!(status), decision_line);
    compare("eligible", None, &Value::Bool(e.guard), guard_line);
    if let Some(expected) = expect.get("beliefs") {
        for (b, value) in p.beliefs.iter().zip(&e.values[p.inputs.len()..]) {
            if expected.get(&b.name).is_some() {
                compare(
                    "beliefs",
                    Some(&b.name),
                    &json!(value),
                    b.predicate.rule.line,
                );
            }
        }
    }
    if let Some(expected) = expect.get("checks") {
        for (c, value) in p.checks.iter().zip(&e.checks) {
            if expected.get(&c.label).is_some() {
                compare(
                    "checks",
                    Some(&c.label),
                    &Value::Bool(*value),
                    c.predicate.rule.line,
                );
            }
        }
    }
    differences
}

fn case_report(
    p: &Program,
    case: &Value,
    e: &Evaluation,
    before: Option<&str>,
    differences: Vec<Value>,
) -> Value {
    let mut actual = json!({"outcome":outcome(e),"eligible":e.guard,"beliefs":{},"checks":{}});
    for (b, value) in p.beliefs.iter().zip(&e.values[p.inputs.len()..]) {
        actual["beliefs"][&b.name] = json!(value);
    }
    for (c, value) in p.checks.iter().zip(&e.checks) {
        actual["checks"][&c.label] = Value::Bool(*value);
    }
    let mut result = json!({"name":case["name"],"passed":differences.is_empty()});
    result["differences"] = Value::Array(differences);
    result["actual"] = actual;
    if let Some(old) = before {
        result["before"] = json!(old);
    }
    result
}

// Historical reports only expose failing current cases. Keep the verdict
// independent from how many individual rows a caller needs.
#[derive(Default)]
struct Counts {
    total: usize,
    failed: usize,
    changed: bool,
}

struct Suite<'a> {
    raw: &'a Value,
    pair: Pair,
    cases: &'a [Value],
    name: &'a str,
    change_hash: String,
    suite_hash: String,
    policy_hash: String,
}
impl<'a> Suite<'a> {
    fn load(raw: &'a Value, name: &'a str) -> Result<Self> {
        fields(
            raw,
            "program",
            &["name", "source", "baseline", "policy", "cases", "accepted"],
        )?;
        if let Some(hash) = raw.get("accepted") {
            ensure(
                hash.as_str()
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
                "Expected accepted change hash",
            )?;
        }
        let pair = pair(raw)?;
        let cases = array(raw, "cases")?;
        let suite_hash = digest(&raw["cases"]);
        let policy_hash = digest(&raw["policy"]);
        let change_hash = digest(&json!([
            "noesis/change/1",
            name,
            pair.current.hash,
            pair.baseline.as_ref().map(|p| &p.hash),
            policy_hash,
            suite_hash
        ]));
        Ok(Self {
            raw,
            name,
            pair,
            cases,
            change_hash,
            suite_hash,
            policy_hash,
        })
    }
    fn test(
        &self,
        selected: bool,
        filter: Option<&str>,
        compact: bool,
        cancel: &AtomicBool,
    ) -> Result<(Value, Counts)> {
        let p = &self.pair.current;
        let mut current = p.series();
        let mut baseline = self.pair.baseline.as_ref().map(|b| b.series());
        let mut counts = Counts::default();
        let mut tests = Vec::new();
        let mut names = HashSet::new();
        for (i, case) in self.cases.iter().enumerate() {
            check_cancel(cancel)?;
            let name = title(case, "name").map_err(|e| context(e, &format!("case {}", i + 1)))?;
            if !names.insert(name) {
                return Err(Diagnostic::new("project", format!("Duplicate case {name}")));
            }
            validate_case(p, case).map_err(|e| context(e, name))?;
            let input = &case["evidence"];
            if !selected || filter.is_some_and(|target| target != name) {
                bind_values(p, input).map_err(|e| context(e, name))?;
                continue;
            }
            let e = current.evaluate(input).map_err(|e| context(e, name))?;
            let before = baseline
                .as_mut()
                .map(|s| s.evaluate(input).map(outcome))
                .transpose()?;
            let mismatches = differences(p, &case["expect"], e);
            counts.total += 1;
            counts.failed += usize::from(!mismatches.is_empty());
            counts.changed |= before.is_some_and(|b| b != outcome(e));
            if !compact || !mismatches.is_empty() {
                tests.push(case_report(p, case, e, before, mismatches));
            }
        }
        let mut r = json!({
            "name": self.name,
            "sourceHash": p.hash,
            "baselineHash": self.pair.baseline.as_ref().map(|b| &b.hash),
            "policyHash": self.policy_hash,
            "suiteHash": self.suite_hash,
            "changeHash": self.change_hash,
            "accepted": self.raw["accepted"] == self.change_hash
        });
        r["cases"] = Value::Array(tests);
        Ok((r, counts))
    }

    fn review(
        &self,
        report: &mut Value,
        start: Instant,
        cancel: &AtomicBool,
        proofs: &mut Proofs,
    ) -> Result<()> {
        let mut policy = json!({"version":1,"assumptions":[],"invariants":[]});
        for key in ["assumptions", "invariants"] {
            if let Some(entries) = self.raw["policy"].get(key) {
                policy[key] = entries.clone();
            }
        }
        let mut solve = |req: &Value| {
            check_cancel(cancel)?;
            if start.elapsed() >= Duration::from_secs(15) {
                return Ok(
                    json!({"status":"unresolved","reason":"Project review exceeded its budget","invariants":[],"witnesses":[],"policy":policy}),
                );
            }
            proofs.solve(req, || analyze(req))
        };
        let mut req = json!({"source":self.raw["source"],"policy":policy});
        if let Some(old) = self.raw.get("baseline") {
            req["baseline"] = old.clone();
        }
        let a = solve(&req)?;
        if let (Some(old), Some(redundant)) = (self.raw.get("baseline"), a["redundant"].as_array())
        {
            // A semantic diff compares acceptance sets. Redundancy can change
            // even when those sets coincide, so compare by check label too.
            if redundant.is_empty() || old == &self.raw["source"] {
                report["newlyRedundant"] = json!([]);
            } else {
                let before = solve(&json!({"source":old,"policy":policy}))?;
                if before["status"] != "complete" {
                    let reason = before["reason"].as_str().unwrap_or("incomplete analysis");
                    report["analysis"] = json!({
                        "status": "unresolved",
                        "reason": format!("Baseline redundancy unresolved: {reason}"),
                        "invariants": [], "witnesses": [], "policy": policy
                    });
                    return Ok(());
                }
                if let Some(prior) = before["redundant"].as_array() {
                    report["newlyRedundant"] = Value::Array(
                        redundant
                            .iter()
                            .filter(|label| !prior.contains(label))
                            .cloned()
                            .collect(),
                    );
                }
            }
        }
        report["analysis"] = a;
        Ok(())
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure(
        !cancel.load(Ordering::Relaxed),
        "Project operation cancelled",
    )
}

fn suites(project: &Value) -> Result<Vec<Suite<'_>>> {
    fields(
        project,
        "project",
        &["version", "name", "description", "programs"],
    )?;
    ensure(
        project["version"].as_u64() == Some(1),
        "Expected project version 1",
    )?;
    title(project, "name")?;
    if let Some(desc) = project.get("description") {
        ensure(
            desc.as_str().is_some_and(|s| s.len() <= 4096),
            "Expected description up to 4096 bytes",
        )?;
    }
    let programs = array(project, "programs")?;
    ensure(
        (1..=32).contains(&programs.len()),
        "Projects need 1–32 programs",
    )?;
    let mut names = HashSet::new();
    let mut count = 0;
    let mut result = Vec::new();
    for raw in programs {
        let name = title(raw, "name")?;
        if !names.insert(name) {
            return Err(Diagnostic::new(
                "project",
                format!("Duplicate program {name}"),
            ));
        }
        let suite = Suite::load(raw, name).map_err(|e| context(e, name))?;
        count += suite.cases.len();
        ensure(count <= 10000, "At most 10000 cases per project")?;
        result.push(suite);
    }
    Ok(result)
}

fn status(r: &Value, counts: &Counts) -> &'static str {
    let a = &r["analysis"];
    if a["status"] == "unresolved" {
        return "unresolved";
    }
    if counts.failed != 0
        || a["status"] == "contradictory"
        || a["reachable"] == false
        || a["invariants"]
            .as_array()
            .is_some_and(|list| list.iter().any(|i| i["status"] != "proved"))
    {
        return "failed";
    }
    if !a.is_null()
        && r["accepted"] != true
        && (a["comparison"].as_str().is_some_and(|s| s != "equivalent") || counts.changed)
    {
        return "review";
    }
    if counts.total == 0 { "empty" } else { "passed" }
}

pub(crate) fn review_snapshot(
    project: &Value,
    compact: bool,
    cancel: &AtomicBool,
) -> Result<Value> {
    run(project, &json!({}), true, compact, cancel)
}

fn run(
    project: &Value,
    req: &Value,
    review: bool,
    compact: bool,
    cancel: &AtomicBool,
) -> Result<Value> {
    check_cancel(cancel)?;
    let suites = suites(project)?;
    let start = Instant::now();
    let program = req
        .get("program")
        .map(|_| title(req, "program"))
        .transpose()?;
    let filter = req
        .get("filter")
        .map(|_| title(req, "filter"))
        .transpose()?;
    let mut programs = Vec::new();
    let mut total = 0;
    let mut failed = 0;
    let mut proofs = Proofs::default();
    for s in suites {
        let selected = program.is_none_or(|n| s.name == n);
        let (mut r, counts) = s
            .test(selected, filter, compact, cancel)
            .map_err(|e| context(e, s.name))?;
        if !selected {
            continue;
        }
        if filter.is_some() && counts.total == 0 {
            continue;
        }
        total += counts.total;
        failed += counts.failed;
        if review {
            s.review(&mut r, start, cancel, &mut proofs)
                .map_err(|e| context(e, s.name))?;
        }
        r["status"] = json!(status(&r, &counts));
        programs.push(r);
    }
    check_cancel(cancel)?;
    ensure(!programs.is_empty(), "No matching program or case")?;
    let overall = ["unresolved", "failed", "review", "empty", "passed"]
        .into_iter()
        .find(|state| programs.iter().any(|p| p["status"] == *state))
        .unwrap();
    let mut report = json!({"version":1,"projectHash":digest(project),"status":overall,"total":total,"failed":failed});
    if !review {
        report["elapsedUs"] = json!(start.elapsed().as_micros() as u64);
    }
    report["programs"] = Value::Array(programs);
    Ok(report)
}

pub(crate) fn validate(project: &Value, cancel: &AtomicBool) -> Result<()> {
    check_cancel(cancel)?;
    for suite in suites(project)? {
        suite
            .test(false, None, true, cancel)
            .map_err(|e| context(e, suite.name))?;
    }
    Ok(())
}

pub(crate) fn change_hash(program: &Value) -> Result<String> {
    Ok(Suite::load(program, title(program, "name")?)?.change_hash)
}

fn update(req: &Value, capture: bool, cancel: &AtomicBool) -> Result<Value> {
    let name = title(req, "program")?;
    let programs = suites(&req["project"])?;
    let i = programs
        .iter()
        .position(|s| s.name == name)
        .ok_or_else(|| Diagnostic::new("project", "No matching program"))?;
    let s = &programs[i];
    ensure(
        req["changeHash"] == s.change_hash,
        "Stale change. Review this program again",
    )?;
    let mut project = req["project"].clone();
    let program = &mut project["programs"][i];
    if capture {
        let mut origin = json!({"source":s.raw["source"],"kind":title(req,"kind")?,"evidenceHash":digest(&req["evidence"])});
        for k in ["baseline", "policy"] {
            if let Some(v) = s.raw.get(k) {
                origin[k] = v.clone();
            }
        }
        if let Some(property) = req.get("property") {
            origin["property"] = property.clone();
        }
        origin["contextHash"] = json!(context_hash(&origin));
        ensure(
            req["expect"].get("outcome").is_some(),
            "Choose the intended outcome before capturing",
        )?;
        let mut case =
            json!({"name":title(req,"name")?,"expect":req["expect"],"evidence":req["evidence"]});
        case["origin"] = origin;
        program["cases"].as_array_mut().unwrap().push(case);
        program.as_object_mut().unwrap().shift_remove("accepted");
    } else {
        ensure(
            s.pair.baseline.is_some(),
            "Pin a baseline before accepting a change",
        )?;
        program["accepted"] = json!(s.change_hash);
    }
    validate(&project, cancel)?;
    Ok(project)
}

/// Pure operations over an in-memory project. Only explicit updates return a changed project.
pub fn dispatch(op: &str, request: &Value) -> Result<Value> {
    dispatch_with_cancel(op, request, &AtomicBool::new(false))
}

pub fn dispatch_with_cancel(op: &str, req: &Value, cancel: &AtomicBool) -> Result<Value> {
    check_cancel(cancel)?;
    let keys: &[&str] = match op {
        "projectValidate" => &["project"],
        "projectTest" => &["project", "program", "filter"],
        "projectReview" => &["project", "program"],
        "projectCapture" => &[
            "project",
            "program",
            "changeHash",
            "name",
            "kind",
            "property",
            "expect",
            "evidence",
        ],
        "projectAccept" => &["project", "program", "changeHash"],
        _ => return Err(Diagnostic::new("project", "Unknown project operation")),
    };
    fields(req, "request", keys)?;
    match op {
        "projectValidate" => {
            validate(&req["project"], cancel)?;
            Ok(json!({"projectHash":digest(&req["project"])}))
        }
        "projectTest" | "projectReview" => {
            run(&req["project"], req, op == "projectReview", false, cancel)
        }
        _ => update(req, op == "projectCapture", cancel),
    }
}
