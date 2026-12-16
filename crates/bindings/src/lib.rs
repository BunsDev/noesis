// Preserve the 0.1 JSON property order across N-API. No JS callbacks inside dispatch.
use napi_derive::napi;
use noesis_core::{
    Diagnostic, Result, compiler, language,
    ledger::{Ledger, default_path},
    runtime,
};
use serde_json::{Value, json};

fn error(d: Diagnostic) -> napi::Error {
    napi::Error::from_reason(json!(d).to_string())
}
fn decode(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|e| Diagnostic::new("json", e))
}
fn pure(op: &str, p: &Value) -> Result<Value> {
    match op {
        op if noesis_core::authoring::supports(op) => noesis_core::authoring::dispatch(op, p),
        "analyze" => noesis_core::analysis::analyze(p),
        "plan" => Ok(json!(runtime::plan(runtime::source(p)?, &p["evidence"])?)),
        "bind" => {
            let program = serde_json::from_value(p["program"].clone())
                .map_err(|e| Diagnostic::new("program", e))?;
            Ok(language::bind(&program, &p["evidence"])?.0)
        }
        "verify" => runtime::verify(p),
        "compare" => runtime::compare(&p[0], &p[1]),
        _ => Err(Diagnostic::new("binding", "Unknown operation")),
    }
}

#[napi]
pub fn parse(text: String) -> napi::Result<String> {
    let program = language::parse(&text).map_err(error)?;
    serde_json::to_string(&program).map_err(|e| error(Diagnostic::new("program", e)))
}

#[napi]
pub fn compile(text: String) -> napi::Result<napi::bindgen_prelude::Uint8Array> {
    let program = serde_json::from_str(&text).map_err(|e| error(Diagnostic::new("program", e)))?;
    Ok(compiler::compile(&program).into())
}

#[napi]
pub fn invoke(op: String, text: String) -> napi::Result<String> {
    decode(&text)
        .and_then(|v| pure(&op, &v))
        .map(|v| v.to_string())
        .map_err(error)
}

#[napi]
pub struct Database(Option<Ledger>);
#[napi]
impl Database {
    #[napi(constructor)]
    pub fn new(path: Option<String>) -> napi::Result<Self> {
        Ok(Self(Some(
            Ledger::open(&path.unwrap_or_else(default_path)).map_err(error)?,
        )))
    }
    #[napi]
    pub fn close(&mut self) {
        self.0.take();
    }
    #[napi]
    pub fn call(&self, op: String, text: String) -> napi::Result<String> {
        let db = self
            .0
            .as_ref()
            .ok_or_else(|| napi::Error::from_reason("Ledger closed"))?;
        decode(&text)
            .and_then(|p| match op.as_str() {
                "get" => Ok(json!(db.get(p.as_str().unwrap_or_default())?)),
                "list" => Ok(json!(
                    db.list(
                        p.as_u64()
                            .and_then(|x| x.try_into().ok())
                            .unwrap_or_default()
                    )?
                )),
                "run" => runtime::run(db, &p),
                "begin" => Ok(json!(db.begin(&p)?)),
                "finish" => {
                    db.finish(&p[0], &p[1])?;
                    Ok(Value::Null)
                }
                _ => Err(Diagnostic::new("binding", "Unknown operation")),
            })
            .map(|v| v.to_string())
            .map_err(error)
    }
}
