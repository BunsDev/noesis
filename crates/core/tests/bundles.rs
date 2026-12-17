use noesis_core::{bundle, ledger::digest};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;
fn run(op: &str, v: &Value) -> Value {
    bundle::dispatch(op, v, &AtomicBool::new(false)).unwrap()
}
fn example(name: &str) -> Value {
    run("bundleExample", &json!({"name":name}))
}
fn verify(b: &Value) -> Value {
    run("bundleVerify", &json!({"bundle":b}))
}
fn seal(b: &mut Value) {
    let hashes: Vec<_> = [
        "version",
        "engine",
        "solver",
        "configuration",
        "project",
        "previous",
        "acknowledgement",
        "claim",
        "identities",
    ]
    .into_iter()
    .map(|k| b.get(k).map(digest))
    .collect();
    b["contentHash"] = json!(digest(&json!(["noesis/bundle/1", hashes])));
}
#[test]
fn structure_and_identity_are_checked_before_review() {
    let b = example("patch");
    let inspect = |x: &Value| {
        bundle::dispatch(
            "bundleInspect",
            &json!({"bundle":x}),
            &AtomicBool::new(false),
        )
    };
    assert!(inspect(&b).unwrap()["integrity"] == true);
    assert_eq!(
        inspect(&json!({"version":2})).unwrap_err().phase,
        "incompatible"
    );
    assert!(inspect(&json!("{\"version\":1,\"version\":1}")).is_err());
    assert!(inspect(&json!({"version":1})).is_err());
    let mut unknown = b.clone();
    unknown["authorization"] = json!(true);
    assert!(inspect(&unknown).is_err());
    let mut duplicated = b.clone();
    duplicated["project"]["programs"]
        .as_array_mut()
        .unwrap()
        .push(b["project"]["programs"][0].clone());
    assert!(inspect(&duplicated).is_err());
    for (path, new, expected) in [
        (
            "/source",
            json!(format!(
                "{}\n",
                b["project"]["programs"][0]["source"].as_str().unwrap()
            )),
            "source",
        ),
        (
            "/baseline",
            b["project"]["programs"][0]["source"].clone(),
            "baseline",
        ),
        ("/policy/assumptions", json!([]), "assumptions"),
        ("/policy/invariants", json!([]), "invariants"),
        ("/cases/0/evidence/revision", json!("another"), "evidence"),
        ("/cases/0/expect/outcome", json!("failed"), "expect"),
        ("/cases", json!([]), "length"),
    ] {
        let mut altered = b.clone();
        *altered["project"]["programs"][0].pointer_mut(path).unwrap() = new;
        let r = inspect(&altered).unwrap();
        assert_eq!(r["integrity"], false);
        assert!(
            r["discrepancies"][0]["path"]
                .as_str()
                .unwrap()
                .ends_with(expected),
            "{path}"
        );
    }
    let mut sorted = b.clone();
    sorted.as_object_mut().unwrap().sort_keys();
    assert_eq!(
        inspect(&json!(serde_json::to_string_pretty(&sorted).unwrap())).unwrap()["integrity"],
        true
    );
    assert!(
        bundle::dispatch("bundleVerify", &json!({"bundle":b}), &AtomicBool::new(true))
            .unwrap_err()
            .message
            .contains("cancelled")
    );
}
#[test]
fn independent_replay_refutes_a_resealed_false_pass() {
    let r = verify(&example("inconsistent"));
    assert_eq!(r["integrity"], true);
    assert_eq!(r["status"], "inconsistent");
    assert_eq!(r["local"]["programs"][0]["replay"]["failed"], 1);
    let mut b = example("reply");
    b["claim"]["programs"][0]["analysis"]["witnesses"][1]["candidate"]["accepted"] = json!(false);
    seal(&mut b);
    let r = verify(&b);
    assert_eq!(r["integrity"], true);
    assert_eq!(r["discrepancies"][0]["code"], "witness.invalid");
}
#[test]
#[ignore = "local Z3"]
fn valid_alternate_witness_reproduces_and_unsupported_configuration_does_not() {
    let mut b = example("reply");
    let facts = &mut b["claim"]["programs"][0]["analysis"]["witnesses"][1]["evidence"]["facts"];
    facts["expectedSession"] = json!(27);
    facts["observedSession"] = json!(27);
    b["solver"] = json!("Z3 4.12.0");
    seal(&mut b);
    let r = verify(&b);
    assert_eq!(r["status"], "reproduced", "{r}");
    assert_eq!(r["policy"], "failed");
    b["configuration"]["queriesMs"] = json!(0);
    seal(&mut b);
    assert_eq!(verify(&b)["status"], "incompatible");
}
#[test]
#[ignore = "local Z3"]
fn legitimate_review_is_exact_and_empty_has_no_obligations() {
    let b = example("tightening");
    let request = json!({"previous":b["previous"],"project":b["project"],"acknowledgement":b["claim"]["comparisonHash"]});
    let mut accepted = run("bundleCreate", &request);
    assert_eq!(verify(&accepted)["policy"], "passed");
    accepted["project"]["name"] = json!("Other");
    seal(&mut accepted);
    let r = verify(&accepted);
    assert_eq!(r["policy"], "review");
    assert!(
        r["discrepancies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "acknowledgement.stale")
    );
    let mut p = b["project"].clone();
    p["programs"][0]["cases"] = json!([]);
    let empty = run("bundleCreate", &json!({"project":p}));
    assert_eq!(verify(&empty)["policy"], "empty");
    let incompatible = run(
        "bundleCreate",
        &json!({"project":p,"previous":example("reply")["previous"]}),
    );
    assert_eq!(verify(&incompatible)["status"], "incompatible");
}
