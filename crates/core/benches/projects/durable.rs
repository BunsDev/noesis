// Compiled as a temporary example by paired.sh for each revision.
use noesis_core::{
    ledger::Ledger,
    runtime::{run, verify},
};
use serde_json::{Value, json};
use std::time::Instant;

fn cpu() -> i64 {
    unsafe extern "C" {
        fn clock() -> std::ffi::c_long;
    }
    // SAFETY: clock has no inputs. POSIX clock ticks are microseconds.
    unsafe { clock() as i64 }
}

fn main() {
    let tag = std::env::args().nth(1).unwrap();
    let root = std::path::Path::new("examples");
    let dir = tempfile::tempdir_in("target/qualification/perf").unwrap();
    for (name, key, other) in [
        ("patch", "passed", json!(11)),
        ("research", "reviewed", json!(true)),
        ("continuity", "observedSession", json!(42)),
    ] {
        let source = std::fs::read_to_string(root.join(format!("{name}.noe"))).unwrap();
        let report: Value =
            serde_json::from_slice(&std::fs::read(root.join(format!("{name}.json"))).unwrap())
                .unwrap();
        let db = Ledger::open(dir.path().join(name).to_str().unwrap()).unwrap();
        db.assert_settings();
        // Equal layout, request order, ID sizes and ledger growth per revision.
        let requests:Vec<_>=(0..20).map(|i|{
            let mut r=json!({"source":source,"granted":true,"id":format!("attempt-{i:03}"),"evidence":report});
            if i%2==1{r["evidence"]["facts"][key]=other.clone();}
            r
        }).collect();
        for r in &requests[..4] {
            assert_eq!(verify(&run(&db, r).unwrap()).unwrap()["verified"], true);
        }
        let start = Instant::now();
        let c = cpu();
        for r in &requests[4..] {
            std::hint::black_box(run(&db, r).unwrap());
        }
        let cpu_ns = (cpu() - c) * 1000 / 16;
        let ns = start.elapsed().as_nanos() / 16;
        for r in &requests[4..] {
            let record = db.require(r["id"].as_str().unwrap()).unwrap();
            assert_eq!(verify(&record).unwrap()["verified"], true);
        }
        println!("{tag},{name},{ns},{cpu_ns}");
    }
}
