//! Exercise internal helpers with a decoded bundle. No production profiling hooks.
use super::*;
use std::{fs, io::Write, path::Path, time::Instant};

#[test]
#[ignore = "release profile of bundle internals after the bundle benchmark"]
fn private_phases() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qualification/bundle-perf");
    let mut csv = fs::File::create(dir.join("internal.csv")).unwrap();
    writeln!(
        csv,
        "cases,shape,trial,structure_ns,identities_ns,hash_ns,report_ns,match_ns"
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    for n in [10, 100, 1000, 10000] {
        for shape in ["unchanged", "sparse", "dense"] {
            let file = dir.join(format!("{shape}-{n}.noesis-bundle.json"));
            let b = parse(&fs::read(file).unwrap()).unwrap();
            for trial in 0..6 {
                let start = Instant::now();
                validate(&b).unwrap();
                let structure = start.elapsed().as_nanos();
                let start = Instant::now();
                let ids = identities(&b, &cancel).unwrap();
                let fields = start.elapsed().as_nanos();
                assert_eq!(ids, b["identities"]);
                drop(ids);
                let start = Instant::now();
                let hash = content_hash(&b);
                let hash_time = start.elapsed().as_nanos();
                assert_eq!(hash, b["contentHash"]);
                let start = Instant::now();
                let report = compare(&b, None, &cancel).unwrap();
                let construction = start.elapsed().as_nanos();
                assert_eq!(report["status"], b["claim"]["status"]);
                let mut issues = vec![];
                let start = Instant::now();
                replay(&b, &report, false, &cancel, &mut issues).unwrap();
                let matching = start.elapsed().as_nanos();
                assert!(issues.is_empty(), "{issues:?}");
                if trial != 0 {
                    writeln!(csv,"{n},{shape},{trial},{structure},{fields},{hash_time},{construction},{matching}").unwrap();
                }
            }
        }
    }
}
