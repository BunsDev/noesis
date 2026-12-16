//! Shared, ledger-free authoring operations for all hosts.
use crate::{Result, analysis, project};
use serde_json::Value;

pub fn supports(op: &str) -> bool {
    matches!(
        op,
        "projectExample"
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
        "projectExample" => Ok(serde_json::from_str(include_str!(
            "../../../examples/decision-lab.noesis.json"
        ))
        .expect("embedded example")),
        "generate" => analysis::generate(input),
        "explain" => analysis::explain(input),
        _ => project::dispatch(op, input),
    }
}
