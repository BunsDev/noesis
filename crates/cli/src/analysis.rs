use super::{Args, Result, print_json, text};
use noesis_core::{ensure, json};
use serde_json::{Value, json};
use std::{fs::File, io::Read};

pub(super) fn read(path: &str, kib: usize) -> Result<String> {
    let limit = kib * 1024;
    let mut data = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    ensure(data.len() <= limit, format!("Input file exceeds {kib} KiB"))?;
    Ok(String::from_utf8(data)?)
}

pub(super) fn command(args: &Args, path: &str) -> Result<u8> {
    ensure(
        !args.allow_assess
            && args.model.is_none()
            && args.input.is_none()
            && args.id.is_none()
            && args.port.is_none(),
        "Analysis accepts source, --baseline, --policy and --json. It cannot execute an assessment.",
    )?;
    let mut request = json!({"source":read(path,32)?});
    if let Some(baseline) = &args.baseline {
        request["baseline"] = json!(read(baseline, 32)?);
    }
    if let Some(policy) = &args.policy {
        request["policy"] = json::parse(read(policy, 512)?.as_bytes())?;
    }
    let report = noesis_core::analysis::analyze(&request)?;
    if args.json {
        print_json(&report);
    } else {
        render(&report);
    }
    Ok(match text(&report["status"]) {
        "complete" if report["reachable"] == false => 2,
        "complete" if items(&report["invariants"]).any(|r| r["status"] == "violated") => 1,
        "complete" => 0,
        "contradictory" => 2,
        _ => 3,
    })
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub(super) fn render(report: &Value) {
    println!(
        "Acceptance analysis · {} · hypothetical grant",
        text(&report["status"])
    );
    println!("Domain · declared input types and bounds");
    for a in items(&report["policy"]["assumptions"]) {
        println!("  Assume {}  ({})", text(&a["name"]), text(&a["rule"]));
    }
    if let Some(reason) = report["reason"].as_str() {
        println!("{reason}");
        return;
    }
    println!("Candidate can pass · {}", report["reachable"]);
    if let Some(change) = report["comparison"].as_str() {
        println!(
            "Acceptance compared with baseline · {}",
            if change == "both" {
                "changes in both directions"
            } else {
                change
            }
        );
    }
    for (inv, rule) in items(&report["invariants"]).zip(items(&report["policy"]["invariants"])) {
        println!(
            "  {} · {}  ({})",
            text(&inv["status"]),
            text(&inv["name"]),
            text(&rule["rule"])
        );
    }
    for check in items(&report["redundant"]) {
        println!("  Individually redundant check · {}", text(check));
    }
    for w in items(&report["witnesses"]) {
        println!("\nWitness · {} {}", text(&w["kind"]), text(&w["name"]));
        print_json(&w["evidence"]);
        for side in ["baseline", "candidate"] {
            let t = &w[side];
            if t.is_null() {
                continue;
            }
            println!(
                "  {side} accepted = {} · guard = {} ({})",
                t["accepted"],
                t["guard"],
                text(&t["guardRule"])
            );
            for b in items(&t["beliefs"]) {
                println!(
                    "    {} = {} ({})",
                    text(&b["name"]),
                    b["value"],
                    text(&b["rule"])
                );
            }
            for c in items(&t["checks"]) {
                println!(
                    "    {} = {} ({})",
                    text(&c["label"]),
                    c["value"],
                    text(&c["rule"])
                );
            }
        }
    }
}
