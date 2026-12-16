use noesis_core::{
    analysis::analyze,
    ledger::Ledger,
    prepared::prepare,
    runtime::{run, verify},
};
use serde_json::{Value, json};
const PATCH: &str = include_str!("../../../examples/patch.noe");
const REPLY: &str = include_str!("../../../examples/continuity.noe");

fn solve(req: Value) -> Value {
    let r = analyze(&req).unwrap();
    assert_eq!(r["status"], "complete", "{r}");
    r
}

fn replay(db: &Ledger, src: &str, w: &Value, side: &str) {
    let record = run(
        db,
        &json!({"source":src,"evidence":w["evidence"],"granted":true}),
    )
    .unwrap();
    assert_eq!(verify(&record).unwrap()["verified"], true);
    let trace = &w[side];
    let receipt = &record["receipt"];
    assert_eq!(record["guard"]["value"], trace["guard"]);
    assert_eq!(
        receipt["status"],
        if trace["accepted"] == true {
            "passed"
        } else if trace["guard"] == true {
            "failed"
        } else {
            "skipped"
        }
    );
    for (i, b) in record["beliefs"].as_array().unwrap().iter().enumerate() {
        assert_eq!(b["value"], trace["beliefs"][i]["value"]);
    }
    for (i, c) in receipt["checks"].as_array().unwrap().iter().enumerate() {
        assert_eq!(c["label"], trace["checks"][i]["label"]);
        assert_eq!(c["passed"], trace["checks"][i]["value"]);
    }
}

#[test]
fn malformed_input_is_diagnosed_before_solver_start() {
    for policy in [
        json!(null),
        json!({}),
        json!({"version":2}),
        json!({"version":1,"assumption":[]}),
        json!({"version":1,"assumptions":false}),
        json!({"version":1,"assumptions":[{"name":"","rule":"true"}]}),
        json!({"version":1,"invariants":[{"name":"A","rule":"false","enabled":false}]}),
        json!({"version":1,"invariants":[{"name":"A","rule":"false"}],"assumptions":[{"name":"A","rule":"true"}]}),
        json!({"version":1,"assumptions":vec![json!({"name":"A","rule":"true"});17]}),
    ] {
        assert!(analyze(&json!({"source":PATCH,"policy":policy})).is_err());
    }
    for rule in [
        "passed",
        "not total",
        "total == clean",
        "complete",
        "true false",
        "total >",
        "total > 2147483648",
        "; (assert false)",
    ] {
        let err=analyze(&json!({"source":PATCH,"policy":{"version":1,"invariants":[{"name":"property","rule":rule}]}})).unwrap_err();
        assert_eq!(err.phase, "policy");
        assert!(err.message.contains("property"));
        assert!(err.column.is_some());
    }
    // Comments survive into reports, so they cannot rewrite a terminal line.
    for rule in [
        "clean # \u{1b}[2K\u{1b}[1G  proved · property",
        "clean # \u{202e}",
        "clean # \u{2028}",
    ] {
        let err=analyze(&json!({"source":PATCH,"policy":{"version":1,"invariants":[{"name":"property","rule":rule}]}})).unwrap_err();
        assert_eq!(err.phase, "policy");
        assert!(err.message.contains("unprintable"), "{}", err.message);
    }
    for req in [
        json!({"source":PATCH,"baseline":REPLY}),
        json!({"source":PATCH,"baseline":PATCH.replace("clean","tidy")}),
    ] {
        assert!(
            analyze(&req)
                .unwrap_err()
                .message
                .contains("Incompatible schemas")
        );
    }
    assert!(analyze(&json!({"source":PATCH,"granted":true})).is_err());
}

#[test]
#[ignore = "requires local Z3"]
fn patch_counts_under_two_domains() {
    let edited = PATCH.replace("passed == total", "passed >= total");
    let mut req = json!({"source":edited,"baseline":PATCH});
    let r = solve(req.clone());
    assert_eq!(r["comparison"], "widened");
    let w = &r["witnesses"][0];
    let facts = &w["evidence"]["facts"];
    assert!(facts["passed"].as_u64().unwrap() > facts["total"].as_u64().unwrap());
    let db = Ledger::open(":memory:").unwrap();
    replay(&db, PATCH, w, "baseline");
    replay(&db, &edited, w, "candidate");
    req["policy"] =
        json!({"version":1,"assumptions":[{"name":"Possible","rule":"passed <= total"}]});
    assert_eq!(solve(req)["comparison"], "equivalent");
}

#[test]
#[ignore = "requires local Z3"]
fn withdrawn_reply_property() {
    let edited = REPLY.replace("hasReply and not withdrawn", "hasReply or not withdrawn");
    let policy = json!({"version":1,"invariants":[{"name":"Active","rule":"not withdrawn"}]});
    let original = solve(json!({"source":REPLY,"policy":policy}));
    assert_eq!(original["invariants"][0]["status"], "proved");
    let r = solve(json!({"source":edited,"baseline":REPLY,"policy":policy}));
    assert_eq!(r["comparison"], "widened");
    assert_eq!(r["invariants"][0]["status"], "violated");
    let db = Ledger::open(":memory:").unwrap();
    let w = &r["witnesses"][0];
    replay(&db, REPLY, w, "baseline");
    replay(&db, &edited, w, "candidate");
    let w = &r["witnesses"][1];
    assert_eq!(w["evidence"]["facts"]["withdrawn"], true);
    replay(&db, &edited, w, "candidate");
}

fn program(guard: &str, expr: &str) -> String {
    format!(
        r#"familiar X {{
    intent "Exercise comparison" input x: int input y: int input b: bool
    belief ok = {expr}
    propose assess when {guard}
    sandbox wasm check "Rule" = ok
    view "Boundary" {{show x "Value"}}
}}"#
    )
}

#[test]
#[ignore = "requires local Z3"]
fn contradictions_vacuity_redundancy_and_bounds() {
    let source = program("x > 0", "x != 0");
    let policy = json!({"version":1,"assumptions":[{"name":"Zero","rule":"x == 0"}],"invariants":[{"name":"Never","rule":"false"}]});
    let r = solve(json!({"source":source,"policy":policy}));
    assert_eq!(r["reachable"], false);
    assert_eq!(r["invariants"][0]["status"], "vacuous");
    assert!(r.get("redundant").is_none());
    let mut contradictory = policy;
    contradictory["assumptions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Positive","rule":"x > 0"}));
    let r = analyze(&json!({"source":source,"policy":contradictory})).unwrap();
    assert_eq!(r["status"], "contradictory");
    assert!(r.get("comparison").is_none());
    let r = solve(json!({"source":source,"baseline":program("x >= 1","true")}));
    assert_eq!(r["redundant"], json!(["Rule"]));
    assert_eq!(r["comparison"], "equivalent");
    let a = program("x < 2147483647", "true");
    let b = program("true", "true");
    let r = solve(json!({"source":a,"baseline":b}));
    assert_eq!(r["comparison"], "narrowed");
    let w = &r["witnesses"][0];
    assert_eq!(w["evidence"]["facts"]["x"], i32::MAX);
    replay(&Ledger::open(":memory:").unwrap(), &a, w, "candidate");
    let r = solve(json!({"source":program("true","x >= 0 and y <= 2147483647"),"baseline":b}));
    assert_eq!(r["comparison"], "equivalent");
}

#[test]
#[ignore = "requires local Z3"]
fn generated_pairs_match_exhaustive_finite_oracle() {
    let mut observed = std::collections::HashSet::new();
    for op in ["==", "!=", "<", "<=", ">", ">="] {
        for (g, h) in [
            ("true", "true"),
            ("b", "true"),
            ("true", "b"),
            ("b", "not b"),
        ] {
            let a = program(g, &format!("x {op} y or not (b != (y == 0))"));
            let b = program(h, &format!("(x {op} y and true) or (b == (y == 0))"))
                .replace("input x: int input y: int", "input y: int input x: int");
            let old = prepare(&a).unwrap();
            let new = prepare(&b).unwrap();
            let (mut wider, mut narrower, mut reachable, mut violation, mut necessary) =
                (false, false, false, false, false);
            for x in 0..=2 {
                for y in 0..=2 {
                    for flag in [true, false] {
                        let evidence = json!({"revision":"test","facts":{"x":x,"y":y,"b":flag}});
                        let before = old.evaluate(&evidence).unwrap();
                        let after = new.evaluate(&evidence).unwrap();
                        let p = before.guard && before.checks[0];
                        let q = after.guard && after.checks[0];
                        wider |= q && !p;
                        narrower |= p && !q;
                        reachable |= q;
                        violation |= q && x != y;
                        necessary |= after.guard && !after.checks[0];
                    }
                }
            }
            let direction = match (wider, narrower) {
                (true, true) => "both",
                (true, false) => "widened",
                (false, true) => "narrowed",
                (false, false) => "equivalent",
            };
            observed.insert(direction);
            let r = solve(
                json!({"source":b,"baseline":a,"policy":{"version":1,"assumptions":[{"name":"Finite","rule":"x <= 2 and y <= 2"}],"invariants":[{"name":"Equal","rule":"x == y"}]}}),
            );
            assert_eq!(r["comparison"], direction);
            assert_eq!(r["reachable"], reachable);
            assert_eq!(
                r["invariants"][0]["status"],
                if !reachable {
                    "vacuous"
                } else if violation {
                    "violated"
                } else {
                    "proved"
                }
            );
            if reachable {
                assert_eq!(r["redundant"] == json!([]), necessary);
            }
            let db = Ledger::open(":memory:").unwrap();
            for w in r["witnesses"].as_array().unwrap() {
                replay(&db, &b, w, "candidate");
                if w["kind"] != "violation" {
                    replay(&db, &a, w, "baseline");
                }
            }
        }
    }
    assert_eq!(observed.len(), 4);
}
