//! Run the history benchmark first. See docs/BUNDLE_PERFORMANCE.md.
use noesis_core::{
    analysis, bundle, compiler,
    json::parse,
    ledger::digest,
    prepared::{Prepared, prepare},
    project,
};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    hint::black_box,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

fn pair(dir: &Path, n: usize, shape: &str) -> Value {
    let read =
        |role: &str| parse(&fs::read(dir.join(format!("{role}-{n}.json"))).unwrap()).unwrap();
    let mut pair = json!({});
    pair["previous"] = read("previous");
    pair["project"] = match shape {
        "unchanged" => read("previous"),
        "sparse" => read("project"),
        "dense" => {
            // Reference every report by a fresh revision; keep facts and all
            // assertions intact except the last changed case in the sparse mix.
            let mut current = read("project");
            for (i, case) in current["programs"][0]["cases"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                case["evidence"]["revision"] = json!(format!("updated-{i}"));
            }
            current
        }
        _ => unreachable!(),
    };
    pair
}

// Time to regain control after cancellation. The worker may finish before the signal.
fn cancellation(input: &Value) -> Option<u128> {
    let flag = AtomicBool::new(false);
    thread::scope(|s| {
        let worker = s.spawn(|| bundle::dispatch("bundleVerify", input, &flag));
        thread::sleep(Duration::from_millis(1));
        let start = Instant::now();
        flag.store(true, Ordering::Relaxed);
        match worker.join().unwrap() {
            Ok(r) => {
                assert_eq!(r["status"], "reproduced");
                None
            }
            Err(e) => {
                assert!(e.message.contains("cancelled"), "{e}");
                Some(start.elapsed().as_nanos())
            }
        }
    })
}

fn timed<T>(
    samples: &mut Vec<(&'static str, u128)>,
    key: &'static str,
    f: impl FnOnce() -> T,
) -> T {
    let start = Instant::now();
    let out = black_box(f());
    samples.push((key, start.elapsed().as_nanos()));
    out
}

fn profile(dir: &Path, n: usize, shape: &str, csv: &mut File) {
    let pair = pair(&dir.with_file_name("history-perf"), n, shape);
    let file = dir.join(format!("{shape}-{n}.noesis-bundle.json"));
    let flag = AtomicBool::new(false);
    let create = || bundle::dispatch("bundleCreate", &pair, &flag).unwrap();
    let b = create();
    let claim = &b["claim"];
    let expected = if shape == "unchanged" {
        "passed"
    } else {
        "failed"
    };
    assert_eq!(claim["status"], expected);
    assert_eq!(claim["currentStatus"], "passed");
    let changed = match shape {
        "unchanged" => 0,
        "sparse" => 1,
        _ => n,
    };
    assert_eq!(claim["programs"][0]["replay"]["changed"], changed);
    let encoded = serde_json::to_vec(&b).unwrap();
    fs::write(&file, &encoded).unwrap();
    if shape == "dense" {
        fs::write(
            dir.join(format!("dense-{n}.json")),
            serde_json::to_vec_pretty(&pair["project"]).unwrap(),
        )
        .unwrap();
    }
    let mut input = json!({});
    input["bundle"] = b;
    let b = &input["bundle"];
    let prior = &pair["previous"]["programs"][0];
    let current = &pair["project"]["programs"][0];
    let single = json!({"project":pair["project"]});
    let source = current["source"].as_str().unwrap();
    let analysis_request =
        json!({"source":source,"policy":current["policy"],"baseline":current["baseline"]});
    let mut reference = None;
    for trial in 0..6 {
        let mut t = vec![];
        let bytes = timed(&mut t, "read", || fs::read(&file).unwrap());
        let decoded = timed(&mut t, "decode", || parse(&bytes).unwrap());
        assert_eq!(decoded, *b);
        drop(decoded);
        let prepared = timed(&mut t, "prepare", || Prepared::new(source).unwrap());
        timed(&mut t, "cached", || prepare(source).unwrap());
        timed(&mut t, "compile", || compiler::compile(&prepared));
        let valid = timed(&mut t, "validate", || {
            project::dispatch("projectValidate", &single).unwrap()
        });
        let hash = timed(&mut t, "digest", || digest(&pair["project"]));
        assert_eq!(valid["projectHash"], hash);
        let tested = timed(&mut t, "test", || {
            project::dispatch("projectTest", &single).unwrap()
        });
        assert_eq!(tested["status"], "passed");
        assert_eq!(tested["total"], n);
        drop(tested);
        let r = timed(&mut t, "replay", || {
            project::historical_cases(prior, current, &flag).unwrap()
        });
        assert_eq!(r, b["claim"]["programs"][0]["replay"]);
        drop(r);
        let (a, h) = timed(&mut t, "formal", || {
            (
                analysis::analyze(&analysis_request).unwrap(),
                analysis::historical(prior, current).unwrap(),
            )
        });
        assert_eq!(a["status"], "complete");
        assert_eq!(h["status"], "complete");
        let witnesses = h["witnesses"].as_array().unwrap();
        timed(&mut t, "witness", || {
            for w in witnesses {
                analysis::check_witness(Some(prior), current, w).unwrap();
            }
        });
        let inspection = timed(&mut t, "inspect", || {
            bundle::dispatch("bundleInspect", &input, &flag).unwrap()
        });
        assert_eq!(inspection["integrity"], true);
        drop(inspection);
        let created = timed(&mut t, "create", create);
        assert_eq!(serde_json::to_vec(&created).unwrap(), encoded);
        drop(created);
        let result = timed(&mut t, "verify", || {
            bundle::dispatch("bundleVerify", &input, &flag).unwrap()
        });
        assert_eq!(
            result["status"], "reproduced",
            "{}",
            result["discrepancies"]
        );
        assert_eq!(result["policy"], expected);
        assert_eq!(result["local"], b["claim"]);
        let report = timed(&mut t, "serialize", || serde_json::to_vec(&result).unwrap());
        if let Some(prior) = &reference {
            assert_eq!(&report, prior);
        }
        if let Some(d) = cancellation(&input) {
            t.push(("cancel", d));
        }
        if trial != 0 {
            for (phase, ns) in t {
                writeln!(
                    csv,
                    "{n},{shape},{trial},{phase},{ns},{},{}",
                    encoded.len(),
                    report.len()
                )
                .unwrap();
            }
        }
        reference = Some(report);
    }
}

#[test]
#[ignore = "release bundle profile with local Z3 and history fixtures"]
fn bundle_profile() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qualification/bundle-perf");
    fs::create_dir_all(&dir).unwrap();
    let mut csv = File::create(dir.join("phases.csv")).unwrap();
    writeln!(
        csv,
        "cases,shape,trial,phase,wall_ns,bundle_bytes,review_bytes"
    )
    .unwrap();
    for n in [10, 100, 1000, 10000] {
        for shape in ["unchanged", "sparse", "dense"] {
            profile(&dir, n, shape, &mut csv);
            println!("Completed {shape} at {n} cases");
        }
    }
}
