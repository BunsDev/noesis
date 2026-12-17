//! Shared, ledger-free authoring operations for all hosts.
use crate::{Result, analysis, project};
use serde_json::Value;

pub fn supports(op: &str) -> bool {
    matches!(
        op,
        "referenceInspect"
            | "referenceList"
            | "referenceAccept"
            | "referenceExport"
            | "referenceVerify"
            | "bundleCreate"
            | "bundleInspect"
            | "bundleVerify"
            | "bundleExample"
            | "projectExample"
            | "historyExample"
            | "historicalReview"
            | "historicalCapture"
            | "projectValidate"
            | "projectTest"
            | "projectReview"
            | "projectCapture"
            | "projectAccept"
            | "generate"
            | "explain"
    )
}
pub fn dispatch(op: &str, input: &Value) -> Result<Value> {
    match op {
        op if op.starts_with("reference") => {
            crate::reference::dispatch(op, input, &std::sync::atomic::AtomicBool::new(false))
        }
        "bundleCreate" | "bundleInspect" | "bundleVerify" | "bundleExample" => {
            crate::bundle::dispatch(op, input, &std::sync::atomic::AtomicBool::new(false))
        }
        "projectExample" => Ok(serde_json::from_str(include_str!(
            "../../../examples/decision-lab.noesis.json"
        ))
        .expect("embedded example")),
        "historyExample" => Ok(
            serde_json::json!({"previous":dispatch("projectExample",input)?,"project":serde_json::from_str::<Value>(include_str!("../../../examples/weakened.noesis.json")).expect("embedded candidate")}),
        ),
        "historicalReview" | "historicalCapture" => {
            crate::historical::dispatch(op, input, &std::sync::atomic::AtomicBool::new(false))
        }
        "generate" => analysis::generate(input),
        "explain" => analysis::explain(input),
        _ => project::dispatch(op, input),
    }
}
