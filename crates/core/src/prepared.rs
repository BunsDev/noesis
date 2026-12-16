//! Reusable source-only state. Grants, evidence and execution stores never enter the cache.
use crate::{
    Result,
    compiler::{Validated, Worker},
    language::{Program, Scalar, bind_into, bind_values, parse},
    ledger::sha,
};
use serde_json::Value;
use std::{
    collections::VecDeque,
    ops::Deref,
    sync::{Arc, Mutex, OnceLock},
};

pub struct Prepared {
    program: Program,
    pub(crate) fields: Vec<usize>,
    pub(crate) hash: String,
    pub(crate) template: OnceLock<Value>,
    module: OnceLock<Validated>,
}

impl Deref for Prepared {
    type Target = Program;
    fn deref(&self) -> &Program {
        &self.program
    }
}

#[derive(Debug, PartialEq)]
pub struct Evaluation {
    pub values: Vec<Scalar>,
    pub guard: bool,
    pub checks: Vec<bool>,
}

impl Prepared {
    pub fn new(source: &str) -> Result<Self> {
        let program = parse(source)?;
        let fields = program
            .view
            .fields
            .iter()
            .map(|field| {
                program
                    .inputs
                    .iter()
                    .map(|i| &i.name)
                    .chain(program.beliefs.iter().map(|b| &b.name))
                    .position(|name| *name == field.name)
                    .expect("parser resolves view fields")
            })
            .collect();
        Ok(Self {
            program,
            fields,
            hash: sha(source),
            template: OnceLock::new(),
            module: OnceLock::new(),
        })
    }

    /// Pure rule analysis for hypothetical grants. No execution or recording authority.
    pub fn evaluate(&self, input: &Value) -> Result<Evaluation> {
        let mut values = bind_values(self, input)?;
        for belief in &self.beliefs {
            values.push(belief.predicate.node.eval(&values));
        }
        let guard = self.when.node.eval(&values) == Scalar::Bool(true);
        let checks = self
            .checks
            .iter()
            .map(|c| c.predicate.node.eval(&values) == Scalar::Bool(true))
            .collect();
        Ok(Evaluation {
            values,
            guard,
            checks,
        })
    }

    // Called only after authorization. Concurrent first uses may validate twice.
    // A failed validation must not poison future attempts.
    pub(crate) fn worker(&self) -> Result<Worker> {
        if self.module.get().is_none() {
            let _ = self.module.set(Validated::new(self)?);
        }
        self.module.get().unwrap().instantiate()
    }
}

// Engine configuration and grammar are fixed for the lifetime of this process.
// Source size and grammar limits also bound AST size and emitted instructions.
const MAX_ENTRIES: usize = 16;
const MAX_SOURCE_BYTES: usize = 128 * 1024;
type Entries = VecDeque<(String, Arc<Prepared>)>;
static CACHE: Mutex<Entries> = Mutex::new(VecDeque::new());

pub fn prepare(source: &str) -> Result<Arc<Prepared>> {
    cached(&CACHE, source)
}

fn cached(cache: &Mutex<Entries>, source: &str) -> Result<Arc<Prepared>> {
    let lookup = |entries: &Entries| {
        entries
            .iter()
            .rev()
            .find(|(key, _)| key == source)
            .map(|(_, p)| p.clone())
    };
    if let Some(hit) = lookup(&cache.lock().unwrap()) {
        return Ok(hit);
    }
    let new = Arc::new(Prepared::new(source)?);
    let mut entries = cache.lock().unwrap();
    if let Some(hit) = lookup(&entries) {
        return Ok(hit);
    }
    let mut bytes = source.len() + entries.iter().map(|(k, _)| k.len()).sum::<usize>();
    while entries.len() >= MAX_ENTRIES || bytes > MAX_SOURCE_BYTES {
        bytes -= entries.pop_front().unwrap().0.len();
    }
    entries.push_back((source.to_owned(), new.clone()));
    Ok(new)
}

/// Incremental analysis for one caller's sequence of related reports.
/// The last successful result lives only as long as the caller keeps this sequence.
pub struct Series<'a> {
    prepared: &'a Prepared,
    beliefs: Vec<u64>,
    checks: Vec<u64>,
    scratch: Vec<Scalar>,
    previous: Option<Evaluation>,
}

// The grammar permits 32 inputs and 32 beliefs. A set bit denotes a direct slot use.
fn dependencies(expr: &crate::language::Expr) -> u64 {
    use crate::language::Expr::*;
    match expr {
        Ref { index, .. } => 1 << index,
        Const { .. } => 0,
        Not { arg, .. } => dependencies(arg),
        Binary { left, right, .. } => dependencies(left) | dependencies(right),
    }
}

impl Prepared {
    pub fn series(&self) -> Series<'_> {
        Series {
            prepared: self,
            beliefs: self
                .beliefs
                .iter()
                .map(|b| dependencies(&b.predicate.node))
                .collect(),
            checks: self
                .checks
                .iter()
                .map(|c| dependencies(&c.predicate.node))
                .collect(),
            scratch: Vec::with_capacity(self.inputs.len()),
            previous: None,
        }
    }
}

impl Series<'_> {
    pub fn evaluate(&mut self, report: &Value) -> Result<&Evaluation> {
        let p = self.prepared;
        if self.previous.is_none() {
            return Ok(self.previous.insert(p.evaluate(report)?));
        };
        let prev = self.previous.as_mut().unwrap();
        let mut changed = 0u64;
        bind_into(p, report, &mut self.scratch)?;
        for (i, &value) in self.scratch.iter().enumerate() {
            if prev.values[i] != value {
                prev.values[i] = value;
                changed |= 1 << i;
            }
        }
        for (i, b) in p.beliefs.iter().enumerate() {
            if changed & self.beliefs[i] != 0 {
                let slot = p.inputs.len() + i;
                let value = b.predicate.node.eval(&prev.values);
                if prev.values[slot] != value {
                    prev.values[slot] = value;
                    changed |= 1 << slot;
                }
            }
        }
        prev.guard = p.when.node.eval(&prev.values) == Scalar::Bool(true);
        for (i, c) in p.checks.iter().enumerate() {
            if changed & self.checks[i] != 0 {
                prev.checks[i] = c.predicate.node.eval(&prev.values) == Scalar::Bool(true);
            }
        }
        Ok(prev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ledger::Ledger,
        runtime::{plan, run, verify},
    };
    use serde_json::json;
    const SOURCE: &str = include_str!("../../../examples/patch.noe");
    const INPUT: &str = include_str!("../../../examples/patch.json");

    #[test]
    fn binding_accepts_reordered_reports_and_recovers_after_partial_failure() {
        let p = prepare(SOURCE).unwrap();
        let canonical: Value = serde_json::from_str(INPUT).unwrap();
        let reordered =
            json!({"facts":{"clean":true,"passed":12.0,"total":12,"flaky":0},"revision":"r08"});
        let expected = p.evaluate(&canonical).unwrap();
        let mut series = p.series();
        assert_eq!(series.evaluate(&reordered).unwrap(), &expected);
        assert_eq!(
            plan(SOURCE, &reordered).unwrap().snapshot["evidence"].to_string(),
            canonical.to_string()
        );
        let mut bad = reordered.clone();
        bad["facts"]["passed"] = json!(0);
        bad["facts"]["clean"] = json!(1);
        assert!(series.evaluate(&bad).is_err());
        assert_eq!(series.evaluate(&canonical).unwrap(), &expected);
        let mut extra = canonical.clone();
        extra["extra"] = Value::Null;
        assert!(series.evaluate(&extra).is_err());
        assert_eq!(series.evaluate(&reordered).unwrap(), &expected);
    }

    #[test]
    fn cache_matches_exact_source_and_evicts_on_both_limits() {
        let cache = Mutex::new(VecDeque::new());
        let p = cached(&cache, SOURCE).unwrap();
        assert!(Arc::ptr_eq(&p, &cached(&cache, SOURCE).unwrap()));
        let crlf = cached(&cache, &SOURCE.replace('\n', "\r\n")).unwrap();
        assert_ne!(p.hash, crlf.hash);
        assert!(cached(&cache, "invalid").is_err());
        assert_eq!(cache.lock().unwrap().len(), 2);
        for i in 0..MAX_ENTRIES {
            cached(&cache, &format!("{SOURCE} # {i}")).unwrap();
        }
        assert_eq!(cache.lock().unwrap().len(), MAX_ENTRIES);
        assert!(!Arc::ptr_eq(&p, &cached(&cache, SOURCE).unwrap()));
        for i in 0..5 {
            cached(&cache, &format!("{SOURCE} # {i}{}", " ".repeat(30000))).unwrap();
        }
        assert_eq!(cache.lock().unwrap().len(), 4);
        assert!(
            p.evaluate(&serde_json::from_str(INPUT).unwrap())
                .unwrap()
                .guard
        );
    }

    #[test]
    fn preview_and_denial_do_not_initialize_wasm_or_retain_evidence() {
        let src = format!("{SOURCE} # authorization");
        let evidence: Value = serde_json::from_str(INPUT).unwrap();
        let mut preview = plan(&src, &evidence).unwrap();
        let db = Ledger::open(":memory:").unwrap();
        let req = json!({"source":src,"evidence":evidence});
        assert_eq!(run(&db, &req).unwrap()["receipt"]["status"], "denied");
        assert!(preview.program.module.get().is_none());
        let template = preview.program.template.get().unwrap();
        assert!(template["evidence"].is_null() && template["beliefs"][0]["value"].is_null());
        preview.snapshot["guard"]["value"] = json!(false);
        assert_eq!(
            plan(&src, &evidence).unwrap().snapshot["guard"]["value"],
            true
        );
    }

    #[test]
    fn concurrent_initialization_and_grants_are_isolated() {
        let cache = Mutex::new(VecDeque::new());
        std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..8)
                .map(|i| {
                    let shared = &cache;
                    scope.spawn(move || {
                        let p = cached(shared, SOURCE).unwrap();
                        let mut evidence: Value = serde_json::from_str(INPUT).unwrap();
                        evidence["facts"]["passed"] = json!(12 - i);
                        let value = p.evaluate(&evidence).unwrap();
                        assert_eq!(
                            p.worker().unwrap().execute(&value.values).unwrap(),
                            value.checks
                        );
                        let db = Ledger::open(":memory:").unwrap();
                        let r = run(
                            &db,
                            &json!({"source":SOURCE,"evidence":evidence,"granted":i%2==0}),
                        )
                        .unwrap();
                        assert_eq!(verify(&r).unwrap()["verified"], true);
                        assert_eq!(
                            r["receipt"]["status"],
                            if i == 0 {
                                "passed"
                            } else if i % 2 == 1 {
                                "denied"
                            } else {
                                "failed"
                            }
                        );
                        p
                    })
                })
                .collect();
            let results: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
            assert!(results.iter().all(|p| Arc::ptr_eq(p, &results[0])));
        });
    }

    #[test]
    fn incremental_handles_last_input_last_belief_and_transitive_changes() {
        let mut src = String::from("familiar Full { intent \"Large\" ");
        let mut input = json!({"revision":"r","facts":{}});
        for i in 0..32 {
            src += &format!("input x{i}: bool ");
            input["facts"][format!("x{i}")] = json!(false);
        }
        src += "belief b0 = x31 ";
        for i in 1..32 {
            src += &format!("belief b{i} = b{} and not x0 ", i - 1);
        }
        src += "propose assess when b31 sandbox wasm check \"Last\" = b31 view \"Full\" { show x0 \"First\" } }";
        let p = Prepared::new(&src).unwrap();
        let mut series = p.series();
        for (a, b) in [
            (false, false),
            (true, false),
            (true, true),
            (false, true),
            (true, false),
        ] {
            input["facts"]["x31"] = json!(a);
            input["facts"]["x0"] = json!(b);
            assert_eq!(
                series.evaluate(&input).unwrap(),
                &p.evaluate(&input).unwrap()
            );
            assert!(series.evaluate(&json!({})).is_err());
            assert_eq!(series.evaluate(&input).unwrap().checks, [a && !b]);
        }
    }

    proptest::proptest! {
        #[test]
        fn incremental_matches_full_over_changing_reports(cases in proptest::collection::vec((0..=i32::MAX,0..=i32::MAX,0..3i32,proptest::bool::ANY),1..12)){
            let p=prepare(SOURCE).unwrap();
            let mut series=p.series();
            for (total,passed,flaky,clean) in cases{
                let report=json!({"revision":"r","facts":{"total":total,"passed":passed,"clean":clean,"flaky":flaky}});
                let full=p.evaluate(&report).unwrap();
                proptest::prop_assert_eq!(series.evaluate(&report).unwrap(),&full);
                proptest::prop_assert_eq!(plan(SOURCE,&report).unwrap().values,full.values);
            }
        }
    }
}
