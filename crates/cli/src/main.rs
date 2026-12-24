mod analysis;
mod bundle;
mod model;
mod projects;
mod reference;
mod server;
use clap::Parser;
use noesis_core::{
    Diagnostic,
    compiler::Worker,
    ensure,
    language::{parse, unprintable},
    ledger::{Ledger, default_path},
    runtime::{compare, plan, run, verify},
};
use serde_json::{Value, json};
use std::{error::Error, fs, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const HELP: &str = "Noesis 0.6 · local decision workbench
  noesis reference inspect PROJECT
  noesis reference accept PROJECT NAME DIGEST PRIOR_ID_OR_ZERO REASON
  noesis reference list
  noesis reference export ID DIGEST
  noesis reference verify PROJECT|@ID DIGEST BUNDLE [--acknowledge HASH] [--json]
  noesis bundle create PROJECT [--preview]
  noesis bundle compare EARLIER CURRENT [--acknowledge HASH] [--preview]
  noesis bundle inspect|verify|review BUNDLE [--json]
  noesis bundle extract BUNDLE --output NEW_DIRECTORY
  noesis review-history EARLIER CURRENT [--acknowledge HASH] [--json]
  noesis capture-history EARLIER CURRENT --program NAME --input CASE.json --comparison-hash HASH
  noesis example-project > project.noesis.json
  noesis test [PROJECT] [--program NAME] [--filter CASE]
  noesis review [PROJECT] [--program NAME]
  noesis generate [PROJECT] --program NAME
  noesis explain [PROJECT] --program NAME --input REPORT.json
  noesis capture [PROJECT] --program NAME --input CASE.json --change-hash HASH
  noesis accept [PROJECT] --program NAME --change-hash HASH
  noesis demo
  noesis check PROGRAM.noe
  noesis analyze PROGRAM.noe [--baseline OLD.noe] [--policy POLICY.json]
  noesis run PROGRAM.noe --input REPORT.json [--allow-assess] [--model NAME] [--id KEY]
  noesis fork ID --input REPORT.json [--allow-assess] [--model NAME] [--id KEY]
  noesis history
  noesis show ID
  noesis verify ID
  noesis verify-file RECORD.json
  noesis compare ID ID
  noesis studio [--port 4173]

Use --json for machine-readable results, --db FILE to choose a ledger.
--model explicitly sends intent, facts and eligibility to the local Ollama service.
No grants are inherited. A denied assessment is recorded.";

#[derive(Parser)]
#[command(disable_help_flag = true)]
struct Args {
    #[arg(short, long)]
    help: bool,
    #[arg(long)]
    json: bool,
    #[arg(long)]
    db: Option<String>,
    #[arg(long)]
    baseline: Option<String>,
    #[arg(long)]
    policy: Option<String>,
    #[arg(long)]
    input: Option<String>,
    #[arg(long)]
    allow_assess: bool,
    #[arg(long)]
    id: Option<String>,
    #[arg(long)]
    model: Option<String>,
    #[arg(long)]
    port: Option<String>,
    #[arg(long)]
    program: Option<String>,
    #[arg(long)]
    filter: Option<String>,
    #[arg(long)]
    change_hash: Option<String>,
    #[arg(long)]
    acknowledge: Option<String>,
    #[arg(long)]
    comparison_hash: Option<String>,
    #[arg(long)]
    output: Option<String>,
    #[arg(long)]
    preview: bool,
    words: Vec<String>,
}
macro_rules! example{
    ($name:literal)=>{json!({"name":$name,"source":include_str!(concat!("../../../examples/",$name,".noe")),
        "evidence":serde_json::from_str::<Value>(include_str!(concat!("../../../examples/",$name,".json"))).unwrap()})};
}
fn examples() -> Value {
    json!([
        example!("patch"),
        example!("research"),
        example!("continuity")
    ])
}
fn print_json(r: &Value) {
    println!("{}", safe_json(serde_json::to_string_pretty(r).unwrap()))
}
/// Output can quote received files and the local reference store. JSON already
/// escapes C0 controls. Escape the other characters that can drive or disguise
/// the terminal, such as DEL, C1 controls and direction marks. The JSON stays
/// equivalent.
fn safe_json(json: String) -> String {
    let unsafe_char = |c: char| c > '\u{1f}' && unprintable(c);
    if !json.chars().any(unsafe_char) {
        return json;
    }
    let mut out = String::with_capacity(json.len() + 32);
    for c in json.chars() {
        if unsafe_char(c) {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}
/// Escape every string in a report before it is rendered as text.
fn plain_value(v: &mut Value) {
    match v {
        Value::String(s) if s.chars().any(|c| c != '\n' && unprintable(c)) => *s = plain(s),
        Value::Array(items) => items.iter_mut().for_each(plain_value),
        Value::Object(fields) => fields.values_mut().for_each(plain_value),
        _ => {}
    }
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn render(r: &Value) {
    let receipt = &r["receipt"];
    println!(
        "\n{}   /   {}   ·   {}   ·   {}",
        text(&r["view"]["title"]),
        text(&r["familiar"]),
        text(&r["evidence"]["revision"]),
        text(&receipt["status"]).to_uppercase()
    );
    println!("{}", text(&r["intent"]));
    println!(
        "{}",
        r["view"]["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| format!("{} {}", text(&f["label"]), f["value"]))
            .collect::<Vec<_>>()
            .join("   |   ")
    );
    for b in r["beliefs"].as_array().into_iter().flatten() {
        println!(
            "  {} = {}    ({})",
            text(&b["name"]),
            b["value"],
            text(&b["rule"])
        );
    }
    println!(
        "  proposal {} via {}   ·   grant {}   ·   Wasm {}",
        text(&r["proposal"]["action"]),
        text(&r["proposal"]["by"]),
        if r["granted"] == true { "yes" } else { "no" },
        match receipt["started"].as_bool() {
            Some(true) => "started",
            Some(false) => "idle",
            None => "unconfirmed",
        }
    );
    for c in receipt["checks"].as_array().into_iter().flatten() {
        println!(
            "  {} {}",
            if c["passed"] == true { "✓" } else { "×" },
            text(&c["label"])
        );
    }
    println!(
        "{}\nAttempt  {}{}",
        text(&receipt["reason"]),
        text(&r["id"]),
        r["parent"]
            .as_str()
            .map(|p| format!("    fork of {p}"))
            .unwrap_or_default()
    );
}
fn read_json(path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn validate(r: &Value) -> Result<u8> {
    let result = verify(r)?;
    print_json(&result);
    Ok(if result["verified"] == true { 0 } else { 3 })
}
/// Error text can quote a received file, such as an unknown field name. Show
/// control, format and separator characters as escapes so a file cannot drive
/// or disguise the terminal.
fn plain(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        if c != '\n' && unprintable(c) {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn main() -> ExitCode {
    match command() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("Noesis · {}", plain(&e.to_string()));
            ExitCode::from(64)
        }
    }
}
fn command() -> Result<u8> {
    let v = Args::try_parse()?;
    let Some((cmd, args)) = v.words.split_first() else {
        println!("{HELP}");
        return Ok(0);
    };
    if v.help || cmd == "help" {
        println!("{HELP}");
        return Ok(0);
    }
    let cmd = cmd.as_str();
    if cmd == "reference" {
        return reference::command(&v, args);
    }
    if cmd == "bundle" {
        return Ok(bundle::command(&v, args));
    }
    ensure(
        !v.preview && v.output.is_none(),
        "Only bundle accepts --preview or --output",
    )?;
    if matches!(cmd, "review-history" | "capture-history") {
        return projects::historical(&v, cmd, args);
    }
    ensure(
        v.acknowledge.is_none() && v.comparison_hash.is_none(),
        "Historical flags require a historical command",
    )?;

    if matches!(
        cmd,
        "test" | "review" | "example-project" | "capture" | "accept" | "generate" | "explain"
    ) {
        return projects::command(&v, cmd, args);
    }
    ensure(
        v.program.is_none() && v.filter.is_none() && v.change_hash.is_none(),
        "Project flags require a project command",
    )?;
    let arity = match cmd {
        "demo" | "history" | "studio" => 0,
        "compare" => 2,
        "analyze" | "check" | "verify-file" | "verify" | "show" | "run" | "fork" => 1,
        _ => return Err(HELP.into()),
    };
    ensure(args.len() == arity, HELP)?;
    if cmd == "analyze" {
        return analysis::command(&v, &args[0]);
    }
    ensure(
        v.baseline.is_none() && v.policy.is_none(),
        "Only analyze accepts --policy or --baseline",
    )?;
    if cmd == "check" {
        let p = parse(&fs::read_to_string(&args[0])?)?;
        Worker::prepare(&p)?;
        if v.json {
            print_json(&json!({"familiar":p.familiar,"checks":p.checks.len(),"imports":0}))
        } else {
            println!(
                "Valid · {} · {} checks · 0 Wasm imports",
                p.familiar,
                p.checks.len()
            )
        }
        return Ok(0);
    }
    if cmd == "verify-file" {
        return validate(&read_json(&args[0])?);
    }
    let db = Ledger::open(&v.db.unwrap_or_else(default_path))?;
    let show = if v.json { print_json } else { render };
    match cmd {
        "studio" => {
            let port = v
                .port
                .as_deref()
                .unwrap_or("4173")
                .parse()
                .map_err(|_| Diagnostic::new("cli", "Invalid port"))?;
            server::serve(db, port)?;
        }
        "demo" => {
            let mut patch = example!("patch");
            patch["granted"] = json!(true);
            let base = run(&db, &patch)?;
            let regression: Value =
                serde_json::from_str(include_str!("../../../examples/regression.json"))?;
            let next = run(
                &db,
                &json!({"source":patch["source"],"evidence":regression,"parent":base["id"],"granted":true}),
            )?;
            patch["granted"] = json!(false);
            let denied = run(&db, &patch)?;
            ensure(
                base["receipt"]["status"] == "passed"
                    && next["receipt"]["status"] == "failed"
                    && denied["receipt"]["status"] == "denied",
                "Demo outcomes differ from expectations",
            )?;
            if v.json {
                print_json(&json!([base, next, denied]))
            } else {
                for r in [base, next, denied] {
                    render(&r)
                }
                println!("\nOpen the workbench with npm start to inspect these decisions.")
            }
        }
        "history" => {
            let rows = db.list(50)?;
            if v.json {
                print_json(&json!(rows))
            } else {
                println!("{:36}  {:14}  {:16}  Status", "ID", "Familiar", "Revision");
                for r in rows {
                    println!(
                        "{:36}  {:14}  {:16}  {}",
                        text(&r["id"]),
                        text(&r["familiar"]),
                        text(&r["revision"]),
                        text(&r["status"])
                    )
                }
            }
        }
        "show" => show(&db.require(&args[0])?),
        "verify" => return validate(&db.require(&args[0])?),
        "compare" => print_json(&compare(&db.require(&args[0])?, &db.require(&args[1])?)?),
        "run" | "fork" => {
            let input = v.input.as_deref().ok_or("Pass --input REPORT.json")?;
            let parent = if cmd == "fork" {
                db.require(&args[0])?
            } else {
                Value::Null
            };
            ensure(
                parent["receipt"]["status"] != "unknown",
                "Resolve the missing receipt before forking",
            )?;
            let source = if cmd == "fork" {
                text(&parent["source"]).to_string()
            } else {
                fs::read_to_string(&args[0])?
            };
            let evidence = read_json(input)?;
            let mut req = json!({"source":source,"evidence":evidence,"parent":parent["id"],"granted":v.allow_assess});
            if let Some(model) = v.model {
                ensure(v.id.is_none(), "Model runs receive fresh IDs. Omit --id.")?;
                req["suggestion"] = model::suggest(&plan(&source, &evidence)?.snapshot, &model)?;
            }
            if let Some(id) = v.id {
                req["id"] = json!(id)
            }
            let r = run(&db, &req)?;
            show(&r);
            return Ok(match text(&r["receipt"]["status"]) {
                "passed" => 0,
                "failed" => 1,
                "unknown" => 3,
                _ => 2,
            });
        }
        _ => unreachable!(),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_escapes_keep_equivalent_json() {
        let value = json!({"name":"a\u{1b}b\u{7f}\u{9b}\u{202e}\u{e0001}\nc"});
        let shown = safe_json(value.to_string());
        assert!(
            !shown.chars().any(|c| c > '\u{1f}' && unprintable(c)),
            "{shown}"
        );
        assert!(shown.contains("\\udb40\\udc01"), "{shown}");
        assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), value);
        let mut text = value.clone();
        plain_value(&mut text);
        assert_eq!(
            text["name"],
            "a\\u{1b}b\\u{7f}\\u{9b}\\u{202e}\\u{e0001}\nc"
        );
    }
}
