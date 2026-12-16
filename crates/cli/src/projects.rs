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
