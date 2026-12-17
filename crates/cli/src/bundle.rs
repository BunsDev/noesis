//! Read-only bundle operations run before any ledger is opened.
use super::{Args, Result, analysis, text};
use noesis_core::{Diagnostic, authoring::dispatch, ensure, json};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

pub(super) fn command(v: &Args, args: &[String]) -> u8 {
    match run(v, args) {
        Ok(code) => code,
        Err(e) => {
            let (code, kind) = if e.is::<io::Error>() {
                (74, "bundle.io")
            } else if e
                .downcast_ref::<Diagnostic>()
                .is_some_and(|d| d.phase == "incompatible")
            {
                (4, "bundle.incompatible")
            } else {
                (64, "bundle.invalid")
            };
            let message = super::plain(&e.to_string());
            if v.json {
                eprintln!("{}", json!({"code":kind,"message":message}));
            } else {
                eprintln!("{kind} · {message}");
            }
            code
        }
    }
}

fn run(v: &Args, args: &[String]) -> Result<u8> {
    let Some((op, paths)) = args.split_first() else {
        return Err(super::HELP.into());
    };
    let op = op.as_str();
    ensure(
        !v.allow_assess
            && v.model.is_none()
            && v.id.is_none()
            && v.port.is_none()
            && v.db.is_none()
            && v.policy.is_none()
            && v.baseline.is_none()
            && v.input.is_none()
            && v.program.is_none()
            && v.filter.is_none()
            && v.change_hash.is_none()
            && v.comparison_hash.is_none(),
        "Bundle commands accept no execution, analysis or project flags",
    )?;
    ensure(
        paths.len() == if op == "compare" { 2 } else { 1 }
            && matches!(
                op,
                "create" | "compare" | "inspect" | "extract" | "verify" | "review"
            )
            && (op == "extract") == v.output.is_some()
            && (!v.preview || matches!(op, "create" | "compare"))
            && (v.acknowledge.is_none() || op == "compare"),
        super::HELP,
    )?;
    let mut out = io::stdout().lock();
    if matches!(op, "create" | "compare") {
        let project = |path: &str| -> Result<Value> {
            Ok(json::parse(analysis::read(path, 32768)?.as_bytes())?)
        };
        let mut input = json!({});
        if op == "compare" {
            input["previous"] = project(&paths[0])?;
            if let Some(hash) = &v.acknowledge {
                input["acknowledgement"] = json!(hash);
            }
        }
        input["project"] = project(paths.last().unwrap())?;
        let bundle = dispatch("bundleCreate", &input)?;
        if v.preview {
            if v.json {
                writeln!(out, "{}", summary(&bundle))?;
            } else {
                describe(&mut out, &bundle)?;
            }
        } else {
            writeln!(out, "{bundle}")?;
        }
        return Ok(0);
    }

    let mut request = json!({});
    request["bundle"] = Value::String(analysis::read(&paths[0], 96 * 1024)?);
    let inspect = matches!(op, "inspect" | "extract");
    let r = dispatch(
        if inspect {
            "bundleInspect"
        } else {
            "bundleVerify"
        },
        &request,
    )?;
    if let Some(dir) = &v.output {
        if r["integrity"] != true {
            if v.json {
                writeln!(
                    out,
                    "{}",
                    json!({"discrepancies":r["discrepancies"],"integrity":false})
                )?;
            } else {
                writeln!(out, "Extraction refused · inconsistent identities")?;
                issues(&mut out, &r)?;
            }
            return Ok(5);
        }
        let names = extract(Path::new(dir), &r["bundle"])?;
        if v.json {
            writeln!(out, "{}", json!({"files":names}))?;
        } else {
            writeln!(
                out,
                "Extracted {} snapshot(s) to {dir} · verify before relying on claims",
                names.len()
            )?;
        }
        return Ok(0);
    }
    if v.json {
        writeln!(out, "{r}")?;
    } else {
        if inspect {
            describe(&mut out, &r["bundle"])?;
            writeln!(
                out,
                "Integrity · {} · local verification pending",
                r["integrity"]
            )?;
        } else {
            writeln!(
                out,
                "Reproduction · {}   Policy · {}   Witnesses checked · {}",
                text(&r["status"]),
                text(&r["policy"]),
                r["witnessesChecked"]
            )?;
            writeln!(
                out,
                "Current cases · {} of {} failed   Formal analysis · {}",
                r["concrete"]["failed"],
                r["concrete"]["total"],
                text(&r["formal"])
            )?;
            for p in r["local"]["programs"].as_array().into_iter().flatten() {
                writeln!(out, "  {} · {}", p["name"], text(&p["status"]))?;
                for property in p["analysis"]["historicalInvariants"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|item| item["status"] != "proved")
                {
                    writeln!(
                        out,
                        "    Earlier invariant {} · {}",
                        property["name"], property["status"]
                    )?;
                }
                let analysis = &p["analysis"];
                if let Some(witness) = analysis["witnesses"].as_array().and_then(|items| {
                    items
                        .iter()
                        .find(|w| w["kind"] == "violation")
                        .or_else(|| items.first())
                }) {
                    writeln!(
                        out,
                        "    Example · {} · {}",
                        witness["kind"], witness["evidence"]["facts"]
                    )?;
                }
                render_cases(&mut out, &p["replay"]["cases"])?;
                render_cases(&mut out, &p["cases"])?;
            }
            for p in r["local"]["currentIssues"].as_array().into_iter().flatten() {
                writeln!(out, "  Current project · {} · {}", p["name"], p["status"])?;
                render_cases(&mut out, &p["cases"])?;
            }
            if r["local"]["acknowledged"] == true {
                writeln!(
                    out,
                    "This passing verdict includes an acknowledgement for the exact pair."
                )?;
            }
            if let Some(hash) = r["local"].get("comparisonHash") {
                writeln!(out, "Comparison · {hash}")?;
            }
            for item in r["pending"].as_array().into_iter().flatten() {
                writeln!(out, "Pending · {item}")?;
            }
        }
        issues(&mut out, &r)?;
    }
    if inspect {
        return Ok(if r["integrity"] == true { 0 } else { 5 });
    }
    Ok(match text(&r["status"]) {
        "reproduced" => match text(&r["policy"]) {
            "passed" => 0,
            "failed" => 1,
            "review" | "empty" => 2,
            "incompatible" => 4,
            _ => 3,
        },
        "incompatible" => 4,
        "inconsistent" => 5,
        _ => 3,
    })
}

fn render_cases(out: &mut impl Write, cases: &Value) -> io::Result<()> {
    for c in cases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["passed"] != true && c["status"] != "passed")
        .take(5)
    {
        writeln!(out, "    Case {}", c["name"])?;
        for d in c["differences"].as_array().into_iter().flatten().take(5) {
            writeln!(
                out,
                "      line {} · {} expected {}, observed {}",
                d["line"], d["field"], d["expected"], d["actual"]
            )?;
        }
        if c["status"] == "inapplicable" {
            writeln!(out, "      Missing {}", c["missing"])?;
        }
    }
    Ok(())
}

fn summary(b: &Value) -> Value {
    let mut items = vec![];
    for key in ["previous", "project"] {
        if let Some(snapshot) = b.get(key) {
            let programs = snapshot["programs"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| json!({"name":p["name"],"cases":p["cases"].as_array().map(Vec::len)}))
                .collect::<Vec<_>>();
            items.push(json!({"role":key,"name":snapshot["name"],"programs":programs}));
        }
    }
    json!({"snapshots":items,"claim":b["claim"]["status"],"engine":b["engine"],"solver":b["solver"],"contentHash":b["contentHash"],"acknowledgement":b["acknowledgement"]})
}

fn describe(out: &mut impl Write, b: &Value) -> io::Result<()> {
    writeln!(
        out,
        "Includes complete sources, baselines, policies, evidence, case origins, expectations, review decisions and claims. Check for private data before sharing."
    )?;
    for s in summary(b)["snapshots"].as_array().unwrap() {
        writeln!(out, "{} · {}", text(&s["role"]), s["name"])?;
        for p in s["programs"].as_array().unwrap() {
            writeln!(out, "  {} · cases {}", p["name"], p["cases"])?;
        }
    }
    if let Some(ack) = b.get("acknowledgement") {
        writeln!(out, "Supplied acknowledgement · {ack}")?;
    }
    writeln!(
        out,
        "Claim · {}   Engine · {}   Solver · {}\nContent · {}",
        b["claim"]["status"], b["engine"], b["solver"], b["contentHash"]
    )
}
fn issues(out: &mut impl Write, r: &Value) -> io::Result<()> {
    for d in r["discrepancies"].as_array().into_iter().flatten() {
        writeln!(
            out,
            "{} · {} · {}\n  {}",
            text(&d["code"]),
            d["path"],
            text(&d["message"]),
            text(&d["action"])
        )?;
        if let (Some(a), Some(b)) = (d.get("supplied"), d.get("computed")) {
            writeln!(out, "  Supplied {a} · computed {b}")?;
        }
    }
    Ok(())
}

fn extract(dir: &Path, b: &Value) -> io::Result<Vec<String>> {
    fs::create_dir(dir)?;
    let mut names = Vec::new();
    let result = (|| {
        for key in ["previous", "project"] {
            if let Some(snapshot) = b.get(key) {
                let name = format!("{key}.noesis.json");
                let mut file = fs::File::create_new(dir.join(&name))?;
                names.push(name);
                writeln!(file, "{snapshot}")?;
                file.sync_all()?;
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        for name in names {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir);
        return Err(e);
    }
    Ok(names)
}
