use super::*;
use std::collections::BTreeSet;

fn candidate(request: &Value) -> Result<std::sync::Arc<Prepared>> {
    prepare(
        request["source"]
            .as_str()
            .ok_or_else(|| Diagnostic::new("analysis", "Expected source string"))?,
    )
}

// Keep these targets small and explicit. One report can cover many of them.
enum Target {
    Pass,
    Fail,
    Skip,
    Sole(usize),
    Facts(Vec<(usize, Scalar)>),
}

impl Target {
    fn label(&self, p: &Program) -> String {
        match self {
            Self::Pass => "Pass".into(),
            Self::Fail => "Eligible failure".into(),
            Self::Skip => "Guard false".into(),
            Self::Sole(i) => format!("Only failing check · {}", p.checks[*i].label),
            Self::Facts(facts) => facts
                .iter()
                .map(|(i, v)| format!("{} = {}", p.inputs[*i].name, json!(v)))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
    fn matches(&self, r: &Replay) -> bool {
        match self {
            Self::Pass => r.accepted(),
            Self::Fail => r.guard && !r.accepted(),
            Self::Skip => !r.guard,
            Self::Sole(i) => r.sole_failure(*i),
            Self::Facts(facts) => facts.iter().all(|(i, v)| r.values[*i] == *v),
        }
    }
    fn find(&self, p: &Problem, solver: &mut Solver) -> Answer<Option<Replay>> {
        let query = match self {
            Self::Pass => "newpass".to_owned(),
            Self::Fail => "(and newguard (not newpass))".to_owned(),
            Self::Skip => "(not newguard)".to_owned(),
            Self::Sole(i) => return p.sole_failure(solver, *i),
            Self::Facts(facts) => {
                let mut q = String::from("(and");
                for (i, v) in facts {
                    write!(q, " (= x{i} {})", json!(v)).unwrap();
                }
                q.push(')');
                q
            }
        };
        let answer = p.ask(solver, &query)?;
        if let Some(r) = &answer {
            checked(self.matches(r))?;
        }
        Ok(answer)
    }
}

// Extract only constants directly compared with an integer input, never
// cross-product all integers with all source literals.
fn boundaries(expr: &Expr, out: &mut BTreeSet<(usize, i32)>) {
    match expr {
        Expr::Binary { left, right, .. } => {
            for (a, b) in [(left, right), (right, left)] {
                if let (
                    Expr::Ref { index, .. },
                    Expr::Const {
                        value: Scalar::Int(n),
                        ..
                    },
                ) = (a.as_ref(), b.as_ref())
                {
                    for k in [(*n - 1).max(0), *n, n.saturating_add(1)] {
                        out.insert((*index, k));
                    }
                }
            }
            boundaries(left, out);
            boundaries(right, out);
        }
        Expr::Not { arg, .. } => boundaries(arg, out),
        _ => {}
    }
}

fn targets(p: &Prepared, policy: &Policy) -> Vec<Target> {
    let mut goals = vec![Target::Pass, Target::Fail, Target::Skip];
    goals.extend((0..p.checks.len()).map(Target::Sole));
    let mut flags = vec![];
    let mut numbers = BTreeSet::new();
    for (i, x) in p.inputs.iter().enumerate() {
        match x.r#type {
            Type::Bool => flags.push(i),
            Type::Int => numbers.extend([(i, 0), (i, 1), (i, i32::MAX)]),
        }
    }
    let combinations = |indices: &[usize]| {
        (0..(1 << indices.len()))
            .map(|mask: usize| {
                Target::Facts(
                    indices
                        .iter()
                        .enumerate()
                        .map(|(bit, i)| (*i, Scalar::Bool(mask & (1 << bit) != 0)))
                        .collect(),
                )
            })
            .collect::<Vec<_>>()
    };
    if !flags.is_empty() && flags.len() <= 4 {
        goals.extend(combinations(&flags));
    } else {
        for pair in flags.windows(2) {
            goals.extend(combinations(pair));
        }
    }
    for expr in p
        .beliefs
        .iter()
        .map(|b| &b.predicate.node)
        .chain([&p.when.node])
        .chain(p.checks.iter().map(|c| &c.predicate.node))
        .chain(policy.assumptions.iter())
        .chain(policy.invariants.iter())
    {
        boundaries(expr, &mut numbers);
    }
    goals.extend(
        numbers
            .into_iter()
            .map(|(i, n)| Target::Facts(vec![(i, Scalar::Int(n))])),
    );
    goals
}

impl Problem<'_> {
    fn propose(&self, goals: Vec<Target>) -> Answer<Value> {
        let mut solver = Solver::new()?;
        if self.ask(&mut solver, "true")?.is_none() {
            return Ok(
                json!({"status":"contradictory","reason":"No reports satisfy all assumptions","cases":[]}),
            );
        }
        let mut pending = goals;
        let mut cases = vec![];
        while let Some(next) = pending.first() {
            if let Some(r) = next.find(self, &mut solver)? {
                let mut labels = vec![];
                pending.retain(|g| {
                    let hit = g.matches(&r);
                    if hit {
                        labels.push(g.label(self.candidate));
                    }
                    !hit
                });
                let outcome = if r.accepted() {
                    "passed"
                } else if r.guard {
                    "failed"
                } else {
                    "skipped"
                };
                cases.push(json!({"evidence":r.evidence,"outcome":outcome,"goals":labels}));
            } else {
                pending.remove(0);
            }
        }
        Ok(json!({"status":"complete","cases":cases}))
    }
}

/// Generate replayed examples for reachable targets missed by the current suite.
/// Observed outcomes are informational, never automatic test expectations.
pub fn generate(request: &Value) -> Result<Value> {
    fields(
        request,
        "generation request",
        &["source", "policy", "covered"],
    )?;
    let p = candidate(request)?;
    let policy = Policy::parse(request, &p.inputs)?;
    let problem = Problem::new(&p, None, &policy)?;
    let mut goals = targets(&p, &policy);
    if let Some(list) = request.get("covered") {
        let reports = list
            .as_array()
            .ok_or_else(|| Diagnostic::new("analysis", "Expected an array of covered reports"))?;
        ensure(reports.len() <= 10_000, "At most 10,000 covered reports")?;
        for (i, report) in reports.iter().enumerate() {
            let r = Replay::evaluate(&p, report.clone())
                .map_err(|e| Diagnostic::new("analysis", format!("covered[{i}] {e}")))?;
            if policy
                .assumptions
                .iter()
                .all(|a| a.eval(&r.values) == Scalar::Bool(true))
            {
                goals.retain(|g| !g.matches(&r));
            }
        }
    }
    Ok(problem
        .propose(goals)
        .unwrap_or_else(|e| json!({"status":"unresolved","reason":e,"cases":[]})))
}

// Integer distance needs up to 36 bits at the 32-input limit.
fn cost(origin: &[Scalar], r: &Replay) -> [u64; 2] {
    let mut score = [0, 0];
    for (a, b) in origin.iter().zip(&r.values) {
        if a != b {
            score[0] += 1;
            if let (Scalar::Int(x), Scalar::Int(y)) = (a, b) {
                score[1] += u64::from(x.abs_diff(*y));
            }
        }
    }
    score
}

impl Problem<'_> {
    fn add_costs(&mut self, origin: &[Scalar]) {
        let mut changes = "(+ 0".to_owned();
        let mut distance = "(+ 0".to_owned();
        for (i, v) in origin.iter().enumerate() {
            write!(changes, " (ite (= x{i} {}) 0 1)", json!(v)).unwrap();
            if let Scalar::Int(n) = v {
                write!(distance, " (ite (> x{i} {n}) (- x{i} {n}) (- {n} x{i}))").unwrap();
            }
        }
        writeln!(self.prelude, "(define-fun changes () Int {changes}))").unwrap();
        writeln!(self.prelude, "(define-fun distance () Int {distance}))").unwrap();
    }

    // Binary search from a replayed upper bound. A lower bound can advance
    // only with an UNSAT response. Pin the optimal count before reducing distance.
    fn minimize(&self, solver: &mut Solver, origin: &[Scalar], best: &mut Replay) -> Answer<()> {
        for (i, metric) in ["changes", "distance"].iter().enumerate() {
            let count = cost(origin, best)[0];
            let fixed = if i == 0 {
                "true".to_owned()
            } else {
                format!("(= changes {count})")
            };
            let mut low = 0;
            while low < cost(origin, best)[i] {
                let mid = (low + cost(origin, best)[i]) / 2;
                let q = format!("(and newpass {fixed} (<= {metric} {mid}))");
                if let Some(r) = self.ask(solver, &q)? {
                    let score = cost(origin, &r);
                    checked(
                        r.accepted()
                            && (i == 0 || score[0] == count)
                            && (low..=mid).contains(&score[i]),
                    )?;
                    *best = r;
                } else {
                    low = mid + 1;
                }
            }
        }
        Ok(())
    }

    fn explain_to(&self, origin: &[Scalar], out: &mut Value) -> Answer<()> {
        let mut solver = Solver::new()?;
        if self.ask(&mut solver, "true")?.is_none() {
            out["status"] = json!("contradictory");
            out["reason"] = json!("No reports satisfy all assumptions");
            return Ok(());
        }
        for (i, c) in self.candidate.checks.iter().enumerate() {
            let independent = self.sole_failure(&mut solver, i)?.is_some();
            out["checks"]
                .as_array_mut()
                .unwrap()
                .push(json!({"label":c.label,"independent":independent}));
        }
        let Some(mut best) = self.ask(&mut solver, "newpass")? else {
            out["status"] = json!("unreachable");
            out["reason"] = json!("No admitted report can pass");
            return Ok(());
        };
        checked(best.accepted())?;
        // Unchanged inputs in this first model already have a passing example
        // at their original value. For changed inputs, allow all others to vary.
        let mut required = Vec::new();
        for (i, value) in origin.iter().enumerate() {
            if best.values[i] != *value {
                let query = format!("(and newpass (= x{i} {}))", json!(value));
                if let Some(r) = self.ask(&mut solver, &query)? {
                    checked(r.accepted() && r.values[i] == *value)?;
                } else {
                    required.push(&self.candidate.inputs[i].name);
                }
            }
        }
        out["requiredChanges"] = json!(required);
        match self.minimize(&mut solver, origin, &mut best) {
            Ok(()) => out["status"] = json!("minimum"),
            Err(reason) => {
                out["status"] = json!("alternative");
                out["reason"] = json!(reason);
            }
        }
        let changes: Vec<_> = origin
            .iter()
            .zip(&best.values)
            .zip(&self.candidate.inputs)
            .filter(|((a, b), _)| a != b)
            .map(|((a, b), x)| json!({"name":x.name,"from":a,"to":b}))
            .collect();
        out["changes"] = Value::Array(changes);
        out["distance"] = json!(cost(origin, &best)[1]);
        out["evidence"] = best.evidence;
        Ok(())
    }
}

/// Find an admitted passing report closest to the supplied facts, which can
/// themselves violate the assumptions. Only a completed search proves minimality.
pub fn explain(request: &Value) -> Result<Value> {
    fields(
        request,
        "explanation request",
        &["source", "policy", "evidence"],
    )?;
    let p = candidate(request)?;
    let policy = Policy::parse(request, &p.inputs)?;
    let evaluation = p.evaluate(&request["evidence"])?;
    let origin = &evaluation.values[..p.inputs.len()];
    let mut failed = vec![];
    for (i, a) in policy.assumptions.iter().enumerate() {
        if a.eval(origin) != Scalar::Bool(true) {
            failed.push(format!(
                "Assumption · {}",
                policy.normalized["assumptions"][i]["name"]
                    .as_str()
                    .unwrap()
            ));
        }
    }
    if !evaluation.guard {
        failed.push("Guard".to_owned());
    } else {
        for (check, value) in p.checks.iter().zip(&evaluation.checks) {
            if !value {
                failed.push(check.label.clone());
            }
        }
    }
    let mut problem = Problem::new(&p, None, &policy)?;
    problem.add_costs(origin);
    let mut result = json!({"failed":failed,"checks":[]});
    if let Err(reason) = problem.explain_to(origin, &mut result) {
        result = json!({"failed":failed,"checks":[],"status":"unresolved","reason":reason});
    }
    Ok(result)
}
