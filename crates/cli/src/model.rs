use noesis_core::{Diagnostic, Result, ensure, runtime::valid_model};
use serde_json::{Value, json};
use std::{io::Read, time::Duration};

const URL: &str = "http://127.0.0.1:11434/api/generate";
fn request(s: &Value, model: &str) -> Result<Value> {
    ensure(valid_model(model), "Invalid model name")?;
    let prompt =
        json!({"intent":s["intent"],"facts":s["evidence"]["facts"],"eligible":s["guard"]["value"]});
    Ok(json!({"model":model,"stream":false,
        "format":{"type":"object","required":["action"],"additionalProperties":false,"properties":{"action":{"type":"string","enum":["assess","abstain"]}}},
        "options":{"temperature":0,"num_predict":64},
        "system":"Decide whether to assess these data. Abstain if insufficient. Return only JSON with action assess or abstain.",
        "prompt":prompt.to_string()}))
}
fn failed() -> Diagnostic {
    Diagnostic::new(
        "model",
        "Local inference failed. Check the model and local service.",
    )
}
fn parse(s: &Value, model: &str, reader: impl Read) -> Result<Value> {
    let mut data = vec![];
    reader
        .take(65537)
        .read_to_end(&mut data)
        .map_err(|_| failed())?;
    ensure(data.len() <= 65536, "Model response exceeds 64 KiB")?;
    let invalid = || Diagnostic::new("model", "Invalid model response. No assessment requested.");
    let result: Value = serde_json::from_slice(&data).map_err(|_| invalid())?;
    if result["done"] != true {
        return Err(invalid());
    }
    let action: Value = serde_json::from_str(result["response"].as_str().ok_or_else(invalid)?)
        .map_err(|_| invalid())?;
    if action.as_object().is_none_or(|m| m.len() != 1)
        || !matches!(action["action"].as_str(), Some("assess" | "abstain"))
    {
        return Err(invalid());
    }
    Ok(
        json!({"by":format!("ollama:{model}"),"action":action["action"],"sourceHash":s["sourceHash"],"evidenceHash":s["evidenceHash"]}),
    )
}
pub fn suggest(s: &Value, model: &str) -> Result<Value> {
    let payload = request(s, model)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .proxy(None)
        .max_redirects(0)
        .build()
        .into();
    let mut response = agent
        .post(URL)
        .header("Content-Type", "application/json")
        .send(payload.to_string())
        .map_err(|_| failed())?;
    if !response.status().is_success() {
        return Err(failed());
    }
    parse(s, model, response.body_mut().as_reader())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope() {
        let s = json!({"intent":"test","source":"private","guard":{"value":false},"evidence":{"facts":{"x":1}}});
        let req = request(&s, "test").unwrap();
        assert_eq!(req["stream"], false);
        assert_eq!(
            req["prompt"],
            r#"{"intent":"test","facts":{"x":1},"eligible":false}"#
        );
        assert!(request(&s, "bad name").is_err());
        for action in ["assess", "abstain"] {
            let response = json!({"done":true,"response":json!({"action":action}).to_string()});
            assert_eq!(
                parse(&s, "test", response.to_string().as_bytes()).unwrap()["action"],
                action
            );
        }
    }
    #[test]
    fn reject_untrusted() {
        for response in [
            "{}",
            "text",
            r#"{"action":"publish"}"#,
            r#"{"action":"assess","granted":true}"#,
        ] {
            let body = json!({"done":true,"response":response});
            assert!(parse(&Value::Null, "test", body.to_string().as_bytes()).is_err())
        }
        assert!(
            parse(&Value::Null, "test", &vec![0; 65537][..])
                .unwrap_err()
                .message
                .contains("64 KiB")
        );
    }
}
