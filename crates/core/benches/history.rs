//! Run with cargo test --release --locked -p noesis-core --bench history -- --ignored --nocapture
use noesis_core::{historical, project};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const PATCH: &str = include_str!("../../../examples/patch.noe");

// Match the patch mix in projects.rs, substituting one impossible count for
// the final case. In the candidate that case now tests a normal count.
fn workload(n: usize) -> Value {
    let mut project = json!({
        "version": 1,
        "name": "Release review",
        "programs": [{
            "name": "Patch", "source": PATCH, "baseline": PATCH,
            "policy": {"version": 1, "invariants": [{"name": "Possible", "rule": "passed <= total"}]}
        }]
    });
    let cases = (0..n).map(|i| {
        let total = if i % 19 == 0 { 0 } else { 10 + (i / 8) % 200 };
        let passed = total - usize::from(total > 0 && i % 5 == 1);
        let flaky = usize::from(total > 0 && i % 7 == 4);
        let clean = i % 11 != 2;
        let (total, passed, flaky, clean) = if i + 1 == n {
            (1, 2, 0, true)
        } else {
            (total, passed, flaky, clean)
        };
        let outcome = if total == 0 {
            "skipped"
        } else if passed == total && flaky == 0 && clean {
            "passed"
        } else {
            "failed"
        };
        json!({
            "name": format!("Patch {i}"),
            "evidence": {
                "revision": format!("r{i}"),
                "facts": {"total": total, "passed": passed, "flaky": flaky, "clean": clean}
            },
            "expect": {
                "eligible": total > 0, "outcome": outcome,
                "beliefs": {"complete": total > 0 && total == passed},
                "checks": {"Clean build": clean}
            }
        })
    });
    project["programs"][0]["cases"] = Value::Array(cases.collect());
    let mut request = json!({});
    request["previous"] = project.clone();
    let p = &mut project["programs"][0];
    p["source"] = json!(PATCH.replace("passed == total", "passed >= total"));
    p["policy"]["assumptions"] = json!([{"name":"Filter","rule":"passed <= total"}]);
    p["cases"][n - 1]["evidence"]["facts"]["passed"] = json!(1);
    p["cases"][n - 1]["expect"]["outcome"] = json!("passed");
    p["cases"][n - 1]["expect"]["beliefs"]["complete"] = json!(true);
    request["project"] = project;
    request
}

fn run(request: &Value, cancel: &AtomicBool) -> noesis_core::Result<Value> {
    historical::dispatch("historicalReview", request, cancel)
}

fn cancellation(request: &Value) -> Option<u128> {
    let flag = AtomicBool::new(false);
    thread::scope(|s| {
        let worker = s.spawn(|| run(request, &flag));
        thread::sleep(Duration::from_millis(1));
        let now = Instant::now();
        flag.store(true, Ordering::Relaxed);
        match worker.join().unwrap() {
            Ok(report) => {
                assert_eq!(report["status"], "failed");
                None
            }
            Err(err) => {
                assert!(err.message.contains("cancelled"), "{err}");
                Some(now.elapsed().as_nanos())
            }
        }
    })
}

#[test]
#[ignore = "release historical review profile with local Z3"]
fn historical_profile() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qualification/history-perf");
    fs::create_dir_all(&dir).unwrap();
    let mut csv = File::create(dir.join("review.csv")).unwrap();
    writeln!(csv, "cases,review_ns,replay_ns,cancel_join_ns,report_bytes").unwrap();
    for n in [10, 100, 1000, 10000] {
        let req = workload(n);
        for label in ["previous", "project"] {
            fs::write(
                dir.join(format!("{label}-{n}.json")),
                serde_json::to_vec_pretty(&req[label]).unwrap(),
            )
            .unwrap();
        }
        let cancel = AtomicBool::new(false);
        let mut reference = None;
        for round in 0..10 {
            let start = Instant::now();
            let r = run(&req, &cancel).unwrap();
            let wall = start.elapsed().as_nanos();
            assert_eq!(r["currentStatus"], "passed");
            assert_eq!(r["status"], "failed");
            let start = Instant::now();
            let cases = project::historical_cases(
                &req["previous"]["programs"][0],
                &req["project"]["programs"][0],
                &cancel,
            )
            .unwrap();
            let replay = start.elapsed().as_nanos();
            assert_eq!(cases, r["programs"][0]["replay"]);
            assert_eq!(cases["total"], n);
            assert_eq!(cases["failed"], 1);
            assert_eq!(cases["changed"], 1);
            let bytes = serde_json::to_vec(&r).unwrap();
            if let Some(expected) = &reference {
                assert_eq!(&bytes, expected);
            }
            let latency = cancellation(&req);
            if round > 0 {
                writeln!(
                    csv,
                    "{n},{wall},{replay},{},{}",
                    latency.map(|v| v.to_string()).unwrap_or_default(),
                    bytes.len()
                )
                .unwrap();
            }
            reference = Some(bytes);
        }
    }
}
