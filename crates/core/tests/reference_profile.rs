//! Real 32-program shards prepared by tests/conformance/reference-scale.py.
use noesis_core::{historical, json::parse, ledger::digest, project, reference};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path, sync::atomic::AtomicBool, time::Instant};

#[test]
#[ignore = "requires generated corpus and Z3"]
fn measure_reference_phases() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qualification");
    let dir = root.join("scale");
    let mut csv = fs::File::create(root.join("reference-phases.csv")).unwrap();
    writeln!(
        csv,
        "programs,shape,trial,load_ns,compare_ns,replay_ns,serialize_ns"
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    for n in [10usize, 100, 1000, 10000] {
        for shape in ["sparse", "dense"] {
            for trial in 0..3 {
                let mut load = 0;
                let mut compare = 0;
                let mut replay = 0;
                let mut serialize = 0;
                for i in (0..n).step_by(32) {
                    let shard = dir.join(format!("{shape}-{i}-{}", (n - i).min(32)));
                    let artifact = parse(&fs::read(shard.join("bundle.json")).unwrap()).unwrap();
                    let start = Instant::now();
                    let a = parse(&fs::read(shard.join("a.json")).unwrap()).unwrap();
                    let expected = digest(&a);
                    load += start.elapsed().as_nanos();
                    let c = &artifact["project"];
                    let start = Instant::now();
                    let result = historical::dispatch(
                        "historicalReview",
                        &json!({"previous":a,"project":c}),
                        &cancel,
                    )
                    .unwrap();
                    compare += start.elapsed().as_nanos();
                    assert_eq!(result["status"], "passed");
                    let start = Instant::now();
                    for (old, new) in a["programs"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .zip(c["programs"].as_array().unwrap())
                    {
                        assert_eq!(old["name"], new["name"]);
                        assert_eq!(
                            project::historical_cases(old, new, &cancel).unwrap()["failed"],
                            0
                        );
                    }
                    replay += start.elapsed().as_nanos();
                    let mut input = json!({"expected":expected});
                    input["reference"] = a;
                    input["bundle"] = artifact;
                    let report = reference::dispatch("referenceVerify", &input, &cancel).unwrap();
                    assert_eq!(report["status"], "passed");
                    assert_eq!(report["local"], result);
                    let start = Instant::now();
                    let bytes = serde_json::to_vec(&report).unwrap();
                    serialize += start.elapsed().as_nanos();
                    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), report);
                }
                writeln!(
                    csv,
                    "{n},{shape},{trial},{load},{compare},{replay},{serialize}"
                )
                .unwrap();
            }
        }
    }
}
