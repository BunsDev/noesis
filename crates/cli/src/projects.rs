//! Project commands intentionally run before opening any ledger.
use super::{Args, Result, analysis, print_json, text};
use noesis_core::{authoring::dispatch, ensure, json};
use serde_json::{Value, json};

fn read(path: &str) -> Result<Value> {
    Ok(json::parse(analysis::read(path, 32768)?.as_bytes())?)
}

pub(super) fn command(v: &Args, cmd: &str, args: &[String]) -> Result<u8> {
    let update = matches!(cmd, "capture" | "accept");
    ensure(
        !v.allow_assess
            && v.model.is_none()
            && v.id.is_none()
            && v.port.is_none()
            && v.db.is_none()
            && v.policy.is_none()
            && v.baseline.is_none(),
        "Project commands are hypothetical. Supply a project file without execution or analysis flags.",
    )?;
    ensure(
        args.len() <= 1 && (cmd != "example-project" || args.is_empty() && v.program.is_none()),
        super::HELP,
    )?;
    ensure(
        v.filter.is_none() || cmd == "test",
        "Only test accepts --filter",
    )?;
    ensure(
        v.input.is_some() == matches!(cmd, "capture" | "explain"),
        "Only capture and explain require --input",
    )?;
    ensure(
        v.change_hash.is_some() == update,
        "Only capture and accept require --change-hash",
    )?;
    if cmd == "example-project" {
        print_json(&dispatch("projectExample", &json!({}))?);
        return Ok(0);
    }
    let project = read(args.first().map_or("project.noesis.json", String::as_str))?;
    let mut req = json!({});
    req["project"] = project;
    if let Some(name) = &v.program {
        req["program"] = json!(name);
    }
    if let Some(filter) = &v.filter {
        req["filter"] = json!(filter);
    }
    if !matches!(cmd, "test" | "review") {
        ensure(v.program.is_some(), "Choose a program with --program NAME")?;
    }
    let report = match cmd {
        "test" => dispatch("projectTest", &req)?,
        "review" => dispatch("projectReview", &req)?,
        "capture" | "accept" => {
            req["changeHash"] = json!(v.change_hash);
            if let Some(file) = &v.input {
                let case = read(file)?;
                ensure(case.is_object(), "Expected case object")?;
                for (key, value) in case.as_object().unwrap() {
                    ensure(
                        matches!(
                            key.as_str(),
                            "name" | "kind" | "property" | "expect" | "evidence"
                        ),
                        format!("Unexpected capture field {key}"),
                    )?;
                    req[key] = value.clone();
                }
            }
            print_json(&dispatch(
                if cmd == "capture" {
                    "projectCapture"
                } else {
                    "projectAccept"
                },
                &req,
            )?);
            return Ok(0);
        }
        _ => {
            dispatch("projectValidate", &json!({"project":req["project"]}))?;
            let p = req["project"]["programs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == req["program"])
                .ok_or("No matching program")?;
            let mut input = json!({"source":p["source"]});
            if let Some(policy) = p.get("policy") {
                input["policy"] = policy.clone();
            }
            if let Some(file) = &v.input {
                input["evidence"] = read(file)?;
            } else {
                input["covered"] = p["cases"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c["evidence"].clone())
                    .collect();
            }
            dispatch(cmd, &input)?
        }
    };
    if v.json || !matches!(cmd, "test" | "review") {
        print_json(&report);
    } else {
        for p in report["programs"].as_array().unwrap() {
            println!(
                "{} · {} · {}",
                text(&p["name"]),
                text(&p["status"]),
                text(&p["changeHash"])
            );
            for case in p["cases"].as_array().unwrap() {
                println!(
                    "  {} {} · {}",
                    if case["passed"] == true { "✓" } else { "×" },
                    text(&case["name"]),
                    text(&case["actual"]["outcome"])
                );
                for d in case["differences"].as_array().unwrap() {
                    println!(
                        "    line {} · {} expected {}, got {}",
                        d["line"],
                        text(&d["field"]),
                        d["expected"],
                        d["actual"]
                    );
                }
            }
            if let Some(a) = p.get("analysis") {
                analysis::render(a);
            }
        }
        println!(
            "{} · {} cases · {} failed",
            text(&report["status"]),
            report["total"],
            report["failed"]
        );
        if let Some(us) = report.get("elapsedUs") {
            println!("{us} µs");
        }
    }
    Ok(match text(&report["status"]) {
        "passed" | "complete" | "minimum" => 0,
        "failed" => 1,
        "unresolved" | "alternative" => 3,
        _ => 2,
    })
}

pub(super) fn historical(v: &Args, cmd: &str, args: &[String]) -> Result<u8> {
    ensure(args.len() == 2, super::HELP)?;
    ensure(
        !v.allow_assess
            && v.model.is_none()
            && v.id.is_none()
            && v.port.is_none()
            && v.db.is_none()
            && v.policy.is_none()
            && v.baseline.is_none()
            && v.filter.is_none()
            && v.change_hash.is_none(),
        "Historical review requires two complete local project files and no execution flags",
    )?;
    let mut input = json!({});
    input["previous"] = read(&args[0])?;
    input["project"] = read(&args[1])?;
    if cmd == "capture-history" {
        ensure(
            v.acknowledge.is_none() && v.program.is_some() && v.comparison_hash.is_some(),
            "Capture requires --program, --comparison-hash and --input",
        )?;
        let case = read(v.input.as_deref().ok_or("Missing --input CASE.json")?)?;
        let fields = case.as_object().ok_or("Expected a case object")?;
        for (key, value) in fields {
            ensure(
                matches!(key.as_str(), "name" | "evidence" | "expect"),
                format!("Unexpected case field {key}"),
            )?;
            input[key] = value.clone();
        }
        input["program"] = json!(v.program);
        input["comparisonHash"] = json!(v.comparison_hash);
        print_json(&dispatch("historicalCapture", &input)?);
        return Ok(0);
    }
    ensure(
        v.comparison_hash.is_none() && v.input.is_none() && v.program.is_none(),
        "Use review-history EARLIER CURRENT [--acknowledge HASH] [--json]",
    )?;
    if let Some(hash) = &v.acknowledge {
        input["acknowledgement"] = json!(hash);
    }
    let report = dispatch("historicalReview", &input)?;
    if v.json {
        print_json(&report);
    } else {
        render_history(&report);
    }
    Ok(match text(&report["status"]) {
        "passed" => 0,
        "failed" => 1,
        "empty" | "review" => 2,
        _ => 3,
    })
}

pub(super) fn render_history(r: &Value) {
    println!(
        "Historical review · {}   Current project · {}",
        text(&r["status"]),
        text(&r["currentStatus"])
    );
    println!("Snapshot pair · {}", text(&r["comparisonHash"]));
    if r["acknowledged"] == true {
        println!("Changes acknowledged for this pair");
    }
    for issue in r["currentIssues"].as_array().unwrap() {
        println!(
            "Current {} · {}",
            text(&issue["name"]),
            text(&issue["status"])
        );
        for c in issue["cases"].as_array().unwrap() {
            println!("  {} · {}", text(&c["name"]), c["differences"]);
        }
        analysis::render(&issue["analysis"]);
    }
    for p in r["programs"].as_array().unwrap() {
        println!(
            "\n{} · {} · {}",
            text(&p["name"]),
            text(&p["change"]),
            text(&p["status"])
        );
        if let Some(reason) = p["reason"].as_str() {
            println!("  {reason}");
        }
        for (field, label) in [
            ("sourceChanged", "Source changed"),
            ("baselineChanged", "Pinned baseline changed"),
            ("acceptedChanged", "Saved intent hash changed"),
        ] {
            if p[field] == true {
                println!("  {label}");
            }
        }
        let a = &p["analysis"];
        if let Some(reason) = a["reason"].as_str() {
            println!("  {reason}");
        }
        if a["domain"].is_string() {
            println!(
                "  Domain {} · shared acceptance {} · acceptance on all inputs {}",
                text(&a["domain"]),
                text(&a["comparison"]),
                text(&a["unrestricted"])
            );
        }
        for c in p["replay"]["cases"].as_array().into_iter().flatten() {
            println!(
                "  Case {} · {} · {} → {} · {}",
                text(&c["name"]),
                text(&c["change"]),
                text(&c["before"]),
                c["actual"].as_str().unwrap_or("unavailable"),
                text(&c["status"])
            );
            for d in c["differences"].as_array().into_iter().flatten() {
                println!(
                    "    line {} · {} expected {}, got {}",
                    d["line"],
                    text(&d["field"]),
                    d["expected"],
                    d["actual"]
                );
            }
            for m in c["missing"].as_array().into_iter().flatten() {
                println!("    unavailable · {}", text(m));
            }
        }
        for item in a["predicates"].as_array().into_iter().flatten() {
            println!(
                "  {} · {} · {}",
                text(&item["group"]),
                text(&item["name"]),
                text(&item["change"])
            );
        }
        for i in a["historicalInvariants"].as_array().into_iter().flatten() {
            println!(
                "  Earlier invariant · {} · {}",
                text(&i["name"]),
                text(&i["status"])
            );
        }
        for w in a["witnesses"].as_array().into_iter().flatten() {
            println!(
                "  {} {} · {}",
                text(&w["kind"]),
                text(&w["name"]),
                w["evidence"]
            );
        }
    }
}
