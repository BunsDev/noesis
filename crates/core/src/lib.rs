use serde::Serialize;
use std::fmt;

pub mod language;
pub type Result<T> = std::result::Result<T, Diagnostic>;

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    pub phase: &'static str,
}

impl Diagnostic {
    pub fn new(phase: &'static str, message: impl ToString) -> Self {
        Self {
            message: message.to_string(),
            phase,
            line: None,
            column: None,
        }
    }
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Diagnostic {}

pub fn ensure(ok: bool, message: impl ToString) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Diagnostic::new("validation", message))
    }
}
pub mod compiler;
pub mod json;
pub mod ledger;
pub mod runtime;

pub mod analysis;
pub mod authoring;
pub mod bundle;
pub mod historical;
pub mod prepared;
pub mod project;
pub mod reference;
mod solver;
