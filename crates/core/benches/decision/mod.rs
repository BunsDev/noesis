// Run this ignored test alone in release mode. CPU measurements include all process threads.
use super::*;
use crate::language::{Program, bind, parse};
use std::{hint::black_box, time::Instant};

fn cpu_us() -> i64 {
    // Darwin and Linux define CLOCKS_PER_SEC as 10^6.
    unsafe extern "C" {
        fn clock() -> std::ffi::c_long;
    }
    // SAFETY: clock has no parameters or caller-side invariants.
    unsafe { clock() as i64 }
}

fn measure<T>(case: &str, n: usize, mut f: impl FnMut(usize) -> T) {
    let mut wall = vec![];
    let mut cpu = vec![];
    for round in 0..16 {
        let t = Instant::now();
        let c = cpu_us();
        for j in 0..n {
            black_box(f(if round % 2 == 0 { j % 2 } else { 1 - j % 2 }));
        }
        let cost = cpu_us() - c;
        if round > 0 {
            wall.push(t.elapsed().as_nanos() / n as u128);
            cpu.push(cost * 1000 / n as i64);
        }
    }
    wall.sort_unstable();
    cpu.sort_unstable();
    println!(
        "{case:<20} {n:5}  wall ns {:>9} [{:>9},{:>9}] cpu ns {:>9} [{:>9},{:>9}]",
        wall[7], wall[3], wall[11], cpu[7], cpu[3], cpu[11]
    );
}

fn evaluate(p: &Program, input: &Value) -> (Vec<Scalar>, bool, Vec<bool>) {
    let (_, mut values) = bind(p, input).unwrap();
    for b in &p.beliefs {
        values.push(b.predicate.node.eval(&values));
    }
    let guard = p.when.node.eval(&values) == Scalar::Bool(true);
    let checks = p
        .checks
        .iter()
        .map(|c| c.predicate.node.eval(&values) == Scalar::Bool(true))
        .collect();
    (values, guard, checks)
}

fn exercise(src: &str, mut report: Value, key: &str, other: Value) {
    let p = parse(src).unwrap();
    // prepared-only begin
    let prepared = prepare(src).unwrap();
    // prepared-only end
    println!("{}", p.familiar);
    let mut inputs = [report.clone(), Value::Null];
    report["facts"][key] = other;
    report["revision"] = json!("variant");
    inputs[1] = report;
    let requests = inputs
        .each_ref()
        .map(|e| json!({"source":src,"evidence":e,"granted":true}));
    let db = Ledger::open(":memory:").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = Ledger::open(dir.path().join("profile.sqlite").to_str().unwrap()).unwrap();
    let records = requests.each_ref().map(|r| run(&db, r).unwrap());
    for i in 0..2 {
        let (values, guard, checks) = evaluate(&p, &inputs[i]);
        assert!(guard);
        // prepared-only begin
        let current = prepared.evaluate(&inputs[i]).unwrap();
        assert_eq!(current.values, values);
        assert_eq!(current.guard, guard);
        assert_eq!(current.checks, checks);
        let preview = plan(src, &inputs[i]).unwrap();
        assert_eq!(preview.values, values);
        assert_eq!(preview.snapshot["guard"]["value"], guard);
        assert_eq!(prepared.worker().unwrap().execute(&values).unwrap(), checks);
        // prepared-only end
        assert_eq!(
            Worker::prepare(&p).unwrap().execute(&values).unwrap(),
            checks
        );
        assert_eq!(verify(&records[i]).unwrap()["verified"], true);
        assert_eq!(records[i]["receipt"]["status"], outcome(&checks).0);
    }
    measure("parse + emit", 100, |_| {
        compile(&parse(black_box(src)).unwrap())
    });
    measure("fresh evaluation", 100, |i| {
        evaluate(&parse(black_box(src)).unwrap(), &inputs[i])
    });
    measure("parsed evaluation", 1000, |i| evaluate(&p, &inputs[i]));
    // prepared-only begin
    measure("cold preparation", 100, |_| {
        Prepared::new(black_box(src)).unwrap()
    });
    measure("warm evaluation", 1000, |i| {
        prepared.evaluate(&inputs[i]).unwrap()
    });
    let mut series = prepared.series();
    for e in inputs.iter().cycle().take(4) {
        assert_eq!(series.evaluate(e).unwrap(), &prepared.evaluate(e).unwrap());
    }
    measure("incremental", 1000, |i| {
        black_box(series.evaluate(&inputs[i]).unwrap());
    });
    // prepared-only end
    measure("preview", 100, |i| plan(src, &inputs[i]).unwrap().snapshot);
    let slots = inputs.each_ref().map(|e| evaluate(&p, e).0);
    measure("wasm + execute", 100, |i| {
        Worker::prepare(&p).unwrap().execute(&slots[i]).unwrap()
    });
    // prepared-only begin
    measure("reused module", 100, |i| {
        prepared.worker().unwrap().execute(&slots[i]).unwrap()
    });
    // prepared-only end
    measure("record memory", 30, |i| run(&db, &requests[i]).unwrap());
    measure("record file", 4, |i| run(&file, &requests[i]).unwrap());
    measure("verify", 60, |i| verify(&records[i]).unwrap());
    measure("canonical record", 100, |i| {
        crate::ledger::canonical(&records[i])
    });
    measure("history 50", 4, |_| db.list(50).unwrap());
}

#[test]
#[ignore = "release microbenchmark"]
fn decision_profile() {
    for (name, key, other) in [
        ("patch", "passed", json!(11)),
        ("research", "reviewed", json!(true)),
        ("continuity", "observedSession", json!(42)),
    ] {
        println!("{name}");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let read = |ext: &str| std::fs::read_to_string(root.join(format!("{name}.{ext}"))).unwrap();
        exercise(
            &read("noe"),
            serde_json::from_str(&read("json")).unwrap(),
            key,
            other,
        );
    }
    let mut source = "familiar Large { intent \"Large\" ".to_string();
    let mut facts = json!({});
    for i in 0..32 {
        source += &format!("input x{i}: int ");
        facts[format!("x{i}")] = json!(i);
    }
    for i in 0..32 {
        source += &format!("belief b{i} = x{i} >= {i} and x{i} < 100 ");
    }
    source += "propose assess when x0 == 0 sandbox wasm ";
    for i in 0..32 {
        source += &format!("check \"Check {i}\" = b{i} or x{i} == 101 ");
    }
    source += "view \"Large\" { show x0 \"First\" } }";
    exercise(
        &source,
        json!({"revision":"first","facts":facts}),
        "x31",
        json!(1),
    );
}
