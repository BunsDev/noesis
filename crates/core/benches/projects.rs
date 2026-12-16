//! cargo test --release --locked -p noesis-core --bench projects -- --ignored --nocapture
use noesis_core::{
    analysis::analyze,
    prepared::{Prepared, prepare},
    project::dispatch,
};
use serde_json::{Value, json};
use std::{hint::black_box, io::Write, time::Instant};

const PATCH: &str = include_str!("../../../examples/patch.noe");

fn cpu() -> i64 {
    unsafe extern "C" {
        fn clock() -> std::ffi::c_long;
    }
    // SAFETY: clock has no inputs. POSIX clock ticks are microseconds.
    unsafe { clock() as i64 }
}

fn measure<T>(repeat: usize, mut f: impl FnMut() -> T) -> (u128, i64) {
    let start = Instant::now();
    let c = cpu();
    for _ in 0..repeat {
        black_box(f());
    }
    let elapsed_cpu = cpu() - c;
    (
        start.elapsed().as_nanos() / repeat as u128,
        elapsed_cpu * 1000 / repeat as i64,
    )
}

fn incremental(p: &Prepared, cases: &[Value]) -> usize {
    let mut series = p.series();
    cases
        .iter()
        .filter(|case| {
            let e = black_box(series.evaluate(&case["evidence"]).unwrap());
            e.guard && e.checks.iter().all(|v| *v)
        })
        .count()
}

fn workload(n: usize) -> Value {
    let cases:Vec<_>=(0..n).map(|i|{
        let total=if i%19==0{0}else{10+(i/8)%200};
        let passed=total-usize::from(total>0 && i%5==1);
        let flaky=usize::from(total>0 && i%7==4);
        let clean=i%11!=2;
        let outcome=if total==0{"skipped"}else if passed==total && flaky==0 && clean{"passed"}else{"failed"};
        json!({"name":format!("Patch {i}"),"evidence":{"revision":format!("r{i}"),"facts":{"total":total,"passed":passed,"flaky":flaky,"clean":clean}},
               "expect":{"eligible":total>0,"outcome":outcome,"beliefs":{"complete":total>0 && total==passed},"checks":{"Clean build":clean}}})
    }).collect();
    json!({"project":{"version":1,"name":"Release review","programs":[{"name":"Patch","source":PATCH,
        "baseline":PATCH.replace("passed == total","passed >= total"),
        "policy":{"version":1,"assumptions":[{"name":"Possible","rule":"passed <= total"}],"invariants":[{"name":"Clean","rule":"clean"}]},
        "cases":cases}]}})
}

#[test]
#[ignore = "release project profile with Z3"]
fn project_profile() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qualification/perf");
    std::fs::create_dir_all(&dir).unwrap();
    let mut csv = std::fs::File::create(dir.join("projects.csv")).unwrap();
    writeln!(csv, "size,phase,wall_ns,cpu_ns").unwrap();
    for n in [10, 100, 1000, 10000] {
        let req = workload(n);
        let file = tempfile::NamedTempFile::new_in(&dir).unwrap();
        std::fs::write(
            file.path(),
            serde_json::to_vec_pretty(&req["project"]).unwrap(),
        )
        .unwrap();
        let raw = &req["project"]["programs"][0];
        let cases = raw["cases"].as_array().unwrap();
        let analysis = json!({"source":PATCH,"baseline":raw["baseline"],"policy":raw["policy"]});
        let current = prepare(PATCH).unwrap();
        let mut series = current.series();
        for case in cases {
            let e = &case["evidence"];
            assert_eq!(series.evaluate(e).unwrap(), &current.evaluate(e).unwrap());
        }
        let expected = cases
            .iter()
            .filter(|c| c["expect"]["outcome"] == "passed")
            .count();
        let result = dispatch("projectTest", &req).unwrap();
        assert_eq!(result["total"], n);
        assert_eq!(
            result["status"], "passed",
            "{:?}",
            result["programs"][0]["cases"][0]
        );
        println!(
            "{n} reports, {} bytes",
            file.as_file().metadata().unwrap().len()
        );
        let repetitions = (5000 / n).max(1);
        let mut phases = [
            "prepare",
            "owned",
            "incremental",
            "two_threads",
            "load",
            "test",
            "analysis",
            "serialize",
        ];
        for round in 0..10 {
            for phase in phases {
                let (wall, cpu) = match phase {
                    "prepare" => measure(50, || Prepared::new(black_box(PATCH)).unwrap()),
                    "owned" => measure(repetitions, || {
                        let passes = cases
                            .iter()
                            .filter(|case| {
                                let e = black_box(current.evaluate(&case["evidence"]).unwrap());
                                e.guard && e.checks.iter().all(|v| *v)
                            })
                            .count();
                        assert_eq!(passes, expected);
                    }),
                    "incremental" => measure(repetitions, || {
                        assert_eq!(incremental(&current, cases), expected)
                    }),
                    "two_threads" => measure(1, || {
                        let (left, right) = cases.split_at(n / 2);
                        let passes = std::thread::scope(|s| {
                            let worker = s.spawn(|| incremental(&current, left));
                            incremental(&current, right) + worker.join().unwrap()
                        });
                        assert_eq!(passes, expected);
                    }),
                    "load" => measure(1, || {
                        let bytes = std::fs::read(file.path()).unwrap();
                        let mut request = json!({});
                        request["project"] = serde_json::from_slice(&bytes).unwrap();
                        dispatch("projectValidate", &request).unwrap()
                    }),
                    "test" => measure(1, || dispatch("projectTest", &req).unwrap()),
                    "analysis" => measure(1, || {
                        let r = analyze(&analysis).unwrap();
                        assert_eq!(r["status"], "complete", "{r}");
                        assert_eq!(r["comparison"], "equivalent");
                        r
                    }),
                    "serialize" => measure(1, || serde_json::to_vec(&result).unwrap()),
                    _ => unreachable!(),
                };
                if round > 0 {
                    writeln!(csv, "{n},{phase},{wall},{cpu}").unwrap();
                }
            }
            phases.reverse();
        }
    }
}
