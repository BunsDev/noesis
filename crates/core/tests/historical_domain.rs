use noesis_core::analysis::historical;
use serde_json::{Value, json};

fn snapshot(rule: &str, domain: &str, invariant: &str, reversed: bool) -> Value {
    let fields = if reversed {
        "input b: bool input a: bool"
    } else {
        "input a: bool input b: bool"
    };
    let source = format!(
        r#"familiar Probe {{
        intent "Compare decisions" {fields}
        propose assess when true sandbox wasm
        check "Pass" = {rule}
        view "Result" {{show b "Flag"}}
    }}"#
    );
    json!({"source":source,"policy":{"version":1,"assumptions":[{"name":"Domain","rule":domain}],"invariants":[{"name":"Required","rule":invariant}]}})
}

#[test]
fn schema_mismatch_is_explicit() {
    let old = snapshot("a", "true", "b", false);
    let mut new = old.clone();
    new["source"] = json!(
        old["source"]
            .as_str()
            .unwrap()
            .replace("input b: bool", "input b: int")
    );
    let report = historical(&old, &new).unwrap();
    assert_eq!(report["status"], "incompatible");
    assert!(report["reason"].as_str().unwrap().contains("input b"));
    assert!(report.get("comparison").is_none());
}

#[test]
fn absent_solver_has_no_partial_claims() {
    if std::env::var_os("NOESIS_DOMAIN_CHILD").is_none() {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "absent_solver_has_no_partial_claims"])
            .env("NOESIS_DOMAIN_CHILD", "1")
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        return;
    }
    let p = snapshot("a", "true", "b", false);
    let r = historical(&p, &p).unwrap();
    assert_eq!(r["status"], "unresolved");
    assert!(r.get("comparison").is_none());
    assert_eq!(r["witnesses"], json!([]));
}

#[test]
#[ignore = "requires local Z3"]
fn removed_invariant_is_checked_inside_and_outside_changed_domain() {
    let old = snapshot("a", "true", "a", false);
    let mut new = snapshot("true", "b", "a", true);
    new["policy"]["invariants"] = json!([]);
    let report = historical(&old, &new).unwrap();
    assert_eq!(report["status"], "complete");
    assert_eq!(report["historicalInvariants"][0]["status"], "violated");
    assert_eq!(report["predicates"][1]["change"], "removed");
    for b in [true, false] {
        assert!(
            report["witnesses"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["kind"] == "violation"
                    && w["newDomain"] == b
                    && w["evidence"]["facts"] == json!({"a":false,"b":b}))
        );
    }
    assert_eq!(report, historical(&old, &new).unwrap());
}

#[test]
#[ignore = "requires local Z3"]
fn contradictory_domains_are_never_successful() {
    for (a, b) in [("false", "true"), ("true", "false"), ("false", "false")] {
        let r = historical(&snapshot("a", a, "a", false), &snapshot("b", b, "a", true)).unwrap();
        assert_eq!(r["status"], "contradictory");
        assert_eq!(r["comparison"], "disjoint");
    }
}

fn delta(old: u8, new: u8) -> &'static str {
    if old == new {
        "equivalent"
    } else if old & new == old {
        "widened"
    } else if old & new == new {
        "narrowed"
    } else {
        "both"
    }
}

#[test]
#[ignore = "requires local Z3"]
fn all_two_boolean_reports_cross_check_policy_and_acceptance() {
    // Bit positions in each truth table are 00, 01, 10 and 11 in order.
    let rules = [
        ("a", 12u8),
        ("b", 10),
        ("not a", 3),
        ("true", 15),
        ("a and b", 8),
        ("not not a", 12),
    ];
    for (i, &(old_a, oa)) in rules.iter().enumerate() {
        for (j, &(new_a, na)) in rules.iter().enumerate() {
            let (old_p, op) = rules[(i + j) % rules.len()];
            let (new_p, np) = rules[(i + 2 * j) % rules.len()];
            let old = snapshot(old_p, old_a, old_p, false);
            let new = snapshot(new_p, new_a, new_p, true);
            let r = historical(&old, &new).unwrap();
            assert_eq!(r["status"], "complete", "{r}");
            assert_eq!(r["domain"], delta(oa, na));
            let both = oa & na;
            assert_eq!(
                r["comparison"],
                if both == 0 {
                    "disjoint"
                } else {
                    delta(op & both, np & both)
                }
            );
            assert_eq!(r["unrestricted"], delta(op, np));
            assert_eq!(
                r["historicalInvariants"][0]["status"],
                if np & oa == 0 {
                    "vacuous"
                } else if np & oa & !op != 0 {
                    "violated"
                } else {
                    "proved"
                }
            );
            for p in r["predicates"].as_array().unwrap() {
                let change = if p["group"] == "assumptions" {
                    delta(oa, na)
                } else {
                    delta(op, np)
                };
                assert_eq!(
                    p["change"],
                    match change {
                        "widened" => "weakened",
                        "narrowed" => "strengthened",
                        "both" => "changed",
                        _ => "equivalent",
                    }
                );
            }
            for w in r["witnesses"].as_array().unwrap() {
                let facts = &w["evidence"]["facts"];
                let bit = 1u8 << ((facts["a"] == true) as u8 * 2 + (facts["b"] == true) as u8);
                assert_eq!(w["oldDomain"], oa & bit != 0);
                assert_eq!(w["newDomain"], na & bit != 0);
                assert_eq!(w["baseline"]["accepted"], op & bit != 0);
                assert_eq!(w["candidate"]["accepted"], np & bit != 0);
                let (left, right) = if w["group"] == "assumptions" {
                    (oa, na)
                } else {
                    (op, np)
                };
                let expected = match w["kind"].as_str().unwrap() {
                    "admitted" => na & !oa,
                    "excluded" => oa & !na,
                    "widened" => both & np & !op,
                    "narrowed" => both & op & !np,
                    "widenedOutside" => !both & np & !op,
                    "narrowedOutside" => !both & op & !np,
                    "violation" => oa & np & !op,
                    "predicateGained" => right & !left,
                    "predicateLost" => left & !right,
                    _ => panic!("{w}"),
                };
                assert_ne!(bit & expected, 0);
            }
        }
    }
}

fn compare(old: &Value, new: &Value) -> Value {
    let project = |p: &Value| json!({"version":1,"name":"Drift","programs":[p]});
    noesis_core::authoring::dispatch(
        "historicalReview",
        &json!({"previous":project(old),"project":project(new)}),
    )
    .unwrap()
}

fn patch() -> Value {
    let lab: Value =
        serde_json::from_str(include_str!("../../../examples/decision-lab.noesis.json")).unwrap();
    lab["programs"][0].clone()
}

#[test]
#[ignore = "requires local Z3"]
fn a_regression_split_over_two_revisions_needs_review_at_each_step() {
    let first = patch();
    // Hide impossible counts first, while the rule is still strict.
    let mut second = first.clone();
    second["policy"]["assumptions"] = json!([{"name":"Possible counts","rule":"passed <= total"}]);
    second["cases"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c["name"] != "Impossible count");
    assert_eq!(compare(&first, &second)["status"], "review");
    // Then weaken the rule where neither revision looks any more.
    let mut third = second.clone();
    third["source"] = json!(
        third["source"]
            .as_str()
            .unwrap()
            .replace("passed == total", "passed >= total")
    );
    assert_ne!(second["source"], third["source"]);
    let report = compare(&second, &third);
    assert_eq!(report["currentStatus"], "passed");
    assert_eq!(report["status"], "review", "{report}");
    let analysis = &report["programs"][0]["analysis"];
    assert_eq!(analysis["comparison"], "equivalent");
    assert_eq!(analysis["unrestricted"], "widened");
    let witness = &analysis["witnesses"][0];
    assert_eq!(witness["kind"], "widenedOutside");
    let facts = &witness["evidence"]["facts"];
    assert!(facts["passed"].as_u64() > facts["total"].as_u64());
    assert_eq!(compare(&third, &third)["status"], "passed");
}

#[test]
#[ignore = "requires local Z3"]
fn a_new_saved_intent_hash_is_reported_and_reviewed() {
    let mut pending = patch();
    pending["cases"] = json!([pending["cases"][0]]);
    pending["source"] = json!(
        pending["source"]
            .as_str()
            .unwrap()
            .replace("flaky == 0", "flaky <= 1")
    );
    let before = compare(&pending, &pending);
    assert_eq!(before["status"], "review");
    let mut accepted = pending.clone();
    accepted["accepted"] = before["programs"][0]["changeHash"].clone();
    let report = compare(&pending, &accepted);
    assert_eq!(report["currentStatus"], "passed");
    assert_eq!(report["programs"][0]["acceptedChanged"], true);
    assert_eq!(report["status"], "review", "{report}");
    assert_eq!(compare(&accepted, &accepted)["status"], "passed");
}
