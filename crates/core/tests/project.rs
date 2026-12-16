use noesis_core::project::{dispatch, dispatch_with_cancel};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

const PATCH: &str = include_str!("../../../examples/patch.noe");
const REPLY: &str = include_str!("../../../examples/continuity.noe");

fn fixture() -> Value {
    json!({"version":1, "name":"Review", "programs":[{
        "name":"A", "source":PATCH, "cases":[{
            "name":"Green", "evidence":{"revision":"pr/42", "facts":{"total":1,"passed":1,"flaky":0,"clean":true}},
            "expect":{"outcome":"passed","eligible":true,"beliefs":{"complete":true},"checks":{"Clean build":true}}
        }]
    }]})
}

fn run(op: &str, project: &Value) -> Value {
    dispatch(op, &json!({"project":project})).unwrap()
}

#[test]
fn test_reports_are_stable_and_pinpoint_differences() {
    let mut project = fixture();
    let mut first = run("projectTest", &project);
    assert_eq!(first["status"], "passed");
    assert_eq!(first["total"], 1);
    assert_eq!(first["failed"], 0);
    assert!(first["elapsedUs"].is_u64());
    assert_eq!(
        first["projectHash"],
        run("projectValidate", &project)["projectHash"]
    );
    assert!(first["programs"][0]["cases"][0].get("receipt").is_none());
    let mut next = run("projectTest", &project);
    first["elapsedUs"] = Value::Null;
    next["elapsedUs"] = Value::Null;
    assert_eq!(first, next);

    let facts = &mut project["programs"][0]["cases"][0]["evidence"]["facts"];
    facts["clean"] = json!(false);
    facts["passed"] = json!(2);
    let failed = run("projectTest", &project);
    assert_eq!(failed["failed"], 1);
    assert_eq!(failed["status"], "failed");
    assert_eq!(
        failed["programs"][0]["cases"][0]["differences"],
        json!([
            {"field":"outcome","expected":"passed","actual":"failed","line":13},
            {"field":"beliefs.complete","expected":true,"actual":false,"line":8},
            {"field":"checks.Clean build","expected":true,"actual":false,"line":15}
        ])
    );
    project["programs"][0]["cases"][0]["evidence"]["facts"]["total"] = json!(0);
    let skipped = run("projectTest", &project);
    let case = &skipped["programs"][0]["cases"][0];
    assert_eq!(case["actual"]["outcome"], "skipped");
    assert_eq!(
        case["differences"][1],
        json!({"field":"eligible","expected":true,"actual":false,"line":11})
    );
}

#[test]
fn filters_select_exact_names_and_validate_all_cases() {
    let mut p = fixture();
    let mut other = p["programs"][0].clone();
    other["name"] = json!("B");
    other["cases"][0]["name"] = json!("Greener");
    p["programs"].as_array_mut().unwrap().push(other);
    assert_eq!(run("projectTest", &p)["total"], 2);
    let by_case = dispatch("projectTest", &json!({"project":p,"filter":"Green"})).unwrap();
    assert_eq!(by_case["total"], 1);
    let by_program = dispatch("projectTest", &json!({"project":p,"program":"B"})).unwrap();
    assert_eq!(by_program["programs"][0]["cases"][0]["name"], "Greener");
    assert!(
        dispatch(
            "projectTest",
            &json!({"project":p,"program":"A","filter":"Greener"})
        )
        .is_err()
    );
    p["programs"][1]["cases"] = json!([]);
    assert_eq!(run("projectTest", &p)["status"], "empty");
    p["programs"][0]["cases"][0]["evidence"] = json!(null);
    assert!(dispatch("projectTest", &json!({"project":p,"program":"B"})).is_err());
}

#[test]
fn invalid_projects_and_authority_fields_are_diagnosed() {
    let p = fixture();
    for (path, value) in [
        ("/version", json!(2)),
        ("/name", json!("\n")),
        ("/name", json!("a".repeat(121))),
        ("/programs", json!([])),
        ("/programs", json!(vec![&p["programs"][0]; 2])),
        (
            "/programs/0/cases",
            json!(vec![&p["programs"][0]["cases"][0]; 2]),
        ),
        ("/programs/0/source", json!("bad program")),
        ("/programs/0/cases/0/expect", json!({})),
        ("/programs/0/cases/0/expect", json!({"eligible":1})),
        (
            "/programs/0/cases/0/expect",
            json!({"beliefs":{"unknown":true}}),
        ),
        (
            "/programs/0/cases/0/expect",
            json!({"checks":{"Clean build":"true"}}),
        ),
        ("/programs/0/cases/0/expect", json!({"outcome":"maybe"})),
        ("/programs/0/cases/0/evidence/facts/clean", json!(1)),
        (
            "/programs/0/cases/0/evidence/facts/total",
            json!(2147483648_i64),
        ),
    ] {
        let mut bad = p.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(
            dispatch("projectValidate", &json!({"project":bad})).is_err(),
            "{path}"
        );
    }
    for path in [
        "",
        "/project",
        "/project/programs/0",
        "/project/programs/0/cases/0",
        "/project/programs/0/cases/0/evidence",
        "/project/programs/0/cases/0/expect",
    ] {
        let mut req = json!({"project":p});
        req.pointer_mut(path).unwrap()["granted"] = json!(true);
        assert!(dispatch("projectTest", &req).is_err(), "{path}");
    }
    for (key, value) in [
        ("baseline", json!(REPLY)),
        (
            "policy",
            json!({"version":1,"invariants":[{"name":"Bad","rule":"not total"}]}),
        ),
        ("accepted", json!(true)),
    ] {
        let mut bad = p.clone();
        bad["programs"][0][key] = value;
        assert!(dispatch("projectValidate", &json!({"project":bad})).is_err());
    }
    assert!(
        dispatch_with_cancel(
            "projectReview",
            &json!({"project":p}),
            &AtomicBool::new(true)
        )
        .unwrap_err()
        .message
        .contains("cancelled")
    );
}

#[test]
fn capture_requires_explicit_intent_current_inputs_and_intact_origin() {
    let mut p = fixture();
    let evidence = p["programs"][0]["cases"][0]["evidence"].clone();
    p["programs"][0]["cases"] = json!([]);
    let report = run("projectTest", &p);
    let mut req = json!({"project":p,"program":"A","name":"New","evidence":evidence,"kind":"manual","changeHash":report["programs"][0]["changeHash"],"expect":{"eligible":true}});
    assert!(dispatch("projectCapture", &req).is_err());
    req["expect"]["outcome"] = json!("failed");
    let captured = dispatch("projectCapture", &req).unwrap();
    assert_eq!(run("projectTest", &captured)["status"], "failed");
    req["project"] = captured.clone();
    req["name"] = json!("Other");
    assert!(
        dispatch("projectCapture", &req)
            .unwrap_err()
            .message
            .contains("Stale")
    );
    for path in ["/evidence/revision", "/origin/source", "/origin/kind"] {
        let mut changed = captured.clone();
        *changed["programs"][0]["cases"][0]
            .pointer_mut(path)
            .unwrap() = json!("different");
        assert!(dispatch("projectValidate", &json!({"project":changed})).is_err());
    }
}

#[test]
#[ignore = "requires local Z3"]
fn both_demonstrations_survive_roundtrip_fix_and_regression() {
    for (source, edit, rule) in [
        (
            PATCH,
            PATCH.replace("passed == total", "passed >= total"),
            "passed <= total",
        ),
        (
            REPLY,
            REPLY.replace("hasReply and not withdrawn", "hasReply or not withdrawn"),
            "not withdrawn",
        ),
    ] {
        let policy = json!({"version":1,"invariants":[{"name":"Safety","rule":rule}]});
        let p = json!({"version":1,"name":"Demo","programs":[{"name":"A","source":edit,"baseline":source,"cases":[],"policy":policy}]});
        let review = run("projectReview", &p);
        assert_eq!(review["status"], "failed", "{review}");
        let program = &review["programs"][0];
        let analysis = &program["analysis"];
        assert_eq!(analysis["comparison"], "widened");
        let witness = analysis["witnesses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["kind"] == "violation")
            .unwrap();
        let captured = dispatch("projectCapture",&json!({"project":p,"program":"A","name":"Reject","kind":witness["kind"],"property":witness["name"],"changeHash":program["changeHash"],"evidence":witness["evidence"],"expect":{"outcome":"failed"}})).unwrap();
        let mut reopened: Value =
            serde_json::from_str(&serde_json::to_string_pretty(&captured).unwrap()).unwrap();
        let failed = run("projectTest", &reopened);
        assert_eq!(failed["failed"], 1);
        let case = &failed["programs"][0]["cases"][0];
        assert_eq!(case["actual"]["outcome"], "passed");
        assert_eq!(case["before"], "failed");
        reopened["programs"][0]["source"] = json!(source);
        let after = run("projectReview", &reopened);
        assert_eq!(after["status"], "passed", "{after}");
        assert_eq!(
            after["programs"][0]["analysis"]["invariants"][0]["status"],
            "proved"
        );
        let origin = &reopened["programs"][0]["cases"][0]["origin"];
        assert_eq!(origin["policy"], policy);
        assert_eq!(origin["property"], "Safety");
        assert_eq!(origin["source"], edit);
        assert_eq!(origin["baseline"], source);
        reopened["programs"][0]["source"] = json!(edit);
        assert_eq!(run("projectTest", &reopened)["status"], "failed");
    }
}

#[test]
#[ignore = "requires local Z3"]
fn intentional_change_requires_current_approval_and_never_excuses_regression() {
    let mut p = fixture();
    p["programs"][0]["baseline"] = json!(PATCH);
    p["programs"][0]["source"] = json!(PATCH.replace("passed == total", "passed >= total"));
    let review = run("projectReview", &p);
    assert_eq!(review["status"], "review", "{review}");
    let hash = &review["programs"][0]["changeHash"];
    let accepted = dispatch(
        "projectAccept",
        &json!({"project":p,"program":"A","changeHash":hash}),
    )
    .unwrap();
    assert_eq!(run("projectReview", &accepted)["status"], "passed");
    for (key, value) in [
        (
            "source",
            json!(format!(
                "{}\n",
                p["programs"][0]["source"].as_str().unwrap()
            )),
        ),
        ("baseline", json!(format!("{PATCH}\n"))),
        ("policy", json!({"version":1})),
        ("cases", json!([])),
    ] {
        let mut changed = accepted.clone();
        changed["programs"][0][key] = value;
        let result = run("projectTest", &changed);
        assert_eq!(result["programs"][0]["accepted"], false);
        assert!(
            dispatch(
                "projectAccept",
                &json!({"project":changed,"program":"A","changeHash":hash})
            )
            .is_err()
        );
    }
    let mut changed = accepted.clone();
    changed["programs"][0]["cases"][0]["name"] = json!("New name");
    assert_eq!(run("projectReview", &changed)["status"], "review");
    changed["programs"][0]["cases"][0]["expect"]["outcome"] = json!("failed");
    let hash = run("projectTest", &changed)["programs"][0]["changeHash"].clone();
    let still_failed = dispatch(
        "projectAccept",
        &json!({"project":changed,"program":"A","changeHash":hash}),
    )
    .unwrap();
    assert_eq!(run("projectReview", &still_failed)["status"], "failed");
}

#[test]
#[ignore = "requires local Z3"]
fn guard_change_is_reviewable_even_when_acceptance_is_equivalent() {
    let mut p = fixture();
    let program = &mut p["programs"][0];
    program["baseline"] = json!(PATCH);
    program["source"] = json!(PATCH.replace("when total > 0", "when total >= 0"));
    program["cases"][0]["evidence"]["facts"]["total"] = json!(0);
    program["cases"][0]["expect"] = json!({"outcome":"failed"});
    let report = run("projectReview", &p);
    assert_eq!(
        report["programs"][0]["analysis"]["comparison"], "equivalent",
        "{report}"
    );
    assert_eq!(report["status"], "review");
    assert_eq!(report["programs"][0]["cases"][0]["before"], "skipped");
    for rule in ["false", "total < 0"] {
        p["programs"][0]["policy"] =
            json!({"version":1,"assumptions":[{"name":"Domain","rule":rule}]});
        let review = run("projectReview", &p);
        assert_eq!(review["status"], "failed", "{review}");
    }
}

#[test]
fn concurrent_series_use_independent_evidence_and_programs() {
    std::thread::scope(|scope| {
        for n in 0..4 {
            scope.spawn(move || {
                let mut p = fixture();
                if n % 2 == 0 {
                    p["programs"][0]["source"] =
                        json!(PATCH.replace("passed == total", "passed >= total"));
                }
                let template = &p["programs"][0]["cases"][0];
                let cases = (0..200)
                    .map(|i| {
                        let mut case = template.clone();
                        case["name"] = json!(format!("{n}.{i}"));
                        case["evidence"]["facts"]["passed"] = json!((n + i) % 3);
                        case["evidence"]["facts"]["clean"] = json!(i % 4 != 0);
                        let passed =
                            i % 4 != 0 && ((n + i) % 3 == 1 || (n % 2 == 0 && (n + i) % 3 == 2));
                        case["expect"] = json!({"outcome": if passed {"passed"} else {"failed"}});
                        case
                    })
                    .collect();
                p["programs"][0]["cases"] = Value::Array(cases);
                let report = run("projectTest", &p);
                assert_eq!(report["total"], 200);
                assert_eq!(report["status"], "passed");
            });
        }
    });
}

#[test]
fn large_suite_bounds_and_nested_identity() {
    let mut p = fixture();
    let original = run("projectTest", &p);
    p["programs"][0]["cases"][0]["evidence"]["facts"] =
        json!({"clean":true,"total":1,"passed":1,"flaky":0});
    let reordered = run("projectTest", &p);
    assert_eq!(reordered["status"], "passed");
    assert_ne!(original["projectHash"], reordered["projectHash"]);
    for key in ["suiteHash", "changeHash"] {
        assert_ne!(original["programs"][0][key], reordered["programs"][0][key]);
    }
    let template = p["programs"][0]["cases"][0].clone();
    p["programs"][0]["cases"] = Value::Array(
        (0..10000)
            .map(|i| {
                let mut case = template.clone();
                case["name"] = json!(i.to_string());
                case
            })
            .collect(),
    );
    let mut req = json!({});
    req["project"] = p;
    let report = dispatch("projectTest", &req).unwrap();
    assert_eq!(report["status"], "passed");
    assert_eq!(report["total"], 10000);
    assert_eq!(report["programs"][0]["cases"][9999]["name"], "9999");
    req["project"]["programs"][0]["cases"]
        .as_array_mut()
        .unwrap()
        .push(template);
    assert!(
        dispatch("projectTest", &req)
            .unwrap_err()
            .message
            .contains("10000")
    );
}

#[test]
#[ignore = "requires local Z3"]
fn redundant_check_delta_can_change_without_changing_acceptance() {
    let mut p = fixture();
    let baseline = PATCH.replace(
        "check \"Clean build\" = clean",
        "check \"Clean build\" = clean\n  check \"Known redundancy\" = true",
    );
    let edited = baseline.replace("= complete\n", "= complete and stable\n");
    p["programs"][0]["source"] = json!(edited);
    p["programs"][0]["baseline"] = json!(baseline);
    let report = run("projectReview", &p);
    let row = &report["programs"][0];
    assert_eq!(row["analysis"]["comparison"], "equivalent", "{report}");
    assert_eq!(
        row["analysis"]["redundant"],
        json!(["No flaky tests", "Known redundancy"])
    );
    assert_eq!(row["newlyRedundant"], json!(["No flaky tests"]));
    p["programs"][0]["baseline"] = json!(edited);
    assert_eq!(
        run("projectReview", &p)["programs"][0]["newlyRedundant"],
        json!([])
    );
}

#[test]
fn solver_absence_preserves_test_results_without_verifying() {
    // Isolate PATH from solver tests running in other threads.
    if std::env::var_os("NOESIS_TEST_MISSING_Z3").is_none() {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "solver_absence_preserves_test_results_without_verifying",
            ])
            .env("PATH", "/dev/null")
            .env("NOESIS_TEST_MISSING_Z3", "1")
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        return;
    }
    let p = fixture();
    assert_eq!(run("projectTest", &p)["status"], "passed");
    let report = run("projectReview", &p);
    assert_eq!(report["status"], "unresolved");
    assert_eq!(report["programs"][0]["analysis"]["status"], "unresolved");
    assert_eq!(report["programs"][0]["cases"][0]["passed"], true);
}

#[test]
fn formal_capture_replays_original_policy_and_acceptance_direction() {
    let mut project = fixture();
    let edited = PATCH.replace("passed == total", "passed >= total");
    project["programs"][0]["source"] = json!(edited);
    project["programs"][0]["baseline"] = json!(PATCH);
    project["programs"][0]["policy"] = json!({
        "version":1,
        "assumptions":[{"name":"Small","rule":"passed <= 2"}],
        "invariants":[{"name":"Possible","rule":"passed <= total"},{"name":"Clean","rule":"clean"}]
    });
    let capture = |p: &Value, kind: &str, property: Option<&str>, passed: u32, clean: bool| {
        let hash = run("projectTest", p)["programs"][0]["changeHash"].clone();
        let mut req = json!({
            "project":p,"program":"A","changeHash":hash,"kind":kind,"name":"Example",
            "evidence":{"revision":"r1","facts":{"total":1,"passed":passed,"flaky":0,"clean":clean}},
            "expect":{"outcome":"failed"}
        });
        if let Some(name) = property {
            req["property"] = json!(name);
        }
        dispatch("projectCapture", &req)
    };
    let possible = Some("Possible");
    capture(&project, "violation", possible, 2, true).unwrap();
    capture(&project, "widened", None, 2, true).unwrap();
    for (kind, property, passed, clean) in [
        ("violation", None, 2, true),
        ("violation", Some("Unknown"), 2, true),
        ("violation", Some("Clean"), 2, true),
        ("violation", possible, 2, false),
        ("violation", possible, 3, true),
        ("widened", None, 3, true),
        ("widened", None, 1, true),
        ("widened", possible, 2, true),
        ("narrowed", None, 2, true),
    ] {
        assert!(
            capture(&project, kind, property, passed, clean).is_err(),
            "{kind} {property:?} {passed} {clean}"
        );
    }
    for kind in ["manual", "generated", "counterfactual"] {
        capture(&project, kind, None, 3, true).unwrap();
    }
    project["programs"][0]["source"] = json!(PATCH);
    project["programs"][0]["baseline"] = json!(edited);
    capture(&project, "narrowed", None, 2, true).unwrap();
    assert!(capture(&project, "widened", None, 2, true).is_err());
    project["programs"][0]
        .as_object_mut()
        .unwrap()
        .shift_remove("baseline");
    assert!(capture(&project, "narrowed", None, 2, true).is_err());
}

#[test]
fn bundled_witness_snapshots_replay() {
    let project: Value =
        serde_json::from_str(include_str!("../../../examples/decision-lab.noesis.json")).unwrap();
    assert_eq!(run("projectTest", &project)["status"], "passed");
}
