//! Replay each old case on its original evidence, even when a candidate
//! deleted it, changed its facts, or excluded it via a new assumption.
use super::{array, check_cancel, differences, load, matching_inputs, outcome, title};
use crate::{Result, ensure, language::Program};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::AtomicBool,
};

// Only strict addition or removal of identical assertions establishes an
// ordering. A replacement may be intentional and is reported as a change.
fn subset(a: &Value, b: &Value) -> bool {
    ["eligible", "outcome"]
        .iter()
        .all(|key| a.get(key).is_none_or(|v| v == &b[key]))
        && ["beliefs", "checks"].iter().all(|group| {
            a[group]
                .as_object()
                .is_none_or(|map| map.iter().all(|(key, v)| v == &b[group][key]))
        })
}

fn change(old: &Value, new: Option<&Value>) -> &'static str {
    let Some(new) = new else { return "removed" };
    if old["evidence"] != new["evidence"] {
        return "changed";
    }
    let (a, b) = (&old["expect"], &new["expect"]);
    if a == b {
        return "unchanged";
    }
    match (subset(a, b), subset(b, a)) {
        (true, true) => "unchanged",
        (true, false) => "strengthened",
        (false, true) => "weakened",
        (false, false) => "changed",
    }
}

fn missing_fields(program: &Program, expect: &Value) -> Vec<String> {
    let mut missing = Vec::new();
    for group in ["beliefs", "checks"] {
        if let Some(map) = expect[group].as_object() {
            for name in map.keys() {
                let found = if group == "beliefs" {
                    program.beliefs.iter().any(|b| &b.name == name)
                } else {
                    program.checks.iter().any(|c| &c.label == name)
                };
                if !found {
                    missing.push(format!("{group}.{name}"));
                }
            }
        }
    }
    missing
}

/// Compare two validated program objects. Only material rows are retained.
/// Counts of concrete failures and inapplicable cases can overlap when a
/// candidate both removes a predicate and fails a remaining assertion.
pub fn historical_cases(old: &Value, new: &Value, cancel: &AtomicBool) -> Result<Value> {
    check_cancel(cancel)?;
    let a = load(old, "source")?;
    let b = load(new, "source")?;
    let compatible = matching_inputs(&a, &b);
    let mut prior = a.series();
    let mut current = b.series();
    let old_cases = array(old, "cases")?;
    let new_cases = array(new, "cases")?;
    let mut lookup = HashMap::with_capacity(new_cases.len());
    for case in new_cases {
        check_cancel(cancel)?;
        ensure(
            lookup.insert(title(case, "name")?, case).is_none(),
            "Duplicate candidate case",
        )?;
    }
    let mut seen = HashSet::with_capacity(old_cases.len());
    let mut cases = Vec::new();
    let (mut failed, mut inapplicable) = (0, 0);
    for case in old_cases {
        check_cancel(cancel)?;
        let name = title(case, "name")?;
        ensure(seen.insert(name), "Duplicate historical case")?;
        let next = lookup.get(name).copied();
        let change = change(case, next);
        let evidence = &case["evidence"];
        let expect = &case["expect"];
        let before = outcome(prior.evaluate(evidence)?);
        let (actual, diffs, missing) = if compatible {
            let eval = current.evaluate(evidence)?;
            (
                Some(outcome(eval)),
                differences(&b, expect, eval),
                missing_fields(&b, expect),
            )
        } else {
            (None, vec![], vec!["inputs".to_owned()])
        };
        failed += usize::from(!diffs.is_empty());
        inapplicable += usize::from(!missing.is_empty());
        let status = if !missing.is_empty() {
            "inapplicable"
        } else if !diffs.is_empty() {
            "failed"
        } else {
            "passed"
        };
        if status == "passed" && change == "unchanged" && actual == Some(before) {
            continue;
        }
        let evidence_changed = next.is_some_and(|n| n["evidence"] != *evidence);
        let mut row = json!({"name":name,"change":change,"status":status,"before":before,"actual":actual,"evidenceChanged":evidence_changed,"evidence":evidence,"expect":expect,"missing":missing});
        row["differences"] = Value::Array(diffs);
        if let Some(next) = next {
            if next["expect"] != *expect {
                row["currentExpect"] = next["expect"].clone();
            }
            if evidence_changed {
                row["currentEvidence"] = next["evidence"].clone();
            }
        }
        cases.push(row);
    }
    let added: Vec<_> = new_cases
        .iter()
        .filter_map(|c| c["name"].as_str())
        .filter(|n| !seen.contains(n))
        .collect();
    check_cancel(cancel)?;
    let mut result = json!({"total":old_cases.len(),"changed":cases.len(),"failed":failed,"inapplicable":inapplicable,"added":added});
    result["cases"] = Value::Array(cases);
    Ok(result)
}
