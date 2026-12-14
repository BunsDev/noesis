//! A line-oriented bridge to the editor's engine, used by the interface check.
//!
//! Usage: bridge LEDGER EXPORTS_DIR. Each input line is
//! `{"id": N, "op": "...", "input": ...}`. Each output line is
//! `{"id": N, "ok": ...}` or `{"id": N, "error": {...}}`.

use noesis_editor_lib::engine::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, Write};

fn main() {
    let mut args = std::env::args().skip(1);
    let ledger = args.next().unwrap_or_else(|| ":memory:".into());
    let exports = args.next().unwrap_or_else(|| "exports".into());
    let engine = Engine::open(&ledger, exports.into()).expect("ledger");
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(request) = serde_json::from_str::<Value>(&line.expect("stdin")) else {
            continue;
        };
        let reply = match engine.dispatch(
            request["op"].as_str().unwrap_or_default(),
            &request["input"],
        ) {
            Ok(value) => json!({"id": request["id"], "ok": value}),
            Err(d) => json!({"id": request["id"], "error": d}),
        };
        writeln!(out, "{reply}").expect("stdout");
        out.flush().expect("stdout");
    }
}
