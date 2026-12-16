use noesis_core::project::{dispatch, historical_cases};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

fn example(i: usize) -> Value {
    let v: Value =
        serde_json::from_str(include_str!("../../../examples/decision-lab.noesis.json")).unwrap();
    v["programs"][i].clone()
}

fn review(old: &Value, new: &Value) -> Value {
    for program in [old, new] {
        dispatch(
            "projectValidate",
            &json!({"project":{"version":1,"name":"Review","programs":[program]}}),
        )
        .unwrap();
    }
    historical_cases(old, new, &AtomicBool::new(false)).unwrap()
}

#[test]
fn weakened_candidate_passes_current_cases_and_fails_history() {
    for i in 0..=1 {
        let old = example(i);
        let mut new = old.clone();
        new["source"] = old["cases"][1]["origin"]["source"].clone();
        if i == 0 {
            new["cases"].as_array_mut().unwrap().pop();
            new["policy"]["assumptions"] =
                json!([{"name":"Possible counts","rule":"passed <= total"}]);
        } else {
            new["policy"]["invariants"] = json!([]);
            new["cases"][1]["expect"]["outcome"] = json!("passed");
        }
        let now = dispatch(
            "projectTest",
            &json!({"project":{"version":1,"name":"Drift","programs":[new]}}),
        )
        .unwrap();
        assert_eq!(now["status"], "passed");
        let history = review(&old, &new);
        assert_eq!(history["total"], 2);
        assert_eq!(history["changed"], 1);
        assert_eq!(history["failed"], 1);
        let row = &history["cases"][0];
        assert_eq!(row["name"], old["cases"][1]["name"]);
        assert_eq!(row["evidence"], old["cases"][1]["evidence"]);
        assert_eq!(row["change"], if i == 0 { "removed" } else { "changed" });
        assert_eq!(row["status"], "failed");
        assert_eq!(row["before"], "failed");
        assert_eq!(row["actual"], "passed");
        assert_eq!(row["differences"][0]["field"], "outcome");
        assert_eq!(row["differences"][0]["expected"], "failed");
        assert!(row["differences"][0]["line"].as_u64().unwrap() > 0);
        assert_eq!(review(&old, &old)["cases"], json!([]));
    }
}

#[test]
fn removed_assertions_differ_from_replacements_and_new_assertions() {
    let mut old = example(0);
    old["cases"][0]["expect"] = json!({"outcome":"passed","eligible":true,"beliefs":{"complete":true,"stable":true},"checks":{"Clean build":true}});
    let mut new = old.clone();
    new["cases"][0]["expect"]["beliefs"]
        .as_object_mut()
        .unwrap()
        .shift_remove("stable");
    new["cases"][0]["expect"]
        .as_object_mut()
        .unwrap()
        .shift_remove("checks");
    let result = review(&old, &new);
    assert_eq!(result["failed"], 0);
    assert_eq!(result["cases"][0]["change"], "weakened");
    assert_eq!(
        result["cases"][0]["currentExpect"],
        new["cases"][0]["expect"]
    );
    assert_eq!(review(&new, &old)["cases"][0]["change"], "strengthened");
    new["cases"][0]["expect"]["eligible"] = json!(false);
    assert_eq!(review(&old, &new)["cases"][0]["change"], "changed");
    new["cases"][0]["expect"] = json!({"outcome":"passed","checks":{}});
    assert_eq!(review(&example(0), &new)["changed"], 0);
}

#[test]
fn replay_keeps_original_evidence_even_when_replaced() {
    let old = example(0);
    let mut new = old.clone();
    new["source"] = old["cases"][1]["origin"]["source"].clone();
    let case = &mut new["cases"][1];
    case.as_object_mut().unwrap().shift_remove("origin");
    case["evidence"]["facts"]["passed"] = json!(0);
    let r = review(&old, &new);
    let row = &r["cases"][0];
    assert_eq!(row["before"], "failed");
    assert_eq!(row["actual"], "passed");
    assert_eq!(row["change"], "changed");
    assert_eq!(row["evidenceChanged"], true);
    assert_eq!(row["evidence"], old["cases"][1]["evidence"]);
    assert_eq!(row["currentEvidence"], new["cases"][1]["evidence"]);
    assert_eq!(row["status"], "failed");
}

#[test]
fn missing_predicates_cannot_hide_other_mismatches() {
    let mut old = example(0);
    old["cases"][0]["expect"] = json!({"beliefs":{"stable":true},"checks":{"Clean build":true,"Every test passed":true},"eligible":true,"outcome":"passed"});
    let mut new = old.clone();
    new["source"] = json!(
        old["source"]
            .as_str()
            .unwrap()
            .replace("stable", "reliable")
            .replace("Clean build", "Ready")
            .replace("propose assess when total > 0", "propose assess when false")
            .replace(
                "Every test passed\" = complete",
                "Every test passed\" = not complete"
            )
    );
    new["cases"][0]["expect"] = json!({"outcome":"skipped"});
    let r = review(&old, &new);
    assert_eq!(r["inapplicable"], 1);
    assert_eq!(r["failed"], 2);
    let row = &r["cases"][0];
    assert_eq!(row["status"], "inapplicable");
    assert_eq!(
        row["missing"],
        json!(["beliefs.stable", "checks.Clean build"])
    );
    assert_eq!(
        row["differences"],
        json!([
        {"field":"outcome","expected":"passed","actual":"skipped","line":11},
        {"field":"eligible","expected":true,"actual":false,"line":11},
        {"field":"checks.Every test passed","expected":true,"actual":false,"line":13}])
    );
}

#[test]
fn reordering_is_compatible_and_incompatible_reports_do_not_pass() {
    let old = example(0);
    let mut new = old.clone();
    new["source"] = json!(old["source"].as_str().unwrap().replace(
        "input total: int\n  input passed: int",
        "input passed: int\n  input total: int"
    ));
    new["cases"].as_array_mut().unwrap().reverse();
    assert_eq!(review(&old, &new)["changed"], 0);
    let incompatible = review(&old, &example(1));
    assert_eq!(incompatible["inapplicable"], 2);
    for row in incompatible["cases"].as_array().unwrap() {
        assert_eq!(row["actual"], Value::Null);
        assert_eq!(row["status"], "inapplicable");
        assert_eq!(row["missing"], json!(["inputs"]));
    }
}

#[test]
fn exact_case_names_and_cancellation() {
    let old = example(0);
    let mut new = old.clone();
    new["cases"][0]["name"] = json!("clean build");
    new["cases"][1]["name"] = json!("More passes than tests");
    new["cases"].as_array_mut().unwrap().reverse();
    let r = review(&old, &new);
    assert_eq!(r["added"], json!(["More passes than tests", "clean build"]));
    assert_eq!(r["cases"][0]["name"], "Clean build");
    assert_eq!(r["cases"][1]["name"], "Impossible count");
    assert_eq!(r["cases"][0]["change"], "removed");
    assert_eq!(r, review(&old, &new));
    assert!(historical_cases(&old, &new, &AtomicBool::new(true)).is_err());
}

#[test]
fn partial_assertion_shows_changed_outcome_even_when_it_holds() {
    let mut old = example(0);
    old["cases"][1]["expect"] = json!({"eligible":true});
    let mut new = old.clone();
    new["source"] = old["cases"][1]["origin"]["source"].clone();
    let r = review(&old, &new);
    assert_eq!(r["changed"], 1);
    assert_eq!(r["failed"], 0);
    assert_eq!(r["cases"][0]["change"], "unchanged");
    assert_eq!(r["cases"][0]["actual"], "passed");
    assert_eq!(r["cases"][0]["before"], "failed");
}
