use noesis_core::{
    analysis::{explain, generate},
    prepared::prepare,
};
use serde_json::{Value, json};

fn program(rule: &str) -> String {
    format!(
        r#"familiar Probe {{
        intent "Check the search" input x: int input y: int input b: bool
        propose assess when x > 0 sandbox wasm
        check "Condition" = {rule}
        check "Other" = y != 2
        view "Result" {{show b "Flag"}}
    }}"#
    )
}

fn report(x: i32, y: i32, b: bool) -> Value {
    json!({"revision":"probe","facts":{"x":x,"y":y,"b":b}})
}
fn finite() -> Value {
    json!({"version":1,"assumptions":[{"name":"Finite","rule":"x <= 2 and y <= 2"}]})
}

#[test]
fn requests_are_strict() {
    let src = program("b");
    assert!(generate(&json!({"source":src,"covered":false})).is_err());
    assert!(generate(&json!({"source":src,"covered":[{}]})).is_err());
    assert!(explain(&json!({"source":src,"granted":true,"evidence":report(1,0,false)})).is_err());
    assert!(explain(&json!({"source":src,"evidence":report(-1,0,true)})).is_err());
}

#[test]
#[ignore = "requires local Z3"]
fn exhaustive_minima_and_reachability() {
    let domain: Vec<_> = (0..=2)
        .flat_map(|x| (0..=2).flat_map(move |y| [true, false].map(|b| (x, y, b))))
        .collect();
    for rule in ["b and x == y", "b or x == 2", "x <= y", "y > 2"] {
        let src = program(rule);
        let p = prepare(&src).unwrap();
        let all: Vec<_> = domain
            .iter()
            .map(|&(x, y, b)| p.evaluate(&report(x, y, b)).unwrap())
            .collect();
        for &(x, y, b) in &domain {
            let r =
                explain(&json!({"source":src,"policy":finite(),"evidence":report(x,y,b)})).unwrap();
            let minimum = domain
                .iter()
                .zip(&all)
                .filter(|(_, a)| a.guard && a.checks.iter().all(|v| *v))
                .map(|(&(u, v, c), _)| {
                    (
                        (x != u) as usize + (y != v) as usize + (b != c) as usize,
                        x.abs_diff(u) + y.abs_diff(v),
                    )
                })
                .min();
            for i in 0..2 {
                assert_eq!(
                    r["checks"][i]["independent"],
                    all.iter()
                        .any(|a| a.guard && !a.checks[i] && a.checks[1 - i]),
                    "{r}"
                );
            }
            if let Some((count, distance)) = minimum {
                assert_eq!(r["status"], "minimum", "{r}");
                assert_eq!(r["changes"].as_array().unwrap().len(), count, "{r}");
                assert_eq!(r["distance"], distance, "{r}");
                let a = p.evaluate(&r["evidence"]).unwrap();
                assert!(a.guard && a.checks.iter().all(|v| *v));
            } else {
                assert_eq!(r["status"], "unreachable", "{r}");
            }
        }
    }
}

#[test]
#[ignore = "requires local Z3"]
fn generated_goals_replay_without_duplicates() {
    let src = program("b");
    let p = prepare(&src).unwrap();
    let r = generate(&json!({"source":src,"policy":finite()})).unwrap();
    assert_eq!(r["status"], "complete", "{r}");
    let mut covered = vec![];
    let mut goals = std::collections::HashSet::new();
    for case in r["cases"].as_array().unwrap() {
        let report = &case["evidence"];
        assert!(!covered.contains(report));
        covered.push(report.clone());
        for label in case["goals"].as_array().unwrap() {
            assert!(goals.insert(label.as_str().unwrap()));
        }
        let a = p.evaluate(report).unwrap();
        let outcome = if !a.guard {
            "skipped"
        } else if a.checks.iter().all(|v| *v) {
            "passed"
        } else {
            "failed"
        };
        assert_eq!(case["outcome"], outcome);
    }
    for label in [
        "Pass",
        "Eligible failure",
        "Guard false",
        "Only failing check · Condition",
        "Only failing check · Other",
        "b = true",
        "b = false",
        "x = 0",
        "x = 1",
        "x = 2",
    ] {
        assert!(goals.contains(label), "{label}: {r}");
    }
    let filled = generate(&json!({"source":src,"policy":finite(),"covered":covered})).unwrap();
    assert_eq!(filled, json!({"status":"complete","cases":[]}));
}

#[test]
#[ignore = "requires local Z3"]
fn distance_is_secondary_and_uses_wide_sum() {
    let src = program("x == 2147483647 or (b and y == 1)");
    let r = explain(&json!({"source":src,"evidence":report(1,0,false)})).unwrap();
    assert_eq!(r["distance"], 2147483646, "{r}");
    assert_eq!(r["requiredChanges"], json!([]));
    assert_eq!(r["changes"].as_array().unwrap().len(), 1);
    let src = program("x == 2147483647 and y == 2147483647");
    let r = explain(&json!({"source":src,"evidence":report(0,0,false)})).unwrap();
    assert_eq!(r["distance"], 4294967294u64, "{r}");
    assert_eq!(r["requiredChanges"], json!(["x", "y"]));
    assert_eq!(r["status"], "minimum");
}

#[test]
#[ignore = "requires local Z3"]
fn constrained_combinations_and_empty_domains() {
    let src = r#"familiar Flags { intent "Pairs" input a: bool input b: bool propose assess when a sandbox wasm check "B" = b view "Test" {show a "A"} }"#;
    let r = generate(&json!({"source":src})).unwrap();
    assert_eq!(r["cases"].as_array().unwrap().len(), 4);
    let policy = json!({"version":1,"assumptions":[{"name":"Impossible","rule":"a and not a"}]});
    assert_eq!(
        generate(&json!({"source":src,"policy":policy})).unwrap()["status"],
        "contradictory"
    );
    assert_eq!(explain(&json!({"source":src,"policy":policy,"evidence":{"revision":"demo","facts":{"a":false,"b":false}}})).unwrap()["status"],"contradictory");
}

#[test]
fn missing_solver_is_unresolved() {
    // Give this test its own PATH without mutating the shared process.
    if std::env::var_os("NOESIS_TEST_SOLVER_ABSENT").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "missing_solver_is_unresolved"])
            .env("NOESIS_TEST_SOLVER_ABSENT", "1")
            .env("PATH", dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let src = program("b");
    let g = generate(&json!({"source":src})).unwrap();
    assert_eq!(g["status"], "unresolved");
    assert_eq!(g["cases"], json!([]));
    let r = explain(&json!({"source":src,"evidence":report(1,0,false)})).unwrap();
    assert_eq!(r["status"], "unresolved");
    assert_eq!(r["failed"], json!(["Condition"]));
    assert!(r.get("evidence").is_none());
}
