use noesis_core::analysis::{analyze, check_witness, historical};
use serde_json::{Value, json};

fn pair() -> (Value, Value) {
    let snapshot = |inputs: &str, rule: &str, domain: &str| {
        let source = format!(
            r#"familiar Probe {{
                intent "Compare decisions" {inputs}
                propose assess when true sandbox wasm
                check "Pass" = {rule}
                view "Result" {{ show a "Flag" }}
            }}"#
        );
        json!({"source":source,"policy":{"version":1,
            "assumptions":[{"name":"Domain","rule":domain}],
            "invariants":[{"name":"Required","rule":rule}]}})
    };
    let old = snapshot("input a: bool input b: bool input c: bool", "a", "b");
    let mut new = snapshot("input c: bool input b: bool input a: bool", "not a", "c");
    new["baseline"] = old["source"].clone();
    (old, new)
}

fn trace(rule: &str, pass: bool) -> Value {
    json!({"guard":true,"guardRule":"true","accepted":pass,"beliefs":[],
        "checks":[{"label":"Pass","rule":rule,"value":pass}]})
}

#[test]
fn independent_truth_table_accepts_every_valid_model_only() {
    let (old, new) = pair();
    for assignment in 0..8 {
        let a = assignment & 1 != 0;
        let b = assignment & 2 != 0;
        let c = assignment & 4 != 0;
        let current = json!({"evidence":{"revision":"analysis-1","facts":{"a":a,"b":b,"c":c}},
            "candidate":trace("not a",!a),"baseline":trace("a",a)});
        for (kind, valid) in [("widened", c && !a), ("narrowed", c && a)] {
            let mut witness = current.clone();
            witness["kind"] = json!(kind);
            assert_eq!(
                check_witness(None, &new, &witness).is_ok(),
                valid,
                "{witness}"
            );
        }
        let common = b && c;
        for (kind, group, name, valid) in [
            ("admitted", "", "", !b && c),
            ("excluded", "", "", b && !c),
            ("widened", "", "", common && !a),
            ("narrowed", "", "", common && a),
            ("widenedOutside", "", "", !common && !a),
            ("narrowedOutside", "", "", !common && a),
            ("predicateGained", "assumptions", "Domain", !b && c),
            ("predicateLost", "assumptions", "Domain", b && !c),
            ("predicateGained", "invariants", "Required", !a),
            ("predicateLost", "invariants", "Required", a),
            ("violation", "invariants", "Required", b && !a),
        ] {
            let mut witness = current.clone();
            witness["kind"] = json!(kind);
            witness["oldDomain"] = json!(b);
            witness["newDomain"] = json!(c);
            if !name.is_empty() {
                witness["name"] = json!(name);
                witness["group"] = json!(group);
            }
            let result = check_witness(Some(&old), &new, &witness);
            assert_eq!(result.is_ok(), valid, "{witness} {result:?}");
        }
    }
}

#[test]
fn current_violation_requires_named_false_property_and_exact_trace() {
    let (_, mut new) = pair();
    new["policy"]["invariants"][0]["rule"] = json!("a");
    let mut w = json!({"kind":"violation","name":"Required","candidate":trace("not a",true),
        "evidence":{"revision":"analysis-1","facts":{"a":false,"b":false,"c":true}}});
    for b in [false, true] {
        w["evidence"]["facts"]["b"] = json!(b);
        check_witness(None, &new, &w).unwrap();
    }
    for (path, value) in [
        ("/name", json!("Missing")),
        ("/candidate/checks/0/value", json!(false)),
        ("/candidate/guardRule", json!("false")),
        ("/evidence/revision", json!("manual")),
        ("/evidence/facts/c", json!(false)),
        ("/evidence/facts/a", json!(1)),
    ] {
        let mut changed = w.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(check_witness(None, &new, &changed).is_err(), "{path}");
    }
    w["group"] = json!("invariants");
    assert!(check_witness(None, &new, &w).is_err());
}

#[test]
#[ignore = "requires local Z3"]
fn emitted_witnesses_replay_and_reject_modified_metadata() {
    let (old, mut new) = pair();
    let report = historical(&old, &new).unwrap();
    assert_eq!(report["status"], "complete");
    let rows = report["witnesses"].as_array().unwrap();
    assert_eq!(rows.len(), 12);
    for w in rows {
        check_witness(Some(&old), &new, w).unwrap();
        for field in ["oldDomain", "baseline", "kind", "unexpected"] {
            let mut changed = w.clone();
            changed[field] = Value::Null;
            assert!(check_witness(Some(&old), &new, &changed).is_err());
        }
    }
    new["policy"]["invariants"][0]["rule"] = json!("a");
    let report = analyze(&new).unwrap();
    assert_eq!(report["status"], "complete");
    let rows = report["witnesses"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for w in rows {
        check_witness(None, &new, w).unwrap();
    }
}
