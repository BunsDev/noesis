use super::{Args, Result, analysis, plain_value, projects, safe_json, text};
use noesis_core::{authoring::dispatch, ensure, json::parse};
use serde_json::{Value, json};

fn project(file: &str) -> Result<Value> {
    Ok(parse(analysis::read(file, 32768)?.as_bytes())?)
}
pub(super) fn command(v: &Args, args: &[String]) -> Result<u8> {
    ensure(
        !v.allow_assess
            && !v.preview
            && v.model.is_none()
            && v.db.is_none()
            && v.port.is_none()
            && v.id.is_none()
            && v.program.is_none()
            && v.filter.is_none()
            && v.change_hash.is_none()
            && v.input.is_none()
            && v.policy.is_none()
            && v.baseline.is_none()
            && v.output.is_none()
            && v.comparison_hash.is_none()
            && (v.acknowledge.is_none() || args.first().is_some_and(|x| x == "verify")),
        super::HELP,
    )?;
    let r = match args {
        [op] if op == "list" => dispatch("referenceList", &json!({}))?,
        [op, file] if op == "inspect" => {
            let p = project(file)?;
            let mut r = dispatch("projectValidate", &json!({"project":p}))?;
            r["project"] = p;
            r
        }
        [op, file, name, expected, prior, reason] if op == "accept" => dispatch(
            "referenceAccept",
            &json!({"project":project(file)?,"expected":expected,"prior":prior.parse::<u64>()?,"name":name,"reason":reason}),
        )?,
        [op, id, expected] if op == "export" => dispatch(
            "referenceExport",
            &json!({"id":id.parse::<u64>()?,"expected":expected}),
        )?,
        [op, file, expected, bundle] if op == "verify" => {
            let reference = if let Some(id) = file.strip_prefix('@') {
                dispatch(
                    "referenceExport",
                    &json!({"id":id.parse::<u64>()?,"expected":expected}),
                )?
            } else {
                project(file)?
            };
            let mut req = json!({"expected":expected});
            req["reference"] = reference;
            req["bundle"] = Value::String(analysis::read(bundle, 96 * 1024)?);
            if let Some(key) = &v.acknowledge {
                req["acknowledgement"] = json!(key);
            }
            let report = dispatch("referenceVerify", &req)?;
            if v.json {
                println!("{}", safe_json(report.to_string()));
            } else {
                // Names, reasons and values can come from either file.
                let mut report = report.clone();
                plain_value(&mut report);
                println!("Reference {expected} · {}", text(&report["status"]));
                println!(
                    "Sender · {} · policy {}",
                    text(&report["sender"]["status"]),
                    text(&report["sender"]["policy"])
                );
                let baseline = &report["baseline"];
                if baseline.is_null() {
                    println!("Sender supplied no earlier snapshot");
                } else if baseline["status"] == "identical" {
                    println!("Sender started at this reference");
                } else {
                    println!("Reference → sender baseline");
                    projects::render_history(baseline);
                }
                println!("Reference → candidate");
                projects::render_history(&report["local"]);
                if let Some(key) = report["reviewHash"].as_str() {
                    println!("Reviewer decision · {key}");
                }
            }
            return Ok(match text(&report["status"]) {
                "passed" => 0,
                "failed" => 1,
                "review" | "empty" => 2,
                "incompatible" => 4,
                "inconsistent" => 5,
                _ => 3,
            });
        }
        _ => return Err(super::HELP.into()),
    };
    // Names and reasons can come from a file or from the local store.
    if v.json {
        println!("{}", safe_json(r.to_string()));
    } else {
        println!("{}", safe_json(format!("{r:#}")));
    }
    Ok(0)
}
