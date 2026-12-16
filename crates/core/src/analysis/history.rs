//! Compare policy domains independently. Asserting either domain globally
//! would hide the exact reports that were removed from consideration.
use super::*;

fn holds(expr: &Expr, r: &Replay) -> bool {
    expr.eval(&r.values) == Scalar::Bool(true)
}
fn admitted(policy: &Policy, r: &Replay) -> bool {
    policy.assumptions.iter().all(|a| holds(a, r))
}
fn direction(gain: bool, loss: bool) -> &'static str {
    match (gain, loss) {
        (true, true) => "both",
        (true, false) => "widened",
        (false, true) => "narrowed",
        (false, false) => "equivalent",
    }
}

struct Session<'a> {
    problem: Problem<'a>,
    old: &'a Policy,
    new: &'a Policy,
    solver: Solver,
    witnesses: Vec<Value>,
}

impl Session<'_> {
    fn query(
        &mut self,
        expr: &str,
        mut label: Value,
        valid: impl FnOnce(&Replay, &Replay, bool, bool) -> bool,
    ) -> Answer<bool> {
        let Some(candidate) = self.problem.ask(&mut self.solver, expr)? else {
            return Ok(false);
        };
        let old = self.problem.baseline.expect("historical baseline");
        let baseline = Replay::evaluate(old, candidate.evidence.clone())?;
        let before = admitted(self.old, &candidate);
        let after = admitted(self.new, &candidate);
        checked(valid(&baseline, &candidate, before, after))?;
        if !label.is_null() {
            label["baseline"] = baseline.trace(old);
            label["candidate"] = candidate.trace(self.problem.candidate);
            label["oldDomain"] = json!(before);
            label["newDomain"] = json!(after);
            label["evidence"] = candidate.evidence;
            self.witnesses.push(label);
        }
        Ok(true)
    }

    fn predicates(&mut self) -> Answer<Vec<Value>> {
        let mut result = vec![];
        for group in ["assumptions", "invariants"] {
            let from = self.old.normalized[group].as_array().unwrap();
            let to = self.new.normalized[group].as_array().unwrap();
            for (i, prior) in from.iter().enumerate() {
                let name = &prior["name"];
                let mut item = json!({"group":group,"name":name,"old":prior["rule"]});
                if let Some(j) = to.iter().position(|p| &p["name"] == name) {
                    if prior["rule"] == to[j]["rule"] {
                        continue;
                    }
                    item["new"] = to[j]["rule"].clone();
                    let (a, b) = if group == "invariants" {
                        (&self.old.invariants[i], &self.new.invariants[j])
                    } else {
                        (&self.old.assumptions[i], &self.new.assumptions[j])
                    };
                    let left = smt(a, &self.problem.symbols);
                    let right = smt(b, &self.problem.symbols);
                    let gained = self.query(
                        &format!("(and {right} (not {left}))"),
                        json!({"kind":"predicateGained","group":group,"name":name}),
                        |_, r, _, _| !holds(a, r) && holds(b, r),
                    )?;
                    let lost = self.query(
                        &format!("(and {left} (not {right}))"),
                        json!({"kind":"predicateLost","group":group,"name":name}),
                        |_, r, _, _| holds(a, r) && !holds(b, r),
                    )?;
                    item["change"] = json!(match (gained, lost) {
                        (true, true) => "changed",
                        (true, false) => "weakened",
                        (false, true) => "strengthened",
                        (false, false) => "equivalent",
                    });
                } else {
                    item["change"] = json!("removed");
                }
                result.push(item);
            }
            for p in to {
                if !from.iter().any(|x| x["name"] == p["name"]) {
                    result.push(
                        json!({"group":group,"name":p["name"],"new":p["rule"],"change":"added"}),
                    );
                }
            }
        }
        Ok(result)
    }

    fn solve(mut self) -> Answer<Value> {
        for (symbol, policy) in [("prior", &self.old), ("current", &self.new)] {
            write!(
                self.problem.prelude,
                "(define-fun {symbol} () Bool (and true"
            )
            .unwrap();
            for a in &policy.assumptions {
                write!(self.problem.prelude, " {}", smt(a, &self.problem.symbols)).unwrap();
            }
            self.problem.prelude.push_str("))\n");
        }
        let old = self.query("prior", Value::Null, |_, _, a, _| a)?;
        let new = self.query("current", Value::Null, |_, _, _, b| b)?;
        let common = self.query("(and prior current)", Value::Null, |_, _, a, b| a && b)?;
        let gain = self.query(
            "(and current (not prior))",
            json!({"kind":"admitted"}),
            |_, _, a, b| !a && b,
        )?;
        let loss = self.query(
            "(and prior (not current))",
            json!({"kind":"excluded"}),
            |_, _, a, b| a && !b,
        )?;
        checked(old == (common || loss) && new == (common || gain))?;
        let (mut gained, mut lost) = (false, false);
        let comparison = if common {
            let wider = self.query(
                "(and prior current newpass (not oldpass))",
                json!({"kind":"widened"}),
                |x, y, a, b| a && b && !x.accepted() && y.accepted(),
            )?;
            let narrower = self.query(
                "(and prior current oldpass (not newpass))",
                json!({"kind":"narrowed"}),
                |x, y, a, b| a && b && x.accepted() && !y.accepted(),
            )?;
            (gained, lost) = (wider, narrower);
            direction(wider, narrower)
        } else {
            "disjoint"
        };
        let outside = |before: bool, after: bool| !(before && after);
        // Assumptions limit analysis, never the reports a program accepts at run
        // time. Once both revisions share an assumption, a rule weakened outside
        // it would otherwise look equivalent.
        gained |= self.query(
            "(and (not (and prior current)) newpass (not oldpass))",
            json!({"kind":"widenedOutside"}),
            |x, y, a, b| !x.accepted() && y.accepted() && outside(a, b),
        )?;
        lost |= self.query(
            "(and (not (and prior current)) oldpass (not newpass))",
            json!({"kind":"narrowedOutside"}),
            |x, y, a, b| x.accepted() && !y.accepted() && outside(a, b),
        )?;
        let reachable = self.query("(and prior newpass)", Value::Null, |_, y, a, _| {
            a && y.accepted()
        })?;
        let mut invariants = vec![];
        for i in 0..self.old.invariants.len() {
            let name = self.old.normalized["invariants"][i]["name"].clone();
            let rule = &self.old.invariants[i];
            // Prefer an example removed from the domain if the edit hides
            // a failure. Also check the intersection when it exists.
            let condition = smt(rule, &self.problem.symbols);
            let mut violated = false;
            for (enabled, inside, domain) in
                [(loss, false, "(not current)"), (common, true, "current")]
            {
                if reachable && enabled {
                    violated |= self.query(
                        &format!("(and prior {domain} newpass (not {condition}))"),
                        json!({"kind":"violation","group":"invariants","name":name}),
                        |_, y, a, b| a && b == inside && y.accepted() && !holds(rule, y),
                    )?;
                }
            }
            let status = if !reachable {
                "vacuous"
            } else if violated {
                "violated"
            } else {
                "proved"
            };
            invariants.push(json!({"name":name,"status":status}));
        }
        let predicates = self.predicates()?;
        let mut report = json!({"status":"complete","domain":direction(gain,loss),"comparison":comparison,"unrestricted":direction(gained, lost),"historicalInvariants":invariants,"predicates":predicates});
        report["witnesses"] = Value::Array(self.witnesses);
        if !old || !new {
            report["status"] = json!("contradictory");
            report["reason"] = json!(match (old, new) {
                (false, false) => "Both assumption sets are contradictory",
                (false, true) => "Historical assumptions are contradictory",
                _ => "Candidate assumptions are contradictory",
            });
        }
        Ok(report)
    }
}

fn failure(status: &str, reason: String) -> Value {
    json!({"status":status,"reason":reason,"historicalInvariants":[],"predicates":[],"witnesses":[]})
}

/// Inputs are the program entries of two versioned projects. Only source and
/// policy participate here. The project engine handles cases and identities.
pub fn historical(old: &Value, new: &Value) -> Result<Value> {
    let source = |p: &Value| {
        prepare(
            p["source"]
                .as_str()
                .ok_or_else(|| Diagnostic::new("analysis", "Expected source string"))?,
        )
    };
    let baseline = source(old)?;
    let candidate = source(new)?;
    let unrestricted = Policy::parse(&Value::Null, &candidate.inputs)?;
    let problem = match Problem::new(&candidate, Some(&baseline), &unrestricted) {
        Ok(p) => p,
        Err(e) => return Ok(failure("incompatible", e.message)),
    };
    // Express both policies in candidate input order, even if declarations moved.
    let old = Policy::parse(old, &candidate.inputs)?;
    let new = Policy::parse(new, &candidate.inputs)?;
    Ok(Solver::new()
        .and_then(|solver| {
            Session {
                problem,
                old: &old,
                new: &new,
                solver,
                witnesses: vec![],
            }
            .solve()
        })
        .unwrap_or_else(|reason| failure("unresolved", reason)))
}

/// A historical example can be stored without asking the solver to find the
/// same model twice. Check the concrete distinction on the supplied facts.
pub(crate) fn distinguishes(old: &Value, new: &Value, evidence: &Value) -> Result<bool> {
    let a = prepare(old["source"].as_str().unwrap())?;
    let b = prepare(new["source"].as_str().unwrap())?;
    let previous = Policy::parse(old, &b.inputs)?;
    let current = Policy::parse(new, &b.inputs)?;
    let replay = |p: &Prepared| {
        Replay::evaluate(p, evidence.clone()).map_err(|e| Diagnostic::new("history", e))
    };
    let x = replay(&a)?;
    let y = replay(&b)?;
    let before = admitted(&previous, &y);
    let after = admitted(&current, &y);
    if before != after
        || x.accepted() != y.accepted()
        || (before && y.accepted() && previous.invariants.iter().any(|r| !holds(r, &y)))
    {
        return Ok(true);
    }
    for (group, left, right) in [
        ("assumptions", &previous.assumptions, &current.assumptions),
        ("invariants", &previous.invariants, &current.invariants),
    ] {
        for (i, expr) in left.iter().enumerate() {
            let name = &previous.normalized[group][i]["name"];
            if let Some(j) = current.normalized[group]
                .as_array()
                .unwrap()
                .iter()
                .position(|p| p["name"] == *name)
                && holds(expr, &y) != holds(&right[j], &y)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
