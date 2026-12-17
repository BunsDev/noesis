//! Analysis of hypothetical acceptance. No ledger, grant or Wasm worker is involved.
//! Solver expressions and replay use the same prepared programs. Each SAT answer
//! must independently satisfy its query under concrete evaluation.
use crate::{
    Diagnostic, Result, ensure,
    language::{Expr, Input, Op, Program, Scalar, Type, policy_expr, valid_title},
    prepared::{Prepared, prepare},
    solver::Solver,
};
use serde_json::{Value, json};
use std::{collections::HashSet, fmt::Write};

mod explore;
mod history;
pub use explore::{explain, generate};
pub(crate) use history::distinguishes;
pub use history::{check_witness, historical};

/// One cache per review and relation. Exact ordered inputs only. Neither
/// evidence, regression verdicts nor acknowledgements enter this cache.
#[derive(Default)]
pub(crate) struct Proofs(std::collections::HashMap<Vec<u8>, Value>);
impl Proofs {
    pub(crate) fn solve(
        &mut self,
        inputs: impl serde::Serialize,
        run: impl FnOnce() -> Result<Value>,
    ) -> Result<Value> {
        let key = serde_json::to_vec(&inputs).expect("JSON solver inputs");
        if let Some(v) = self.0.get(&key) {
            return Ok(v.clone());
        }
        let result = run()?;
        if result["status"] == "complete" {
            self.0.insert(key, result.clone());
        }
        Ok(result)
    }
}

fn fields(v: &Value, context: &str, allowed: &[&str]) -> Result<()> {
    let obj = v
        .as_object()
        .ok_or_else(|| Diagnostic::new("analysis", format!("Expected {context} object")))?;
    for k in obj.keys() {
        ensure(
            allowed.contains(&k.as_str()),
            format!("Unexpected {context} field {k}"),
        )?;
    }
    Ok(())
}

pub(crate) struct Policy {
    normalized: Value,
    assumptions: Vec<Expr>,
    invariants: Vec<Expr>,
}
impl Policy {
    /// Check the concrete evidence against the captured facts-only policy.
    pub(crate) fn validate_witness(&self, values: &[Scalar], property: Option<&str>) -> Result<()> {
        ensure(
            self.assumptions
                .iter()
                .all(|rule| rule.eval(values) == Scalar::Bool(true)),
            "Witness is outside the captured assumptions",
        )?;
        if let Some(name) = property {
            let violated = self.invariants.iter().enumerate().any(|(i, rule)| {
                self.normalized["invariants"][i]["name"] == name
                    && rule.eval(values) == Scalar::Bool(false)
            });
            ensure(violated, "Witness must violate the named invariant")?;
        }
        Ok(())
    }

    pub(crate) fn parse(request: &Value, inputs: &[Input]) -> Result<Self> {
        let mut normalized = request
            .get("policy")
            .cloned()
            .unwrap_or_else(|| json!({"version":1}));
        fields(
            &normalized,
            "policy",
            &["version", "assumptions", "invariants"],
        )?;
        ensure(
            normalized["version"].as_u64() == Some(1),
            "Expected policy version 1",
        )?;
        let mut names = HashSet::new();
        let mut parse_list = |key: &str| -> Result<Vec<Expr>> {
            if normalized.get(key).is_none() {
                normalized[key] = json!([]);
            }
            let list = normalized[key].as_array().ok_or_else(|| {
                Diagnostic::new("analysis", format!("Expected an array of {key}"))
            })?;
            ensure(list.len() <= 16, format!("At most 16 {key}"))?;
            list.iter()
                .enumerate()
                .map(|(i, item)| {
                    let path = format!("{key}[{i}]");
                    fields(item, &path, &["name", "rule"])?;
                    let name = item["name"].as_str().unwrap_or_default();
                    ensure(
                        valid_title(name),
                        format!("Expected a short, printable name for {path}"),
                    )?;
                    ensure(
                        names.insert(name.to_string()),
                        format!("Duplicate policy name {name}"),
                    )?;
                    let rule = item["rule"].as_str().ok_or_else(|| {
                        Diagnostic::new(
                            "analysis",
                            format!("Expected a predicate string for {path}"),
                        )
                    })?;
                    policy_expr(inputs, rule).map_err(|mut e| {
                        e.phase = "policy";
                        e.message = format!("{path} ({name}) {}", e.message);
                        e
                    })
                })
                .collect()
        };
        Ok(Self {
            assumptions: parse_list("assumptions")?,
            invariants: parse_list("invariants")?,
            normalized,
        })
    }
}

// All symbols are generated from indices. Source identifiers, labels and text
// never become SMT-LIB syntax. Boolean definitions preserve sharing in the DAG.
fn smt(expr: &Expr, slots: &[String]) -> String {
    match expr {
        Expr::Const {
            value: Scalar::Bool(x),
            ..
        } => x.to_string(),
        Expr::Const {
            value: Scalar::Int(x),
            ..
        } => x.to_string(),
        Expr::Ref { index, .. } => slots[*index].clone(),
        Expr::Not { arg, .. } => format!("(not {})", smt(arg, slots)),
        Expr::Binary {
            op, left, right, ..
        } => {
            let operator = match op {
                Op::And => "and",
                Op::Or => "or",
                Op::Eq => "=",
                Op::Ne => "distinct",
                Op::Lt => "<",
                Op::Gt => ">",
                Op::Le => "<=",
                Op::Ge => ">=",
            };
            format!("({operator} {} {})", smt(left, slots), smt(right, slots))
        }
    }
}

fn encode(out: &mut String, program: &Program, mut slots: Vec<String>, prefix: &str) {
    for (i, b) in program.beliefs.iter().enumerate() {
        let symbol = format!("{prefix}b{i}");
        writeln!(
            out,
            "(define-fun {symbol} () Bool {})",
            smt(&b.predicate.node, &slots)
        )
        .unwrap();
        slots.push(symbol);
    }
    writeln!(
        out,
        "(define-fun {prefix}guard () Bool {})",
        smt(&program.when.node, &slots)
    )
    .unwrap();
    let mut accepted = format!("(and {prefix}guard");
    for (i, c) in program.checks.iter().enumerate() {
        writeln!(
            out,
            "(define-fun {prefix}c{i} () Bool {})",
            smt(&c.predicate.node, &slots)
        )
        .unwrap();
        write!(accepted, " {prefix}c{i}").unwrap();
    }
    writeln!(out, "(define-fun {prefix}pass () Bool {accepted}))").unwrap();
}

struct Problem<'a> {
    candidate: &'a Prepared,
    baseline: Option<&'a Prepared>,
    policy: &'a Policy,
    prelude: String,
    symbols: Vec<String>,
}

type Answer<T> = std::result::Result<T, String>;
struct Replay {
    evidence: Value,
    values: Vec<Scalar>,
    guard: bool,
    checks: Vec<bool>,
}
impl Replay {
    fn sole_failure(&self, i: usize) -> bool {
        self.guard && self.checks.iter().enumerate().all(|(j, v)| *v == (j != i))
    }
    fn accepted(&self) -> bool {
        self.guard && self.checks.iter().all(|v| *v)
    }
    fn evaluate(p: &Prepared, evidence: Value) -> Answer<Self> {
        let e = p
            .evaluate(&evidence)
            .map_err(|e| format!("Model replay failed. {e}"))?;
        Ok(Self {
            evidence,
            values: e.values,
            guard: e.guard,
            checks: e.checks,
        })
    }
    fn trace(&self, p: &Program) -> Value {
        let beliefs: Vec<_> = p
            .beliefs
            .iter()
            .zip(&self.values[p.inputs.len()..])
            .map(|(b, v)| json!({"name":b.name,"rule":b.predicate.rule.rule,"value":v}))
            .collect();
        let checks: Vec<_> = p
            .checks
            .iter()
            .zip(&self.checks)
            .map(|(c, v)| json!({"label":c.label,"rule":c.predicate.rule.rule,"value":v}))
            .collect();
        json!({"guard":self.guard,"guardRule":p.when.rule.rule,"accepted":self.accepted(),"beliefs":beliefs,"checks":checks})
    }
}

fn checked(valid: bool) -> Answer<()> {
    if valid {
        Ok(())
    } else {
        Err("Solver model disagrees with concrete evaluation".into())
    }
}

impl<'a> Problem<'a> {
    fn new(
        candidate: &'a Prepared,
        baseline: Option<&'a Prepared>,
        policy: &'a Policy,
    ) -> Result<Self> {
        let mut prelude = String::from("(set-logic QF_LIA)\n");
        let mut symbols = Vec::new();
        for (i, input) in candidate.inputs.iter().enumerate() {
            let x = format!("x{i}");
            match input.r#type {
                Type::Bool => writeln!(prelude, "(declare-const {x} Bool)"),
                Type::Int => writeln!(
                    prelude,
                    "(declare-const {x} Int)\n(assert (and (<= 0 {x}) (<= {x} 2147483647)))"
                ),
            }
            .unwrap();
            symbols.push(x);
        }
        for a in &policy.assumptions {
            writeln!(prelude, "(assert {})", smt(a, &symbols)).unwrap();
        }
        encode(&mut prelude, candidate, symbols.clone(), "new");
        if let Some(old) = baseline {
            ensure(
                old.inputs.len() == symbols.len(),
                "Incompatible schemas. Use the same input names and types in both programs",
            )?;
            let mut slots = vec![];
            for input in &old.inputs {
                let i=candidate.inputs.iter().position(|x|x.name==input.name && x.r#type==input.r#type)
                .ok_or_else(||Diagnostic::new("analysis",format!("Incompatible schemas. Match the baseline input {} and its type in the candidate",input.name)))?;
                slots.push(symbols[i].clone());
            }
            encode(&mut prelude, old, slots, "old");
        }
        Ok(Self {
            candidate,
            baseline,
            policy,
            prelude,
            symbols,
        })
    }

    fn replay(&self, model: Vec<String>) -> Answer<Replay> {
        checked(model.len() == self.symbols.len())?;
        let mut facts = json!({});
        for (input, value) in self.candidate.inputs.iter().zip(model) {
            facts[&input.name] = match input.r#type {
                Type::Bool => value.parse::<bool>().map(Value::Bool).ok(),
                Type::Int => value.parse::<u32>().ok().map(Value::from),
            }
            .ok_or_else(|| "Malformed solver value".to_string())?;
        }
        let r = Replay::evaluate(
            self.candidate,
            json!({"revision":"analysis-1","facts":facts}),
        )?;
        checked(
            self.policy
                .assumptions
                .iter()
                .all(|a| a.eval(&r.values) == Scalar::Bool(true)),
        )?;
        Ok(r)
    }

    fn ask(&self, solver: &mut Solver, query: &str) -> Answer<Option<Replay>> {
        solver
            .query(&self.prelude, query, &self.symbols)?
            .map(|model| self.replay(model))
            .transpose()
    }

    fn sole_failure(&self, solver: &mut Solver, i: usize) -> Answer<Option<Replay>> {
        let mut q = format!("(and newguard (not newc{i})");
        for j in 0..self.candidate.checks.len() {
            if j != i {
                write!(q, " newc{j}").unwrap();
            }
        }
        q.push(')');
        let result = self.ask(solver, &q)?;
        if let Some(r) = &result {
            checked(r.sole_failure(i))?;
        }
        Ok(result)
    }

    fn solve(&self) -> Answer<Value> {
        let mut solver = Solver::new()?;
        let mut ask = |query: &str| self.ask(&mut solver, query);
        if ask("true")?.is_none() {
            return Ok(
                json!({"status":"contradictory","reason":"No reports satisfy all assumptions","invariants":[],"witnesses":[]}),
            );
        }
        let reachable = if let Some(r) = ask("newpass")? {
            checked(r.accepted())?;
            true
        } else {
            false
        };
        let mut report = json!({"status":"complete","reachable":reachable});
        let mut witnesses = vec![];
        if let Some(old) = self.baseline {
            for (kind, query, want) in [
                ("widened", "(and newpass (not oldpass))", true),
                ("narrowed", "(and oldpass (not newpass))", false),
            ] {
                if let Some(r) = ask(query)? {
                    let before = Replay::evaluate(old, r.evidence.clone())?;
                    checked(
                        before.accepted() != want && r.accepted() == want && (!want || reachable),
                    )?;
                    witnesses.push(json!({"kind":kind,"evidence":r.evidence,"baseline":before.trace(old),"candidate":r.trace(self.candidate)}));
                }
            }
            report["comparison"] = match witnesses.as_slice() {
                [] => json!("equivalent"),
                [one] => one["kind"].clone(),
                _ => json!("both"),
            };
        }
        let mut invariants = vec![];
        for (i, expr) in self.policy.invariants.iter().enumerate() {
            let name = &self.policy.normalized["invariants"][i]["name"];
            let status = if !reachable {
                "vacuous"
            } else if let Some(r) =
                ask(&format!("(and newpass (not {}))", smt(expr, &self.symbols)))?
            {
                checked(r.accepted() && expr.eval(&r.values) == Scalar::Bool(false))?;
                witnesses.push(json!({"kind":"violation","name":name,"evidence":r.evidence,"candidate":r.trace(self.candidate)}));
                "violated"
            } else {
                "proved"
            };
            invariants.push(json!({"name":name,"status":status}));
        }
        // Check one removal at a time. Two duplicate checks can both be
        // redundant individually even when removing both changes acceptance.
        if reachable {
            let mut redundant = vec![];
            for (i, c) in self.candidate.checks.iter().enumerate() {
                if self.sole_failure(&mut solver, i)?.is_none() {
                    redundant.push(&c.label);
                }
            }
            report["redundant"] = json!(redundant);
        }
        report["invariants"] = Value::Array(invariants);
        report["witnesses"] = Value::Array(witnesses);
        Ok(report)
    }
}

/// Invalid programs or policies are diagnostics. An incomplete solver session
/// yields a single unresolved outcome, never a partial claim of equivalence.
pub fn analyze(request: &Value) -> Result<Value> {
    fields(
        request,
        "analysis request",
        &["source", "baseline", "policy"],
    )?;
    let program =
        |key: &str| {
            prepare(request[key].as_str().ok_or_else(|| {
                Diagnostic::new("analysis", format!("Expected {key} source string"))
            })?)
            .map_err(|mut e| {
                if key == "baseline" {
                    e.message = format!("Baseline · {}", e.message);
                }
                e
            })
        };
    let candidate = program("source")?;
    let baseline = request
        .get("baseline")
        .map(|_| program("baseline"))
        .transpose()?;
    let policy = Policy::parse(request, &candidate.inputs)?;
    let problem = Problem::new(&candidate, baseline.as_deref(), &policy)?;
    let mut report = problem.solve().unwrap_or_else(
        |reason| json!({"status":"unresolved","reason":reason,"witnesses":[],"invariants":[]}),
    );
    report["policy"] = policy.normalized;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_models_outside_the_declared_domain() {
        let p = prepare(include_str!("../../../examples/patch.noe")).unwrap();
        let request =
            json!({"policy":{"version":1,"assumptions":[{"name":"Positive","rule":"total > 0"}]}});
        let policy = Policy::parse(&request, &p.inputs).unwrap();
        let problem = Problem::new(&p, None, &policy).unwrap();
        for bad in [
            "1 1 0",
            "1 1 0 true false",
            "2147483648 1 0 true",
            "1 1 0 1",
            "0 0 0 true",
        ] {
            assert!(
                problem
                    .replay(bad.split_whitespace().map(String::from).collect())
                    .is_err(),
                "{bad}"
            );
        }
        let model = ["1", "1", "0", "true"].map(String::from).to_vec();
        assert!(problem.replay(model).unwrap().accepted());
    }
}
